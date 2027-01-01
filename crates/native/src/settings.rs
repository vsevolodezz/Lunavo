use super::*;

const LEGACY_BASS: [i8; 10] = [6, 5, 4, 2, 0, -1, 0, 0, 1, 1];

// Старый пресет сохранён только как вектор, поэтому мигрируем точное совпадение.
pub fn migrate_bass_preset(st: &SettingsStore) -> bool {
    if let Ok((enabled, LEGACY_BASS)) =
        serde_json::from_str::<(bool, [i8; 10])>(&st.get_str(K::Equalizer))
    {
        return st.set(K::Equalizer, V::Str(serde_json::to_string(&(enabled, ym_player::BASS_PRESET)).unwrap()));
    }
    false
}

pub fn equalizer(st: &SettingsStore) -> (bool, [i8; 10]) {
    let (enabled, values): (bool, [i8; 10]) =
        serde_json::from_str(&st.get_str(K::Equalizer)).unwrap_or_default();
    (enabled, values.map(|v| v.clamp(-12, 12)))
}

fn section(ui: &mut Ui, p: Palette, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.add_space(6.);
    ui.label(RichText::new(title).size(20.).strong().color(p.ink));
    Frame::new()
        .fill(p.panel)
        .corner_radius(CARD_RADIUS)
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 12.;
            body(ui);
        });
}
fn switch(ui: &mut Ui, s: &SettingsStore, p: Palette, key: K, name: &str) -> bool {
    let on = s.get_bool(key);
    let width = ui.available_width();
    let label = ui.painter().layout(name.to_owned(), FontId::proportional(15.), p.ink, (width - 66.).max(40.));
    let height = (label.size().y + 8.).max(32.);
    let (rect, res) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let t = ui.ctx().animate_bool(res.id, on);
    let mid = rect.right_center() - vec2(25., 0.);
    ui.painter().galley(pos2(rect.left(), rect.center().y - label.size().y * 0.5), label, p.ink);
    ui.painter().rect_filled(
        Rect::from_center_size(mid, vec2(50., 28.)),
        14,
        p.high.lerp_to_gamma(p.accent, t),
    );
    ui.painter().circle_filled(
        mid + vec2(-11. + 22. * t, 0.),
        8. + 3. * t,
        p.muted.lerp_to_gamma(p.on, t),
    );
    res.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, name));
    if res.has_focus() {
        ui.painter().rect_stroke(rect, 8, Stroke::new(1.5_f32, p.accent), StrokeKind::Inside);
    }
    res.on_hover_cursor(CursorIcon::PointingHand).clicked() && s.set(key, V::Bool(!on))
}
fn choices(ui: &mut Ui, s: &SettingsStore, key: K, options: &[(&str, &str)]) -> bool {
    let current = s.get_str(key);
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for &(id, name) in options {
            if ui
                .add(
                    Button::new(RichText::new(name).color(if current == id {
                        ui.visuals().selection.stroke.color
                    } else {
                        ui.visuals().text_color()
                    }))
                    .corner_radius(18)
                    .fill(if current == id {
                        ui.visuals().selection.bg_fill
                    } else {
                        ui.visuals().widgets.inactive.weak_bg_fill
                    })
                    .stroke(if current == id {
                        Stroke::new(1.2f32, ui.visuals().hyperlink_color)
                    } else {
                        Stroke::NONE
                    })
                    .min_size(vec2(0., 36.)),
                )
                .clicked()
            {
                changed |= s.set(key, V::Str(id.to_owned()));
            }
        }
    });
    changed
}
fn amount(ui: &mut Ui, s: &SettingsStore, key: K, name: &str) {
    let mut value = (s.get_f64(key) * 100.).round() as i32;
    ui.horizontal_wrapped(|ui| {
        ui.label(name);
        ui.spacing_mut().slider_width = ui.available_width().clamp(90., 235.);
        if ui
            .add(Slider::new(&mut value, 0..=100).step_by(5.).suffix(" %"))
            .changed()
        {
            s.set(key, V::Float(value as f64 / 100.));
        }
    });
}
impl App {
    pub fn settings(&mut self, ui: &mut Ui) {
        let p = self.p;
        ui.horizontal(|ui| {
            if icon(ui, "arrow_back", "Назад") {
                self.back()
            }
            ui.heading("Настройки");
        });
        ui.horizontal_wrapped(|ui| {
            for (i, name) in [
                "Внешний вид",
                "Звук",
                "Окно",
                "Аккаунт",
                "F#ck Censor",
                "О программе",
            ]
            .into_iter()
            .enumerate()
            {
                let active = self.tab == i;

                if ui
                    .add(
                        Button::new(RichText::new(name).color(if active { p.on } else { p.ink }))
                            .corner_radius(20)
                            .min_size(vec2(0., 38.))
                            .fill(if active { p.accent } else { p.high }),
                    )
                    .clicked()
                {
                    self.tab = i;
                }
            }
        });
        ScrollArea::vertical()
            .id_salt(("settings", self.tab))
            .show(ui, |ui| {
                self.settings_tab(ui);
            });
    }
    fn settings_tab(&mut self, ui: &mut Ui) {
        let s = self.s.clone();
        let st = &s.settings;
        let p = self.p;
        match self.tab {
            0 => {
                section(ui, p, "Тема", |ui| {
                    self.dirty |= choices(
                        ui,
                        st,
                        K::ThemeMode,
                        &[
                            ("system", "Системная"),
                            ("light", "Светлая"),
                            ("dark", "Тёмная"),
                        ],
                    );
                    self.dirty |= switch(ui, st, p, K::AccentFromCover, "Цвет из обложки");
                    ui.label(
                        RichText::new(if st.get_bool(K::AccentFromCover) {
                            "Акцент без обложки"
                        } else {
                            "Акцентный цвет"
                        })
                        .color(p.muted),
                    );
                    let current = st.get_str(K::CustomSeed);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.;
                        for color in [
                            ym_platform::settings::LUNAVO_BRAND_SEED, "#FFCC00", "#FF6D00", "#E8175D", "#6750A4", "#00A3FF",
                            "#00BFA5", "#1DB954",
                        ] {
                            let c = Color32::from_hex(color).unwrap();
                            let (r, response) =
                                ui.allocate_exact_size(Vec2::splat(40.), Sense::click());
                            let selected = current.eq_ignore_ascii_case(color);
                            ui.painter().circle_filled(
                                r.center(),
                                if selected { 15. } else { 18. },
                                c,
                            );
                            if selected || response.hovered() {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    19.,
                                    Stroke::new(2f32, if selected { p.ink } else { p.muted }),
                                );
                            }
                            if response.on_hover_text(color).clicked() {
                                self.dirty |= st.set(K::CustomSeed, V::Str(color.into()));
                            }
                        }
                    });
                    ui.label(RichText::new("Цветовая схема").color(p.muted));
                    self.dirty |= choices(
                        ui,
                        st,
                        K::SchemeVariant,
                        &[
                            ("content", "По обложке"),
                            ("tonalSpot", "Спокойная"),
                            ("vibrant", "Яркая"),
                            ("expressive", "Выразительная"),
                            ("fidelity", "Точная"),
                            ("neutral", "Нейтральная"),
                            ("monochrome", "Монохром"),
                        ],
                    );
                });
                section(ui, p, "Фон и переходы", |ui| {
                    ui.label("Смена цветов и фона");
                    if choices(
                        ui,
                        st,
                        K::TrackTransition,
                        &[
                            ("wipe", "Шторка"),
                            ("ripple", "Волна от обложки"),
                            ("dissolve", "Растворение"),
                            ("liquid", "Перетекание"),
                        ],
                    ) {
                        self.motion.begin(p, 1, self.art.backdrop())
                    }
                    ui.label("Фон из обложки");
                    if choices(
                        ui,
                        st,
                        K::BackdropMode,
                        &[
                            ("gauss", "Мягкое"),
                            ("glass", "Матовое стекло"),
                            ("palette", "Градиент"),
                            ("blobs", "Пятна"),
                        ],
                    ) {
                        self.motion.begin(p, 1, self.art.backdrop())
                    }
                    let (preview, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::hover());
                    self.art.paint_background(ui, preview, p, st, &self.motion);
                    ui.add_enabled_ui(st.get_str(K::BackdropMode) != "palette", |ui| {
                        amount(ui, st, K::NowPlayingBlur, "Размытие фона плеера")
                    });
                    amount(ui, st, K::NowPlayingDrift, "Плавание размытия");
                    switch(ui, st, p, K::AmbientBackground, "Атмосферный фон");
                });
                section(ui, p, "Анимация", |ui| {
                    switch(ui, st, p, K::CoverSpin, "Рамка обложки вращается");
                    switch(ui, st, p, K::CoverPulse, "Обложка дышит в такт");
                    switch(ui, st, p, K::CalmWhenInactive, "Экономия в фоне");
                });
            }
            1 => {
                section(ui, p, "Эквалайзер", |ui| {
                    let old = equalizer(st);
                    let (mut enabled, mut bands) = old;
                    ui.horizontal_wrapped(|ui| {
                        ui.toggle_value(
                            &mut enabled,
                            if old.0 {
                                "Включён"
                            } else {
                                "Выключен"
                            },
                        );
                        for (name, values) in [
                            ("Ровно", [0; 10]),
                            ("Бас", ym_player::BASS_PRESET),
                            ("Вокал", [-4, -3, -2, 0, 2, 4, 4, 2, 0, -1]),
                            ("Рок", [4, 3, 1, -1, -2, 0, 2, 3, 4, 3]),
                            ("Электроника", [5, 4, 2, 0, -2, -1, 1, 2, 4, 5]),
                        ] {
                            if ui
                                .selectable_label(enabled && values == bands, name)
                                .clicked()
                            {
                                bands = values;
                                enabled = true;
                            }
                        }
                    });
                    let cols = if ui.available_width() < 440. { 5 } else { 10 };
                    let width = ui.available_width() / cols as f32;
                    for row in 0..10 / cols {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.;
                            for i in row * cols..(row + 1) * cols {
                                ui.allocate_ui_with_layout(
                                    vec2(width, 176.),
                                    Layout::top_down(Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 5.;
                                        ui.spacing_mut().slider_width = 126.;
                                        ui.visuals_mut().slider_trailing_fill = true;
                                        ui.colored_label(
                                            if bands[i] == 0 { p.muted } else { p.accent },
                                            if bands[i] == 0 {
                                                "0".into()
                                            } else {
                                                format!("{:+}", bands[i])
                                            },
                                        );
                                        let slider = ui
                                            .allocate_ui_with_layout(
                                                vec2(26., 126.),
                                                Layout::top_down(Align::Min),
                                                |ui| {
                                                    ui.spacing_mut().interact_size.y = 26.;
                                                    ui.visuals_mut().selection.bg_fill = p.accent;
                                                    ui.add(
                                                        Slider::new(&mut bands[i], -12..=12)
                                                            .vertical()
                                                            .show_value(false),
                                                    )
                                                },
                                            )
                                            .inner;
                                        if slider.changed() {
                                            enabled = true;
                                        }
                                        if slider.double_clicked() {
                                            bands[i] = 0;
                                        }
                                        ui.label(
                                            [
                                                "31", "63", "125", "250", "500", "1к", "2к", "4к",
                                                "8к", "16к",
                                            ][i],
                                        );
                                    },
                                );
                            }
                        });
                    }
                    ui.weak("Частота в Гц  ·  ±12 дБ  ·  Двойной щелчок сбрасывает полосу");
                    if old != (enabled, bands) {
                        st.set(
                            K::Equalizer,
                            V::Str(serde_json::to_string(&(enabled, bands)).unwrap()),
                        );
                        s.player
                            .set_equalizer(if enabled { bands } else { [0; 10] });
                    }
                });
                section(ui, p, "Качество звука", |ui| {
                    choices(
                        ui,
                        st,
                        K::Quality,
                        &[
                            ("low", "Экономное"),
                            ("high", "Высокое"),
                            ("lossless", "Lossless"),
                        ],
                    );
                    ui.weak(match st.get_str(K::Quality).as_str() {
                        "low" => "AAC 192 кбит/с",
                        "high" => "AAC 256 кбит/с",
                        _ => "FLAC, если доступен. Для остальных треков — AAC 256 кбит/с.",
                    });
                });
                section(
                    ui,
                    p,
                    "Плавный переход между треками",
                    |ui| {
                        let mut fade = st.get_int(K::Crossfade);
                        ui.spacing_mut().slider_width =
                            (ui.available_width() - 100.).clamp(100., 420.);
                        if ui
                            .add(Slider::new(&mut fade, 0..=12).suffix(" с"))
                            .changed()
                        {
                            st.set(K::Crossfade, V::Int(fade));
                        }
                        ui.weak(if fade == 0 {
                            "Без наложения треков".into()
                        } else {
                            format!("Следующий трек начнётся за {fade} с до конца текущего.")
                        });
                    },
                );
            }
            2 => {
                section(ui, p, "Окно", |ui| {
                    switch(ui, st, p, K::SidebarCollapsed, "Компактная боковая панель");
                    #[cfg(any(windows, target_os = "macos"))]
                    {
                        if self.desktop.tray.is_some() {
                            switch(ui, st, p, K::CloseToTray, "Скрывать в трей при закрытии");
                            ui.weak(if cfg!(target_os = "macos") { "Чтобы полностью выйти из Lunavo, нажмите ⌘Q." } else { "Чтобы полностью выйти из Lunavo, нажмите Ctrl+Q." });
                        }
                        ui.weak("Кнопки сворачивания, разворачивания и закрытия всегда доступны.");
                    }
                });
                section(ui, p, "Шаг прокрутки колесом", |ui| {
                    let mut step = st.get_int(K::WheelStep);
                    ui.spacing_mut().slider_width = (ui.available_width() - 95.).clamp(90., 380.);
                    if ui
                        .add(Slider::new(&mut step, 60..=480).step_by(20.).suffix(" px"))
                        .changed()
                    {
                        st.set(K::WheelStep, V::Int(step));
                    }
                });
            }
            3 => {
                let auth = s.auth.snapshot();
                section(ui, p, "Яндекс Музыка", |ui| {
                    match auth.state {
                        AuthState::SignedIn => {
                            if let Some(a) = auth.account {
                                ui.heading(a.display_name);
                                ui.label(a.login);
                                if a.has_plus {
                                    ui.strong("Яндекс Плюс");
                                }
                            }
                            if ui.button("Выйти").clicked() {
                                s.auth.sign_out();
                                self.clear_account_views(None);
                            }
                        }
                        AuthState::SignedOut | AuthState::Error => {
                            ui.heading("Яндекс Музыка");
                            if s.auth.logout_pending() && ui.button("Повторить выход").clicked() { s.auth.retry(); }
                            if ui.button("Войти по коду").clicked() {
                                s.auth.start_device_login()
                            }
                            ui.collapsing("Войти с токеном", |ui| {
                                ui.add(TextEdit::singleline(&mut self.token).password(true));
                                if ui.button("Войти").clicked() {
                                    s.auth.sign_in_with_token(&self.token);
                                    self.token.clear()
                                }
                            });
                        }
                        _ => {
                            ui.spinner();
                            if !auth.user_code.is_empty() {
                                ui.hyperlink(&auth.verification_url);
                                ui.heading(&auth.user_code);
                                if ui.button("Скопировать код").clicked() {
                                    ui.ctx().copy_text(auth.user_code)
                                }
                            }
                            if ui.button("Отменить").clicked() {
                                s.auth.cancel_login()
                            }
                        }
                    }
                    if !auth.error_text.is_empty() {
                        ui.label(auth.error_text);
                    }
                });
                section(ui, p, "Обновления", |ui| self.updates.settings(ui));
            }
            4 => {
                section(ui, p, "Замена треков", |ui| {
                    switch(ui, st, p, K::StorageEnabled, "Без цензуры");
                    if st.get_bool(K::StorageEnabled) {
                        ui.label("Треки из списка воспроизводятся из хранилища. Список обновляется каждую минуту.");
                    } else {
                        ui.label("Играют исходные версии из Яндекс Музыки.");
                    }
                    ui.weak("Чтобы применить изменение к текущему треку, запустите его заново.");
                });
            }
            _ => {
                section(ui, p, "О приложении", |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(RichText::new("Lunavo").size(30.).strong());
                        let platform = if cfg!(windows) { "Windows x64" } else if cfg!(target_os = "macos") { if cfg!(target_arch = "aarch64") { "macOS Apple Silicon" } else { "macOS Intel" } } else { "Linux" };
                        ui.weak(format!("v{}  ·  {platform}", env!("CARGO_PKG_VERSION")));
                    });
                    ui.label("Музыка, тексты и плейлисты Яндекса в одном окне.");
                    ui.horizontal_wrapped(|ui| {
                        ui.hyperlink_to("Релизы", "https://github.com/vsevolodezz/Lunavo/releases");
                        ui.hyperlink_to(
                            "Сообщить об ошибке",
                            "https://github.com/vsevolodezz/Lunavo/issues",
                        );
                    });
                    ui.collapsing("Компоненты и лицензии", |ui| {
                        ui.label("Rust · egui · libmpv");
                        ui.label("Собственные пиктограммы и оформление Lunavo");
                        ui.label(if cfg!(windows) { "Системный шрифт Windows или встроенный шрифт egui" } else { "Встроенный шрифт интерфейса" });
                        ui.label("Material Color Utilities — цветовой алгоритм; лицензии в документации.");
                    });
                });
                section(ui, p, "Горячие клавиши", |ui| {
                    let cmd = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
                    for (key, name) in [
                        ("Пробел".to_owned(), "Пуск и пауза"),
                        (format!("{cmd} + Влево/Вправо"), "Смена трека"),
                        ("Вверх/Вниз".to_owned(), "Громкость"),
                        ("Shift + Влево/Вправо".to_owned(), "Перемотка на 10 секунд"),
                        (format!("{cmd} + P"), "Плеер"),
                        (format!("{cmd} + L"), "Текст"),
                        (format!("{cmd} + F"), "Поиск"),
                        (format!("{cmd} + B"), "Боковая панель"),
                        ("F11".to_owned(), "На весь экран"),
                    ] {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [145., 25.],
                                Label::new(RichText::new(key).color(p.accent)),
                            );
                            ui.label(name);
                        });
                    }
                });
            }
        }
    }

}


#[test]
fn bass_migration_preserves_enabled_and_custom_values() {
    let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("lunavo-bass-migration-{}-{unique}", std::process::id()));
    for enabled in [false, true] {
        let store = SettingsStore::open(Some(dir.clone()));
        assert!(store.set(K::Equalizer, V::Str(serde_json::to_string(&(enabled, LEGACY_BASS)).unwrap())));
        drop(store);
        let store = SettingsStore::open(Some(dir.clone()));
        assert!(migrate_bass_preset(&store));
        assert_eq!(equalizer(&store), (enabled, ym_player::BASS_PRESET));
        drop(store);
        let store = SettingsStore::open(Some(dir.clone()));
        assert_eq!(equalizer(&store), (enabled, ym_player::BASS_PRESET));
        assert!(!migrate_bass_preset(&store));
    }
    let store = SettingsStore::open(Some(dir.clone()));
    for raw in [
        "[true,[6,5,4,2,0,-1,0,0,1,2]]",
        "[false,[0,0,0,0,0,0,0,0,0,0]]",
        "[true,[4,3,1,-1,-2,0,2,3,4,3]]",
        "[true,[127,5,4,2,0,-1,0,0,1,1]]",
        "invalid", "",
    ] {
        store.set(K::Equalizer, V::Str(raw.into()));
        assert!(!migrate_bass_preset(&store));
        assert_eq!(store.get_str(K::Equalizer), raw);
    }
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn narrow_switch_reserves_wrapped_label_height() {
    let ctx = Context::default();
    let store = SettingsStore::in_memory();
    let _ = ctx.run(RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200., 300.))),
        ..Default::default()
    }, |ctx| {
        let p = Palette::apply(ctx, &store, None);
        CentralPanel::default().show(ctx, |ui| {
            let y = ui.next_widget_position().y;
            switch(ui, &store, p, K::CoverSpin, "Длинная подпись переключателя на узком экране");
            assert!(ui.next_widget_position().y - y > 45.);
        });
    });
}

#[test]
fn appearance_toggles_fit_narrow_windows_in_both_states() {
    // All appearance switches use the same painted track/thumb. Inspect actual
    // egui shapes, not a reconstruction of the expected geometry.
    let controls = [
        (K::AccentFromCover, "Цвет из обложки"),
        (K::AmbientBackground, "Атмосферный фон"),
        (K::CoverSpin, "Рамка обложки вращается"),
        (K::CoverPulse, "Обложка дышит в такт"),
        (K::CalmWhenInactive, "Экономия в фоне"),
    ];
    for width in [180., 240., 360.] {
        for dpi in [1., 1.25, 2.] {
            for on in [false, true] {
                let ctx = Context::default();
                let store = SettingsStore::in_memory();
                for (key, _) in controls { store.set(key, V::Bool(on)); }
                let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 480.))), ..Default::default() };
                raw.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(dpi);
                let out = ctx.run(raw, |ctx| {
                    let p = Palette::apply(ctx, &store, None);
                    CentralPanel::default().show(ctx, |ui| {
                        for (key, name) in controls { switch(ui, &store, p, key, name); }
                    });
                });
                let tracks: Vec<_> = out.shapes.iter().filter_map(|s| match &s.shape {
                    Shape::Rect(r) if (r.rect.width()-50.).abs()<0.1 && (r.rect.height()-28.).abs()<0.1 => Some((r.rect, s.clip_rect)),
                    _ => None,
                }).collect();
                let thumbs: Vec<_> = out.shapes.iter().filter_map(|s| match &s.shape {
                    Shape::Circle(c) if c.radius >= 8. && c.radius <= 11. => Some(Rect::from_center_size(c.center, Vec2::splat(c.radius * 2.))),
                    _ => None,
                }).collect();
                assert_eq!(tracks.len(), controls.len(), "width={width} dpi={dpi} on={on}");
                assert_eq!(thumbs.len(), controls.len());
                for ((track, clip), thumb) in tracks.iter().zip(thumbs.iter()) {
                    assert!(clip.expand(0.1).contains_rect(*track) && track.expand(0.1).contains_rect(*thumb));
                    assert!(track.right() <= width + 0.1);
                }
            }
        }
    }
}
