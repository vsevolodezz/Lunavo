//! Публичная ручка плеера и актор. Поведение каждой команды — как одноимённый метод Player в player.py.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use sha1::{Digest, Sha1};
use tokio::runtime::Handle;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::time::Instant;
use ym_api::items::{PlayContext, TrackItem};

use crate::mpv::{self, Mpv, MpvEvent, MpvLib, PropertyValue};
use crate::session::{self, SessionData};
use crate::state::{PlayerState, Previous};
use crate::{
    AUTOSAVE_MS, FADE_STEP_MS, FEED_AHEAD, FeederId, POSITION_POLL_MS, PREFETCH_DELAY_MS, PlayerConfig, PlayerError,
    PlayerEvent, PlayerSnapshot, PlayerSubscription, Quality, QueueChange, Repeat, SAVE_DEBOUNCE_MS, StreamInfo,
    StreamResolver, HeardStart, TrackEnded, TrackStarted, codec_label, level_from_db, mpv_volume,
};

// The feed's fixed artist-name exclusion is not an account preference.
fn queue_member(track: &TrackItem, context: &PlayContext) -> bool {
    if (context.kind.as_str(),context.from.as_str())==ym_api::items::contexts::LIKED {
        track.available
    } else { !track.blocked() }
}

fn selected_queue(mut items: Vec<TrackItem>, row: usize, ctx: &PlayContext) -> Option<(Vec<TrackItem>,usize)> {
    if !queue_member(items.get(row)?,ctx) { return None; }
    let index=items[..row].iter().filter(|t|queue_member(t,ctx)).count();
    items.retain(|t|queue_member(t,ctx));
    Some((items,index))
}

/// Команды актора (внутреннее; публичный API — методы PlayerHandle).
#[derive(Debug)]
pub(crate) enum Command {
    Enqueue(TrackItem),
    PlayItems { items: Vec<TrackItem>, row: usize, context: PlayContext, feeder: Option<FeederId> },
    ShuffleFrom { items: Vec<TrackItem>, context: PlayContext },
    AppendTracks { items: Vec<TrackItem>, feeder: FeederId },
    ReplaceUpcoming { items: Vec<TrackItem>, feeder: FeederId },
    PlayIndex(usize),
    TogglePlay,
    Play,
    Pause,
    Stop,
    ClearPrivateRoom,
    Next,
    Previous,
    Seek(f64),
    SeekMs(i64),
    SeekDisplayed { attempt: u64, ms: i64, pause: bool },
    CycleRepeat,
    SetRepeat(Repeat),
    SetShuffle(bool),
    SetVolume(f64),
    Equalizer([i8; 10]),
    SetLevelsWanted(bool),
    SetCoverSize(u32),
    SetCrossfade(u32),
    SetQuality(Quality),
    RestoreSession,
    Shutdown(std::sync::mpsc::Sender<()>),
}

/// Дешёвый Clone; все методы неблокирующие (кроме shutdown), вызывать можно из любого потока.
#[derive(Clone)]
pub struct PlayerHandle {
    commands: mpsc::UnboundedSender<Command>,
    snapshot: watch::Receiver<PlayerSnapshot>,
    events: broadcast::Sender<PlayerEvent>,
}

impl PlayerHandle {
    /// Загрузить libmpv, создать главный экземпляр (второй — лениво, для перехода) и запустить актор на `rt`.
    /// Вызывать после создания QApplication (на unix сначала setlocale(LC_NUMERIC, "C") — его делает start).
    pub fn start(rt: &Handle, config: PlayerConfig, resolver: Arc<dyn StreamResolver>) -> Result<Self, PlayerError> {
        // libmpv отказывается работать с не-C LC_NUMERIC, а QGuiApplication выставил локаль из системы
        #[cfg(unix)]
        unsafe {
            libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
        }
        let lib = mpv::load_library(config.libmpv_path.as_deref())?;
        let volume = config.volume.clamp(0.0, 1.0);

        let (msg_tx, msg_rx) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared::default());
        let mut pool = MpvPool {
            lib,
            audio_output: config.audio_output.clone(),
            instances: Vec::new(),
            eq: [0; 10],
            eq_slots: Vec::new(),
            threads: Vec::new(),
            msgs: msg_tx.clone(),
            shared: shared.clone(),
        };
        pool.spawn_instance(volume, false)?;
        let cmd = Cmd::spawn(pool)?;

        let snapshot = PlayerSnapshot { volume, current_index: -1, direction: 1, ..Default::default() };
        let (watch_tx, watch_rx) = watch::channel(snapshot.clone());
        let (events, _) = broadcast::channel(512);
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        let actor = Actor {
            state: PlayerState::default(),
            snap: snapshot,
            queue_dirty: false,
            cover_dir: config.cover_dir,
            session_file: config.session_file,
            crossfade_s: config.crossfade_s,
            manual_tail: false,
            quality: config.quality,
            paused: false,
            idle_active: true,
            load_token: 0,
            resolving_play: None,
            waiting_at_end: false,
            prefetch_request: 0,
            prefetched_for: None,
            prefetched_codec: String::new(),
            next_ready: None,
            last_time: None,
            track_live: false,
            audible: false,
            heard_start:None,
            selected_at: std::time::Instant::now(),
            track_context: PlayContext::default(),
            position_epoch: 0,
            cur: 0,
            has_second: false,
            fade: None,
            resume_ms: 0,
            cover_seq: 0,
            cover_size: 400,
            cover_requested: 0,
            cover_quality: (0, 0),
            cover_job: None,
            cover_slots: Arc::new(tokio::sync::Semaphore::new(2)),
            poll_at: None,
            fade_at: None,
            eq_current: [0; 10],
            eq_target: [0; 10],
            eq_at: None,
            eq_flat_at: None,
            save_at: None,
            saves: Arc::default(),
            revision: 0,
            autosave_at: None,
            cmd,
            msgs: msg_tx,
            shared,
            resolver,
            http: reqwest::Client::builder().timeout(Duration::from_secs(30)).build().unwrap_or_default(),
            watch: watch_tx,
            events: events.clone(),
        };
        rt.spawn(actor.run(cmd_rx, msg_rx));
        Ok(Self { commands: cmd_tx, snapshot: watch_rx, events })
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    pub fn snapshot(&self) -> PlayerSnapshot {
        self.snapshot.borrow().clone()
    }

    pub fn subscribe(&self) -> PlayerSubscription {
        PlayerSubscription { snapshot: self.snapshot.clone(), events: self.events.subscribe() }
    }

    /// owns_feeder: очередь сейчас принадлежит этой «подкормке».
    pub fn owns_feeder(&self, feeder: FeederId) -> bool {
        self.snapshot.borrow().feeder == Some(feeder)
    }

    /// play_items: очередь = items, начать с row, контекст и (для волны) feeder.
    pub fn play_items(&self, items: Vec<TrackItem>, row: usize, context: PlayContext, feeder: Option<FeederId>) {
        self.send(Command::PlayItems { items, row, context, feeder });
    }

    /// shuffleFrom: включить shuffle и начать со случайного трека.
    pub fn shuffle_from(&self, items: Vec<TrackItem>, context: PlayContext) {
        self.send(Command::ShuffleFrom { items, context });
    }

    /// append_tracks: только если очередь всё ещё принадлежит `feeder`; встала на последнем — играть дальше.
    pub fn enqueue(&self, item: TrackItem) { self.send(Command::Enqueue(item)); }
    pub fn append_tracks(&self, items: Vec<TrackItem>, feeder: FeederId) {
        self.send(Command::AppendTracks { items, feeder });
    }

    /// replace_upcoming: заменить всё после текущего (волна с новыми настройками).
    pub fn replace_upcoming(&self, items: Vec<TrackItem>, feeder: FeederId) {
        self.send(Command::ReplaceUpcoming { items, feeder });
    }

    pub fn play_index(&self, index: usize) {
        self.send(Command::PlayIndex(index));
    }

    pub fn toggle_play(&self) {
        self.send(Command::TogglePlay);
    }

    pub fn play(&self) {
        self.send(Command::Play);
    }

    pub fn pause(&self) {
        self.send(Command::Pause);
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    pub fn clear_private_room(&self) { self.send(Command::ClearPrivateRoom); }

    pub fn next(&self) {
        self.send(Command::Next);
    }

    /// После 3 с — в начало трека, иначе предыдущий.
    pub fn previous(&self) {
        self.send(Command::Previous);
    }

    /// Доля 0..1 длительности.
    pub fn seek(&self, fraction: f64) {
        self.send(Command::Seek(fraction));
    }

    pub fn seek_ms(&self, ms: i64) {
        self.send(Command::SeekMs(ms));
    }

    /// off → all → one → off; у волны off ↔ one.
    pub fn cycle_repeat(&self) {
        self.send(Command::CycleRepeat);
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        self.send(Command::SetRepeat(repeat));
    }

    /// У волны не меняется.
    pub fn set_shuffle(&self, shuffle: bool) {
        self.send(Command::SetShuffle(shuffle));
    }

    /// 0..1 (сам плеер настройки не пишет — это делает вызывающий).
    pub fn set_volume(&self, volume: f64) {
        self.send(Command::SetVolume(volume));
    }

    /// Ignore taps or completed drags originating on a different playback attempt.
    pub fn seek_displayed(&self, attempt: u64, ms: i64, pause: bool) {
        self.send(Command::SeekDisplayed { attempt, ms, pause });
    }

    pub fn set_equalizer(&self, bands: [i8; 10]) {
        self.send(Command::Equalizer(bands));
    }

    pub fn set_levels_wanted(&self, wanted: bool) {
        self.send(Command::SetLevelsWanted(wanted));
    }

    /// Requested cover side in physical pixels; a smaller view does not discard an existing HD file.
    pub fn set_cover_size(&self, side: u32) {
        self.send(Command::SetCoverSize(side));
    }

    /// Settings.crossfade изменился → перезапросить следующий трек (force).
    pub fn set_crossfade(&self, seconds: u32) {
        self.send(Command::SetCrossfade(seconds));
    }

    pub fn set_quality(&self, quality: Quality) {
        self.send(Command::SetQuality(quality));
    }

    /// Очередь и позиция прошлого запуска — на паузе (restore_session).
    pub fn restore_session(&self) {
        self.send(Command::RestoreSession);
    }

    /// Синхронно сохранить сессию, остановить mpv. Блокирует до 2 с.
    pub fn shutdown(&self) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(Command::Shutdown(tx));
        let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
    }
}

// --- mpv: поток команд и потоки событий ----------------------------------------

/// Что нужно потокам событий без обращения к актору (фильтр уровня ~20 раз в секунду).
#[derive(Default)]
struct Shared {
    levels_wanted: AtomicBool,
    cur: AtomicUsize,
}

/// Сообщения актору от потоков mpv и фоновых задач.
enum Msg {
    Mpv(usize, MpvEvent),
    Level(usize, f64),
    Time { token: u64, position_epoch: u64, seconds: Option<f64> },
    Resolved { token: u64, target: Target, result: Result<StreamInfo, String> },
    Cover { seq: u64, file: CoverFile, preference: u8 },
    PrefetchTimer(u64),
    SecondReady,
}

enum Target {
    Current { resume_ms: i64 },
    Prefetch { index: usize, request: u64 },
}

/// Экземпляры mpv — во владении потока mpv-cmd.
struct MpvPool {
    eq: [i8; 10],
    eq_slots: Vec<crate::equalizer::EqSlot>,
    lib: Arc<MpvLib>,
    audio_output: Option<String>,
    instances: Vec<Arc<Mpv>>,
    threads: Vec<JoinHandle<()>>,
    msgs: mpsc::UnboundedSender<Msg>,
    shared: Arc<Shared>,
}

const OBSERVED: &[&str] = &["pause", "idle-active", "paused-for-cache", "duration", "playlist-pos", "af-metadata/lvl"];
const LEVEL_KEY: &str = "lavfi.astats.Overall.RMS_level";

impl MpvPool {
    /// _make_mpv(i): новый экземпляр с громкостью и loop-file, наблюдатели и свой поток событий.
    fn spawn_instance(&mut self, volume_ui: f64, loop_one: bool) -> Result<(), PlayerError> {
        let index = self.instances.len();
        let m = Arc::new(Mpv::new(self.lib.clone(), self.audio_output.as_deref())?);
        if let Err(e) = m.set_property_f64("volume", mpv_volume(volume_ui)) {
            tracing::debug!("mpv volume: {e}");
        }
        if let Err(e) = m.set_property_string("loop-file", if loop_one { "inf" } else { "no" }) {
            tracing::debug!("mpv loop-file: {e}");
        }
        let mut eq = crate::equalizer::EqSlot::default();
        if let Err(e) = eq.apply(&m, self.eq, false) { tracing::warn!("equalizer init: {e}"); }
        for (id, name) in OBSERVED.iter().enumerate() {
            m.observe(id as u64 + 1, name)?;
        }
        let (events, tx, shared) = (m.clone(), self.msgs.clone(), self.shared.clone());
        let thread = std::thread::Builder::new()
            .name(format!("mpv-events-{index}"))
            .spawn(move || event_loop(index, events, tx, shared))
            .map_err(|e| PlayerError::Mpv(e.to_string()))?;
        self.instances.push(m);
        self.eq_slots.push(eq);
        self.threads.push(thread);
        Ok(())
    }

    fn apply_eq(&mut self, i: usize, reconfigured: bool) {
        if let (Some(m), Some(slot)) = (self.instances.get(i), self.eq_slots.get_mut(i))
            && let Err(e) = slot.apply(m, self.eq, reconfigured)
        {
            // An idle/preload graph may not accept commands until audio is initialized.
            tracing::debug!("equalizer[{i}]: {e}");
        }
    }

    fn set_eq(&mut self, bands: [i8; 10]) {
        self.eq = bands;
        for i in 0..self.instances.len() { self.apply_eq(i, false); }
    }

    fn settle_flat_eq(&mut self) {
        if self.eq == [0; 10] {
            for (m, slot) in self.instances.iter().zip(&mut self.eq_slots) {
                if let Err(e) = slot.remove_flat(m) { tracing::warn!("equalizer bypass: {e}"); }
            }
        }
    }

    fn get(&self, i: usize) -> Option<&Mpv> {
        self.instances.get(i).map(|m| m.as_ref())
    }

    fn shutdown(&mut self) {
        // фильтры снимаем, пока живы все ядра: после уничтожения первого ffmpeg пишет сводку astats в stderr
        for m in &self.instances {
            let _ = m.set_property_string("af", "");
        }
        for m in &self.instances {
            m.close();
        }
        self.instances.clear();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn event_loop(index: usize, m: Arc<Mpv>, tx: mpsc::UnboundedSender<Msg>, shared: Arc<Shared>) {
    loop {
        let msg = match m.wait_event(-1.0) {
            None if m.is_closing() => break,
            None => continue,
            Some(MpvEvent::Shutdown) => break,
            Some(MpvEvent::PropertyChange { name, value }) if name == "af-metadata/lvl" => {
                if !shared.levels_wanted.load(Ordering::Relaxed) || shared.cur.load(Ordering::Relaxed) != index {
                    continue;
                }
                match level_from_metadata(&value) {
                    Some(level) => Msg::Level(index, level),
                    None => continue,
                }
            }
            Some(event) => Msg::Mpv(index, event),
        };
        if tx.send(msg).is_err() {
            break;
        }
    }
}

/// af-metadata/lvl → 0..1; None — метаданных нет или значение не число.
fn level_from_metadata(value: &PropertyValue) -> Option<f64> {
    let PropertyValue::Map(entries) = value else { return None };
    if entries.is_empty() {
        return None;
    }
    let db: f64 = value.map_get(LEVEL_KEY).unwrap_or("-inf").trim().parse().ok()?;
    Some(level_from_db(db))
}

/// _drop_queued_sync: убрать из плейлиста mpv всё после текущего.
fn drop_queued_sync(m: &Mpv) {
    loop {
        let count = m.get_property_i64("playlist-count").unwrap_or(0);
        let pos = m.get_property_i64("playlist-pos").unwrap_or(0);
        if count <= 1 + pos || m.command(&["playlist-remove", &(count - 1).to_string()]).is_err() {
            break;
        }
    }
}

type Job = Box<dyn FnOnce(&mut MpvPool) + Send>;

enum CmdMsg {
    Job(Job),
    Shutdown(std::sync::mpsc::Sender<()>),
}

/// Поток mpv-cmd: команды libmpv по порядку. Актор никогда не ждёт mpv.
struct Cmd {
    tx: std::sync::mpsc::Sender<CmdMsg>,
    cancel: Arc<AtomicBool>,
}

impl Cmd {
    fn spawn(mut pool: MpvPool) -> Result<Self, PlayerError> {
        let (tx, rx) = std::sync::mpsc::channel::<CmdMsg>();
        let cancel = Arc::new(AtomicBool::new(false));
        let skip = cancel.clone();
        std::thread::Builder::new()
            .name("mpv-cmd".into())
            .spawn(move || {
                for msg in rx {
                    match msg {
                        CmdMsg::Job(job) if !skip.load(Ordering::SeqCst) => job(&mut pool),
                        CmdMsg::Job(_) => {}
                        CmdMsg::Shutdown(done) => {
                            pool.shutdown();
                            let _ = done.send(());
                            return;
                        }
                    }
                }
                pool.shutdown();
            })
            .map_err(|e| PlayerError::Mpv(e.to_string()))?;
        Ok(Self { tx, cancel })
    }

    fn run(&self, job: impl FnOnce(&mut MpvPool) + Send + 'static) {
        let _ = self.tx.send(CmdMsg::Job(Box::new(job)));
    }

    /// Команда экземпляру `i`; ошибки libmpv только в лог (как traceback в Python).
    fn on(&self, i: usize, f: impl FnOnce(&Mpv) -> Result<(), PlayerError> + Send + 'static) {
        self.run(move |pool| {
            if let Some(m) = pool.get(i)
                && let Err(e) = f(m)
            {
                tracing::debug!("mpv[{i}]: {e}");
            }
        });
    }

    fn shutdown(&self, done: std::sync::mpsc::Sender<()>) {
        self.cancel.store(true, Ordering::SeqCst);
        let _ = self.tx.send(CmdMsg::Shutdown(done));
    }
}

// --- актор ------------------------------------------------------------------

struct Fade {
    old: usize,
    new: usize,
    t0: Instant,
    length: f64,
}

struct Actor {
    state: PlayerState,
    /// свойства для QML; производные от state поля обновляет publish
    snap: PlayerSnapshot,
    queue_dirty: bool,
    cover_dir: PathBuf,
    session_file: Option<PathBuf>,
    crossfade_s: u32,
    manual_tail: bool,
    quality: Quality,

    // состояние mpv — из наблюдателей главного экземпляра
    paused: bool,
    idle_active: bool,

    /// отменяет устаревшие ответы resolve
    load_token: u64,
    // Desired playback while a selected stream is being resolved.
    resolving_play: Option<bool>,
    waiting_at_end: bool,
    prefetch_request: u64,
    /// индекс очереди, чья ссылка уже стоит в mpv вторым номером (или готова для перехода)
    prefetched_for: Option<usize>,
    prefetched_codec: String,
    /// (индекс, url, подпись кодека) следующего трека для перехода
    next_ready: Option<(usize, String, String)>,
    last_time: Option<f64>,
    /// TrackStarted отправлен, TrackEnded — ещё нет
    track_live: bool,
    audible: bool,
    heard_start:Option<HeardStart>,
    selected_at: std::time::Instant,
    track_context: PlayContext,
    position_epoch: u64,
    /// главный экземпляр mpv (второй — для плавного перехода)
    cur: usize,
    has_second: bool,
    fade: Option<Fade>,
    /// восстановленная позиция: с неё начнётся первый запуск
    resume_ms: i64,
    cover_seq: u64,
    cover_size: u32,
    cover_requested: u32,
    cover_quality: (u32, u8),
    cover_job: Option<tokio::task::JoinHandle<()>>,
    cover_slots: Arc<tokio::sync::Semaphore>,

    poll_at: Option<Instant>,
    fade_at: Option<Instant>,
    eq_current: [i8; 10],
    eq_target: [i8; 10],
    eq_at: Option<Instant>,
    eq_flat_at: Option<Instant>,
    save_at: Option<Instant>,
    saves: Arc<std::sync::Mutex<u64>>,
    revision: u64,
    autosave_at: Option<Instant>,

    cmd: Cmd,
    msgs: mpsc::UnboundedSender<Msg>,
    shared: Arc<Shared>,
    resolver: Arc<dyn StreamResolver>,
    http: reqwest::Client,
    watch: watch::Sender<PlayerSnapshot>,
    events: broadcast::Sender<PlayerEvent>,
}

async fn sleep_until_opt(deadline: Option<Instant>) {
    match deadline {
        Some(t) => tokio::time::sleep_until(t).await,
        None => std::future::pending().await,
    }
}

fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

fn heard_delta(last:Option<f64>,seconds:f64)->f64 {
    let delta=last.map_or(0.,|last|seconds-last);
    if delta>0. && delta<1. {delta}else{0.}
}

#[test]
fn heard_progress_excludes_seek_jumps_and_reset(){
    assert_eq!(heard_delta(None,100.),0.);assert_eq!(heard_delta(Some(100.),110.),0.);assert_eq!(heard_delta(Some(100.),1.),0.);assert!((heard_delta(Some(10.),10.25)-0.25).abs()<0.0001);
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

impl Actor {
    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>, mut msgs: mpsc::UnboundedReceiver<Msg>) {
        loop {
            let deadline = [self.poll_at, self.fade_at, self.eq_at, self.eq_flat_at, self.save_at, self.autosave_at].into_iter().flatten().min();
            tokio::select! {
                biased;
                command = commands.recv() => match command {
                    Some(Command::Shutdown(done)) => {
                        self.shutdown(done);
                        return;
                    }
                    Some(command) => self.command(command),
                    None => {
                        let (done, _) = std::sync::mpsc::channel();
                        self.shutdown(done);
                        return;
                    }
                },
                Some(msg) = msgs.recv() => self.message(msg),
                () = sleep_until_opt(deadline) => self.timers(),
            }
        }
    }

    fn shutdown(&mut self, done: std::sync::mpsc::Sender<()>) {
        if let Some(job) = self.cover_job.take() { job.abort(); }
        self.end_current(false);
        self.emit(PlayerEvent::PlaybackShutdown);
        self.save_session(true);
        self.cmd.shutdown(done);
    }

    // --- снимок и события ---

    fn publish(&mut self) {
        if self.queue_dirty {
            self.snap.queue = Arc::new(self.state.queue.clone());
            self.queue_dirty = false;
        }
        self.snap.shuffle = self.state.shuffle;
        self.snap.repeat = self.state.repeat;
        self.snap.current_index = self.state.current_index();
        self.snap.context = self.state.context.clone();
        self.snap.feeder = self.state.feeder;
        self.watch.send_replace(self.snap.clone());
    }

    fn emit(&mut self, event: PlayerEvent) {
        if matches!(event, PlayerEvent::QueueChanged | PlayerEvent::TrackChanged | PlayerEvent::ModeChanged) {
            self.schedule_save();
        }
        self.publish();
        let _ = self.events.send(event);
    }

    fn queue_changed(&mut self, change: QueueChange) {
        self.queue_dirty = true;
        self.publish();
        let change = match change {
            QueueChange::Reset(_) => QueueChange::Reset(self.snap.queue.clone()),
            other => other,
        };
        let _ = self.events.send(PlayerEvent::Queue(change));
    }

    fn set_error(&mut self, text: String) {
        if text != self.snap.error_text {
            self.snap.error_text = text;
            self.emit(PlayerEvent::ErrorChanged);
        }
    }

    fn has_track(&self) -> bool {
        self.snap.track.is_some()
    }

    // --- команды ---

    fn command(&mut self, command: Command) {
        match command {
            Command::PlayItems { items, row, context, feeder } => self.play_items(items, row, context, feeder),
            Command::ShuffleFrom { mut items, context } => {
                items.retain(|t|queue_member(t,&context));
                if items.is_empty() {
                    return;
                }
                if !self.state.shuffle {
                    self.state.shuffle = true;
                    self.emit(PlayerEvent::ModeChanged);
                }
                let row = fastrand::usize(..items.len());
                self.play_items(items, row, context, None);
            }
            Command::Enqueue(t) => {
                if self.state.queue.is_empty() { self.play_items(vec![t],0,PlayContext::default(),None); }
                else { self.append_tracks(vec![t]); }
            }
            Command::AppendTracks { items, feeder } => {
                if self.state.feeder == Some(feeder) {
                    self.append_tracks(items);
                }
            }
            Command::ReplaceUpcoming { items, feeder } => {
                if self.state.feeder == Some(feeder) {
                    self.replace_upcoming(items);
                }
            }
            Command::PlayIndex(index) => {
                if let Some(pos) = self.state.pos_of(index) {
                    self.snap.direction = if self.state.pos.is_some_and(|p| pos < p) { -1 } else { 1 };
                    self.state.pos = Some(pos);
                    self.emit(PlayerEvent::QueueChanged);
                    self.start_current(false);
                }
            }
            Command::TogglePlay => {
                if !self.has_track() {
                    return;
                }
                self.finish_fade();
                // трек закончился и очередь встала (или восстановлен) — играть
                if let Some(intent) = &mut self.resolving_play {
                    *intent = !*intent;
                } else if self.idle_active {
                    self.start_current(false);
                } else {
                    self.cmd.on(self.cur, |m| m.command(&["cycle", "pause"]));
                }
            }
            Command::Play => {
                if let Some(intent) = &mut self.resolving_play { *intent = true; }
                else if self.has_track() && self.idle_active { self.start_current(false); }
                else if self.has_track() {
                    self.cmd.on(self.cur, |m| m.set_property_flag("pause", false));
                }
            }
            Command::Pause => {
                self.waiting_at_end = false;
                if let Some(intent) = &mut self.resolving_play { *intent = false; }
                self.finish_fade();
                self.cmd.on(self.cur, |m| m.set_property_flag("pause", true));
            }
            Command::Stop => {
                self.end_current(false);
                self.load_token += 1;
                self.resolving_play = None;
                self.waiting_at_end = false;
                self.finish_fade();
                self.prefetched_for = None;
                self.next_ready = None;
                self.snap.buffering = false;
                self.cmd.on(self.cur, |m| m.command(&["stop"]));
                self.publish();
            }
            Command::ClearPrivateRoom => {
                // A late exit must never stop an unrelated normal queue.
                if self.state.context.from != ym_api::items::contexts::PRIVATE_ROOM_FROM { return; }
                self.command(Command::Stop);
                if let Some(job)=self.cover_job.take(){job.abort();}
                self.state.queue.clear();self.state.order.clear();self.state.pos=None;
                self.state.feeder=None;self.state.context=PlayContext::default();
                self.snap.track=None;self.snap.attempt=self.snap.attempt.wrapping_add(1);
                self.snap.playing=false;self.snap.cover_file.clear();self.snap.codec.clear();
                self.snap.position_ms=0;self.snap.duration_ms=0;self.snap.played_seconds=0.;self.snap.error_text.clear();
                self.queue_changed(QueueChange::Reset(Arc::default()));
                self.emit(PlayerEvent::QueueChanged);self.emit(PlayerEvent::TrackChanged);
            }
            Command::Next => self.next(),
            Command::Previous => match self.state.previous(self.snap.position_ms) {
                Previous::Restart => self.seek_ms(0),
                Previous::Pos(pos) => {
                    self.state.pos = Some(pos);
                    self.snap.direction = -1;
                    self.emit(PlayerEvent::QueueChanged);
                    self.start_current(false);
                }
            },
            Command::Seek(fraction) => {
                if self.snap.duration_ms > 0 {
                    self.seek_ms((fraction * self.snap.duration_ms as f64) as i64);
                }
            }
            Command::SeekMs(ms) => self.seek_ms(ms),
            Command::SeekDisplayed { attempt, ms, pause } => {
                if attempt == self.snap.attempt && self.resolving_play.is_none() {
                    if pause { self.command(Command::Pause); }
                    self.seek_ms(ms);
                }
            }
            Command::CycleRepeat => self.set_repeat(self.state.cycled_repeat()),
            Command::SetRepeat(repeat) => self.set_repeat(repeat),
            Command::SetShuffle(shuffle) => {
                if self.state.set_shuffle(shuffle) {
                    self.emit(PlayerEvent::ModeChanged);
                    self.prefetch_next(true);
                }
            }
            Command::Equalizer(bands) => {
                let bands = bands.map(|b| b.clamp(-12, 12));
                if bands != self.eq_target {
                    self.eq_target = bands;
                    self.eq_flat_at = None;
                    if self.idle_active && !self.snap.playing {
                        self.eq_current = bands;
                        self.eq_at = None;
                        self.cmd.run(move |pool| { pool.set_eq(bands); pool.settle_flat_eq(); });
                    } else {
                        self.eq_at.get_or_insert_with(Instant::now);
                    }
                }
            },
            Command::SetVolume(volume) => {
                let volume = if volume.is_nan() { 0.0 } else { volume.clamp(0.0, 1.0) };
                self.snap.volume = volume;
                let v = mpv_volume(volume);
                self.cmd.on(self.cur, move |m| m.set_property_f64("volume", v));
                self.emit(PlayerEvent::VolumeChanged);
            }
            Command::SetLevelsWanted(wanted) => {
                self.snap.levels_wanted = wanted;
                self.shared.levels_wanted.store(wanted, Ordering::Relaxed);
                if !wanted && self.snap.level != 0.0 {
                    self.snap.level = 0.0;
                    self.emit(PlayerEvent::LevelChanged);
                } else {
                    self.publish();
                }
            }
            Command::SetCoverSize(side) => {
                let previous = self.cover_size;
                self.cover_size = side.clamp(1, MAX_COVER_SIDE);
                if previous <= 400 && self.cover_size > 400 && self.cover_quality.0 < self.cover_size
                    && self.cover_job.as_ref().is_none_or(|job| job.is_finished()) {
                    self.cover_requested = 0;
                }
                if self.cover_size > self.cover_requested {
                    if let Some(url) = self.snap.track.as_ref().map(|t| t.cover.clone()) {
                        self.fetch_cover(url);
                    }
                }
            }
            Command::SetCrossfade(seconds) => {
                self.crossfade_s = seconds;
                self.prefetch_next(true);
            }
            Command::SetQuality(quality) => self.quality = quality,
            Command::RestoreSession => self.restore_session(),
            Command::Shutdown(_) => unreachable!("обрабатывается в run"),
        }
    }

    fn play_items(&mut self, items: Vec<TrackItem>, row: usize, context: PlayContext, feeder: Option<FeederId>) {
        let Some((items,row))=selected_queue(items,row,&context) else {return;};
        if context.kind == "wave" && !self.state.is_wave() { self.set_repeat(Repeat::Off); }
        // End the old attempt while its original queue/context is still authoritative.
        self.end_current(false);
        self.snap.played_seconds = 0.;
        self.state.context = context;
        self.state.normalize_wave_repeat();
        self.state.feeder = feeder;
        self.snap.direction = 1;
        self.state.reset(items, row);
        self.queue_changed(QueueChange::Reset(Arc::default()));
        self.emit(PlayerEvent::QueueChanged);
        self.start_current(false);
    }

    /// Догрузка в конец очереди (волна). Если очередь уже встала на последнем треке — играем дальше.
    fn append_tracks(&mut self, mut items: Vec<TrackItem>) {
        items.retain(|t| !t.blocked());
        if items.is_empty() {
            return;
        }
        let last = self.state.order.len().checked_sub(1);
        let stalled = self.waiting_at_end && self.state.pos == last;
        self.state.append(items.clone());
        self.queue_changed(QueueChange::Append(items));
        self.emit(PlayerEvent::QueueChanged);
        if stalled {
            self.next();
        } else {
            self.prefetch_next(false);
        }
    }

    fn replace_upcoming(&mut self, items: Vec<TrackItem>) {
        let Some((at, count)) = self.state.truncate_after_current() else {
            return;
        };
        if count > 0 {
            self.queue_changed(QueueChange::Remove { at, count });
        }
        self.drop_queued();
        self.append_tracks(items);
    }

    fn next(&mut self) {
        if let Some(pos) = self.state.next_pos(true) {
            self.state.pos = Some(pos);
            self.snap.direction = 1;
            self.emit(PlayerEvent::QueueChanged);
            self.start_current(false);
        } else if self.state.is_wave() && self.state.feeder.is_some() {
            self.waiting_at_end = true;
            self.feed();
        }
    }

    fn seek_ms(&mut self, ms: i64) {
        if !self.has_track() {
            return;
        }
        let duration = self.snap.duration_ms;
        let ms = seek_target(ms, duration);
        self.manual_tail = duration > 0 && duration - ms <= i64::from(self.crossfade_s) * 1000;
        let seconds = format!("{:.3}", ms as f64 / 1000.0);
        self.cmd.on(self.cur, move |m| m.command(&["seek", &seconds, "absolute"]));
        // восстановленный, но ещё не запущенный трек начнётся с новой позиции
        if self.resume_ms > 0 && self.idle_active {
            self.resume_ms = ms;
        }
        self.last_time = None;
        self.position_epoch = self.position_epoch.wrapping_add(1);
        self.snap.position_ms = ms;
        self.emit(PlayerEvent::PositionChanged);
    }

    fn set_repeat(&mut self, repeat: Repeat) {
        let repeat = if self.state.is_wave() && repeat == Repeat::All { Repeat::Off } else { repeat };
        if repeat == self.state.repeat {
            return;
        }
        self.state.repeat = repeat;
        let value = if repeat == Repeat::One { "inf" } else { "no" };
        self.cmd.run(move |pool| {
            for m in &pool.instances {
                if let Err(e) = m.set_property_string("loop-file", value) {
                    tracing::debug!("mpv loop-file: {e}");
                }
            }
        });
        self.emit(PlayerEvent::ModeChanged);
        self.prefetch_next(true);
    }

    // --- очередь и загрузка ---

    fn start_current(&mut self, natural: bool) {
        let Some(track) = self.state.current_track().cloned() else {
            return;
        };
        self.finish_fade();
        let saved = std::mem::take(&mut self.resume_ms);
        let resume = if self.snap.track.as_ref().is_some_and(|t| t.track_id == track.track_id) { saved } else { 0 };
        // A slow or failed lookup must not keep playing the previous selection under the new title.
        self.load_token += 1;
        self.resolving_play = Some(true);
        self.cmd.on(self.cur, |m| m.command(&["stop"]));
        self.snap.codec.clear();
        self.set_track(track.clone(), natural);
        self.update_playing();
        if resume > 0 {
            self.snap.position_ms = resume;
            self.emit(PlayerEvent::PositionChanged);
        }
        self.prefetched_for = None;
        self.next_ready = None;
        self.resolve(track.track_id.clone(), Target::Current { resume_ms: resume });
        self.fetch_cover(track.cover);
    }

    fn resolve(&self, track_id: String, target: Target) {
        let future = self.resolver.resolve(track_id, self.quality);
        let (token, tx) = (self.load_token, self.msgs.clone());
        tokio::spawn(async move {
            let result = future.await;
            let _ = tx.send(Msg::Resolved { token, target, result });
        });
    }

    fn schedule_prefetch(&self) {
        let (token, tx) = (self.load_token, self.msgs.clone());
        tokio::spawn(async move {
            tokio::time::sleep(ms(PREFETCH_DELAY_MS)).await;
            let _ = tx.send(Msg::PrefetchTimer(token));
        });
    }

    fn on_resolved(&mut self, token: u64, target: Target, result: Result<StreamInfo, String>) {
        if token != self.load_token {
            return;
        }
        match (target, result) {
            (Target::Current { resume_ms }, Ok(info)) => {
                self.snap.codec = codec_label(&info.codec, info.bitrate);
                self.emit(PlayerEvent::TrackChanged);
                let start = (resume_ms > 0).then(|| resume_ms as f64 / 1000.0);
                let url = info.url;
                let Some(play) = self.resolving_play.take() else { return };
                self.cmd.on(self.cur, move |m| {
                    m.loadfile(&url, "replace", start)?;
                    m.set_property_flag("pause", !play)
                });
                // следующий трек — через пару секунд, чтобы запрос не пришёлся на анимацию смены трека
                self.schedule_prefetch();
            }
            (Target::Current { .. }, Err(e)) => {
                self.resolving_play = None;
                self.idle_active = true;
                self.snap.buffering = false;
                self.set_error(format!("Не удалось получить трек: {e}"));
                self.update_playing();
            }
            (Target::Prefetch { index, request }, Ok(info)) => {
                if request != self.prefetch_request || self.state.repeat == Repeat::One ||
                    self.state.next_pos(false).and_then(|pos| self.state.order.get(pos)) != Some(&index) { return; }
                self.prefetched_for = Some(index);
                let codec = codec_label(&info.codec, info.bitrate);
                let cur = self.cur;
                if self.crossfade_s > 0 {
                    self.next_ready = Some((index, info.url, codec));
                    // в плейлисте mpv — только текущий
                    self.cmd.on(cur, |m| {
                        drop_queued_sync(m);
                        Ok(())
                    });
                    self.ensure_second();
                    return;
                }
                self.next_ready = None;
                self.prefetched_codec = codec;
                let url = info.url;
                self.cmd.on(cur, move |m| {
                    drop_queued_sync(m);
                    m.loadfile(&url, "append", None)
                });
            }
            (Target::Prefetch { .. }, Err(e)) => tracing::debug!("ссылка на следующий трек: {e}"),
        }
    }

    /// Второй экземпляр mpv — лениво, в потоке mpv-cmd (создание libmpv занимает десятки мс).
    fn ensure_second(&self) {
        if self.has_second {
            return;
        }
        let (volume, loop_one, tx) = (self.snap.volume, self.state.repeat == Repeat::One, self.msgs.clone());
        self.cmd.run(move |pool| {
            if pool.instances.len() < 2
                && let Err(e) = pool.spawn_instance(volume, loop_one)
            {
                tracing::warn!("второй экземпляр mpv: {e}");
                return;
            }
            let _ = tx.send(Msg::SecondReady);
        });
    }

    /// Поставить в mpv вторым номером следующий трек — для перехода без паузы.
    fn prefetch_next(&mut self, force: bool) {
        let next = self.state.next_pos(false);
        let index = next.and_then(|p| self.state.order.get(p).copied());
        let (Some(index), false, true) = (index, self.state.repeat == Repeat::One, self.has_track()) else {
            self.drop_queued();
            return;
        };
        if Some(index) == self.prefetched_for && !force {
            return;
        }
        // A reordered/replaced upcoming row may reuse the same numeric index.
        if force || self.prefetched_for.is_some() { self.drop_queued(); }
        let Some(track) = self.state.queue.get(index) else { return };
        self.prefetch_request += 1;
        self.resolve(track.track_id.clone(), Target::Prefetch { index, request: self.prefetch_request });
    }

    fn drop_queued(&mut self) {
        self.prefetch_request += 1;
        self.prefetched_for = None;
        self.next_ready = None;
        self.cmd.on(self.cur, |m| {
            drop_queued_sync(m);
            Ok(())
        });
    }

    fn reset_cover(&mut self, url: &str) {
        if self.snap.track.as_ref().is_some_and(|t| t.cover == url) { return; }
        if let Some(job) = self.cover_job.take() { job.abort(); }
        self.cover_seq += 1;
        self.cover_requested = 0;
        self.cover_quality = (0, 0);
        self.snap.cover_file.clear();
    }

    fn fetch_cover(&mut self, url: String) {
        if url.is_empty() || (self.cover_size <= self.cover_requested
            && (self.cover_quality.0 > 0 || self.cover_job.as_ref().is_some_and(|job| !job.is_finished()))) { return; }
        if let Some(job) = self.cover_job.take() { job.abort(); }
        self.cover_requested = self.cover_size;
        self.cover_seq += 1;
        let (seq, target, tx, client, dir, slots) = (self.cover_seq, self.cover_size, self.msgs.clone(), self.http.clone(), self.cover_dir.clone(), self.cover_slots.clone());
        let preview = self.cover_quality.0 == 0;
        self.cover_job = Some(tokio::spawn(async move {
            let (low, high) = cover_urls(&url, target);
            let emit = |file, preference| { let _ = tx.send(Msg::Cover { seq, file, preference }); };
            // Preview and original are independent: slow HD requests never delay the first tile.
            let preview_task = async {
                if preview {
                    let mut cached = false;
                    // Old releases downloaded 1000px files even for the mini-player. Keep them available offline.
                    if let Some(old) = cover_variant(&url, "1000x1000") {
                        for legacy in [false, true] {
                            if let Some(file) = cached_cover(&cover_path(&dir, &old, legacy), &slots).await {
                                cached = file.side >= 400;
                                emit(file, 1);
                                break;
                            }
                        }
                    }
                    if !cached { load_cover_candidates(&client, &dir, &low, 400, &slots, true, &emit).await; }
                }
            };
            let original_task = async {
                if !high.is_empty() {
                    load_cover_candidates(&client, &dir, &high, target, &slots, false, &emit).await;
                }
            };
            tokio::join!(preview_task, original_task);
        }));
    }

    fn set_track(&mut self, track: TrackItem, natural: bool) {
        self.manual_tail = false;
        self.end_current(natural);
        self.snap.duration_ms = track.duration_ms;
        self.snap.position_ms = 0;
        self.snap.played_seconds = 0.0;
        self.waiting_at_end = false;
        self.snap.attempt = self.load_token;
        self.snap.buffering = false;
        self.reset_cover(&track.cover);
        self.snap.track = Some(track.clone());
        self.last_time = None;
        self.set_error(String::new());
        self.emit(PlayerEvent::TrackChanged);
        self.emit(PlayerEvent::PositionChanged);
        self.track_live = true;
        self.audible = false;
        self.heard_start=None;
        self.selected_at = std::time::Instant::now();
        self.track_context = self.state.context.clone();
        let started = TrackStarted { attempt: self.snap.attempt, selected_at:self.selected_at, catalog: false, heard_start:None, track, context: self.track_context.clone() };
        self.emit(PlayerEvent::TrackStarted(started));
        self.feed();
    }

    /// Сообщить о конце текущего трека (смена трека или очередь кончилась).
    /// natural — трек доигран (плавный переход начинается раньше конца, но это не пропуск).
    fn end_current(&mut self, natural: bool) {
        if !self.track_live {
            return;
        }
        self.track_live = false;
        let Some(track) = self.snap.track.clone() else {
            return;
        };
        let end = self.snap.position_ms as f64 / 1000.0;
        let ended = TrackEnded {
            attempt: self.snap.attempt,
            track,
            context: self.track_context.clone(),
            played: self.snap.played_seconds, // Let the reporter quantize measured time without rounding up.
            end: round1(end),
            duration_seconds:self.snap.duration_ms.max(0) as f64/1000.,
            natural,
        };
        self.emit(PlayerEvent::TrackEnded(ended));
    }

    fn feed(&mut self) {
        if let Some(feeder) = self.state.feeder
            && self.state.ahead() < FEED_AHEAD as isize
        {
            self.emit(PlayerEvent::NeedMore(feeder));
        }
    }

    // --- события mpv (только от главного экземпляра) ---

    fn message(&mut self, msg: Msg) {
        match msg {
            Msg::Mpv(i, MpvEvent::AudioReconfig) => self.cmd.run(move |pool| pool.apply_eq(i, true)),
            Msg::Mpv(i, event) if i == self.cur => self.mpv_event(event),
            Msg::Mpv(..) => {}
            Msg::Level(i, level) => {
                if i == self.cur && self.snap.levels_wanted && (level - self.snap.level).abs() > 0.005 {
                    self.snap.level = level;
                    self.emit(PlayerEvent::LevelChanged);
                }
            }
            Msg::Time { token, position_epoch, seconds } => {
                if token == self.load_token && position_epoch == self.position_epoch && self.resolving_play.is_none() { self.on_time(seconds); }
            }
            Msg::Resolved { token, target, result } => self.on_resolved(token, target, result),
            Msg::Cover { seq, file, preference } => {
                if seq == self.cover_seq && (file.side, preference) > self.cover_quality {
                    self.cover_quality = (file.side, preference);
                    if file.path != self.snap.cover_file {
                        self.snap.cover_file = file.path;
                        self.emit(PlayerEvent::CoverFileChanged);
                    }
                }
            }
            Msg::PrefetchTimer(token) => {
                if token == self.load_token {
                    self.prefetch_next(false);
                }
            }
            Msg::SecondReady => self.has_second = true,
        }
    }

    fn mpv_event(&mut self, event: MpvEvent) {
        match event {
            MpvEvent::PropertyChange { name, value } => match name.as_str() {
                "pause" => {
                    self.paused = value.as_flag().unwrap_or(false);
                    self.update_playing();
                }
                "idle-active" => {
                    self.idle_active = value.as_flag().unwrap_or(false);
                    self.update_playing();
                    if self.idle_active && self.track_live && self.resolving_play.is_none() && self.snap.played_seconds > 0.0 {
                        // A gapless EOF event may belong to the previous mpv item; idle is definitive.
                        let natural=self.snap.duration_ms>0&&self.snap.position_ms>=self.snap.duration_ms-1000;
                        self.end_current(natural);
                    }
                }
                "paused-for-cache" => {
                    let buffering = self.resolving_play.is_none() && value.as_flag().unwrap_or(false);
                    if buffering != self.snap.buffering {
                        self.last_time = None;
                        self.snap.buffering = buffering;
                        self.emit(PlayerEvent::StateChanged);
                    }
                }
                "duration" => {
                    if self.resolving_play.is_some() { return; }
                    if let Some(seconds) = value.as_f64().filter(|s| *s != 0.0) {
                        self.snap.duration_ms = (seconds * 1000.0) as i64;
                        self.emit(PlayerEvent::PositionChanged);
                    }
                }
                "playlist-pos" => self.on_playlist_pos(value.as_i64()),
                _ => {}
            },
            MpvEvent::EndFile { reason } => self.on_end_file(reason),
            MpvEvent::Shutdown | MpvEvent::AudioReconfig => {}
        }
    }

    fn update_playing(&mut self) {
        let playing = self.resolving_play.is_none() && self.has_track() && !self.paused && !self.idle_active;
        if playing == self.snap.playing {
            return;
        }
        self.last_time = None;
        self.snap.playing = playing;
        self.emit(PlayerEvent::StateChanged);
        let now = Instant::now();
        if playing {
            self.poll_at = Some(now + ms(POSITION_POLL_MS));
            self.autosave_at = Some(now + ms(AUTOSAVE_MS));
        } else {
            self.poll_at = None;
            self.autosave_at = None;
            self.poll_time(); // точная позиция на паузе
            self.schedule_save();
        }
    }

    fn poll_time(&self) {
        if self.resolving_play.is_some() { return; }
        let (i, token, position_epoch, tx) = (self.cur, self.load_token, self.position_epoch, self.msgs.clone());
        self.cmd.run(move |pool| {
            let seconds = pool.get(i).and_then(|m| m.get_property_f64("time-pos"));
            let _ = tx.send(Msg::Time { token, position_epoch, seconds });
        });
    }

    fn on_time(&mut self, seconds: Option<f64>) {
        let Some(seconds) = seconds.filter(|s| s.is_finite() && *s >= 0.) else { return; };
        let last = self.last_time.replace(seconds);
        if self.track_live && self.snap.playing && !self.snap.buffering {
            let delta=heard_delta(last,seconds);
            if delta>0.&&self.heard_start.is_none(){
                // Actual first measured interval, even when resuming or seeking
                // before audible notification. Never infer position from elapsed time.
                self.heard_start=last.map(|start|HeardStart{position_seconds:start,timestamp:ym_api::utc_now_iso(),duration_seconds:self.snap.duration_ms.max(0) as f64/1000.});
            }
            self.snap.played_seconds += delta;
        }
        self.snap.position_ms = (seconds * 1000.0) as i64;
        self.emit(PlayerEvent::PositionChanged);
        if !self.audible && self.track_live && self.snap.played_seconds >= 1.0 {
            self.audible = true;
            if let Some(track)=self.snap.track.clone(){
                let catalog = !self.snap.codec.is_empty() && !matches!(self.snap.codec.as_str(), "S3" | "LOCAL");
                let heard_start=self.heard_start.clone().map(|mut evidence|{evidence.duration_seconds=self.snap.duration_ms.max(0) as f64/1000.;evidence});
                self.emit(PlayerEvent::TrackAudible(TrackStarted {attempt:self.snap.attempt,selected_at:self.selected_at,catalog,heard_start,track,context:self.track_context.clone()}));
            }
        }
        // плавный переход: за crossfade секунд до конца
        let cf = self.crossfade_s;
        if cf > 0
            && !self.manual_tail
            && self.fade.is_none()
            && self.next_ready.is_some()
            && self.snap.duration_ms > 2000 * i64::from(cf)
            && (self.snap.duration_ms - self.snap.position_ms) as f64 / 1000.0 <= f64::from(cf)
        {
            self.begin_crossfade(f64::from(cf));
        }
    }

    /// mpv сам перешёл на заранее поставленный трек (gapless) → догоняем очередь.
    fn on_playlist_pos(&mut self, pos: Option<i64>) {
        if pos.is_none_or(|p| p <= 0) || self.prefetched_for.is_none() {
            return;
        }
        let Some(next) = self.state.next_pos(false) else {
            return;
        };
        self.state.pos = Some(next);
        self.snap.direction = 1;
        self.prefetched_for = None;
        self.load_token += 1;
        self.cmd.on(self.cur, |m| m.command(&["playlist-remove", "0"]));
        self.snap.codec = std::mem::take(&mut self.prefetched_codec);
        self.emit(PlayerEvent::QueueChanged);
        if let Some(track) = self.state.current_track().cloned() {
            let cover = track.cover.clone();
            self.set_track(track, true);
            self.fetch_cover(cover);
        }
        self.prefetch_next(false);
    }

    fn on_end_file(&mut self, reason: i32) {
        self.update_playing();
        if self.resolving_play.is_some() { return; }
        if reason == 4 { self.end_current(false); }
        self.waiting_at_end = reason == 0 && self.state.next_pos(false).is_none();
        if self.waiting_at_end { self.feed(); }
        // Short tracks can finish before the gapless prefetch timer even fires.
        if reason == 0 && self.fade.is_none() && (self.crossfade_s > 0 || self.prefetched_for.is_none()) {
            if let Some(next) = self.state.next_pos(false)
                && self.state.repeat != Repeat::One
            {
                self.state.pos = Some(next);
                self.snap.direction = 1;
                self.emit(PlayerEvent::QueueChanged);
                self.start_current(true);
            }
            return;
        }
        if reason == 4 {
            self.set_error("Не удалось воспроизвести трек — пропускаю".into());
            if self.state.next_pos(false).is_some() {
                self.next();
            }
        }
    }

    // --- плавный переход ---

    fn begin_crossfade(&mut self, length: f64) {
        let Some((index, url, codec)) = self.next_ready.take() else {
            return;
        };
        let Some(next) = self.state.next_pos(false) else {
            return;
        };
        // очередь поменялась или второй mpv ещё не готов — без перехода
        if self.state.order.get(next) != Some(&index) || !self.has_second {
            return;
        }
        let (old, new) = (self.cur, 1 - self.cur);
        let loop_file = if self.state.repeat == Repeat::One { "inf" } else { "no" };
        self.cmd.on(new, move |m| {
            m.set_property_f64("volume", 0.0)?;
            m.set_property_string("loop-file", loop_file)?;
            m.loadfile(&url, "replace", None)?;
            m.set_property_flag("pause", false)
        });
        let now = Instant::now();
        self.fade = Some(Fade { old, new, t0: now, length });
        self.cur = new;
        self.shared.cur.store(new, Ordering::Relaxed);
        self.prefetched_for = None;
        self.state.pos = Some(next);
        self.snap.direction = 1;
        self.snap.codec = codec;
        self.load_token += 1;
        self.emit(PlayerEvent::QueueChanged);
        if let Some(track) = self.state.current_track().cloned() {
            let cover = track.cover.clone();
            self.set_track(track, true);
            self.fetch_cover(cover);
        }
        self.schedule_prefetch();
        self.fade_at = Some(now + ms(FADE_STEP_MS));
    }

    fn fade_step(&mut self) {
        let Some(fade) = &self.fade else {
            self.fade_at = None;
            return;
        };
        let t = fade.t0.elapsed().as_secs_f64() / fade.length;
        if t >= 1.0 {
            self.finish_fade();
            return;
        }
        // равномощная кривая по амплитуде; громкость mpv кубическая — отсюда корень третьей степени
        let base = mpv_volume(self.snap.volume);
        let angle = t * std::f64::consts::FRAC_PI_2;
        let v_old = base * angle.cos().cbrt();
        let v_new = base * angle.sin().cbrt();
        let (old, new) = (fade.old, fade.new);
        self.cmd.run(move |pool| {
            if let (Some(o), Some(n)) = (pool.get(old), pool.get(new)) {
                let _ = o.set_property_f64("volume", v_old);
                let _ = n.set_property_f64("volume", v_new);
            }
        });
    }

    fn finish_fade(&mut self) {
        self.fade_at = None;
        let Some(fade) = self.fade.take() else {
            return;
        };
        let base = mpv_volume(self.snap.volume);
        self.cmd.run(move |pool| {
            if let Some(o) = pool.get(fade.old) {
                let _ = o.command(&["stop"]);
            }
            if let Some(n) = pool.get(fade.new) {
                let _ = n.set_property_f64("volume", base);
            }
        });
    }

    // --- таймеры ---

    fn timers(&mut self) {
        let now = Instant::now();
        if self.eq_at.is_some_and(|t| t <= now) {
            let next = crate::equalizer::approach(self.eq_current, self.eq_target);
            if next != self.eq_current {
                self.eq_current = next;
                self.cmd.run(move |pool| pool.set_eq(next));
            }
            self.eq_at = (next != self.eq_target).then(|| now + ms(crate::equalizer::EQ_STEP_MS));
            if next == [0; 10] && self.eq_target == next {
                self.eq_flat_at = Some(now + ms(crate::equalizer::EQ_FLAT_SETTLE_MS));
            }
        }
        if self.eq_flat_at.is_some_and(|t| t <= now) {
            self.eq_flat_at = None;
            if self.eq_target == [0; 10] { self.cmd.run(MpvPool::settle_flat_eq); }
        }
        if self.poll_at.is_some_and(|t| t <= now) {
            self.poll_at = Some(now + ms(POSITION_POLL_MS));
            self.poll_time();
        }
        if self.fade_at.is_some_and(|t| t <= now) {
            self.fade_at = Some(now + ms(FADE_STEP_MS));
            self.fade_step();
        }
        if self.autosave_at.is_some_and(|t| t <= now) {
            self.autosave_at = Some(now + ms(AUTOSAVE_MS));
            self.schedule_save();
        }
        if self.save_at.is_some_and(|t| t <= now) {
            self.save_at = None;
            self.save_session(false);
        }
    }

    fn schedule_save(&mut self) {
        self.save_at = Some(Instant::now() + ms(SAVE_DEBOUNCE_MS));
    }

    // --- сессия ---

    fn session_data(&self) -> Option<(PathBuf, SessionData)> {
        let path = self.session_file.clone()?;
        if !self.has_track() || self.state.queue.is_empty() {
            return None;
        }
        let data = SessionData {
            items: self.state.queue.clone(),
            order: self.state.order.clone(),
            pos: self.state.pos?,
            position_ms: if self.snap.track.as_ref().map(|t| &t.track_id) == self.state.current_track().map(|t| &t.track_id) {
                self.snap.position_ms
            } else { 0 },
            context: SessionData::saved_context(&self.state.context),
            shuffle: self.state.shuffle,
            repeat: self.state.repeat.as_str().to_owned(),
        };
        Some((path, data))
    }

    fn save_session(&mut self, sync: bool) {
        let Some((path, data)) = self.session_data() else { return };
        self.revision += 1;
        let revision = self.revision;
        let saves = self.saves.clone();
        let write = move || {
            let mut last = saves.lock().unwrap_or_else(|e| e.into_inner());
            if *last >= revision { return; }
            match session::save(&path, &data) {
                Ok(()) => *last = revision,
                Err(e) => tracing::warn!("сессия: {e}"),
            }
        };
        if sync { write(); } else { tokio::task::spawn_blocking(write); }
    }

    /// Очередь и позиция прошлого запуска — на паузе; Play продолжит с той же секунды.
    fn restore_session(&mut self) {
        let Some(data) = self.session_file.as_deref().and_then(session::load) else {
            return;
        };
        let mut data = data;
        let mut remap = Vec::new();
        let mut kept = 0;
        data.items.retain(|t| {
            let keep = queue_member(t,&data.context);
            remap.push(keep.then_some(kept));
            kept += usize::from(keep);
            keep
        });
        if kept == 0 { return; }
        if remap[data.order[data.pos]].is_none() { data.position_ms = 0; }
        let pos = data.order[..data.pos].iter().filter(|&&i| remap[i].is_some()).count();
        self.state.queue = data.items;
        self.state.order = data.order.into_iter().filter_map(|i| remap[i]).collect();
        self.state.pos = Some(pos.min(kept - 1));
        self.state.context = data.context;
        self.state.feeder = None;
        self.state.shuffle = data.shuffle;
        self.state.repeat = Repeat::from_str(&data.repeat).unwrap_or_default();
        self.state.normalize_wave_repeat();
        let Some(track) = self.state.current_track().cloned() else {
            return;
        };
        self.snap.duration_ms = track.duration_ms;
        let cover = track.cover.clone();
        self.reset_cover(&cover);
        self.snap.track = Some(track);
        self.resume_ms = data.position_ms.max(0);
        self.snap.position_ms = self.resume_ms;
        let loop_one = self.state.repeat == Repeat::One;
        self.cmd.on(self.cur, move |m| m.set_property_string("loop-file", if loop_one { "inf" } else { "no" }));
        self.queue_changed(QueueChange::Reset(Arc::default()));
        self.emit(PlayerEvent::QueueChanged);
        self.emit(PlayerEvent::ModeChanged);
        self.emit(PlayerEvent::TrackChanged);
        self.emit(PlayerEvent::PositionChanged);
        self.fetch_cover(cover);
    }
}

fn seek_target(ms: i64, duration: i64) -> i64 {
    if duration <= 0 {
        return ms.max(0);
    }
    ms.clamp(0, duration - (duration / 4).clamp(1, 1000))
}

#[test]
fn manual_seek_stays_inside_track() {
    assert_eq!(seek_target(180000, 180000), 179000);
    assert_eq!(seek_target(5000, 800), 600);
    assert_eq!(seek_target(-1, 800), 0);
    assert_eq!(seek_target(45000, 180000), 45000);
}

pub const MAX_COVER_SIDE: u32 = 4096;
const MAX_COVER_BYTES: usize = 16_000_000;

#[derive(Debug)]
struct CoverFile {
    path: String,
    side: u32,
}

/// The API turns `/%%` into a list-sized URL. Only rewrite the size segment on known avatar hosts.
fn cover_variant(source: &str, size: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(source).ok()?;
    if !matches!(url.host_str()?, "avatars.yandex.net" | "avatars.mds.yandex.net" | "avatars.yandex.ru" | "avatars.mds.yandex.ru")
        || !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some()
    { return None; }
    let (base, suffix) = url.path().rsplit_once('/')?;
    let numeric = suffix.split_once('x').is_some_and(|(w,h)| {
        !w.is_empty() && !h.is_empty() && w.bytes().all(|c| c.is_ascii_digit()) && h.bytes().all(|c| c.is_ascii_digit())
    });
    if !numeric && !matches!(suffix, "orig" | "%%" | "%25%25") { return None; }
    let path = format!("{base}/{size}");
    url.set_path(&path);
    url.set_scheme("https").ok()?;
    Some(url.into())
}

/// High quality prefers original bytes, then actual decoded resolution (not the URL's requested size).
fn cover_urls(source: &str, target: u32) -> (Vec<(String, u8)>, Vec<(String, u8)>) {
    let mut low = Vec::new();
    let mut high = Vec::new();
    if let Some(preview) = cover_variant(source, "400x400") {
        low.push((preview, 1));
        if target > 400 {
            for size in ["orig", if target > 2000 { "4000x4000" } else { "2000x2000" }, "2000x2000", "1000x1000"] {
                let url = cover_variant(source, size).unwrap();
                if !high.iter().any(|(u, _)| *u == url) {
                    high.push((url, if size == "orig" { 3 } else { 2 }));
                }
            }
        }
    }
    if !low.iter().chain(&high).any(|(u, _)| u == source) { low.push((source.to_owned(), 1)); }
    (low, high)
}

fn cover_path(dir: &Path, url: &str, legacy: bool) -> PathBuf {
    // Older releases cached even error pages and low-resolution responses under HD URLs.
    let key = if legacy { url.to_owned() } else { format!("verified-cover-v2:{url}") };
    dir.join(format!("{}.jpg", hex::encode(Sha1::digest(key.as_bytes()))))
}

async fn validate_cover(bytes: Vec<u8>, slots: &Arc<tokio::sync::Semaphore>) -> Result<(Vec<u8>, u32), String> {
    let permit = slots.clone().acquire_owned().await.map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        if bytes.is_empty() || bytes.len() > MAX_COVER_BYTES { return Err("invalid cover byte length".into()); }
        let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().map_err(|e| e.to_string())?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_COVER_SIDE);
        limits.max_image_height = Some(MAX_COVER_SIDE);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader.decode().map_err(|e| e.to_string())?;
        let side = decoded.width().min(decoded.height());
        if side == 0 { return Err("empty cover".into()); }
        Ok((bytes, side))
    }).await.map_err(|e| e.to_string())?
}

async fn cached_cover(path: &Path, slots: &Arc<tokio::sync::Semaphore>) -> Option<CoverFile> {
    if tokio::fs::metadata(path).await.ok()?.len() > MAX_COVER_BYTES as u64 { return None; }
    let bytes = tokio::fs::read(path).await.ok()?;
    let (_, side) = validate_cover(bytes, slots).await.ok()?;
    Some(CoverFile { path: path.to_string_lossy().into_owned(), side })
}

async fn download_cover(client: &reqwest::Client, dir: &Path, url: &str, slots: &Arc<tokio::sync::Semaphore>, preview: bool) -> Result<CoverFile, String> {
    let path = cover_path(dir, url, false);
    if let Some(file) = cached_cover(&path, slots).await { return Ok(file); }
    let legacy = cover_path(dir, url, true);
    // An old preview remains useful offline, but refresh previously unverified HD variants.
    if preview && let Some(file) = cached_cover(&legacy, slots).await { return Ok(file); }
    let fetch = async {
        let mut response = client.get(url).timeout(Duration::from_secs(8)).send().await.and_then(|r| r.error_for_status()).map_err(|e| e.to_string())?;
        let mut bytes = vec![];
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            if bytes.len() + chunk.len() > MAX_COVER_BYTES { return Err("cover too large".into()); }
            bytes.extend_from_slice(&chunk);
        }
        let (bytes, side) = validate_cover(bytes, slots).await?;
        let path = path.clone();
        // Finish the atomic write even if the track has changed while decoding.
        tokio::task::spawn_blocking(move || -> Result<CoverFile, String> {
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            let temp = path.with_extension(format!("{}.part", fastrand::u64(..)));
            let write = std::fs::write(&temp, &bytes).and_then(|_| std::fs::rename(&temp, &path));
            if let Err(e) = write { let _ = std::fs::remove_file(&temp); return Err(e.to_string()); }
            Ok(CoverFile { path: path.to_string_lossy().into_owned(), side })
        }).await.map_err(|e| e.to_string())?
    }.await;
    match fetch {
        Ok(file) => Ok(file),
        Err(err) => cached_cover(&legacy, slots).await.or(cached_cover(&path, slots).await).ok_or(err),
    }
}

/// A provider may return 200 OK with a 100px image for a 2000px URL. Keep looking until decoded pixels suffice.
async fn load_cover_candidates(client: &reqwest::Client, dir: &Path, urls: &[(String, u8)], target: u32, slots: &Arc<tokio::sync::Semaphore>, preview: bool, emit: &impl Fn(CoverFile, u8)) -> u32 {
    let mut best = (0, 0);
    for (url, preference) in urls {
        match download_cover(client, dir, url, slots, preview).await {
            Ok(file) => {
                let quality = (file.side, *preference);
                if quality > best {
                    best = quality;
                    emit(file, *preference);
                }
                if best.0 >= target { break; }
            }
            Err(err) => tracing::debug!("cover request failed: {err}"),
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_metadata() {
        let map = |v: &str| PropertyValue::Map(vec![(LEVEL_KEY.into(), v.into())]);
        assert_eq!(level_from_metadata(&map("-inf")), Some(0.0));
        assert_eq!(level_from_metadata(&map("-6.0")), Some(1.0));
        assert_eq!(level_from_metadata(&map("-42")), Some(0.0));
        assert!((level_from_metadata(&map("-24")).unwrap() - 0.5).abs() < 1e-9);
        assert_eq!(level_from_metadata(&map("abc")), None);
        assert_eq!(level_from_metadata(&PropertyValue::Map(vec![])), None);
        assert_eq!(level_from_metadata(&PropertyValue::Map(vec![("x".into(), "1".into())])), Some(0.0));
        assert_eq!(level_from_metadata(&PropertyValue::None), None);
    }

    #[test]
    fn rounding() {
        assert_eq!(round1(12.345), 12.3);
        assert_eq!(round1(0.06), 0.1);
    }

    fn synthetic_png(w: u32, h: u32) -> Vec<u8> {
        let data = image::RgbImage::from_fn(w, h, |x, y| {
            let value = if ((x + y) % 2) == 0 { 32 } else { 248 };
            image::Rgb([value, value, value])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(data).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn original_request_keeps_provider_path_and_query() {
        for host in ["avatars.yandex.net", "avatars.mds.yandex.net", "avatars.yandex.ru", "avatars.mds.yandex.ru"] {
            let source = format!("http://{host}/get-music-content/id%2Fname/200x200?token=hello%2Fthere");
            assert_eq!(cover_variant(&source, "orig").unwrap(), format!("https://{host}/get-music-content/id%2Fname/orig?token=hello%2Fthere"));
            let (low, high) = cover_urls(&source, 1200);
            assert!(low[0].0.contains("/400x400?"));
            assert!(high[0].0.contains("/orig?"));
            assert!(high[1].0.contains("/2000x2000?"));
        }
        assert_eq!(cover_variant("https://avatars.yandex.net.evil.example/a/400x400", "orig"), None);
        assert_eq!(cover_variant("https://avatars.yandex.net/a/cover.jpg", "orig"), None);
        assert_eq!(cover_variant("https://example.net/a/400x400", "orig"), None);
        let (_, high) = cover_urls("https://avatars.yandex.net/a/400x400", 2400);
        assert!(high.iter().any(|(url, _)| url.ends_with("/4000x4000")));
        assert!(cover_urls("https://avatars.yandex.net/a/400x400", 400).1.is_empty());
    }

    #[tokio::test]
    async fn cover_cached_file_reused_only_when_valid() {
        let dir = std::env::temp_dir().join(format!("ym-player-covers-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&dir).unwrap();
        let url = "https://example.invalid/cover/400x400";
        let path = cover_path(&dir, url, false);
        let slots = Arc::new(tokio::sync::Semaphore::new(2));
        std::fs::write(&path, b"jpg").unwrap();
        assert!(cached_cover(&path, &slots).await.is_none());
        std::fs::write(&path, synthetic_png(14, 9)).unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let file = download_cover(&client, &dir, url, &slots, true).await.unwrap();
        assert_eq!(file.path, path.to_string_lossy());
        assert_eq!(file.side, 9);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn cover_origin_fallback_checks_actual_pixels_and_recovers_bad_cache() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = std::env::temp_dir().join(format!("ym-player-origin-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&dir).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let urls: Vec<_> = [("orig", 3), ("2000x2000", 2), ("1000x1000", 2)].into_iter().map(|(suffix, rank)| (format!("{base}{suffix}"), rank)).collect();
        // Both old and new caches can be corrupt; 200 OK alone is not proof of quality.
        std::fs::write(cover_path(&dir, &urls[0].0, false), b"not an image").unwrap();
        std::fs::write(cover_path(&dir, &urls[1].0, true), synthetic_png(40, 40)).unwrap();
        let server = tokio::spawn(async move {
            for (endpoint, body) in [("orig", synthetic_png(120, 120)), ("2000x2000", b"<!doctype html>Error".to_vec()), ("1000x1000", synthetic_png(1600, 1700))] {
                let (mut socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap();
                let mut request = vec![];
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    assert_eq!(socket.read(&mut byte).await.unwrap(), 1);
                    request.push(byte[0]);
                }
                assert!(String::from_utf8_lossy(&request).starts_with(&format!("GET /{endpoint} HTTP/1.1")));
                let header = format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n", body.len());
                socket.write_all(header.as_bytes()).await.unwrap();
                socket.write_all(&body).await.unwrap();
            }
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let slots = Arc::new(tokio::sync::Semaphore::new(2));
        let observed = std::sync::Mutex::new(Vec::new());
        let side = load_cover_candidates(&client, &dir, &urls, 1200, &slots, false, &|file, _| observed.lock().unwrap().push(file)).await;
        server.await.unwrap();
        assert_eq!(side, 1600);
        let files = observed.into_inner().unwrap();
        assert_eq!(files.iter().map(|f| f.side).collect::<Vec<_>>(), [120, 1600]);
        let decoded = image::ImageReader::open(&files[1].path).unwrap().with_guessed_format().unwrap().decode().unwrap();
        assert_eq!((decoded.width(), decoded.height()), (1600, 1700));
        // Cached valid high-resolution bytes work with the server now offline.
        let again = download_cover(&client, &dir, &urls[2].0, &slots, false).await.unwrap();
        assert_eq!(again.side, 1600);
        assert_eq!(again.path, files[1].path);
        let _ = std::fs::remove_dir_all(dir);
    }
}


#[test]
fn explicit_likes_keep_feed_filtered_artist_and_never_redirect_selection() {
    let artists=|id:&str,artists:&str,available|TrackItem{track_id:id.into(),artists:artists.into(),available,..Default::default()};
    let items=vec![artists("1","SHAMAN",true),artists("2","Fixture",true),artists("3","Fixture",false)];
    let (a,b)=ym_api::items::contexts::LIKED;
    let likes=PlayContext::new(a,b);
    let (queue, index)=selected_queue(items.clone(),0,&likes).unwrap();
    assert_eq!(queue.len(),2); assert_eq!(queue[index].track_id,"1");
    assert!(selected_queue(items.clone(),2,&likes).is_none());
    assert!(selected_queue(items.clone(),0,&PlayContext::default()).is_none());
    let (queue,index)=selected_queue(items,1,&PlayContext::default()).unwrap();
    assert_eq!(queue[index].track_id,"2");
}
