use super::*;
#[cfg(windows)]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, PostMessageW, SW_RESTORE, SW_SHOWNOACTIVATE, ShowWindowAsync, WM_CLOSE,
};

#[derive(Clone)]
struct Window {
    #[cfg(windows)]
    handle: isize,
    quitting: Arc<AtomicBool>,
    ctx: Context,
}
impl Window {
    fn show(&self) {
        // The root HWND belongs to this event loop. Never wait for a hidden egui frame.
        #[cfg(windows)]
        unsafe {
            ShowWindowAsync(self.handle as _, SW_RESTORE);
        }
        raise(&self.ctx)
    }
    fn quit(&self) {
        self.quitting.store(true, Ordering::Release);
        #[cfg(target_os = "macos")]
        self.show();
        #[cfg(windows)]
        unsafe {
            let hwnd = self.handle as _;
            if IsWindowVisible(hwnd) == 0 {
                ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
            }
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        self.ctx.send_viewport_cmd(ViewportCommand::Close);
        self.ctx.request_repaint();
    }
}
#[cfg(windows)]
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey},
};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

pub struct Desktop {
    pub tray: Option<TrayIcon>,
    #[cfg(windows)]
    _keys: Option<GlobalHotKeyManager>,
    window: Window,
}
fn tray(test: bool) -> anyhow::Result<TrayIcon> {
    #[cfg(windows)]
    use tray_icon::menu::ContextMenu;
    #[cfg(windows)]
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMenuItemID, WM_COMMAND};
    let menu = Menu::new();
    for (id, label) in [
        ("show", "Открыть Lunavo"),
        ("prev", "Предыдущий"),
        ("play", "Пуск / пауза"),
        ("next", "Следующий"),
        ("quit", "Выйти"),
    ] {
        menu.append(&MenuItem::with_id(id, label, true, None))?;
    }
    #[cfg(windows)]
    let img = image::load_from_memory(include_bytes!("../../../assets/tray.png"))
        .expect("tray icon").into_rgba8();
    #[cfg(target_os = "macos")]
    let img = {
        // tray-icon draws 18 logical points in the macOS menu bar. Use 2x
        // pixels from the existing sharp brand mark on Retina displays.
        let source = image::load_from_memory(include_bytes!("../../../assets/mark.png"))
            .expect("tray icon").into_rgba8();
        image::imageops::resize(&source, 36, 36, image::imageops::FilterType::Lanczos3)
    };
    let (width, height) = img.dimensions();
    let icon = Icon::from_rgba(img.into_raw(), width, height)?;
    #[cfg(windows)]
    let quit = if test {
        unsafe { GetMenuItemID(menu.hpopupmenu() as _, 4) }
    } else {
        0
    };
    let icon = TrayIconBuilder::new()
        .with_tooltip("Lunavo")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?;
    #[cfg(not(windows))]
    let _ = test;
    #[cfg(windows)]
    if test {
        let hwnd = icon.window_handle() as isize;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1400));
            unsafe {
                PostMessageW(hwnd as _, WM_COMMAND, quit as usize, 0);
            }
        });
    }
    Ok(icon)
}
pub fn raise(ctx: &Context) {
    #[cfg(target_os = "macos")]
    {
        if let Some(main) = objc2::MainThreadMarker::new() {
            objc2_app_kit::NSApplication::sharedApplication(main).unhide(None);
        } else {
            // Raising via the single-instance socket runs on a Tokio worker. AppKit
            // must unhide the whole application on its main thread; a hidden window
            // may not redraw to consume a queued viewport command by itself.
            let ctx = ctx.clone();
            dispatch2::DispatchQueue::main().exec_async(move || raise(&ctx));
            return;
        }
    }
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}
impl Desktop {
    pub fn new(
        smoke: bool,
        cc: &eframe::CreationContext<'_>,
        player: ym_player::PlayerHandle,
    ) -> Self {
        #[cfg(windows)]
        let handle = match cc.window_handle().expect("Windows viewport").as_raw() {
            RawWindowHandle::Win32(h) => h.hwnd.get(),
            _ => unreachable!(),
        };
        let window = Window {
            #[cfg(windows)]
            handle,
            ctx: cc.egui_ctx.clone(),
            quitting: Arc::default(),
        };
        let test = cfg!(windows) && smoke && std::env::args().nth(2).as_deref() == Some("tray-exit");
        if smoke && !test {
            return Self {
                tray: None,
                #[cfg(windows)]
                _keys: None,
                window,
            };
        }
        let tray = tray(test).map_err(|e| eprintln!("Трей: {e}")).ok();
        #[cfg(windows)]
        let keys = if test {
            None
        } else {
            GlobalHotKeyManager::new().ok()
        };
        #[cfg(windows)]
        if let Some(manager) = &keys {
            for code in [
                Code::MediaPlayPause,
                Code::MediaTrackPrevious,
                Code::MediaTrackNext,
            ] {
                if let Err(e) = manager.register(HotKey::new(None, code)) {
                    eprintln!("Медиаклавиша {code:?}: {e}")
                }
            }
        }
        let menu = window.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| match event.id.0.as_str() {
            "quit" => {
                #[cfg(windows)]
                if test {
                    eprintln!(
                        "tray quit received, hidden={}",
                        unsafe { IsWindowVisible(menu.handle as _) } == 0
                    );
                }
                menu.quit()
            }
            "show" => menu.show(),
            "play" => player.toggle_play(),
            "prev" => player.previous(),
            "next" => player.next(),
            _ => {}
        }));
        let click = window.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                click.show()
            }
        }));
        Self {
            tray,
            #[cfg(windows)]
            _keys: keys,
            window,
        }
    }
    pub fn quit(&self) {
        self.window.quit()
    }
    fn hides_on_close(&self, s: &Services) -> bool {
        self.tray.is_some() && s.settings.get_bool(K::CloseToTray)
    }
    fn hide(&self, ctx: &Context) {
        #[cfg(target_os = "macos")]
        {
            // Hiding the application preserves its Space and lets the Dock reopen it.
            if let Some(main) = objc2::MainThreadMarker::new() {
                objc2_app_kit::NSApplication::sharedApplication(main).hide(None);
            }
            let _ = ctx;
        }
        #[cfg(windows)]
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }
    pub fn close_button(&self, ctx: &Context, s: &Services) {
        if self.hides_on_close(s) {
            self.hide(ctx)
        } else {
            self.quit()
        }
    }
    pub fn update(&mut self, ctx: &Context, s: &Services) {
        #[cfg(windows)]
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state != HotKeyState::Pressed {
                continue;
            }
            if event.id == HotKey::new(None, Code::MediaPlayPause).id() {
                s.player.toggle_play()
            }
            if event.id == HotKey::new(None, Code::MediaTrackNext).id() {
                s.player.next()
            }
            if event.id == HotKey::new(None, Code::MediaTrackPrevious).id() {
                s.player.previous()
            }
        }
        #[cfg(windows)]
        if ctx.input(|i| i.viewport().close_requested()) {
            // Setup marks only the installed instance. Unlike closing the title
            // bar, an update should take the same save/quit path as tray «Выйти».
            let marked = unsafe {
                !windows_sys::Win32::UI::WindowsAndMessaging::RemovePropW(
                    self.window.handle as _, windows_sys::core::w!("Lunavo.QuitForUpdate"),
                ).is_null()
            };
            if marked {
                self.quit();
                return;
            }
        }
        if !self.window.quitting.load(Ordering::Acquire)
            && self.hides_on_close(s)
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide(ctx);
        }
    }
}
