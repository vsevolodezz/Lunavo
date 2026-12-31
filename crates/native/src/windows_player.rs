// Shared full-window desktop player. Library, mini-player and side-dock keep their layouts.
use super::*;

struct FocusLayout {
    cover: Rect,
    meta: Rect,
    lyrics: Option<Rect>,
    transport: Rect,
    scale: f32,
}

impl FocusLayout {
    // All values are logical points; egui supplies the actual monitor DPI.
    // Fill normal displays, but keep the stage bounded by height on ultrawide monitors.
    fn stage(bounds: Rect) -> (Rect, f32) {
        let w = bounds.width();
        let h = bounds.height();
        let wide = w >= 670.;
        let scale = if wide { (w / 800.).min(h / 500.).clamp(0.75, 3.) }
                    else { (w / 390.).min(h / 420.).clamp(0.75, 1.15) };
        let width = if wide {
            let usable = if w >= 1000. { w * 0.94 } else { w };
            usable.min((h * 1.96 + 80. * scale).max(870. * scale))
        } else { w };
        let height = h.min(if wide { 620. * scale } else { 540. * scale });
        (Rect::from_center_size(bounds.center(), vec2(width, height)), scale)
    }

    #[cfg(test)]
    fn new(bounds: Rect, lyrics: bool) -> Self {
        let (stage, scale) = Self::stage(bounds);
        Self::within_stage(stage, scale, lyrics)
    }

    fn within_stage(bounds: Rect, mut scale: f32, lyrics: bool) -> Self {
        let w = bounds.width();
        let h = bounds.height();
        let wide = w >= 615.;
        let gap = if wide { 32. * scale } else { 12. * scale };
        let r = |x, y, w: f32, h: f32| Rect::from_min_size(
            bounds.min + vec2(x, y), vec2(w.max(0.), h.max(0.)));
        let side_by_side = wide && !lyrics;
        let cover_side = if side_by_side { (w * 0.40).min(h * 0.86) } else { 0. };
        let control_w = if side_by_side { (w - cover_side - gap).min(640. * scale) } else { w };
        if side_by_side { scale = scale.min(control_w / 380.); }
        let split = control_w < 365. * scale;
        let inline_volume = lyrics && control_w >= 720. * scale;
        let control_h = (if inline_volume { 99. } else if split { 174. } else { 136. }) * scale;
        if side_by_side {
            let meta_h = (112. * scale).min((h - control_h - 12. * scale).max(56.));
            let top = ((h - meta_h - control_h - 12. * scale) * 0.5).max(0.);
            let left = cover_side + gap;
            return Self { cover: r(0., (h - cover_side) / 2., cover_side, cover_side),
                meta: r(left, top, control_w, meta_h), lyrics: None,
                transport: r(left, top + meta_h + 12. * scale, control_w, control_h), scale };
        }
        let transport = r(0., h - control_h, w, control_h);
        let room = h - control_h - gap;
        if lyrics && wide {
            let side = (0.25 * w).min(310. * scale).min((room - 94. * scale).max(40.));
            let top = ((room - side - 94. * scale) * 0.5).max(0.);
            return Self { cover: r(0., top, side, side), meta: r(0., top + side + 8. * scale, side, 86. * scale),
                lyrics: Some(r(side + gap, 0., w - side - gap, room)), transport, scale };
        }
        if lyrics {
            let side = (if room < 230. * scale { 52. } else { 60. }) * scale;
            return Self { cover: r(0., 0., side, side),
                meta: r(side + gap, 0., w - side - gap, side),
                lyrics: Some(r(0., side + 8. * scale, w, room - side - 8. * scale)), transport, scale };
        }
        if room < 285. * scale {
            let side = (w * 0.32).min(room - 4.).min(178. * scale);
            return Self { cover: r(0., (room - side) / 2., side, side),
                meta: r(side + gap, (room - 100. * scale).max(0.) / 2., w - side - gap, room.min(100. * scale)),
                lyrics: None, transport, scale };
        }
        let side = (w * 0.78).min(room - 102. * scale).min(365. * scale);
        let top = ((room - side - 102. * scale) / 2.).max(0.);
        Self { cover: r((w - side) / 2., top, side, side), meta: r(0., top + side + 6. * scale, w, 96. * scale),
            lyrics: None, transport, scale }
    }
}

fn cell(ui: &mut Ui, id: &'static str, rect: Rect) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect)
        .layout(Layout::top_down(Align::Min)));
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    child.spacing_mut().item_spacing = vec2(3., 2.);
    child.spacing_mut().button_padding = vec2(4., 3.);
    child.spacing_mut().interact_size = vec2(30., 30.);
    child
}

impl App {
    fn focus_meta(&mut self, ui: &mut Ui, now: &PlayerSnapshot, scale: f32) {
        let Some(t) = &now.track else { return };
        let h = ui.available_height() / scale;
        let title_size = (if h >= 105. { 38. } else if h >= 74. { 26. } else { 19. }) * scale;
        let artist_size = (if h >= 105. { 24. } else if h >= 74. { 18. } else { 15. }) * scale;
        let ink = readable(self.p.ink, self.p.bg);
        let muted = readable(self.p.muted, self.p.bg);
        ui.spacing_mut().item_spacing.y = 3. * scale;
        ui.add(Label::new(RichText::new(&t.title).font(dock_font(title_size, true)).color(ink)).truncate())
            .on_hover_text(&t.title);
        let text = RichText::new(&t.artists).font(dock_font(artist_size, false)).color(muted);
        if t.artist_refs.len() > 1 {
            menu::menu_custom_button(ui, Button::new(text).frame(false).truncate(), |ui| {
                for a in &t.artist_refs {
                    if ui.button(&a.name).clicked() { self.artist(a.id.clone()); ui.close_menu(); }
                }
            }).response.on_hover_text(&t.artists);
        } else if let Some(a) = t.artist_refs.first() {
            if ui.add(Label::new(text).truncate().sense(Sense::click())).on_hover_text(&t.artists).clicked() {
                self.artist(a.id.clone());
            }
        } else { ui.add(Label::new(text).truncate()).on_hover_text(&t.artists); }
        if h >= 74. {
            ui.add_space(3. * scale);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5. * scale;
                if now.codec == "S3" && !now.buffering && now.error_text.is_empty() {
                    let fill = self.p.bg.lerp_to_gamma(self.p.accent, 0.16);
                    Frame::new().fill(fill).corner_radius((12. * scale) as u8).inner_margin(Margin::symmetric((9. * scale) as i8, (3. * scale) as i8))
                        .show(ui, |ui| { ui.label(RichText::new("Заменено").font(dock_font(12. * scale, false)).color(readable(self.p.accent, fill))); })
                        .response.on_hover_text(REPLACEMENT_TOOLTIP);
                } else if !now.codec.is_empty() && now.codec != "S3" {
                    ui.label(RichText::new(&now.codec).size(12. * scale).color(muted));
                    if !t.album.is_empty() && !t.album_id.is_empty() {
                        ui.label(RichText::new("·").size(13. * scale).color(muted));
                    }
                }
                if !t.album.is_empty() && !t.album_id.is_empty() {
                    if ui.add(Label::new(RichText::new(&t.album).size(13. * scale).color(muted)).truncate()
                        .sense(Sense::click())).on_hover_text("Открыть альбом").clicked() {
                        self.album(t.album_id.clone());
                    }
                }
            });
        }
    }

    fn focus_actions(&mut self, ui: &mut Ui, now: &PlayerSnapshot, scale: f32) {
        if let Some(t) = &now.track {
            let liked = self.smoke || self.s.library.is_liked(&t.track_id);
            let title = if liked { "Убрать из любимых" } else { "Добавить в любимые" };
            let heart = ui.add_sized(Vec2::splat(32. * scale), Button::new(heart(liked, 21. * scale)
                .color(if liked { self.p.accent } else { self.p.ink })).frame(false));
            heart.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, title));
            if heart.on_hover_text(title).clicked() { self.s.library.toggle_like(t.clone()); }
            if icon_scaled(ui, "thumb_down", "Не нравится и пропустить", scale) {
                self.s.library.dislike(t.clone());
                self.s.player.next();
            }
        }
        ui.add_space(3. * scale);
        ui.separator();
        ui.add_space(3. * scale);
        let selected = self.page == Page::Lyrics;
        let lyrics = ui.add_sized(Vec2::splat(32. * scale), Button::new(symbol("lyrics", 21. * scale)
            .color(if selected { self.p.on } else { self.p.ink }))
            .frame(selected).fill(if selected { self.p.accent } else { Color32::TRANSPARENT }).corner_radius((12. * scale) as u8));
        lyrics.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, "Текст песни"));
        if lyrics.on_hover_text(LYRICS_SHORTCUT_HINT).clicked() {
            if self.page == Page::Lyrics {
                if self.history.last().is_some_and(|(p, _, _)| *p == Page::Playing) { self.back() }
                else { self.push_page(Page::Playing) }
            } else { self.push_page(Page::Lyrics) }
        }
        if icon_scaled(ui, "queue_music", "Открыть очередь воспроизведения", scale) {
            self.dock = None;
            self.push_page(Page::Queue)
        }
    }

    fn focus_transport(&mut self, ui: &mut Ui, now: &PlayerSnapshot, scale: f32, lyrics: bool) {
        let w = ui.available_width();
        let split = w < 365. * scale;
        let inline_volume = lyrics && w >= 720. * scale;
        ui.spacing_mut().item_spacing.y = 3. * scale;
        self.seek_bar_scaled(ui, now, scale, |painter, p, r, fraction, phase| {
            let r = r.shrink2(vec2(5. * scale, 0.));
            if r.width() <= 0. { return; }
            let at = |t: f32| pos2(r.left() + t * r.width(), r.center().y
                + 3.5 * scale * (t * r.width() * 0.043 / scale - phase * 0.23).sin());
            let segment = |a: f32, b: f32, color| {
                if b <= a { return; }
                let steps = ((b - a) * r.width() / 4.).ceil().max(1.) as usize;
                let path = (0..=steps).map(|i| at(a + (b-a)*i as f32/steps as f32)).collect();
                painter.add(Shape::line(path, Stroke::new(1.9 * scale, color)));
            };
            let played = if now.codec == "S3" && !now.buffering && now.error_text.is_empty() {
                readable(p.third, p.bg)
            } else { p.accent };
            segment(0., fraction, played);
            segment(fraction, 1., p.muted.gamma_multiply(0.40));
            painter.circle_filled(at(fraction), 5.2 * scale, p.accent);
        });
        let muted = readable(self.p.muted, self.p.bg);
        let (times, _) = ui.allocate_exact_size(vec2(w, 16. * scale), Sense::hover());
        ui.painter().text(times.left_center(), Align2::LEFT_CENTER, clock(now.position_ms), dock_font(13. * scale, false), muted);
        ui.painter().text(times.right_center(), Align2::RIGHT_CENTER, clock(now.duration_ms), dock_font(13. * scale, false), muted);
        ui.add_space(5. * scale);
        ui.allocate_ui_with_layout(vec2(w, 52. * scale), Layout::left_to_right(Align::Center), |ui| {
            let reserve = if inline_volume { (220. + VOLUME_FIXED_WIDTH + 12.) * scale } else { 0. };
            let extra = (w - reserve - 365. * scale).max(0.);
            ui.spacing_mut().item_spacing.x = 3. * scale + (extra / 16.).min(8. * scale);
            self.controls_scaled(ui, now, true, scale);
            if !split {
                ui.add_space(3. * scale);
                ui.separator();
                ui.add_space(3. * scale);
                self.focus_actions(ui, now, scale);
            }
            if inline_volume {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.volume_scaled(ui, now, 220. * scale, scale, true));
            }
        });
        if split {
            ui.horizontal(|ui| self.focus_actions(ui, now, scale));
        }
        if !inline_volume {
            ui.add_space(3. * scale);
            ui.horizontal(|ui| self.volume_scaled(ui, now, (w - VOLUME_FIXED_WIDTH * scale).min(290. * scale), scale, true));
        }
    }

    pub(crate) fn focus_player(&mut self, ctx: &Context, now: &PlayerSnapshot, reveal: f32) {
        let margin = if ctx.screen_rect().width() < 660. { 14 } else { 24 };
        let lyrics = self.page == Page::Lyrics;
        CentralPanel::default().frame(Frame::new().fill(self.p.bg).inner_margin(margin))
            .show(ctx, |ui| {
                let bg = ui.max_rect().expand(margin as f32);
                if self.s.settings.get_bool(K::AmbientBackground) {
                    self.art.paint_background(ui, bg, self.p, &self.s.settings, &self.motion);
                    ui.painter().rect_filled(bg, 0, self.p.bg.gamma_multiply(0.78));
                }
                ui.set_opacity(0.45 + 0.55 * reveal);
                let (stage, scale) = FocusLayout::stage(ui.available_rect_before_wrap());
                let header_w = stage.width();
                let header_scale = scale.clamp(1., 1.55);
                ui.add_space((stage.top() - ui.available_rect_before_wrap().top()).max(0.));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    ui.add_space((ui.available_width() - header_w).max(0.) / 2.);
                    ui.allocate_ui_with_layout(vec2(header_w, 36. * header_scale), Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    if icon_scaled(ui, "keyboard_arrow_down", "Назад", header_scale) { self.back(); }
                    ui.label(RichText::new(if lyrics { "Текст песни" } else { "Сейчас играет" })
                        .font(dock_font(15. * header_scale, true)).color(readable(self.p.muted, self.p.bg)));
                    if now.buffering { ui.spinner(); }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(t) = &now.track {
                            menu::menu_custom_button(ui, Button::new(symbol("more_horiz", 21. * header_scale))
                                .min_size(Vec2::splat(32. * header_scale)).frame(false), |ui| self.context(ui, t))
                                .response.on_hover_text("Действия с треком");
                        }
                        if icon_scaled(ui, "collapse_content", "Перейти в мини-плеер", header_scale) { self.enter_mini(ctx); }
                    });
                    });
                });
                if !now.error_text.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(ui.visuals().error_fg_color, &now.error_text);
                        if ui.button("Повторить воспроизведение").clicked() { self.s.player.play(); }
                    });
                }
                if now.track.is_none() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.32);
                        ui.heading(if lyrics { "Включите трек, чтобы увидеть текст" } else { "Выберите трек" });
                        if ui.button("Запустить мою волну").clicked() { self.start_wave(); }
                    });
                    return;
                }
                let mut bounds = ui.available_rect_before_wrap();
                bounds.min.y += 6. + 6. * (1. - reveal);
                bounds.max.y = bounds.max.y.min(stage.bottom());
                bounds.min.x = stage.left();
                bounds.max.x = stage.right();
                if bounds.height() < 150. { return; }
                let layout = FocusLayout::within_stage(bounds, scale, lyrics);
                self.request_cover(cover_target(layout.cover.width(), ctx.pixels_per_point(), ui.input(|i| i.max_texture_side)));
                let mut cover = cell(ui, "focus-art", layout.cover);
                cover.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    let cover = if lyrics { self.art.draw_rounded(ui, &now.cover_file, layout.cover.width(), self.p, focus_cover_radius(layout.cover.width())) }
                        else { self.playing_cover_style(ui, now, layout.cover.width(), true) };
                    if let Some(t) = &now.track {
                        cover.context_menu(|ui| self.context(ui, t));
                    }
                });
                self.focus_meta(&mut cell(ui, "focus-meta", layout.meta), now, layout.scale);
                if let Some(rect) = layout.lyrics {
                    if layout.cover.right() < rect.left() {
                        let x = (layout.cover.right() + rect.left()) * 0.5;
                        ui.painter().line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())],
                            Stroke::new(1_f32, self.p.muted.gamma_multiply(0.24)));
                    }
                    self.lyrics_content(&mut cell(ui, "focus-lyrics", rect), now, false, true, layout.scale);
                }
                self.focus_transport(&mut cell(ui, "focus-transport", layout.transport), now, layout.scale, lyrics);
            });
    }
}

#[test]
fn full_player_regions_keep_art_text_and_transport_separate() {
    for w in [337., 370., 440., 560., 615., 669., 670., 810., 1280., 1536., 1920., 2560., 2750., 3840.] {
        for h in [250., 320., 468., 665., 940., 1080., 1440., 2160.] {
            for lyrics in [false, true] {
                let bounds = Rect::from_min_size(pos2(17., 43.), vec2(w, h));
                let l = FocusLayout::new(bounds, lyrics);
                let mut areas = vec![l.cover, l.meta, l.transport];
                areas.extend(l.lyrics);
                assert_eq!(l.cover.width().round(), l.cover.height().round());
                for (i, a) in areas.iter().enumerate() {
                    assert!(bounds.expand(0.1).contains_rect(*a) && a.is_positive(), "{w}×{h}: {a:?}");
                    for b in &areas[i+1..] {
                        let cross = a.intersect(*b);
                        assert!(cross.width() < 0.1 || cross.height() < 0.1, "{w}×{h}: {a:?} vs {b:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn desktop_focus_scales_from_hd_to_4k_without_stretching_controls() {
    for dpi in [1., 1.25, 1.5, 2.] {
        for (w, h) in [(1920., 1080.), (2560., 1440.), (3840., 2160.)] {
            let bounds = Rect::from_min_size(Pos2::ZERO, vec2(w / dpi - 48., h / dpi - 104.));
            let (stage, _) = FocusLayout::stage(bounds);
            assert!(stage.width() * dpi >= 0.86 * w && stage.width() * dpi <= 0.95 * w + 0.1);
            let l = FocusLayout::new(bounds, false);
            assert!(l.scale >= 0.8 && l.scale <= 3.);
            assert!(l.cover.width() <= bounds.height() * 0.86 + 0.1 && bounds.contains_rect(l.cover));
            assert!(l.transport.width() <= 640. * l.scale + 0.1);
            assert!(l.transport.width() >= 365. * l.scale);
            assert!(l.transport.height() >= 136. * l.scale - 0.1);
            assert!(focus_cover_radius(l.cover.width()) <= 42);
            assert!((l.cover.center().y - (l.meta.union(l.transport)).center().y).abs() <= 1.);
        }
    }
}


#[test]
fn ultrawide_focus_caps_stage_by_height_and_keeps_side_margins_symmetric() {
    for dpi in [1., 1.25, 1.5, 2.] {
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(5120. / dpi - 48., 1440. / dpi - 104.));
        let (stage, scale) = FocusLayout::stage(bounds);
        assert!(stage.width() < bounds.width() * 0.75);
        assert!(stage.width() <= bounds.height() * 1.96 + 80. * scale + 0.1);
        assert!((stage.left() - bounds.left() - (bounds.right() - stage.right())).abs() < 0.1);
    }
}

#[test]
fn retina_focus_reserves_physical_art_and_keeps_actions_in_view() {
    // Laptop, desktop 5K, 6K and a small Retina window; egui geometry is in points.
    for (width_px, height_px) in [(3024., 1964.), (3456., 2234.), (5120., 2880.), (6016., 3384.), (960., 1040.)] {
        let dpi = 2.;
        let inner = Rect::from_min_size(pos2(24., 56.), vec2(width_px / dpi - 48., height_px / dpi - 88.));
        let (stage, scale) = FocusLayout::stage(inner);
        let mut body = stage;
        body.min.y += 36. * scale.clamp(1., 1.55) + 12.;
        for lyrics in [false, true] {
            let layout = FocusLayout::within_stage(body, scale, lyrics);
            let mut cells = vec![layout.cover, layout.meta, layout.transport];
            cells.extend(layout.lyrics);
            for (i, a) in cells.iter().enumerate() {
                assert!(a.is_positive() && body.expand(0.1).contains_rect(*a));
                assert!(cells[..i].iter().all(|b| !a.intersect(*b).is_positive()));
            }
            assert!((layout.cover.width() - layout.cover.height()).abs() < 0.01);
            let target = cover_target(layout.cover.width(), dpi, 4096);
            assert!(target as f32 >= layout.cover.width() * dpi);
            assert!(cover_target(layout.cover.width(), dpi, 1024) <= 1024);
        }
    }
}
