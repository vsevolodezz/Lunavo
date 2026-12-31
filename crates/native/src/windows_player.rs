// Full-window Windows player preview. Library, mini-player and side-dock keep their layouts.
use super::*;

struct FocusLayout {
    cover: Rect,
    meta: Rect,
    lyrics: Option<Rect>,
    transport: Rect,
}

impl FocusLayout {
    fn new(bounds: Rect, lyrics: bool) -> Self {
        let w = bounds.width().min(1380.);
        let h = bounds.height();
        let bounds = Rect::from_center_size(bounds.center(), vec2(w, h));
        let wide = w >= 670.;
        let gap = if wide { (w * 0.035).clamp(22., 48.) } else { 12. };
        let r = |x, y, w: f32, h: f32| Rect::from_min_size(
            bounds.min + vec2(x, y), vec2(w.max(0.), h.max(0.)));
        let side_by_side = wide && !lyrics;
        let cover_side = if side_by_side { (w * 0.43).min(h - 12.).min(520.) } else { 0. };
        let control_w = if side_by_side { w - cover_side - gap } else { w };
        // At narrower widths the volume row sits below transport instead of crowding it.
        let control_h = if control_w < 330. { 168. } else if control_w < 586. { 128. } else { 96. };
        if side_by_side {
            let meta_h = 130_f32.min((h - control_h - 12.).max(60.));
            let top = ((h - meta_h - control_h - 12.) * 0.5).max(0.);
            let left = cover_side + gap;
            return Self { cover: r(0., (h - cover_side) / 2., cover_side, cover_side),
                meta: r(left, top, control_w, meta_h), lyrics: None,
                transport: r(left, top + meta_h + 12., control_w, control_h) };
        }
        let transport = r(0., h - control_h, w, control_h);
        let room = h - control_h - gap;
        if lyrics && wide {
            let side = (0.25 * w).min(295.).min((room - 94.).max(40.));
            let top = ((room - side - 94.) * 0.5).max(0.);
            return Self { cover: r(0., top, side, side), meta: r(0., top + side + 5., side, 89.),
                lyrics: Some(r(side + gap, 0., w - side - gap, room)), transport };
        }
        if lyrics {
            let side = if room < 230. { 52. } else { 60. };
            return Self { cover: r(0., 0., side, side),
                meta: r(side + gap, 0., w - side - gap, side),
                lyrics: Some(r(0., side + 8., w, room - side - 8.)), transport };
        }
        if room < 300. {
            let side = (w * 0.31).min(room - 4.).min(178.);
            return Self { cover: r(0., (room - side) / 2., side, side),
                meta: r(side + gap, (room - 100.).max(0.) / 2., w - side - gap, room.min(100.)),
                lyrics: None, transport };
        }
        let side = (w * 0.78).min(room - 102.).min(420.);
        let top = ((room - side - 102.) / 2.).max(0.);
        Self { cover: r((w - side) / 2., top, side, side), meta: r(0., top + side + 6., w, 96.),
            lyrics: None, transport }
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
    fn focus_meta(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        let Some(t) = &now.track else { return };
        let h = ui.available_height();
        let title_size = if h >= 110. { 38. } else if h >= 74. { 27. } else { 19. };
        let artist_size = if h >= 110. { 24. } else if h >= 74. { 18. } else { 15. };
        let ink = readable(self.p.ink, self.p.bg);
        let muted = readable(self.p.muted, self.p.bg);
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
            ui.add_space(2.);
            ui.horizontal(|ui| {
                if now.codec == "S3" && !now.buffering && now.error_text.is_empty() {
                    let fill = self.p.bg.lerp_to_gamma(self.p.accent, 0.16);
                    Frame::new().fill(fill).corner_radius(8).inner_margin(Margin::symmetric(8, 2))
                        .show(ui, |ui| { ui.label(RichText::new("Заменено").size(12.).color(readable(self.p.accent, fill))); })
                        .response.on_hover_text(REPLACEMENT_TOOLTIP);
                } else if !now.codec.is_empty() && now.codec != "S3" {
                    ui.weak(&now.codec);
                }
                if !t.album.is_empty() && !t.album_id.is_empty() {
                    if ui.add(Label::new(RichText::new(&t.album).size(13.).color(muted)).truncate()
                        .sense(Sense::click())).on_hover_text("Открыть альбом").clicked() {
                        self.album(t.album_id.clone());
                    }
                }
            });
        }
    }

    fn focus_actions(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        if let Some(t) = &now.track {
            let liked = self.smoke || self.s.library.is_liked(&t.track_id);
            let title = if liked { "Убрать из любимых" } else { "Добавить в любимые" };
            let heart = ui.add_sized([32.,32.], Button::new(heart(liked, 21.)
                .color(if liked { self.p.accent } else { self.p.ink })).frame(false));
            heart.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, title));
            if heart.on_hover_text(title).clicked() { self.s.library.toggle_like(t.clone()); }
            if icon(ui, "thumb_down", "Не нравится и пропустить") {
                self.s.library.dislike(t.clone());
                self.s.player.next();
            }
        }
        let selected = self.page == Page::Lyrics;
        let lyrics = ui.add_sized([32.,32.], Button::new(symbol("lyrics", 21.)
            .color(if selected { self.p.on } else { self.p.ink }))
            .frame(selected).fill(if selected { self.p.accent } else { Color32::TRANSPARENT }).corner_radius(16));
        lyrics.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, "Текст песни"));
        if lyrics.on_hover_text("Текст песни · Ctrl+L").clicked() {
            if self.page == Page::Lyrics {
                if self.history.last().is_some_and(|(p, _, _)| *p == Page::Playing) { self.back() }
                else { self.push_page(Page::Playing) }
            } else { self.push_page(Page::Lyrics) }
        }
        if icon(ui, "queue_music", "Открыть очередь воспроизведения") {
            self.dock = None;
            self.push_page(Page::Queue)
        }
    }

    fn focus_transport(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        let w = ui.available_width();
        self.seek_bar(ui, now, |painter, p, r, fraction, phase| {
            let r = r.shrink2(vec2(5., 0.));
            if r.width() <= 0. { return; }
            let at = |t: f32| pos2(r.left() + t * r.width(), r.center().y
                + 2.4 * (t * r.width() * 0.055 - phase * 0.23).sin());
            let segment = |a: f32, b: f32, color| {
                if b <= a { return; }
                let steps = ((b - a) * r.width() / 4.).ceil().max(1.) as usize;
                let path = (0..=steps).map(|i| at(a + (b-a)*i as f32/steps as f32)).collect();
                painter.add(Shape::line(path, Stroke::new(1.8_f32, color)));
            };
            segment(0., fraction, p.accent);
            segment(fraction, 1., p.muted.gamma_multiply(0.55));
            painter.circle_filled(at(fraction), 4.5, p.accent);
        });
        let muted = readable(self.p.muted, self.p.bg);
        let (times, _) = ui.allocate_exact_size(vec2(w, 16.), Sense::hover());
        ui.painter().text(times.left_center(), Align2::LEFT_CENTER, clock(now.position_ms), dock_font(12., false), muted);
        ui.painter().text(times.right_center(), Align2::RIGHT_CENTER, clock(now.duration_ms), dock_font(12., false), muted);
        ui.add_space(2.);
        // Reserve the large play button's height before placing shuffle/previous.
        ui.allocate_ui_with_layout(vec2(w, 46.), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            self.controls(ui, now, true);
            if w >= 330. {
                ui.add_space(6.);
                self.focus_actions(ui, now);
            }
            if w >= 586. {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.volume(ui, now, 132.));
            }
        });
        if w < 330. {
            ui.horizontal(|ui| self.focus_actions(ui, now));
        }
        if w < 586. {
            ui.horizontal(|ui| self.volume(ui, now, (w - VOLUME_FIXED_WIDTH).min(200.)));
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
                    ui.painter().rect_filled(bg, 0, self.p.bg.gamma_multiply(0.58));
                }
                ui.set_opacity(0.45 + 0.55 * reveal);
                ui.horizontal(|ui| {
                    if icon(ui, "keyboard_arrow_down", "Назад") { self.back(); }
                    ui.label(RichText::new(if lyrics { "Текст песни" } else { "Сейчас играет" })
                        .font(dock_font(15., true)).color(readable(self.p.muted, self.p.bg)));
                    if now.buffering { ui.spinner(); }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(t) = &now.track {
                            menu::menu_custom_button(ui, Button::new(symbol("more_horiz", 21.))
                                .min_size(vec2(32.,32.)).frame(false), |ui| self.context(ui, t))
                                .response.on_hover_text("Действия с треком");
                        }
                        if icon(ui, "collapse_content", "Перейти в мини-плеер") { self.enter_mini(ctx); }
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
                if bounds.height() < 150. { return; }
                let layout = FocusLayout::new(bounds, lyrics);
                self.request_cover(cover_target(layout.cover.width(), ctx.pixels_per_point(), ui.input(|i| i.max_texture_side)));
                let mut cover = cell(ui, "focus-art", layout.cover);
                cover.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    let cover = if lyrics { self.art.draw(ui, &now.cover_file, layout.cover.width(), self.p) }
                        else { self.playing_cover(ui, now, layout.cover.width()) };
                    if let Some(t) = &now.track {
                        cover.context_menu(|ui| self.context(ui, t));
                    }
                });
                self.focus_meta(&mut cell(ui, "focus-meta", layout.meta), now);
                if let Some(rect) = layout.lyrics {
                    self.lyrics_content(&mut cell(ui, "focus-lyrics", rect), now, false, true);
                }
                self.focus_transport(&mut cell(ui, "focus-transport", layout.transport), now);
            });
    }
}

#[test]
fn full_player_regions_keep_art_text_and_transport_separate() {
    for w in [337., 370., 440., 560., 669., 670., 810., 1280., 2750.] {
        for h in [250., 320., 468., 665., 940.] {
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
