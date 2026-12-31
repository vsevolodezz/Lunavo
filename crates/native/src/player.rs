#[cfg(any(windows, target_os = "macos", test))]
#[path = "windows_player.rs"]
mod windows_player;
use super::*;
use std::f32::consts::TAU;

fn focus_cover_radius(size: f32) -> u8 { (size * 0.068).clamp(7., 42.) as u8 }
fn record_partial_lyric_edges(viewport: Rect, line: Rect, edges: &mut [f32; 2]) {
    if line.top() < viewport.top() && line.bottom() > viewport.top() {
        edges[0] = edges[0].max(line.bottom() - viewport.top());
    }
    if line.top() < viewport.bottom() && line.bottom() > viewport.bottom() {
        edges[1] = edges[1].max(viewport.bottom() - line.top());
    }
}
fn lyric_edges(ui: &Ui, scroll: &eframe::egui::scroll_area::ScrollAreaOutput<()>, scale: f32, bg: Color32, edges: [f32; 2], opaque_panel: bool) {
    // In the full-window light theme an opaque gradient can show as a bright
    // rectangle over the artwork-tinted surface; retain tight clipping there.
    // The lyrics dock's panel is opaque, so its fade works in either theme.
    if !ui.visuals().dark_mode && !opaque_panel { return; }
    let rect = scroll.inner_rect.intersect(ui.clip_rect());
    if !rect.is_positive() { return; }
    // Fade only the visible piece of an actually clipped, non-active line.
    // The trailing spacer is not text and must not draw a gradient.
    for (edge, direction, extent) in [(rect.top(), 1., edges[0]), (rect.bottom(), -1., edges[1])] {
        let fade = extent.min(24. * scale).min(rect.height() * 0.18);
        if fade <= 0. { continue; }
        let inner = edge + direction * fade;
        let mut mesh = eframe::egui::Mesh::default();
        for (x, y, color) in [
            (rect.left(), edge, bg),
            (rect.right(), edge, bg),
            (rect.right(), inner, Color32::TRANSPARENT),
            (rect.left(), inner, Color32::TRANSPARENT),
        ] { mesh.colored_vertex(pos2(x, y), color); }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(Shape::mesh(mesh));
    }
}



const REPLACEMENT_TOOLTIP: &str = "Играет версия без цензуры";

const CONTROL_GAP: f32 = 4.;
const CONTROL_SIZE: f32 = 32.;
const DOCK_HEIGHT: f32 = 54.;
const DOCK_COVER_SIZE: f32 = 54.;
const DOCK_COVER_GAP: f32 = 10.;
const MINI_TRANSPORT_HEIGHT: f32 = 48.;
const VOLUME_FIXED_WIDTH: f32 = CONTROL_SIZE + 48. + 2. * CONTROL_GAP;
const METADATA_GAP: f32 = 6.;
const LYRICS_SHORTCUT_HINT: &str = if cfg!(target_os = "macos") { "Текст песни · Cmd+L" } else { "Текст песни · Ctrl+L" };

struct TrackMetadataRow {
    title: Rect,
    artist: Rect,
    badge: Option<Rect>,
    time: Option<Rect>,
    progress: Rect,
}
impl TrackMetadataRow {
    fn new(row: Rect, title_width: f32, artist_width: f32, badge_width: Option<f32>, time_width: Option<f32>) -> Self {
        // Both metadata rows and the seek bar are reserved even when the badge is absent.
        let top = row.top();
        let time_width = time_width.filter(|w| *w + METADATA_GAP + 60. <= row.width());
        let title_space = row.width() - time_width.map_or(0., |w| w + METADATA_GAP);
        let title = Rect::from_min_size(row.left_top(), vec2(title_width.min(title_space).max(0.), 21.));
        let artist_gap = if artist_width > 0. { METADATA_GAP } else { 0. };
        let badge_width = badge_width.filter(|w| *w + artist_gap + artist_width.min(44.) <= row.width());
        let artist_space = row.width() - badge_width.map_or(0., |w| w + artist_gap);
        let artist = Rect::from_min_size(pos2(row.left(), title.bottom()),
            vec2(artist_width.min(artist_space).max(0.), 17.));
        let badge = badge_width.map(|w| Rect::from_center_size(
            pos2(artist.right() + artist_gap + w / 2., artist.center().y), vec2(w, 15.)));
        let time = time_width.map(|w| Rect::from_min_size(
            pos2(row.right() - w, top), vec2(w, title.height())));
        let progress = Rect::from_min_size(pos2(row.left() + 2., row.bottom() - 16.),
            vec2((row.width() - 4.).max(0.), 16.));
        Self { title, artist, badge, time, progress }
    }
}

#[derive(Clone)]
struct MetadataMarquee {
    text: String,
    width: f32,
    start: f32,
}

// A short pause at both ends, then an eased return (no discontinuous jump).
fn marquee_offset(distance: f32, elapsed: f32) -> f32 {
    if distance <= 0. { return 0.; }
    let hold = 1.2;
    let travel = (distance / 28.).max(0.8);
    let half = hold + travel;
    let t = elapsed.max(0.).rem_euclid(2. * half);
    let ease = |v: f32| { let v = v.clamp(0., 1.); v * v * (3. - 2. * v) };
    if t < half {
        distance * ease((t - hold) / travel)
    } else {
        distance * (1. - ease((t - half - hold) / travel))
    }
}

/// Reserve all three transport groups before laying out any widget. In
/// particular, the metadata may not move the trailing controls.
struct TransportRow {
    playback: Rect,
    cover: Option<Rect>,
    track: Rect,
    actions: Rect,
    volume: Option<Rect>,
}
impl TransportRow {
    fn new(row: Rect, has_track: bool) -> Self {
        let width = row.width();
        let mid = row.center().y;
        let cell = |x, w| Rect::from_center_size(pos2(x + w / 2., mid), vec2(w, row.height()));
        let full = width > 700.;
        let buttons = if full { 4. } else { 2. };
        let playback = cell(row.left(), 46. + buttons * (CONTROL_SIZE + CONTROL_GAP));
        let mut left = playback.right() + CONTROL_GAP;
        let cover = (width > 445.).then(|| {
            let r = cell(left, DOCK_COVER_SIZE);
            left = r.right() + DOCK_COVER_GAP;
            r
        });
        let mut right = row.right();
        let volume = (width > 850.).then(|| {
            let w = 118. + VOLUME_FIXED_WIDTH;
            let r = cell(right - w, w);
            right = r.left() - CONTROL_GAP;
            r
        });
        let count = if width > 550. { if has_track { 4. } else { 3. } } else { 1. };
        let actions_width = count * CONTROL_SIZE + (count - 1.) * CONTROL_GAP;
        let actions = cell(right - actions_width, actions_width);
        right = actions.left() - CONTROL_GAP;
        let track = cell(left, (right - left).max(0.));
        Self { playback, cover, track, actions, volume }
    }
}

fn paint_seek(painter: &Painter, p: Palette, r: Rect, fraction: f32, phase: f32, compact: bool) {
    let (amplitude, frequency, line_width, rail_width, handle): (f32, f32, f32, f32, Vec2) = if compact {
        (1.9, 0.28, 2., 2.2, vec2(3.5, 13.))
    } else {
        (2.6, 0.32, 2.5, 3., vec2(4., 14.))
    };
    let y = r.center().y;
    let x = r.left() + fraction * r.width();
    let points = (0..(fraction * r.width()) as usize).map(|j| {
        pos2(r.left() + j as f32, y + amplitude * (j as f32 * frequency - phase).sin())
    }).collect::<Vec<_>>();
    if points.len() > 1 { painter.add(Shape::line(points, Stroke::new(line_width, p.accent))); }
    painter.line_segment([pos2(x, y), r.right_center()], Stroke::new(rail_width, p.muted.gamma_multiply(0.35)));
    painter.rect_filled(Rect::from_center_size(pos2(x, y), handle), 2, p.accent);
}

#[test]
fn compact_seek_is_visually_quieter_without_moving_center_or_playhead() {
    for compact in [false, true] {
        let ctx = Context::default();
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(430., 80.))), ..Default::default() };
        let r = Rect::from_min_size(pos2(20., 20.), vec2(400., 16.));
        let p = Palette { accent: Color32::LIGHT_RED, muted: Color32::GRAY, ..Default::default() };
        let out = ctx.run(input, |ctx| {
            let painter = ctx.layer_painter(LayerId::background());
            paint_seek(&painter, p, r, 0.5, 0.7, compact);
        });
        let path = out.shapes.iter().find_map(|s| match &s.shape { Shape::Path(p) => Some(p), _ => None }).unwrap();
        assert_eq!(path.stroke.width, if compact { 2. } else { 2.5 });
        assert!(path.points.iter().all(|v| (v.y-r.center().y).abs() <= if compact { 1.91 } else { 2.61 }));
        let rail = out.shapes.iter().find_map(|s| match &s.shape { Shape::LineSegment { points, stroke } => Some((points, stroke)), _ => None }).unwrap();
        assert_eq!(*rail.0, [r.center(), r.right_center()]);
        assert_eq!(rail.1.width, if compact { 2.2 } else { 3. });
        let handle = out.shapes.iter().find_map(|s| match &s.shape { Shape::Rect(v) if v.fill == p.accent => Some(v.rect), _ => None }).unwrap();
        assert_eq!(handle.center(), r.center());
        assert_eq!(handle.size(), if compact { vec2(3.5,13.) } else { vec2(4.,14.) });
    }
}

fn dock_cell(ui: &mut Ui, id: &'static str, rect: Rect) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect)
        .layout(Layout::left_to_right(Align::Center)));
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    child.spacing_mut().item_spacing.x = CONTROL_GAP;
    child.spacing_mut().button_padding = vec2(4., 4.);
    child.spacing_mut().interact_size = Vec2::splat(CONTROL_SIZE);
    child
}

fn paint_marquee(ui: &Ui, p: Palette, id: Id, rect: Rect, galley: Arc<Galley>, ink: Color32,
                 phase: f32, animate: bool) {
    if rect.width() <= 0. { return; }
    let text = &galley.job.text;
    let start = ui.data_mut(|d| {
        let state = d.get_temp::<MetadataMarquee>(id)
            .filter(|s| animate && &s.text == text && (s.width - rect.width()).abs() < 0.5)
            .unwrap_or_else(|| MetadataMarquee { text: text.clone(), width: rect.width(), start: phase });
        let start = state.start;
        d.insert_temp(id, state);
        start
    });
    let distance = (galley.size().x - rect.width()).max(0.);
    let offset = if animate { marquee_offset(distance, phase - start) } else { 0. };
    if animate && distance > 0.5 && ui.is_rect_visible(rect) {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.galley(pos2(rect.left() - offset, rect.center().y - galley.size().y / 2.), galley, ink);
    // Only the clipped edges fade; the badge stays outside the moving artist text.
    let fade_width = 8_f32.min(rect.width() / 4.);
    for left in [true, false] {
        if if left { offset <= 0.5 } else { distance - offset <= 0.5 } { continue; }
        let x = if left { rect.left() } else { rect.right() - fade_width };
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(fade_width, rect.height()));
        let (a, b) = if left { (p.high, Color32::TRANSPARENT) } else { (Color32::TRANSPARENT, p.high) };
        let mut mesh = Mesh::default();
        for (pt, color) in [(r.left_top(), a), (r.right_top(), b), (r.right_bottom(), b), (r.left_bottom(), a)] {
            mesh.colored_vertex(pt, color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));
    }
}

/// Layout and paint together using actual system/fallback galleys, not estimated text widths.
fn track_metadata(ui: &mut Ui, p: Palette, row: Rect, title: &str, artist: &str,
                  replaced: bool, time_label: Option<&str>, phase: f32,
                  animate: bool) -> (Response, TrackMetadataRow) {
    let muted = readable(p.muted, p.high);
    let title_galley = ui.painter().layout_no_wrap(title.to_owned(), dock_font(17.5, true), p.ink);
    let artist_galley = ui.painter().layout_no_wrap(artist.to_owned(), dock_font(14., false), muted);
    let badge_font = dock_font(11., false);
    let time_font = dock_font(13., false);
    let measure = |text: &str, font: FontId| ui.painter()
        .layout_no_wrap(text.to_owned(), font, p.ink).size().x;
    let meta = TrackMetadataRow::new(row, title_galley.size().x + 1.,
        if artist.is_empty() { 0. } else { artist_galley.size().x + 1. },
        replaced.then(|| measure("Заменено", badge_font.clone()) + 10.),
        time_label.map(|t| measure(t, time_font.clone()) + 1.));
    let id = ui.id().with("transport-metadata");
    paint_marquee(ui, p, id.with("title-scroll"), meta.title, title_galley, p.ink, phase, animate);
    let title_response = ui.interact(meta.title, id.with("title"), Sense::click());
    title_response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, title));
    let response = if artist.is_empty() {
        title_response
    } else {
        paint_marquee(ui, p, id.with("artist-scroll"), meta.artist, artist_galley, muted, phase, animate);
        let artist_response = ui.interact(meta.artist, id.with("artist"), Sense::click());
        artist_response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, artist));
        title_response.union(artist_response)
    };
    let mut hint = title.to_owned();
    if !artist.is_empty() { hint.push('\n'); hint.push_str(artist); }
    if replaced && meta.badge.is_none() { hint.push('\n'); hint.push_str(REPLACEMENT_TOOLTIP); }
    let response = response.on_hover_text(hint);
    if let Some(badge) = meta.badge {
        let response = ui.interact(badge, id.with("replacement"), Sense::hover());
        let fill = p.high.lerp_to_gamma(p.accent, if response.hovered() { 0.22 } else { 0.14 });
        ui.painter().rect_filled(badge, 7, fill);
        ui.painter().text(badge.center(), Align2::CENTER_CENTER,
            "Заменено", badge_font, readable(p.accent, fill));
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, REPLACEMENT_TOOLTIP));
        response.on_hover_text(REPLACEMENT_TOOLTIP);
    }
    if let (Some(time), Some(label)) = (meta.time, time_label) {
        ui.painter().text(time.right_center(), Align2::RIGHT_CENTER,
            label, time_font, muted);
    }
    (response, meta)
}

#[test]
fn track_metadata_reserves_shared_rows_and_pins_badge_after_artist() {
    for width in [48., 60., 100., 179., 180., 235., 300., 400., 800.] {
        for title_width in [18., 94., 230., 1000.] {
            for artist_width in [0_f32, 18., 102., 1000.] {
                for timed in [false, true] {
                    let row = Rect::from_min_size(pos2(13., 7.), vec2(width, DOCK_HEIGHT));
                    let ordinary = TrackMetadataRow::new(row, title_width, artist_width, None, timed.then_some(66.));
                    let replaced = TrackMetadataRow::new(row, title_width, artist_width, Some(60.), timed.then_some(66.));
                    assert_eq!(ordinary.title, replaced.title);
                    assert_eq!(ordinary.time, replaced.time);
                    assert_eq!(ordinary.progress, replaced.progress);
                    assert_eq!(ordinary.artist.min, replaced.artist.min);
                    assert_eq!(ordinary.artist.bottom(), replaced.artist.bottom());
                    let needed = 60. + if artist_width > 0. { METADATA_GAP } else { 0. } + artist_width.min(44.);
                    assert_eq!(replaced.badge.is_some(), width >= needed);
                    for meta in [ordinary, replaced] {
                        assert_eq!(meta.title.left(), row.left());
                        assert_eq!(meta.artist.left(), row.left());
                        assert_eq!(meta.title.top(), row.top());
                        assert_eq!(meta.progress.bottom(), row.bottom());
                        assert!(row.contains_rect(meta.title) && row.contains_rect(meta.artist) && row.contains_rect(meta.progress));
                        assert!(meta.title.width() <= title_width && meta.artist.width() <= artist_width);
                        assert!(meta.title.bottom() <= meta.artist.top() && meta.artist.bottom() <= meta.progress.top());
                        if let Some(badge) = meta.badge {
                            assert!(row.contains_rect(badge));
                            assert_eq!(badge.left(), meta.artist.right() + if artist_width > 0. { METADATA_GAP } else { 0. });
                            assert_eq!(badge.center().y, meta.artist.center().y);
                            assert!(badge.bottom() <= meta.progress.top());
                        }
                        if let Some(time) = meta.time {
                            assert!(timed && row.contains_rect(time));
                            assert_eq!(time.right(), row.right());
                            assert!(meta.title.right() + METADATA_GAP <= time.left());
                            assert_eq!(time.center().y, meta.title.center().y);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn marquee_waits_moves_smoothly_and_returns_without_jumps() {
    let distance = 84.;
    let travel = distance / 28.;
    let half = 1.2 + travel;
    assert_eq!(marquee_offset(0., 100.), 0.);
    assert_eq!(marquee_offset(distance, 0.), 0.);
    assert_eq!(marquee_offset(distance, 1.1), 0.);
    assert!((marquee_offset(distance, 1.2 + travel / 2.) - distance / 2.).abs() < 0.01);
    assert!((marquee_offset(distance, half + 0.5) - distance).abs() < 0.01);
    assert!(marquee_offset(distance, 2. * half).abs() < 0.01);
    let mut previous = 0.;
    for i in 0..=1200 {
        let offset = marquee_offset(distance, i as f32 * 0.01);
        assert!(offset >= 0. && offset <= distance);
        assert!((offset - previous).abs() < 0.5);
        previous = offset;
    }
}

#[test]
fn track_metadata_actual_egui_text_fits_without_overlap() {
    fn text_bounds(shape: &Shape, clip: Rect, out: &mut Vec<(String, Rect, Pos2, f32)>) {
        match shape {
            Shape::Text(t) => {
                let rect = t.galley.rect.translate(t.pos.to_vec2()).intersect(clip);
                out.push((t.galley.job.text.clone(), rect, t.pos, t.galley.size().x));
            }
            Shape::Vec(shapes) => {
                for s in shapes { text_bounds(s, clip, out); }
            }
            _ => {}
        }
    }
    for width in [48., 100., 179., 240., 360., 650.] {
        for (title, artist) in [("Короткий", "Артист"),
            ("Очень длинное название для проверки узкой панели", "Первый исполнитель, второй исполнитель и третий исполнитель")] {
            for replaced in [false, true] {
                for dpi in [1., 1.25, 2.] {
                    let ctx = Context::default();
                    fonts(&ctx);
                    let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width + 16., 100.))), ..Default::default() };
                    input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(dpi);
                    // The last frame disables animation, even after a marquee has started moving.
                    for (phase, animate) in [(0., true), (2.5, true), (6., true), (7., false), (8., true)] {
                        let mut result = None;
                        let output = ctx.run(input.clone(), |ctx| {
                            CentralPanel::default().show(ctx, |ui| {
                                let (row, _) = ui.allocate_exact_size(vec2(width, DOCK_HEIGHT), Sense::hover());
                                let palette = Palette { high: Color32::from_rgb(39, 31, 42), ink: Color32::WHITE, accent: Color32::LIGHT_RED, muted: Color32::GRAY, ..Default::default() };
                                let (_, meta) = track_metadata(ui, palette, row, title, artist, replaced, Some("1:27 / 3:32"), phase, animate);
                                result = Some(meta);
                            });
                        });
                        let meta = result.unwrap();
                        let mut text = vec![];
                        for clipped in &output.shapes { text_bounds(&clipped.shape, clipped.clip_rect, &mut text); }
                        let painted = |label: &str, rect: Rect| {
                            let (_, bounds, origin, natural_width) = text.iter().find(|(t,_,_,_)| t == label).expect("real metadata paint");
                            assert!(rect.expand(1.).contains_rect(*bounds));
                            if phase == 0. || !animate || phase == 8. || *natural_width <= rect.width() {
                                assert!((origin.x - rect.left()).abs() <= 1.);
                            } else if phase == 2.5 && *natural_width - rect.width() > 2. {
                                assert!(origin.x < rect.left() - 0.05, "overflowing metadata should visibly move");
                            }
                            *bounds
                        };
                        let title_rect = painted(title, meta.title);
                        let artist_rect = painted(artist, meta.artist);
                        // egui Rect::intersects includes edge-touching rectangles. Native font
                        // line metrics may fill both clipped rows up to their common boundary;
                        // require vertical non-overlap (equality is a zero-area intersection).
                        assert!(title_rect.bottom() <= artist_rect.top(),
                            "title/artist overlap at width={width}, dpi={dpi}: {title_rect:?} vs {artist_rect:?}");
                        assert!(artist_rect.bottom() <= meta.progress.top(),
                            "artist overlaps seek at width={width}, dpi={dpi}: {artist_rect:?} vs {:?}", meta.progress);
                        if let Some(badge) = meta.badge {
                            let actual = text.iter().find(|(t,_,_,_)| t=="Заменено").expect("real status paint").1;
                            assert!(badge.expand(1.).contains_rect(actual));
                            assert!(title_rect.bottom() <= actual.top() && artist_rect.right() <= actual.left(),
                                "badge overlaps text at width={width}, dpi={dpi}: title={title_rect:?}, artist={artist_rect:?}, badge={actual:?}");
                            assert!(actual.bottom() <= meta.progress.top(),
                                "badge overlaps seek at width={width}, dpi={dpi}: {actual:?} vs {:?}", meta.progress);
                        } else {
                            assert!(!text.iter().any(|(t,_,_,_)| t=="Заменено"));
                        }
                        if let Some(time) = meta.time {
                            let actual = text.iter().find(|(t,_,_,_)| t=="1:27 / 3:32").expect("actual timing paint").1;
                            assert!(time.expand(1.).contains_rect(actual));
                            assert!(title_rect.right() + METADATA_GAP <= actual.left() + 1.);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn transport_row_keeps_groups_centered_and_nonoverlapping() {
    // Includes both sides of each responsive breakpoint and the min-size desktop dock.
    for width in [314., 400., 445., 446., 550., 551., 700., 701., 850., 851., 1200., 1820.] {
        for has_track in [false, true] {
            let row = Rect::from_min_size(pos2(13., 7.), vec2(width, DOCK_HEIGHT));
            let cells = TransportRow::new(row, has_track);
            let groups = [Some(cells.playback), cells.cover, Some(cells.track),
                Some(cells.actions), cells.volume].into_iter().flatten().collect::<Vec<_>>();
            for group in &groups {
                assert!(row.contains_rect(*group));
                assert_eq!(group.center().y, row.center().y);
                assert!(group.width() > 0.);
            }
            assert!(cells.track.width() >= 48., "width={width}, track={:?}", cells.track);
            for pair in groups.windows(2) {
                assert!(pair[0].right() + CONTROL_GAP <= pair[1].left() + 0.01);
            }
            assert_eq!(groups.last().unwrap().right(), row.right());
        }
    }
}

#[test]
fn transport_cells_keep_actual_egui_widgets_on_same_axis() {
    for width in [314., 551., 701., 851., 1820.] {
        let ctx = Context::default();
        fonts(&ctx);
        for dpi in [1., 1.25, 2.] {
            let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width + 16., 100.))), ..Default::default() };
            input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(dpi);
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let (row, _) = ui.allocate_exact_size(vec2(width, DOCK_HEIGHT), Sense::hover());
                    let cells = TransportRow::new(row, true);
                    let mut playback = dock_cell(ui, "test-playback", cells.playback);
                    if width > 700. {
                        let r = playback.add_sized([32.,32.], Button::new(symbol("shuffle",21.)).frame(false)).rect;
                        assert!((r.center().y - row.center().y).abs() <= 1.);
                    }
                    let (r, _) = playback.allocate_exact_size(Vec2::splat(32.), Sense::click());
                    assert!((r.center().y - row.center().y).abs() <= 1.);
                    let (r, _) = playback.allocate_exact_size(Vec2::splat(46.), Sense::click());
                    assert!((r.center().y - row.center().y).abs() <= 1.);
                    let mut actions = dock_cell(ui, "test-actions", cells.actions);
                    let glyphs: &[&str] = if width > 550. { &["favorite", "lyrics", "queue_music", "collapse_content"] } else { &["collapse_content"] };
                    for name in glyphs {
                        let r = actions.add_sized([32.,32.], Button::new(symbol(name,21.)).frame(false)).rect;
                        assert!((r.center().y - row.center().y).abs() <= 1.);
                        assert!(cells.actions.expand(1.).contains_rect(r));
                    }
                    if let Some(volume) = cells.volume {
                        let rail_rect = Rect::from_min_size(pos2(volume.left() + 36., row.top()),
                            vec2(118., row.height()));
                        let mut rail = dock_cell(ui, "test-rail", rail_rect);
                        rail.spacing_mut().slider_width = 118.;
                        let mut value = 0.3;
                        let r = rail.add(Slider::new(&mut value, 0.0..=1.).show_value(false)).rect;
                        assert!((r.center().y - row.center().y).abs() <= 1.);
                    }
                });
            });
        }
    }
}

fn lyrics_message(
    same: bool,
    status: ym_services::LyricsStatus,
    empty: bool,
) -> Option<&'static str> {
    use ym_services::LyricsStatus::*;
    match status {
        _ if !same => Some("Поиск текста"),
        Idle | Loading => Some("Поиск текста"),
        Error => Some("Не удалось загрузить текст"),
        NotFound => Some("Не найдено"),
        Ok if empty => Some("Не найдено"),
        Ok => None,
    }
}
fn luminance(color: Color32) -> f32 {
    let c = Rgba::from(color);
    0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
}
fn contrast(a: Color32, b: Color32) -> f32 {
    let a = luminance(a) + 0.05;
    let b = luminance(b) + 0.05;
    a.max(b) / a.min(b)
}
fn readable(color: Color32, bg: Color32) -> Color32 {
    let target = if luminance(bg) > 0.179 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    for i in 0..=20 {
        let c = color.lerp_to_gamma(target, i as f32 / 20.);
        if contrast(c, bg) >= 4.5 {
            return c;
        }
    }
    target
}
#[derive(Clone, Copy)]
struct FocusLyricColors {
    past: Color32,
    future: Color32,
    pending: Color32,
    highlight: Color32,
}

fn lyric_contrast_toward(color: Color32, ink: Color32, bg: Color32, minimum: f32) -> Color32 {
    for step in 0..=32 {
        let c = color.lerp_to_gamma(ink, step as f32 / 32.);
        if contrast(c, bg) >= minimum { return c; }
    }
    ink
}

fn focus_lyric_colors(bg: Color32, ink: Color32, accent: Color32) -> FocusLyricColors {
    let high = contrast(ink, bg);
    let room = (high - 4.5).max(0.);
    // Distinguish past and upcoming lines without obscuring their text.
    let past = lyric_contrast_toward(bg, ink, bg, 4.5 + 0.20 * room);
    let future = lyric_contrast_toward(bg, ink, bg, 4.5 + 0.52 * room);
    // Within the active line: upcoming words remain muted; the current word
    // is the theme accent; finished words use the full foreground. Bring the
    // accent into the middle contrast range, even when it is monochrome ink.
    let pending = lyric_contrast_toward(bg, ink, bg, 4.5 + 0.30 * room);
    let current_min = (contrast(pending, bg) * high).sqrt().max(7.).min(high);
    let accent = lyric_contrast_toward(accent, ink, bg, current_min);
    let highlight = (0..=128)
        .map(|step| bg.lerp_to_gamma(accent, step as f32 / 128.))
        .find(|color| contrast(*color, bg) >= current_min)
        .unwrap_or(accent);
    FocusLyricColors { past, future, pending, highlight }
}

impl FocusLyricColors {
    fn word(self, base: Color32, ink: Color32, bg: Color32, sung: f32, done: f32, emphasis: f32) -> Color32 {
        if emphasis <= 0. { return base; }
        // Preserve the original word timing/transition, but do not brighten
        // unsung words to the current-word floor. Gamma blending can lower
        // contrast, so interpolate the minimum along the same progression.
        let word = self.pending.lerp_to_gamma(self.highlight, sung).lerp_to_gamma(ink, done);
        let upcoming = contrast(self.pending, bg);
        let current = contrast(self.highlight, bg);
        let completed = contrast(ink, bg);
        let sung_min = upcoming + (current - upcoming) * sung;
        let word_min = sung_min + (completed - sung_min) * done;
        let word = lyric_contrast_toward(word, ink, bg, word_min);
        let base_min = contrast(base, bg);
        let minimum = base_min + (word_min - base_min) * emphasis;
        lyric_contrast_toward(base.lerp_to_gamma(word, emphasis), ink, bg, minimum)
    }
}

#[test]
fn lyrics_states() {
    use ym_services::LyricsStatus::*;
    assert_eq!(lyrics_message(false, Ok, false), Some("Поиск текста"));
    assert_eq!(lyrics_message(true, Loading, true), Some("Поиск текста"));
    assert_eq!(lyrics_message(true, NotFound, true), Some("Не найдено"));
    assert_eq!(lyrics_message(true, Ok, true), Some("Не найдено"));
    assert_eq!(lyrics_message(true, Ok, false), None);
    assert_eq!(
        lyrics_message(true, Error, true),
        Some("Не удалось загрузить текст")
    );
}
#[test]
fn lyrics_contrast() {
    for bg in [
        Color32::from_gray(22),
        Color32::from_gray(240),
        Color32::from_rgb(44, 25, 55),
    ] {
        for color in [bg, Color32::from_gray(122), Color32::from_rgb(110, 40, 120)] {
            assert!(contrast(readable(color, bg), bg) >= 4.5);
        }
    }
}
#[test]
fn desktop_lyric_hierarchy_keeps_dark_light_artwork_and_dock_palettes_legible() {
    let ctx = Context::default();
    let store = SettingsStore::in_memory();
    store.set(K::AccentFromCover, V::Bool(true));
    for theme in ["dark", "light"] {
        store.set(K::ThemeMode, V::Str(theme.into()));
        for variant in ["content", "monochrome", "vibrant", "neutral", "fidelity", "tonalSpot", "expressive"] {
            store.set(K::SchemeVariant, V::Str(variant.into()));
            for seed in [0xff9c4dff, 0xfff72c51, 0xfffaff00, 0xff00f5ff, 0xff12ad54, 0xff9d9d9d] {
                let p = Palette::apply(&ctx, &store, Some(seed));
                for bg in [p.bg, p.panel] {
                    let ink = readable(p.ink, bg);
                    let accent = readable(p.accent, bg);
                    let c = focus_lyric_colors(bg, ink, accent);
                    let past = contrast(c.past, bg);
                    let next = contrast(c.future, bg);
                    let pending = contrast(c.pending, bg);
                    let current = contrast(c.highlight, bg);
                    let high = contrast(ink, bg);
                    assert!(past >= 4.5 && next >= pending && pending >= past && current >= pending && high >= current);
                    // The middle word must differ from both unsung and done,
                    // including monochrome schemes where hue cannot help.
                    if high >= 9. { assert!(next >= past * 1.15 && current >= pending * 1.15 && high >= current * 1.10, "{theme} {variant} {seed:08x}, bg={bg:?}, past={past}, future={next}, pending={pending}, current={current}, ink={high}"); }
                    assert_eq!(c.word(c.future, ink, bg, 0., 0., 1.), c.pending);
                    assert_eq!(c.word(c.future, ink, bg, 1., 0., 1.), c.highlight);
                    assert_eq!(c.word(c.future, ink, bg, 1., 1., 1.), ink);
                    // The two focus overlays allow about 7.3% artwork tint.
                    for art in [Color32::BLACK, Color32::WHITE] {
                        let ambient = bg.lerp_to_gamma(art, if bg == p.bg { 0.073 } else { 0. });
                        assert!(contrast(c.past, ambient) >= 4.5 && contrast(c.future, ambient) >= 4.5 && contrast(c.pending, ambient) >= 4.5);
                        assert!(contrast(ink, ambient) >= 7. && contrast(c.highlight, ambient) >= 7.);
                    }
                    for base in [c.past, c.future] {
                        for sung in [0., 0.25, 0.5, 0.75, 1.] {
                            for done in [0., 0.5, 1.] {
                                for emphasis in [0., 0.25, 0.5, 0.75, 1.] {
                                    let foreground = c.word(base, ink, bg, sung, done, emphasis);
                                    for art in [Color32::BLACK, Color32::WHITE] {
                                        let ambient = bg.lerp_to_gamma(art, if bg == p.bg { 0.073 } else { 0. });
                                        assert!(contrast(foreground, ambient) >= 4.5, "{theme} {seed:08x}");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn focus_fades_only_a_partially_visible_line() {
    let viewport = Rect::from_min_size(Pos2::ZERO, vec2(300., 200.));
    let mut edges = [0.; 2];
    record_partial_lyric_edges(viewport, Rect::from_min_size(pos2(0., 0.), vec2(240., 35.)), &mut edges);
    record_partial_lyric_edges(viewport, Rect::from_min_size(pos2(0., 165.), vec2(240., 35.)), &mut edges);
    assert_eq!(edges, [0., 0.]);
    record_partial_lyric_edges(viewport, Rect::from_min_size(pos2(0., -25.), vec2(240., 35.)), &mut edges);
    record_partial_lyric_edges(viewport, Rect::from_min_size(pos2(0., 192.), vec2(240., 35.)), &mut edges);
    assert_eq!(edges, [10., 8.]);
}

fn orbit(rect: Rect, n: usize) -> Vec<Pos2> {
    let radii = rect.size() * 0.5;
    let at = |i: usize| rect.center() + Vec2::angled(2.23 + TAU * i as f32 / 720.) * radii;
    let mut length = vec![0.];
    for i in 1..=720 {
        length.push(length[i - 1] + at(i).distance(at(i - 1)));
    }
    (0..n)
        .map(|i| at(length.partition_point(|x| *x < length[720] * i as f32 / n as f32)))
        .collect()
}
impl App {
    fn start_wave(&mut self) {
        if self.s.auth.snapshot().account.is_none() {
            self.tab = 3;
            self.go(Page::Settings)
        } else {
            self.s.wave.play()
        }
    }
    pub fn wave(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        let w = self.s.wave.snapshot();
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 36.), Layout::left_to_right(Align::Center), |ui| {
            ui.heading(RichText::new("Моя волна").strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("История").on_hover_text("Последние 100 треков").clicked() {
                    self.catalog.pending = None;
                    self.catalog.error.clear();
                    self.go(Page::Detail);
                    self.catalog.detail = Arc::new(Listing {
                        title: "История прослушивания".into(),
                        subtitle: "Недавно прослушано".into(),
                        items: SearchResults { tracks: self.recent.items.clone(), ..Default::default() },
                        ..Default::default()
                    });
                }
            });
        });
        if w.loading || !w.station_title.is_empty() || !w.selection.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if w.loading {
                    ui.spinner();
                }
                if !w.station_title.is_empty() {
                    ui.label(&w.station_title);
                }
                if !w.selection.is_empty() && ui.button("Сбросить").clicked() {
                    for (k, v) in &w.selection {
                        self.s.wave.select(k.clone(), v.clone());
                    }
                }
            });
        }
        if !w.error_text.is_empty() {
            ui.label(&w.error_text);
        }
        let fallback = ym_services::wave::fallback_groups();
        let groups = if w.groups.is_empty() {
            fallback.as_slice()
        } else {
            w.groups.as_slice()
        };
        let count = groups.iter().map(|g| g.items.len() + 1).sum::<usize>();
        let rect = ui.available_rect_before_wrap().shrink2(vec2(12., 16.));
        let positions = orbit(rect.shrink(49.), count);
        let gap = positions
            .iter()
            .zip(positions.iter().cycle().skip(1))
            .map(|(a, b)| a.distance(*b))
            .fold(94., f32::min);
        let compact = gap < 72. || rect.height() < 345. || rect.width() < 620.;
        let playing = now.playing && w.active && w.station.is_empty();
        let p = self.p;
        let (center, r) = if compact {
            // Reserve the entire orbit button before the scrolling filters.
            let (hero, _) = ui.allocate_exact_size(vec2(ui.available_width(), 112.), Sense::hover());
            (hero.center(), 48.)
        } else {
            (rect.center(), (rect.height() * 0.21).min(118.))
        };
        let response = ui.interact(
            Rect::from_center_size(center, Vec2::splat(r * 1.72)),
            ui.id().with("wave"),
            Sense::click(),
        );
        let phase = if playing { self.motion.phase * 1.6 } else { 0. };
        let hover = ui.ctx().animate_bool(response.id, response.hovered());
        if !compact {
            let orbit = rect.shrink(49.);
            let points = (0..180)
                .map(|i| orbit.center() + Vec2::angled(TAU * i as f32 / 180.) * orbit.size() * 0.5)
                .collect();
            ui.painter().add(Shape::closed_line(
                points,
                Stroke::new(1f32, p.muted.gamma_multiply(0.15)),
            ));
            for i in 0..3 {
                ui.painter().circle_stroke(
                    center,
                    r * (1.10 + i as f32 * 0.13),
                    Stroke::new(1f32, p.muted.gamma_multiply(0.20 - i as f32 * 0.04)),
                );
            }
        }
        for (f, c) in [
            (1., p.high),
            (0.74, p.soft),
            (0.39, p.accent),
        ] {
            bloom(ui, center, r * (f + 0.045 * hover), c, phase * f);
        }
        if !compact && !playing {
            ui.painter().text(
                center + vec2(0., r * 1.52),
                Align2::CENTER_CENTER,
                "Запустить волну",
                FontId::proportional(15.),
                p.ink,
            );
        }
        let name = if playing { "pause" } else { "play_arrow" };
        ui.put(
            Rect::from_center_size(center, Vec2::splat(r * 0.68)),
            Label::new(symbol(name, r * 0.46).color(p.on))
                .selectable(false)
                .sense(Sense::hover()),
        );
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, if playing { "Пауза" } else { "Моя волна" }));
        if response.has_focus() {
            ui.painter().circle_stroke(center, r + 3., Stroke::new(1.5_f32, p.accent));
        }
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Моя волна")
            .clicked()
        {
            self.start_wave()
        }
        if compact {
            ui.add_space(6.);
            ScrollArea::vertical().show(ui, |ui| {
                for g in groups {
                    ui.add_space(9.);
                    ui.label(RichText::new(&g.title).size(14.).strong().color(p.muted));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().button_padding = vec2(13., 7.);
                        for item in &g.items {
                            if ui
                                .add({
                                    let selected = w.selection.get(&g.key) == Some(&item.seed);
                                    Button::new(RichText::new(&item.label).color(if selected {
                                        p.on
                                    } else {
                                        p.ink
                                    }))
                                    .fill(if selected { p.accent } else { p.high })
                                    .corner_radius(18)
                                })
                                .clicked()
                            {
                                self.s.wave.select(g.key.clone(), item.seed.clone())
                            }
                        }
                    });
                }
            });
            return;
        }
        let mut i = 0;
        for (index, g) in groups.iter().enumerate() {
            let (fill, ink) = match index {
                0 => (p.soft, p.strong),
                1 => (p.third, p.on_third),
                2 => (p.accent, p.on),
                _ => (p.high, p.ink),
            };
            for item in &g.items {
                let pos = positions[i];
                i += 1;
                let active = w.selection.get(&g.key) == Some(&item.seed);
                let r = gap * 0.45;
                let target = ui.interact(
                    Rect::from_center_size(pos, Vec2::splat(r * 2.)),
                    ui.id().with(i),
                    Sense::click(),
                );
                let f = ui.ctx().animate_bool(target.id, active || target.hovered());
                let rect = Rect::from_center_size(pos, Vec2::splat(2. * r));
                ui.painter()
                    .rect_filled(rect, (r * (1. - 0.55 * f)).ceil() as u8, fill);
                if active {
                    ui.painter().rect_stroke(
                        rect,
                        16,
                        Stroke::new(2f32, p.ink),
                        StrokeKind::Outside,
                    );
                }
                let font = (r * 3.25 / item.label.chars().count().max(1) as f32).clamp(10., 14.);
                ui.painter().text(
                    pos,
                    Align2::CENTER_CENTER,
                    &item.label,
                    FontId::proportional(font),
                    ink,
                );
                target.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, &item.label));
                if target.has_focus() {
                    ui.painter().rect_stroke(rect, 16, Stroke::new(1.5_f32, ink), StrokeKind::Inside);
                }
                if target.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.s.wave.select(g.key.clone(), item.seed.clone())
                }
            }
            ui.painter().text(
                positions[i] + (center - positions[i]).normalized() * 23.,
                Align2::CENTER_CENTER,
                &g.title,
                FontId::proportional(13.),
                p.muted,
            );
            i += 1;
        }
    }
    pub fn shortcuts(&mut self, ctx: &Context) {
        let command = |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        if command(Key::Q) {
            self.quit(ctx);
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        let fullscreen_shortcut = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F11))
            || cfg!(target_os = "macos") && ctx.input_mut(|i| i.consume_key(Modifiers::MAC_CMD | Modifiers::CTRL, Key::F));
        if self.page != Page::Mini && fullscreen_shortcut {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(
                !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
            ))
        }
        if self.page == Page::Mini {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.restore(ctx);
                return;
            }
            if ctx.input(|i| i.modifiers.command || i.modifiers.alt) {
                return;
            }
        }
        if command(Key::B) {
            self.s.settings.set(
                K::SidebarCollapsed,
                V::Bool(!self.s.settings.get_bool(K::SidebarCollapsed)),
            );
        }
        if command(Key::P) {
            if self.page == Page::Playing {
                self.back()
            } else {
                self.go(Page::Playing)
            }
        }
        if command(Key::L) {
            if self.page == Page::Lyrics {
                self.back()
            } else {
                self.go(Page::Lyrics)
            }
        }
        if command(Key::Comma) {
            self.go(Page::Settings)
        }
        if self.page != Page::Mini && (ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowLeft))
            || ctx.input(|i| i.pointer.button_clicked(PointerButton::Extra1)))
        {
            self.back()
        }
        let delta = if ctx.input(|i| i.modifiers.shift) {
            10000
        } else {
            5000
        };
        let p = &self.s.player;
        let now = p.snapshot();
        let key = |key| ctx.input(|i| i.key_pressed(key));
        if key(Key::Space) && now.track.is_some() {
            p.toggle_play()
        }
        if key(Key::ArrowRight) {
            if ctx.input(|i| i.modifiers.command) {
                p.next()
            } else {
                p.seek_ms(now.position_ms + delta)
            }
        }
        if key(Key::ArrowLeft) {
            if ctx.input(|i| i.modifiers.command) {
                p.previous()
            } else {
                p.seek_ms((now.position_ms - delta).max(0))
            }
        }
        for (k, d) in [(Key::ArrowUp, 0.05), (Key::ArrowDown, -0.05)] {
            if key(k) {
                self.s
                    .settings
                    .set(K::Volume, V::Float((now.volume + d).clamp(0., 1.)));
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            if self.dock == Some(Page::Queue)
                && !matches!(self.page, Page::Likes | Page::Playlist(_) | Page::Detail)
            {
                self.catalog.queue_filter.get_or_insert_with(String::new);
                ctx.memory_mut(|m| m.request_focus(Id::new("queue-filter")));
            } else if matches!(
                self.page,
                Page::Likes | Page::Playlist(_) | Page::Detail | Page::Queue
            ) && self.catalog.filter.is_none()
            {
                self.catalog.filter = Some(String::new());
                ctx.memory_mut(|m| m.request_focus(Id::new("list-filter")));
            } else {
                self.go(Page::Search);
                ctx.memory_mut(|m| m.request_focus(Id::new("query")))
            }
        }
        if key(Key::Escape) {
            if ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                return;
            }
            if cfg!(any(windows, target_os = "macos")) && matches!(self.page, Page::Playing | Page::Lyrics) {
                self.back()
            } else if self.dock.take().is_none() {
                self.back()
            }
        }
    }
    fn progress(&self, ui: &mut Ui, now: &PlayerSnapshot, compact: bool) {
        self.seek_bar(ui, now, |painter, p, r, fraction, phase| paint_seek(painter, p, r, fraction, phase, compact));
    }
    fn seek_bar(&self, ui: &mut Ui, now: &PlayerSnapshot,
        paint: impl FnOnce(&Painter, Palette, Rect, f32, f32)) {
        self.seek_bar_scaled(ui, now, 1., paint);
    }
    fn seek_bar_scaled(&self, ui: &mut Ui, now: &PlayerSnapshot, scale: f32,
        paint: impl FnOnce(&Painter, Palette, Rect, f32, f32)) {
        let (r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 16. * scale), Sense::click_and_drag());
        let width = r.width().max(1.);
        let pointer = response.interact_pointer_pos()
            .map(|pos| ((pos.x - r.left()) / width).clamp(0., 1.));
        let current = (now.position_ms as f32 / now.duration_ms.max(1) as f32).clamp(0., 1.);
        let fraction = if response.dragged() {
            pointer.unwrap_or(current)
        } else {
            current
        };
        let phase = if now.playing { self.motion.phase * 5. } else { 0. };
        paint(ui.painter(), self.p, r, fraction, phase);
        if response.hovered() && now.duration_ms > 0 {
            if let Some(pos) = response.hover_pos() {
                let ms = (now.duration_ms as f32 * ((pos.x - r.left()) / width).clamp(0., 1.))
                    as i64;
                response.clone().on_hover_text_at_pointer(format!(
                    "{} / {}",
                    clock(ms),
                    clock(now.duration_ms)
                ));
            }
        }
        let origin = response.id.with("seek-origin");
        if response.drag_started() {
            ui.data_mut(|d| d.insert_temp(origin, now.attempt));
        }
        let same_drag = response.drag_stopped() && ui.data(|d| d.get_temp::<u64>(origin)) == Some(now.attempt);
        if (response.clicked() || same_drag) && now.duration_ms > 0 {
            if let Some(target) = pointer {
                let ms = (now.duration_ms as f64 * f64::from(target)) as i64;
                self.s.player.seek_displayed(now.attempt, ms, target >= 1.);
            }
        }
    }
    fn controls(&mut self, ui: &mut Ui, now: &PlayerSnapshot, full: bool) {
        self.controls_scaled(ui, now, full, 1.);
    }
    fn controls_scaled(&mut self, ui: &mut Ui, now: &PlayerSnapshot, full: bool, scale: f32) {
        let p = self.s.player.clone();
        if full
            && toggle_icon_scaled(
                ui,
                "shuffle",
                if now.shuffle {
                    "Выключить перемешивание"
                } else {
                    "Перемешать"
                },
                now.shuffle, scale,
            )
        {
            p.set_shuffle(!now.shuffle)
        }
        if icon_scaled(ui, "skip_previous", "Предыдущий", scale) {
            p.previous()
        }
        let play_clicked = play_button_scaled(ui, now.playing, self.p, scale);
        if play_clicked {
            if now.track.is_some() {
                p.toggle_play()
            } else {
                self.start_wave()
            }
        }
        if icon_scaled(ui, "skip_next", "Следующий", scale) {
            p.next()
        }
        if full
            && toggle_icon_scaled(
                ui,
                if now.repeat.as_str() == "one" {
                    "repeat_one"
                } else {
                    "repeat"
                },
                match now.repeat.as_str() {
                    "one" => "Повтор трека",
                    "all" => "Повтор очереди",
                    _ => "Повтор выключен",
                },
                now.repeat.as_str() != "off", scale,
            )
        {
            p.cycle_repeat()
        }
    }
    pub fn transport(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        let width = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(width, DOCK_HEIGHT), Sense::hover());
        let cells = TransportRow::new(row, now.track.is_some());
        self.controls(&mut dock_cell(ui, "transport-playback", cells.playback), now, width > 700.);
        if let Some(cover) = cells.cover {
            let mut cell = dock_cell(ui, "transport-cover", cover);
            if self.art.draw(&mut cell, &now.cover_file, DOCK_COVER_SIZE, self.p)
                .on_hover_text("Сейчас играет").clicked()
            {
                self.go(Page::Playing);
            }
        }
        let (title, artist) = now.track.as_ref().map(|t| (t.title.trim(), t.artists.trim()))
            .unwrap_or(("Выберите трек", ""));
        let track = cells.track;
        let replaced = now.codec == "S3" && now.error_text.is_empty()
            && now.track.is_some() && !now.buffering;
        let time_label = (now.duration_ms > 0).then(|| format!(
            "{} / {}", clock(now.position_ms), clock(now.duration_ms)));
        let animate = !(self.s.settings.get_bool(K::CalmWhenInactive) && !ui.input(|i| i.focused));
        let (response, metadata) = track_metadata(
            ui, self.p, track, title, artist, replaced, time_label.as_deref(), self.motion.phase, animate);
        if response.clicked() {
            self.go(Page::Playing);
        }
        let progress_rect = metadata.progress;
        let mut progress = dock_cell(ui, "transport-progress", progress_rect);
        // Keep the 4-point handle whole at both ends of the seek bar.
        progress.set_clip_rect(ui.clip_rect().intersect(progress_rect.expand2(vec2(2., 0.))));
        self.progress(&mut progress, now, true);

        let mut actions = dock_cell(ui, "transport-actions", cells.actions);
        if width > 550. {
            if let Some(t) = &now.track {
                let liked = self.smoke || self.s.library.is_liked(&t.track_id);
                if actions.add_sized(
                    [32., 32.],
                    Button::new(heart(liked, 22.).color(if liked { self.p.accent } else { self.p.ink }))
                        .frame(false),
                ).on_hover_text(if liked { "Убрать из любимых" } else { "Добавить в любимые" }).clicked() {
                    self.s.library.toggle_like(t.clone());
                }
            }
            if icon(&mut actions, "lyrics", LYRICS_SHORTCUT_HINT) {
                self.go(Page::Lyrics)
            }
            if icon(&mut actions, "queue_music", "Открыть очередь воспроизведения") {
                self.go(Page::Queue)
            }
        }
        if icon(&mut actions, "collapse_content", "Перейти в мини-плеер") {
            self.enter_mini(ui.ctx());
        }
        if let Some(volume) = cells.volume {
            self.volume(&mut dock_cell(ui, "transport-volume", volume), now, 118.);
        } else {
            ui.horizontal(|ui| self.volume(ui, now, (width - VOLUME_FIXED_WIDTH).max(42.)));
        }
    }
    fn volume(&self, ui: &mut Ui, now: &PlayerSnapshot, width: f32) {
        self.volume_scaled(ui, now, width, 1., false);
    }
    fn volume_scaled(&self, ui: &mut Ui, now: &PlayerSnapshot, width: f32, scale: f32, rounded: bool) {
        let width = width.min((ui.available_width() - VOLUME_FIXED_WIDTH * scale).max(0.));
        let (row, _) = ui.allocate_exact_size(vec2(width + VOLUME_FIXED_WIDTH * scale, 32. * scale), Sense::hover());
        let mute = Rect::from_min_size(row.min, Vec2::splat(CONTROL_SIZE * scale));
        let rail_rect = Rect::from_min_size(pos2(mute.right() + CONTROL_GAP * scale, row.top()), vec2(width, row.height()));
        let percent = Rect::from_min_size(pos2(rail_rect.right() + CONTROL_GAP * scale, row.top()), vec2(48. * scale, row.height()));
        let key = Id::new("last-audible");
        let mut v = now.volume;
        if v > 0. {
            ui.data_mut(|d| d.insert_temp(key, v));
        }
        let before = v;
        if icon_scaled(
            &mut dock_cell(ui, "volume-mute", mute),
            if v == 0. {
                "volume_off"
            } else if v < 0.5 {
                "volume_down"
            } else {
                "volume_up"
            },
            if v == 0. {
                "Включить звук"
            } else {
                "Выключить звук"
            }, scale,
        ) {
            v = if v > 0. {
                0.
            } else {
                ui.data(|d| d.get_temp::<f64>(key)).unwrap_or(0.5)
            };
        }
        let mut slider_ui = dock_cell(ui, "volume-rail", rail_rect);
        slider_ui.spacing_mut().slider_width = width;
        slider_ui.spacing_mut().interact_size = Vec2::splat(32. * scale);
        slider_ui.set_opacity(0.);
        let slider = slider_ui.add(
            Slider::new(&mut v, 0.0..=1.)
                .step_by(0.01)
                .show_value(false)
                .handle_shape(eframe::egui::style::HandleShape::Rect { aspect_ratio: 0.48 }),
        );
        if slider.hovered() && self.page != Page::Mini {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll != 0. {
                v = (v + 0.05 * scroll.signum() as f64).clamp(0., 1.);
            }
        }
        let rail = slider.rect.shrink2(vec2(5. * scale, 0.));
        let y = row.center().y;
        let x = rail.left() + rail.width() * v as f32;
        let painter = ui.painter();
        if rounded {
            painter.line_segment([rail.left_center(), rail.right_center()], Stroke::new(4. * scale, self.p.muted.gamma_multiply(0.38)));
            painter.line_segment([rail.left_center(), pos2(x, y)], Stroke::new(4. * scale, self.p.accent));
            if slider.hovered() || slider.has_focus() {
                painter.circle_filled(pos2(x, y), 12. * scale, self.p.accent.gamma_multiply(0.22));
            }
            painter.circle_filled(pos2(x, y), 5.5 * scale, self.p.accent);
        } else {
            if x > rail.left() + 5. {
                painter.line_segment(
                    [rail.left_center(), pos2(x - 5., y)],
                    Stroke::new(6_f32, self.p.accent),
                );
            }
            if x < rail.right() - 5. {
                painter.line_segment(
                    [pos2(x + 5., y), rail.right_center()],
                    Stroke::new(6_f32, self.p.muted.gamma_multiply(0.52)),
                );
            }
            if slider.hovered() || slider.has_focus() {
                painter.circle_filled(pos2(x, y), 13., self.p.accent.gamma_multiply(0.22));
            }
            painter.rect_filled(
                Rect::from_center_size(pos2(x, y), vec2(4., 20.)),
                2.,
                self.p.accent,
            );
        }
        if v != before {
            self.s.settings.set(K::Volume, V::Float(v));
        }
        dock_cell(ui, "volume-percent", percent).add_sized(
            percent.size(), Label::new(if rounded {
                RichText::new(format!("{:.0}%", v * 100.)).font(dock_font(13. * scale, false)).color(self.p.muted)
            } else {
                RichText::new(format!("{:.0}%", v * 100.)).strong().color(self.p.ink)
            })
                .halign(Align::Center),
        );
    }
    fn mini_menu(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        if ui.selectable_label(now.shuffle, "Перемешивать").clicked() {
            self.s.player.set_shuffle(!now.shuffle);
            ui.close_menu();
        }
        let repeat = match now.repeat.as_str() {
            "one" => "Повтор трека",
            "all" => "Повтор очереди",
            _ => "Повтор выключен",
        };
        if ui.button(repeat).clicked() {
            self.s.player.cycle_repeat();
            ui.close_menu();
        }
        if ui.button("Развернуть").clicked() {
            self.restore(ui.ctx());
            ui.close_menu();
        }
    }
    pub fn mini(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        let card = ui.available_height() > 310.;
        if !card { self.request_cover(400); }
        if card {
            self.art.paint_background(
                ui,
                ui.max_rect().expand(8.),
                self.p,
                &self.s.settings,
                &self.motion,
            );
        }
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll != 0. {
            self.s.settings.set(
                K::Volume,
                V::Float((now.volume + scroll.signum() as f64 * 0.05).clamp(0., 1.)),
            );
        }
        ui.spacing_mut().item_spacing.y = 4.;
        ui.spacing_mut().button_padding = vec2(3., 3.);
        ui.horizontal(|ui| {
            if !card {
                self.art
                    .draw(ui, &now.cover_file, 52., self.p)
                    .context_menu(|ui| self.mini_menu(ui, now));
            }
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 133.).max(48.));
                ui.add(
                    Label::new(
                        now.track
                            .as_ref()
                            .map(|t| t.title.as_str())
                            .unwrap_or("Lunavo"),
                    )
                    .truncate(),
                );
                if let Some(t) = &now.track {
                    ui.add(Label::new(RichText::new(&t.artists).color(self.p.muted)).truncate());
                }
            });
            if toggle_icon(ui, "push_pin", "Поверх остальных окон", self.pinned)
            {
                self.pinned = !self.pinned;
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::WindowLevel(if self.pinned {
                        WindowLevel::AlwaysOnTop
                    } else {
                        WindowLevel::Normal
                    }));
            }
            if icon(
                ui,
                if card { "collapse_content" } else { "album" },
                if card {
                    "Компактная панель"
                } else {
                    "Карточка трека"
                },
            ) {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::InnerSize(if card {
                        vec2(450., window::MINI_HEIGHT)
                    } else {
                        vec2(410., 560.)
                    }));
            }
            if icon(ui, "expand_content", "Развернуть") {
                self.restore(ui.ctx())
            }
        });
        if card {
            let size = (ui.available_height() - 132.)
                .min(ui.available_width() - 30.)
                .max(90.);
            self.request_cover(cover_target(size, ui.ctx().pixels_per_point(), ui.input(|i| i.max_texture_side)));
            ui.vertical_centered(|ui| {
                ui.add_space(8.);
                let cover = self.art.draw(ui, &now.cover_file, size, self.p);
                cover.context_menu(|ui| self.mini_menu(ui, now));
                if cover.clicked() {
                    if now.track.is_some() {
                        self.s.player.toggle_play()
                    } else {
                        if self.s.auth.snapshot().account.is_none() {
                            self.restore(ui.ctx());
                        }
                        self.start_wave()
                    }
                }
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    ui.label(clock(now.position_ms));
                    if let Some(t) = &now.track {
                        let liked = self.smoke || self.s.library.is_liked(&t.track_id);
                        if ui
                            .add_sized(
                                [32., 32.],
                                Button::new(heart(liked, 22.).color(if liked {
                                    self.p.accent
                                } else {
                                    self.p.ink
                                }))
                                .frame(false),
                            )
                            .on_hover_text(if liked {
                                "Убрать из любимых"
                            } else {
                                "Добавить в любимые"
                            })
                            .clicked()
                        {
                            self.s.library.toggle_like(t.clone());
                        }
                        if icon(ui, "thumb_down", "Не нравится и пропустить") {
                            self.s.library.dislike(t.clone());
                            self.s.player.next();
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(clock(now.duration_ms));
                    });
                });
            });
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), MINI_TRANSPORT_HEIGHT), Sense::hover());
        let playback = Rect::from_min_size(row.min, vec2(118., row.height()));
        self.controls(&mut dock_cell(ui, "mini-playback", playback), now, false);
        let volume = Rect::from_min_max(pos2(playback.right() + CONTROL_GAP, row.top()), row.max);
        self.volume(&mut dock_cell(ui, "mini-volume", volume), now,
            (volume.width() - VOLUME_FIXED_WIDTH).clamp(42., 150.));
        self.progress(ui, now, false);
    }
    pub fn lyrics(&mut self, ui: &mut Ui, now: &PlayerSnapshot, in_dock: bool) {
        self.lyrics_content(ui, now, in_dock, false, 1.)
    }
    fn lyrics_content(&mut self, ui: &mut Ui, now: &PlayerSnapshot, in_dock: bool, focus: bool, scale: f32) {
        let mut l = self.s.lyrics.snapshot();
        if self.smoke {
            let scenario = std::env::args().nth(2).unwrap_or_default();
            l.track_id = "test-0".into();
            l.status = match scenario.as_str() {
                "loading" => ym_services::LyricsStatus::Loading,
                "missing" => ym_services::LyricsStatus::NotFound,
                _ => ym_services::LyricsStatus::Ok,
            };
            if scenario.starts_with("lyrics") {
                l.lines = Arc::new(
                    [
                        "Проверка читаемости предыдущей строки",
                        "Свет внутри каждого слова",
                        "Следующая строка текста",
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, x)| {
                        let t = 82. + i as f64 * 4.;
                        ym_lyrics::Line::Words {
                            t,
                            e: t + 4.,
                            w: if i == 1 {
                                // At the smoke position (87 s) two words have
                                // finished, the third is current and the fourth
                                // has not started. No external lyric content.
                                [("Свет ", 0., 0.35), ("внутри ", 0.35, 0.72),
                                 ("каждого ", 0.72, 1.65), ("слова", 1.65, 4.)]
                                    .into_iter().map(|(x, a, b)| ym_lyrics::Word {
                                        x: x.into(), s: t + a, e: t + b, p: None,
                                    }).collect()
                            } else { vec![ym_lyrics::Word {
                                x: x.into(), s: t, e: t + 4., p: None,
                            }] },
                            i: false,
                        }
                    })
                    .collect(),
                );
            }
        }
        let same = now.track.as_ref().is_some_and(|t| t.track_id == l.track_id);
        let bg = if in_dock {
            self.p.panel
        } else {
            self.p.bg
        };
        let ink = readable(self.p.ink, bg);
        let muted = readable(bg.lerp_to_gamma(ink, 0.70), bg);
        let accent = readable(self.p.accent, bg);
        let hierarchy = focus_lyric_colors(bg, ink, accent);
        let rail_scale = if focus { scale } else { 1. };
        let fade_edges = focus || in_dock;
        if !in_dock && !focus {
            ui.heading("Текст");
        }
        if now.track.is_none() {
            ui.colored_label(muted, "Включите трек, чтобы увидеть текст.");
            return;
        }
        if let Some(message) = lyrics_message(same, l.status, l.lines.is_empty()) {
            ui.horizontal(|ui| {
                if message == "Поиск текста" {
                    ui.spinner();
                }
                ui.colored_label(ink, message);
            });
            return;
        }
        if let Some(credit) = &l.unison_credit {
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to("Lyrics from Unison", credit.song_url());
                ui.label("·");
                ui.hyperlink_to(&credit.display_name, credit.curator_url());
            });
        } else if l.source == "Kugou" {
            ui.hyperlink_to("Kugou · Better Lyrics", "https://docs.betterlyrics.org/docs/providers");
        } else if !l.source.is_empty() {
            ui.colored_label(muted, l.source);
        }
        // ScrollArea normally paints beyond its viewport by clip_rect_margin;
        // a focus fade must start at the actual clipping boundary.
        if fade_edges { ui.visuals_mut().clip_rect_margin = 0.; }
        if l.kind == "plain" {
            ui.label("Текст без синхронизации");
            let mut edges = [0.; 2];
            let scroll = ScrollArea::vertical()
                .id_salt(("plain", &l.track_id, now.attempt))
                .show(ui, |ui| {
                    for line in l.lines.iter() {
                        let response = ui.label(RichText::new(line.text()).size(if focus { 22. * scale } else { 18. }).color(ink));
                        if fade_edges { record_partial_lyric_edges(ui.clip_rect(), response.rect, &mut edges); }
                    }
                });
            if fade_edges { lyric_edges(ui, &scroll, rail_scale, bg, edges, in_dock); }
            return;
        }
        let follow = ui.id().with(("follow", &l.track_id, now.attempt));
        let current = ui.id().with(("active", &l.track_id, now.attempt));
        let clock = ui.input(|i| i.time);
        if ui.rect_contains_pointer(ui.available_rect_before_wrap())
            && ui.input(|i| i.raw_scroll_delta.y != 0.)
        {
            ui.data_mut(|d| {
                d.insert_temp(follow, clock + 4.);
                d.remove::<usize>(current);
            });
        }
        let paused = ui.data(|d| d.get_temp::<f64>(follow).unwrap_or_default() > clock);
        let edge = (ui.available_height() * 0.43).max(0.);
        let mut edges = [0.; 2];
        let scroll = ScrollArea::vertical()
            .id_salt(("lyrics", &l.track_id, now.attempt))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = if focus { 18. * scale } else { 16. };
                if focus { ui.set_max_width((ui.available_width() - 13.).max(40.)); }
                ui.add_space(if focus { 12. * scale } else { edge });
                let running = now.playing && !now.buffering;
                let id = ui.id().with(("lyrics-clock", &l.track_id, now.attempt));
                let time = ui.data_mut(|d| {
                    let state =
                        d.get_temp_mut_or_insert_with(id, || (now.position_ms, clock, running));
                    if state.0 != now.position_ms || state.2 != running {
                        *state = (now.position_ms, clock, running);
                    }
                    state.0 as f64 / 1000.
                        + if running {
                            (clock - state.1).clamp(0., 0.30)
                        } else {
                            0.
                        }
                });
                if running {
                    ui.ctx().request_repaint_after(Duration::from_millis(16));
                }
                let at = time + if running { 0.25 } else { 0. };
                for (i, line) in l.lines.iter().enumerate() {
                    let active = at >= line.start() && at < line.end();
                    let line_base = if at >= line.end() { hierarchy.past } else { hierarchy.future };
                    let emphasis = ui.ctx().animate_bool_with_time(
                        ui.id().with((&l.track_id, i)),
                        active,
                        0.15,
                    );
                    let mut job = eframe::egui::text::LayoutJob::default();
                    let mut append = |text: &str, color| {
                        job.append(
                            text,
                            0.,
                            TextFormat {
                                font_id: if focus {
                                    dock_font((if ui.available_width() >= 440. { 30. } else { 24. }) * scale, active)
                                } else if active { dock_font(25., true) } else { FontId::proportional(25.) },
                                color,
                                ..Default::default()
                            },
                        )
                    };
                    match line {
                        ym_lyrics::Line::Gap { .. } => append("• • •", hierarchy.word(line_base, ink, bg, 1., 0., emphasis)),
                        ym_lyrics::Line::Words { w, .. } => {
                            for word in w {
                                let sung = ((time - word.s + 0.08) / 0.16).clamp(0., 1.) as f32;
                                let done = ((time - word.e) / 0.18).clamp(0., 1.) as f32;
                                let color = hierarchy.word(line_base, ink, bg, sung, done, emphasis);
                                append(&word.x, color);
                            }
                        }
                    }
                    let response = ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        ui.add_space(12. * rail_scale);
                        ui.add(Label::new(job).wrap().sense(Sense::click()))
                    }).inner;
                    if fade_edges && !active {
                        record_partial_lyric_edges(ui.clip_rect(), response.rect, &mut edges);
                    }
                    if active {
                        let r = response.rect;
                        let mark = Rect::from_min_size(pos2(r.left() - 11. * rail_scale, r.top() + 2.),
                            vec2(3. * rail_scale, (r.height() - 4.).max(4.)));
                        ui.painter().rect_filled(mark, 2, accent);
                    }
                    if response.clicked() {
                        self.s.player.seek_displayed(now.attempt, (line.start() * 1000.) as i64, false)
                    }
                    if active {
                        if paused {
                            continue;
                        }
                        let id = current;
                        if ui.data_mut(|d| d.get_temp::<usize>(id)) != Some(i) {
                            response.scroll_to_me_animation(
                                Some(Align::Center),
                                style::ScrollAnimation::new(1150., emath::Rangef::new(0.18, 0.28)),
                            );
                            ui.data_mut(|d| d.insert_temp(id, i));
                        }
                    }
                }
                ui.add_space(edge);
            });
        if fade_edges { lyric_edges(ui, &scroll, rail_scale, bg, edges, in_dock); }
    }
    fn playing_cover(&mut self, ui: &mut Ui, now: &PlayerSnapshot, size: f32) -> Response {
        self.playing_cover_style(ui, now, size, false)
    }
    fn playing_cover_style(&mut self, ui: &mut Ui, now: &PlayerSnapshot, size: f32, focus: bool) -> Response {
        let target = if now.levels_wanted && now.playing && !now.buffering {
            now.level.clamp(0., 1.) as f32
        } else {
            0.
        };
        let dt = ui.input(|i| i.stable_dt.min(0.08));
        let pulse = ui.data_mut(|d| {
            let level = d.get_temp_mut_or_insert_with(Id::new("cover-envelope"), || 0_f32);
            let tau = if target > *level { 0.065 } else { 0.29 };
            *level += (target - *level) * (1. - (-dt / tau).exp());
            *level
        });
        if (pulse - target).abs() > 0.002 {
            ui.ctx().request_repaint();
        }
        let pad = if focus { 2. + size * 0.012 * (1. - pulse) } else { size * 0.023 * (1. - pulse) };
        ui.add_space(pad);
        let tile = size - 2. * pad;
        let radius = if focus { focus_cover_radius(tile) } else { cover_radius(tile) };
        let response = self.art.draw_rounded(ui, &now.cover_file, tile, self.p, radius);
        if self.s.settings.get_bool(K::CoverSpin) {
            // The focus tile's rim is inside its clip rect, following the image outline.
            let r = if focus { response.rect.shrink(1.5) } else { response.rect.expand(5.) };
            let radius = if focus { (radius as f32 - 1.5).max(1.) } else { radius as f32 + 5. };
            let painter = ui.painter();
            painter.rect_stroke(
                r,
                radius as u8,
                Stroke::new(if focus { 1_f32 } else { 1.5 }, self.p.accent.gamma_multiply(if focus { 0.35 } else { 0.65 })),
                StrokeKind::Middle,
            );
            if now.playing {
                // Follow the same rounded rectangle, including its straight sections.
                let side = r.width() - 2. * radius;
                let arc = radius * TAU / 4.;
                let point = |u: f32| {
                    let q = u.rem_euclid(1.) * 4.;
                    let angle = q.floor() * TAU / 4.;
                    let d = q.fract() * (side + arc);
                    let mut v = vec2(d.min(side) - side / 2., -side / 2.);
                    let a = (d - side).max(0.) / radius - TAU / 4.;
                    v += Vec2::angled(a) * radius;
                    r.center() + emath::Rot2::from_angle(angle) * v
                };
                let phase = self.motion.phase * 0.035;
                let path = (0..=48).map(|i| point(phase + i as f32 / 320.)).collect();
                painter.add(Shape::line(path, Stroke::new(if focus { 1.5_f32 } else { 2.5 }, self.p.accent)));
            }
        }
        ui.add_space(pad);
        response
    }
    pub fn playing(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 42.),
            Layout::left_to_right(Align::Center),
            |ui| {
                if icon(ui, "keyboard_arrow_down", "Назад") {
                    self.back()
                }
                ui.heading("Сейчас играет");
                if now.buffering {
                    ui.spinner();
                } else if ui.available_width() > 200. {
                    if now.codec == "S3" && now.error_text.is_empty() {
                        ui.colored_label(self.p.accent, "Заменено")
                            .on_hover_text(REPLACEMENT_TOOLTIP);
                    } else if now.codec != "S3" {
                        ui.weak(&now.codec);
                    }
                }
                if let Some(t) = &now.track {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.;
                        ui.spacing_mut().interact_size = vec2(40., 40.);
                        ui.spacing_mut().button_padding = vec2(0., 0.);
                        ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(20);
                        ui.visuals_mut().widgets.hovered.corner_radius = CornerRadius::same(20);
                        ui.visuals_mut().widgets.active.corner_radius = CornerRadius::same(20);
                        menu::menu_custom_button(
                            ui,
                            Button::new(symbol("more_horiz", 22.))
                                .min_size(vec2(40., 40.))
                                .fill(self.p.high)
                                .corner_radius(20),
                            |ui| {
                                ui.spacing_mut().interact_size = vec2(120., 30.);
                                ui.spacing_mut().button_padding = vec2(10., 4.);
                                self.context(ui, t);
                            },
                        )
                        .response
                        .on_hover_text("Действия с треком");
                        let liked = self.smoke || self.s.library.is_liked(&t.track_id);
                        if ui
                            .add_sized(
                                [40., 40.],
                                Button::new(heart(liked, 22.).color(if liked {
                                    self.p.on
                                } else {
                                    self.p.ink
                                }))
                                .fill(if liked { self.p.accent } else { self.p.high })
                                .corner_radius(20),
                            )
                            .on_hover_text(if liked {
                                "Убрать из любимых"
                            } else {
                                "Нравится"
                            })
                            .clicked()
                        {
                            self.s.library.toggle_like(t.clone());
                        }
                    });
                }
            },
        );
        let size = (ui.available_height() - 164.)
            .min(ui.available_width() * 0.75)
            .max(64.);
        self.request_cover(cover_target(size, ui.ctx().pixels_per_point(), ui.input(|i| i.max_texture_side)));
        ui.vertical_centered(|ui| {
            self.playing_cover(ui, now, size);
            if let Some(t) = &now.track {
                ui.add(Label::new(RichText::new(&t.title).size(27.).strong()).truncate())
                    .on_hover_text(&t.title);
                if t.artist_refs.len() > 1 {
                    menu::menu_custom_button(ui, Button::new(&t.artists).truncate(), |ui| {
                        for a in &t.artist_refs {
                            if ui.button(&a.name).clicked() {
                                self.artist(a.id.clone());
                                ui.close_menu();
                            }
                        }
                    }).response.on_hover_text(&t.artists);
                } else if let Some(a) = t.artist_refs.first() {
                    if ui.add(Label::new(RichText::new(&t.artists).color(self.p.accent))
                        .truncate().sense(Sense::click())).on_hover_text(&t.artists).clicked() {
                        self.artist(a.id.clone());
                    }
                } else {
                    ui.add(Label::new(&t.artists).truncate());
                }
                if !t.album_id.is_empty()
                    && ui
                        .add(
                            Label::new(RichText::new(&t.album).color(self.p.muted))
                                .truncate()
                                .sense(Sense::click()),
                        )
                        .on_hover_text("Открыть альбом")
                        .clicked()
                {
                    self.album(t.album_id.clone());
                }
            }
            if now.track.is_none() {
                if ui.button("Запустить мою волну").clicked() {
                    self.start_wave();
                }
                return;
            }
            if !now.error_text.is_empty() {
                ui.colored_label(self.p.ink, &now.error_text);
                if ui.button("Повторить воспроизведение").clicked() { self.s.player.play(); }
            }
            ui.weak(format!(
                "{} / {}",
                clock(now.position_ms),
                clock(now.duration_ms)
            ));
        });
    }
}

#[test]
fn orbit_spacing() {
    let ps = orbit(Rect::from_min_size(Pos2::ZERO, vec2(840., 410.)), 21);
    for pair in ps.windows(2) {
        assert!(pair[0].distance(pair[1]) > 86.)
    }
}
