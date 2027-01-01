//! Isolated preview UI for verified account metadata APIs. Nothing executes
//! without a deliberate user action; every response is bound to the exact login.
use super::*;
use std::future::Future;
use ym_api::client::experiments_collection::{CloudHistory,FavoriteKind,HistoryEntry};
use ym_api::client::experiments_wave::{WaveRoom, WaveRoomDirectory};
use ym_api::{AlbumItem, ArtistItem, YmClient};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Hash)]
pub(super) enum Tab {
    #[default]
    Rooms,
    History,
    Favorites,
    ArtistDislikes,
    SavedFiles,
    Recommendations,
}
impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Rooms => "Совместная волна",
            Self::History => "История",
            Self::Favorites => "Альбомы и исполнители",
            Self::ArtistDislikes => "Не рекомендовать исполнителей",
            Self::SavedFiles => "Сохранённые файлы",
            Self::Recommendations => "Рекомендации",
        }
    }
}
#[derive(Default)]
pub(super) struct Experiment {
    scope: Option<YmClient>,
    request: Option<mpsc::Receiver<Result<Outcome, String>>>,
    pub(super) listen_origin:Option<(String,Page)>,
    note: String,
    error: String,
    rooms: Vec<WaveRoom>,
    unresolved_rooms: std::collections::HashSet<String>,
    rooms_loaded: bool,
    // Preserve known drafts across sparse directory summaries, in this session only.
    pending_ids: std::collections::HashSet<String>,
    own_invites: std::collections::HashSet<String>,
    last_invite: Option<(String, std::time::Instant)>,
    chooser_open: bool,
    create_room: bool,
    retry_invite: Option<String>, // transient; reset when the login changes
    rename_focus: bool,
    rename_room: Option<String>,
    leave_room: Option<String>,
    pub(super) cover_playlist: Option<PlaylistKey>,
    room_name: String,
    history: CloudHistory,
    history_loaded: bool,
    history_loading: bool,
    history_load_failed: bool,
    history_report_revision:u64,
    history_last_requested: Option<std::time::Instant>,
    albums: Vec<AlbumItem>,
    artists: Vec<ArtistItem>,
    favorites_loaded: bool,
    recommendation: Vec<TrackItem>,
    recommendation_loaded: bool,
    recommendation_title: String,
    pub(super) playlist: Option<PlaylistKey>,
    cover_path: String,
    local: Vec<TrackItem>,
    local_loaded: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HistoryNotice {
    Loading,
    LoadFailed,
    Empty,
    NoAvailableTracks,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoomAction {
    CheckAccess,
    Listen,
}
impl RoomAction {
    fn label(self) -> &'static str {
        match self {
            Self::CheckAccess => "Проверить доступ",
            Self::Listen => "Слушать",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoomAccess {
    Confirmed,
    NotEnabled,
    NotMember,
    MissingSeeds,
}
impl RoomAccess {
    fn from_room(room: &WaveRoom, uid: i64) -> Self {
        if !room.is_enabled() {
            Self::NotEnabled
        } else if !room.is_active_member(uid) {
            Self::NotMember
        } else if room.playable_seeds().is_none() {
            Self::MissingSeeds
        } else {
            Self::Confirmed
        }
    }
    fn message(self) -> &'static str {
        match self {
            Self::Confirmed => "Доступ подтверждён. Нажмите «Слушать», чтобы запустить волну.",
            Self::NotEnabled => "Яндекс Музыка не подтвердила доступность этой волны.",
            Self::NotMember => "Яндекс Музыка не подтвердила доступ для этого аккаунта.",
            Self::MissingSeeds => "Яндекс Музыка не прислала настройки волны.",
        }
    }
}

impl Experiment {
    fn bind_session(&mut self, now: Option<YmClient>) {
        let same = match (&self.scope, &now) {
            (Some(a), Some(b)) => a.same_session(b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            // Local files belong to the user on this computer, not the remote account.
            *self = Experiment {
                scope: now,
                ..Default::default()
            };
        }
    }
    pub(super) fn modal_open(&self)->bool {
        self.create_room || self.rename_room.is_some() || self.leave_room.is_some() || self.cover_playlist.is_some()
    }
    fn is_pending(&self, room: &WaveRoom) -> bool {
        room.status.as_deref() == Some("DRAFT") ||
            (room.status.is_none() && self.pending_ids.contains(&room.id))
    }
    fn can_copy_pending(&self, room: &WaveRoom, uid: i64) -> bool {
        uid>0 && self.is_pending(room) && !room.explicitly_inactive(uid)
            && room.owner.as_ref().and_then(|o|o.uid).map_or_else(
                || self.own_invites.contains(&room.id), |owner| owner==uid)
    }
    // A just-created invitation may be omitted from /wave/rooms before acceptance.
    // Keep only its URL source briefly in RAM: not a room, not access evidence.
    fn local_invite(&self) -> Option<&str> {
        self.last_invite.as_ref().filter(|(_, when)|when.elapsed()<Duration::from_secs(600))
            .map(|(id,_)|id.as_str())
    }
    fn observe_room_status(&mut self, room: &WaveRoom) {
        match room.status.as_deref() {
            Some("DRAFT") => {self.pending_ids.insert(room.id.clone());}
            Some(_) => {
                self.pending_ids.remove(&room.id);
                if self.last_invite.as_ref().is_some_and(|(id,_)|id==&room.id) {self.last_invite=None;}
            }
            None => {}
        }
    }
    fn accept_directory(&mut self, directory: WaveRoomDirectory, uid: i64) {
        self.rooms_loaded = true;
        self.rooms = directory.rooms;
        self.unresolved_rooms = directory.unresolved;
        let last=self.local_invite().map(str::to_owned);
        self.pending_ids.retain(|id| self.rooms.iter().find(|r| r.id==*id)
            .map_or_else(||last.as_ref()==Some(id),|r| matches!(r.status.as_deref(), None|Some("DRAFT"))));
        if self.last_invite.as_ref().is_some_and(|(id,_)| last.is_none() ||
            self.rooms.iter().any(|r|r.id==*id && (!matches!(r.status.as_deref(),None|Some("DRAFT"))
                || r.explicitly_inactive(uid) || r.owner.as_ref().and_then(|o|o.uid).is_some_and(|o|o!=uid)))) {self.last_invite=None;}
        self.pending_ids.extend(self.rooms.iter().filter(|r|r.status.as_deref()==Some("DRAFT")).map(|r|r.id.clone()));
        self.own_invites.retain(|id|self.rooms.iter().find(|r|r.id==*id).map_or_else(||last.as_ref()==Some(id),|r|r.status.as_deref()!=Some("DISABLED") && !r.explicitly_inactive(uid) && r.owner.as_ref().and_then(|o|o.uid).is_none_or(|o|o==uid)));
        if self.retry_invite.as_ref().is_some_and(|id| !self.own_invites.contains(id)) {self.retry_invite=None;}
        self.note.clear();
    }
    fn room_action(&self, room: &WaveRoom, uid: i64) -> Option<RoomAction> {
        if self.is_pending(room) || !room.is_candidate() || room.explicitly_inactive(uid) {
            return None;
        }
        let confirmed = !self.unresolved_rooms.contains(&room.id)
            && RoomAccess::from_room(room, uid) == RoomAccess::Confirmed;
        Some(if confirmed { RoomAction::Listen } else { RoomAction::CheckAccess })
    }

    fn copy_invite(&mut self, id: &str, write: impl FnOnce(String) -> bool) -> &'static str {
        use crate::wave_invite::{copy_created_invite, CopyNotice};
        let result = copy_created_invite(id, write);
        self.retry_invite = (result == CopyNotice::ClipboardUnavailable).then(|| id.to_owned());
        result.message()
    }

    fn apply_room_check(&mut self, mut room: WaveRoom, access: RoomAccess, uid: i64) {
        self.observe_room_status(&room);
        if access == RoomAccess::Confirmed || !room.is_candidate() || room.explicitly_inactive(uid) {
            self.unresolved_rooms.remove(&room.id);
        } else {
            self.unresolved_rooms.insert(room.id.clone());
        }
        if let Some(old) = self.rooms.iter_mut().find(|r| r.id == room.id) {
            if room.name.as_deref().is_none_or(|name|name.trim().is_empty()) {
                room.name = old.name.clone();
            }
            *old = room;
        }
        self.note = access.message().into();
    }

    fn history_refresh_due(&self, now: std::time::Instant, revision: u64) -> bool {
        self.request.is_none()
            && !self.history_loading
            && (revision != self.history_report_revision
                || self.history_last_requested.is_none_or(|last| {
                    now.saturating_duration_since(last) >= Duration::from_secs(30)
                }))
    }

    // Network reports and readback are internal diagnostics. Only a genuine
    // history-fetch error, loading state or ordinary empty state is user-facing.
    fn history_notice(&self, has_visible_rows: bool) -> Option<HistoryNotice> {
        if self.history_loading {
            // Periodic refreshes should leave the existing list visually stable.
            return (!has_visible_rows).then_some(HistoryNotice::Loading);
        }
        if self.history_load_failed {
            return Some(HistoryNotice::LoadFailed);
        }
        if self.history_loaded && !has_visible_rows {
            return Some(if self.history.total() == 0 {
                HistoryNotice::Empty
            } else {
                HistoryNotice::NoAvailableTracks
            });
        }
        None
    }
    pub(super) fn smoke_sparse() -> Self {
        let mut e=Self::smoke(Tab::Rooms);
        e.rooms=vec![
          WaveRoom {id: "fixture-room".into(), name: Some("Вечерняя музыка для длинной поездки".into()),status:Some("ENABLED".into()),..Default::default()},
          WaveRoom {id: "fixture-second".into(),name:Some("Вечерняя музыка для спокойного отдыха".into()),..Default::default()},
        ];
        e.unresolved_rooms=e.rooms.iter().map(|r|r.id.clone()).collect();
        e
    }
    pub(super) fn smoke_room_dialog(scenario:&str)->Self {
        let mut e=Self::smoke(Tab::Rooms);
        match scenario {
           "api-rename"=>{e.rename_room=Some("fixture-room".into());e.room_name="Вечер с друзьями".into();e.rename_focus=true;}
           "api-create"=>e.create_room=true,
           "api-leave"=>e.leave_room=Some("fixture-room".into()),
           _=>{}
        }
        e
    }
    pub(super) fn smoke_history_partial()->Self {
        let mut fixture=Self::smoke(Tab::History);
        let mut first=fixture.history.entries[0].track.clone().unwrap();first.track_id="101".into();first.album_id="201".into();
        let mut second=first.clone();second.track_id="102".into();second.album_id.clear();second.title="Огни у реки".into();
        fixture.history=CloudHistory{entries:vec![HistoryEntry{reference:"101:201".into(),track:Some(first),unavailable:false},HistoryEntry{reference:"102".into(),track:Some(second),unavailable:false},HistoryEntry{reference:"103:203".into(),track:None,unavailable:true}],partial_count:1,invalid_count:0};
        fixture
    }
    pub(super) fn smoke_saved_files()->Self {
        let mut fixture=Self::smoke(Tab::SavedFiles);
        fixture.local_loaded=true;
        fixture.local=vec![TrackItem{track_id:"offline-fixture.wav".into(),title:"Сохранённый тестовый файл".into(),available:true,..Default::default()}];
        fixture
    }
    pub(super) fn smoke(_tab: Tab) -> Self {
        let room:WaveRoom=serde_json::from_value(serde_json::json!({"id":"fixture-room","name":"Вечер с друзьями","status":"ENABLED","owner":{"uid":12,"name":"Локальный тест","status":"ACTIVE"},"members":[{"uid":12,"name":"Локальный тест","status":"ACTIVE"},{"uid":13,"name":"Алина","status":"ACTIVE"}],"wave":{"name":"Вечерняя волна","seeds":["user:fixture1","user:fixture2"]}})).unwrap();
        let mut second = room.clone();
        second.id = "fixture-second".into();
        second.name = Some("Музыка в дороге".into());
        second.members[1].name = Some("Максим".into());
        second.members[1].uid = Some(14);
        let mut draft = room.clone();
        draft.id = "fixture-draft".into();
        draft.name = Some("Новая волна".into());
        draft.status = Some("DRAFT".into());
        draft.members.truncate(1);
        draft.wave = None;
        let track = TrackItem {
            track_id: "test-1".into(),
            title: "Ночной трамвай".into(),
            artists: "Тестовый исполнитель".into(),
            album: "Локальный альбом".into(),
            duration_ms: 212000,
            available: true,
            ..Default::default()
        };
        Self {
            rooms: vec![room, second, draft],
            rooms_loaded: true,
            history: CloudHistory{entries:vec![HistoryEntry{reference:"test-1".into(),track:Some(track.clone()),unavailable:false}],..Default::default()},
            history_loaded: true,
            albums: vec![AlbumItem {
                album_id: "101".into(),
                title: "Вечерний маршрут".into(),
                artists: "Тестовый исполнитель".into(),
                ..Default::default()
            }],
            artists: vec![ArtistItem {
                artist_id: "102".into(),
                name: "Тестовый исполнитель".into(),
                ..Default::default()
            }],
            favorites_loaded: true,
            recommendation: vec![track],
            recommendation_loaded: true,
            playlist: Some(PlaylistKey { uid: 12, kind: 15 }),
            recommendation_title: "Рекомендации к плейлисту".into(),
            ..Default::default()
        }
    }
}
enum RoomChange {
    Created(WaveRoom),
    Renamed(WaveRoom),
}

impl RoomChange {
    // Only the explicit create result reaches the clipboard. All other room
    // operations (especially rename, GET access checks and refresh) leave it alone.
    fn apply(self, state: &mut Experiment, write: impl FnOnce(String) -> bool) -> Option<&'static str> {
        let (room, notice) = match self {
            Self::Created(room) => {
                if matches!(room.status.as_deref(), None|Some("DRAFT")) {
                    state.pending_ids.insert(room.id.clone());
                    state.last_invite=Some((room.id.clone(),std::time::Instant::now()));
                }
                state.own_invites.insert(room.id.clone());
                let message = state.copy_invite(&room.id, write);
                (room, Some(message))
            }
            Self::Renamed(room) => (room, None),
        };
        state.observe_room_status(&room);
        state.unresolved_rooms.remove(&room.id);
        state.rooms.retain(|other| other.id != room.id);
        state.rooms.insert(0, room);
        state.note.clear();
        notice
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingAction { Copy, Leave }

fn pending_invite_row(ui: &mut Ui, index: Option<usize>, can_copy: bool, can_leave: bool, ready: bool) -> Option<PendingAction> {
    let mut action=None;
    ui.horizontal_wrapped(|ui| {
        ui.strong(index.map_or_else(||"Приглашение".to_owned(),|i|format!("Приглашение {i}")));
        ui.weak("Ожидает принятия");
        if can_copy && ui.add_enabled(ready,Button::new("Скопировать ссылку")).clicked() {action=Some(PendingAction::Copy);}
        if can_leave && ui.add_enabled(ready,Button::new("Покинуть…")).clicked() {action=Some(PendingAction::Leave);}
    });
    action
}

fn write_invite_clipboard(link: String) -> bool {
    arboard::Clipboard::new().and_then(|mut board| board.set_text(link)).is_ok()
}

async fn create_wave_room(client: YmClient) -> Result<Outcome, String> {
    let room = client.wave_room_create().await
        .map_err(|_| "Яндекс Музыка не подтвердила создание волны. Ссылка не скопирована.".to_owned())?;
    Ok(Outcome::RoomChange(RoomChange::Created(room)))
}

enum Outcome {
    Rooms(WaveRoomDirectory),
    RoomChange(RoomChange),
    RoomChecked(WaveRoom, RoomAccess, i64),
    PlayRoom(WaveRoom),
    Left(String),
    History(CloudHistory,u64),
    Favorites(Vec<AlbumItem>, Vec<ArtistItem>),
    FavoriteChanged(FavoriteKind),
    Recommendations(PlaylistKey, Vec<TrackItem>),
    CoverChanged,
}

// Both explicit actions begin with the same fresh, account-scoped GET.
// Only a click on "Слушать" can return the playback outcome.
async fn fetch_room_action(
    client: YmClient, uid: i64, id: String, action: RoomAction,
) -> Result<Outcome, String> {
    let room = client.wave_room(&id).await.map_err(|error| {
        match error {
            ym_api::ApiError::Unauthorized(_) | ym_api::ApiError::NoToken =>
                "Не удалось подтвердить доступ. Проверьте вход в аккаунт.",
            ym_api::ApiError::NotFound(_) =>
                "Совместная волна не найдена или недоступна.",
            _ if action == RoomAction::CheckAccess =>
                "Не удалось проверить доступ. Попробуйте ещё раз.",
            _ => "Не удалось открыть совместную волну.",
        }.to_owned()
    })?;
    checked_room_outcome(room, uid, action)
}

fn checked_room_outcome(room: WaveRoom, uid: i64, action: RoomAction) -> Result<Outcome, String> {
    let access = RoomAccess::from_room(&room, uid);
    match action {
        RoomAction::CheckAccess => Ok(Outcome::RoomChecked(room, access, uid)),
        RoomAction::Listen if access == RoomAccess::Confirmed => Ok(Outcome::PlayRoom(room)),
        RoomAction::Listen => Ok(Outcome::RoomChecked(room,access,uid)),
    }
}

async fn ensure_ordinary_playlist(client:&YmClient,key:PlaylistKey)->Result<(),String>{
    let p=client.users_playlist(key.uid,key.kind).await.map_err(|_|"Не удалось подтвердить обычный плейлист".to_owned())?;
    if p.is_collective()||!p.matches_identity(key.uid,key.kind){
        return Err("Совместные или недоступные плейлисты не поддерживаются".into());
    }
    Ok(())
}

// The quick chooser must stay usable in short windows. If neither anchor side
// has room, constrain it to the full safe viewport instead of clipping actions.
fn chooser_geometry(screen:Rect,anchor:Rect)->(f32,Pos2,Align2,f32){
    let safe=screen.shrink(8.);
    let width=safe.width().min(408.).max(40.);
    let x=anchor.left().clamp(safe.left(),(safe.right()-width).max(safe.left()));
    let below=(safe.bottom()-anchor.bottom()-7.).max(0.);
    let above=(anchor.top()-safe.top()-7.).max(0.);
    let reserve=108_f32; // frame, header, fixed footer and spacing
    let min_panel=reserve+40.;
    let (pos,pivot,budget)=if below>=above&&below>=min_panel{
        (pos2(x,anchor.bottom()+7.),Align2::LEFT_TOP,below)
    }else if above>=min_panel{
        (pos2(x,anchor.top()-7.),Align2::LEFT_BOTTOM,above)
    }else{(pos2(x,safe.top()),Align2::LEFT_TOP,safe.height())};
    (width,pos,pivot,(budget-reserve).clamp(12.,290.))
}

fn cover_bytes(path: &str) -> Result<(Vec<u8>, bool), String> {
    use std::{io::Cursor, path::Path};
    let path = Path::new(path);
    if !path.is_absolute() || path.to_string_lossy().starts_with("\\\\") {
        return Err("Укажите абсолютный путь к локальному изображению".into());
    }
    let m = std::fs::symlink_metadata(path).map_err(|_| "Файл недоступен")?;
    if !m.file_type().is_file() || m.len() == 0 || m.len() > 20 * 1024 * 1024 {
        return Err("Нужен обычный PNG или JPEG до 20 МБ".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "Не удалось прочитать изображение")?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("Изображение слишком большое".into());
    }
    let format = image::guess_format(&bytes).map_err(|_| "Некорректное изображение")?;
    if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
        return Err("Выберите PNG или JPEG".into());
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader
        .decode()
        .map_err(|_| "Изображение повреждено или слишком большое")?
        .thumbnail(2048, 2048);
    // Re-encode user-selected image; no EXIF/private pathname sent to server.
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, format)
        .map_err(|_| "Не удалось подготовить обложку")?;
    Ok((out.into_inner(), format == image::ImageFormat::Png))
}

impl App {
    pub(super) fn open_experiment(&mut self, tab: Tab) {
        self.go(Page::Feature(tab));
        self.exp_scope();
        self.experimental.chooser_open=false;
        self.experimental.error.clear();
        self.experimental.note.clear();
        // Saved recordings are independent of history and the authenticated account.
        if tab==Tab::SavedFiles && !self.smoke {
            self.experimental.local_loaded=false;
        }
        self.exp_load_tab(tab);
        if tab==Tab::ArtistDislikes {self.load_artist_taste(true);}
    }
    pub(super) fn experimental_request_busy(&self)->bool { self.experimental.request.is_some() }
    pub(super) fn artist_dislike_confirmed(&mut self,id:&str,disliked:bool) {
        if disliked {self.experimental.artists.retain(|a|a.artist_id!=id);}
        // Adding a dislike removes the artist like on the server; do not restore
        // a like on undo. Re-read favorite state when needed.
        self.experimental.favorites_loaded=false;
    }
    fn load_rooms(&mut self) {
        let auth=self.s.auth.clone();
        self.exp_request(move|c,uid|async move{
            Ok(Outcome::Rooms(c.wave_room_directory(uid, || auth.client().is_some_and(|live|live.same_session(&c))).await.map_err(|_|"Не удалось загрузить совместные волны".to_owned())?))
        });
    }
    fn refresh_history_if_due(&mut self) {
        self.exp_scope();
        if self.smoke || self.s.auth.account().is_none() {
            return;
        }
        let revision = self.s.history_report_status().progress_revision;
        let now = std::time::Instant::now();
        if !self.experimental.history_refresh_due(now, revision) {
            return;
        }
        let auth = self.s.auth.clone();
        self.exp_request(move|c,uid|async move{
            Ok(Outcome::History(c.cloud_history_scoped(uid,||auth.client().is_some_and(|live|live.same_session(&c))).await.map_err(|_|"Не удалось обновить историю Яндекс Музыки.".to_owned())?,revision))
        });
        self.experimental.history_loading = self.experimental.request.is_some();
        if self.experimental.history_loading {
            self.experimental.history_report_revision = revision;
            self.experimental.history_last_requested = Some(now);
            self.experimental.history_load_failed = false;
        }
    }
    fn exp_load_tab(&mut self, tab: Tab) {
        if self.smoke || self.s.auth.account().is_none() || self.experimental.request.is_some() {
            return;
        }
        match tab {
            Tab::Rooms if !self.experimental.rooms_loaded => self.load_rooms(),
            Tab::Favorites if !self.experimental.favorites_loaded => self.load_favorites(),
            _ => {}
        }
    }
    fn exp_scope(&mut self) {
        self.experimental.bind_session(self.s.auth.client());
    }
    fn exp_request<F, Fut>(&mut self, f: F)
    where
        F: FnOnce(YmClient, i64) -> Fut + Send + 'static,
        Fut: Future<Output = Result<Outcome, String>> + Send + 'static,
    {
        self.exp_scope();
        if self.smoke || self.experimental.request.is_some() {
            return;
        }
        let Some((client, account)) = self.s.auth.session() else {
            self.experimental.error = "Войдите в аккаунт Яндекс".into();
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.experimental.request = Some(rx);
        self.experimental.error.clear();
        self.experimental.note.clear();
        let auth = self.s.auth.clone();
        let guard = client.clone();
        tokio::spawn(async move {
            if !auth.client().is_some_and(|c| c.same_session(&guard)) {
                return;
            }
            let r = f(client, account.uid).await;
            if auth.client().is_some_and(|c| c.same_session(&guard)) {
                let _ = tx.send(r);
            }
        });
    }
    pub(super) fn poll_experiments(&mut self, ctx: &Context) {
        self.exp_scope();
        if self.page!=Page::Wave {self.experimental.chooser_open=false;}
        let Some(r) = &self.experimental.request else {
            return;
        };
        let result = match r.try_recv() {
            Ok(x) => x,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            Err(_) => Err("Запрос прерван; обновите данные".into()),
        };
        self.experimental.request = None;
        let listen_origin=self.experimental.listen_origin.take();
        let history_request = std::mem::take(&mut self.experimental.history_loading);
        match result {
            Err(_) if history_request => self.experimental.history_load_failed = true,
            Err(e) => self.experimental.error = e,
            Ok(out) => match out {
                Outcome::Rooms(rooms) => {
                    let uid=self.member_uid();
                    self.experimental.accept_directory(rooms,uid);
                }
                Outcome::RoomChange(change) => {
                    // This completion runs on the UI thread after exp_scope()
                    // discarded any result channel belonging to an older login.
                    if let Some(message) = change.apply(&mut self.experimental, write_invite_clipboard) {
                        self.toast = Some((std::time::Instant::now(), message.into()));
                    }
                }
                Outcome::RoomChecked(room, access, uid) => {
                    // Read-only: update only the visible directory, never the player.
                    self.experimental.apply_room_check(room, access, uid);
                }
                Outcome::PlayRoom(room) => {
                    self.experimental.observe_room_status(&room);
                    self.experimental.unresolved_rooms.remove(&room.id);
                    if let Some(old)=self.experimental.rooms.iter_mut().find(|r|r.id==room.id){*old=room.clone();}
                    if listen_origin.as_ref().is_some_and(|(id,page)|id==&room.id && page==&self.page) { self.s.wave.play_room(&room); }
                    self.experimental.note.clear()
                }
                Outcome::Left(id) => {
                    self.s.wave.leave_room(&id);
                    if self.experimental.retry_invite.as_ref() == Some(&id) { self.experimental.retry_invite = None; }
                    if self.experimental.last_invite.as_ref().is_some_and(|(last,_)|last==&id) { self.experimental.last_invite=None; }
                    self.experimental.own_invites.remove(&id);
                    self.experimental.pending_ids.remove(&id);
                    self.experimental.rooms.retain(|r| r.id != id);
                    self.experimental.unresolved_rooms.remove(&id);
                    self.experimental.note = "Выход из комнаты подтверждён сервером".into()
                }
                Outcome::History(mut history,revision) => {
                    if let Some(client)=&self.experimental.scope{self.s.observe_cloud_history(client,&history,revision);}
                    history.retain_known_models(&self.experimental.history);
                    self.experimental.history = history;
                    self.experimental.history_load_failed = false;
                    self.experimental.history_loaded = true
                }
                Outcome::Favorites(albums, artists) => {
                    self.experimental.albums = albums;
                    self.experimental.artists = artists;
                    self.experimental.favorites_loaded = true
                }
                Outcome::FavoriteChanged(kind) => {
                    if kind==FavoriteKind::Artist {self.invalidate_artist_taste();}
                    self.experimental.note = "Избранное обновлено".into();
                    self.toast = Some((std::time::Instant::now(), "Избранное обновлено".into()));
                    self.experimental.favorites_loaded = false;
                    self.load_favorites();
                }
                Outcome::Recommendations(key, rows) => {
                    if self.experimental.playlist == Some(key) {
                        self.experimental.recommendation =
                            rows.into_iter().filter(|r| !r.blocked()).collect();
                        self.experimental.recommendation_loaded = true;
                        self.experimental.recommendation_title = "Рекомендации к плейлисту".into();
                    }
                }
                Outcome::CoverChanged => {
                    self.experimental.note = "Обложка обновлена".into();
                    self.s.library.refresh()
                }
            },
        }
    }
    fn load_favorites(&mut self) {
        if self.artist_taste_busy(){return;}
        self.exp_request(|c, uid| async move {
            let (a, b) = tokio::join!(c.favorite_albums(uid), c.favorite_artists(uid));
            Ok(Outcome::Favorites(
                a.map_err(|e| e.to_string())?,
                b.map_err(|e| e.to_string())?,
            ))
        });
    }
    pub(super) fn favorite_entity(&mut self, kind: FavoriteKind, id: String, liked: bool) {
        if kind==FavoriteKind::Artist&&self.artist_taste_busy(){return;}
        self.exp_request(move |c, uid| async move {
            c.set_favorite_entity(uid, kind, &id, liked)
                .await
                .map_err(|e| e.to_string())?;
            Ok(Outcome::FavoriteChanged(kind))
        });
    }
    pub(super) fn favorite_controls(&mut self, ui: &mut Ui, kind: FavoriteKind, id: &str) {
        if self.s.auth.account().is_none() {
            return;
        }
        if !self.experimental.favorites_loaded && self.experimental.error.is_empty() {
            self.load_favorites();
        }
        let liked = match kind {
            FavoriteKind::Album => self.experimental.albums.iter().any(|a| a.album_id == id),
            FavoriteKind::Artist => self.experimental.artists.iter().any(|a| a.artist_id == id),
        };
        let ready = self.experimental.request.is_none() && self.experimental.favorites_loaded
            && (kind!=FavoriteKind::Artist||!self.artist_taste_busy());
        if ui
            .add_enabled(
                ready,
                Button::new(heart(liked, 21.).color(if liked {
                    self.p.accent
                } else {
                    self.p.ink
                }))
                .min_size(vec2(38., 38.)),
            )
            .on_hover_text(if liked {
                "Убрать из избранного"
            } else {
                "В избранное"
            })
            .clicked()
        {
            self.favorite_entity(kind, id.to_owned(), !liked);
        }

        if !self.experimental.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.experimental.error);
        }
    }
    fn feature_status(&mut self, ui: &mut Ui) {
        if self.experimental.request.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak("Загрузка…");
            });
        }
        if !self.experimental.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.experimental.error);
        }
        if !self.experimental.note.is_empty() {
            ui.weak(&self.experimental.note);
        }
    }
    fn signed_in(&mut self, ui: &mut Ui) -> bool {
        if self.smoke || self.s.auth.account().is_some() {
            return true;
        }
        ui.add_space(12.);
        ui.label("Войдите в Яндекс Музыку");
        if ui.button("Войти").clicked() {
            self.tab = 3;
            self.go(Page::Settings);
        }
        false
    }
    fn member_uid(&self) -> i64 {
        if self.smoke {
            12
        } else {
            self.s.auth.account().map(|a| a.uid).unwrap_or_default()
        }
    }
    fn request_room(&mut self, id: String, action: RoomAction) {
        // A fresh failed GET must revoke stale Listen affordance, without ever starting playback.
        self.experimental.unresolved_rooms.insert(id.clone());
        self.experimental.note.clear();
        let selected=id.clone();
        let free=self.experimental.request.is_none();
        self.exp_request(move |client, uid| fetch_room_action(client, uid, id, action));
        if free && action==RoomAction::Listen && self.experimental.request.is_some(){
            self.experimental.listen_origin=Some((selected,self.page));
        }
    }
    pub(super) fn shared_wave_menu(&mut self, ui: &mut Ui) {
        let button = ui.button("Совместная волна");
        let anchor = button.rect;
        let ctx = ui.ctx().clone();
        if self.smoke {
            ctx.data_mut(|d| d.insert_temp(Id::new("api-chooser-anchor"), anchor.center()));
        }
        if button.clicked() {
            self.experimental.chooser_open = !self.experimental.chooser_open;
            if self.experimental.chooser_open && !self.smoke
                && self.s.auth.account().is_some() && self.experimental.request.is_none()
                && !self.experimental.rooms_loaded {
                self.experimental.error.clear();
                self.experimental.note.clear();
                self.load_rooms();
            }
        }
        if !self.experimental.chooser_open {
            if self.experimental.request.is_some() {ui.spinner();}
            if !self.experimental.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.experimental.error);
            }
            return;
        }
        let screen = ctx.screen_rect();
        let (width,pos,pivot,available_h)=chooser_geometry(screen,anchor);
        let uid=self.member_uid();
        let rooms: Vec<_> = self.experimental.rooms.iter().filter(|r|r.is_candidate()&&!self.experimental.is_pending(r)).cloned().collect();
        let p=self.p;
        let popup=Area::new(Id::new("shared-wave-chooser-panel"))
            .order(Order::Foreground).pivot(pivot).fixed_pos(pos).constrain_to(screen.shrink(8.)).fade_in(false).show(&ctx,|ui|{
            Frame::new().fill(p.panel).corner_radius(20).stroke(Stroke::new(1_f32,p.high))
                .inner_margin(12).show(ui,|ui|{
                ui.set_width(width-24.);ui.set_max_width(width-24.);
                ui.spacing_mut().item_spacing=vec2(6.,5.);
                ui.horizontal(|ui|{
                    ui.label(RichText::new("Выберите волну").font(dock_font(18.,true)));
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        let ready=self.experimental.request.is_none()&&(self.smoke||self.s.auth.account().is_some());
                        let r=ui.add_enabled(ready,Button::new(RichText::new("↻").size(21.).color(p.muted)).frame(false).min_size(vec2(34.,30.)));
                        r.widget_info(||WidgetInfo::labeled(WidgetType::Button,ready,"Обновить список"));
                        if r.on_hover_text("Обновить список").clicked(){self.load_rooms();}
                    });
                });
                ScrollArea::vertical().id_salt("chooser-rooms").max_height(available_h).auto_shrink([false,true]).show(ui,|ui|{
                  if self.signed_in(ui) {
                    if self.experimental.request.is_some(){ui.horizontal(|ui|{ui.spinner();ui.label(RichText::new("Проверяем волны…").size(13.).color(p.muted));});}
                    if !self.experimental.error.is_empty(){ui.add(Label::new(RichText::new(&self.experimental.error).size(12.).color(ui.visuals().error_fg_color)).wrap());}
                    if !self.experimental.note.is_empty(){ui.add(Label::new(RichText::new(&self.experimental.note).size(12.).color(p.muted)).wrap());}
                    if rooms.is_empty()&&self.experimental.rooms_loaded&&self.experimental.request.is_none()&&self.experimental.error.is_empty(){ui.label(RichText::new("Пока нет доступных совместных волн").size(13.).color(p.muted));}
                    if !self.experimental.rooms_loaded&&self.experimental.request.is_none()&&self.experimental.error.is_empty(){ui.label(RichText::new("Загружаем совместные волны…").size(13.).color(p.muted));}
                    if rooms.iter().any(|r|self.experimental.room_action(r,uid)==Some(RoomAction::CheckAccess)){ui.label(RichText::new("Сначала проверьте доступ, затем можно будет слушать.").size(13.).color(p.muted));}
                        for room in rooms {
                            let action=self.experimental.room_action(&room,uid);
                            let enabled=self.experimental.request.is_none()&&action.is_some();
                            if self.room_row(ui,&room,uid,true,enabled) && let Some(action)=action {
                                if action==RoomAction::Listen {
                                    if self.smoke{ctx.data_mut(|d|d.insert_temp(Id::new("api-selected-room"),room.id.clone()));}
                                    self.experimental.chooser_open=false;
                                }
                                self.request_room(room.id,action);
                            }
                        }
                  }
                });
                if ui.add_sized([ui.available_width(),35.],Button::new(RichText::new("Управление волнами").strong()).fill(p.high).corner_radius(12)).clicked(){
                    self.open_experiment(Tab::Rooms);self.experimental.chooser_open=false;
                }
            });
        });
        if ctx.input(|i|i.key_pressed(Key::Escape)||i.pointer.any_pressed()&&i.pointer.interact_pos().is_some_and(|p|!anchor.contains(p)&&!popup.response.rect.contains(p))){
            self.experimental.chooser_open=false;
        }
    }

    fn room_row(&mut self,ui:&mut Ui,room:&WaveRoom,uid:i64,select:bool,enabled:bool)->bool {
        let names=partner_names(room,uid);
        let action=self.experimental.room_action(room,uid);
        let can_play=action==Some(RoomAction::Listen);
        let (title,detail)=room_row_labels(room,uid,&names,action,select);
        let p=self.p;let h=if select{60.}else{70.};let width=ui.available_width();
        let (r,response)=ui.allocate_exact_size(vec2(width,h),if select&&enabled{Sense::click()}else{Sense::hover()});
        ui.painter().rect_filled(r,if select{12}else{ROW_RADIUS},if response.hovered()&&select&&enabled{p.soft}else if select{p.high}else{p.panel});
        let size=if select{38.}else{46.};let avatar=Rect::from_center_size(r.left_center()+vec2(size/2.+8.,0.),Vec2::splat(size));
        ui.painter().circle_filled(avatar.center(),size/2.,if select{p.panel}else{p.high});
        // Only real participant names yield initials, never room titles.
        let painted_avatar=if names.len()==1 && !self.smoke {
            let cover=room.members.iter().chain(room.owner.iter())
                .find(|m|m.uid.is_some_and(|id|id!=uid&&room.is_active_member(id))&&m.name.as_deref().map(str::trim)==names.first().map(String::as_str))
                .and_then(|m|m.cover.as_ref()).and_then(|c|c.best_uri());
            let url=ym_api::items::cover_url(cover,"200x200");
            self.art.paint_avatar_at(ui,&url,avatar)
        }else{false};
        if painted_avatar {}
        else if let Some(name)=names.first(){
            let initials:String=name.split_whitespace().take(2).filter_map(|s|s.chars().next()).flat_map(char::to_uppercase).collect();
            ui.painter().text(avatar.center(),Align2::CENTER_CENTER,initials,dock_font(16.,true),p.accent);
        }else{
            let c=avatar.center();let line=Stroke::new(1.7_f32,p.muted);
            for x in [-5.,5.]{ui.painter().circle_stroke(c+vec2(x,-4.),4.,line);ui.painter().add(Shape::line(vec![c+vec2(x-6.,8.),c+vec2(x-5.,4.),c+vec2(x,2.),c+vec2(x+5.,4.),c+vec2(x+6.,8.)],line));}
        }
        let cr=Rect::from_center_size(r.right_center()-vec2(23.,0.),vec2(30.,30.));
        let left=avatar.right()+10.;let right=(r.right()-if select{47.}else{8.}).max(left);
        let text_width=(right-left).max(1.);
        let mut job=text::LayoutJob::simple(title.clone(),dock_font(if select{16.}else{17.},true),p.ink,text_width);
        job.wrap.max_rows=if detail.is_some(){1}else{2};
        // Whole words in two-line titles; only elide at the end, never split normal Cyrillic words.
        job.wrap.break_anywhere=false;
        let heading=ui.painter().layout_job(job);
        let secondary=detail.as_ref().map(|t|{let mut job=text::LayoutJob::simple(t.clone(),FontId::proportional(12.),p.muted,text_width);job.wrap.max_rows=1;job.wrap.break_anywhere=false;ui.painter().layout_job(job)});
        let total=heading.size().y+secondary.as_ref().map_or(0.,|g|g.size().y+3.);
        let y=r.center().y-total/2.;let clip=Rect::from_min_max(pos2(left,r.top()+3.),pos2(right,r.bottom()-3.));
        let paint=ui.painter().with_clip_rect(ui.clip_rect().intersect(clip));
        let hh=heading.size().y;paint.galley(pos2(left,y),heading,p.ink);
        if let Some(g)=secondary{paint.galley(pos2(left,y+hh+3.),g,p.muted);}
        if select{
            if action==Some(RoomAction::CheckAccess) {
                ui.painter().text(cr.center(),Align2::CENTER_CENTER,"?",dock_font(20.,true),if enabled{p.accent}else{p.muted});
            } else if can_play {
                ui.painter().text(cr.center(),Align2::CENTER_CENTER,symbol("play_arrow",20.).text(),FontId::new(20.,FontFamily::Name("icons".into())),if enabled{p.accent}else{p.muted});
            }
            let label=action.map_or_else(||title.clone(),|action|format!("{}: {title}",action.label()));
            response.widget_info(||WidgetInfo::labeled(WidgetType::Button,enabled,&label));
            if response.has_focus(){ui.painter().rect_stroke(r,12,Stroke::new(1.5_f32,p.accent),StrokeKind::Inside);}
            if self.smoke && action.is_some(){ui.ctx().data_mut(|d|d.insert_temp(Id::new((if can_play{"api-room-play"}else{"api-room-check"},room.id.as_str())),cr.center()));}
        }
        let hint=detail.map_or_else(||title.clone(),|d|format!("{title}\n{d}"));
        enabled&&response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(hint).clicked()
    }
    pub(super) fn experiment_page(&mut self, ui: &mut Ui, now: &PlayerSnapshot, tab: Tab) {
        if icon(ui, "arrow_back", "Назад") {
            self.back();
            return;
        }
        ui.heading(RichText::new(tab.label()).font(dock_font(30., true)));
        if tab != Tab::History && tab != Tab::ArtistDislikes && tab != Tab::SavedFiles {
            self.feature_status(ui);
        }
        if tab != Tab::SavedFiles && !self.signed_in(ui) {
            return;
        }
        if self.experimental.error.is_empty() {
            self.exp_load_tab(tab);
        }
        ui.add_space(8.);
        let ready = self.experimental.request.is_none();
        match tab {
            Tab::Rooms => self.exp_rooms(ui, ready),
            Tab::Favorites => self.exp_favorites(ui, ready),
            Tab::ArtistDislikes => self.artist_taste_page(ui),
            Tab::History => {
                // Only the account's authoritative cloud history. No local
                // listening-log files are read or written by this application.
                ui.ctx().request_repaint_after(Duration::from_secs(1));
                self.refresh_history_if_due();
                let rows = self.experimental.history.visible();
                match self.experimental.history_notice(!rows.is_empty()) {
                    Some(HistoryNotice::Loading) => {
                        ui.horizontal(|ui|{ui.spinner();ui.weak("Обновляем историю…");});
                    }
                    Some(HistoryNotice::LoadFailed) => {
                        ui.colored_label(ui.visuals().error_fg_color,"Не удалось обновить историю Яндекс Музыки. Повторим автоматически.");
                    }
                    Some(HistoryNotice::Empty) => {ui.weak("В истории Яндекс Музыки пока нет прослушанных треков.");}
                    Some(HistoryNotice::NoAvailableTracks) => {ui.weak("В истории пока нет доступных треков.");}
                    None => {}
                }
                if !rows.is_empty(){self.tracks(ui,&rows,now);}
            }
            Tab::SavedFiles => self.saved_files_page(ui),
            Tab::Recommendations => {
                if !self.experimental.recommendation_title.is_empty() {
                    ui.label(
                        RichText::new(&self.experimental.recommendation_title)
                            .size(18.)
                            .strong(),
                    );
                }
                let rows = self.experimental.recommendation.clone();
                if !rows.is_empty() {
                    self.tracks(ui, &rows, now)
                } else if self.experimental.recommendation_loaded {
                    ui.weak("Рекомендаций пока нет");
                }
            }
        }
    }
    fn exp_rooms(&mut self, ui: &mut Ui, ready: bool) {
        ui.label(
            RichText::new("Ваши музыкальные вкусы в одной волне. Каждый слушает в своём темпе.")
                .color(self.p.muted),
        );
        ui.horizontal_wrapped(|ui| {
            if primary(ui,self.p,"+ Создать волну",ready){self.experimental.create_room=true;}
            if ui.add_enabled(ready, Button::new("Обновить")).clicked() {
                self.load_rooms();
            }
            if let Some(id) = self.experimental.retry_invite.clone().filter(|id| self.experimental.rooms.iter().any(|r|r.id==*id && !self.experimental.is_pending(r))) {
                if ui.add_enabled(ready, Button::new("Скопировать ссылку")).clicked() {
                    let message = self.experimental.copy_invite(&id, write_invite_clipboard);
                    self.toast = Some((std::time::Instant::now(), message.into()));
                }
            }
            ui.hyperlink_to(
                "Открыть волны в Яндекс Музыке ↗",
                "https://music.yandex.ru/collection/multivibes",
            );
        });
        ui.add_space(10.);
        let detached=self.experimental.local_invite().filter(|id| !self.experimental.rooms.iter().any(|room|&room.id==id)).map(str::to_owned);
        if let Some(id)=&detached {
            ui.horizontal_wrapped(|ui|{
                ui.weak("Последнее приглашение");
                if ui.add_enabled(ready, Button::new("Скопировать ссылку")).clicked(){
                    let msg=self.experimental.copy_invite(id, write_invite_clipboard);
                    self.toast=Some((std::time::Instant::now(),msg.into()));
                }
            });
        }
        if self.experimental.rooms_loaded && self.experimental.rooms.is_empty() && detached.is_none() {
            ui.label("Создайте первую совместную волну и пригласите друга.");
        }
        let uid = self.member_uid();
        ScrollArea::vertical().show(ui, |ui| {
            let columns = (ui.available_width() / 420.).floor().clamp(1., 3.) as usize;
            let (pending,rooms): (Vec<_>,Vec<_>)=self.experimental.rooms.iter().cloned()
                .partition(|room|self.experimental.is_pending(room));
            for (index,room) in pending.iter().enumerate() {
                let action=ui.push_id(("pending-invite",&room.id),|ui|pending_invite_row(
                    ui, (pending.len()>1).then_some(index+1), self.experimental.can_copy_pending(room,uid), room.is_active_member(uid), ready,
                )).inner;
                match action {
                    Some(PendingAction::Copy) => {
                        let msg=self.experimental.copy_invite(&room.id,write_invite_clipboard);
                        self.toast=Some((std::time::Instant::now(),msg.into()));
                    }
                    Some(PendingAction::Leave) => self.experimental.leave_room=Some(room.id.clone()),
                    None => {}
                }
            }
            if !pending.is_empty() && !rooms.is_empty() {ui.separator();}
            for row in rooms.chunks(columns) {
                ui.columns(columns, |cols| {
                    for (room, ui) in row.iter().zip(cols) {
                        ui.push_id(&room.id, |ui| {
                            Frame::new()
                                .fill(self.p.panel)
                                .corner_radius(CARD_RADIUS)
                                .inner_margin(10)
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(ui.available_width());
                                        self.room_row(ui, room, uid, false, true);
                                        ui.horizontal_wrapped(|ui| {
                                            if let Some(action)=self.experimental.room_action(room,uid) {
                                                if primary(ui,self.p,action.label(),ready) {
                                                    self.request_room(room.id.clone(),action);
                                                }
                                            }
                                            if room.owner.as_ref().and_then(|o| o.uid) == Some(uid)
                                                && ui
                                                    .add_enabled(
                                                        ready,
                                                        Button::new("Переименовать")
                                                            .wrap_mode(TextWrapMode::Extend),
                                                    )
                                                    .clicked()
                                            {
                                                self.experimental.rename_room =
                                                    Some(room.id.clone());
                                                self.experimental.room_name = room.name.as_deref().map(str::trim).filter(|n|!n.is_empty()&&*n!=room.id&&!n.chars().any(char::is_control)).unwrap_or_default().to_owned();
                                                self.experimental.rename_focus=true;
                                            }
                                            if room.is_active_member(uid)
                                                && ui
                                                    .add_enabled(
                                                        ready,
                                                        Button::new("Покинуть…")
                                                            .wrap_mode(TextWrapMode::Extend),
                                                    )
                                                    .clicked()
                                            {
                                                self.experimental.leave_room =
                                                    Some(room.id.clone());
                                            }
                                        });
                                    });
                                });
                        });
                    }
                });
                ui.add_space(5.);
            }
        });
    }
    pub(super) fn feature_dialogs(&mut self,ctx:&Context) {
        use crate::playlists::{dialog_button,dialog_name_field,heading,modal_body,modal_layout};
        let ready=self.experimental.request.is_none();let p=self.p;let screen=ctx.screen_rect();
        let surface=|id|crate::playlists::dialog_surface(Id::new(id),p,screen);
        if self.experimental.create_room{
            let modal=surface("create-wave").show(ctx,|ui|{
                modal_layout(ui,screen);
                modal_body(ui,screen,2,|ui|heading(ui,p,"Создать совместную волну","Ссылка-приглашение скопируется автоматически. Отправьте её другу: волна появится у вас обоих, когда он примет приглашение."));
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui|{
                    if dialog_button(ui,p,"Отмена",false,false,true).clicked(){self.experimental.create_room=false;}
                    if dialog_button(ui,p,"Создать",true,false,ready).clicked(){
                        self.experimental.create_room=false;
                        self.experimental.retry_invite=None;
                        self.exp_request(|c, _| create_wave_room(c));
                    }
                });
            });
            if modal.should_close(){self.experimental.create_room=false;}
        }
        if let Some(id)=self.experimental.rename_room.clone(){
            let modal=surface("rename-wave").show(ctx,|ui|{
                modal_layout(ui,screen);
                let enter=modal_body(ui,screen,2,|ui|{
                    heading(ui,p,"Переименовать волну","Новое название увидят участники совместной волны.");
                    let edit=dialog_name_field(ui,p,Id::new("wave-name"),&mut self.experimental.room_name,"Название волны",ready);
                    if std::mem::take(&mut self.experimental.rename_focus){edit.request_focus();}
                    edit.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter))
                });
                let name=self.experimental.room_name.trim().to_owned();
                let valid=ready&&!name.is_empty()&&!name.chars().any(char::is_control);
                let mut submit=valid&&enter;
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui|{
                    if dialog_button(ui,p,"Отмена",false,false,true).clicked(){self.experimental.rename_room=None;submit=false;}
                    if dialog_button(ui,p,"Сохранить",true,false,valid).clicked(){submit=true;}
                });
                if submit&&self.experimental.rename_room.is_some(){
                    self.experimental.rename_room=None;
                    self.exp_request(move|c,_|async move{Ok(Outcome::RoomChange(RoomChange::Renamed(c.wave_room_rename(&id,&name).await.map_err(|_|"Не удалось переименовать волну".to_owned())?)))});
                }
            });
            if modal.should_close(){self.experimental.rename_room=None;}
        }
        if let Some(id)=self.experimental.leave_room.clone(){
            let name=self.experimental.rooms.iter().find(|r|r.id==id).and_then(|r|r.name.as_deref().filter(|n|!n.trim().is_empty()&&n.trim()!=r.id&&!n.chars().any(char::is_control))).unwrap_or("совместную волну").to_owned();
            let modal=surface("leave-wave").show(ctx,|ui|{
                modal_layout(ui,screen);
                modal_body(ui,screen,2,|ui|heading(ui,p,"Покинуть волну?",format!("Вы больше не будете участником «{name}». Общие рекомендации станут недоступны.")));
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui|{
                    if dialog_button(ui,p,"Отмена",false,false,true).clicked(){self.experimental.leave_room=None;}
                    if dialog_button(ui,p,"Покинуть",false,true,ready).clicked(){
                        self.experimental.leave_room=None;
                        self.exp_request(move|c,_|async move{c.wave_room_exit(&id).await.map_err(|_|"Не удалось покинуть волну".to_owned())?;Ok(Outcome::Left(id))});
                    }
                });
            });
            if modal.should_close(){self.experimental.leave_room=None;}
        }
        if let Some(key)=self.experimental.cover_playlist{self.exp_cover_dialog(ctx,key,ready);}
    }
    fn exp_favorites(&mut self, ui: &mut Ui, ready: bool) {
        if ui.button("Не рекомендовать исполнителей").clicked() {self.open_experiment(Tab::ArtistDislikes);}
        if ui.add_enabled(ready, Button::new("Обновить")).clicked() {
            self.load_favorites();
        }
        ScrollArea::vertical().show(ui, |ui| {
            ui.label(RichText::new("Альбомы").font(dock_font(20., true)));
            if self.experimental.albums.is_empty() {
                ui.weak("Здесь появятся любимые альбомы");
            }
            ui.horizontal_wrapped(|ui| {
                for a in self.experimental.albums.clone() {
                    ui.vertical(|ui| {
                        if self.card(ui, &a.title, &a.cover, &a.artists) {
                            self.album(a.album_id.clone());
                        }
                        if ui
                            .add_enabled(ready, Button::new(heart(true, 19.).color(self.p.accent)))
                            .on_hover_text("Убрать из избранного")
                            .clicked()
                        {
                            self.favorite_entity(FavoriteKind::Album, a.album_id.clone(), false);
                        }
                    });
                }
            });
            ui.add_space(14.);
            ui.label(RichText::new("Исполнители").font(dock_font(20., true)));
            if self.experimental.artists.is_empty() {
                ui.weak("Здесь появятся любимые исполнители");
            }
            ui.horizontal_wrapped(|ui| {
                for a in self.experimental.artists.clone() {
                    ui.vertical(|ui| {
                        if self.artist_card(ui, &a) {
                            self.artist(a.artist_id.clone());
                        }
                        if ui
                            .add_enabled(ready && !self.artist_taste_busy(), Button::new(heart(true, 19.).color(self.p.accent)))
                            .on_hover_text("Убрать из избранного")
                            .clicked()
                        {
                            self.favorite_entity(FavoriteKind::Artist, a.artist_id.clone(), false);
                        }
                    });
                }
            });
        });
    }
    pub(super) fn playlist_actions(&mut self, ui: &mut Ui, key: PlaylistKey) {
        if self.s.auth.account().is_none() && !self.smoke {
            return;
        }
        let ready = self.experimental.request.is_none();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(ready, Button::new("Рекомендации")).clicked() {
                self.experimental.playlist = Some(key);
                self.experimental.recommendation.clear();
                self.experimental.recommendation_loaded = false;
                self.experimental.recommendation_title = "Рекомендации к плейлисту".into();
                self.open_experiment(Tab::Recommendations);
                let auth=self.s.auth.clone();
                self.exp_request(move |c, _| async move {
                    ensure_ordinary_playlist(&c,key).await?;
                    if !auth.client().is_some_and(|live|live.same_session(&c)){return Err("Аккаунт изменился".into());}
                    Ok(Outcome::Recommendations(
                        key,
                        c.playlist_recommendations(key.uid, key.kind)
                            .await
                            .map_err(|e| e.to_string())?,
                    ))
                });
            }
            if self.s.library.can_delete_playlist(key) && ui.button("Изменить обложку…").clicked()
            {
                self.experimental.cover_playlist = Some(key);
                self.experimental.cover_path.clear();
            }
        });
        self.feature_status(ui);
    }
    fn exp_cover_dialog(&mut self, ctx: &Context, key: PlaylistKey, ready: bool) {
        if !self.s.library.can_delete_playlist(key) {
            self.experimental.cover_playlist = None;
            return;
        }
        use crate::playlists::{dialog_button,heading,modal_body,modal_layout};
        let screen=ctx.screen_rect();let p=self.p;
        let modal=crate::playlists::dialog_surface(Id::new("playlist-cover"),p,screen).show(ctx, |ui| {
            modal_layout(ui,screen);
            modal_body(ui,screen,3,|ui|{
                heading(ui,p,"Обложка плейлиста","Выберите локальный PNG или JPEG до 20 МБ.");
                if let Some(path)=ui.input(|i|i.raw.dropped_files.first().and_then(|f|f.path.clone())){
                    self.experimental.cover_path=path.to_string_lossy().into_owned();
                }
                ui.add_sized([ui.available_width(),42.],TextEdit::singleline(&mut self.experimental.cover_path)
                    .hint_text("Путь или перетащите изображение").desired_width(ui.available_width()).margin(Margin::symmetric(12,11)));
            });
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui| {
                if dialog_button(ui,p,"Отмена",false,false,true).clicked() {
                    self.experimental.cover_playlist = None;
                }
                if dialog_button(ui,p,"Сохранить",true,false,ready&&!self.experimental.cover_path.is_empty()).clicked() {
                    let path = self.experimental.cover_path.clone();
                    let auth = self.s.auth.clone();
                    self.experimental.cover_playlist = None;
                    self.exp_request(move |c, uid| async move {
                        if uid != key.uid {
                            return Err("Аккаунт изменился".into());
                        }
                        ensure_ordinary_playlist(&c,key).await?;
                        let (bytes, png) = tokio::task::spawn_blocking(move || cover_bytes(&path))
                            .await
                            .map_err(|_| "Не удалось подготовить обложку")??;
                        if !auth.client().is_some_and(|live| live.same_session(&c)) {
                            return Err("Аккаунт изменился".into());
                        }
                        c.playlist_cover_upload(key.uid, key.kind, bytes, png)
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(Outcome::CoverChanged)
                    });
                }
                if dialog_button(ui,p,"Сбросить",false,false,ready).clicked() {
                    self.experimental.cover_playlist = None;
                    let auth=self.s.auth.clone();
                    self.exp_request(move |c, uid| async move {
                        if uid != key.uid {
                            return Err("Аккаунт изменился".into());
                        }
                        ensure_ordinary_playlist(&c,key).await?;
                        if !auth.client().is_some_and(|live|live.same_session(&c)){return Err("Аккаунт изменился".into());}
                        c.playlist_cover_clear(key.uid, key.kind)
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(Outcome::CoverChanged)
                    });
                }
            });
        });
        if modal.should_close(){self.experimental.cover_playlist=None;}
    }
    /// Read-only listing of prior user-owned recordings, unrelated to history.
    fn saved_files_page(&mut self,ui:&mut Ui) {
        if !self.experimental.local_loaded {
            if !self.smoke{self.experimental.local=crate::offline::list();}
            self.experimental.local_loaded=true;
        }
        if self.experimental.local.is_empty(){ui.weak("Нет сохранённых файлов.");return;}
        let rows=self.experimental.local.clone();
        ScrollArea::vertical().id_salt("saved-existing-files").show(ui,|ui|{
                for (i,t) in rows.iter().enumerate(){
                    ui.horizontal(|ui|{
                        if ui.add(Button::new(symbol("play_arrow",20.).color(self.p.on)).fill(self.p.accent).corner_radius(18).min_size(vec2(34.,34.))).on_hover_text("Слушать сохранённый файл").clicked()&&!self.smoke{
                            self.s.player.play_items(rows.clone(),i,PlayContext::new("offline","local"),None);
                        }
                        ui.add(Label::new(RichText::new(&t.title).size(15.).color(self.p.ink)).truncate());
                    });
                }
        });
    }

}

fn primary(ui: &mut Ui, p: Palette, label: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).color(p.on))
            .fill(p.accent)
            .corner_radius(20),
    )
    .clicked()
}
/// Names describe confirmed membership, never online presence. The label
/// carries no participant count or status, and is omitted for sparse replies.
fn room_row_labels(room: &WaveRoom, uid: i64, names: &[String], action: Option<RoomAction>, select: bool) -> (String,Option<String>) {
    let title=room.name.as_deref().map(str::trim).filter(|n|!n.is_empty()&&*n!=room.id&&!n.chars().any(char::is_control))
        .unwrap_or("Совместная волна").to_owned();
    let participants=(!names.is_empty()).then(||format!("Участники: {}", names.join(", ")));
    let detail=match (room.status.as_deref(),action) {
        (Some("DRAFT"),_) => Some("Ожидает принятия".to_owned()),
        (Some("DISABLED"),_) => Some("Недоступна · проверьте подписку".to_owned()),
        (_,_) if room.explicitly_inactive(uid) => Some("Недоступна для аккаунта".to_owned()),
        (_,Some(RoomAction::CheckAccess)) => Some("Проверить доступ".to_owned()),
        (_,Some(RoomAction::Listen)) => participants.or_else(||(!select).then(||"Готова к прослушиванию".to_owned())),
        _ => Some("Пока недоступна".to_owned()),
    };
    (title,detail)
}

fn partner_names(room: &WaveRoom, uid: i64) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for m in room.members.iter().chain(room.owner.iter()) {
        let Some(id) = m.uid else { continue };
        if id <= 0 || id == uid || seen.contains(&id) || !room.is_active_member(id) {
            continue;
        }
        if let Some(name) = m.name.as_deref().map(str::trim).filter(|n| !n.is_empty() && *n!=room.id && *n!=id.to_string() && !n.chars().any(char::is_control)) {
            seen.insert(id);
            names.push(name.to_owned());
        }
    }
    names
}
#[test]
fn partners_do_not_include_self_inactive_or_ids() {
    let room:WaveRoom=serde_json::from_value(serde_json::json!({"id":"never-display-this-id","owner":{"uid":3,"name":"Вика","status":"ACTIVE"},"members":[{"uid":1,"name":"Я","status":"ACTIVE"},{"uid":2,"name":"Друг","status":"ACTIVE"},{"uid":2,"name":"Друг","status":"ACTIVE"},{"uid":4,"name":"Ушёл","status":"INACTIVE_EXIT"}]})).unwrap();
    assert_eq!(partner_names(&room, 1), ["Друг", "Вика"]);
}

#[test]
fn ready_wave_with_no_other_names_remains_listenable_and_neutral() {
    let room:WaveRoom=serde_json::from_value(serde_json::json!({
        "id":"fixture-names","name":"Музыка на двоих","status":"ENABLED",
        "owner":{"uid":12,"status":"ACTIVE"},
        "members":[{"uid":12,"status":"ACTIVE"},{"uid":13,"name":"Друг","status":"INACTIVE_SUBSCRIPTION"}],
        "wave":{"seeds":["fixture:joint"]}
    })).unwrap();
    let mut state=Experiment::default();
    state.accept_directory(WaveRoomDirectory{rooms:vec![room.clone()],..Default::default()},12);
    let names=partner_names(&room,12);
    let action=state.room_action(&room,12);
    assert!(names.is_empty() && action==Some(RoomAction::Listen));
    for select in [true,false] {
        let (title,detail)=room_row_labels(&room,12,&names,action,select);
        assert_eq!(title,"Музыка на двоих");
        assert_eq!(detail.as_deref(),if select {None} else {Some("Готова к прослушиванию")});
    }
    assert!(matches!(checked_room_outcome(room.clone(),12,RoomAction::Listen),Ok(Outcome::PlayRoom(_))));
    assert!(matches!(checked_room_outcome(room.clone(),12,RoomAction::CheckAccess),Ok(Outcome::RoomChecked(_,RoomAccess::Confirmed,12))));
    let mut named=room;
    named.members[1].status=Some("ACTIVE".into());
    let names=partner_names(&named,12);
    for select in [true,false] {
        assert_eq!(room_row_labels(&named,12,&names,state.room_action(&named,12),select).1.as_deref(),Some("Участники: Друг"));
    }
    let mut draft=named.clone();
    draft.status=Some("DRAFT".into());
    assert_eq!(state.room_action(&draft,12),None);
    assert!(matches!(checked_room_outcome(draft,12,RoomAction::Listen),Ok(Outcome::RoomChecked(_,RoomAccess::NotEnabled,12))));
}


#[test]
fn normal_history_has_no_diagnostics_for_partial_metadata() {
    let mut experiment = Experiment::smoke_history_partial();
    assert!(experiment.history.partial_count > 0);
    assert!(!experiment.history.visible().is_empty());
    // An unrelated feature error is not an error loading cloud history.
    experiment.error = "Ошибка другого раздела".into();
    assert_eq!(experiment.history_notice(true), None);
    experiment.history_loading = true;
    assert_eq!(experiment.history_notice(true), None);
    assert_eq!(experiment.history_notice(false), Some(HistoryNotice::Loading));
    experiment.history_loading = false;
    experiment.history_load_failed = true;
    assert_eq!(experiment.history_notice(true), Some(HistoryNotice::LoadFailed));
    assert!(!experiment.history.visible().is_empty()); // Keep the last good rows on refresh failure.
}

#[test]
fn normal_history_distinguishes_empty_from_unavailable_without_counts() {
    let mut experiment = Experiment {
        history_loaded: true,
        ..Default::default()
    };
    assert_eq!(experiment.history_notice(false), Some(HistoryNotice::Empty));
    experiment.history = CloudHistory {
        entries: vec![HistoryEntry {
            reference: "101:201".into(),
            unavailable: true,
            track: None,
        }],
        partial_count: 1,
        invalid_count: 0,
    };
    assert_eq!(experiment.history_notice(false), Some(HistoryNotice::NoAvailableTracks));
}


#[test]
fn cloud_history_refresh_is_periodic_or_on_new_ack_without_overlapping() {
    use std::time::Instant;
    let now = Instant::now();
    let mut experiment = Experiment::default();
    assert!(experiment.history_refresh_due(now, 0));
    experiment.history_last_requested = Some(now);
    assert!(!experiment.history_refresh_due(now + Duration::from_secs(29), 0));
    assert!(experiment.history_refresh_due(now + Duration::from_secs(30), 0));
    assert!(experiment.history_refresh_due(now + Duration::from_secs(1), 1));
    let (_tx, rx) = mpsc::channel();
    experiment.request = Some(rx);
    assert!(!experiment.history_refresh_due(now + Duration::from_secs(30), 2));
    experiment.request = None;
    experiment.history_loading = true;
    assert!(!experiment.history_refresh_due(now + Duration::from_secs(30), 2));
    experiment.history_loading = false;
    experiment.history_load_failed = true;
    experiment.history_report_revision = 1;
    assert!(!experiment.history_refresh_due(now + Duration::from_secs(29), 1));
    assert!(experiment.history_refresh_due(now + Duration::from_secs(30), 1));
    assert!(experiment.history_refresh_due(now + Duration::from_secs(2), 2));
}


#[tokio::test]
async fn checking_unresolved_room_sends_one_get_and_requires_separate_listen_click() {
    use tokio::{io::{AsyncBufReadExt,AsyncWriteExt,BufReader},net::TcpListener};
    let mut experiment=Experiment::smoke_sparse();
    let candidate=experiment.rooms[0].clone();
    assert_eq!(experiment.room_action(&candidate,12),Some(RoomAction::CheckAccess));
    let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client=YmClient::with_config(Some("synthetic-oauth".into()),ym_api::ClientConfig{
        base_url:format!("http://{}",listener.local_addr().unwrap()),
        timeout:Duration::from_secs(3),
        ..Default::default()
    }).unwrap();
    let id=candidate.id.clone();
    let server=tokio::spawn(async move {
        let (socket,_)=listener.accept().await.unwrap();
        let mut reader=BufReader::new(socket);
        let mut first=String::new();
        reader.read_line(&mut first).await.unwrap();
        assert!(first.starts_with("GET /wave/rooms/fixture-room HTTP/"));
        loop {
            let mut line=String::new();
            reader.read_line(&mut line).await.unwrap();
            if line.trim().is_empty(){break;}
            assert!(!line.to_ascii_lowercase().starts_with("content-length:")||line.trim().ends_with(": 0"));
        }
        let body=serde_json::json!({"result":{"id":"fixture-room","status":"ENABLED",
            "members":[{"uid":12,"status":"ACTIVE"},{"uid":13,"status":"ACTIVE"}],
            "wave":{"seeds":["synthetic:test-wave"]}}}).to_string();
        let response=format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",body.len(),body);
        reader.get_mut().write_all(response.as_bytes()).await.unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(100),listener.accept()).await.is_err());
    });

    let checked=fetch_room_action(client,12,id.clone(),RoomAction::CheckAccess).await.unwrap();
    let Outcome::RoomChecked(room,access,uid)=checked else {
        panic!("access check must never produce a playback outcome");
    };
    assert_eq!(access,RoomAccess::Confirmed);
    experiment.apply_room_check(room,access,uid);
    assert!(!experiment.unresolved_rooms.contains(&id));
    let confirmed=experiment.rooms.iter().find(|r|r.id==id).unwrap().clone();
    assert_eq!(experiment.room_action(&confirmed,12),Some(RoomAction::Listen));
    assert!(experiment.note.contains("Доступ подтверждён"));
    assert!(matches!(checked_room_outcome(confirmed,12,RoomAction::Listen),Ok(Outcome::PlayRoom(_))));
    assert!(experiment.unresolved_rooms.contains("fixture-second"));
    server.await.unwrap();
}

#[test]
fn checking_room_never_grants_access_from_missing_or_inactive_server_fields() {
    for (status,member,seeds,expected) in [
        ("DRAFT","ACTIVE",true,RoomAccess::NotEnabled),
        ("DISABLED","ACTIVE",true,RoomAccess::NotEnabled),
        ("ENABLED","INACTIVE_SUBSCRIPTION",true,RoomAccess::NotMember),
        ("ENABLED","INACTIVE_EXIT",true,RoomAccess::NotMember),
        ("ENABLED","",true,RoomAccess::NotMember),
        ("ENABLED","ACTIVE",false,RoomAccess::MissingSeeds),
    ] {
        let mut experiment=Experiment::smoke_sparse();
        let room:WaveRoom=serde_json::from_value(serde_json::json!({
            "id":"fixture-room","status":status,
            "members":[{"uid":12,"status":member}],
            "wave":{"seeds":if seeds{vec!["synthetic:wave"]}else{vec![]}}
        })).unwrap();
        assert!(matches!(checked_room_outcome(room.clone(),12,RoomAction::Listen),Ok(Outcome::RoomChecked(_,a,12)) if a==expected));
        let Ok(Outcome::RoomChecked(room,access,uid))=checked_room_outcome(room,12,RoomAction::CheckAccess) else {
            panic!("check outcome incorrectly starts or fails without showing room status");
        };
        assert_eq!(access,expected);
        experiment.apply_room_check(room,access,uid);
        let updated=experiment.rooms.iter().find(|r|r.id=="fixture-room").unwrap();
        assert_ne!(experiment.room_action(updated,12),Some(RoomAction::Listen));
        assert_eq!(experiment.note,expected.message());
    }
}

#[test]
fn shared_wave_chooser_places_footer_inside_compact_viewports(){
    for size in [vec2(627.,296.),vec2(375.,260.),vec2(1150.,740.)]{
        let ctx=Context::default();fonts(&ctx);
        let settings=SettingsStore::in_memory();
        let screen=Rect::from_min_size(Pos2::ZERO,size);
        for y in [10.,size.y/2.-15.,size.y-45.]{
            let anchor=Rect::from_min_size(pos2(10.,y),vec2(150.,34.));
            let (width,pos,pivot,body)=chooser_geometry(screen,anchor);
            let mut action=Rect::NOTHING;let mut hit=Rect::NOTHING;
            for _ in 0..3{
                let _=ctx.run(RawInput{screen_rect:Some(screen),..Default::default()},|ctx|{
                    let p=Palette::apply(ctx,&settings,None);
                    Area::new(Id::new("chooser-geometry-test")).order(Order::Foreground).pivot(pivot).fixed_pos(pos).constrain_to(screen.shrink(8.)).fade_in(false).show(ctx,|ui|{
                        Frame::new().fill(p.panel).corner_radius(20).inner_margin(12).show(ui,|ui|{
                            ui.set_width(width-24.);ui.set_max_width(width-24.);
                            ui.spacing_mut().item_spacing=vec2(6.,5.);
                            ui.horizontal(|ui|{
                                ui.label(RichText::new("Выберите волну").font(dock_font(18.,true)));
                                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{let _=ui.add_sized([34.,30.],Button::new("↻"));});
                            });
                            ScrollArea::vertical().max_height(body).auto_shrink([false,true]).show(ui,|ui|{
                                ui.label("Проверяем доступ. ".repeat(20));
                                for _ in 0..8{ui.allocate_exact_size(vec2(ui.available_width(),60.),Sense::hover());}
                            });
                            let r=ui.add_sized([ui.available_width(),35.],Button::new("Управление волнами"));
                            action=r.rect;hit=r.interact_rect;
                        });
                    });
                });
            }
            assert!(screen.contains_rect(action)&&hit.contains_rect(action),"{size:?} anchor {anchor:?} footer {action:?} hit {hit:?}");
        }
    }
}

#[cfg(target_os="linux")]
#[test]
#[ignore="requires local libmpv and the eframe/x11 feature on Linux"]
fn room_modal_survives_compact_resize_and_owns_keyboard_and_pointer(){
    use eframe::App as _;
    let rt=tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let _guard=rt.enter();
    let s=Services::start(rt.handle(),SettingsStore::in_memory(),ServicesOptions{persist_session:false,no_report:true,enable_mpris:false}).unwrap();
    let ctx=Context::default();fonts(&ctx);
    let mut app=App::new(s,true,&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.page=Page::Feature(Tab::Rooms);
    let mut frame=eframe::Frame::_new_kittest();
    let mut render=|app:&mut App,size:Vec2,events:Vec<Event>|{
        let _=ctx.run(RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,size)),events,..Default::default()},|ctx|app.update(ctx,&mut frame));
    };
    for mode in ["light","dark"]{
        for (size,scenario,button) in [(vec2(627.,296.),"api-rename","Сохранить"),(vec2(375.,260.),"api-create","Создать"),(vec2(1150.,740.),"api-leave","Покинуть")]{
            app.s.settings.set(K::ThemeMode,V::Str(mode.into()));app.dirty=true;
            app.experimental=Experiment::smoke_room_dialog(scenario);
            assert!(app.product_modal_open());
            render(&mut app,size,vec![]);render(&mut app,size,vec![]);
            let (r,hit)=ctx.data(|d|d.get_temp::<(Rect,Rect)>(Id::new(("modal-button-rect",button)))).expect("modal not drawn");
            assert!(Rect::from_min_size(Pos2::ZERO,size).contains_rect(r)&&hit.contains_rect(r)&&r.height()>=44.);
            let key=|key,modifiers|Event::Key{key,physical_key:None,pressed:true,repeat:false,modifiers};
            render(&mut app,size,vec![key(Key::P,Modifiers::COMMAND)]);assert_eq!(app.page,Page::Feature(Tab::Rooms));
            let (r,_)=ctx.data(|d|d.get_temp::<(Rect,Rect)>(Id::new(("modal-button-rect","Отмена")))).unwrap();
            let at=r.center();let click=|pressed|Event::PointerButton{pos:at,button:PointerButton::Primary,pressed,modifiers:Modifiers::NONE};
            render(&mut app,size,vec![Event::PointerMoved(at),click(true)]);render(&mut app,size,vec![click(false)]);
            assert!(!app.product_modal_open());assert!(app.experimental.request.is_none());
        }
    }
    app.s.shutdown();
}

#[tokio::test]
async fn wave_invite_create_contract_and_clipboard_only_retry() {
    use tokio::{io::{AsyncBufReadExt,AsyncWriteExt,BufReader},net::TcpListener};
    for (response, should_copy) in [
        (r#"{"result":{"id":"fixture:я/?#","status":"DRAFT","name":"ignore name","owner":{"uid":12}}}"#, true),
        (r#"{"result":{"name":"not an ID"}}"#, false),
        (r#"{"result":{"error":{"name":"ROOM_LIMIT_EXCEEDED"}}}"#, false),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = YmClient::with_config(Some("synthetic-oauth".into()), ym_api::ClientConfig{
            base_url: format!("http://{}", listener.local_addr().unwrap()),
            timeout: Duration::from_secs(3),
            ..Default::default()
        }).unwrap();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(socket);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert!(line.starts_with("POST /wave/rooms HTTP/"));
            loop {
                line.clear();
                assert!(reader.read_line(&mut line).await.unwrap() > 0);
                if line.trim().is_empty() { break; }
            }
            let reply = format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", response.len(), response);
            reader.get_mut().write_all(reply.as_bytes()).await.unwrap();
            assert!(tokio::time::timeout(Duration::from_millis(100), listener.accept()).await.is_err());
        });
        let result = create_wave_room(client.clone()).await;
        if should_copy {
            let Ok(Outcome::RoomChange(change)) = result else { panic!("expected successful create"); };
            let mut state = Experiment::default();
            state.bind_session(Some(client.clone()));
            let mut writes = vec![];
            assert_eq!(change.apply(&mut state, |s| { writes.push(s); false }),
                Some("Приглашение готово, но не удалось скопировать ссылку"));
            let id = state.retry_invite.clone().unwrap();
            assert_eq!(id, state.rooms[0].id);
            assert_eq!(state.copy_invite(&id, |s| { writes.push(s); true }), "Ссылка-приглашение скопирована");
            assert!(state.retry_invite.is_none());
            assert_eq!(writes, ["https://music.yandex.ru/multivibe/fixture%3A%D1%8F%2F%3F%23"; 2]);
            let rename = RoomChange::Renamed(state.rooms[0].clone());
            assert!(rename.apply(&mut state, |_| panic!("rename copied")).is_none());
            // A successful POST may already be queued when the user logs out.
            // Neither that completion nor the local retry may reach the next login.
            let (tx, rx) = mpsc::channel();
            state.request = Some(rx);
            state.retry_invite = Some(id);
            let queued = RoomChange::Created(state.rooms[0].clone());
            assert!(tx.send(Ok(Outcome::RoomChange(queued))).is_ok());
            state.bind_session(None);
            assert!(state.request.is_none() && state.retry_invite.is_none() && state.rooms.is_empty() && state.local_invite().is_none());
            assert!(tx.send(Err("cancelled".into())).is_err());
        } else {
            assert!(result.is_err());
        }
        server.await.unwrap();
    }
}


#[test]
fn pending_invitation_is_not_a_ready_room_until_directory_confirms() {
    fn room(status: Option<&str>, owner: i64) -> WaveRoom {
        serde_json::from_value(serde_json::json!({"id":"fixture-pending","status":status,"owner":{"uid":owner,"status":"ACTIVE"}})).unwrap()
    }
    let mut state=Experiment::default();
    let draft=room(Some("DRAFT"),12);
    RoomChange::Created(draft.clone()).apply(&mut state,|_|true);
    assert!(state.is_pending(&draft)&&state.can_copy_pending(&draft,12));
    assert!(!state.can_copy_pending(&draft,13)&&state.room_action(&draft,12).is_none());
    state.accept_directory(WaveRoomDirectory::default(),12);
    assert!(state.rooms.is_empty() && state.local_invite()==Some("fixture-pending"));
    assert!(state.own_invites.contains("fixture-pending"));
    let sparse=room(None,12);
    state.accept_directory(WaveRoomDirectory{rooms:vec![sparse.clone()],..Default::default()},12);
    assert!(state.is_pending(&sparse)&&state.room_action(&sparse,12).is_none());
    let mut other=Experiment::default();
    other.accept_directory(WaveRoomDirectory{rooms:vec![sparse.clone()],..Default::default()},12);
    other.apply_room_check(draft.clone(),RoomAccess::from_room(&draft,12),12);
    other.accept_directory(WaveRoomDirectory{rooms:vec![sparse.clone()],..Default::default()},12);
    assert!(other.is_pending(&sparse)&&other.room_action(&sparse,12).is_none());
    let active=room(Some("ENABLED"),12);
    state.accept_directory(WaveRoomDirectory{rooms:vec![active.clone()],..Default::default()},12);
    assert!(state.local_invite().is_none());
    assert!(!state.is_pending(&active)&&!state.can_copy_pending(&active,12));
    assert_eq!(state.room_action(&active,12),Some(RoomAction::CheckAccess));
    state.accept_directory(WaveRoomDirectory::default(),12);
    assert!(state.pending_ids.is_empty()&&state.own_invites.is_empty());
}


#[test]
fn pending_invitation_renders_compact_actions_without_ready_card() {
    fn labels(shape:&Shape, bounds:Rect, out:&mut Vec<String>) {
        match shape {
            Shape::Vec(group)=>for s in group { labels(s,bounds,out); },
            Shape::Text(t)=>{
                assert!(bounds.expand(1.).contains_rect(t.visual_bounding_rect()));
                out.push(t.galley.text().to_owned());
            },
            _=>{}
        }
    }
    for width in [320.,627.,1150.] {
        let ctx=Context::default();
        let screen=Rect::from_min_size(Pos2::ZERO,vec2(width,180.));
        let out=ctx.run(RawInput{screen_rect:Some(screen),..Default::default()},|ctx|{
            CentralPanel::default().show(ctx,|ui|{
                assert!(pending_invite_row(ui,None,true,true,true).is_none());
            });
        });
        let mut text=Vec::new();
        for s in &out.shapes {labels(&s.shape,screen,&mut text);}
        for label in ["Приглашение","Ожидает принятия","Скопировать ссылку","Покинуть…"]{
            assert!(text.iter().any(|t|t==label),"missing {label} at {width}: {text:?}");
        }
        for label in ["Новая совместная волна","Слушать","Переименовать","Проверить доступ"]{
            assert!(!text.iter().any(|t|t==label));
        }
    }
}
