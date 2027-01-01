//! Библиотека (src/yamusic/library.py) + меню трека: добавить в плейлист, создать плейлист, закрепить волну.
//!
//! - SignedIn → refresh(); SignedOut → всё очистить (generation += 1: ответы старых запросов отбрасываются);
//! - refresh: плейлисты (Loading(true) → Reset → Loading(false)); лайки: id из /likes/tracks (новые сверху),
//!   затем треки порциями по CHUNK=200 (Liked: Loading(true), Reset([]), Append(порция)…, Loading(false));
//! - load_playlist(uid, kind): треки плейлиста (недостающие дозапрашиваются порциями, порядок сохраняется);
//! - toggle_like / dislike: интерфейс меняется сразу (Liked Insert{at:0}/Remove, LikesChanged), при ошибке API — откат
//!   и error_text «Не удалось поставить лайк: <e>» / «Не удалось снять лайк: <e>» / «Не удалось отметить «Не рекомендовать»: <e>»;
//!   после действия — Feedback{like|unlike|dislike} (его слушает волна);
//! - ошибка загрузки: «Не удалось загрузить библиотеку: <e>».
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};

use tokio::runtime::Handle;
use tokio::sync::broadcast;
use crate::serial::SerialQueue;
use ym_api::items::{PlaylistItem, TrackItem};
use ym_api::models::{Playlist, TrackShort};
use ym_api::{ApiError, YmClient};
use ym_api::client::experiments_collection::LikedSync;

use crate::auth::{AuthEvent, AuthService};
use crate::{ListChange, lock};

pub type PlaylistResult = std::sync::mpsc::Receiver<Result<(), String>>;

pub const CHUNK: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlaylistKey {
    pub uid: i64,
    pub kind: i64,
}

impl PlaylistKey {
    /// "uid:kind" — PlayContext.playlistId
    pub fn id(&self) -> String {
        format!("{}:{}", self.uid, self.kind)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackKind {
    Like,
    Unlike,
    Dislike,
}

impl FeedbackKind {
    /// "like" | "unlike" | "dislike" — тип события rotor feedback
    pub fn as_str(self) -> &'static str {
        match self {
            FeedbackKind::Like => "like",
            FeedbackKind::Unlike => "unlike",
            FeedbackKind::Dislike => "dislike",
        }
    }
}

#[derive(Clone, Debug)]
pub enum LibraryEvent {
    Playlists(ListChange<PlaylistItem>),
    Liked(ListChange<TrackItem>),
    PlaylistTracks { key: PlaylistKey, change: ListChange<TrackItem> },
    PlaylistDeleted(PlaylistKey),
    PlaylistHidden(PlaylistKey),
    /// likes_revision() изменился
    LikesChanged,
    /// error_text() изменился
    ErrorChanged,
    /// закреплённые волны изменились (pins_revision())
    PinsChanged,
    /// Короткое сообщение для пользователя (меню трека): «Добавлено в «X»», «Плейлист «X» создан», «Волна закреплена»…
    Notice(String),
    Feedback { kind: FeedbackKind, track: TrackItem },
}

/// Устаревшая ревизия плейлиста: 412, 409 или 400 wrong-revision.
pub fn is_stale_revision(error: &ApiError) -> bool {
    match error {
        ApiError::Http { status: 409 | 412, .. } => true,
        ApiError::BadRequest { code, message } => {
            let text = format!("{code} {message}").to_lowercase();
            text.contains("revision")
        }
        _ => false,
    }
}

/// id трека без альбома ("123:456" → "123")
fn bare_id(id: &str) -> &str {
    id.split(':').next().unwrap_or(id)
}


/// Validate server-supplied catalog IDs without guessing missing album editions.
fn valid_liked_id(id: &str) -> bool {
    let valid=|p:&str|!p.is_empty()&&p.len()<=32&&p.bytes().all(|c|c.is_ascii_digit())&&p.bytes().any(|c|c!=b'0');
    let mut parts=id.split(':');
    parts.next().is_some_and(valid)&&parts.next().is_none_or(valid)&&parts.next().is_none()
}
fn legacy_liked_ref(row:&TrackShort)->Option<String>{
    let id=row.id.as_ref()?.as_str();
    if !valid_liked_id(id){return None;}
    let album=row.album_id.as_ref().map(|a|a.as_str()).filter(|a|!a.is_empty());
    if let Some((_,suffix))=id.split_once(':'){
        if album.is_some_and(|a|a!=suffix){return None;}
        return Some(id.to_owned());
    }
    let result=album.map_or_else(||id.to_owned(),|a|format!("{id}:{a}"));
    valid_liked_id(&result).then_some(result)
}
/// A partial catalog reply is not evidence that a like has been removed. Even
/// an explicit unavailable flag belongs only to its proven track/album identity.
enum LikedMetadata {
    Playable(TrackItem),
    Unavailable(Option<TrackItem>),
    Missing,
}

fn liked_metadata(expected: &str, models: &[ym_api::models::Track]) -> LikedMetadata {
    let (tid, album) = expected.split_once(':').map_or((expected, None), |(t, a)| (t, Some(a)));
    let mut playable = None;
    let mut unavailable = None;
    let mut proven_unavailable = false;
    for t in models {
        let Some(raw) = t.id.as_ref().map(|id| id.as_str()) else { continue };
        if !valid_liked_id(raw) || bare_id(raw) != tid { continue; }
        if let Some(album) = album {
            let suffix = raw.split_once(':').map(|(_, a)| a);
            let albums = t.albums.as_deref().unwrap_or_default();
            if suffix.is_some_and(|s| s != album)
                || (!albums.is_empty() && !albums.iter().any(|a| a.id.as_ref().is_some_and(|id| id.as_str() == album)))
                || (albums.is_empty() && suffix != Some(album)) {
                continue;
            }
        }
        let Some(mut item) = TrackItem::from_identity(t, tid, album) else { continue };
        if !item.album_id.is_empty() && (!valid_liked_id(&item.album_id) || item.album_id.contains(':')) {
            item.album_id.clear(); item.album.clear();
        }
        if !item.available {
            // One unavailable edition does not prove a bare track is unavailable.
            if album.is_none() && raw.contains(':') { continue; }
            proven_unavailable = true;
            if !item.title.trim().is_empty() && unavailable.is_none() { unavailable = Some(item); }
        } else if !item.title.trim().is_empty() && playable.is_none() {
            playable = Some(item);
        }
    }
    if proven_unavailable { LikedMetadata::Unavailable(unavailable) }
    else if let Some(item) = playable { LikedMetadata::Playable(item) }
    else { LikedMetadata::Missing }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LikedGap { Unavailable, Missing, Cached }

/// Треки плейлиста в исходном порядке: у элементов без трека — дозапрошенные (по id).
fn merge_tracks(shorts: &[TrackShort], fetched: Vec<ym_api::models::Track>) -> Vec<TrackItem> {
    let mut candidates:HashMap<String,Vec<ym_api::models::Track>>=HashMap::new();
    for t in fetched{if let Some(id)=&t.id{candidates.entry(bare_id(id.as_str()).to_owned()).or_default().push(t);}}
    shorts.iter().filter_map(|s|{
        // A contradictory explicit reference is not repaired from unrelated metadata.
        if s.id.is_none(){return s.track.as_ref().map(TrackItem::from_track).filter(|t|ym_api::items::catalog_identity(t).is_some());}
        let full=legacy_liked_ref(s)?;
        let track_id=bare_id(&full);let album=full.split_once(':').map(|(_,a)|a);
        s.track.as_ref().and_then(|t|TrackItem::from_identity(t,track_id,album))
            .or_else(||candidates.get(track_id)?.iter().find_map(|t|TrackItem::from_identity(t,track_id,album)))
    }).collect()
}

fn playlist_track_index(items: &[TrackShort], track: &TrackItem, occurrence: usize) -> Option<usize> {
    let identity=ym_api::items::catalog_full_id(track)?;
    items.iter().enumerate().filter(|(_,item)|{
        let id=legacy_liked_ref(item);
        if id.as_deref()==Some(identity.as_str()){return true;}
        if item.id.is_some()&&id.is_none(){return false;}
        if id.as_ref().is_none_or(|id|id==bare_id(&identity)){
            return item.track.as_ref().map(TrackItem::from_track).and_then(|t|ym_api::items::catalog_full_id(&t)).as_ref()==Some(&identity);
        }
        false
    }).nth(occurrence).map(|(index,_)|index)
}

#[derive(Default)]
struct State {
    generation: u64,
    account_epoch: u64,
    owner: Option<i64>,
    auth_client: Option<YmClient>,
    sync_revision: Option<u64>,
    liked_incomplete: bool,
    liked_cache: Vec<TrackItem>,
    liked_gaps: HashMap<String, LikedGap>,
    liked_refs: Vec<String>,
    playlists: Vec<PlaylistItem>,
    playlists_loading: bool,
    deleting_playlists: HashSet<PlaylistKey>,
    deleted_playlists: HashSet<PlaylistKey>,
    liked: Vec<TrackItem>,
    liked_loading: bool,
    liked_ids: HashSet<String>,
    likes_revision: u64,
    error: String,
    /// загруженные модели плейлистов (для вставки после «Добавить в плейлист»)
    playlist_tracks: HashMap<PlaylistKey, Vec<TrackItem>>,
    /// сиды закреплённых волн (несколько сидов — через запятую)
    pins: HashSet<String>,
    pins_revision: u64,
}

// kind 3 — служебный список любимых треков, а не пользовательский плейлист.
fn deletable_title(st: &State, account_uid: i64, key: PlaylistKey) -> Option<&str> {
    if key.uid != account_uid || key.uid <= 0 || key.kind <= 0 || key.kind == 3
        || st.playlists_loading || st.deleting_playlists.contains(&key) || st.deleted_playlists.contains(&key)
    {
        return None;
    }
    st.playlists.iter().find(|p| p.uid == key.uid && p.kind == key.kind).map(|p| p.title.as_str())
}

fn collective_keys<'a>(list:impl IntoIterator<Item=&'a Playlist>)->HashSet<PlaylistKey>{
    list.into_iter().filter(|p|p.is_collective()).filter_map(|p|{
        Some(PlaylistKey{uid:p.owner_uid()?,kind:p.kind?})
    }).collect()
}
fn ordinary_playlist_items<'a>(list:impl IntoIterator<Item=&'a Playlist>)->Vec<PlaylistItem>{
    let list:Vec<_>=list.into_iter().collect();
    // An explicit collaboration flag in either directory takes priority over
    // a duplicate sparse summary that omitted that flag.
    let hidden=collective_keys(list.iter().copied());
    let mut keys=HashSet::new();
    list.into_iter().filter(|p|!p.is_collective()).filter_map(|p|{
        let item=PlaylistItem::from_playlist(p);
        let key=PlaylistKey{uid:item.uid,kind:item.kind};
        (key.uid>0&&key.kind>0&&!hidden.contains(&key)&&keys.insert(key)).then_some(item)
    }).collect()
}
fn editable(st:&State,uid:i64,key:PlaylistKey)->bool {
    deletable_title(st,uid,key).is_some()
}
fn require_ordinary(playlist:&Playlist,key:PlaylistKey)->Result<(),ApiError>{
    if playlist.is_collective(){return Err(ApiError::BadRequest{code:"unsupported-collective-playlist".into(),message:"Совместные плейлисты не поддерживаются".into()});}
    if !playlist.matches_identity(key.uid,key.kind){return Err(ApiError::Decode("Сервер вернул другой плейлист".into()));}
    Ok(())
}

fn hidden_by_server(e:&ApiError)->bool {e.code()==Some("unsupported-collective-playlist")}
fn hide_unsupported_playlist(st:&mut State,ev:&dyn Fn(LibraryEvent),key:PlaylistKey){
    st.playlists.retain(|p|p.uid!=key.uid||p.kind!=key.kind);
    st.playlist_tracks.remove(&key);
    ev(LibraryEvent::Playlists(ListChange::Reset(st.playlists.clone())));
    ev(LibraryEvent::PlaylistHidden(key));
}

pub struct LibraryService {
    likes_work: SerialQueue,
    playlists_work: SerialQueue,
    auth: Arc<AuthService>,
    events: broadcast::Sender<LibraryEvent>,
    state: Mutex<State>,
    me: Weak<LibraryService>,
}

impl LibraryService {
    /// Подписывается на AuthEvent (SignedIn → refresh, SignedOut → clear).
    pub fn new(rt: Handle, auth: Arc<AuthService>) -> Arc<Self> {
        let mut auth_events = auth.subscribe();
        let service = Arc::new_cyclic(|me| LibraryService {
            likes_work: SerialQueue::new(&rt),
            playlists_work: SerialQueue::new(&rt),
            auth,
            events: broadcast::channel(1024).0,
            state: Mutex::new(State::default()),
            me: me.clone(),
        });
        let weak = Arc::downgrade(&service);
        rt.spawn(async move {
            loop {
                let event = auth_events.recv().await;
                let Some(me) = weak.upgrade() else { return };
                match event {
                    Ok(AuthEvent::SignedIn(_)) => me.refresh(),
                    Ok(AuthEvent::SignedOut) => me.clear(),
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        if me.auth.client().is_some() {
                            me.refresh();
                        } else {
                            me.clear();
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        });
        service
    }

    pub fn subscribe(&self) -> broadcast::Receiver<LibraryEvent> {
        self.events.subscribe()
    }

    pub fn refresh(&self) {
        let Some((client, account)) = self.auth.session() else { return };
        let Some(me) = self.me.upgrade() else { return };
        let uid = account.uid;
        if { let st=lock(&self.state); st.owner != Some(uid) || st.auth_client.as_ref().is_some_and(|c| !c.same_session(&client)) } { self.clear(); }
        let epoch = {
            let mut st = lock(&self.state);
            st.owner = Some(uid);
            st.auth_client = Some(client.clone());
            st.generation += 1;
            Self::set_error_locked(&mut st, &self.events, "");
            st.playlists_loading = true;
            self.emit(LibraryEvent::Playlists(ListChange::Loading(true)));
            st.liked_loading = true;
            self.emit(LibraryEvent::Liked(ListChange::Loading(true)));
            st.generation
        };

        let (this, c) = (me.clone(), client.clone());
        self.playlists_work.run(async move {
            if !this.with_current(epoch, |_, _| {}) { return; }
            match c.users_playlists_list(uid).await {
                Ok(mut list) => {
                    // Normal liked/public playlists remain readable. Joint playlists
                    // are hidden locally, without modifying anything on the server.
                    let liked = c.favorite_playlists(uid).await;
                    if let Ok(ref more) = liked { list.extend(more.iter().cloned()); }
                    let hidden=collective_keys(&list);
                    let items=ordinary_playlist_items(&list);
                    this.with_current(epoch, |st, ev| {
                        for key in hidden {
                            if st.playlist_tracks.remove(&key).is_some()||st.playlists.iter().any(|p|p.uid==key.uid&&p.kind==key.kind){
                                ev(LibraryEvent::PlaylistHidden(key));
                            }
                        }
                        st.playlists = items.into_iter().filter(|p| !st.deleted_playlists.contains(&PlaylistKey { uid: p.uid, kind: p.kind })).collect();
                        st.playlists_loading = false;
                        if liked.is_err() { Self::set_error_locked(st,&this.events,"Понравившиеся плейлисты недоступны; показаны собственные."); }
                        ev(LibraryEvent::Playlists(ListChange::Reset(st.playlists.clone())));
                        ev(LibraryEvent::Playlists(ListChange::Loading(false)));
                    });
                }
                Err(e) => this.failed(epoch, &e, false),
            }
        });

        let (this, c) = (me.clone(), client.clone());
        self.likes_work.run(async move {
            if !this.with_current(epoch, |_, _| {}) { return; }
            if let Err(e) = this.load_liked(&c, uid, epoch).await {
                this.failed(epoch, &e, true);
            }
        });

        self.playlists_work.run(async move { me.load_pins(&client, epoch).await });
    }

    async fn load_liked(&self, client: &YmClient, uid: i64, epoch: u64) -> Result<(), ApiError> {
        let rev={let st=lock(&self.state);if st.liked_incomplete{None}else{st.sync_revision}};
        let sync = client.collection_liked_tracks(rev).await;
        let (ids,new_rev) = match sync {
            Ok(LikedSync::Unchanged(r)) => {
                self.with_current(epoch, |st,ev| { st.sync_revision=Some(r); st.liked_loading=false;ev(LibraryEvent::Liked(ListChange::Loading(false))); });
                return Ok(());
            }
            Ok(LikedSync::Snapshot{revision,ids}) => (ids,Some(revision)),
            // Legacy snapshot is authoritative only when the explicit list exists.
            Err(_) => {
                if !self.with_current(epoch, |_,_| {}) {return Ok(());}
                let rows=client.users_likes_tracks_library(uid).await?.tracks.ok_or_else(||ApiError::Decode("Не получен список любимых треков".into()))?;
                let ids=rows.iter().map(legacy_liked_ref).collect::<Option<Vec<_>>>().ok_or_else(||ApiError::Decode("Некорректный ID трека в коллекции".into()))?;
                (ids,None)
            },
        };
        if ids.iter().any(|id|!valid_liked_id(id)){return Err(ApiError::Decode("Некорректный ID трека в коллекции".into()));}
        let mut unique=HashSet::new();let ids:Vec<String>=ids.into_iter().filter(|id|unique.insert(id.clone())).collect();
        let prior={let st=lock(&self.state);st.liked_cache.iter().chain(st.liked.iter()).cloned().collect::<Vec<_>>()};
        let mut loaded = Vec::new();
        let mut gaps = HashMap::new();
        for chunk in ids.chunks(CHUNK) {
            if !self.with_current(epoch, |_,_| {}) { return Ok(()); }
            let first = client.tracks(chunk).await;
            let batch_failed = first.is_err();
            let mut raw = first.unwrap_or_default();
            // After a transport failure retry the full references; after a
            // sparse response try the bare lookup but verify the actual album.
            // Smaller finite retry batches isolate individual missing records.
            let mut seen = HashSet::new();
            let retry: Vec<String> = chunk.iter()
                .filter(|id| matches!(liked_metadata(id, &raw), LikedMetadata::Missing))
                .map(|id| if batch_failed { id.clone() } else { bare_id(id).to_owned() })
                .filter(|id| seen.insert(id.clone())).collect();
            for batch in retry.chunks(50) {
                if !self.with_current(epoch, |_,_| {}) { return Ok(()); }
                if let Ok(rows) = client.tracks(batch).await { raw.extend(rows); }
            }
            if !self.with_current(epoch, |_,_| {}) { return Ok(()); }
            for id in chunk {
                match liked_metadata(id, &raw) {
                    LikedMetadata::Playable(item) => loaded.push(item),
                    LikedMetadata::Unavailable(item) => {
                        gaps.insert(id.clone(), LikedGap::Unavailable);
                        if let Some(item) = item { loaded.push(item); }
                    }
                    LikedMetadata::Missing => {
                        if let Some(old) = prior.iter().find(|t| t.available && if id.contains(':') { t.full_id()==*id } else { t.track_id==*id }) {
                            loaded.push(old.clone());
                            gaps.insert(id.clone(), LikedGap::Cached);
                        } else { gaps.insert(id.clone(), LikedGap::Missing); }
                    }
                }
            }
        }
        self.with_current(epoch, |st, ev| {
            st.liked_ids=ids.iter().map(|i|bare_id(i).to_owned()).collect();
            st.liked_refs=ids;
            st.liked=loaded;
            // Do not commit the membership revision as a fresh catalog snapshot
            // while availability or metadata could change without a new like.
            st.liked_incomplete=!gaps.is_empty();
            if !st.liked_incomplete { st.sync_revision=new_rev; }
            st.liked_cache=st.liked.iter().filter(|t|t.available).cloned().collect();
            st.liked_gaps=gaps;
            st.likes_revision += 1;
            st.liked_loading = false;
            ev(LibraryEvent::LikesChanged);
            ev(LibraryEvent::Liked(ListChange::Reset(st.liked.clone())));
            ev(LibraryEvent::Liked(ListChange::Loading(false)));
        });
        Ok(())
    }

    async fn load_pins(&self, client: &YmClient, epoch: u64) {
        match client.pins().await {
            Ok(pins) => {
                let seeds: HashSet<String> = pins
                    .iter()
                    .map(|p| p.wave_seeds().join(","))
                    .filter(|s| !s.is_empty())
                    .collect();
                self.with_current(epoch, |st, ev| {
                    if st.pins != seeds {
                        st.pins = seeds;
                        st.pins_revision += 1;
                        ev(LibraryEvent::PinsChanged);
                    }
                });
            }
            Err(e) => tracing::warn!("закреплённое не загрузилось: {e}"),
        }
    }

    /// Загрузить/перезагрузить треки плейлиста → PlaylistTracks{key, Loading(true), Reset, Loading(false)}.
    pub fn load_playlist(&self, key: PlaylistKey) {
        let Some(client) = self.auth.client() else { return };
        let Some(me) = self.me.upgrade() else { return };
        let epoch = {
            let st = lock(&self.state);
            if st.deleted_playlists.contains(&key) { return; }
            self.emit(LibraryEvent::PlaylistTracks { key, change: ListChange::Loading(true) });
            st.account_epoch
        };
        self.playlists_work.run(async move {
            if !me.with_account(epoch, |_, _| {}) { return; }
            match Self::fetch_playlist_tracks(&client, key).await {
                Ok(items) => {
                    me.with_account(epoch, |st, ev| {
                        if st.deleted_playlists.contains(&key) { return; }
                        st.playlist_tracks.insert(key, items.clone());
                        ev(LibraryEvent::PlaylistTracks { key, change: ListChange::Reset(items) });
                        ev(LibraryEvent::PlaylistTracks { key, change: ListChange::Loading(false) });
                    });
                }
                Err(e) => {
                    me.with_account(epoch, |st, ev| {
                        if st.deleted_playlists.contains(&key) { return; }
                        ev(LibraryEvent::PlaylistTracks { key, change: ListChange::Loading(false) });
                        if hidden_by_server(&e){hide_unsupported_playlist(st,ev,key);}
                        Self::set_error_locked(st, &me.events, &format!("Не удалось загрузить плейлист: {}", short_reason(&e)));
                    });
                }
            }
        });
    }

    async fn fetch_playlist_tracks(client: &YmClient, key: PlaylistKey) -> Result<Vec<TrackItem>, ApiError> {
        let mut playlist = client.users_playlist(key.uid, key.kind).await?;
        require_ordinary(&playlist,key)?;
        let empty = playlist.tracks.as_ref().is_none_or(Vec::is_empty);
        if empty && playlist.track_count.unwrap_or(0) > 0 {
            // fetch_tracks_async: тот же плейлист от имени владельца
            let owner = playlist.owner.as_ref().and_then(|o| o.uid).unwrap_or(key.uid);
            if owner!=key.uid{return Err(ApiError::Decode("Сервер вернул другого владельца плейлиста".into()));}
            playlist = client.users_playlist(owner, key.kind).await?;
            require_ordinary(&playlist,key)?;
        }
        let shorts = playlist.tracks.unwrap_or_default();
        let missing:Vec<String>=shorts.iter().filter_map(|s|{
            let id=legacy_liked_ref(s)?;
            s.track.as_ref().and_then(|t|TrackItem::from_identity(t,bare_id(&id),id.split_once(':').map(|(_,a)|a))).is_none().then_some(id)
        }).collect();
        let mut fetched = Vec::with_capacity(missing.len());
        for chunk in missing.chunks(CHUNK) {
            fetched.extend(client.tracks(chunk).await?);
        }
        Ok(merge_tracks(&shorts, fetched))
    }

    /// По trackId (часть до ':').
    pub fn is_liked(&self, track_id: &str) -> bool {
        lock(&self.state).liked_ids.contains(bare_id(track_id))
    }

    pub fn likes_revision(&self) -> u64 {
        lock(&self.state).likes_revision
    }

    pub fn error_text(&self) -> String {
        lock(&self.state).error.clone()
    }

    /// Текущее содержимое (для пересинхронизации моста после Lagged).
    pub fn liked(&self) -> Vec<TrackItem> {
        lock(&self.state).liked.clone()
    }

    pub fn liked_total(&self) -> usize { lock(&self.state).liked_refs.len() }

    /// Only surfaced on Likes, not as a global library or playlist error.
    pub fn liked_notice(&self) -> Option<String> {
        let st=lock(&self.state);
        if st.liked_gaps.is_empty() { return None; }
        let count=|kind| st.liked_gaps.values().filter(|&&gap|gap==kind).count();
        let mut parts=Vec::new();
        for (kind,label) in [(LikedGap::Unavailable,"Недоступно"),(LikedGap::Missing,"Не удалось загрузить"),(LikedGap::Cached,"Не удалось обновить")] {
            let n=count(kind);
            if n>0 {parts.push(format!("{label}: {n}"));}
        }
        Some(parts.join(" · "))
    }

    pub fn playlists(&self) -> Vec<PlaylistItem> {
        lock(&self.state).playlists.clone()
    }

    pub fn liked_loading(&self) -> bool {
        lock(&self.state).liked_loading
    }

    pub fn playlists_loading(&self) -> bool {
        lock(&self.state).playlists_loading
    }

    /// Загруженные треки плейлиста (None — модель не загружалась); для пересинхронизации моста.
    pub fn playlist_tracks(&self, key: PlaylistKey) -> Option<Vec<TrackItem>> {
        lock(&self.state).playlist_tracks.get(&key).cloned()
    }

    pub fn toggle_like(&self, track: TrackItem) {
        let Some((client, account)) = self.auth.session() else { return };
        if ym_api::items::catalog_identity(&track).is_none() {
            return;
        }
        let Some(me) = self.me.upgrade() else { return };
        let Some(epoch) = self.epoch_for(account.uid) else { return };
        self.likes_work.run(async move {
            let mut liked = false;
            let mut target=track.full_id();
            let mut prior=None;
            if !me.with_account(epoch, |st, _| {
                liked = !st.liked_ids.contains(bare_id(&track.track_id));
                if !liked {
                    let refs:Vec<_>=st.liked_refs.iter().filter(|id|bare_id(id)==bare_id(&track.track_id)).cloned().collect();
                    // A rendered row may represent a different available album.
                    // Never send that substitute album as the original like.
                    target=if refs.is_empty(){bare_id(&track.track_id).to_owned()}else{refs.join(",")};
                }
                prior=Some((st.liked.clone(),st.liked_ids.clone(),st.liked_refs.clone(),st.liked_cache.clone(),st.sync_revision,st.liked_incomplete,st.liked_gaps.clone()));
                me.apply_like(st, &track, liked);
            }) { return; }
            let result = if liked { client.users_likes_tracks_add(account.uid, &target).await }
                else { client.users_likes_tracks_remove(account.uid, &target).await };
            me.with_account(epoch, |st, ev| match result {
                Err(e) => {
                    if let Some((rows,ids,refs,cache,rev,incomplete,gaps))=prior {
                        st.liked=rows;st.liked_ids=ids;st.liked_refs=refs;st.liked_cache=cache;
                        st.sync_revision=rev;st.liked_incomplete=incomplete;st.liked_gaps=gaps;st.likes_revision+=1;
                        ev(LibraryEvent::Liked(ListChange::Reset(st.liked.clone())));ev(LibraryEvent::LikesChanged);
                    }
                    let action = if liked { "поставить" } else { "снять" };
                    let text = format!("Не удалось {action} лайк: {}", short_reason(&e));
                    Self::set_error_locked(st, &me.events, &text);
                    ev(LibraryEvent::Notice(text));
                }
                Ok(()) => ev(LibraryEvent::Feedback { kind: if liked { FeedbackKind::Like } else { FeedbackKind::Unlike }, track }),
            });
        });
    }

    pub fn dislike(&self, track: TrackItem) {
        let Some((client, account)) = self.auth.session() else { return };
        if track.track_id.is_empty() || track.track_id.starts_with("offline-") { return; }
        let Some(me) = self.me.upgrade() else { return };
        let Some(epoch) = self.epoch_for(account.uid) else { return };
        self.likes_work.run(async move {
            if !me.with_account(epoch, |_, _| {}) { return; }
            let result = client.users_dislikes_tracks_add(account.uid, &track.full_id()).await;
            me.with_account(epoch, |st, ev| match result {
                Ok(()) => {
                    me.apply_like(st, &track, false);
                    ev(LibraryEvent::Feedback { kind: FeedbackKind::Dislike, track });
                }
                Err(e) => {
                    let text = format!("Не удалось отметить «Не рекомендовать»: {}", short_reason(&e));
                    Self::set_error_locked(st, &me.events, &text);
                    ev(LibraryEvent::Notice(text));
                }
            });
        });
    }

    /// Вставить трек в начало своего плейлиста `kind` (uid — аккаунт): GET плейлиста за ревизией → change
    /// [insert at 0]; устаревшая ревизия (412, 409 или 400 wrong-revision) — перечитать и повторить один раз.
    /// Успех: Notice «Добавлено в «<title>»», trackCount плейлиста +1 (Playlists Reset с обновлённым элементом),
    /// если модель этого плейлиста загружена — PlaylistTracks Insert{at:0}. Ошибка: error_text + Notice «Не удалось добавить трек: <e>».
    pub fn add_to_playlist(&self, track: TrackItem, key: PlaylistKey) -> Option<PlaylistResult> {
        let Some((client, account)) = self.auth.session() else { return None };
        if ym_api::items::catalog_identity(&track).is_none_or(|(_,album)|album.is_none()) || track.blocked() || !self.can_edit_playlist(key) {
            return None;
        }
        let Some(me) = self.me.upgrade() else { return None };
        let Some(epoch) = self.epoch_for(account.uid) else { return None };
        let (done, result) = std::sync::mpsc::channel();
        self.playlists_work.run(async move {
            let mut allowed = false;
            if !me.with_account(epoch, |st, _| {
                allowed = editable(st, account.uid, key);
            }) || !allowed { return; }
            match Self::verify_and_insert(&client,key,account.uid,&track).await {
                Ok(playlist) => {
                    me.track_added(epoch, key, &playlist, track);
                    let _ = done.send(Ok(()));
                },
                Err(e) => {
                    let text = format!("Не удалось добавить трек: {}", short_reason(&e));
                    me.with_account(epoch, |st, ev| {
                        if hidden_by_server(&e){hide_unsupported_playlist(st,ev,key);}
                        Self::set_error_locked(st, &me.events, &text);
                        ev(LibraryEvent::Notice(text.clone()));
                    });
                    let _ = done.send(Err(text));
                }
            }
        });
        Some(result)
    }

    pub fn can_edit_playlist(&self, key: PlaylistKey) -> bool {
        self.auth.account().is_some_and(|account| {
            let st = lock(&self.state);
            st.owner == Some(account.uid) && editable(&st, account.uid, key)
        })
    }

    pub fn remove_from_playlist(&self, track: TrackItem, key: PlaylistKey, occurrence: usize) -> Option<PlaylistResult> {
        let Some((client, account)) = self.auth.session() else { return None };
        if ym_api::items::catalog_identity(&track).is_none() || !self.can_edit_playlist(key) { return None; }
        let Some(me) = self.me.upgrade() else { return None };
        let Some(epoch) = self.epoch_for(account.uid) else { return None };
        let (done, result) = std::sync::mpsc::channel();
        self.playlists_work.run(async move {
            let mut allowed = false;
            if !me.with_account(epoch, |st, _| {
                allowed = editable(st, account.uid, key);
            }) || !allowed { return; }
            match Self::remove_track_as(&client, key, &track, occurrence,account.uid).await {
                Ok(playlist) => {
                    me.with_account(epoch, |st, ev| {
                        if let Some(item) = st.playlists.iter_mut().find(|p| p.uid == key.uid && p.kind == key.kind) {
                            item.track_count = playlist.track_count.unwrap_or_else(|| item.track_count.saturating_sub(1).max(0));
                        }
                        if let Some(tracks) = st.playlist_tracks.get_mut(&key) {
                            if let Some(index) = tracks.iter().enumerate().filter(|(_, t)| t.full_id() == track.full_id()).nth(occurrence).map(|(i, _)| i) {
                                tracks.remove(index);
                                ev(LibraryEvent::PlaylistTracks { key, change: ListChange::Remove { at: index, count: 1 } });
                            }
                        }
                        Self::set_error_locked(st, &me.events, "");
                        ev(LibraryEvent::Playlists(ListChange::Reset(st.playlists.clone())));
                        ev(LibraryEvent::Notice("Трек удалён из плейлиста".into()));
                    });
                    let _ = done.send(Ok(()));
                    if me.with_account(epoch, |_, _| {}) { me.load_playlist(key); }
                }
                Err(e) => {
                    let text = format!("Не удалось удалить трек: {}", short_reason(&e));
                    me.with_account(epoch, |st, ev| {
                        if hidden_by_server(&e){hide_unsupported_playlist(st,ev,key);}
                        Self::set_error_locked(st, &me.events, &text);
                        ev(LibraryEvent::Notice(text.clone()));
                    });
                    let _ = done.send(Err(text));
                }
            }
        });
        Some(result)
    }

    #[cfg(test)]
    async fn remove_track(client: &YmClient, key: PlaylistKey, track: &TrackItem, occurrence: usize) -> Result<Playlist, ApiError> {
        Self::remove_track_as(client,key,track,occurrence,key.uid).await
    }

    async fn remove_track_as(client: &YmClient,key:PlaylistKey,track:&TrackItem,occurrence:usize,uid:i64)->Result<Playlist,ApiError> {
        // The API deletes positions, not IDs. Re-read the current revision and resolve
        // the exact track again on conflict; never delete from a stale UI index.
        if uid!=key.uid||key.kind<=0||key.kind==3{return Err(ApiError::Decode("Можно изменять только собственные обычные плейлисты".into()));}
        for retry in 0..=1 {
            let playlist = client.users_playlist(key.uid, key.kind).await?;
            require_ordinary(&playlist,key)?;
            let revision = playlist.revision.ok_or_else(|| ApiError::Decode("Нет ревизии плейлиста".into()))?;
            let index = playlist.tracks.as_deref().and_then(|items| playlist_track_index(items, track, occurrence))
                .ok_or_else(|| ApiError::NotFound("Трек не найден в актуальном плейлисте".into()))? as i64;
            match client.users_playlists_delete_tracks(key.uid, key.kind, revision, index, index + 1).await {
                Err(e) if retry == 0 && is_stale_revision(&e) => continue,
                result => return result,
            }
        }
        unreachable!()
    }

    pub fn can_delete_playlist(&self, key: PlaylistKey) -> bool {
        self.auth.account().is_some_and(|account| { let st=lock(&self.state); st.owner==Some(account.uid) && deletable_title(&st,account.uid,key).is_some() })
    }

    pub fn can_create_playlist(&self, owner: i64) -> bool {
        owner > 0 && self.auth.account().is_some_and(|a| a.uid == owner) && self.epoch_for(owner).is_some()
    }

    /// Удаление подтверждённого пользователем собственного плейлиста. Не меняем модель до ответа API.
    pub fn delete_playlist(&self, key: PlaylistKey) -> Option<PlaylistResult> {
        let Some((client, account)) = self.auth.session() else { return None };
        let Some(me) = self.me.upgrade() else { return None };
        let (epoch, title) = {
            let mut state = lock(&self.state);
            if state.owner != Some(account.uid) { return None; }
            let Some(title) = deletable_title(&state, account.uid, key).map(str::to_owned) else { return None };
            state.deleting_playlists.insert(key);
            (state.account_epoch, title)
        };
        let (done, result) = std::sync::mpsc::channel();
        self.playlists_work.run(async move {
            if !me.with_account(epoch, |_, _| {}) { return; }
            let result=match client.users_playlist(key.uid,key.kind).await.and_then(|p|require_ordinary(&p,key)){
                Ok(()) if me.with_account(epoch,|_,_|{})=>client.users_playlists_delete(key.uid,key.kind).await,
                Ok(())=>return,
                Err(e)=>Err(e),
            };
            me.with_account(epoch, |st, ev| {
                st.deleting_playlists.remove(&key);
                match result {
                    Ok(()) => {
                        // Older playlist-list / tracks requests may finish after deletion.
                        st.deleted_playlists.insert(key);
                        st.playlists.retain(|p| p.uid != key.uid || p.kind != key.kind);
                        st.playlist_tracks.remove(&key);
                        Self::set_error_locked(st, &me.events, "");
                        ev(LibraryEvent::Playlists(ListChange::Reset(st.playlists.clone())));
                        ev(LibraryEvent::PlaylistDeleted(key));
                        ev(LibraryEvent::Notice(format!("Плейлист «{title}» удалён")));
                        let _ = done.send(Ok(()));
                    }
                    Err(e) => {
                        let text = format!("Не удалось удалить плейлист: {}", short_reason(&e));
                        if hidden_by_server(&e){hide_unsupported_playlist(st,ev,key);}
                        Self::set_error_locked(st, &me.events, &text);
                        ev(LibraryEvent::Notice(text.clone()));
                        let _ = done.send(Err(text));
                    }
                }
            });
        });
        Some(result)
    }

    /// Создать плейлист (visibility "public") и, если передан трек, сразу добавить его (ревизия из ответа create).
    /// Затем перечитать список плейлистов. Notice «Плейлист «<title>» создан» (/«…» и трек добавлен).
    pub fn create_playlist(&self, owner: i64, title: String, track: Option<TrackItem>) -> Option<PlaylistResult> {
        let title = title.trim().to_owned();
        if title.is_empty() || title.chars().count() > 100 || title.chars().any(char::is_control) || track.as_ref().is_some_and(|t| ym_api::items::catalog_identity(t).is_none_or(|(_,album)|album.is_none()) || t.blocked()) {
            return None;
        }
        let Some((client, account)) = self.auth.session() else { return None };
        if account.uid != owner { return None; }
        let Some(me) = self.me.upgrade() else { return None };
        let Some(epoch) = self.epoch_for(account.uid) else { return None };
        let (done, result) = std::sync::mpsc::channel();
        self.playlists_work.run(async move {
            if !me.with_account(epoch, |_, _| {}) { return; }
            let created = match client.users_playlists_create(account.uid, &title, "public").await {
                Ok(playlist) => playlist,
                Err(e) => {
                    let text = format!("Не удалось создать плейлист: {}", short_reason(&e));
                    me.with_account(epoch, |st, ev| {
                        Self::set_error_locked(st, &me.events, &text);
                        ev(LibraryEvent::Notice(text.clone()));
                    });
                    let _ = done.send(Err(text));
                    return;
                }
            };
            if created.is_collective()||created.owner_uid().is_some_and(|uid|uid!=account.uid){
                let _=done.send(Err("Сервер не подтвердил обычный собственный плейлист".into()));return;
            }
            let name = created.title.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| title.clone());
            let mut notice = format!("Плейлист «{name}» создан");
            let mut item = PlaylistItem::from_playlist(&created);
            item.uid = account.uid;
            item.title = name;
            me.with_account(epoch, |st, _| Self::set_error_locked(st, &me.events, ""));
            if let Some(track) = track {
                if let Some(kind) = created.kind.filter(|kind| *kind > 0 && *kind != 3) {
                    if !me.with_account(epoch, |_, _| {}) { return; }
                    let key = PlaylistKey { uid: account.uid, kind };
                    match Self::insert_track(&client, key, created.revision, &track).await {
                        Ok(updated) => {
                            item.track_count = updated.track_count.unwrap_or_else(|| item.track_count + 1);
                            notice.push_str(" и трек добавлен");
                        }
                        Err(e) => {
                            let text = format!("Не удалось добавить трек: {}", short_reason(&e));
                            me.with_account(epoch, |st, _| Self::set_error_locked(st, &me.events, &text));
                            notice = format!("{notice}, но трек не добавлен: {}", short_reason(&e));
                        }
                    }
                } else {
                    notice.push_str(", но трек не добавлен: сервер не вернул идентификатор плейлиста");
                }
            }
            // Keep the confirmed new playlist reachable even if the follow-up list request fails.
            me.with_account(epoch, |st, ev| {
                if item.kind > 0 && item.kind != 3 {
                    let key = PlaylistKey { uid: account.uid, kind: item.kind };
                    st.deleted_playlists.remove(&key);
                    st.playlists.retain(|p| p.uid != key.uid || p.kind != key.kind);
                    st.playlists.insert(0, item);
                    ev(LibraryEvent::Playlists(ListChange::Reset(st.playlists.clone())));
                }
            });
            match client.users_playlists_list(account.uid).await {
                Ok(mut list) => {
                    // Creating a playlist must not drop previously liked ordinary playlists.
                    if let Ok(more)=client.favorite_playlists(account.uid).await{list.extend(more);}
                    let hidden=collective_keys(&list);
                    let items=ordinary_playlist_items(&list);
                    me.with_account(epoch, |st, ev| {
                        for key in hidden {
                            if st.playlist_tracks.remove(&key).is_some()||st.playlists.iter().any(|p|p.uid==key.uid&&p.kind==key.kind){
                                ev(LibraryEvent::PlaylistHidden(key));
                            }
                        }
                        st.playlists = items.into_iter().filter(|p| !st.deleted_playlists.contains(&PlaylistKey { uid: p.uid, kind: p.kind })).collect();
                        ev(LibraryEvent::Playlists(ListChange::Reset(st.playlists.clone())));
                    });
                }
                Err(e) => tracing::warn!("список плейлистов не обновился: {e}"),
            }
            me.with_account(epoch, |_, ev| ev(LibraryEvent::Notice(notice)));
            let _ = done.send(Ok(()));
        });
        Some(result)
    }

    async fn verify_and_insert(client:&YmClient,key:PlaylistKey,uid:i64,track:&TrackItem)->Result<Playlist,ApiError> {
        if uid!=key.uid||key.kind<=0||key.kind==3{return Err(ApiError::Decode("Можно изменять только собственные обычные плейлисты".into()));}
        Self::insert_track(client,key,None,track).await
    }

    async fn ordinary_revision(client:&YmClient,key:PlaylistKey)->Result<i64,ApiError>{
        let playlist=client.users_playlist(key.uid,key.kind).await?;
        require_ordinary(&playlist,key)?;
        playlist.revision.ok_or_else(||ApiError::Decode("Нет ревизии плейлиста".into()))
    }
    /// Вставка в начало с одним повтором при устаревшей ревизии.
    async fn insert_track(
        client: &YmClient,
        key: PlaylistKey,
        revision: Option<i64>,
        track: &TrackItem,
    ) -> Result<Playlist, ApiError> {
        let (track_id,album_id)=ym_api::items::catalog_identity(track).and_then(|(id,album)|Some((id,album?)))
            .ok_or_else(||ApiError::Decode("Нет точного ID трека и альбома".into()))?;
        let mut revision = match revision {
            Some(r) => r,
            None => Self::ordinary_revision(client,key).await?,
        };
        let mut retried = false;
        loop {
            let result = client
                .users_playlists_insert_track(key.uid, key.kind, revision, 0, track_id, album_id)
                .await;
            match result {
                Err(e) if !retried && is_stale_revision(&e) => {
                    retried = true;
                    revision = Self::ordinary_revision(client,key).await?;
                }
                other => return other,
            }
        }
    }

    fn track_added(&self, epoch: u64, key: PlaylistKey, playlist: &Playlist, track: TrackItem) {
        let mut title = playlist.title.clone().unwrap_or_default();
        self.with_account(epoch, |st, ev| {
            Self::set_error_locked(st, &self.events, "");
            if let Some(item) = st.playlists.iter_mut().find(|p| p.uid == key.uid && p.kind == key.kind) {
                item.track_count = playlist.track_count.unwrap_or(item.track_count + 1);
                if title.is_empty() {
                    title = item.title.clone();
                }
                ev(LibraryEvent::Playlists(ListChange::Reset(st.playlists.clone())));
            }
            if let Some(tracks) = st.playlist_tracks.get_mut(&key) {
                tracks.insert(0, track.clone());
                ev(LibraryEvent::PlaylistTracks { key, change: ListChange::Insert { at: 0, items: vec![track] } });
            }
            ev(LibraryEvent::Notice(format!("Добавлено в «{title}»")));
        });
    }

    /// Закреплённые волны: загрузка GET /pins после входа; seed вида "track:<id>", "artist:<id>".
    pub fn is_wave_pinned(&self, seed: &str) -> bool {
        lock(&self.state).pins.contains(seed)
    }

    pub fn pins_revision(&self) -> u64 {
        lock(&self.state).pins_revision
    }

    /// PUT /pin/wave; сразу меняет локальное состояние (PinsChanged), при ошибке — откат + Notice.
    pub fn pin_wave(&self, seed: String) {
        self.change_pin(seed, true);
    }

    /// DELETE /pin/wave; аналогично pin_wave.
    pub fn unpin_wave(&self, seed: String) {
        self.change_pin(seed, false);
    }

    fn change_pin(&self, seed: String, pin: bool) {
        if seed.is_empty() {
            return;
        }
        let Some((client, account)) = self.auth.session() else { return };
        let Some(epoch) = self.epoch_for(account.uid) else { return };
        let Some(me) = self.me.upgrade() else { return };
        self.playlists_work.run(async move {
            let mut changed = false;
            if !me.with_account(epoch, |st, ev| {
                changed = if pin { st.pins.insert(seed.clone()) } else { st.pins.remove(&seed) };
                if changed { st.pins_revision += 1; ev(LibraryEvent::PinsChanged); }
            }) || !changed { return; }
            let result = if pin { client.pin_wave(&seed).await.map(drop) } else { client.unpin_wave(&seed).await };
            me.with_account(epoch, |st, ev| match result {
                Ok(()) => ev(LibraryEvent::Notice(if pin { "Волна закреплена" } else { "Волна откреплена" }.to_owned())),
                Err(e) => {
                    if pin { st.pins.remove(&seed); } else { st.pins.insert(seed); }
                    st.pins_revision += 1;
                    ev(LibraryEvent::PinsChanged);
                    let action = if pin { "закрепить" } else { "открепить" };
                    ev(LibraryEvent::Notice(format!("Не удалось {action} волну: {e}")));
                }
            });
        });
    }

    // --- служебное -------------------------------------------------------

    fn emit(&self, event: LibraryEvent) {
        let _ = self.events.send(event);
    }

    /// Выполнить `f` над состоянием, если поколение не сменилось (вход/выход); false — ответ устарел.
    fn with_current(&self, epoch: u64, f: impl FnOnce(&mut State, &dyn Fn(LibraryEvent))) -> bool {
        let mut st = lock(&self.state);
        if st.generation != epoch || st.owner != self.auth.account().map(|a| a.uid)
            || st.auth_client.as_ref().is_some_and(|old| !self.auth.client().is_some_and(|new|old.same_session(&new))) {
            return false;
        }
        f(&mut st, &|e| self.emit(e));
        true
    }

    fn epoch_for(&self, uid: i64) -> Option<u64> {
        let st = lock(&self.state);
        (st.owner == Some(uid)).then_some(st.account_epoch)
    }

    fn with_account(&self, epoch: u64, f: impl FnOnce(&mut State, &dyn Fn(LibraryEvent))) -> bool {
        let mut st = lock(&self.state);
        if st.account_epoch != epoch || st.owner.is_none() || st.owner != self.auth.account().map(|a| a.uid)
            || st.auth_client.as_ref().is_some_and(|old| !self.auth.client().is_some_and(|new|old.same_session(&new))) {
            return false;
        }
        f(&mut st, &|e| self.emit(e));
        true
    }

    fn apply_like(&self, st: &mut State, track: &TrackItem, liked: bool) {
        st.sync_revision=None;
        let id=bare_id(&track.track_id);
        st.liked_refs.retain(|r|bare_id(r)!=id);
        st.liked_gaps.retain(|r,_|bare_id(r)!=id);
        st.liked_cache.retain(|t|bare_id(&t.track_id)!=id);
        if liked {
            st.liked_ids.insert(id.to_owned());
            st.liked_refs.insert(0,track.full_id());
            st.liked_cache.insert(0,track.clone());
            if !st.liked.iter().any(|t|bare_id(&t.track_id)==id){
                st.liked.insert(0,track.clone());
                self.emit(LibraryEvent::Liked(ListChange::Insert { at: 0, items: vec![track.clone()] }));
            }
        } else {
            st.liked_ids.remove(id);
            st.liked.retain(|t|bare_id(&t.track_id)!=id);
            self.emit(LibraryEvent::Liked(ListChange::Reset(st.liked.clone())));
        }
        st.likes_revision += 1;
        self.emit(LibraryEvent::LikesChanged);
    }

    fn failed(&self, epoch: u64, error: &ApiError, likes: bool) {
        let mut st = lock(&self.state);
        if st.generation != epoch || st.owner != self.auth.account().map(|a| a.uid)
            || st.auth_client.as_ref().is_some_and(|old| !self.auth.client().is_some_and(|new|old.same_session(&new))) {
            return;
        }
        if !likes && st.playlists_loading {
            st.playlists_loading = false;
            self.emit(LibraryEvent::Playlists(ListChange::Loading(false)));
        }
        if likes && st.liked_loading {
            st.liked_loading = false;
            self.emit(LibraryEvent::Liked(ListChange::Loading(false)));
        }
        Self::set_error_locked(&mut st, &self.events, &format!("Не удалось загрузить библиотеку: {error}"));
    }

    fn clear(&self) {
        let mut st = lock(&self.state);
        st.generation += 1;
        st.account_epoch += 1;
        st.owner = None;
        st.auth_client=None;
        st.sync_revision=None;
        st.liked_incomplete=false;
        st.liked_cache.clear();
        st.liked_refs.clear();
        st.liked_gaps.clear();
        st.playlists.clear();
        st.deleting_playlists.clear();
        st.deleted_playlists.clear();
        self.emit(LibraryEvent::Playlists(ListChange::Reset(Vec::new())));
        if st.playlists_loading {
            st.playlists_loading = false;
            self.emit(LibraryEvent::Playlists(ListChange::Loading(false)));
        }
        st.liked.clear();
        self.emit(LibraryEvent::Liked(ListChange::Reset(Vec::new())));
        if st.liked_loading {
            st.liked_loading = false;
            self.emit(LibraryEvent::Liked(ListChange::Loading(false)));
        }
        st.liked_ids.clear();
        st.likes_revision += 1;
        self.emit(LibraryEvent::LikesChanged);
        for (key, tracks) in st.playlist_tracks.iter_mut() {
            tracks.clear();
            self.emit(LibraryEvent::PlaylistTracks { key: *key, change: ListChange::Reset(Vec::new()) });
        }
        st.playlist_tracks.clear();
        if !st.pins.is_empty() {
            st.pins.clear();
            st.pins_revision += 1;
            self.emit(LibraryEvent::PinsChanged);
        }
    }

    fn set_error_locked(st: &mut State, events: &broadcast::Sender<LibraryEvent>, text: &str) {
        if st.error != text {
            st.error = text.to_owned();
            let _ = events.send(LibraryEvent::ErrorChanged);
        }
    }
}

/// Причина для короткого уведомления: сетевые ошибки reqwest длинные и с URL.
fn short_reason(e: &ApiError) -> String {
    match e {
        ApiError::Network(_) => "сервер Яндекса не ответил".to_owned(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn local_service() -> (Arc<LibraryService>, tokio::net::TcpListener) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let client = YmClient::with_config(Some("fixture".into()), ym_api::ClientConfig {
            base_url: base.clone(), oauth_url: base, ..Default::default()
        }).unwrap();
        let rt = Handle::current();
        let auth = AuthService::new(rt.clone(), ym_platform::TokenStore::file_only(
            std::env::temp_dir().join(format!("lunavo-test-{}", uuid::Uuid::new_v4()))
        ));
        auth.install_test_session(client, 12);
        let service = LibraryService::new(rt, auth);
        lock(&service.state).owner = Some(12);
        (service, listener)
    }

    async fn request_body(listener: &tokio::net::TcpListener) -> (String, String, tokio::net::TcpStream) {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
        let (socket, _) = tokio::time::timeout(std::time::Duration::from_secs(3), listener.accept()).await.unwrap().unwrap();
        let mut reader = BufReader::new(socket);
        let mut first = String::new();
        reader.read_line(&mut first).await.unwrap();
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            if line.trim().is_empty() { break; }
            if let Some(n) = line.to_lowercase().strip_prefix("content-length:") { length = n.trim().parse().unwrap(); }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).await.unwrap();
        (first, String::from_utf8(body).unwrap(), reader.into_inner())
    }

    async fn request(listener: &tokio::net::TcpListener) -> (String, tokio::net::TcpStream) {
        let (first, _, socket) = request_body(listener).await;
        (first, socket)
    }

    async fn respond_json(mut socket: tokio::net::TcpStream, status: &str, body: &str) {
        use tokio::io::AsyncWriteExt;
        let response = format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        socket.write_all(response.as_bytes()).await.unwrap();
    }

    async fn respond(mut socket: tokio::net::TcpStream, ok: bool) {
        use tokio::io::AsyncWriteExt;
        let (status, body) = if ok { ("200 OK", r#"{"result":"ok"}"#) }
            else { ("400 Bad Request", r#"{"error":{"name":"bad-request"}}"#) };
        let res = format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        socket.write_all(res.as_bytes()).await.unwrap();
    }

    async fn drain(queue: &SerialQueue) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        queue.run(async move { let _ = tx.send(()); });
        tokio::time::timeout(std::time::Duration::from_secs(3), rx).await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn quick_double_like_reaches_server_in_order() {
        let (lib, listener) = local_service().await;
        let t = TrackItem { track_id: "42".into(), ..Default::default() };
        lib.toggle_like(t.clone());
        lib.toggle_like(t);
        let (first, stream) = request(&listener).await;
        assert!(first.contains("/users/12/likes/tracks/add-multiple"));
        assert!(lib.is_liked("42"));
        respond_json(stream,"200 OK",r#"{"result":{"revision":8}}"#).await;
        let (second, stream) = request(&listener).await;
        assert!(second.contains("/users/12/likes/tracks/remove"));
        respond_json(stream,"200 OK",r#"{"result":{"revision":9}}"#).await;
        drain(&lib.likes_work).await;
        assert!(!lib.is_liked("42"));
    }

    #[tokio::test]
    async fn late_unlike_failure_does_not_restore_track_after_sign_out() {
        let (lib, listener) = local_service().await;
        lock(&lib.state).liked_ids.insert("42".into());
        lib.toggle_like(TrackItem { track_id: "42".into(), ..Default::default() });
        let (line, stream) = request(&listener).await;
        assert!(line.contains("/remove"));
        lib.auth.sign_out();
        respond(stream, false).await;
        drain(&lib.likes_work).await;
        assert!(!lib.is_liked("42"));
        assert!(lib.error_text().is_empty());
    }

    #[tokio::test]
    async fn confirmed_delete_sends_once_and_removes_only_after_success() {
        let (lib, listener) = local_service().await;
        let key = PlaylistKey { uid: 12, kind: 1100 };
        lock(&lib.state).playlists.push(PlaylistItem { uid: key.uid, kind: key.kind, ..Default::default() });
        lib.delete_playlist(key);
        lib.delete_playlist(key);
        let (line, stream) = request(&listener).await;
        assert!(line.contains("GET /users/12/playlists/1100"));
        respond_json(stream,"200 OK",r#"{"result":{"uid":12,"kind":1100,"collective":false}}"#).await;
        let (line, stream) = request(&listener).await;
        assert!(line.contains("POST /users/12/playlists/1100/delete"));
        assert_eq!(lib.playlists().len(), 1);
        respond(stream, true).await;
        drain(&lib.playlists_work).await;
        assert!(lib.playlists().is_empty());
    }

    #[tokio::test]
    async fn playlist_remove_resolves_identity_again_after_revision_conflict() {
        let (lib, listener) = local_service().await;
        let key = PlaylistKey { uid: 12, kind: 1100 };
        let track = TrackItem { track_id: "42".into(), album_id: "21".into(), ..Default::default() };
        let client = lib.auth.client().unwrap();
        let task = tokio::spawn(async move { LibraryService::remove_track(&client, key, &track, 0).await });
        let (first, stream) = request(&listener).await;
        assert!(first.contains("GET /users/12/playlists/1100"));
        respond_json(stream, "200 OK", r#"{"result":{"revision":1,"tracks":[{"id":"42","albumId":"99"},{"id":"42","albumId":"21"}]}}"#).await;
        let (first, body, stream) = request_body(&listener).await;
        assert!(first.contains("POST /users/12/playlists/1100/change"));
        let form = reqwest::Url::parse(&format!("http://fixture/?{body}")).unwrap();
        assert_eq!(form.query_pairs().find(|(k,_)| k == "revision").unwrap().1, "1");
        assert_eq!(form.query_pairs().find(|(k,_)| k == "diff").unwrap().1, r#"[{"op":"delete","from":1,"to":2}]"#);
        respond_json(stream, "409 Conflict", r#"{"error":{"name":"wrong-revision"}}"#).await;
        let (second, stream) = request(&listener).await;
        assert!(second.contains("GET /users/12/playlists/1100"));
        respond_json(stream, "200 OK", r#"{"result":{"revision":2,"tracks":[{"id":"42","albumId":"21"},{"id":"42","albumId":"99"}]}}"#).await;
        let (second, body, stream) = request_body(&listener).await;
        assert!(second.contains("POST /users/12/playlists/1100/change"));
        let form = reqwest::Url::parse(&format!("http://fixture/?{body}")).unwrap();
        assert_eq!(form.query_pairs().find(|(k,_)| k == "revision").unwrap().1, "2");
        assert_eq!(form.query_pairs().find(|(k,_)| k == "diff").unwrap().1, r#"[{"op":"delete","from":0,"to":1}]"#);
        respond_json(stream, "200 OK", r#"{"result":{"revision":3,"trackCount":1}}"#).await;
        assert_eq!(task.await.unwrap().unwrap().track_count, Some(1));
    }

    #[tokio::test]
    async fn playlist_mutations_cannot_target_another_account_or_reserved_list() {
        let (lib, listener) = local_service().await;
        let track = TrackItem { track_id: "42".into(), album_id: "21".into(), ..Default::default() };
        for key in [PlaylistKey { uid: 99, kind: 42 }, PlaylistKey { uid: 12, kind: 3 }, PlaylistKey { uid: 12, kind: 999 }] {
            if key.kind != 999 {
                lock(&lib.state).playlists.push(PlaylistItem { uid: key.uid, kind: key.kind, ..Default::default() });
            }
            assert!(!lib.can_edit_playlist(key));
            assert!(lib.add_to_playlist(track.clone(), key).is_none());
            assert!(lib.remove_from_playlist(track.clone(), key, 0).is_none());
            assert!(lib.delete_playlist(key).is_none());
        }
        assert!(lib.create_playlist(99, "Other account".into(), None).is_none());
        drain(&lib.playlists_work).await;
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), listener.accept()).await.is_err());
    }

    #[tokio::test]
    async fn collection_sync_revision_and_snapshot_commit_together() {
        let (lib,listener)=local_service().await;
        let client=lib.auth.client().unwrap();let svc=lib.clone();let c=client.clone();
        let task=tokio::spawn(async move{svc.load_liked(&c,12,0).await});
        let (first,body,socket)=request_body(&listener).await;assert!(first.contains("POST /collection/sync"));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap(),serde_json::json!({"likedTracks":{"allValuesRequired":true}}));
        respond_json(socket,"200 OK",r#"{"result":{"values":{"likedTracks":{"info":{"revision":8},"values":{"liked":[{"trackId":"42","albumId":"21"}],"disliked":[]}}}}}"#).await;
        assert_eq!(lock(&lib.state).sync_revision,None);
        let (first,socket)=request(&listener).await;assert!(first.contains("POST /tracks"));
        respond_json(socket,"200 OK",r#"{"result":[{"id":"42","title":"Fixture","albums":[{"id":"99","title":"Wrong"},{"id":"21","title":"Expected"}]}]}"#).await;
        task.await.unwrap().unwrap();assert_eq!(lock(&lib.state).sync_revision,Some(8));assert_eq!(lib.liked()[0].album,"Expected");
        let svc=lib.clone();let c=client.clone();let task=tokio::spawn(async move{svc.load_liked(&c,12,0).await});
        let (_,body,socket)=request_body(&listener).await;assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap(),serde_json::json!({"likedTracks":{"revision":8}}));
        respond_json(socket,"200 OK",r#"{"result":{"values":{"likedTracks":{"info":{"revision":8}}}}}"#).await;
        task.await.unwrap().unwrap();assert_eq!(lib.liked()[0].full_id(),"42:21");
        let svc=lib.clone();let task=tokio::spawn(async move{svc.load_liked(&client,12,0).await});
        let (_,socket)=request(&listener).await;respond_json(socket,"200 OK",r#"{"result":{"values":{"likedTracks":{"info":{"revision":9}}}}}"#).await;
        let (line,socket)=request(&listener).await;assert!(line.contains("GET /users/12/likes/tracks"));respond_json(socket,"200 OK",r#"{"result":{"library":{}}}"#).await;
        assert!(task.await.unwrap().is_err());assert_eq!(lock(&lib.state).sync_revision,Some(8));assert_eq!(lib.liked()[0].full_id(),"42:21");
    }

    #[tokio::test]
    async fn liked_hydration_reorders_matches_albums_and_keeps_partial_snapshot_retryable() {
        let (lib,listener)=local_service().await;
        let client=lib.auth.client().unwrap();let svc=lib.clone();let c=client.clone();
        let task=tokio::spawn(async move{svc.load_liked(&c,12,0).await});
        let (_,_,socket)=request_body(&listener).await;
        respond_json(socket,"200 OK",r#"{"result":{"values":{"likedTracks":{"info":{"revision":8},"values":{"liked":[{"trackId":"42","albumId":"21"},{"trackId":"42","albumId":"99"},{"trackId":"17","albumId":"7"}],"disliked":[]}}}}}"#).await;
        let (line,socket)=request(&listener).await;assert!(line.contains("POST /tracks"));
        respond_json(socket,"200 OK",r#"{"result":[{"id":"17","title":"B","albums":[{"id":"7"}]},{"id":"42","title":"A","albums":[{"id":"99","title":"Second"},{"id":"21","title":"First"}]}]}"#).await;
        task.await.unwrap().unwrap();assert_eq!(lib.liked().iter().map(TrackItem::full_id).collect::<Vec<_>>(),["42:21","42:99","17:7"]);
        assert_eq!(lock(&lib.state).sync_revision,Some(8));
        let svc=lib.clone();let c=client.clone();let task=tokio::spawn(async move{svc.load_liked(&c,12,0).await});
        let (_,_,socket)=request_body(&listener).await;
        // 17 removed; 42 only an alternate actual album; 18 omitted entirely.
        respond_json(socket,"200 OK",r#"{"result":{"values":{"likedTracks":{"info":{"revision":9},"values":{"liked":[{"trackId":"42","albumId":"21"},{"trackId":"18","albumId":"8"}],"disliked":[]}}}}}"#).await;
        let (_,socket)=request(&listener).await;
        respond_json(socket,"200 OK",r#"{"result":[{"id":"42","title":"A actual","albums":[{"id":"77"}]}]}"#).await;
        let (_,body,socket)=request_body(&listener).await;assert!(body.contains("track-ids=42%2C18"));
        respond_json(socket,"200 OK",r#"{"result":[]}"#).await;
        task.await.unwrap().unwrap();{
            let st=lock(&lib.state);assert_eq!(st.sync_revision,Some(8));assert!(st.liked_incomplete);assert_eq!(st.liked_refs,["42:21","18:8"]);assert!(st.liked_ids.contains("18")&&!st.liked_ids.contains("17"));assert_eq!(st.liked[0].full_id(),"42:21");assert_eq!(st.liked.len(),1);
        }
        // Unlike the retained exact model uses the original liked reference.
        lib.toggle_like(lib.liked()[0].clone());
        let (line,body,socket)=request_body(&listener).await;assert!(line.contains("/remove"));assert!(body.contains("42%3A21"));assert!(!body.contains("42%3A77"));
        respond_json(socket,"200 OK",r#"{"result":{"revision":10}}"#).await;drain(&lib.likes_work).await;assert!(!lib.is_liked("42"));
        let svc=lib.clone();let task=tokio::spawn(async move{svc.load_liked(&client,12,0).await});
        let (_,body,socket)=request_body(&listener).await;assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap(),serde_json::json!({"likedTracks":{"allValuesRequired":true}}));
        respond_json(socket,"200 OK",r#"{"result":{"values":{"likedTracks":{"info":{"revision":10},"values":{"liked":[],"disliked":[]}}}}}"#).await;
        task.await.unwrap().unwrap();let st=lock(&lib.state);assert_eq!(st.sync_revision,Some(10));assert!(st.liked.is_empty()&&st.liked_cache.is_empty()&&!st.liked_incomplete);
    }

    #[tokio::test]
    async fn liked_150_counts_only_exact_unavailability_and_keeps_order() {
        use serde_json::json;
        let (lib,listener)=local_service().await;
        let svc=lib.clone(); let client=lib.auth.client().unwrap();
        let task=tokio::spawn(async move{svc.load_liked(&client,12,0).await});
        let (line,_,socket)=request_body(&listener).await;
        assert!(line.contains(" /collection/sync "));
        let likes=(1..=150).map(|id|json!({"trackId":id,"albumId":11})).collect::<Vec<_>>();
        let snapshot=json!({"result":{"values":{"likedTracks":{"info":{"revision":9},"values":{"liked":likes,"disliked":[]}}}}});
        respond_json(socket,"200 OK",&snapshot.to_string()).await;
        let (line,_,socket)=request_body(&listener).await;assert!(line.contains(" /tracks "));
        let mut rows=(1..=142).rev().map(|id|json!({"id":id,"title":"Fixture","albums":[{"id":11}]})).collect::<Vec<_>>();
        for id in [144,145]{rows.push(json!({"id":id,"title":"Known unavailable","available":false,"albums":[{"id":11}]}));}
        rows.extend([json!({"id":"146:11","available":false}), json!({"id":"147:22","available":false}),
                     json!({"id":"148:22","title":"Wrong edition","albums":[{"id":11}]}),json!(null)]);
        respond_json(socket,"200 OK",&json!({"result":rows}).to_string()).await;
        let (line,body,socket)=request_body(&listener).await;
        assert!(line.contains(" /tracks "));assert!(body.contains("track-ids=143%2C147%2C148%2C149%2C150"));
        respond_json(socket,"200 OK",r#"{"result":[{"id":"143:11","title":"Recovered"}]}"#).await;
        task.await.unwrap().unwrap();
        let rows=lib.liked();
        assert_eq!(rows.iter().filter(|t|t.available).count(),143);
        assert_eq!(rows.len(),145); assert_eq!(rows[0].track_id,"1");
        assert_eq!(rows[142].full_id(),"143:11");assert_eq!(rows[144].title,"Known unavailable");
        assert!(!rows[144].available); assert!(lib.is_liked("150"));
        assert_eq!(lib.liked_total(),150);
        assert_eq!(lib.liked_notice().as_deref(),Some("Недоступно: 3 · Не удалось загрузить: 4"));
        assert!(lib.error_text().is_empty());
        assert!(tokio::time::timeout(std::time::Duration::from_millis(50),listener.accept()).await.is_err());
    }

    #[tokio::test]
    async fn failed_liked_batch_retries_the_original_references_once() {
        let (lib,listener)=local_service().await;
        let svc=lib.clone(); let client=lib.auth.client().unwrap();
        let task=tokio::spawn(async move{svc.load_liked(&client,12,0).await});
        let (_,_,socket)=request_body(&listener).await;
        respond_json(socket,"200 OK",r#"{"result":{"values":{"likedTracks":{"info":{"revision":9},"values":{"liked":[{"trackId":12,"albumId":1}],"disliked":[]}}}}}"#).await;
        // An invalid envelope simulates a failed lookup, not a negative availability flag.
        for i in 0..2 {
            let (line,body,socket)=request_body(&listener).await;
            assert!(line.contains(" /tracks ")); assert!(body.contains("track-ids=12%3A1"));
            let body=if i==0 {r#"{"result":{}}"#} else {r#"{"result":[{"id":"12:1","title":"Recovered"}]}"#};
            respond_json(socket,"200 OK",body).await;
        }
        task.await.unwrap().unwrap();
        assert_eq!(lib.liked()[0].full_id(),"12:1");assert!(lib.liked_notice().is_none());
        assert_eq!(lock(&lib.state).sync_revision,Some(9));
    }

    #[test]
    fn liked_identity_does_not_invent_editions_or_album_actions() {
        let model=|v:serde_json::Value| serde_json::from_value::<ym_api::models::Track>(v).unwrap();
        let bad_album=model(serde_json::json!({"id":"42","title":"Fixture","albums":[{"id":"unknown","title":"Bad album"}]}));
        let LikedMetadata::Playable(t)=liked_metadata("42",&[bad_album]) else {panic!()};
        assert_eq!(t.full_id(),"42"); assert!(t.album_id.is_empty() && t.album.is_empty());
        let other=model(serde_json::json!({"id":"42:99","title":"Wrong edition","available":false}));
        assert!(matches!(liked_metadata("42",&[other.clone()]),LikedMetadata::Missing));
        assert!(matches!(liked_metadata("42:21",&[other]),LikedMetadata::Missing));
    }

    #[test]
    fn legacy_liked_refs_normalize_composite_without_inventing_album() {
        for (json,expected) in [(r#"{"id":"42:21","albumId":"21"}"#,Some("42:21")),(r#"{"id":"42:21","albumId":"99"}"#,None),(r#"{"id":"42","albumId":"21"}"#,Some("42:21")),(r#"{"id":"42"}"#,Some("42"))] {
            let item:TrackShort=serde_json::from_str(json).unwrap();assert_eq!(legacy_liked_ref(&item).as_deref(),expected);
        }
    }

    #[test]
    fn only_ordinary_playlists_are_listed_and_foreign_normal_remains_read_only(){
        let list:Vec<Playlist>=serde_json::from_value(serde_json::json!([
            {"uid":12,"kind":10,"title":"own"},
            {"uid":12,"kind":11,"title":"sparse duplicate"},
            {"uid":12,"kind":11,"collective":true,"title":"joint own"},
            {"uid":99,"kind":12,"collective":true,"coauthors":[12],"title":"joint foreign"},
            {"uid":12,"kind":13,"coauthors":[99],"title":"joint sparse"},
            {"uid":99,"kind":14,"collective":false,"title":"liked public"}
        ])).unwrap();
        let items=ordinary_playlist_items(&list);
        assert_eq!(items.iter().map(|p|p.title.as_str()).collect::<Vec<_>>(),["own","liked public"]);
        let st=State{playlists:items,..Default::default()};
        assert!(editable(&st,12,PlaylistKey{uid:12,kind:10}));
        assert!(!editable(&st,12,PlaylistKey{uid:99,kind:14}));
        assert!(!editable(&st,12,PlaylistKey{uid:12,kind:11}));
    }

    #[tokio::test]
    async fn a_playlist_that_became_collective_is_never_mutated(){
        let (lib,listener)=local_service().await;let key=PlaylistKey{uid:12,kind:15};
        {let mut st=lock(&lib.state);st.playlists.push(PlaylistItem{uid:12,kind:15,..Default::default()});}
        let track=TrackItem{track_id:"42".into(),album_id:"21".into(),..Default::default()};
        let add=lib.add_to_playlist(track.clone(),key).unwrap();
        let (line,socket)=request(&listener).await;assert!(line.contains("GET /users/12/playlists/15"));
        respond_json(socket,"200 OK",r#"{"result":{"uid":12,"kind":15,"collective":true,"revision":3}}"#).await;
        drain(&lib.playlists_work).await;assert!(add.recv().unwrap().is_err());
        assert!(!lib.can_edit_playlist(key)&&lib.playlists().is_empty());
        lock(&lib.state).playlists.push(PlaylistItem{uid:12,kind:15,..Default::default()});
        let remove=lib.remove_from_playlist(track,key,0).unwrap();
        let (line,socket)=request(&listener).await;assert!(line.contains("GET /users/12/playlists/15"));
        respond_json(socket,"200 OK",r#"{"result":{"uid":12,"kind":15,"coauthors":[99],"revision":3}}"#).await;
        drain(&lib.playlists_work).await;assert!(remove.recv().unwrap().is_err());
        assert!(lib.playlists().is_empty());
        lock(&lib.state).playlists.push(PlaylistItem{uid:12,kind:15,..Default::default()});
        let delete=lib.delete_playlist(key).unwrap();
        let (line,socket)=request(&listener).await;assert!(line.contains("GET /users/12/playlists/15"));
        respond_json(socket,"200 OK",r#"{"result":{"uid":12,"kind":15,"collective":true}}"#).await;
        drain(&lib.playlists_work).await;assert!(delete.recv().unwrap().is_err());
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100),listener.accept()).await.is_err());
    }

    #[test]
    fn playlist_duplicate_occurrence_matches_the_selected_row() {
        let items: Vec<TrackShort> = serde_json::from_str(r#"[{"id":"42","albumId":"21"},{"id":"9"},{"id":"42","albumId":"21"}]"#).unwrap();
        let track = TrackItem { track_id: "42".into(), album_id: "21".into(), ..Default::default() };
        assert_eq!(playlist_track_index(&items, &track, 0), Some(0));
        assert_eq!(playlist_track_index(&items, &track, 1), Some(2));
        assert_eq!(playlist_track_index(&items, &track, 2), None);
    }

    #[test]
    fn feedback_names() {
        assert_eq!(FeedbackKind::Like.as_str(), "like");
        assert_eq!(FeedbackKind::Unlike.as_str(), "unlike");
        assert_eq!(FeedbackKind::Dislike.as_str(), "dislike");
    }

    #[test]
    fn playlist_key_id() {
        assert_eq!(PlaylistKey { uid: 12, kind: 1003 }.id(), "12:1003");
    }

    #[test]
    fn delete_only_existing_own_non_reserved_playlist() {
        let own = PlaylistKey { uid: 12, kind: 1003 };
        let foreign = PlaylistKey { uid: 15, kind: 1004 };
        let likes = PlaylistKey { uid: 12, kind: 3 };
        let mut st = State::default();
        for (key, title) in [(own, "Ночной маршрут"), (foreign, "Чужой"), (likes, "Мне нравится")] {
            st.playlists.push(PlaylistItem { uid: key.uid, kind: key.kind, title: title.into(), ..Default::default() });
        }
        assert_eq!(deletable_title(&st, 12, own), Some("Ночной маршрут"));
        assert_eq!(deletable_title(&st, 12, foreign), None);
        assert_eq!(deletable_title(&st, 12, likes), None);
        assert_eq!(deletable_title(&st, 12, PlaylistKey { uid: 12, kind: 444 }), None);
        st.deleting_playlists.insert(own);
        assert_eq!(deletable_title(&st, 12, own), None);
        st.deleting_playlists.clear();
        st.deleted_playlists.insert(own);
        assert_eq!(deletable_title(&st, 12, own), None);
        let same_kind_foreign = PlaylistKey { uid: 15, kind: own.kind };
        assert!(!st.deleted_playlists.contains(&same_kind_foreign));
        st.deleted_playlists.clear();
        st.playlists_loading = true;
        assert_eq!(deletable_title(&st, 12, own), None);
    }

    #[test]
    fn stale_revision() {
        let http = |status| ApiError::Http { status, code: String::new(), message: String::new() };
        assert!(is_stale_revision(&http(412)));
        assert!(is_stale_revision(&http(409)));
        assert!(!is_stale_revision(&http(500)));
        assert!(is_stale_revision(&ApiError::BadRequest {
            code: "wrong-revision".into(),
            message: "Wrong revision".into()
        }));
        assert!(!is_stale_revision(&ApiError::BadRequest { code: "validate".into(), message: "bad".into() }));
        assert!(!is_stale_revision(&ApiError::NotFound("x".into())));
    }

    #[test]
    fn bare_ids() {
        assert_eq!(bare_id("123:456"), "123");
        assert_eq!(bare_id("123"), "123");
        assert_eq!(bare_id(""), "");
    }
}
