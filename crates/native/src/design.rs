use eframe::egui::*;
use std::{collections::HashMap, sync::LazyLock};
use ym_platform::{SettingKey as K, SettingsStore};

pub fn moon_icon() -> IconData {
    let image = image::load_from_memory(include_bytes!("../../../assets/mark.png"))
        .expect("Lunavo icon")
        .into_rgba8();
    IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}
/// Lunavo desktop house style. Semantic colors may change with the artwork;
/// silhouette, spacing and original pictograms stay the same.
pub const CARD_RADIUS: u8 = 24;
pub const ROW_RADIUS: u8 = 18;
pub const PILL_RADIUS: u8 = 36;
pub const TRACK_ROW_HEIGHT: f32 = 62.;
pub const TRACK_ART_SIZE: f32 = 52.;

pub fn fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    // Use the system typeface on Windows, without redistributing Microsoft fonts.
    #[cfg(windows)]
    if let Some(data) = std::env::var_os("WINDIR").and_then(|dir| {
        std::fs::read(std::path::PathBuf::from(dir).join("Fonts").join("segoeui.ttf")).ok()
    }) {
        fonts.font_data.insert("Lunavo UI".into(), FontData::from_owned(data).into());
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "Lunavo UI".into());
    }
    // Metadata keeps its own weight without changing the type of the rest of the app.
    // Installed system fonts only; no platform font is copied into the distribution.
    let dock_regular = fonts.families[&FontFamily::Proportional].clone();
    #[cfg(target_os = "macos")]
    let dock_regular = {
        let mut faces = dock_regular;
        if let Ok(data) = std::fs::read("/System/Library/Fonts/Supplemental/Arial.ttf") {
            fonts.font_data.insert("Lunavo Dock Regular".into(), FontData::from_owned(data).into());
            faces.insert(0, "Lunavo Dock Regular".into());
        }
        faces
    };
    let dock_title = dock_regular.clone();
    #[cfg(any(windows, target_os = "macos"))]
    let dock_title = {
        let mut faces = dock_title;
        #[cfg(windows)]
        let face = std::env::var_os("WINDIR").and_then(|dir| {
            std::fs::read(std::path::PathBuf::from(dir).join("Fonts").join("seguisb.ttf")).ok()
        });
        #[cfg(target_os = "macos")]
        let face = std::fs::read("/System/Library/Fonts/Supplemental/Arial Bold.ttf").ok();
        if let Some(data) = face {
            fonts.font_data.insert("Lunavo Dock Title".into(), FontData::from_owned(data).into());
            faces.insert(0, "Lunavo Dock Title".into());
        }
        faces
    };
    fonts.families.insert(FontFamily::Name("dock-regular".into()), dock_regular);
    fonts.families.insert(FontFamily::Name("dock-title".into()), dock_title);
    fonts.font_data.insert(
        "Lunavo Symbols".into(),
        FontData::from_static(include_bytes!("../../../assets/style/LunavoSymbols.ttf")).into(),
    );
    fonts.families.insert(FontFamily::Name("icons".into()), vec!["Lunavo Symbols".into()]);
    ctx.style_mut(|s| s.interaction.tooltip_delay = 0.2);
    ctx.set_fonts(fonts);
}
pub fn dock_font(size: f32, title: bool) -> FontId {
    FontId::new(size, FontFamily::Name(if title { "dock-title" } else { "dock-regular" }.into()))
}

pub fn symbol(name: &str, size: f32) -> RichText {
    static ICONS: LazyLock<HashMap<String, u32>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../../assets/style/icons.json")).unwrap()
    });
    RichText::new(
        ICONS
            .get(name)
            .copied()
            .and_then(char::from_u32)
            .unwrap_or_else(|| char::from_u32(ICONS["error"]).unwrap_or('?')),
    )
    .font(FontId::new(size, FontFamily::Name("icons".into())))
}
pub fn heart(liked: bool, size: f32) -> RichText {
    if liked {
        symbol("favorite_fill", size)
    } else {
        symbol("favorite", size)
    }
}
pub fn icon(ui: &mut Ui, name: &str, hint: &str) -> bool {
    icon_scaled(ui, name, hint, 1.)
}
pub fn icon_scaled(ui: &mut Ui, name: &str, hint: &str, scale: f32) -> bool {
    if matches!(name, "skip_previous" | "skip_next") {
        let (r, response) = ui.allocate_exact_size(Vec2::splat(32. * scale), Sense::click());
        let c = r.center();
        let dir = if name == "skip_previous" { -1. } else { 1. };
        let color = ui.visuals().text_color();
        if response.hovered() || response.has_focus() {
            ui.painter()
                .circle_filled(c, 16. * scale, color.gamma_multiply(0.14));
        }
        ui.painter().add(Shape::convex_polygon(
            vec![
                c + vec2(-6. * dir, -7.) * scale,
                c + vec2(4. * dir, 0.) * scale,
                c + vec2(-6. * dir, 7.) * scale,
            ],
            color,
            Stroke::NONE,
        ));
        ui.painter().rect_filled(
            Rect::from_center_size(c + vec2(6. * dir, 0.) * scale, vec2(2.5, 14.) * scale),
            1.,
            color,
        );
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, hint));
        return response.on_hover_text(hint).clicked();
    }
    let response = ui.add_sized(Vec2::splat(32. * scale), Button::new(symbol(name, 21. * scale)).frame(false));
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, hint));
    response.on_hover_text(hint).clicked()
}

pub fn toggle_icon(ui: &mut Ui, name: &str, hint: &str, selected: bool) -> bool {
    toggle_icon_scaled(ui, name, hint, selected, 1.)
}
pub fn toggle_icon_scaled(ui: &mut Ui, name: &str, hint: &str, selected: bool, scale: f32) -> bool {
    ui.add_sized(
        Vec2::splat(32. * scale),
        Button::new(symbol(name, 21. * scale))
            .frame(selected)
            .corner_radius((16. * scale) as u8)
            .stroke(Stroke::NONE)
            .selected(selected),
    )
    .on_hover_text(hint)
    .clicked()
}

#[derive(Default, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub high: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on: Color32,
    pub soft: Color32,
    pub strong: Color32,
    pub third: Color32,
    pub on_third: Color32,
}
impl Palette {
    pub fn apply(ctx: &Context, settings: &SettingsStore, seed: Option<u32>) -> Self {
        let dark = match settings.get_str(K::ThemeMode).as_str() {
            "light" => false,
            "system" => ctx.input(|i| i.raw.system_theme) != Some(Theme::Light),
            _ => true,
        };
        let custom = ym_theme::parse_color(&settings.get_str(K::CustomSeed)).unwrap_or(0xff9c4dff);
        let seed = seed
            .filter(|_| settings.get_bool(K::AccentFromCover))
            .unwrap_or(custom);
        let variant =
            ym_theme::Variant::from_name(&settings.get_str(K::SchemeVariant)).unwrap_or_default();
        let scheme = ym_theme::build_scheme(seed, dark, variant, 0.);
        let c = |name: &str| {
            let [_, r, g, b] = scheme.colors[name].to_be_bytes();
            Color32::from_rgb(r, g, b)
        };
        let p = Self {
            bg: c("surface"),
            panel: c("surfaceContainer"),
            high: c("surfaceContainerHigh"),
            ink: c("onSurface"),
            muted: c("onSurfaceVariant"),
            accent: c("primary"),
            on: c("onPrimary"),
            soft: c("surfaceContainerHighest"),
            strong: c("onSurface"),
            third: c("tertiary"),
            on_third: c("onTertiary"),
        };
        let mut style = Style::default();
        let mut v = if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = p.panel;
        v.window_fill = p.panel;
        v.extreme_bg_color = p.bg;
        v.faint_bg_color = p.high;
        v.selection.bg_fill = p.accent;
        v.selection.stroke = Stroke::new(1f32, p.on);
        v.hyperlink_color = p.accent;
        v.slider_trailing_fill = true;
        v.widgets.noninteractive.fg_stroke.color = p.ink;
        v.widgets.noninteractive.bg_stroke = Stroke::NONE;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = ROW_RADIUS.into();
            w.expansion = 0.;
            w.bg_stroke = Stroke::NONE;
            w.bg_fill = p.high;
            w.weak_bg_fill = p.high;
            w.fg_stroke.color = p.ink;
        }
        v.widgets.hovered.weak_bg_fill = p.soft;
        v.widgets.hovered.fg_stroke.color = p.strong;
        v.window_corner_radius = CARD_RADIUS.into();
        v.menu_corner_radius = ROW_RADIUS.into();
        style.visuals = v;
        style.interaction.tooltip_delay = 0.2;
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(12., 7.);
        style.spacing.interact_size.y = 34.;
        for t in [TextStyle::Body, TextStyle::Button] {
            style.text_styles.insert(t, FontId::proportional(15.));
        }
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(28.));
        ctx.set_style(style);
        p
    }
}

/// The sidebar has one navigation treatment: quiet when idle, themed when
/// selected, and a contrasting focus ring. Never delegate it to egui's
/// default selected-button paint, which has a different visual vocabulary.
pub struct NavRow {
    pub select: Response,
    pub delete: Option<Response>,
}

fn ellipsized(ui: &Ui, rect: Rect, label: &str, font: FontId, ink: Color32) {
    if rect.width() <= 0. { return; }
    let mut job = text::LayoutJob::simple(label.to_owned(), font, ink, rect.width());
    job.break_on_newline = false;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).galley(
        pos2(rect.left(), rect.center().y - galley.size().y / 2.), galley, ink,
    );
}

// A small outline in the same stroke language as the existing transport
// and navigation glyphs. It means delete, not close or a generic menu.
fn trash_glyph(ui: &Ui, center: Pos2, ink: Color32) {
    let p = |x, y| center + vec2(x, y);
    let pen = Stroke::new(1.5_f32, ink);
    let paint = ui.painter();
    paint.line_segment([p(-7., -4.), p(7., -4.)], pen);
    paint.line_segment([p(-2.5, -4.), p(-2.5, -7.)], pen);
    paint.line_segment([p(-2.5, -7.), p(2.5, -7.)], pen);
    paint.line_segment([p(2.5, -7.), p(2.5, -4.)], pen);
    paint.add(Shape::line(vec![p(-5., -4.), p(-4., 7.), p(4., 7.), p(5., -4.)], pen));
    paint.line_segment([p(-1.5, -1.), p(-1.5, 4.)], pen);
    paint.line_segment([p(1.5, -1.), p(1.5, 4.)], pen);
}

pub fn nav_row(
    ui: &mut Ui, p: Palette, glyph: &str, label: &str,
    active: bool, icon_only: bool, editable: bool,
) -> NavRow {
    let (rect, group) = ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::hover());
    let action_rect = (editable && !icon_only && rect.width() >= 116.).then(|| {
        Rect::from_center_size(rect.right_center() - vec2(22., 0.), Vec2::splat(32.))
    });
    let text_right = action_rect.map_or(rect.right(), |r| r.left() - 3.);
    let select_rect = Rect::from_min_max(rect.min, pos2(text_right, rect.bottom()));
    let select = ui.interact(select_rect, group.id.with("select"), Sense::click());
    let delete = action_rect.map(|r| ui.interact(r, group.id.with("delete"), Sense::click()));
    let hover = group.hovered() || select.hovered() || delete.as_ref().is_some_and(Response::hovered);
    let ink = if active { p.on } else { p.ink };
    if active || hover {
        ui.painter().rect_filled(rect, ROW_RADIUS, if active { p.accent } else { p.high });
    }
    let center = pos2(rect.left() + if icon_only { rect.width() / 2. } else { 23. }, rect.center().y);
    ui.painter().text(center, Align2::CENTER_CENTER, symbol(glyph, 21.).text(),
        FontId::new(21., FontFamily::Name("icons".into())), ink);
    if !icon_only {
        ellipsized(ui, Rect::from_min_max(pos2(center.x + 24., rect.top()),
            pos2((text_right - 8.).max(center.x + 24.), rect.bottom())),
            label, FontId::proportional(15.), ink);
    }
    if select.has_focus() {
        ui.painter().rect_stroke(rect, ROW_RADIUS, Stroke::new(1.5_f32, if active { p.on } else { p.accent }), StrokeKind::Inside);
    }
    select.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, label));
    let delete = delete.map(|r| {
        if active || hover || r.has_focus() {
            if r.hovered() || r.has_focus() {
                ui.painter().rect_filled(r.rect, 16, if active { p.on.gamma_multiply(0.13) } else { p.soft });
            }
            trash_glyph(ui, r.rect.center(), if active { p.on } else { p.muted });
            if r.has_focus() {
                ui.painter().rect_stroke(r.rect, 16, Stroke::new(1.5_f32, if active { p.on } else { p.accent }), StrokeKind::Inside);
            }
        }
        let hint = format!("Удалить плейлист «{label}»…");
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &hint));
        r.on_hover_text(hint).on_hover_cursor(CursorIcon::PointingHand)
    });
    NavRow { select: select.on_hover_text(label).on_hover_cursor(CursorIcon::PointingHand), delete }
}

/// There is one destructive playlist action. Open the existing confirmation
/// directly instead of inserting an unnecessary default-looking popup.
pub fn playlist_heading(ui: &mut Ui, p: Palette, title: &str, editable: bool) -> Option<Response> {
    let width = ui.available_width();
    let action_width = 184_f32.min(width);
    let inline = editable && width >= 300.;
    let (header, row) = ui.allocate_exact_size(vec2(width, 42.), Sense::hover());
    let right = if inline { header.right() - action_width - 12. } else { header.right() };
    let title_rect = Rect::from_min_max(header.min, pos2(right.max(header.left()), header.bottom()));
    ellipsized(ui, title_rect, title, FontId::proportional(28.), p.ink);
    let response = ui.interact(title_rect, row.id.with("title"), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, title));
    response.on_hover_text(title);
    if !editable { return None; }
    let rect = if inline {
        Rect::from_center_size(header.right_center() - vec2(action_width / 2., 0.), vec2(action_width, 36.))
    } else {
        let (row, _) = ui.allocate_exact_size(vec2(width, 36.), Sense::hover());
        Rect::from_min_size(row.right_top() - vec2(action_width, 0.), vec2(action_width, 36.))
    };
    let response = ui.interact(rect, row.id.with("playlist-delete"), Sense::click());
    ui.painter().rect_filled(rect, ROW_RADIUS, if response.hovered() { p.soft } else { p.high });
    let center = pos2(rect.left() + 21., rect.center().y);
    trash_glyph(ui, center, p.ink);
    let label = "Удалить плейлист…";
    ellipsized(ui, Rect::from_min_max(pos2(center.x + 16., rect.top()), pos2((rect.right() - 10.).max(center.x + 16.), rect.bottom())),
        label, FontId::proportional(14.), p.ink);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, ROW_RADIUS, Stroke::new(1.5_f32, p.accent), StrokeKind::Inside);
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    Some(response.on_hover_text(label).on_hover_cursor(CursorIcon::PointingHand))
}

pub fn bloom(ui: &mut Ui, center: Pos2, r: f32, color: Color32, phase: f32) {
    let points = (0..128)
        .map(|i| {
            let a = i as f32 * std::f32::consts::TAU / 128.;
            center + Vec2::angled(a) * r * (0.952 + 0.048 * (a * 8. + phase).cos())
        })
        .collect();
    ui.painter()
        .add(Shape::convex_polygon(points, color, Stroke::NONE));
}
pub fn play_button_scaled(ui: &mut Ui, playing: bool, p: Palette, scale: f32) -> bool {
    let (rect, res) = ui.allocate_exact_size(Vec2::splat(46. * scale), Sense::click());
    ui.painter().circle_filled(rect.center(), (if res.hovered() { 24. } else { 22. }) * scale, p.accent);
    let c = rect.center();
    if playing {
        for dx in [-4., 4.] {
            ui.painter().rect_filled(
                Rect::from_center_size(c + vec2(dx, 0.) * scale, vec2(4.5, 16.) * scale),
                2.,
                p.on,
            );
        }
    } else {
        ui.painter().add(Shape::convex_polygon(
            vec![c + vec2(-5., -9.) * scale, c + vec2(9., 0.) * scale, c + vec2(-5., 9.) * scale],
            p.on,
            Stroke::NONE,
        ));
    }
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, if playing { "Пауза" } else { "Пуск" }));
    if res.has_focus() {
        ui.painter().circle_stroke(c, 24. * scale, Stroke::new(1.5_f32, p.ink));
    }
    res.on_hover_text("Пуск / пауза").clicked()
}

/// Request artwork in physical pixels, not egui logical points. Keep list/compact views at 400px.
pub fn cover_target(size: f32, pixels_per_point: f32, gpu_limit: usize) -> u32 {
    let physical = size * pixels_per_point;
    (if physical > 2000. { 4096 } else if physical > 1000. { 2000 } else { 1000 })
        .min(gpu_limit as u32).max(1)
}

pub fn cover_radius(size: f32) -> u8 {
    (size * 0.20).clamp(4., 90.) as u8
}
type Artwork = (String, bool, Option<(ColorImage, u32, Option<ColorImage>)>);
// The texture and transition meshes use rectangular clip regions. Cover only
// the four areas outside the central panel's rounded outline.
pub fn mask_corners(ui: &Ui, rect: Rect, r: f32, color: Color32) {
    let mut mesh = Mesh::default();
    for (corner, sx, sy) in [
        (rect.left_top(), 1., 1.),
        (rect.right_top(), -1., 1.),
        (rect.left_bottom(), 1., -1.),
        (rect.right_bottom(), -1., -1.),
    ] {
        let first = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, color);
        for i in 0..=24 {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / 24.;
            mesh.colored_vertex(
                corner + vec2(sx * (1. - a.cos()), sy * (1. - a.sin())) * r,
                color,
            );
            if i > 0 {
                mesh.add_triangle(first, first + i, first + i + 1);
            }
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}
#[derive(Clone, Default)]
pub struct Backdrop {
    image: Option<TextureHandle>,
    blur: Option<TextureHandle>,
}
fn cover_tile(decoded: image::DynamicImage, dim: u32) -> image::RgbaImage {
    let (w, h) = (decoded.width(), decoded.height());
    let side = w.min(h);
    let crop = decoded.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    if side > dim {
        crop.resize_exact(dim, dim, image::imageops::FilterType::Lanczos3).to_rgba8()
    } else {
        crop.into_rgba8()
    }
}
fn blurred_tile(img: &image::RgbaImage) -> ColorImage {
    let thumb = image::imageops::resize(img, 32, 32, image::imageops::FilterType::Triangle);
    let blurred = image::imageops::blur(&thumb, 4.);
    ColorImage::from_rgba_unmultiplied([32, 32], &blurred)
}

pub struct Art {
    background: Backdrop,
    client: reqwest::Client,
    pending: HashMap<String, tokio::task::AbortHandle>,
    recent: std::collections::VecDeque<String>,
    slots: std::sync::Arc<tokio::sync::Semaphore>,
    main_slots: std::sync::Arc<tokio::sync::Semaphore>,
    textures: HashMap<String, Option<TextureHandle>>,
    tx: std::sync::mpsc::Sender<Artwork>,
    rx: std::sync::mpsc::Receiver<Artwork>,
    pub current: String,
    source: String,
    background_source: String,
    preview: Option<TextureHandle>,
    texture_limit: u32,
    pub seed: Option<u32>,
}
impl Default for Art {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self {
            client: reqwest::Client::new(),
            pending: HashMap::new(),
            recent: Default::default(),
            slots: std::sync::Arc::new(tokio::sync::Semaphore::new(4)),
            main_slots: std::sync::Arc::new(tokio::sync::Semaphore::new(1)),
            textures: HashMap::new(),
            background: Default::default(),
            tx,
            rx,
            current: String::new(),
            source: String::new(),
            background_source: String::new(),
            preview: None,
            texture_limit: 2048,
            seed: None,
        }
    }
}
impl Art {
    pub fn backdrop(&self) -> Backdrop { self.background.clone() }
    pub fn update(&mut self, ctx: &Context, path: &str, source: &str) -> bool {
        self.texture_limit = ctx.input(|i| i.max_texture_side).clamp(1, 4096) as u32;
        let mut changed = false;
        if path != self.current || source != self.source {
            let same = !source.is_empty() && source == self.source;
            if let Some(job) = self.pending.remove(&self.current) { job.abort(); }
            let old = self.textures.remove(&self.current).flatten();
            self.preview = if same {
                old.or(self.preview.take())
            } else {
                self.textures.get(source).and_then(|t| t.clone())
            };
            self.current = path.into();
            self.source = source.into();
            if path.is_empty() {
                if !same {
                    self.seed = None;
                    self.background = Backdrop::default();
                    self.background_source.clear();
                    changed = true;
                }
            } else {
                // The old complete backdrop may transition, but only the same cover's preview can fill the new tile.
                self.load(path, !path.starts_with("https://"))
            }
        }
        for (key, main, image) in self.rx.try_iter() {
            // A thumbnail can arrive after this track became the main cover, or vice versa.
            if main != (key == self.current) || !self.textures.contains_key(&key) { continue; }
            self.pending.remove(&key);
            let (tex, seed, blur) = match image {
                Some((data, seed, blur)) => (
                    Some(ctx.load_texture(&key, data, TextureOptions::LINEAR)),
                    Some(seed),
                    if main { blur.map(|b| ctx.load_texture("backdrop", b, TextureOptions::LINEAR)) } else { None },
                ),
                None => (None, None, None),
            };
            if main {
                let same = !self.source.is_empty() && self.background_source == self.source && self.background.image.is_some();
                if tex.is_some() {
                    self.preview = None;
                    if !same { self.seed = seed; changed = true; }
                    self.background = Backdrop { image: tex.clone(), blur };
                    self.background_source = self.source.clone();
                } else if !same {
                    self.seed = None;
                    self.background = Backdrop::default();
                    self.background_source.clear();
                    changed = true;
                }
            }
            self.textures.insert(key, tex);
        }
        changed
    }
    fn load(&mut self, key: &str, local: bool) {
        self.textures.insert(key.into(), None);
        let current = key == self.current;
        let dim = if local || current { self.texture_limit } else { 192 };
        let tx = self.tx.clone();
        let key = key.to_string();
        let client = self.client.clone();
        let slots = if current { self.main_slots.clone() } else { self.slots.clone() };
        let id = key.clone();
        let task = tokio::spawn(async move {
            let Ok(slot) = slots.acquire_owned().await else { return };
            let fetch = async {
                if local {
                    if tokio::fs::metadata(&key).await.ok()?.len() > 16_000_000 { return None; }
                    return tokio::fs::read(&key).await.ok();
                }
                let url = reqwest::Url::parse(&key).ok()?;
                if url.scheme() != "https" || !url.host_str().is_some_and(|host| host.ends_with(".yandex.net") || host.ends_with(".yandex.ru")) {
                    return None;
                }
                let mut resp = client
                    .get(url)
                    .timeout(std::time::Duration::from_secs(8))
                    .send()
                    .await
                    .ok()?
                    .error_for_status()
                    .ok()?;
                let mut data = vec![];
                while let Some(chunk) = resp.chunk().await.ok()? {
                    if data.len() + chunk.len() > 8_000_000 {
                        return None;
                    }
                    data.extend_from_slice(&chunk)
                }
                Some(data)
            }
            .await;
            let data = tokio::task::spawn_blocking(move || {
                let _slot = slot;
                let bytes = fetch?;
                let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                    .with_guessed_format()
                    .ok()?;
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(4096);
                limits.max_image_height = Some(4096);
                limits.max_alloc = Some(128 * 1024 * 1024);
                reader.limits(limits);
                let main = local || current;
                let decoded = reader.decode().ok()?;
                let img = cover_tile(decoded, dim);
                let seed = if main {
                    ym_theme::seed_from_rgba(&img)
                } else {
                    0
                };
                Some((
                    ColorImage::from_rgba_unmultiplied(
                        [img.width() as usize, img.height() as usize],
                        &img,
                    ),
                    seed,
                    main.then(|| blurred_tile(&img)),
                ))
            })
            .await
            .ok()
            .flatten();
            let _ = tx.send((key, current, data));
        });
        if let Some(old) = self.pending.insert(id, task.abort_handle()) {
            old.abort();
        }
    }

    fn thumbnail_texture(&mut self,key:&str)->Option<&TextureHandle> {
            if key != self.current && key.starts_with("https://") {
                let entry = self
                    .recent
                    .iter()
                    .position(|k| k == key)
                    .and_then(|i| self.recent.remove(i))
                    .unwrap_or_else(|| key.to_owned());
                self.recent.push_back(entry);
                if self.recent.len() > 48 {
                    if let Some(old) = self.recent.pop_front() {
                        if old != self.current {
                            if let Some(job) = self.pending.remove(&old) {
                                job.abort();
                            }
                            self.textures.remove(&old);
                        }
                    }
                }
                if !self.textures.contains_key(key) {
                    self.load(key, false);
                }
            }
        self.textures.get(key).and_then(|t|t.as_ref()).or_else(||if key==self.current{self.preview.as_ref()}else{None})
    }

    /// Same guarded thumbnail cache, but avatar has no own click target or music-note placeholder.
    pub fn paint_avatar_at(&mut self,ui:&Ui,key:&str,rect:Rect)->bool {
        if !ui.is_rect_visible(rect) || !trusted_avatar(key) { return false; }
        if let Some(tex)=self.thumbnail_texture(key) {
            Image::new(tex).corner_radius((rect.width()/2.).round() as u8).paint_at(ui,rect);
            true
        }else{false}
    }

    pub fn draw(&mut self, ui: &mut Ui, key: &str, size: f32, p: Palette) -> Response {
        self.draw_rounded(ui, key, size, p, cover_radius(size))
    }

    pub fn draw_rounded(&mut self, ui: &mut Ui, key: &str, size: f32, p: Palette, radius: u8) -> Response {
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        if ui.is_rect_visible(rect) {
            let tex=self.thumbnail_texture(key);
            if let Some(tex) = tex {
                // paint_at uses the entire allocated rect, including when a tiny preview is being upgraded.
                Image::new(tex).corner_radius(radius).paint_at(ui, rect);
            } else if size > 110. {
                let c = rect.center();
                let paint = ui.painter();
                paint.rect_filled(rect, radius, p.soft);
                let rim = size * 0.445;
                paint.circle_filled(c, rim, Color32::from_rgb(28, 26, 32));
                for j in 0..28 {
                    let r = rim * (0.39 + j as f32 * 0.021);
                    paint.circle_stroke(
                        c,
                        r,
                        Stroke::new(
                            1_f32,
                            Color32::from_white_alpha(if j % 7 == 0 { 35 } else { 12 }),
                        ),
                    );
                }
                for angle in [0.82_f32, 0.82 + std::f32::consts::PI] {
                    for j in -18_i32..=18 {
                        let dir = Vec2::angled(angle + j as f32 * 0.014);
                        paint.line_segment(
                            [c + dir * rim * 0.39, c + dir * rim * 0.97],
                            Stroke::new(
                                size * 0.004,
                                Color32::from_white_alpha((19 - j.abs()) as u8),
                            ),
                        );
                    }
                }
                paint.circle_filled(c, rim * 0.36, p.accent);
                paint.circle_filled(c, rim * 0.10, p.on);
                paint.circle_filled(c, rim * 0.045, p.soft);
            } else {
                ui.painter().rect_filled(rect, radius, p.soft);
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "♪",
                    FontId::proportional(size * 0.48),
                    p.strong,
                );
            }
        }
        r
    }
}

#[derive(Default)]
pub struct Motion {
    started: Option<std::time::Instant>,
    pub prior: Palette,
    prior_art: Backdrop,
    direction: i32,
    pub phase: f32,
    pub system: Option<Theme>,
    pub wheel_at: f64,
}
impl Motion {
    pub fn begin(&mut self, prior: Palette, direction: i32, prior_art: Backdrop) {
        self.started = Some(std::time::Instant::now());
        self.prior = prior;
        self.prior_art = prior_art;
        self.direction = direction;
    }
    pub fn release_finished_art(&mut self) {
        if self.progress() >= 1. { self.prior_art = Backdrop::default(); }
    }
    pub fn progress(&self) -> f32 {
        let t = self
            .started
            .map(|s| (s.elapsed().as_secs_f32() / 0.76).min(1.))
            .unwrap_or(1.);
        t * t * (3. - 2. * t)
    }
}
fn reveal(mode: &str, t: f32, x: f32, y: f32) -> f32 {
    if t <= 0. || t >= 1. {
        return t;
    }
    let d = match mode {
        "wipe" => x,
        "ripple" => {
            let v = vec2(x - 0.5, y - 0.5);
            v.length() * (1.3 + 0.07 * (v.angle() * 10.).sin())
        }
        "liquid" => {
            0.14 + x * 0.72 + 0.09 * (y * 7. + t * 4.).sin() + 0.04 * (y * 13. - t * 6.).cos()
        }
        _ => return t,
    };
    ((t * 1.25 - d) / 0.25).clamp(0., 1.)
}

impl Art {
    pub fn paint_background(
        &self,
        ui: &Ui,
        rect: Rect,
        p: Palette,
        st: &SettingsStore,
        m: &Motion,
    ) {
        let mode = st.get_str(K::BackdropMode);
        let change = st.get_str(K::TrackTransition);
        let blur = st.get_f64(K::NowPlayingBlur).clamp(0., 1.) as f32;
        let phase = m.phase * 0.33;
        let drift = st.get_f64(K::NowPlayingDrift).clamp(0., 1.) as f32;
        let offset = vec2(phase.sin(), (phase * 0.73).cos()) * (0.1 * drift);
        let progress = m.progress();
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let mut mesh = Mesh::default();
        const N: u32 = 32;
        for row in 0..=N {
            for col in 0..=N {
                let x = col as f32 / N as f32;
                let y = row as f32 / N as f32;
                let uv = vec2(x, y);
                let a = (uv - vec2(0.18, 0.12) - offset).length();
                let b = (uv - vec2(0.84, 0.81) + offset).length();
                let (l, r) = match mode.as_str() {
                    "palette" => (0.62 * (1. - x) * (1. - y * 0.5), 0.55 * x * y),
                    "blobs" => {
                        let softness = 9. - blur * 7.;
                        (
                            (1.1 - a * softness).clamp(0., 1.),
                            (1.05 - b * softness).clamp(0., 1.),
                        )
                    }
                    _ => ((1. - a).max(0.) * 0.49, (1. - b).max(0.) * 0.46),
                };
                let edge = (x.min(1. - x) * rect.width()).min(y.min(1. - y) * rect.height());
                let fade = (edge / 46.).clamp(0., 1.);
                let color =
                    p.bg.lerp_to_gamma(p.third, l)
                        .lerp_to_gamma(p.accent, r)
                        .lerp_to_gamma(p.bg, 1. - fade);
                let i = row * (N + 1) + col;
                mesh.colored_vertex(rect.min + rect.size() * uv, color);
                if col < N && row < N {
                    mesh.add_triangle(i, i + 1, i + N + 1);
                    mesh.add_triangle(i + 1, i + N + 2, i + N + 1);
                }
            }
        }
        painter.add(Shape::mesh(mesh));
        let full = rect.height() > 120.;
        let image_rect = if full {
            Rect::from_center_size(
                rect.center() + rect.size() * offset * 0.6,
                Vec2::splat(rect.width().max(rect.height()) * 1.16),
            )
        } else {
            rect
        };
        if mode != "palette" {
            if let Some(tex) = &self.background.image {
                let alpha = if mode == "blobs" { 0.24 } else { 0.95 };
                let paint = |texture: &TextureHandle, opacity: f32| {
                    painter.image(
                        texture.id(),
                        image_rect,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE.gamma_multiply(opacity),
                    );
                };
                if blur < 1. {
                    paint(tex, (1. - blur) * alpha);
                }
                if let Some(soft) = &self.background.blur {
                    paint(soft, blur * alpha);
                }
            }
        }
        if mode == "glass" {
            let mut k = 317u32;
            for _ in 0..(rect.area() / 76.).min(9500.) as usize {
                k = k.wrapping_mul(1664525).wrapping_add(1013904223);
                let uv = vec2((k >> 16) as f32, (k & 65535) as f32) / 65535.;
                painter.circle_filled(
                    rect.min + rect.size() * uv,
                    0.72,
                    p.ink.gamma_multiply(0.13),
                );
            }
        }
        if full {
            painter.rect_filled(rect, 0, p.bg.gamma_multiply(0.67));
        }
        if progress < 1. {
            let mut cover = Mesh::default();
            for row in 0..=N {
                for col in 0..=N {
                    let x = col as f32 / N as f32;
                    let y = row as f32 / N as f32;
                    let mix = reveal(
                        &change,
                        progress,
                        if m.direction < 0 { 1. - x } else { x },
                        y,
                    );
                    let i = row * (N + 1) + col;
                    cover.colored_vertex(
                        rect.min + rect.size() * vec2(x, y),
                        m.prior
                            .bg
                            .lerp_to_gamma(m.prior.accent, 0.15 + 0.19 * y)
                            .gamma_multiply(1. - mix),
                    );
                    if col < N && row < N {
                        cover.add_triangle(i, i + 1, i + N + 1);
                        cover.add_triangle(i + 1, i + N + 2, i + N + 1);
                    }
                }
            }
            painter.add(Shape::mesh(cover));
            if mode != "palette" {
                let alpha = if mode == "blobs" { 0.24 } else { 0.95 } * if full { 0.33 } else { 1. };
                let paint_old = |texture: &TextureHandle, opacity: f32| {
                    if opacity <= 0. { return; }
                    let mut old = Mesh::with_texture(texture.id());
                    for row in 0..=N {
                        for col in 0..=N {
                            let x = col as f32 / N as f32;
                            let y = row as f32 / N as f32;
                            let pos = rect.min + rect.size() * vec2(x, y);
                            let uv = (pos - image_rect.min) / image_rect.size();
                            let mix = reveal(&change, progress, if m.direction < 0 { 1. - x } else { x }, y);
                            old.vertices.push(epaint::Vertex {
                                pos,
                                uv: pos2(uv.x, uv.y),
                                color: Color32::WHITE.gamma_multiply((1. - mix) * opacity),
                            });
                            let i = row * (N + 1) + col;
                            if col < N && row < N {
                                old.add_triangle(i, i + 1, i + N + 1);
                                old.add_triangle(i + 1, i + N + 2, i + N + 1);
                            }
                        }
                    }
                    painter.add(Shape::mesh(old));
                };
                if let Some(tex) = &m.prior_art.image { paint_old(tex, alpha * (1. - blur)); }
                if let Some(soft) = &m.prior_art.blur { paint_old(soft, alpha * blur); }
            }
            ui.ctx().request_repaint();
        }
    }
}
#[test]
fn old_cover_is_released_even_when_a_late_result_arrives() {
    let ctx = Context::default();
    let mut art = Art::default();
    art.current = "previous".into();
    art.source = "previous-source".into();
    art.textures.insert(art.current.clone(), None);
    let image = || Some((ColorImage::new([2, 2], Color32::WHITE), 1, None));
    art.tx.send((art.current.clone(), true, image())).unwrap();
    art.update(&ctx, "previous", "previous-source");
    assert!(art.textures["previous"].is_some());
    art.tx.send((art.current.clone(), true, image())).unwrap();
    art.update(&ctx, "", "");
    assert!(art.textures.is_empty());
    assert!(art.seed.is_none());
    assert!(art.background.image.is_none());
}

#[test]
fn rectangular_and_small_covers_have_valid_square_blur() {
    for (w, h) in [(96, 40), (40, 96), (8, 8)] {
        let img = cover_tile(image::DynamicImage::ImageRgba8(image::RgbaImage::new(w, h)), 1000);
        assert_eq!(img.width(), img.height());
        let blur = blurred_tile(&img);
        assert_eq!(blur.size, [32, 32]);
        assert_eq!(blur.pixels.len(), 32 * 32);
    }
}

#[tokio::test]
async fn retains_complete_backdrop_until_new_cover_is_ready() {
    let ctx = Context::default();
    let mut art = Art::default();
    art.current = "fixture-old".into();
    art.source = "fixture-old-source".into();
    art.textures.insert(art.current.clone(), None);
    let sample = |seed| Some((ColorImage::new([2, 2], Color32::WHITE), seed, None));
    art.tx.send((art.current.clone(), true, sample(1))).unwrap();
    assert!(art.update(&ctx, "fixture-old", "fixture-old-source"));
    let old = art.background.image.as_ref().unwrap().id();
    // Current-thread runtime: decoder for a nonexistent synthetic path cannot run
    // until this synchronous fixture yields. Simulate completion through its channel.
    assert!(!art.update(&ctx, "__lunavo_synthetic_missing_cover__", "new-source"));
    assert_eq!(art.seed, Some(1));
    assert_eq!(art.background.image.as_ref().unwrap().id(), old);
    assert!(!art.textures.contains_key("fixture-old"));
    art.tx.send((art.current.clone(), true, sample(2))).unwrap();
    assert!(art.update(&ctx, "__lunavo_synthetic_missing_cover__", "new-source"));
    assert_eq!(art.seed, Some(2));
    assert_ne!(art.background.image.as_ref().unwrap().id(), old);
}

#[test]
fn full_cover_requests_track_monitor_pixels_not_animation_size() {
    assert_eq!(cover_target(650., 1., 4096), 1000);
    assert_eq!(cover_target(650., 2., 4096), 2000);
    assert_eq!(cover_target(1400., 2., 8192), 4096);
    assert_eq!(cover_target(1400., 2., 2048), 2048);
}

#[tokio::test]
async fn cover_preview_fills_card_until_native_original_is_decoded() {
    let ctx = Context::default();
    let mut art = Art::default();
    let dir = std::env::temp_dir().join(format!("lunavo-native-art-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&dir).unwrap();
    let low = dir.join("low.png");
    let original = dir.join("original.png");
    image::RgbImage::from_pixel(100, 64, image::Rgb([220, 30, 50])).save(&low).unwrap();
    image::RgbImage::from_fn(1600, 1800, |x, y| {
        let v = if (x + y) % 2 == 0 { 32 } else { 248 };
        image::Rgb([v,v,v])
    }).save(&original).unwrap();
    let low = low.to_str().unwrap();
    let original = original.to_str().unwrap();
    let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(850., 850.))), max_texture_side: Some(4096), ..Default::default() };
    input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(2.);
    let _ = ctx.run(input.clone(), |ctx| { art.update(ctx, low, "fixture-source"); });
    for _ in 0..400 {
        if art.update(&ctx, low, "fixture-source") { break; }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let low_tex = art.textures[low].as_ref().unwrap().clone();
    assert_eq!(low_tex.size(), [64,64]);
    assert!(!art.update(&ctx, original, "fixture-source"));
    let mut rect = Rect::NOTHING;
    let output = ctx.run(input.clone(), |ctx| { CentralPanel::default().show(ctx, |ui| {
        rect = art.draw(ui, original, 800., Palette::default()).rect;
    }); });
    let bounds = |output: FullOutput, tex: &TextureHandle| {
        ctx.tessellate(output.shapes, output.pixels_per_point).into_iter().filter_map(|p| {
            if let eframe::egui::epaint::Primitive::Mesh(m) = p.primitive && m.texture_id == tex.id() { Some(m.calc_bounds().intersect(p.clip_rect)) } else { None }
        }).reduce(|a,b| a.union(b)).unwrap()
    };
    let painted = bounds(output, &low_tex);
    assert!(painted.contains_rect(rect.shrink(1.)), "{painted:?} vs {rect:?}");
    for _ in 0..800 {
        art.update(&ctx, original, "fixture-source");
        if art.textures.get(original).is_some_and(|t| t.is_some()) { break; }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let high_tex = art.textures[original].as_ref().unwrap().clone();
    assert_eq!(high_tex.size(), [1600, 1600]);
    let output = ctx.run(input, |ctx| { CentralPanel::default().show(ctx, |ui| {
        rect = art.draw(ui, original, 800., Palette::default()).rect;
    }); });
    let painted = bounds(output, &high_tex);
    assert!(painted.contains_rect(rect.shrink(1.)));
    assert!(art.preview.is_none());
    art.update(&ctx, "", "next-source");
    assert!(art.preview.is_none());
    assert!(art.textures.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn transition_bounds() {
    for mode in ["wipe", "ripple", "dissolve", "liquid"] {
        for y in [0., 0.5, 1.] {
            for x in [0., 0.5, 1.] {
                assert_eq!(reveal(mode, 0., x, y), 0.);
                assert_eq!(reveal(mode, 1., x, y), 1.);
                assert!((0.0..=1.).contains(&reveal(mode, 0.5, x, y)));
            }
        }
    }
}

#[test]
fn lunavo_icon_set_covers_desktop_controls() {
    let icons: HashMap<String, u32> = serde_json::from_str(include_str!("../../../assets/style/icons.json")).unwrap();
    for key in ["menu_open", "search", "graphic_eq", "favorite", "favorite_fill", "add", "close", "settings", "arrow_back", "queue_music", "lyrics", "explicit", "more_horiz", "error", "account_circle", "travel_explore", "search_off", "shuffle", "repeat", "repeat_one", "volume_off", "volume_down", "volume_up", "collapse_content", "expand_content", "album", "push_pin", "thumb_down", "keyboard_arrow_down", "skip_previous", "skip_next", "pause", "play_arrow"] {
        assert!(icons.get(key).is_some_and(|cp| char::from_u32(*cp).is_some()), "missing {key}");
    }
    assert_eq!(cover_radius(100.), 20);
}

#[test]
fn playlist_navigation_uses_the_same_rounded_palette_in_dark_and_light() {
    for mode in ["dark", "light"] {
        let ctx = Context::default();
        fonts(&ctx);
        let settings = SettingsStore::in_memory();
        settings.set(K::ThemeMode, ym_platform::SettingValue::Str(mode.into()));
        let mut p = Palette::default();
        let mut main = Rect::NOTHING;
        let mut playlist = Rect::NOTHING;
        let mut accessory = Rect::NOTHING;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(232., 420.));
        let input = RawInput { screen_rect: Some(screen), ..Default::default() };
        let output = ctx.run(input, |ctx| {
            p = Palette::apply(ctx, &settings, None);
            // Even an adversarial toolkit selection setting must not leak into playlist navigation.
            ctx.style_mut(|style| style.visuals.selection.bg_fill = Color32::BLUE);
            CentralPanel::default().show(ctx, |ui| {
                main = nav_row(ui, p, "graphic_eq", "Моя волна", true, false, false).select.rect;
                let row = nav_row(ui, p, "queue_music", &"Длинное название ".repeat(30), true, false, true);
                playlist = row.select.rect;
                accessory = row.delete.unwrap().rect;
                assert!(nav_row(ui, p, "queue_music", "Чужой плейлист", false, false, false).delete.is_none());
            });
        });
        let backgrounds: Vec<_> = output.shapes.iter().filter_map(|s| {
            if let Shape::Rect(r) = &s.shape {
                (r.fill == p.accent && r.rect.height() == 46.).then_some(r)
            } else { None }
        }).collect();
        assert_eq!(backgrounds.len(), 2);
        assert!(backgrounds.iter().all(|r| r.corner_radius == CornerRadius::same(ROW_RADIUS)));
        assert_eq!(backgrounds[0].rect.width(), backgrounds[1].rect.width());
        assert!(backgrounds[0].rect.contains_rect(main) && backgrounds[1].rect.contains_rect(playlist));
        assert!(backgrounds[1].rect.contains_rect(accessory) && playlist.right() < accessory.left());
        assert!(!output.shapes.iter().any(|s| matches!(&s.shape, Shape::Rect(r) if r.fill == Color32::BLUE && r.rect.height() == 46.)));
        assert!(output.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.elided)));
    }
}

#[test]
fn playlist_action_is_separate_and_header_stays_inside_narrow_layout() {
    let ctx = Context::default();
    fonts(&ctx);
    let p = Palette { accent: Color32::from_rgb(215, 187, 255), on: Color32::from_rgb(68, 0, 130),
        panel: Color32::from_rgb(34, 30, 40), high: Color32::from_rgb(45, 40, 51),
        soft: Color32::from_rgb(58, 52, 65), ink: Color32::WHITE, muted: Color32::GRAY,
        ..Default::default() };
    let mut selected = false;
    let mut deleted = false;
    let mut select_rect = Rect::NOTHING;
    let mut delete_rect = Rect::NOTHING;
    let mut action_rect = Rect::NOTHING;
    let mut render = |width: f32, events| {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, 420.));
        let output = ctx.run(RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let row = nav_row(ui, p, "queue_music", "Плейлист", true, false, true);
                select_rect = row.select.rect;
                selected = row.select.clicked();
                let action = row.delete.unwrap();
                delete_rect = action.rect;
                deleted = action.clicked();
                action_rect = playlist_heading(ui, p, &"Название ".repeat(40), true).unwrap().rect;
                assert!(screen.contains_rect(action_rect));
                assert!(playlist_heading(ui, p, "Чужой плейлист", false).is_none());
            });
        });
        (output, selected, deleted, select_rect, delete_rect, action_rect)
    };
    let (_, _, _, select, delete, header) = render(220., vec![]);
    assert!(!select.intersects(delete));
    assert!(header.width() <= 204.);
    let at = delete.center();
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    render(220., vec![Event::PointerMoved(at), button(true)]);
    let (_, main, action, _, _, _) = render(220., vec![button(false)]);
    assert!(!main && action);
    let (_, _, _, _, _, header) = render(800., vec![]);
    assert!(header.right() > 750. && header.width() == 184.);
}

/// Member-provided artwork is confined to the existing Yandex avatar CDN.
fn trusted_avatar(key: &str) -> bool {
    reqwest::Url::parse(key).ok().is_some_and(|url| {
        url.scheme() == "https" && url.username().is_empty() && url.password().is_none()
            && url.port_or_known_default() == Some(443)
            && matches!(url.host_str(), Some("avatars.yandex.net" | "avatars.mds.yandex.net"))
    })
}
#[test]
fn member_avatar_only_uses_trusted_https_cdn() {
    assert!(trusted_avatar("https://avatars.yandex.net/get-music-content/fixture/200x200"));
    assert!(trusted_avatar("https://avatars.mds.yandex.net/get-music-content/fixture/200x200"));
    for key in ["", "http://avatars.yandex.net/x", "https://avatars.yandex.net.evil.example/x", "https://evil.example/x", "https://foo.yandex.ru/x", "https://avatars.yandex.net:444/x", "https://secret@avatars.yandex.net/x", "file:///tmp/x"] { assert!(!trusted_avatar(key), "{key}"); }
}
