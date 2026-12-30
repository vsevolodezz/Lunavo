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

/// Треки плейлиста в исходном порядке: у элементов без трека — дозапрошенные (по id).
fn merge_tracks(shorts: &[TrackShort], fetched: Vec<ym_api::models::Track>) -> Vec<TrackItem> {
    let fetched: HashMap<String, TrackItem> = fetched
        .iter()
        .map(TrackItem::from_track)
        .map(|item| (item.track_id.clone(), item))
        .collect();
    shorts
        .iter()
        .filter_map(|s| match &s.track {
            Some(track) => Some(TrackItem::from_track(track)),
            None => fetched.get(bare_id(&s.full_id())).cloned(),
        })
        .collect()
}

fn playlist_track_index(items: &[TrackShort], track: &TrackItem, occurrence: usize) -> Option<usize> {
    let identity = track.full_id();
    items.iter().enumerate().filter(|(_, item)| {
        let id = item.full_id();
        id == identity || ((id.is_empty() || id == track.track_id) && item.track.as_ref()
            .is_some_and(|embedded| TrackItem::from_track(embedded).full_id() == identity))
    }).nth(occurrence).map(|(index, _)| index)
}

#[derive(Default)]
struct State {
    generation: u64,
    account_epoch: u64,
    owner: Option<i64>,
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
        if lock(&self.state).owner != Some(uid) { self.clear(); }
        let epoch = {
            let mut st = lock(&self.state);
            st.owner = Some(uid);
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
                Ok(list) => {
                    let items: Vec<PlaylistItem> = list.iter().map(PlaylistItem::from_playlist).collect();
                    this.with_current(epoch, |st, ev| {
                        st.playlists = items.into_iter().filter(|p| !st.deleted_playlists.contains(&PlaylistKey { uid: p.uid, kind: p.kind })).collect();
                        st.playlists_loading = false;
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
        let shorts = client.users_likes_tracks(uid).await?;
        let ids: Vec<String> = shorts.iter().map(TrackShort::full_id).collect();
        let mut loaded = Vec::new();
        let progressive = lock(&self.state).liked.is_empty();
        for chunk in ids.chunks(CHUNK) {
            let tracks = client.tracks(chunk).await?;
            let items: Vec<_> = tracks.iter().map(TrackItem::from_track).collect();
            loaded.extend(items.iter().cloned());
            if !self.with_current(epoch, |st, ev| {
                if progressive {
                    st.liked.extend(items.iter().cloned());
                    st.liked_ids.extend(items.iter().map(|it| it.track_id.clone()));
                    ev(LibraryEvent::Liked(ListChange::Append(items)));
                    ev(LibraryEvent::LikesChanged);
                }
            }) { return Ok(()); }
        }
        self.with_current(epoch, |st, ev| {
            st.liked_ids = ids.iter().map(|i| bare_id(i).to_owned()).collect();
            st.liked = loaded;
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
                        Self::set_error_locked(st, &me.events, &format!("Не удалось загрузить плейлист: {}", short_reason(&e)));
                    });
                }
            }
        });
    }

    async fn fetch_playlist_tracks(client: &YmClient, key: PlaylistKey) -> Result<Vec<TrackItem>, ApiError> {
        let mut playlist = client.users_playlist(key.uid, key.kind).await?;
        let empty = playlist.tracks.as_ref().is_none_or(Vec::is_empty);
        if empty && playlist.track_count.unwrap_or(0) > 0 {
            // fetch_tracks_async: тот же плейлист от имени владельца
            let owner = playlist.owner.as_ref().and_then(|o| o.uid).unwrap_or(key.uid);
            playlist = client.users_playlist(owner, key.kind).await?;
        }
        let shorts = playlist.tracks.unwrap_or_default();
        let missing: Vec<String> = shorts.iter().filter(|s| s.track.is_none()).map(TrackShort::full_id).collect();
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
        if track.track_id.is_empty() {
            return;
        }
        let Some(me) = self.me.upgrade() else { return };
        let Some(epoch) = self.epoch_for(account.uid) else { return };
        self.likes_work.run(async move {
            let mut liked = false;
            if !me.with_account(epoch, |st, _| {
                liked = !st.liked_ids.contains(bare_id(&track.track_id));
                me.apply_like(st, &track, liked);
            }) { return; }
            let full_id = track.full_id();
            let result = if liked { client.users_likes_tracks_add(account.uid, &full_id).await }
                else { client.users_likes_tracks_remove(account.uid, &full_id).await };
            me.with_account(epoch, |st, ev| match result {
                Err(e) => {
                    me.apply_like(st, &track, !liked);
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
        if track.track_id.is_empty() { return; }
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
        if track.track_id.is_empty() || track.blocked() || !self.can_edit_playlist(key) {
            return None;
        }
        let Some(me) = self.me.upgrade() else { return None };
        let Some(epoch) = self.epoch_for(account.uid) else { return None };
        let (done, result) = std::sync::mpsc::channel();
        self.playlists_work.run(async move {
            let mut allowed = false;
            if !me.with_account(epoch, |st, _| {
                allowed = deletable_title(st, account.uid, key).is_some();
            }) || !allowed { return; }
            match Self::insert_track(&client, key, None, &track).await {
                Ok(playlist) => {
                    me.track_added(epoch, key, &playlist, track);
                    let _ = done.send(Ok(()));
                },
                Err(e) => {
                    let text = format!("Не удалось добавить трек: {}", short_reason(&e));
                    me.with_account(epoch, |st, ev| {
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
            st.owner == Some(account.uid) && deletable_title(&st, account.uid, key).is_some()
        })
    }

    pub fn remove_from_playlist(&self, track: TrackItem, key: PlaylistKey, occurrence: usize) -> Option<PlaylistResult> {
        let Some((client, account)) = self.auth.session() else { return None };
        if track.track_id.is_empty() || !self.can_edit_playlist(key) { return None; }
        let Some(me) = self.me.upgrade() else { return None };
        let Some(epoch) = self.epoch_for(account.uid) else { return None };
        let (done, result) = std::sync::mpsc::channel();
        self.playlists_work.run(async move {
            let mut allowed = false;
            if !me.with_account(epoch, |st, _| {
                allowed = deletable_title(st, account.uid, key).is_some();
            }) || !allowed { return; }
            match Self::remove_track(&client, key, &track, occurrence).await {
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
                        Self::set_error_locked(st, &me.events, &text);
                        ev(LibraryEvent::Notice(text.clone()));
                    });
                    let _ = done.send(Err(text));
                }
            }
        });
        Some(result)
    }

    async fn remove_track(client: &YmClient, key: PlaylistKey, track: &TrackItem, occurrence: usize) -> Result<Playlist, ApiError> {
        // The API deletes positions, not IDs. Re-read the current revision and resolve
        // the exact track again on conflict; never delete from a stale UI index.
        for retry in 0..=1 {
            let playlist = client.users_playlist(key.uid, key.kind).await?;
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
        self.can_edit_playlist(key)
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
            let result = client.users_playlists_delete(key.uid, key.kind).await;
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
        if title.is_empty() || title.chars().count() > 100 || title.chars().any(char::is_control) || track.as_ref().is_some_and(|t| t.track_id.is_empty() || t.blocked()) {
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
                Ok(list) => {
                    let items: Vec<PlaylistItem> = list.iter().map(PlaylistItem::from_playlist).collect();
                    me.with_account(epoch, |st, ev| {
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

    /// Вставка в начало с одним повтором при устаревшей ревизии.
    async fn insert_track(
        client: &YmClient,
        key: PlaylistKey,
        revision: Option<i64>,
        track: &TrackItem,
    ) -> Result<Playlist, ApiError> {
        let mut revision = match revision {
            Some(r) => r,
            None => client.users_playlist(key.uid, key.kind).await?.revision.unwrap_or(0),
        };
        let mut retried = false;
        loop {
            let result = client
                .users_playlists_insert_track(key.uid, key.kind, revision, 0, &track.track_id, &track.album_id)
                .await;
            match result {
                Err(e) if !retried && is_stale_revision(&e) => {
                    retried = true;
                    revision = client.users_playlist(key.uid, key.kind).await?.revision.unwrap_or(0);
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
        if st.generation != epoch || st.owner != self.auth.account().map(|a| a.uid) {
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
        if st.account_epoch != epoch || st.owner.is_none() || st.owner != self.auth.account().map(|a| a.uid) {
            return false;
        }
        f(&mut st, &|e| self.emit(e));
        true
    }

    fn apply_like(&self, st: &mut State, track: &TrackItem, liked: bool) {
        let id = track.track_id.clone();
        let row = st.liked.iter().position(|t| t.track_id == id);
        if liked {
            st.liked_ids.insert(bare_id(&id).to_owned());
            if row.is_none() {
                st.liked.insert(0, track.clone());
                self.emit(LibraryEvent::Liked(ListChange::Insert { at: 0, items: vec![track.clone()] }));
            }
        } else {
            st.liked_ids.remove(bare_id(&id));
            if let Some(at) = row {
                st.liked.remove(at);
                self.emit(LibraryEvent::Liked(ListChange::Remove { at, count: 1 }));
            }
        }
        st.likes_revision += 1;
        self.emit(LibraryEvent::LikesChanged);
    }

    fn failed(&self, epoch: u64, error: &ApiError, likes: bool) {
        let mut st = lock(&self.state);
        if st.generation != epoch || st.owner != self.auth.account().map(|a| a.uid) {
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
        respond(stream, true).await;
        let (second, stream) = request(&listener).await;
        assert!(second.contains("/users/12/likes/tracks/remove"));
        respond(stream, true).await;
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
