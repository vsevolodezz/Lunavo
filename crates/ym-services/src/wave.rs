//! «Моя волна» (src/yamusic/wave.py): сессия rotor, настройки, обратная связь, станции по сиду.
//! Поведение play/play_station/select/_start/_more/_renew/_take/_on_track_*/_on_like_feedback — как в Python;
//! выбор настроек хранится в Settings.waveSeeds (сиды через запятую).
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::{broadcast, watch};
use ym_api::items::{catalog_full_id, catalog_identity, PlayContext, TrackItem};
use ym_api::models::SequenceItem;
use ym_api::{RotorEvent, RotorFeedback, RotorSessionNew, YmClient};
use ym_api::client::experiments_wave::WaveRoom;
use ym_api::items::contexts::PRIVATE_ROOM_FROM;
use ym_platform::{SettingKey, SettingValue, SettingsStore};
use ym_player::{FeederId, PlayerEvent, PlayerHandle, TrackEnded, TrackStarted};

use crate::auth::AuthService;
use crate::library::{FeedbackKind, LibraryEvent, LibraryService};
use crate::lock;

pub const WAVE_SEED: &str = "user:onyourwave";
pub const WAVE_FROM: &str = "desktop_win-radio-user-onyourwave-default";
/// сколько последних треков ('id:album') передавать в queue, чтобы волна их не повторяла
pub const RECENT: usize = 60;
const HEARD: usize = 300; // Bounded in-memory repetition avoidance, never persisted.
/// Initial request plus at most two retries when the server sends no new tracks.
const MAX_BATCH_ATTEMPTS: usize = 3;
/// feeder волны в плеере
pub const FEEDER: FeederId = FeederId(1);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveItem {
    pub label: String,
    pub seed: String,
}

/// Wave.groups[i]: {key: "context"|"diversity"|"moodEnergy"|"language", title, items: [{label, seed}]}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveGroup {
    pub key: String,
    pub title: String,
    pub items: Vec<WaveItem>,
}

fn group(key: &str, title: &str, items: &[(&str, &str)]) -> WaveGroup {
    WaveGroup {
        key: key.to_owned(),
        title: title.to_owned(),
        items: items.iter().map(|(label, seed)| WaveItem { label: (*label).into(), seed: (*seed).into() }).collect(),
    }
}

/// FALLBACK_GROUPS из wave.py — дословно.
pub fn fallback_groups() -> Vec<WaveGroup> {
    vec![
        group(
            "context",
            "Занятие",
            &[
                ("Танцую", "genre:dance"),
                ("Просыпаюсь", "activity:wake-up"),
                ("В дороге", "activity:road-trip"),
                ("Работаю", "activity:work-background"),
                ("Тренируюсь", "activity:workout"),
                ("Отдыхаю", "mood:relaxed"),
                ("Засыпаю", "activity:fall-asleep"),
            ],
        ),
        group(
            "diversity",
            "Характер",
            &[
                ("Любимое", "settingDiversity:favorite"),
                ("Незнакомое", "settingDiversity:discover"),
                ("Популярное", "settingDiversity:popular"),
            ],
        ),
        group(
            "moodEnergy",
            "Настроение",
            &[
                ("Бодрое", "settingMoodEnergy:active"),
                ("Весёлое", "settingMoodEnergy:fun"),
                ("Спокойное", "settingMoodEnergy:calm"),
                ("Грустное", "settingMoodEnergy:sad"),
            ],
        ),
        group(
            "language",
            "Язык",
            &[
                ("Русский", "settingLanguage:russian"),
                ("Иностранный", "settingLanguage:not-russian"),
                ("Без слов", "settingLanguage:without-words"),
            ],
        ),
    ]
}

fn str_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn id_part(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// _groups_from_api: блоки type == "contexts" → группа context; setting_restrictions diversity/moodEnergy/language →
/// possibleValues (serializedSeed, без unspecified); недостающее — из fallback_groups, в их порядке.
pub fn groups_from_api(settings: &serde_json::Value) -> Vec<WaveGroup> {
    let mut groups: Vec<WaveGroup> = Vec::new();
    for block in settings.get("blocks").and_then(Value::as_array).into_iter().flatten() {
        if block.get("type").and_then(Value::as_str) != Some("contexts") {
            continue;
        }
        let mut items = Vec::new();
        for item in block.get("items").and_then(Value::as_array).into_iter().flatten() {
            let station = item.get("station").filter(|s| s.is_object()).unwrap_or(item);
            let Some(id) = station.get("id").filter(|v| v.is_object()) else { continue };
            let Some(name) = str_field(station, "name") else { continue };
            let (Some(kind), Some(tag)) =
                (id.get("type").and_then(id_part), id.get("tag").and_then(id_part))
            else {
                continue;
            };
            items.push(WaveItem { label: name.to_owned(), seed: format!("{kind}:{tag}") });
        }
        if !items.is_empty() {
            groups.push(WaveGroup { key: "context".into(), title: "Занятие".into(), items });
        }
    }
    let restrictions = settings.get("settingRestrictions");
    for (key, field, title) in
        [("diversity", "diversity", "Характер"), ("moodEnergy", "moodEnergy", "Настроение"), ("language", "language", "Язык")]
    {
        let values = restrictions.and_then(|r| r.get(field)).and_then(|e| e.get("possibleValues")).and_then(Value::as_array);
        let items: Vec<WaveItem> = values
            .into_iter()
            .flatten()
            .filter(|v| !v.get("unspecified").and_then(Value::as_bool).unwrap_or(false))
            .filter_map(|v| {
                let seed = str_field(v, "serializedSeed")?;
                let label = v.get("name").and_then(Value::as_str).unwrap_or_default();
                Some(WaveItem { label: label.to_owned(), seed: seed.to_owned() })
            })
            .collect();
        if !items.is_empty() {
            groups.push(WaveGroup { key: key.into(), title: title.into(), items });
        }
    }
    fallback_groups()
        .into_iter()
        .map(|f| groups.iter().find(|g| g.key == f.key).cloned().unwrap_or(f))
        .collect()
}

/// Выбор из Settings.waveSeeds: сид → группа, в которой он есть.
pub fn selection_from_seeds(groups: &[WaveGroup], seeds: &str) -> BTreeMap<String, String> {
    let mut selection = BTreeMap::new();
    for seed in seeds.split(',').filter(|s| !s.is_empty()) {
        for group in groups {
            if group.items.iter().any(|i| i.seed == seed) {
                selection.insert(group.key.clone(), seed.to_owned());
            }
        }
    }
    selection
}

/// Сиды сессии: станция — она одна; иначе занятие (или user:onyourwave) + остальные настройки.
pub fn session_seeds(station: &str, selection: &BTreeMap<String, String>) -> Vec<String> {
    if !station.is_empty() {
        return vec![station.to_owned()];
    }
    let context = selection.get("context").cloned().unwrap_or_else(|| WAVE_SEED.to_owned());
    std::iter::once(context)
        .chain(selection.iter().filter(|(k, _)| k.as_str() != "context").map(|(_, s)| s.clone()))
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveSnapshot {
    pub groups: Arc<Vec<WaveGroup>>,
    /// key группы → сид (Wave.selection)
    pub selection: BTreeMap<String, String>,
    /// плеер играет волну (Player.source == "wave")
    pub active: bool,
    pub loading: bool,
    pub error_text: String,
    /// волна по исполнителю/треку ("" — «Моя волна»)
    pub station_title: String,
    pub station: String,
    pub room_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveEvent {
    GroupsChanged,
    SelectionChanged,
    /// active/loading/stationTitle
    StateChanged,
    ErrorChanged,
}

#[derive(Default)]
struct Session {
    snap: WaveSnapshot,
    session_id: String,
    batch_id: String,
    /// id:album последних принятых, уникальных по track_id треков
    recent: Vec<String>,
    heard: Vec<String>,
    cloud: Vec<String>,
    heard_attempt: Option<(u64,YmClient,i64)>,
    feedback_attempt: Option<FeedbackAttempt>,
    owner: Option<i64>,
    owner_client: Option<YmClient>,
    experimental_seeds: Option<Vec<String>>,
    /// Per-track feedback must use the batch that actually supplied the recording.
    feedback_by_track: HashMap<String, BatchIdentity>,
    radio_started: Vec<String>,
    fetching: bool,
    epoch: u64,
}

impl Session {
    fn bind_owner(&mut self, owner: Option<i64>) {
        if self.owner != owner {
            self.owner = owner;
            self.owner_client=None;
            self.experimental_seeds=None;
            self.snap.room_id=None;
            self.snap.station.clear();
            self.snap.station_title.clear();
            self.epoch += 1;
            self.recent.clear();
            self.heard.clear();self.cloud.clear();self.heard_attempt=None;self.feedback_attempt=None;
            self.feedback_by_track.clear();self.radio_started.clear();
            self.session_id.clear();
            self.batch_id.clear();
            self.fetching = false;
            self.snap.loading = false;
        }
    }

    fn remember(&mut self, track: &TrackItem) {
        if let Some(full)=catalog_full_id(track) {
            let bare=full.split(':').next();
            self.recent.retain(|id| id.split(':').next()!=bare);
            self.recent.push(full);
        }
        self.trim_recent();
    }

    fn trim_recent(&mut self) {
        if self.recent.len() > RECENT {
            self.recent.drain(..self.recent.len() - RECENT);
        }
        self.feedback_by_track.retain(|track, _| self.recent.iter().any(|id| id.split(':').next() == Some(track.as_str())));
    }

    fn take(&mut self, sequence: &[SequenceItem], excluded: &[TrackItem]) -> Vec<TrackItem> {
        // The same recording on another album or a composite ID is still a repeat.
        let mut seen: HashSet<String> = self.recent.iter()
            .chain(self.heard.iter().filter(|_|self.snap.room_id.is_none()))
            .chain(self.cloud.iter().filter(|_|self.snap.room_id.is_none()))
            .filter_map(|id| id.split(':').next().map(str::to_owned))
            .chain(excluded.iter().filter_map(|t|catalog_identity(t).map(|(id,_)|id.to_owned())))
            .collect();
        let items: Vec<TrackItem> = sequence.iter().filter_map(|s| s.track.as_ref())
            .map(TrackItem::from_track)
            .filter(|t| t.available && !t.blocked() && catalog_identity(t).is_some_and(|(id,_)|seen.insert(id.to_owned())))
            .collect();
        self.recent.extend(items.iter().filter_map(catalog_full_id));
        self.trim_recent();
        items
    }

    fn remember_batch(&mut self, items: &[TrackItem], seeds:&str) {
        for track in items {
            if let Some((id,_))=catalog_identity(track) { self.feedback_by_track.insert(id.to_owned(),BatchIdentity{
                reference:catalog_full_id(track).expect("validated catalog ID"),
                radio:RadioContext{session:self.session_id.clone(),batch:self.batch_id.clone(),seeds:seeds.to_owned()},
                private:self.snap.room_id.is_some(),
            }); }
        }
        self.trim_recent();
    }

    fn batch_identity(&self,track:&TrackItem,context:&PlayContext)->Option<&BatchIdentity>{
        if context.kind!="wave"{return None;}
        let (id,_)=catalog_identity(track)?;
        let meta=self.feedback_by_track.get(id)?;
        if meta.private!=(context.from==PRIVATE_ROOM_FROM)||meta.reference!=catalog_full_id(track)?||meta.radio.session.is_empty(){return None;}
        Some(meta)
    }

    fn first_radio_start(&mut self,session:&str)->bool {
        if session.is_empty()||self.radio_started.iter().any(|s|s==session){return false;}
        if self.radio_started.len()>=64{self.radio_started.remove(0);}
        self.radio_started.push(session.to_owned());true
    }

    fn exclusions(&self,queue:&[TrackItem])->Vec<String>{
        let mut seen=HashSet::new();
        // Keep the live queue first, then actual heard recordings/cloud history.
        // Offered but never heard candidates must not crowd actual listening out of the server queue.
        let active=queue.iter().filter_map(catalog_full_id);
        let heard=self.heard.iter().rev().filter(|_|self.snap.room_id.is_none()).cloned();
        let cloud=self.cloud.iter().filter(|_|self.snap.room_id.is_none()).cloned();
        // Reserve space even when a long active queue or history alone exceeds RECENT.
        active.clone().take(8).chain(heard.clone().take(36)).chain(cloud.clone().take(16))
            .chain(heard).chain(cloud).chain(active).chain(self.recent.iter().rev().cloned())
            .filter(|id|valid_recent(id)&&seen.insert(id.split(':').next().unwrap_or_default().to_owned())).take(RECENT).collect()
    }
    #[cfg(test)]
    fn batch(&self) -> Option<String> {
        Some(self.batch_id.clone()).filter(|b| !b.is_empty())
    }
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct RadioContext { pub session:String,pub batch:String,pub seeds:String }
#[derive(Clone,Debug)]
struct BatchIdentity { reference:String,radio:RadioContext,private:bool }
struct FeedbackAttempt {
    attempt:u64, client:YmClient, radio:RadioContext, track:String,
    context:PlayContext, audible:bool,
}
fn numeric_id(id:&str)->bool {!id.is_empty() && id.len()<=32 && id.bytes().all(|b|b.is_ascii_digit()) && id.bytes().any(|b|b!=b'0')}
fn valid_recent(id:&str)->bool{let mut p=id.split(':');numeric_id(p.next().unwrap_or_default())&&p.next().is_none_or(numeric_id)&&p.next().is_none()}
fn remember_heard(rows:&mut Vec<String>,id:String){
    if !valid_recent(&id){return;}
    let track=id.split(':').next();rows.retain(|s|s.split(':').next()!=track);rows.push(id);
    if rows.len()>HEARD {rows.drain(..rows.len()-HEARD);}
}

pub struct WaveService {
    rt: Handle,
    snapshot: watch::Sender<WaveSnapshot>,
    events: broadcast::Sender<WaveEvent>,
    auth: Arc<AuthService>,
    player: PlayerHandle,
    settings: Arc<SettingsStore>,
    no_report: bool,
    feedback_tx: tokio::sync::mpsc::Sender<(YmClient,String,RotorFeedback)>,
    state: Mutex<Session>,
    me: Weak<WaveService>,
}

impl WaveService {
    /// Подписки: AuthEvent::SignedIn → rotor_wave_settings; события плеера (QueueChanged → active,
    /// TrackStarted/TrackEnded → feedback, NeedMore(FEEDER) → следующая партия); LibraryEvent::Feedback → like/unlike/dislike.
    /// Выбор восстанавливается из Settings.waveSeeds.
    pub fn new(
        rt: Handle,
        auth: Arc<AuthService>,
        player: PlayerHandle,
        library: Arc<LibraryService>,
        settings: Arc<SettingsStore>,
        no_report: bool,
    ) -> Arc<Self> {
        let groups = fallback_groups();
        let selection = selection_from_seeds(&groups, &settings.get_str(SettingKey::WaveSeeds));
        let snap = WaveSnapshot { groups: Arc::new(groups), selection, ..WaveSnapshot::default() };
        let mut auth_events = auth.subscribe();
        let mut player_events = player.subscribe().events;
        let mut library_events = library.subscribe();
        let (feedback_tx,mut feedback_rx)=tokio::sync::mpsc::channel::<(YmClient,String,RotorFeedback)>(64);
        let feedback_auth=auth.clone();
        rt.spawn(async move{while let Some((client,session,feedback))=feedback_rx.recv().await{
            if !feedback_auth.client().is_some_and(|c|c.same_session(&client)){continue;}
            if !matches!(tokio::time::timeout(std::time::Duration::from_secs(8),client.rotor_session_feedback(&session,&feedback)).await,Ok(Ok(()))){tracing::warn!("Обратная связь волны не подтверждена");}
        }});
        let service = Arc::new_cyclic(|me| WaveService {
            rt: rt.clone(),
            snapshot: watch::Sender::new(snap.clone()),
            events: broadcast::channel(64).0,
            auth,
            player,
            settings,
            no_report,
            feedback_tx,
            state: Mutex::new(Session { snap, ..Session::default() }),
            me: me.clone(),
        });

        let weak = Arc::downgrade(&service);
        rt.spawn(async move {
            loop {
                let event = auth_events.recv().await;
                let Some(me) = weak.upgrade() else { return };
                match event {
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {
                        let current=me.auth.session();
                        let owner=current.as_ref().map(|(_,a)|a.uid);
                        let client=current.map(|(c,_)|c);
                        let stop_room = me.update(|st| {
                            let was_loading=st.snap.loading;
                            let changed=st.owner!=owner || st.owner_client.as_ref().is_some_and(|old| !client.as_ref().is_some_and(|new|old.same_session(new)));
                            let stop=changed && st.snap.room_id.is_some();
                            if changed && st.owner==owner {st.bind_owner(None);}
                            st.bind_owner(owner);
                            st.owner_client=client;
                            let events=if changed || was_loading!=st.snap.loading {vec![WaveEvent::StateChanged]}else{Vec::new()};
                            (stop,events)
                        });
                        if stop_room && me.player.snapshot().context.from==PRIVATE_ROOM_FROM {me.player.clear_private_room();}
                        if owner.is_some() { me.load_settings(); }
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        });

        let weak = Arc::downgrade(&service);
        rt.spawn(async move {
            loop {
                let event = player_events.recv().await;
                let Some(me) = weak.upgrade() else { return };
                match event {
                    Ok(PlayerEvent::QueueChanged) => me.update_active(),
                    Ok(PlayerEvent::TrackStarted(ev)) => me.on_track_prepared(&ev),
                    Ok(PlayerEvent::TrackAudible(ev)) => me.on_track_started(&ev),
                    Ok(PlayerEvent::TrackEnded(ev)) => me.on_track_ended(&ev),
                    Ok(PlayerEvent::NeedMore(feeder)) if feeder == FEEDER => me.more(),
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(_)) => {let mut st=lock(&me.state);st.heard_attempt=None;st.feedback_attempt=None;drop(st);me.update_active();},
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        });

        let weak = Arc::downgrade(&service);
        rt.spawn(async move {
            loop {
                match library_events.recv().await {
                    Ok(LibraryEvent::Feedback { kind, track }) => match weak.upgrade() {
                        Some(me) => me.on_like_feedback(kind, &track),
                        None => return,
                    },
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        });
        service
    }

    /// Большая кнопка: «Моя волна» или пауза/продолжение, если она уже играет (и это не станция).
    pub fn play(&self) {
        let (active, station_empty, valid_session) = {
            let st = lock(&self.state);
            (st.snap.active, st.snap.station.is_empty(), self.owns_epoch(&st, st.epoch) && !st.session_id.is_empty())
        };
        if active && station_empty && valid_session && self.owns_feeder() {
            self.player.toggle_play();
        } else {
            self.set_station("", "");
            self.start(false);
        }
    }

    /// Волна от исполнителя/трека: сид artist:ID или track:ID, без настроек «Моей волны».
    pub fn play_station(&self, seed: String, title: String) {
        self.set_station(&seed, &title);
        self.start(false);
    }

    pub fn play_room(&self,room:&WaveRoom){
        let Some((_,account))=self.auth.session() else {self.set_error("Войдите в аккаунт");return};
        let Some(seeds)=room.playable_seeds().filter(|_|room.is_active_member(account.uid)) else{self.set_error("Совместная волна неактивна или недоступна для аккаунта");return};
        self.set_experiment_station(seeds.to_vec(),room.name.as_deref().unwrap_or("Совместная волна"),Some(room.id.clone()));
        self.start(false);
    }
    fn set_experiment_station(&self,seeds:Vec<String>,title:&str,room_id:Option<String>){
        self.update(|st|{
            if st.snap.room_id!=room_id {st.recent.clear();}
            st.session_id.clear();st.batch_id.clear();st.feedback_by_track.clear();
            st.experimental_seeds=Some(seeds);
            st.snap.station="experimental".into();
            st.snap.station_title=title.into();
            st.snap.room_id=room_id;
            ((),vec![WaveEvent::StateChanged])
        });
    }
    pub fn leave_room(&self,id:&str){
        let stop=self.update(|st|{
            if st.snap.room_id.as_deref()!=Some(id){return(false,Vec::new())}
            st.epoch+=1;st.fetching=false;st.snap.loading=false;st.recent.clear();st.experimental_seeds=None;st.snap.room_id=None;st.snap.station.clear();st.snap.station_title.clear();st.session_id.clear();st.batch_id.clear();st.feedback_by_track.clear();
            (true,vec![WaveEvent::StateChanged])
        });
        if stop && self.player.snapshot().context.from==PRIVATE_ROOM_FROM {self.player.clear_private_room();}
    }

    /// Выбрать вариант; повторный выбор того же — снять. Пишет Settings.waveSeeds; если волна играет — пересоздать
    /// сессию (станция сбрасывается) и заменить всё после текущего трека.
    pub fn select(&self, key: String, seed: String) {
        let (seeds, active) = self.update(|st| {
            let selection = &mut st.snap.selection;
            if selection.get(&key) == Some(&seed) {
                selection.remove(&key);
            } else {
                selection.insert(key, seed);
            }
            let seeds = selection.values().cloned().collect::<Vec<_>>().join(",");
            ((seeds, st.snap.active), vec![WaveEvent::SelectionChanged])
        });
        self.settings.set(SettingKey::WaveSeeds, SettingValue::Str(seeds));
        if active {
            let private=self.snapshot().room_id.is_some();
            self.set_station("", "");
            self.start(!private);
        }
    }

    pub fn snapshot(&self) -> WaveSnapshot {
        self.snapshot.borrow().clone()
    }

    pub fn watch(&self) -> watch::Receiver<WaveSnapshot> {
        self.snapshot.subscribe()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<WaveEvent> {
        self.events.subscribe()
    }

    // --- сессия ----------------------------------------------------------

    fn start(&self, replace: bool) {
        let Some((client, account)) = self.auth.session() else {
            self.set_error("Войдите в аккаунт, чтобы слушать волну");
            return;
        };
        let Some(me) = self.me.upgrade() else { return };
        let previous = self.player.snapshot();
        let replace = replace && previous.feeder == Some(FEEDER) && {
            let st = lock(&self.state);
            st.owner == Some(account.uid) && st.owner_client.as_ref().is_some_and(|c|c.same_session(&client)) && !st.session_id.is_empty()
        };
        let current = if replace { previous.track } else { None };
        let epoch = self.update(|st| {
            if st.owner!=Some(account.uid)||!st.owner_client.as_ref().is_some_and(|c|c.same_session(&client)) {
                // Explicit seeds were selected under the live session immediately before start.
                let selected=(st.experimental_seeds.take(),st.snap.room_id.take(),st.snap.station.clone(),st.snap.station_title.clone());
                // Reauthentication with the same UID must not reuse a prior session/batch map.
                if st.owner==Some(account.uid){st.bind_owner(None);}
                st.bind_owner(Some(account.uid));
                st.experimental_seeds=selected.0;st.snap.room_id=selected.1;st.snap.station=selected.2;st.snap.station_title=selected.3;
            }
            st.owner_client=Some(client.clone());
            st.epoch += 1;
            st.fetching = false;
            if let Some(track) = current.as_ref() { st.remember(track); }
            st.snap.loading = true;
            st.snap.error_text.clear();
            (st.epoch, vec![WaveEvent::StateChanged, WaveEvent::ErrorChanged])
        });
        self.rt.spawn(async move {
            // One bounded, metadata-only read when entering a personal wave.
            if !me.no_report && me.snapshot().room_id.is_none() {
                if let Ok(Ok(ids))=tokio::time::timeout(std::time::Duration::from_secs(3),client.cloud_history_ids(account.uid)).await {
                    let mut st=lock(&me.state);if me.owns_epoch(&st,epoch)&&st.snap.room_id.is_none(){st.cloud=ids.into_iter().filter(|id|valid_recent(id)).take(HEARD).collect();}
                }
            }
            let result = me.fetch_batch(&client, epoch, String::new(), replace, false).await;
            me.update(|st| {
                if !me.owns_epoch(st, epoch) { return ((), Vec::new()); }
                st.snap.loading = false;
                let mut events = vec![WaveEvent::StateChanged];
                if replace && !me.owns_feeder() || !replace && !Arc::ptr_eq(&previous.queue, &me.player.snapshot().queue) {
                    return ((), events);
                }
                let error = match result {
                    Ok(Some((session_id, batch_id, items, seeds))) => {
                        st.session_id = session_id;
                        st.batch_id = batch_id;
                        st.remember_batch(&items,&seeds);
                        if replace && me.owns_feeder() {
                            me.player.replace_upcoming(items, FEEDER);
                        } else {
                            me.player.play_items(items, 0, PlayContext::new("wave", if st.snap.room_id.is_some(){PRIVATE_ROOM_FROM}else{WAVE_FROM}), Some(FEEDER));
                        }
                        None
                    }
                    Ok(None) => None,
                    Err(error) => Some(error),
                };
                if let Some(text) = error
                    && st.snap.error_text != text
                {
                    st.snap.error_text = text;
                    events.push(WaveEvent::ErrorChanged);
                }
                ((), events)
            });
        });
    }

    /// Разные партии могут пересекаться, даже если API получил очередь недавних треков.
    /// Возвращаем только новые треки; при пустом ответе пробуем ограниченное число раз.
    async fn fetch_batch(
        &self, client: &YmClient, epoch: u64,
        mut session_id: String,
        keep_current: bool, append: bool,
    ) -> Result<Option<(String, String, Vec<TrackItem>, String)>, String> {
        for attempt in 0..MAX_BATCH_ATTEMPTS {
            let (seeds, queue, room_id) = {
                let mut st = lock(&self.state);
                if !self.owns_epoch(&st, epoch) || (keep_current || append) && !self.owns_feeder() { return Ok(None); }
                if keep_current || append {
                    if let Some(track) = self.player.snapshot().track.as_ref() { st.remember(track); }
                }
                let player=self.player.snapshot();
                // Never send a prior private-room queue into a public session (or vice versa).
                let same_privacy=(player.context.from==PRIVATE_ROOM_FROM)==st.snap.room_id.is_some();
                let active=if same_privacy && (keep_current||append||st.snap.room_id.is_none()&&player.feeder==Some(FEEDER)) { &player.queue[(player.current_index.max(0) as usize).min(player.queue.len())..] } else {&[]};
                (st.experimental_seeds.clone().unwrap_or_else(||session_seeds(&st.snap.station, &st.snap.selection)), st.exclusions(active),st.snap.room_id.clone())
            };
            // Revalidate membership and exact server seeds on every renewed/fetched
            // private batch. A disabled or exited room cannot silently become My Wave.
            let mut seeds=seeds;
            if let Some(id)=&room_id {
                let room=client.wave_room(id).await.map_err(|_|"Не удалось проверить совместную волну".to_owned())?;
                let uid=self.auth.account().map(|a|a.uid).ok_or("Войдите в аккаунт")?;
                let Some(valid)=room.playable_seeds().filter(|_|room.id==*id && room.is_active_member(uid)) else{return Err("Совместная волна больше недоступна".into());};
                if valid!=seeds.as_slice(){seeds=valid.to_vec();session_id.clear();}
                if !self.owns_epoch(&lock(&self.state),epoch){return Ok(None);}
            }
            let response = if session_id.is_empty() {
                client.rotor_session_new(&RotorSessionNew {
                    seeds:seeds.clone(), queue: (!queue.is_empty()).then_some(queue), include_tracks_in_response: true,
                    incognito:room_id.as_ref().map(|_|true),include_wave_model:room_id.as_ref().map(|_|true),
                }).await
            } else {
                client.rotor_session_tracks(&session_id, &queue).await
            }.map_err(|e| format!("Не удалось загрузить волну: {e}"))?;
            let mut st = lock(&self.state);
            if !self.owns_epoch(&st, epoch) || (keep_current || append) && !self.owns_feeder() { return Ok(None); }
            if room_id.is_some(){st.experimental_seeds=Some(seeds.clone());}
            if response.unknown_session.unwrap_or(false) {
                session_id.clear();
                continue;
            }
            if let Some(id) = response.radio_session_id.filter(|id| !id.is_empty()) { session_id = id; }
            // No batch ID in this response must not be attributed to its preceding batch.
            let batch_id=response.batch_id.filter(|id|!id.is_empty()).unwrap_or_default();
            let sequence = response.sequence.as_deref().unwrap_or_default();
            if sequence.is_empty() || session_id.is_empty() {
                session_id.clear();
                continue;
            }
            let now = self.player.snapshot();
            let same_privacy=(now.context.from==PRIVATE_ROOM_FROM)==room_id.is_some();
            let excluded = if same_privacy && (append || !keep_current && room_id.is_none() && now.feeder==Some(FEEDER)) {
                &now.queue[(now.current_index.max(0) as usize).min(now.queue.len())..]
            } else if keep_current && same_privacy {
                now.track.as_slice()
            } else { &[] };
            let items = st.take(sequence, excluded);
            if !items.is_empty() { return Ok(Some((session_id, batch_id, items, seeds.join(",")))); }
            // Try the same session once, then recreate it with the same exclusion history.
            if attempt + 2 == MAX_BATCH_ATTEMPTS { session_id.clear(); }
        }
        Err("Волна не прислала новых треков — попробуйте другие настройки".into())
    }

    /// Плееру не хватает треков впереди — следующая партия.
    fn more(&self) {
        let Some((client, account)) = self.auth.session() else { return };
        let Some(me) = self.me.upgrade() else { return };
        let (epoch, session_id) = {
            let mut st = lock(&self.state);
            if st.owner != Some(account.uid) || st.fetching || st.snap.loading ||
                st.session_id.is_empty() || !self.owns_feeder() {
                return;
            }
            st.fetching = true;
            (st.epoch, st.session_id.clone())
        };
        self.rt.spawn(async move {
            let result = me.fetch_batch(&client, epoch, session_id, true, true).await;
            me.update(|st| {
                if !me.owns_epoch(st, epoch) { return ((), Vec::new()); }
                st.fetching = false;
                if !me.owns_feeder() { return ((), Vec::new()); }
                let error = match result {
                    Ok(Some((session_id, batch_id, items, seeds))) => {
                        st.session_id = session_id;
                        st.batch_id = batch_id;
                        st.remember_batch(&items,&seeds);
                        me.player.append_tracks(items, FEEDER);
                        String::new()
                    }
                    Ok(None) => return ((), Vec::new()),
                    Err(text) => {
                        if st.snap.room_id.is_some() && text=="Совместная волна больше недоступна" {
                            st.epoch+=1;st.session_id.clear();st.feedback_by_track.clear();
                            if me.player.snapshot().context.from==PRIVATE_ROOM_FROM {me.player.clear_private_room();}
                        }
                        text
                    },
                };
                if st.snap.error_text != error {
                    st.snap.error_text = error;
                    ((), vec![WaveEvent::ErrorChanged])
                } else { ((), Vec::new()) }
            });
        });
    }

    fn owns_epoch(&self, st: &Session, epoch: u64) -> bool {
        st.epoch == epoch && st.owner.is_some() && self.auth.account().map(|a| a.uid) == st.owner
            && st.owner_client.as_ref().is_none_or(|old|self.auth.client().is_some_and(|new|old.same_session(&new)))
    }

    fn owns_feeder(&self) -> bool {
        self.player.snapshot().feeder == Some(FEEDER)
    }

    // --- обратная связь --------------------------------------------------

    fn event_now() -> RotorEvent {
        RotorEvent { timestamp: ym_api::client::utc_now_iso(), ..RotorEvent::default() }
    }

    /// Immutable original batch/seed evidence for the modern personal history report.
    /// A clone of the exact selected client is required, not the current UID alone.
    pub(crate) fn radio_context(&self,track:&TrackItem,context:&PlayContext,client:&YmClient)->Option<RadioContext>{
        if context.from==PRIVATE_ROOM_FROM{return None;}
        let (live,account)=self.auth.session()?;
        if !live.same_session(client){return None;}
        let st=lock(&self.state);
        if st.owner!=Some(account.uid)||!st.owner_client.as_ref().is_some_and(|c|c.same_session(client)){return None;}
        let meta=st.batch_identity(track,context)?;
        (!meta.radio.batch.is_empty()&&!meta.radio.seeds.is_empty()).then(||meta.radio.clone())
    }

    fn on_track_prepared(&self,event:&TrackStarted){
        let selected=self.auth.session_at(event.selected_at);
        let mut st=lock(&self.state);
        let feedback=selected.as_ref().and_then(|(client,account)|{
            if st.owner!=Some(account.uid)||!st.owner_client.as_ref().is_some_and(|c|c.same_session(client)){return None;}
            let meta=st.batch_identity(&event.track,&event.context)?;
            Some(FeedbackAttempt{attempt:event.attempt,client:client.clone(),radio:meta.radio.clone(),track:meta.reference.clone(),context:event.context.clone(),audible:false})
        });
        st.heard_attempt=selected.map(|(client,account)|(event.attempt,client,account.uid));
        st.feedback_attempt=feedback;
    }
    fn on_track_started(&self,event:&TrackStarted){
        if event.heard_start.is_none(){return;}
        let mut st=lock(&self.state);
        let full=catalog_full_id(&event.track);
        // A known replaced recommendation may inform local repetition avoidance,
        // never the account's cloud history or Rotor playback feedback.
        if st.heard_attempt.as_ref().is_some_and(|(attempt,client,uid)|*attempt==event.attempt&&st.owner==Some(*uid)&&st.owner_client.as_ref().is_some_and(|c|c.same_session(client))&&self.auth.session().is_some_and(|(c,a)|a.uid==*uid&&c.same_session(client))) && event.context.from!=PRIVATE_ROOM_FROM {
            if let Some(id)=full.as_ref(){remember_heard(&mut st.heard,id.clone());}
        }
        let Some(f)=st.feedback_attempt.as_mut().filter(|f| f.attempt==event.attempt && full.as_deref()==Some(f.track.as_str()) && f.context==event.context && !f.audible && event.catalog && self.auth.client().is_some_and(|c|c.same_session(&f.client))) else{return;};
        let (client,radio,track,private)=(f.client.clone(),f.radio.clone(),f.track.clone(),f.context.from==PRIVATE_ROOM_FROM);
        let batch=(!radio.batch.is_empty()).then_some(radio.batch);
        // Radio start is only sent when the first verified catalog recording in that
        // actual session has become audible, and always precedes trackStarted FIFO.
        if !st.radio_started.iter().any(|id|id==&radio.session){
            if !self.send_feedback(&client,radio.session.clone(),RotorFeedback{event:RotorEvent{kind:"radioStarted".into(),..Self::event_now()},batch_id:batch.clone(),from:(!private).then(||"lunavo-desktop".into())}){return;}
            st.first_radio_start(&radio.session);
        }
        if self.send_feedback(&client,radio.session,RotorFeedback{event:RotorEvent{kind:"trackStarted".into(),track_id:Some(track),..Self::event_now()},batch_id:batch,from:None}){
            if let Some(f)=st.feedback_attempt.as_mut(){f.audible=true;}
        }
    }
    fn on_track_ended(&self,event:&TrackEnded){
        let mut st=lock(&self.state);
        let full=catalog_full_id(&event.track);
        let Some(f)=st.feedback_attempt.take().filter(|f| f.attempt==event.attempt && full.as_deref()==Some(f.track.as_str()) && f.context==event.context && f.audible && self.auth.client().is_some_and(|c|c.same_session(&f.client))) else{return;};
        if !event.played.is_finite()||event.played<1. {return;}
        let kind=if event.natural{"trackFinished"}else{"skip"};
        let length=(event.natural&&event.duration_seconds.is_finite()&&event.duration_seconds>0.).then_some(event.duration_seconds);
        let feedback=RotorFeedback{event:RotorEvent{kind:kind.into(),track_id:Some(f.track),total_played_seconds:Some(event.played),track_length_seconds:length,..Self::event_now()},batch_id:(!f.radio.batch.is_empty()).then_some(f.radio.batch),from:None};
        self.send_feedback(&f.client,f.radio.session,feedback);
    }

    /// Лайк/дизлайк во время волны — подсказка рекомендациям (коллекцию меняет Library).
    fn on_like_feedback(&self, kind: FeedbackKind, track: &TrackItem) {
        let player=self.player.snapshot();
        let full=catalog_full_id(track);
        let st=lock(&self.state);
        let Some(f)=st.feedback_attempt.as_ref().filter(|f|f.attempt==player.attempt&&full.as_deref()==Some(f.track.as_str())&&f.context==player.context&&f.audible&&self.auth.client().is_some_and(|c|c.same_session(&f.client))) else{return;};
        let (client,radio,track_id)=(f.client.clone(),f.radio.clone(),f.track.clone());
        drop(st);
        let current=player.track.as_ref().and_then(catalog_full_id).as_deref()==Some(track_id.as_str());
        let played = if current { player.played_seconds } else { 0.0 };
        let event = RotorEvent {
            kind: kind.as_str().into(),
            track_id: Some(track_id),
            total_played_seconds: (kind == FeedbackKind::Dislike).then(|| (played * 10.0).round() / 10.0),
            ..Self::event_now()
        };
        self.send_feedback(&client,radio.session,RotorFeedback{event,batch_id:(!radio.batch.is_empty()).then_some(radio.batch),from:None});
    }

    fn send_feedback(&self, client: &YmClient, session_id: String, feedback: RotorFeedback) -> bool {
        if self.no_report {
            tracing::warn!("волна: обратная связь не отправлена (YAMUSIC_NO_REPORT): {}", feedback.event.kind);
            return false;
        }
        self.feedback_tx.try_send((client.clone(),session_id,feedback)).is_ok()
    }

    // --- служебное -------------------------------------------------------

    fn load_settings(&self) {
        let Some(client) = self.auth.client() else { return };
        let Some(me) = self.me.upgrade() else { return };
        self.rt.spawn(async move {
            match client.rotor_wave_settings(WAVE_SEED).await {
                Ok(value) if !value.is_null() => {
                    let groups = groups_from_api(&value);
                    me.update(|st| {
                        st.snap.groups = Arc::new(groups);
                        ((), vec![WaveEvent::GroupsChanged])
                    });
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("волна: настройки не загрузились: {e}"),
            }
        });
    }

    fn update_active(&self) {
        let active = self.player.snapshot().source() == "wave";
        self.update(|st| {
            if st.snap.active == active {
                return ((), Vec::new());
            }
            st.snap.active = active;
            if !active {
                // ответы старой сессии больше не нужны
                st.epoch += 1;
                st.fetching = false;
                st.snap.loading = false;
            }
            ((), vec![WaveEvent::StateChanged])
        });
    }

    fn set_station(&self, seed: &str, title: &str) {
        self.update(|st| {
            if st.snap.station == seed && st.snap.station_title == title && st.experimental_seeds.is_none() {
                return ((), Vec::new());
            }
            if st.snap.room_id.is_some(){st.recent.clear();st.session_id.clear();st.batch_id.clear();st.feedback_by_track.clear();}
            st.experimental_seeds=None;st.snap.room_id=None;
            st.snap.station = seed.to_owned();
            st.snap.station_title = title.to_owned();
            ((), vec![WaveEvent::StateChanged])
        });
    }

    fn set_error(&self, text: &str) {
        self.update(|st| {
            if st.snap.error_text == text {
                return ((), Vec::new());
            }
            st.snap.error_text = text.to_owned();
            ((), vec![WaveEvent::ErrorChanged])
        });
    }

    /// Изменить состояние; при событиях снимок обновляется до их рассылки.
    fn update<R>(&self, f: impl FnOnce(&mut Session) -> (R, Vec<WaveEvent>)) -> R {
        let mut st = lock(&self.state);
        let (result, events) = f(&mut st);
        if !events.is_empty() {
            self.snapshot.send_replace(st.snap.clone());
            for event in events {
                let _ = self.events.send(event);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fallback_shape() {
        let groups = fallback_groups();
        let keys: Vec<_> = groups.iter().map(|g| g.key.as_str()).collect();
        assert_eq!(keys, ["context", "diversity", "moodEnergy", "language"]);
        assert_eq!(groups[0].items.len(), 7);
        assert_eq!(groups[2].items[1], WaveItem { label: "Весёлое".into(), seed: "settingMoodEnergy:fun".into() });
        assert_eq!(
            serde_json::to_value(&groups[3]).unwrap()["items"][2],
            json!({"label": "Без слов", "seed": "settingLanguage:without-words"})
        );
    }

    #[test]
    fn groups_from_settings() {
        let ws = json!({
            "blocks": [
                {"type": "contexts", "items": [
                    {"id": {"type": "activity", "tag": "workout"}, "name": "Спорт"},
                    {"station": {"id": {"type": "genre", "tag": "rock"}, "name": "Рок"}},
                    {"id": {"type": "x", "tag": "y"}, "name": ""}
                ]},
                {"type": "other", "items": [{"id": {"type": "a", "tag": "b"}, "name": "Нет"}]}
            ],
            "settingRestrictions": {
                "diversity": {"type": "enum", "name": "d", "possibleValues": [
                    {"value": "default", "name": "Любое", "serializedSeed": "settingDiversity:default", "unspecified": true},
                    {"value": "favorite", "name": "Любимое", "serializedSeed": "settingDiversity:favorite"},
                    {"value": "x", "name": "Без сида"}
                ]},
                "language": {"type": "enum", "name": "l", "possibleValues": []}
            }
        });
        let groups = groups_from_api(&ws);
        assert_eq!(groups.len(), 4);
        assert_eq!(groups[0].title, "Занятие");
        assert_eq!(
            groups[0].items,
            [
                WaveItem { label: "Спорт".into(), seed: "activity:workout".into() },
                WaveItem { label: "Рок".into(), seed: "genre:rock".into() }
            ]
        );
        assert_eq!(groups[1].items, [WaveItem { label: "Любимое".into(), seed: "settingDiversity:favorite".into() }]);
        // недостающее — из запасного списка
        assert_eq!(groups[2], fallback_groups()[2]);
        assert_eq!(groups[3], fallback_groups()[3]);
        assert_eq!(groups_from_api(&json!({})), fallback_groups());
    }

    #[test]
    fn selection_and_seeds() {
        let groups = fallback_groups();
        let selection = selection_from_seeds(&groups, "settingDiversity:discover,,unknown:1,activity:workout");
        assert_eq!(selection.len(), 2);
        assert_eq!(selection["diversity"], "settingDiversity:discover");
        assert_eq!(selection["context"], "activity:workout");
        assert_eq!(session_seeds("", &selection), ["activity:workout", "settingDiversity:discover"]);
        assert_eq!(session_seeds("track:5", &selection), ["track:5"]);
        assert_eq!(session_seeds("", &BTreeMap::new()), [WAVE_SEED]);
    }

    #[test]
    fn recent_is_bounded() {
        let mut session = Session { recent: (0..RECENT).map(|i| i.to_string()).collect(), ..Session::default() };
        session.take(&[], &[]);
        assert_eq!(session.recent.len(), RECENT);
        assert!(session.batch().is_none());
        session.batch_id = "b".into();
        assert_eq!(session.batch().as_deref(), Some("b"));
    }
    pub(super) fn sequence(id: &str, album: &str) -> SequenceItem {
        serde_json::from_value(json!({"track": {"id": id, "albums": [{"id": album}]}})).unwrap()
    }

    fn ids(items: &[TrackItem]) -> Vec<&str> {
        items.iter().map(|t| t.track_id.as_str()).collect()
    }

    #[test]
    fn duplicate_rotor_tracks_and_album_variants_are_not_queued() {
        let mut session = Session::default();
        let first = session.take(&[sequence("1", "10"), sequence("1", "11"), sequence("2", "20")], &[]);
        assert_eq!(ids(&first), ["1", "2"]);
        assert_eq!(session.recent, ["1:10", "2:20"]);
        let next = session.take(&[sequence("2", "21"), sequence("1", "12"), sequence("3", "30"), sequence("3", "30")], &[]);
        assert_eq!(ids(&next), ["3"]);
        assert!(session.take(&[sequence("3", "31"), sequence("1", "10")], &[]).is_empty());
        assert_eq!(session.recent, ["1:10", "2:20", "3:30"]);
        let retried = session.take(&[sequence("3", "30"), sequence("4", "40")], &[]);
        assert_eq!(ids(&retried), ["4"]);
    }

    #[test]
    fn recent_is_a_sliding_window_and_retains_current_on_renewal() {
        let mut session = Session::default();
        for n in 1..=(RECENT+1) {
            session.take(&[sequence(&n.to_string(), "10")], &[]);
        }
        assert_eq!(session.recent.len(), RECENT);
        assert_eq!(session.recent[0], "2:10");
        let current = TrackItem { track_id: "1".into(), album_id: "20".into(), ..Default::default() };
        session.remember(&current);
        assert_eq!(session.recent.last().unwrap(), "1:20");
        let upcoming = TrackItem { track_id: "999".into(), ..Default::default() };
        assert!(session.take(&[sequence("1", "30"), sequence("999", "30")], &[upcoming]).is_empty());
        session.bind_owner(Some(123));
        assert!(session.recent.is_empty());
        session.take(&[sequence("1", "30")], &[]);
        let epoch = session.epoch;
        session.bind_owner(Some(123));
        assert_eq!(session.epoch, epoch);
        assert_eq!(session.recent, ["1:30"]);
        session.bind_owner(Some(456));
        assert!(session.recent.is_empty());
        assert!(session.epoch > epoch);
    }

    #[test]
    fn feedback_retains_the_original_batch_for_earlier_tracks() {
        let mut session = Session { session_id: "s1".into(), batch_id: "b1".into(), ..Session::default() };
        let first = session.take(&[sequence("1", "10")], &[]);
        session.remember_batch(&first,"user:onyourwave,settingDiversity:discover");
        session.session_id = "s2".into();
        session.batch_id = "b2".into();
        let other = session.take(&[sequence("1", "11"), sequence("2", "20")], &[]);
        session.remember_batch(&other,"artist:123");
        assert_eq!(session.feedback_by_track["1"].radio,RadioContext{session:"s1".into(),batch:"b1".into(),seeds:"user:onyourwave,settingDiversity:discover".into()});
        assert_eq!(session.feedback_by_track["2"].radio,RadioContext{session:"s2".into(),batch:"b2".into(),seeds:"artist:123".into()});
        let public=PlayContext::new("wave",WAVE_FROM);let private=PlayContext::new("wave",PRIVATE_ROOM_FROM);
        assert_eq!(session.batch_identity(&first[0],&public).unwrap().radio.session,"s1");
        assert!(session.batch_identity(&first[0],&private).is_none());
        let composite=TrackItem{track_id:"1:10".into(),album_id:"999".into(),..Default::default()};
        assert!(session.batch_identity(&composite,&public).is_some());
        assert!(session.batch_identity(&TrackItem{track_id:"1:99".into(),..Default::default()},&public).is_none());
        assert!(session.first_radio_start("s1"));assert!(!session.first_radio_start("s1"));assert!(session.first_radio_start("s2"));
        for n in 3..(RECENT + 3) { session.take(&[sequence(&n.to_string(), "10")], &[]); }
        assert!(!session.feedback_by_track.contains_key("1"));
        session.bind_owner(Some(42));assert!(session.radio_started.is_empty());
    }
    #[test]
    fn actual_heard_and_cloud_precede_unheard_offers_and_composite_repeats(){
        let mut st=Session::default();
        st.recent=(1000..1000+RECENT).map(|id|format!("{id}:10")).collect();
        st.heard=vec!["42:21".into(),"43:22".into()];st.cloud=vec!["44:23".into(),"42:22".into()];
        let queue=[TrackItem{track_id:"45:24".into(),album_id:"999".into(),..Default::default()}];
        let exclusions=st.exclusions(&queue);assert_eq!(&exclusions[..4],["45:24","43:22","42:21","44:23"]);assert_eq!(exclusions.len(),RECENT);
        assert!(st.take(&[sequence("42:99","77"),sequence("43","21"),sequence("44:25","99"),sequence("45","99")],&queue).is_empty());
        let accepted=st.take(&[sequence("46:60","99"),sequence("46","61"),sequence("0","20")],&[]);assert_eq!(accepted.len(),1);assert_eq!(catalog_full_id(&accepted[0]).as_deref(),Some("46:60"));
        let many:Vec<_>=(2000..2080).map(|id|TrackItem{track_id:id.to_string(),album_id:"10".into(),..Default::default()}).collect();
        st.heard=(3000..3080).map(|id|format!("{id}:10")).collect();st.cloud=(4000..4080).map(|id|format!("{id}:10")).collect();
        let mixed=st.exclusions(&many);assert_eq!(mixed.len(),RECENT);
        assert_eq!(&mixed[..8],&(2000..2008).map(|id|format!("{id}:10")).collect::<Vec<_>>());
        assert_eq!(mixed.iter().filter(|id|id.starts_with('3')).count(),36);
        assert_eq!(mixed.iter().filter(|id|id.starts_with('4')).count(),16);
        assert!(st.take(&[sequence("2079","99"),sequence("3000","99"),sequence("4079","99")],&many).is_empty());
        st.snap.room_id=Some("fixture-room".into());let private=st.exclusions(&[]);assert!(!private.iter().filter_map(|id|id.split(':').next()?.parse::<usize>().ok()).any(|id|(3000..3080).contains(&id)||(4000..4080).contains(&id)));
        let mut heard=vec![];for n in 1..=HEARD+1{remember_heard(&mut heard,format!("{n}:10"));}assert_eq!(heard.len(),HEARD);assert_eq!(heard[0],"2:10");
    }

}

#[test]
fn personal_heard_excludes_across_albums_but_not_private_rooms(){
    let mut st=Session::default();remember_heard(&mut st.heard,"42:1".into());remember_heard(&mut st.heard,"42:2".into());st.cloud=vec!["17:7".into()];
    assert_eq!(st.heard,["42:2"]);assert_eq!(st.exclusions(&[]),["42:2","17:7"]);
    assert!(st.take(&[tests::sequence("42","3"),tests::sequence("17","9")],&[]).is_empty());
    st.snap.room_id=Some("private".into());assert!(st.exclusions(&[]).is_empty());
    assert_eq!(st.take(&[tests::sequence("42","3")],&[]).len(),1);
    st.bind_owner(Some(123));assert!(st.heard.is_empty()&&st.cloud.is_empty());
}
