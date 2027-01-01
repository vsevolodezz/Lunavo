mod catalog;
mod artist_actions;
mod experiments;
mod wave_invite;
mod offline;
mod design;
#[cfg(any(windows, target_os = "macos"))]
mod desktop;
mod window;
mod player;
mod playlists;
mod updates;
mod settings;
use design::*;
use eframe::egui::*;
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};
use ym_api::items::{PlayContext, TrackItem};
use ym_platform::{SettingKey as K, SettingValue as V, SettingsStore};
use ym_player::PlayerSnapshot;
use ym_services::{AuthState, PlaylistKey, SearchKind, SearchResults, Services, ServicesOptions};

pub fn run() -> anyhow::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let _guard = rt.enter();
    let smoke = std::env::args().any(|a| a == "--smoke-test");
    if !smoke && rt.block_on(ym_platform::single_instance::raise_running_instance()) {
        return Ok(());
    }
    #[cfg(any(windows, target_os = "macos"))]
    let listener = if smoke {
        None
    } else {
        match rt.block_on(ym_platform::InstanceListener::start()) {
            Ok(listener) => Some(listener),
            Err(ym_platform::PlatformError::Io(e)) if e.kind() == std::io::ErrorKind::AddrInUse
                || (cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 231))) => {
                // Another launch may hold the Unix socket lock or the first named
                // pipe (Windows reports ERROR_ACCESS_DENIED/ERROR_PIPE_BUSY).
                // Give that process time to accept our raise request.
                let raised = rt.block_on(async {
                    tokio::time::timeout(Duration::from_secs(3), async {
                        loop {
                            if ym_platform::single_instance::raise_running_instance().await { break; }
                            tokio::time::sleep(Duration::from_millis(80)).await;
                        }
                    }).await.is_ok()
                });
                if raised { return Ok(()); }
                anyhow::bail!("Lunavo уже запускается или не отвечает; второй экземпляр не запущен");
            }
            Err(e) => return Err(e.into()),
        }
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let listener = if smoke {
        None
    } else {
        rt.block_on(ym_platform::InstanceListener::start()).ok()
    };
    let settings = if smoke {
        SettingsStore::in_memory()
    } else {
        SettingsStore::open(None)
    };
    settings::migrate_bass_preset(&settings);
    let scenario = if smoke {
        std::env::args().nth(2).unwrap_or_default()
    } else {
        String::new()
    };
    if scenario == "glass" {
        settings.set(K::BackdropMode, V::Str("glass".into()));
        settings.set(K::AmbientBackground, V::Bool(true));
    }
    if scenario == "tray-exit" {
        settings.set(K::CloseToTray, V::Bool(true));
    }
    if scenario == "light" || scenario == "lyrics-light" {
        settings.set(K::ThemeMode, V::Str("light".into()));
    }
    let services = Services::start(
        rt.handle(),
        settings.clone(),
        ServicesOptions {
            persist_session: !smoke,
            enable_mpris: false,
            no_report: smoke || std::env::var_os("YAMUSIC_NO_REPORT").is_some(),
        },
    )?;
    let (enabled, bands) = settings::equalizer(&settings);
    if enabled {
        services.player.set_equalizer(bands);
    }
    if !smoke {
        services.auth.start()
    }
    let viewport = ViewportBuilder::default()
        .with_inner_size([
            settings.get_int(K::WindowWidth).clamp(480, 3840) as f32,
            settings.get_int(K::WindowHeight).clamp(400, 2160) as f32,
        ])
        .with_min_inner_size([370., window::MINI_HEIGHT])
        .with_icon(moon_icon());
    #[cfg(windows)]
    let viewport = viewport.with_decorations(false);
    // Keep an AppKit titled, resizable NSWindow for native fullscreen Spaces,
    // but draw the entire content (including its title bar) ourselves.
    #[cfg(target_os = "macos")]
    let viewport = viewport.with_title_shown(false).with_titlebar_shown(false)
        .with_titlebar_buttons_shown(false).with_fullsize_content_view(true);
    let pos = (settings.get_int(K::WindowX), settings.get_int(K::WindowY));
    let viewport = if !smoke
        && pos.0 != ym_platform::settings::WINDOW_POS_UNSET
        && pos.1 != ym_platform::settings::WINDOW_POS_UNSET
    {
        viewport.with_position([pos.0 as f32, pos.1 as f32])
    } else {
        viewport
    }
    .with_maximized(!smoke && settings.get_bool(K::WindowMaximized));
    let viewport = match scenario.as_str() {
        "stress" => viewport.with_inner_size([375., 540.]),
        "focus-meta-narrow" => viewport.with_inner_size([440., 620.]),
        "card" => viewport.with_inner_size([410., 560.]),
        "mini" => viewport.with_inner_size([450., window::MINI_HEIGHT]),
        "compact" => viewport.with_inner_size([680., 620.]),
        _ => viewport,
    };
    // Use a reproducible work area on hosted Macs. Their desktop can be
    // smaller than the normal 1280×800 window; AppKit may constrain each new
    // window slightly differently. This is only for the six offline QA scenes.
    #[cfg(target_os = "macos")]
    let viewport = if packaged_mac_dialog_scene(&scenario) {
        viewport.with_inner_size([960., 600.]).with_resizable(false)
    } else {
        viewport
    };
    let result = eframe::run_native(
        "Lunavo",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            fonts(&cc.egui_ctx);
            if let Some(mut listener) = listener {
                let window = cc.egui_ctx.clone();
                tokio::spawn(async move {
                    while listener.recv().await.is_some() {
                        #[cfg(target_os = "macos")]
                        desktop::raise(&window);
                        #[cfg(not(target_os = "macos"))]
                        {
                            window.send_viewport_cmd(ViewportCommand::Visible(true));
                            window.send_viewport_cmd(ViewportCommand::Minimized(false));
                            window.send_viewport_cmd(ViewportCommand::Focus);
                            window.request_repaint();
                        }
                    }
                });
            }
            let mut app = App::new(services, smoke, cc);
            if smoke {
                app.page = match std::env::args().nth(2).as_deref() {
                    Some("settings") => Page::Settings,
                    Some("sound") => {
                        app.tab = 1;
                        Page::Settings
                    }
                    Some("window") => {
                        app.tab = 2;
                        Page::Settings
                    }
                    Some("censor") => {
                        app.tab = 4;
                        Page::Settings
                    }
                    Some("about") => {
                        app.tab = 5;
                        Page::Settings
                    }
                    Some("search") => Page::Search,
                    Some("mini") => Page::Mini,
                    Some("likes") => Page::Likes,
                    Some("playing" | "stress" | "focus-meta" | "focus-meta-menu" | "focus-meta-tooltip" | "focus-meta-narrow") => Page::Playing,
                    Some("api-rooms" | "api-rename" | "api-create" | "api-leave") => Page::Feature(experiments::Tab::Rooms),
                    Some("api-playlist-create") => {
                        app.catalog.playlist_dialog=Some(playlists::PlaylistDialog::smoke_create());
                        Page::Likes
                    }
                    Some("api-artist-confirm") => {
                        app.artist_taste=artist_actions::ArtistTaste::smoke_confirmation();
                        Page::Feature(experiments::Tab::ArtistDislikes)
                    }
                    Some("api-history") => Page::Feature(experiments::Tab::History),
                    Some("api-favorites") => Page::Feature(experiments::Tab::Favorites),
                    Some("api-playlists") =>{
                        let key=PlaylistKey{uid:12,kind:15};
                        app.playlist=Some((key,Arc::new(vec![TrackItem{
                            track_id:"101".into(),album_id:"201".into(),title:"Ночной трамвай".into(),
                            artists:"Тестовый исполнитель".into(),duration_ms:212000,available:true,..Default::default()
                        }])));
                        Page::Playlist(key)
                    },
                    Some("api-history-partial" | "api-history-device") => Page::Feature(experiments::Tab::History),
                    Some("api-history-files" | "api-saved-files") => Page::Feature(experiments::Tab::SavedFiles),
                    Some("api-recommendations") => Page::Feature(experiments::Tab::Recommendations),
                    Some("lyrics" | "lyrics-light" | "loading" | "missing") => Page::Lyrics,
                    Some("card") => Page::Mini,
                    Some("dock") => {
                        app.dock = Some(Page::Queue);
                        Page::Wave
                    }
                    _ => Page::Wave,
                };
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"));
    drop(_guard);
    rt.shutdown_timeout(Duration::from_secs(2));
    result
}
#[derive(Clone, Copy, PartialEq, Debug, Eq, Hash, Default)]
enum Page {
    #[default]
    Wave,
    Likes,
    Search,
    Detail,
    Playlist(PlaylistKey),
    Queue,
    Lyrics,
    Settings,
    Playing,
    Mini,
    Feature(experiments::Tab),
}
#[derive(Default)]
struct Listing {
    title: String,
    subtitle: String,
    cover: String,
    items: SearchResults,
    favorite: Option<(ym_api::client::experiments_collection::FavoriteKind,String)>,
}
#[derive(Default)]
struct Catalog {
    scope: Option<(ym_api::YmClient,i64)>,
    search_at: Option<std::time::Instant>,
    queue_filter: Option<String>,
    filter: Option<String>,
    query: String,
    kind: SearchKind,
    results: Arc<Listing>,
    detail: Arc<Listing>,
    pending: Option<(bool, mpsc::Receiver<Result<Listing, String>>)>,
    error: String,
    playlist_dialog: Option<playlists::PlaylistDialog>,
}
// Screenshot fixtures only. Counted frames can occur during egui's Area fade-in,
// especially on fast CI runners; use a real settle interval for dialog comparisons.
#[cfg(any(test, target_os = "macos"))]
fn packaged_mac_dialog_scene(scene: &str) -> bool {
    matches!(scene, "api-rooms" | "api-create" | "api-rename" | "api-leave"
        | "api-playlist-create" | "api-artist-confirm")
}

#[derive(Default)]
struct SmokeCapture {
    first:Option<std::time::Instant>,
    requested:Option<u32>,
}
impl SmokeCapture {
    fn step(&mut self,scene:&str,frame:u32,now:std::time::Instant)->(bool,bool){
        let settled_baseline = cfg!(target_os = "macos") && scene == "api-rooms";
        if !settled_baseline && !matches!(scene,"api-create"|"api-rename"|"api-leave"|"api-playlist-create"|"api-artist-confirm"){
            return (frame==4,frame>=8);
        }
        let first=*self.first.get_or_insert(now);
        let snap=frame>=4 && self.requested.is_none() && now.saturating_duration_since(first)>=Duration::from_millis(650);
        if snap{self.requested=Some(frame);}
        (snap,self.requested.is_some_and(|sent|frame.saturating_sub(sent)>=6))
    }
}
#[test]
fn smoke_dialog_capture_waits_for_settled_surface_without_changing_other_scenes(){
    let t=std::time::Instant::now();
    for scene in ["api-create","api-rename","api-leave","api-playlist-create","api-artist-confirm"]{
        let mut clock=SmokeCapture::default();
        for n in 1..=10{assert_eq!(clock.step(scene,n,t+Duration::from_millis(n as u64)),(false,false));}
        assert_eq!(clock.step(scene,11,t+Duration::from_millis(700)),(true,false));
        assert_eq!(clock.step(scene,12,t+Duration::from_secs(1)),(false,false));
        assert_eq!(clock.step(scene,17,t+Duration::from_secs(2)),(false,true));
    }
    let mut baseline = SmokeCapture::default();
    assert!(packaged_mac_dialog_scene("api-rooms"));
    assert_eq!(baseline.step("api-rooms", 4, t), (!cfg!(target_os = "macos"), false));
    if cfg!(target_os = "macos") {
        assert_eq!(baseline.step("api-rooms", 12, t + Duration::from_secs(1)), (true, false));
        assert_eq!(baseline.step("api-rooms", 18, t + Duration::from_secs(2)), (false, true));
    }
    for scene in ["api-chooser","focus-meta-tooltip","lyrics","mini"]{
        assert!(!packaged_mac_dialog_scene(scene));
        let mut clock=SmokeCapture::default();
        for n in 1..=9{assert_eq!(clock.step(scene,n,t),(n==4,n>=8));}
    }
}
struct App {
    library_events: tokio::sync::broadcast::Receiver<ym_services::LibraryEvent>,
    likes: Option<Arc<Vec<TrackItem>>>,
    playlist: Option<(PlaylistKey, Arc<Vec<TrackItem>>)>,
    toast: Option<(std::time::Instant, String)>,
    #[cfg(any(windows, target_os = "macos"))]
    desktop: desktop::Desktop,
    s: Services,
    smoke: bool,
    frames: u32,
    smoke_capture: SmokeCapture,
    page: Page,
    history: Vec<(Page, Option<Arc<Listing>>, Option<String>)>,
    normal_pos: Option<Pos2>,
    maximized: bool,
    mini_origin: Option<window::Origin>,
    window_transition: Option<window::Transition>,
    pinned: bool,
    dock: Option<Page>,
    wide: bool,
    p: Palette,
    art: Art,
    cover_size: u32,
    dirty: bool,
    drawer: bool,
    updates: updates::Updates,
    catalog: Catalog,
    experimental: experiments::Experiment,
    artist_taste: artist_actions::ArtistTaste,
    requests: tokio::sync::broadcast::Receiver<ym_services::AppRequest>,
    normal_size: Vec2,
    token: String,
    tab: usize,
    motion: Motion,
}
impl App {
    fn new(s: Services, smoke: bool, cc: &eframe::CreationContext<'_>) -> Self {
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = cc;
        let normal_size = vec2(s.settings.get_int(K::WindowWidth).clamp(480, 3840) as f32,
            s.settings.get_int(K::WindowHeight).clamp(400, 2160) as f32);
        let x = s.settings.get_int(K::WindowX);
        let y = s.settings.get_int(K::WindowY);
        let normal_pos = (x != ym_platform::settings::WINDOW_POS_UNSET && y != ym_platform::settings::WINDOW_POS_UNSET)
            .then(|| pos2(x as f32, y as f32));
        let maximized = s.settings.get_bool(K::WindowMaximized);
        Self {
            #[cfg(any(windows, target_os = "macos"))]
            desktop: desktop::Desktop::new(smoke, cc, s.player.clone()),
            library_events: s.library.subscribe(),
            likes: None,
            playlist: None,
            toast: None,
            requests: s.app_requests(),
            dock: None,
            s,
            smoke,
            frames: 0,
            smoke_capture: Default::default(),
            page: Page::Wave,
            history: vec![],
            normal_pos,
            maximized,
            mini_origin: None,
            window_transition: None,
            pinned: true,
            wide: false,
            p: Palette::default(),
            art: Art::default(),
            cover_size: 400,
            dirty: true,
            drawer: false,
            updates: Default::default(),
            catalog: Catalog::default(),
            artist_taste: Default::default(),
            experimental: if smoke {
                let scenario=std::env::args().nth(2).unwrap_or_default();
                match scenario.as_str(){
                    "api-rooms"=>experiments::Experiment::smoke(experiments::Tab::Rooms),
                    "api-history"=>experiments::Experiment::smoke(experiments::Tab::History),"api-favorites"=>experiments::Experiment::smoke(experiments::Tab::Favorites),
                    "api-playlists"=>experiments::Experiment::smoke(experiments::Tab::Favorites),"api-history-partial"=>experiments::Experiment::smoke_history_partial(),"api-history-device"=>experiments::Experiment::smoke(experiments::Tab::History),"api-history-files"|"api-saved-files"=>experiments::Experiment::smoke_saved_files(),"api-chooser"|"api-recommendations"=>experiments::Experiment::smoke(experiments::Tab::Rooms),"api-chooser-sparse"=>experiments::Experiment::smoke_sparse(),"api-rename"|"api-create"|"api-leave"=>experiments::Experiment::smoke_room_dialog(&scenario),_=>Default::default()}
            }else{Default::default()},
            normal_size,
            token: String::new(),
            tab: 0,
            motion: Motion::default(),
        }
    }
    fn product_modal_open(&self)->bool {
        self.catalog.playlist_dialog.is_some() || self.experimental.modal_open() ||
            self.artist_taste.confirmation_open() || (!self.smoke && self.updates.visible())
    }
    fn product_dialogs(&mut self,ctx:&Context) {
        // Exactly one topmost owner; do not stack a background update over a confirmation.
        if self.catalog.playlist_dialog.is_some(){self.playlist_dialogs(ctx);}
        else if self.experimental.modal_open(){self.feature_dialogs(ctx);}
        else if self.artist_taste.confirmation_open(){self.artist_taste_confirmation(ctx);}
        else if !self.smoke && self.updates.install(ctx,self.p){self.quit(ctx);}
    }
    fn request_cover(&mut self, side: u32) {
        if self.cover_size != side {
            self.cover_size = side;
            self.s.player.set_cover_size(side);
        }
    }
    fn quit(&self, ctx: &Context) {
        #[cfg(any(windows, target_os = "macos"))]
        self.desktop.quit();
        #[cfg(not(any(windows, target_os = "macos")))]
        ctx.send_viewport_cmd(ViewportCommand::Close);
        #[cfg(any(windows, target_os = "macos"))]
        let _ = ctx;
    }
    fn back(&mut self) {
        self.experimental.listen_origin=None;
        let (page, detail, filter) = self.history.pop().unwrap_or((Page::Wave, None, None));
        if let Some(detail) = detail {
            self.catalog.pending = None;
            self.catalog.error.clear();
            self.catalog.detail = detail;
        }
        if matches!(self.page, Page::Detail | Page::Search) && page != self.page {
            self.catalog.pending = None;
            self.catalog.error.clear();
            self.catalog.search_at = None;
        }
        self.page = page;
        self.catalog.filter = filter;
        self.drawer = false;
    }
    fn go(&mut self, page: Page) {
        if self.wide
            && matches!(page, Page::Queue | Page::Lyrics)
            && !(cfg!(any(windows, target_os = "macos")) && self.page == Page::Playing)
            && !matches!(self.page, Page::Queue | Page::Lyrics | Page::Mini)
        {
            self.dock = if self.dock == Some(page) {
                None
            } else {
                Some(page)
            };
            return;
        }
        self.push_page(page);
    }
    fn push_page(&mut self, page: Page) {
        if self.page != page || page == Page::Detail {
            self.experimental.listen_origin=None;
            if self.page != page && matches!(self.page, Page::Detail | Page::Search) {
                self.catalog.pending = None;
                self.catalog.error.clear();
                self.catalog.search_at = None;
            }
            if self.history.len() >= 32 {
                self.history.remove(0);
            }
            let detail = (self.page == Page::Detail && !self.catalog.detail.title.is_empty())
                .then(|| self.catalog.detail.clone());
            self.history
                .push((self.page, detail, self.catalog.filter.take()));
            self.page = page;
            self.catalog.filter = None;
            self.drawer = false;
        }
    }
    fn sidebar(&mut self, ui: &mut Ui) {
        let s = self.s.clone();
        let short = ui.available_width() < 100.;
        ui.add_space(6.);
        ui.horizontal(|ui| {
            if icon(ui, "menu_open", "Свернуть меню") {
                if ui.ctx().screen_rect().width() < 880. {
                    self.drawer = !self.drawer
                } else {
                    s.settings.set(K::SidebarCollapsed, V::Bool(!short));
                }
            }
            if !short {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(33.), Sense::hover());
                let texture = ui
                    .ctx()
                    .data_mut(|d| d.get_temp::<TextureHandle>(Id::new("lunavo-mark")));
                let texture = texture.unwrap_or_else(|| {
                    let t = ui.ctx().load_texture(
                        "lunavo",
                        ColorImage::from_rgba_unmultiplied([128, 128], &moon_icon().rgba),
                        TextureOptions::LINEAR,
                    );
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(Id::new("lunavo-mark"), t.clone()));
                    t
                });
                Image::new(&texture).paint_at(ui, r);
                ui.heading(RichText::new("Lunavo").size(23.));
            }
        });
        ui.add_space(10.);
        for (page, name, label) in [
            (Page::Wave, "graphic_eq", "Моя волна"),
            (Page::Likes, "favorite", "Мне нравится"),
            (Page::Search, "search", "Поиск"),
            (Page::Feature(experiments::Tab::Rooms), "account_circle", "Совместная волна"),
        ] {
            if nav_row(ui, self.p, name, label, self.page == page, short, false).select.clicked() {
                if let Page::Feature(tab)=page {self.open_experiment(tab)} else {self.go(page)}
            }
        }
        ui.add_space(10.);
        if !short {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Плейлисты").size(14.).strong().color(self.p.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, "add", "Создать плейлист") { self.open_create_playlist(None); }
                });
            });
            ScrollArea::vertical()
                .max_height((ui.available_height() - 82.).max(0.))
                .show(ui, |ui| {
                    let lists = s.library.playlists();
                    if s.library.playlists_loading() {
                        ui.horizontal(|ui| { ui.spinner(); ui.weak("Загрузка…"); });
                    } else if lists.is_empty() {
                        ui.weak(if s.auth.account().is_none() { "Войдите в аккаунт" } else { "Нет плейлистов" });
                    }
                    for list in lists {
                        let k = PlaylistKey { uid: list.uid, kind: list.kind };
                        let label = if list.title.is_empty() { "Плейлист" } else { &list.title };
                        let row = nav_row(ui, self.p, "queue_music", label, self.page == Page::Playlist(k),
                            false, s.library.can_delete_playlist(k));
                        if row.delete.is_some_and(|r| r.clicked()) {
                            self.open_delete_playlist(k);
                        } else if row.select.clicked() {
                            self.show_playlist(k);
                        }
                    }
                });
        }
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            let auth = s.auth.snapshot();
            let name = auth
                .account
                .map(|a| a.display_name)
                .unwrap_or_else(|| "Войти в Яндекс".into());
            if short {
                if icon(ui, "settings", "Настройки") {
                    self.tab = 0;
                    self.go(Page::Settings)
                }
            } else {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            [ui.available_width() - 42., 44.],
                            Button::new(name).truncate(),
                        )
                        .clicked()
                    {
                        self.tab = 3;
                        self.go(Page::Settings)
                    }
                    if icon(ui, "settings", "Настройки") {
                        self.tab = 0;
                        self.go(Page::Settings)
                    }
                });
            }
        });
    }
}
impl Drop for App {
    fn drop(&mut self) {
        if !self.smoke {
            if self.wide {
                self.s
                    .settings
                    .set(K::RightPanelOpen, V::Bool(self.dock.is_some()));
                if let Some(panel) = self.dock {
                    self.s.settings.set(
                        K::RightPanelTab,
                        V::Str(
                            if panel == Page::Lyrics {
                                "lyrics"
                            } else {
                                "queue"
                            }
                            .into(),
                        ),
                    );
                }
            }
            if let Some(pos) = self.normal_pos {
                self.s
                    .settings
                    .set(K::WindowX, V::Int(pos.x.round() as i64));
                self.s
                    .settings
                    .set(K::WindowY, V::Int(pos.y.round() as i64));
            }
            self.s
                .settings
                .set(K::WindowMaximized, V::Bool(self.maximized));
            self.s
                .settings
                .set(K::WindowWidth, V::Int(self.normal_size.x.round() as i64));
            self.s
                .settings
                .set(K::WindowHeight, V::Int(self.normal_size.y.round() as i64));
        }
        self.s.shutdown()
    }
}
fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        // Offline screenshot scene: activate the real menu by its actual button geometry.
        if self.smoke && self.frames == 2 && matches!(std::env::args().nth(2).as_deref(),Some("api-chooser"|"api-chooser-sparse")) {
            if let Some(pos)=ctx.data(|d|d.get_temp::<Pos2>(Id::new("api-chooser-anchor"))){
                raw.events.push(Event::PointerMoved(pos));
                for pressed in [true,false]{raw.events.push(Event::PointerButton{pos,button:PointerButton::Primary,pressed,modifiers:Modifiers::NONE});}
            }
        }
        // Synthetic native focus-player smoke scenes use the real painted hit
        // target. Advance only the hover fixture's clock so egui's normal
        // tooltip dwell expires before the fixed fourth-frame screenshot.
        if self.smoke {
            let scenario=std::env::args().nth(2);
            if scenario.as_deref()==Some("focus-meta-tooltip") {
                raw.time=Some(raw.time.unwrap_or_else(||ctx.input(|i|i.time))+self.frames as f64*0.35);
            }
            if self.frames==2 && matches!(scenario.as_deref(),Some("focus-meta-menu"|"focus-meta-tooltip")) {
                let menu=scenario.as_deref()==Some("focus-meta-menu");
                let key=if menu{"focus-meta-artist-anchor"}else{"focus-meta-title-anchor"};
                if let Some(pos)=ctx.data(|d|d.get_temp::<Pos2>(Id::new(key))) {
                    raw.events.push(Event::PointerMoved(pos));
                    if menu {for pressed in [true,false]{raw.events.push(Event::PointerButton{pos,button:PointerButton::Primary,pressed,modifiers:Modifiers::NONE});}}
                }
            }
        }
        let wheel = raw.events.iter().any(|e| {
            matches!(
                e,
                Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    ..
                }
            )
        });
        if wheel {
            let time = raw.time.unwrap_or_else(|| ctx.input(|i| i.time));
            let fast = self.motion.wheel_at > 0. && time - self.motion.wheel_at < 0.09;
            self.motion.wheel_at = time;
            let step = self.s.settings.get_int(K::WheelStep).clamp(60, 480) as f32;
            ctx.options_mut(|o| o.line_scroll_speed = if fast { step * 2. } else { step });
        }
    }
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        self.p.panel.to_normalized_gamma_f32()
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.poll_experiments(ctx);
        self.poll_artist_taste(ctx);
        self.frames = self.frames.saturating_add(1);
        if !self.smoke {
            self.updates.poll(ctx);
        }
        #[cfg(any(windows, target_os = "macos"))]
        self.desktop.update(ctx, &self.s);
        if self.smoke && std::env::args().nth(2).as_deref() == Some("tray-exit") {
            if self.frames == 3 {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        } else if self.smoke {
            let (capture,close)=self.smoke_capture.step(&std::env::args().nth(2).unwrap_or_default(),self.frames,std::time::Instant::now());
            if capture {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            ctx.input(|i| {
                for event in &i.events {
                    if let Event::Screenshot { image, .. } = event {
                        let bytes: Vec<_> =
                            image.pixels.iter().flat_map(|x| x.to_array()).collect();
                        if let Some(img) = image::RgbaImage::from_raw(
                            image.width() as u32,
                            image.height() as u32,
                            bytes,
                        ) {
                            let _ = image::DynamicImage::ImageRgba8(img)
                                .thumbnail(960, 640)
                                .save(".tools/preview.png");
                        }
                    }
                }
            });
            if close {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        while let Ok(req) = self.requests.try_recv() {
            ctx.send_viewport_cmd(match req {
                ym_services::AppRequest::RaiseWindow => ViewportCommand::Focus,
                ym_services::AppRequest::Quit => {
                    self.quit(ctx);
                    continue;
                }
            })
        }
        let mut now = self.s.player.snapshot();
        if self.smoke
            && matches!(
                std::env::args().nth(2).as_deref(),
                Some(
                    "card"
                        | "dock"
                        | "playing"
                        | "mini"
                        | "stress"
                        | "focus-meta"
                        | "focus-meta-menu"
                        | "focus-meta-tooltip"
                        | "focus-meta-narrow"
                        | "lyrics"
                        | "lyrics-light"
                        | "loading"
                        | "missing"
                )
            )
        {
            let focus_qa=std::env::args().nth(2).is_some_and(|s|s.starts_with("focus-meta"));
            let items: Vec<_> = [
                "Ночной трамвай",
                "Огни у реки",
                "Первая электричка",
                "Улицы после дождя",
                "По дороге к маяку",
                "Дальняя станция",
                "Северный ветер",
                "Линия горизонта",
            ]
            .iter()
            .enumerate()
            .map(|(i, title)| TrackItem {
                title: if i==0 && focus_qa {
                    "Очень длинное тестовое название для проверки полной подписи и обрезки текста в плеере".into()
                } else if i == 0 && std::env::args().nth(2).as_deref() == Some("stress") {
                    "Очень длинное название для проверки узкого окна и переноса текста".into()
                } else {
                    title.to_string()
                },
                artists: if i==0&&focus_qa {"Александра Сергеевна Константинопольская, Северный квартет, Вечерний ансамбль".into()}else{"Тестовый исполнитель".into()},
                artist_refs: if i==0&&focus_qa {
                    [("test-artist-a","Александра Сергеевна Константинопольская"),("test-artist-b","Северный квартет"),("test-artist-c","Вечерний ансамбль")].into_iter().map(|(id,name)|ym_api::items::ArtistRef{id:id.into(),name:name.into()}).collect()
                }else{Vec::new()},
                explicit: i == 0,
                album_id: "test".into(),
                album: if i==0&&focus_qa {"Синтетический альбом для проверки интерфейса".into()}else{"Вечерний маршрут".into()},
                track_id: format!("test-{i}"),
                duration_ms: 212000,
                available: true,
                ..Default::default()
            })
            .collect();
            now.track = items.first().cloned();
            now.queue = Arc::new(items);
            now.current_index = 0;
            now.playing = true;
            now.position_ms = 87000;
            now.duration_ms = 212000;
            #[cfg(any(windows, target_os = "macos"))]
            if let Some(path) = std::env::var_os("LUNAVO_SMOKE_COVER").map(std::path::PathBuf::from) {
                if path.is_absolute() && path.is_file() {
                    now.cover_file = path.to_string_lossy().into_owned();
                }
            }
            if focus_qa || std::env::args().nth(2).as_deref() == Some("dock")
                || (cfg!(any(windows, target_os = "macos")) && std::env::args().nth(2).as_deref() == Some("playing")) {
                now.codec = "S3".into();
            }
        }
        let levels = self.page == Page::Playing && self.s.settings.get_bool(K::CoverPulse);
        if levels != now.levels_wanted {
            self.s.player.set_levels_wanted(levels)
        }
        let system = ctx.input(|i| i.raw.system_theme);
        let calm = self.s.settings.get_bool(K::CalmWhenInactive) && !ctx.input(|i| i.focused);
        if !calm {
            self.motion.phase += ctx.input(|i| i.stable_dt.min(0.10));
        }
        let previous_art = self.art.backdrop();
        let source = now.track.as_ref().map(|t| t.cover.as_str()).unwrap_or_default();
        let changed = self.art.update(ctx, &now.cover_file, source);
        if changed || self.dirty || self.motion.system != system {
            if self.frames > 1 && !calm {
                self.motion.begin(self.p, now.direction, previous_art);
            }
            self.motion.system = system;
            self.p = Palette::apply(ctx, &self.s.settings, self.art.seed);
            self.dirty = false;
        }
        self.motion.release_finished_art();
        ctx.request_repaint_after(Duration::from_millis(
            if (now.playing && !calm) || self.smoke {
                33
            } else {
                200
            },
        ));
        let size = ctx.screen_rect().size();
        self.advance_window_transition(ctx);
        if self.page != Page::Mini
            && self.window_transition.is_none()
            && size.y >= 400.
            && !ctx.input(|i| {
                i.viewport().fullscreen.unwrap_or(false) || i.viewport().minimized.unwrap_or(false)
            })
        {
            self.maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            if !self.maximized {
                self.normal_size = size;
                self.normal_pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
            }
        }
        if !self.product_modal_open() { self.shortcuts(ctx); }
        self.poll();
        use ym_services::LibraryEvent;
        loop {
            match self.library_events.try_recv() {
                Ok(LibraryEvent::Notice(text)) => {
                    self.toast = Some((std::time::Instant::now(), text))
                }
                Ok(LibraryEvent::Liked(_)) => self.likes = None,
                Ok(LibraryEvent::PlaylistDeleted(key)|LibraryEvent::PlaylistHidden(key)) => {
                    self.history.retain(|(p, _, _)| *p != Page::Playlist(key));
                    if self.playlist.as_ref().is_some_and(|(k, _)| *k == key) { self.playlist = None; }
                    if self.page == Page::Playlist(key) { self.back(); }
                }
                Ok(LibraryEvent::PlaylistTracks { key, .. })
                    if self.playlist.as_ref().is_some_and(|(k, _)| *k == key) =>
                {
                    self.playlist = None
                }
                Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {
                    self.likes = None;
                    self.playlist = None
                }
                Err(_) => break,
                _ => {}
            }
        }
        if let Some((at, text)) = &self.toast {
            if at.elapsed() < Duration::from_secs(3) {
                Area::new(Id::new("notice"))
                    .order(Order::Foreground)
                    .anchor(Align2::CENTER_BOTTOM, vec2(0., if ctx.screen_rect().height() < 380. { -12. } else { -106. }))
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(self.p.accent)
                            .corner_radius(18)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_max_width((ctx.screen_rect().width() - 48.).clamp(120., 420.));
                                ui.colored_label(self.p.on, text);
                            });
                    });
            } else {
                self.toast = None
            }
        }
        #[cfg(any(windows, target_os = "macos"))]
        self.window_chrome(ctx);
        if self.page == Page::Mini || size.y < 380. {
            CentralPanel::default().show(ctx, |ui| self.mini(ui, &now));
            self.product_dialogs(ctx);
            return;
        }
        self.wide = size.x >= 1100.;
        #[cfg(any(windows, target_os = "macos"))]
        {
            let focus = matches!(self.page, Page::Playing | Page::Lyrics);
            let reveal = ctx.animate_bool_with_time(Id::new("focus-reveal"), focus, if calm { 0. } else { 0.18 });
            if focus {
                self.focus_player(ctx, &now, reveal);
                self.product_dialogs(ctx);
                return;
            }
        }
        if self.page != Page::Playing { self.request_cover(400); }
        if self.frames == 1
            && !self.smoke
            && self.wide
            && self.s.settings.get_bool(K::RightPanelOpen)
        {
            self.dock = Some(if self.s.settings.get_str(K::RightPanelTab) == "lyrics" {
                Page::Lyrics
            } else {
                Page::Queue
            });
        }
        if !self.wide {
            if let Some(page) = self.dock.take() {
                self.go(page)
            }
        }
        let narrow = size.x < 600.;
        if narrow {
            TopBottomPanel::bottom("mobile-nav")
                .show_separator_line(false)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        let w = ((ui.available_width() - 20.) / 6.).max(40.);
                        for (page, name, label) in [
                            (Page::Wave, "graphic_eq", "Моя волна"),
                            (Page::Likes, "favorite", "Мне нравится"),
                            (Page::Search, "search", "Поиск"),
                            (Page::Queue, "queue_music", "Очередь"),
                            (Page::Lyrics, "lyrics", "Текст песни"),
                            (Page::Settings, "settings", "Настройки"),
                        ] {
                            let active = self.page == page;
                            let response = ui.add_sized(
                                    [w, 43.],
                                    Button::new(symbol(name, 22.).color(if active {
                                        self.p.on
                                    } else {
                                        self.p.ink
                                    }))
                                    .corner_radius(22)
                                    .fill(if active {
                                        self.p.accent
                                    } else {
                                        self.p.panel
                                    }),
                                );
                            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
                            if response.on_hover_text(label).clicked() {
                                self.go(page)
                            }
                        }
                    });
                });
        } else if self.page != Page::Playing {
            let short = if size.x < 880. {
                !self.drawer
            } else {
                self.s.settings.get_bool(K::SidebarCollapsed)
            };
            SidePanel::left("nav")
                .exact_width(if short { 70. } else { 232. })
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().fill(self.p.panel).inner_margin(12))
                .show(ctx, |ui| self.sidebar(ui));
        }
        TopBottomPanel::bottom("transport")
            .show_separator_line(false)
            .frame(Frame::new().fill(self.p.bg).inner_margin(12))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(self.p.high)
                    .corner_radius(PILL_RADIUS)
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        self.transport(ui, &now)
                    });
            });
        if let Some(page) = self.dock {
            SidePanel::right("listen")
                .exact_width((size.x * 0.32).clamp(360., 540.))
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    Frame::new()
                        .fill(self.p.panel)
                        .inner_margin(16)
                        .corner_radius(CARD_RADIUS),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(page == Page::Queue, "Очередь")
                            .clicked()
                        {
                            self.dock = Some(Page::Queue)
                        }
                        if ui.selectable_label(page == Page::Lyrics, "Текст").clicked() {
                            self.dock = Some(Page::Lyrics)
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon(ui, "close", "Закрыть панель") {
                                self.dock = None;
                            }
                            #[cfg(any(windows, target_os = "macos"))]
                            if page == Page::Lyrics && icon(ui, "expand_content", "Развернуть текст песни") {
                                self.dock = None;
                                self.push_page(Page::Lyrics);
                            }
                        });
                    });
                    ui.add_space(16.);
                    if page == Page::Lyrics {
                        self.lyrics(ui, &now, true)
                    } else if now.queue.is_empty() {
                        ui.weak("Включите трек, чтобы увидеть очередь.");
                    } else {
                        let filter = self.catalog.filter.take();
                        self.catalog.filter = self.catalog.queue_filter.take();
                        ui.push_id("queue-pane", |ui| {
                            self.track_list(ui, &now.queue, &now, Page::Queue)
                        });
                        self.catalog.queue_filter = self.catalog.filter.take();
                        self.catalog.filter = filter;
                    }
                });
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(self.p.bg)
                    .corner_radius(28)
                    .inner_margin(if narrow { 12 } else { 22 }),
            )
            .show(ctx, |ui| {
                if self.page == Page::Playing
                    || (self.page != Page::Lyrics
                        && self.s.settings.get_bool(K::AmbientBackground)
                        && (self.art.seed.is_some() || self.page == Page::Wave))
                {
                    let rect = ui.max_rect().expand(if narrow { 12. } else { 22. });
                    self.art
                        .paint_background(ui, rect, self.p, &self.s.settings, &self.motion);
                    mask_corners(ui, rect, 28., self.p.panel);
                }
                if !now.error_text.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &now.error_text);
                }
                match self.page {
                    Page::Wave => self.wave(ui, &now),
                    Page::Settings => self.settings(ui),
                    Page::Feature(tab) => self.experiment_page(ui,&now,tab),
                    Page::Playing => self.playing(ui, &now),
                    Page::Lyrics => self.lyrics(ui, &now, false),
                    _ => self.browser(ui, &now),
                }
            });
        self.product_dialogs(ctx);
    }
}
