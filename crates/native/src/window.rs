use super::*;
use std::time::Instant;

const WM_TIMEOUT: Duration = Duration::from_secs(3);

pub(super) const MINI_HEIGHT: f32 = if cfg!(any(windows, target_os = "macos")) {
    192.
} else {
    160.
};

#[derive(Clone, Copy)]
pub(super) struct Origin {
    size: Vec2,
    pos: Option<Pos2>,
    maximized: bool,
    fullscreen: bool,
}

// Native size changes, especially leaving a fullscreen Space, are asynchronous.
// Don't persist intermediate sizes or apply the mini bounds while still maximized.
pub(super) enum Transition {
    Mini {
        deadline: Instant,
        previous_size: Vec2,
    },
    Restore {
        origin: Origin,
        previous_size: Vec2,
        deadline: Instant,
    },
}

impl Origin {
    fn apply(self, ctx: &Context) {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(self.size));
        if let Some(pos) = self.pos {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        }
        if self.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        if self.fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        }
    }
}

impl App {
    fn origin(&self, ctx: &Context) -> Origin {
        Origin {
            size: self.normal_size,
            pos: self.normal_pos,
            maximized: self.maximized,
            fullscreen: ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
        }
    }

    pub(super) fn enter_mini(&mut self, ctx: &Context) {
        if self.page == Page::Mini {
            return;
        }
        let origin = self.origin(ctx);
        self.mini_origin = Some(origin);
        self.go(Page::Mini);
        self.pinned = true;
        if origin.fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        self.window_transition = Some(Transition::Mini {
            deadline: Instant::now() + WM_TIMEOUT,
            previous_size: ctx.screen_rect().size(),
        });
        ctx.request_repaint();
    }

    pub(super) fn advance_window_transition(&mut self, ctx: &Context) {
        let Some(transition) = &self.window_transition else {
            return;
        };
        let (size, fullscreen, maximized) = ctx.input(|i| {
            (
                i.screen_rect().size(),
                i.viewport().fullscreen.unwrap_or(false),
                i.viewport().maximized.unwrap_or(false),
            )
        });
        match *transition {
            Transition::Mini {
                deadline,
                previous_size,
            } => {
                if Instant::now() >= deadline {
                    // Tiling WMs may clamp the requested size; don't fight the user.
                    // If the WM rejected the mode change altogether, keep the full player.
                    self.window_transition = None;
                    if fullscreen || maximized || (size - previous_size).length() < 2. {
                        self.restore(ctx);
                    }
                    return;
                }
                if fullscreen {
                    return;
                }
                if maximized {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                } else {
                    let mini = vec2(450., MINI_HEIGHT);
                    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
                    if (size - mini).length() > 2. {
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(mini));
                    } else {
                        self.window_transition = None;
                    }
                }
            }
            Transition::Restore {
                origin,
                previous_size,
                deadline,
            } => {
                // A tiling WM or a monitor with a different scale/work area may
                // clamp the requested size. Accept the first non-mini layout.
                if Instant::now() >= deadline
                    || (origin.fullscreen && fullscreen)
                    || (!origin.fullscreen
                        && (!origin.maximized || maximized)
                        && size.y >= 380.
                        && (maximized
                            || (size - origin.size).length() < 2.
                            || (size - previous_size).length() >= 2.))
                {
                    self.window_transition = None;
                }
            }
        }
    }

    pub(super) fn restore(&mut self, ctx: &Context) {
        let origin = self.mini_origin.take().unwrap_or_else(|| self.origin(ctx));
        if self.page == Page::Mini {
            self.back();
        }
        self.pinned = false;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        origin.apply(ctx);
        self.window_transition = Some(Transition::Restore {
            origin,
            previous_size: ctx.screen_rect().size(),
            deadline: Instant::now() + WM_TIMEOUT,
        });
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub(super) fn window_chrome(&mut self, ctx: &Context) {
        let (full, max) = ctx.input(|i| {
            (
                i.viewport().fullscreen.unwrap_or(false),
                i.viewport().maximized.unwrap_or(false),
            )
        });
        let mini = self.page == Page::Mini || ctx.screen_rect().height() < 380.;
        let expand = |app: &mut App| {
            if mini {
                app.restore(ctx);
            } else if cfg!(target_os = "macos") || full {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
            }
        };
        TopBottomPanel::top("window-chrome")
            .exact_height(32.)
            .show_separator_line(false)
            .frame(Frame::new().fill(self.p.panel))
            .show(ctx, |ui| {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    let (title, drag) = ui.allocate_exact_size(
                        vec2((ui.available_width() - 3. * 44.).max(0.), 32.),
                        Sense::click_and_drag(),
                    );
                    ui.painter().text(
                        title.left_center() + vec2(12., 0.),
                        Align2::LEFT_CENTER,
                        "Lunavo",
                        FontId::proportional(14.),
                        self.p.ink,
                    );
                    if drag.double_clicked() {
                        expand(self);
                    } else if !full && drag.drag_started_by(PointerButton::Primary) {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if caption_button(ui, Caption::Minimize, "Свернуть") {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                    let (glyph, name) = if mini {
                        (Caption::Expand, "Вернуться из мини-плеера")
                    } else if full || (!cfg!(target_os = "macos") && max) {
                        (Caption::Restore, "Восстановить окно")
                    } else {
                        (
                            Caption::Expand,
                            if cfg!(target_os = "macos") {
                                "На весь экран"
                            } else {
                                "Развернуть"
                            },
                        )
                    };
                    if caption_button(ui, glyph, name) {
                        expand(self);
                    }
                    let hint = if self.desktop.tray.is_some()
                        && self.s.settings.get_bool(K::CloseToTray)
                    {
                        "Скрыть в трей"
                    } else {
                        "Закрыть Lunavo"
                    };
                    if caption_button(ui, Caption::Close, hint) {
                        self.desktop.close_button(ctx, &self.s);
                    }
                });
            });
        #[cfg(windows)]
        if !full && !max {
            // winit's frameless Win32 viewport has no non-client resize border.
            if let Some(pos) = ctx.pointer_hover_pos() {
                if let Some((edge, cursor)) = resize_edge(ctx.screen_rect(), pos) {
                    ctx.set_cursor_icon(cursor);
                    if ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
                        ctx.send_viewport_cmd(ViewportCommand::BeginResize(edge));
                    }
                }
            }
        }
    }
}

#[cfg(any(windows, target_os = "macos", test))]
enum Caption {
    Minimize,
    Expand,
    Restore,
    Close,
}

#[cfg(any(windows, target_os = "macos", test))]
fn caption_button(ui: &mut Ui, glyph: Caption, label: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(44., 32.), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let vis = ui.style().interact(&r);
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, 0, vis.weak_bg_fill);
    }
    let stroke = Stroke::new(1.4_f32, vis.fg_stroke.color);
    let g = Rect::from_center_size(rect.center(), Vec2::splat(11.));
    match glyph {
        Caption::Minimize => {
            ui.painter()
                .line_segment([g.left_center(), g.right_center()], stroke);
        }
        Caption::Expand => {
            ui.painter().rect_stroke(g, 1, stroke, StrokeKind::Inside);
        }
        Caption::Restore => {
            let outer = g.shrink(1.).translate(vec2(1., -1.));
            ui.painter()
                .line_segment([outer.left_top(), outer.right_top()], stroke);
            ui.painter()
                .line_segment([outer.right_top(), outer.right_bottom()], stroke);
            ui.painter().rect_stroke(
                outer.translate(vec2(-2., 2.)),
                1,
                stroke,
                StrokeKind::Inside,
            );
        }
        Caption::Close => {
            ui.painter()
                .line_segment([g.left_top(), g.right_bottom()], stroke);
            ui.painter()
                .line_segment([g.left_bottom(), g.right_top()], stroke);
        }
    }
    r.on_hover_text(label).clicked()
}

#[cfg(any(windows, test))]
fn resize_edge(rect: Rect, pos: Pos2) -> Option<(viewport::ResizeDirection, CursorIcon)> {
    use viewport::ResizeDirection::*;
    if !rect.contains(pos) {
        return None;
    }
    let e = 4.;
    Some(
        match (
            pos.x <= rect.left() + e,
            pos.x >= rect.right() - e,
            pos.y <= rect.top() + e,
            pos.y >= rect.bottom() - e,
        ) {
            (true, _, true, _) => (NorthWest, CursorIcon::ResizeNwSe),
            (_, true, true, _) => (NorthEast, CursorIcon::ResizeNeSw),
            (true, _, _, true) => (SouthWest, CursorIcon::ResizeNeSw),
            (_, true, _, true) => (SouthEast, CursorIcon::ResizeNwSe),
            (true, _, _, _) => (West, CursorIcon::ResizeHorizontal),
            (_, true, _, _) => (East, CursorIcon::ResizeHorizontal),
            (_, _, true, _) => (North, CursorIcon::ResizeVertical),
            (_, _, _, true) => (South, CursorIcon::ResizeVertical),
            _ => return None,
        },
    )
}

#[test]
fn frame_controls_are_separate_from_the_resize_border() {
    use viewport::ResizeDirection::*;
    let r = Rect::from_min_size(Pos2::ZERO, vec2(450., 192.));
    assert_eq!(resize_edge(r, r.right_top()).unwrap().0, NorthEast);
    assert_eq!(resize_edge(r, r.left_bottom()).unwrap().0, SouthWest);
    assert_eq!(resize_edge(r, r.center_bottom()).unwrap().0, South);
    assert_eq!(resize_edge(r, r.center_top()).unwrap().0, North);
    assert!(resize_edge(r, pos2(428., 16.)).is_none());
    let ctx = Context::default();
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (glyph, label) in [
                    (Caption::Minimize, "min"),
                    (Caption::Expand, "max"),
                    (Caption::Restore, "restore"),
                    (Caption::Close, "hide"),
                ] {
                    assert!(!caption_button(ui, glyph, label));
                }
            });
        });
    });
}

#[test]
fn mini_restore_orders_normal_bounds_before_native_modes() {
    let ctx = Context::default();
    let origin = Origin {
        size: vec2(810., 640.),
        pos: Some(pos2(72., 90.)),
        maximized: true,
        fullscreen: true,
    };
    let out = ctx.run(RawInput::default(), |ctx| origin.apply(ctx));
    assert!(
        matches!(out.viewport_output[&ViewportId::ROOT].commands.as_slice(),
        [ViewportCommand::InnerSize(s), ViewportCommand::OuterPosition(p),
         ViewportCommand::Maximized(true), ViewportCommand::Fullscreen(true)]
            if *s == origin.size && Some(*p) == origin.pos)
    );
}

/// Drives real egui frames, the app's navigation and its mpv engine without
/// contacting a music service or requiring a window server. Run with YAMUSIC_AO=null.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires local libmpv and the eframe/x11 feature on Linux"]
fn mini_card_returns_to_its_page_and_original_window() {
    use eframe::App as _;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let _guard = rt.enter();
    let s = Services::start(
        rt.handle(),
        SettingsStore::in_memory(),
        ServicesOptions {
            persist_session: false,
            enable_mpris: false,
            no_report: true,
        },
    )
    .unwrap();
    let ctx = Context::default();
    fonts(&ctx);
    let mut app = App::new(s, true, &eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut frame = eframe::Frame::_new_kittest();
    let pos = pos2(110., 50.);
    let normal = vec2(940., 620.);
    let input = |size| {
        let mut i = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let v = i.viewports.get_mut(&ViewportId::ROOT).unwrap();
        v.outer_rect = Some(Rect::from_min_size(pos, size));
        v.fullscreen = Some(false);
        v.maximized = Some(false);
        i
    };
    let _ = ctx.run(input(normal), |ctx| app.update(ctx, &mut frame));
    app.go(Page::Settings);
    let _ = ctx.run(input(normal), |ctx| app.enter_mini(ctx));
    let _ = ctx.run(input(vec2(450., MINI_HEIGHT)), |ctx| {
        app.update(ctx, &mut frame)
    });
    assert_eq!(app.page, Page::Mini);
    assert!(app.window_transition.is_none());
    let card = vec2(410., 560.);
    let _ = ctx.run(input(card), |ctx| app.update(ctx, &mut frame));
    assert_eq!(app.normal_size, normal);
    let out = ctx.run(input(card), |ctx| app.restore(ctx));
    assert!(
        out.viewport_output[&ViewportId::ROOT]
            .commands
            .contains(&ViewportCommand::InnerSize(normal))
    );
    assert_eq!(app.page, Page::Settings);
    let _ = ctx.run(input(card), |ctx| app.update(ctx, &mut frame)); // late card resize event
    assert_eq!(app.normal_size, normal);
    let _ = ctx.run(input(normal), |ctx| app.update(ctx, &mut frame));
    assert!(app.window_transition.is_none());
    assert_eq!(app.normal_pos, Some(pos));
    assert!(!app.pinned);
}
