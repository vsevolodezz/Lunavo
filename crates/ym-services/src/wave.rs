//! «Моя волна» (src/yamusic/wave.py): сессия rotor, настройки, обратная связь, станции по сиду.
//! Поведение play/play_station/select/_start/_more/_renew/_take/_on_track_*/_on_like_feedback — как в Python;
//! выбор настроек хранится в Settings.waveSeeds (сиды через запятую).
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::{broadcast, watch};
use ym_api::items::{PlayContext, TrackItem};
use ym_api::models::SequenceItem;
use ym_api::{RotorEvent, RotorFeedback, RotorSessionNew, YmClient};
use ym_platform::{SettingKey, SettingValue, SettingsStore};
use ym_player::{FeederId, PlayerEvent, PlayerHandle, TrackEnded, TrackStarted};

use crate::auth::AuthService;
use crate::library::{FeedbackKind, LibraryEvent, LibraryService};
use crate::lock;

pub const WAVE_SEED: &str = "user:onyourwave";
pub const WAVE_FROM: &str = "desktop_win-radio-user-onyourwave-default";
/// сколько последних треков ('id:album') передавать в queue, чтобы волна их не повторяла
pub const RECENT: usize = 60;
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
    owner: Option<i64>,
    /// Per-track feedback must use the batch that actually supplied the recording.
    feedback_by_track: HashMap<String, (String, String)>,
    fetching: bool,
    epoch: u64,
}

impl Session {
    fn bind_owner(&mut self, owner: Option<i64>) {
        if self.owner != owner {
            self.owner = owner;
            self.epoch += 1;
            self.recent.clear();
            self.feedback_by_track.clear();
            self.session_id.clear();
            self.batch_id.clear();
            self.fetching = false;
            self.snap.loading = false;
        }
    }

    fn remember(&mut self, track: &TrackItem) {
        if !track.track_id.is_empty() {
            self.recent.retain(|id| id.split(':').next() != Some(track.track_id.as_str()));
            self.recent.push(track.full_id());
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
        // Keep full IDs for Rotor, but the same recording on another album is still a repeat.
        let mut seen: HashSet<String> = self.recent.iter()
            .filter_map(|id| id.split(':').next().map(str::to_owned))
            .chain(excluded.iter().map(|t| t.track_id.clone()))
            .collect();
        let items: Vec<TrackItem> = sequence.iter().filter_map(|s| s.track.as_ref())
            .map(TrackItem::from_track)
            .filter(|t| !t.track_id.is_empty() && !t.blocked() && seen.insert(t.track_id.clone()))
            .collect();
        self.recent.extend(items.iter().map(TrackItem::full_id));
        self.trim_recent();
        items
    }

    fn remember_batch(&mut self, items: &[TrackItem]) {
        for track in items {
            self.feedback_by_track.insert(track.track_id.clone(), (self.session_id.clone(), self.batch_id.clone()));
        }
        self.trim_recent();
    }

    fn batch(&self) -> Option<String> {
        Some(self.batch_id.clone()).filter(|b| !b.is_empty())
    }
}

pub struct WaveService {
    rt: Handle,
    snapshot: watch::Sender<WaveSnapshot>,
    events: broadcast::Sender<WaveEvent>,
    auth: Arc<AuthService>,
    player: PlayerHandle,
    settings: Arc<SettingsStore>,
    no_report: bool,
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
        let service = Arc::new_cyclic(|me| WaveService {
            rt: rt.clone(),
            snapshot: watch::Sender::new(snap.clone()),
            events: broadcast::channel(64).0,
            auth,
            player,
            settings,
            no_report,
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
                        let owner = me.auth.account().map(|a| a.uid);
                        me.update(|st| {
                            let was_loading = st.snap.loading;
                            st.bind_owner(owner);
                            let events = if was_loading != st.snap.loading { vec![WaveEvent::StateChanged] } else { Vec::new() };
                            ((), events)
                        });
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
                    Ok(PlayerEvent::TrackStarted(ev)) => me.on_track_started(&ev),
                    Ok(PlayerEvent::TrackEnded(ev)) => me.on_track_ended(&ev),
                    Ok(PlayerEvent::NeedMore(feeder)) if feeder == FEEDER => me.more(),
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(_)) => me.update_active(),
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
            self.set_station("", "");
            self.start(true);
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
            st.owner == Some(account.uid) && !st.session_id.is_empty()
        };
        let current = if replace { previous.track } else { None };
        let epoch = self.update(|st| {
            st.bind_owner(Some(account.uid));
            st.epoch += 1;
            st.fetching = false;
            if let Some(track) = current.as_ref() { st.remember(track); }
            st.snap.loading = true;
            st.snap.error_text.clear();
            (st.epoch, vec![WaveEvent::StateChanged, WaveEvent::ErrorChanged])
        });
        self.rt.spawn(async move {
            let result = me.fetch_batch(&client, epoch, String::new(), String::new(), replace, false).await;
            let mut feedback = None;
            me.update(|st| {
                if !me.owns_epoch(st, epoch) { return ((), Vec::new()); }
                st.snap.loading = false;
                let mut events = vec![WaveEvent::StateChanged];
                if replace && !me.owns_feeder() || !replace && !Arc::ptr_eq(&previous.queue, &me.player.snapshot().queue) {
                    return ((), events);
                }
                let error = match result {
                    Ok(Some((session_id, batch_id, items, _))) => {
                        st.session_id = session_id;
                        st.batch_id = batch_id;
                        st.remember_batch(&items);
                        if replace && me.owns_feeder() {
                            me.player.replace_upcoming(items, FEEDER);
                        } else {
                            me.player.play_items(items, 0, PlayContext::new("wave", WAVE_FROM), Some(FEEDER));
                        }
                        feedback = Some((st.session_id.clone(), st.batch()));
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
            if let Some((session_id, batch_id)) = feedback {
                let event = RotorEvent { kind: "radioStarted".into(), ..Self::event_now() };
                me.send_feedback(&client, session_id, RotorFeedback { event, batch_id, from: Some(WAVE_FROM.into()) });
            }
        });
    }

    /// Разные партии могут пересекаться, даже если API получил очередь недавних треков.
    /// Возвращаем только новые треки; при пустом ответе пробуем ограниченное число раз.
    async fn fetch_batch(
        &self, client: &YmClient, epoch: u64,
        mut session_id: String, mut batch_id: String,
        keep_current: bool, append: bool,
    ) -> Result<Option<(String, String, Vec<TrackItem>, bool)>, String> {
        let mut created = false;
        for attempt in 0..MAX_BATCH_ATTEMPTS {
            let (seeds, queue) = {
                let mut st = lock(&self.state);
                if !self.owns_epoch(&st, epoch) || (keep_current || append) && !self.owns_feeder() { return Ok(None); }
                if keep_current || append {
                    if let Some(track) = self.player.snapshot().track.as_ref() { st.remember(track); }
                }
                (session_seeds(&st.snap.station, &st.snap.selection), st.recent.clone())
            };
            let response = if session_id.is_empty() {
                created = true;
                batch_id.clear();
                client.rotor_session_new(&RotorSessionNew {
                    seeds, queue: (!queue.is_empty()).then_some(queue), include_tracks_in_response: true,
                }).await
            } else {
                client.rotor_session_tracks(&session_id, &queue).await
            }.map_err(|e| format!("Не удалось загрузить волну: {e}"))?;
            let mut st = lock(&self.state);
            if !self.owns_epoch(&st, epoch) || (keep_current || append) && !self.owns_feeder() { return Ok(None); }
            if response.unknown_session.unwrap_or(false) {
                session_id.clear();
                continue;
            }
            if let Some(id) = response.radio_session_id.filter(|id| !id.is_empty()) { session_id = id; }
            if let Some(id) = response.batch_id.filter(|id| !id.is_empty()) { batch_id = id; }
            let sequence = response.sequence.as_deref().unwrap_or_default();
            if sequence.is_empty() || session_id.is_empty() {
                session_id.clear();
                continue;
            }
            let now = self.player.snapshot();
            let excluded = if append {
                &now.queue[(now.current_index.max(0) as usize).min(now.queue.len())..]
            } else if keep_current {
                now.track.as_slice()
            } else { &[] };
            let items = st.take(sequence, excluded);
            if !items.is_empty() { return Ok(Some((session_id, batch_id, items, created))); }
            // Try the same session once, then recreate it with the same exclusion history.
            if attempt + 2 == MAX_BATCH_ATTEMPTS { session_id.clear(); }
        }
        Err("Волна не прислала новых треков — попробуйте другие настройки".into())
    }

    /// Плееру не хватает треков впереди — следующая партия.
    fn more(&self) {
        let Some((client, account)) = self.auth.session() else { return };
        let Some(me) = self.me.upgrade() else { return };
        let (epoch, session_id, batch_id) = {
            let mut st = lock(&self.state);
            if st.owner != Some(account.uid) || st.fetching || st.snap.loading ||
                st.session_id.is_empty() || !self.owns_feeder() {
                return;
            }
            st.fetching = true;
            (st.epoch, st.session_id.clone(), st.batch_id.clone())
        };
        self.rt.spawn(async move {
            let result = me.fetch_batch(&client, epoch, session_id, batch_id, true, true).await;
            let mut feedback = None;
            me.update(|st| {
                if !me.owns_epoch(st, epoch) { return ((), Vec::new()); }
                st.fetching = false;
                if !me.owns_feeder() { return ((), Vec::new()); }
                let error = match result {
                    Ok(Some((session_id, batch_id, items, created))) => {
                        st.session_id = session_id;
                        st.batch_id = batch_id;
                        st.remember_batch(&items);
                        if created { feedback = Some((st.session_id.clone(), st.batch())); }
                        me.player.append_tracks(items, FEEDER);
                        String::new()
                    }
                    Ok(None) => return ((), Vec::new()),
                    Err(text) => text,
                };
                if st.snap.error_text != error {
                    st.snap.error_text = error;
                    ((), vec![WaveEvent::ErrorChanged])
                } else { ((), Vec::new()) }
            });
            if let Some((session_id, batch_id)) = feedback {
                let event = RotorEvent { kind: "radioStarted".into(), ..Self::event_now() };
                me.send_feedback(&client, session_id, RotorFeedback { event, batch_id, from: Some(WAVE_FROM.into()) });
            }
        });
    }

    fn owns_epoch(&self, st: &Session, epoch: u64) -> bool {
        st.epoch == epoch && st.owner.is_some() && self.auth.account().map(|a| a.uid) == st.owner
    }

    fn owns_feeder(&self) -> bool {
        self.player.snapshot().feeder == Some(FEEDER)
    }

    // --- обратная связь --------------------------------------------------

    fn event_now() -> RotorEvent {
        RotorEvent { timestamp: ym_api::client::utc_now_iso(), ..RotorEvent::default() }
    }

    /// Сессия и партия конкретного трека для обратной связи.
    fn feedback_session(&self, track: &TrackItem) -> Option<(YmClient, String, Option<String>, bool)> {
        let (client, account) = self.auth.session()?;
        let st = lock(&self.state);
        if st.owner != Some(account.uid) || st.session_id.is_empty() {
            return None;
        }
        let (session, batch) = st.feedback_by_track.get(&track.track_id)?;
        Some((client, session.clone(), Some(batch.clone()).filter(|b| !b.is_empty()), st.snap.active))
    }

    fn on_track_started(&self, event: &TrackStarted) {
        if event.context.kind != "wave" {
            return;
        }
        let Some((client, session_id, batch_id, _)) = self.feedback_session(&event.track) else { return };
        let event = RotorEvent { kind: "trackStarted".into(), track_id: Some(event.track.full_id()), ..Self::event_now() };
        self.send_feedback(&client, session_id, RotorFeedback { event, batch_id, from: None });
    }

    fn on_track_ended(&self, event: &TrackEnded) {
        if event.context.kind != "wave" {
            return;
        }
        let Some((client, session_id, batch_id, _)) = self.feedback_session(&event.track) else { return };
        let kind = if event.natural { "trackFinished" } else { "skip" };
        let event = RotorEvent {
            kind: kind.into(),
            track_id: Some(event.track.full_id()),
            total_played_seconds: Some(event.played),
            ..Self::event_now()
        };
        self.send_feedback(&client, session_id, RotorFeedback { event, batch_id, from: None });
    }

    /// Лайк/дизлайк во время волны — подсказка рекомендациям (коллекцию меняет Library).
    fn on_like_feedback(&self, kind: FeedbackKind, track: &TrackItem) {
        let Some((client, session_id, batch_id, active)) = self.feedback_session(track) else { return };
        if !active {
            return;
        }
        let player = self.player.snapshot();
        let current = player.track.as_ref().is_some_and(|t| t.track_id == track.track_id);
        let played = if current { player.played_seconds } else { 0.0 };
        let event = RotorEvent {
            kind: kind.as_str().into(),
            track_id: Some(track.full_id()),
            total_played_seconds: (kind == FeedbackKind::Dislike).then(|| (played * 10.0).round() / 10.0),
            ..Self::event_now()
        };
        self.send_feedback(&client, session_id, RotorFeedback { event, batch_id, from: None });
    }

    fn send_feedback(&self, client: &YmClient, session_id: String, feedback: RotorFeedback) {
        if self.no_report {
            tracing::warn!("волна: обратная связь не отправлена (YAMUSIC_NO_REPORT): {}", feedback.event.kind);
            return;
        }
        let client = client.clone();
        self.rt.spawn(async move {
            if let Err(e) = client.rotor_session_feedback(&session_id, &feedback).await {
                tracing::warn!("волна: обратная связь не отправилась: {e}");
            }
        });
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
            if st.snap.station == seed && st.snap.station_title == title {
                return ((), Vec::new());
            }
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
    fn sequence(id: &str, album: &str) -> SequenceItem {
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
        for n in 0..(RECENT + 1) {
            session.take(&[sequence(&n.to_string(), "a")], &[]);
        }
        assert_eq!(session.recent.len(), RECENT);
        assert_eq!(session.recent[0], "1:a");
        let current = TrackItem { track_id: "0".into(), album_id: "old".into(), ..Default::default() };
        session.remember(&current);
        assert_eq!(session.recent.last().unwrap(), "0:old");
        let upcoming = TrackItem { track_id: "upcoming".into(), ..Default::default() };
        assert!(session.take(&[sequence("0", "new"), sequence("upcoming", "new")], &[upcoming]).is_empty());
        session.bind_owner(Some(123));
        assert!(session.recent.is_empty());
        session.take(&[sequence("0", "new")], &[]);
        let epoch = session.epoch;
        session.bind_owner(Some(123));
        assert_eq!(session.epoch, epoch);
        assert_eq!(session.recent, ["0:new"]);
        session.bind_owner(Some(456));
        assert!(session.recent.is_empty());
        assert!(session.epoch > epoch);
    }

    #[test]
    fn feedback_retains_the_original_batch_for_earlier_tracks() {
        let mut session = Session { session_id: "s1".into(), batch_id: "b1".into(), ..Session::default() };
        let first = session.take(&[sequence("1", "10")], &[]);
        session.remember_batch(&first);
        session.session_id = "s2".into();
        session.batch_id = "b2".into();
        let other = session.take(&[sequence("1", "11"), sequence("2", "20")], &[]);
        session.remember_batch(&other);
        assert_eq!(session.feedback_by_track["1"], ("s1".to_owned(), "b1".to_owned()));
        assert_eq!(session.feedback_by_track["2"], ("s2".to_owned(), "b2".to_owned()));
        for n in 3..(RECENT + 3) {
            session.take(&[sequence(&n.to_string(), "a")], &[]);
        }
        assert!(!session.feedback_by_track.contains_key("1"));
    }

}
