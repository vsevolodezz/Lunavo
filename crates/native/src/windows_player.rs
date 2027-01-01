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

// Reserve measured, logical metadata rows. The title/artist label and the
// optional source/album row do not inherit menu or button minimum heights.
struct FocusMetaRows {
    title: Rect,
    artist: Rect,
    detail: Option<Rect>,
    title_font: FontId,
    artist_font: FontId,
    badge_font: FontId,
    album_font: FontId,
    scale: f32,
}

impl FocusMetaRows {
    fn new(ui: &Ui, bounds: Rect, scale: f32, detail: bool) -> Self {
        let h = bounds.height() / scale;
        let title_size = if h >= 105. { 38. } else if h >= 74. { 26. } else { 19. };
        let artist_size = if h >= 105. { 24. } else if h >= 74. { 18. } else { 15. };
        let detail = detail && h >= 74.;
        let mut s = scale;
        let measure = |font: &FontId| ui.painter().layout_no_wrap("AgЙ".into(), font.clone(), Color32::WHITE).size().y;
        // Real font metrics differ on Windows, macOS and high-DPI displays.
        // Leave one logical point for pixel rounding, including the pill's inset.
        loop {
            let title_font = dock_font(title_size * s, true);
            let artist_font = dock_font(artist_size * s, false);
            let badge_font = dock_font(12. * s, false);
            let album_font = dock_font(13. * s, false);
            let title_h = measure(&title_font);
            let artist_h = measure(&artist_font);
            let detail_h = (measure(&badge_font) + 6. * s).max(measure(&album_font));
            let gap = 3. * s;
            let height = title_h + gap + artist_h + if detail { gap + detail_h } else { 0. };
            if height <= bounds.height() - 0.5 || s <= 0.20 {
                let row = |top, height| Rect::from_min_size(pos2(bounds.left(), top), vec2(bounds.width(), height));
                let title = row(bounds.top(), title_h);
                let artist = row(title.bottom() + gap, artist_h);
                let detail = detail.then(|| row(artist.bottom() + gap, detail_h));
                return Self {title, artist, detail, title_font, artist_font, badge_font, album_font, scale: s};
            }
            s *= ((bounds.height()-0.5).max(0.5) / height).clamp(0.4,0.98);
        }
    }
}

enum FocusMetaAction { Artist(String), Album(String) }

// Paint exactly one single-line galley and one hit target. Label::truncate
// already installs an implicit tooltip, so using both it and on_hover_text
// was the source of the owner's duplicate stacked title tooltip.
fn meta_line(ui: &Ui, id: Id, rect: Rect, text: &str, font: FontId, ink: Color32, sense: Sense) -> (Response, bool) {
    let mut job = text::LayoutJob::simple(text.to_owned(), font, ink, rect.width().max(0.));
    job.break_on_newline = false;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    let hit = Rect::from_min_size(rect.min, vec2((galley.size().x + 2.).min(rect.width()), rect.height()));
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).galley(pos2(rect.left(), rect.center().y-galley.size().y/2.), galley, ink);
    let response = ui.interact(hit, id, sense);
    response.widget_info(|| WidgetInfo::labeled(if sense.interactive() { WidgetType::Button } else { WidgetType::Label }, true, text));
    (response, elided)
}

fn meta_tooltip(ui: &Ui, response: &Response, bounds: Rect, hint: &str) {
    if !response.hovered() || hint.is_empty() { return; }
    let screen = response.ctx.screen_rect();
    let width = ui.spacing().tooltip_width.min((screen.width()-24.).max(60.));
    let needed = ui.painter().layout(hint.to_owned(), TextStyle::Body.resolve(ui.style()), Color32::WHITE, width).size().y
        + Frame::popup(ui.style()).total_margin().sum().y + 10.;
    // Keep the actual hit rect and hover flags. Anchor the one tooltip
    // above the entire metadata block where it fits, otherwise below it.
    // The existing egui screen constraint supplies side placement.
    let mut anchor = response.clone();
    anchor.rect = bounds;
    if bounds.top()-screen.top() >= needed {
        anchor.rect.max.y = screen.bottom();
    }
    anchor.on_hover_ui(|ui| {ui.set_max_width(width);ui.label(hint);});
}

fn focus_artist_popup(ui: &mut Ui, response: &Response, bounds: Rect, track: &TrackItem, qa: bool) -> Option<String> {
    let popup_id = response.id.with("focus-artists");
    if response.clicked() {
        ui.memory_mut(|mem| mem.toggle_popup(popup_id));
    }
    if !ui.memory(|mem| mem.is_popup_open(popup_id)) { return None; }

    let screen = ui.ctx().screen_rect();
    let font = dock_font(15.5, false);
    let widest = track.artist_refs.iter().map(|a| ui.painter().layout_no_wrap(a.name.clone(), font.clone(), Color32::WHITE).size().x).fold(0., f32::max);
    let width = (widest + 44.).clamp(184., 320.).min((screen.width()-12.).max(60.));
    let row_height = 36.;
    let spacing = 5.;
    let body = track.artist_refs.len().min(7) as f32 * (row_height + spacing);
    let above = bounds.top() - screen.top() - 8.;
    let below = screen.bottom() - bounds.bottom() - 8.;
    let place_above = above >= body+24. || above > below;
    let available = (if place_above { above } else { below }).max(48.);
    let x = response.rect.left().clamp(screen.left()+5., (screen.right()-width-5.).max(screen.left()+5.));
    let y = if place_above { bounds.top()-6. } else { bounds.bottom()+6. };
    // Use egui's existing popup and dismissal logic, with an anchor located
    // outside the title/artist/replacement/album block.
    let mut anchor = response.clone();
    anchor.rect = Rect::from_min_size(pos2(x,y), vec2(width,0.));
    ui.scope(|ui| {
        ui.spacing_mut().menu_margin=Margin::same(10);
        ui.visuals_mut().menu_corner_radius=CornerRadius::same(14);
        popup::popup_above_or_below_widget(ui, popup_id, &anchor,
            if place_above {AboveOrBelow::Above} else {AboveOrBelow::Below},
            popup::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                ui.spacing_mut().item_spacing=vec2(4.,spacing);
                ui.spacing_mut().button_padding=vec2(10.,6.);
                ui.set_max_width((width-20.).max(40.));
                let mut selected=None;
                ScrollArea::vertical().id_salt("focus-artist-items")
                    .max_height((available-24.).min(body).max(36.)).auto_shrink([false,true]).show(ui,|ui|{
                        for (i,artist) in track.artist_refs.iter().enumerate() {
                            let btn=Button::new(RichText::new(&artist.name).font(font.clone()))
                                .truncate().corner_radius(10).min_size(vec2(ui.available_width(),row_height));
                            let row=ui.add(btn);
                            if qa {ui.ctx().data_mut(|d|d.insert_temp(Id::new(("focus-meta-artist-item",i)),row.rect));}
                            if row.clicked() { selected=Some(artist.id.clone()); }
                        }
                    });
                if selected.is_some() {ui.memory_mut(|mem|mem.close_popup());}
                selected
            }).flatten()
    }).inner
}

fn render_focus_meta(ui: &mut Ui, now: &PlayerSnapshot, p: Palette, scale: f32, qa: bool) -> Option<FocusMetaAction> {
    let t = now.track.as_ref()?;
    let bounds=ui.available_rect_before_wrap().intersect(ui.clip_rect());
    if !bounds.is_positive() {return None;}
    let replaced=now.codec=="S3"&&!now.buffering&&now.error_text.is_empty();
    let codec=(!now.codec.is_empty()&&now.codec!="S3").then_some(now.codec.as_str());
    let album=(!t.album.is_empty()&&!t.album_id.is_empty()).then_some(t.album.as_str());
    let rows=FocusMetaRows::new(ui,bounds,scale,replaced||codec.is_some()||album.is_some());
    let id=ui.id().with("focus-metadata");
    let ink=readable(p.ink,p.bg);
    let muted=readable(p.muted,p.bg);
    let (title, title_elided)=meta_line(ui,id.with("title"),rows.title,&t.title,rows.title_font.clone(),ink,Sense::hover());
    let artist_sense=if t.artist_refs.is_empty(){Sense::hover()}else{Sense::click()};
    let (artist, artist_elided)=meta_line(ui,id.with("artists"),rows.artist,&t.artists,rows.artist_font.clone(),muted,artist_sense);
    if qa {
        ui.ctx().data_mut(|d| {
            d.insert_temp(Id::new("focus-meta-title-anchor"),title.rect.center());
            d.insert_temp(Id::new("focus-meta-artist-anchor"),artist.rect.center());
        });
    }
    let popup_open=ui.memory(|mem|mem.is_popup_open(artist.id.with("focus-artists")));
    if !popup_open && title_elided {meta_tooltip(ui,&title,bounds,&t.title);}
    if !popup_open && artist_elided {meta_tooltip(ui,&artist,bounds,&t.artists);}

    // Paint the pill inside a measured third row, without a nested Frame or
    // horizontal layout that can allocate an extra min-height underneath it.
    if let Some(detail)=rows.detail {
        let s=rows.scale;
        let mut x=detail.left();
        if replaced {
            let fill=p.bg.lerp_to_gamma(p.accent,0.16);
            let text=ui.painter().layout_no_wrap("Заменено".into(),rows.badge_font.clone(),readable(p.accent,fill));
            let size=vec2((text.size().x+18.*s).min(detail.width()),(text.size().y+6.*s).min(detail.height()));
            let badge=Rect::from_center_size(pos2(x+size.x/2.,detail.center().y),size);
            ui.painter().with_clip_rect(detail.intersect(ui.clip_rect())).rect_filled(badge,(badge.height()/2.).round() as u8,fill);
            let label=ui.painter().with_clip_rect(badge.intersect(ui.clip_rect()));
            label.galley(badge.center()-text.size()/2.,text,readable(p.accent,fill));
            let r=ui.interact(badge,id.with("replacement"),Sense::hover());
            r.widget_info(||WidgetInfo::labeled(WidgetType::Label,true,REPLACEMENT_TOOLTIP));
            if !popup_open {r.on_hover_text(REPLACEMENT_TOOLTIP);}
            if qa {ui.ctx().data_mut(|d|d.insert_temp(Id::new("focus-meta-badge-rect"),badge));}
            x=badge.right()+6.*s;
        } else if let Some(codec)=codec {
            let label=ui.painter().layout_no_wrap(codec.to_owned(),rows.badge_font.clone(),muted);
            let width=label.size().x.min(detail.width());
            let rect=Rect::from_min_max(pos2(x,detail.top()),pos2(x+width,detail.bottom()));
            meta_line(ui,id.with("codec"),rect,codec,rows.badge_font.clone(),muted,Sense::hover());
            x+=width+5.*s;
            if album.is_some()&&x<detail.right(){
                let separator=ui.painter().layout_no_wrap("·".into(),rows.album_font.clone(),muted);
                let width=separator.size().x;
                let rect=Rect::from_min_max(pos2(x,detail.top()),pos2((x+width).min(detail.right()),detail.bottom()));
                meta_line(ui,id.with("codec-dot"),rect,"·",rows.album_font.clone(),muted,Sense::hover());
                x+=width+5.*s;
            }
        }
        if let Some(album)=album.filter(|_|x<detail.right()) {
            let rect=Rect::from_min_max(pos2(x,detail.top()),detail.max);
            let (response, truncated)=meta_line(ui,id.with("album"),rect,album,rows.album_font.clone(),muted,Sense::click());
            if qa {ui.ctx().data_mut(|d|d.insert_temp(Id::new("focus-meta-album-anchor"),response.rect.center()));}
            if !popup_open {
                let hint=if truncated {format!("{album}\nОткрыть альбом")} else {"Открыть альбом".into()};
                meta_tooltip(ui,&response,bounds,&hint);
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                ui.memory_mut(|mem|mem.close_popup());
                return Some(FocusMetaAction::Album(t.album_id.clone()));
            }
        }
    }
    if t.artist_refs.len()>1 {
        let artist=artist.on_hover_cursor(CursorIcon::PointingHand);
        if let Some(selected)=focus_artist_popup(ui,&artist,bounds,t,qa) {
            return Some(FocusMetaAction::Artist(selected));
        }
    } else if let Some(a)=t.artist_refs.first() {
        if artist.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            return Some(FocusMetaAction::Artist(a.id.clone()));
        }
    }
    None
}

impl App {
    fn focus_meta(&mut self, ui: &mut Ui, now: &PlayerSnapshot, scale: f32) {
        match render_focus_meta(ui,now,self.p,scale,self.smoke) {
            Some(FocusMetaAction::Artist(id)) => self.artist(id),
            Some(FocusMetaAction::Album(id)) => self.album(id),
            None => {}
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

#[cfg(test)]
fn focus_meta_fixture(codec:&str, multi:bool)->PlayerSnapshot {
    use ym_api::items::ArtistRef;
    let refs=vec![
        ArtistRef{id:"test-artist-a".into(),name:"Александра Сергеевна Константинопольская".into()},
        ArtistRef{id:"test-artist-b".into(),name:"Северный квартет".into()},
        ArtistRef{id:"test-artist-c".into(),name:"Вечерний ансамбль".into()},
    ];
    let refs=if multi {refs}else{refs.into_iter().take(1).collect()};
    PlayerSnapshot {
        codec:codec.into(),
        track:Some(TrackItem{
            title:"Очень длинное тестовое название для проверки полной подписи и обрезки текста в плеере".into(),
            artists:refs.iter().map(|a|a.name.as_str()).collect::<Vec<_>>().join(", "),
            artist_refs:refs,
            album:"Синтетический альбом для проверки интерфейса".into(),album_id:"test-album".into(),
            track_id:"test-focus-metadata".into(),available:true,..Default::default()
        }),..Default::default()
    }
}

#[cfg(test)]
fn focus_meta_test_frame(ctx:&Context,screen:Vec2,meta:Rect,scale:f32,pixels:f32,p:Palette,now:&PlayerSnapshot,time:f64,events:Vec<Event>) -> (FullOutput,Option<FocusMetaAction>) {
    let mut raw=RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,screen)),time:Some(time),focused:true,events,..Default::default()};
    raw.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point=Some(pixels);
    let mut action=None;
    let out=ctx.run(raw,|ctx|{
        CentralPanel::default().frame(Frame::new().fill(p.bg)).show(ctx,|ui|{
            let mut child=cell(ui,"focus-meta-qa",meta);
            action=render_focus_meta(&mut child,now,p,scale,true);
        });
    });
    (out,action)
}

#[cfg(test)]
fn focus_click(pos:Pos2)->Vec<Event> {
    let mut events=vec![Event::PointerMoved(pos)];
    for pressed in [true,false]{events.push(Event::PointerButton{pos,button:PointerButton::Primary,pressed,modifiers:Modifiers::NONE});}
    events
}

#[cfg(test)]
fn each_focus_shape(s:&Shape, visit:&mut impl FnMut(&Shape)) {
    if let Shape::Vec(shapes)=s {for s in shapes{each_focus_shape(s,visit);}} else {visit(s);}
}

#[test]
fn focus_metadata_replacement_stays_whole_and_normal_rows_are_single_line() {
    for dpi in [1.,1.5,2.] {
        for (physical_w,physical_h) in [(1920.,1080.),(2560.,1440.),(3840.,2160.),(740.,1080.)] {
            for lyrics in [false,true] {
                for codec in ["S3","FLAC"] {
                    let ctx=Context::default();fonts(&ctx);
                    let settings=SettingsStore::in_memory();
                    let p=Palette::apply(&ctx,&settings,None);
                    let screen=vec2(physical_w/dpi,physical_h/dpi);
                    let inner=Rect::from_min_size(pos2(14.,42.),screen-vec2(28.,56.));
                    let l=FocusLayout::new(inner,lyrics);
                    let now=focus_meta_fixture(codec,true);
                    let out=focus_meta_test_frame(&ctx,screen,l.meta,l.scale,dpi,p,&now,0.,vec![]).0;
                    let show_badge=codec=="S3"&&l.meta.height()/l.scale>=74.;
                    let badge=ctx.data(|d|d.get_temp::<Rect>(Id::new("focus-meta-badge-rect")));
                    assert_eq!(badge.is_some(),show_badge,"{physical_w}x{physical_h} @{dpi}, lyrics {lyrics}");
                    let fill=p.bg.lerp_to_gamma(p.accent,0.16);
                    let mut painted=0;
                    for es in &out.shapes {
                        each_focus_shape(&es.shape,&mut |s|{
                            if let Shape::Rect(r)=s {
                                if r.fill==fill && badge.is_some_and(|b|b.intersect(r.rect).is_positive()) {
                                    painted+=1;
                                    assert!(es.clip_rect.expand(0.01).contains_rect(r.rect),"badge clip {:?} {:?}",es.clip_rect,r.rect);
                                    assert!(l.meta.expand(0.01).contains_rect(r.rect),"pill escapes metadata");
                                    assert!(r.corner_radius.nw>0 && r.corner_radius.sw>0);
                                }
                            }
                            if let Shape::Text(t)=s {
                                if t.galley.job.text==now.track.as_ref().unwrap().title || t.galley.job.text==now.track.as_ref().unwrap().artists {
                                    assert_eq!(t.galley.rows.len(),1,"metadata title/artist must not wrap");
                                }
                            }
                        });
                    }
                    assert_eq!(painted,usize::from(show_badge),"one painted pill only");
                    if let Some(b)=badge {
                        assert!(l.meta.expand(0.01).contains_rect(b), "{physical_w}x{physical_h} @{dpi}: badge {b:?} vs meta {:?}", l.meta);
                        assert!(!b.intersect(l.transport).is_positive());
                    }
                }
            }
        }
    }
}

#[test]
fn focus_metadata_tooltip_is_single_and_artist_album_click_targets_survive() {
    for (screen,meta,scale,dpi) in [
        (vec2(1280.,760.),Rect::from_min_size(pos2(600.,280.),vec2(460.,168.)),1.5,1.),
        (vec2(440.,570.),Rect::from_min_size(pos2(112.,44.),vec2(300.,92.)),0.9,2.),
    ] {
        let ctx=Context::default();fonts(&ctx);
        let settings=SettingsStore::in_memory();let p=Palette::apply(&ctx,&settings,None);
        ctx.style_mut(|s|s.interaction.tooltip_delay=0.05);
        let now=focus_meta_fixture("S3",true);
        focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&now,0.,vec![]);
        let title=ctx.data(|d|d.get_temp::<Pos2>(Id::new("focus-meta-title-anchor"))).unwrap();
        focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&now,0.15,vec![Event::PointerMoved(title)]);
        let mut tips=0;
        for time in [0.35,0.6,0.85] {
            let out=focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&now,time,vec![]).0;
            tips=0;
            for es in &out.shapes {
                each_focus_shape(&es.shape,&mut |s|if let Shape::Text(t)=s {
                    if t.galley.job.text==now.track.as_ref().unwrap().title && !meta.contains(t.pos) {
                        tips+=1;
                        let rect=Rect::from_min_size(t.pos,t.galley.size());
                        assert!(!meta.intersect(rect).is_positive(),"tooltip obscures metadata: {meta:?} {rect:?}");
                    }
                });
            }
        }
        assert_eq!(tips,1,"exactly one full-title hover tooltip");
        let artist=ctx.data(|d|d.get_temp::<Pos2>(Id::new("focus-meta-artist-anchor"))).unwrap();
        focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&now,1.,focus_click(artist));
        focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&now,1.1,vec![]);
        let targets=(0usize..3).map(|i|ctx.data(|d|d.get_temp::<Rect>(Id::new(("focus-meta-artist-item",i)))).unwrap()).collect::<Vec<_>>();
        for row in &targets {
            assert!(Rect::from_min_size(Pos2::ZERO,screen).expand(1.).contains_rect(*row),"menu row beyond screen {row:?}");
            assert!(!meta.intersect(*row).is_positive(),"artist chooser obscures metadata {meta:?} {row:?}");
        }
        for pair in targets.windows(2){assert!(pair[0].bottom()+2.<=pair[1].top(),"rows lack spacing");}
        let action=focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&now,1.3,focus_click(targets[1].center())).1;
        assert!(matches!(action,Some(FocusMetaAction::Artist(ref id)) if id=="test-artist-b"));
        focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&now,1.4,vec![]);
        let album=ctx.data(|d|d.get_temp::<Pos2>(Id::new("focus-meta-album-anchor"))).unwrap();
        let action=focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&now,1.5,focus_click(album)).1;
        assert!(matches!(action,Some(FocusMetaAction::Album(ref id)) if id=="test-album"));
        let single=focus_meta_fixture("FLAC",false);
        focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&single,1.7,vec![]);
        let artist=ctx.data(|d|d.get_temp::<Pos2>(Id::new("focus-meta-artist-anchor"))).unwrap();
        let action=focus_meta_test_frame(&ctx,screen,meta,scale,dpi,p,&single,1.8,focus_click(artist)).1;
        assert!(matches!(action,Some(FocusMetaAction::Artist(ref id)) if id=="test-artist-a"));
    }
}
