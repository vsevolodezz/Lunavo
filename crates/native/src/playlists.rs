use super::*;
use ym_api::items::PlaylistItem;

enum Kind {
    Browse,
    Choose(TrackItem),
    Create(Option<TrackItem>),
    Delete(PlaylistKey),
    Remove(PlaylistKey, TrackItem, usize),
}

pub(super) struct PlaylistDialog {
    owner: i64,
    kind: Kind,
    input: String,
    focus: bool,
    pending: Option<ym_services::library::PlaylistResult>,
    error: String,
}

impl PlaylistDialog {
    fn new(owner: i64, kind: Kind) -> Self {
        Self { owner, kind, input: String::new(), focus: true, pending: None, error: String::new() }
    }

    fn begin(&mut self, pending: Option<ym_services::library::PlaylistResult>) {
        self.error.clear();
        self.pending = pending;
        if self.pending.is_none() {
            self.error = "Операция недоступна. Обновите список плейлистов.".into();
        }
    }
}

fn valid_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && name.chars().count() <= 100 && !name.chars().any(char::is_control)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    None, Cancel, New, Submit, Pick(PlaylistKey), Retry,
}

fn dialog_button(ui: &mut Ui, p: Palette, label: &str, primary: bool, danger: bool, enabled: bool) -> Response {
    let (fill, ink) = if danger {
        (Color32::from_rgb(170, 45, 54), Color32::WHITE)
    } else if primary {
        (p.accent, p.on)
    } else {
        (p.high, p.ink)
    };
    ui.add_enabled(enabled, Button::new(RichText::new(label).strong().color(ink))
        .fill(fill).corner_radius(18).min_size(vec2(0., 40.)))
}

fn controls(ui: &mut Ui, p: Palette, label: &str, danger: bool, ready: bool, focus_cancel: bool, busy: bool) -> Action {
    let mut action = Action::None;
    ui.add_space(12.);
    ui.horizontal_wrapped(|ui| {
        let cancel = dialog_button(ui, p, if busy { "Закрыть" } else { "Отмена" }, false, false, true);
        if focus_cancel { cancel.request_focus(); }
        if cancel.clicked() { action = Action::Cancel; }
        if dialog_button(ui, p, label, true, danger, ready).clicked() { action = Action::Submit; }
    });
    action
}

fn heading(ui: &mut Ui, p: Palette, title: &str, description: impl Into<String>) {
    ui.label(RichText::new(title).size(24.).strong().color(p.ink));
    ui.add(Label::new(RichText::new(description.into()).size(14.).color(p.muted)).wrap());
    ui.add_space(8.);
}

fn key(p: &PlaylistItem) -> PlaylistKey { PlaylistKey { uid: p.uid, kind: p.kind } }

fn playlist_row(ui: &mut Ui, p: Palette, item: &PlaylistItem) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 60.), Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, ROW_RADIUS, p.high);
    }
    let center = pos2(rect.left() + 28., rect.center().y);
    ui.painter().rect_filled(Rect::from_center_size(center, Vec2::splat(38.)), 12, p.high);
    ui.painter().text(center, Align2::CENTER_CENTER, symbol("queue_music", 23.).text(),
        FontId::new(23., FontFamily::Name("icons".into())), p.accent);
    let text = Rect::from_min_max(pos2(rect.left() + 56., rect.top() + 10.), pos2(rect.right() - 12., rect.bottom() - 6.));
    let mut child = ui.new_child(UiBuilder::new().id_salt(key(item)).max_rect(text).layout(Layout::top_down(Align::Min)));
    child.set_clip_rect(ui.clip_rect().intersect(text));
    child.spacing_mut().item_spacing.y = 3.;
    child.add(Label::new(RichText::new(if item.title.is_empty() { "Плейлист" } else { &item.title }).strong().size(16.).color(p.ink)).truncate().selectable(false));
    child.add(Label::new(RichText::new(format!("Треков: {}", item.track_count.max(0))).size(13.).color(p.muted)).truncate().selectable(false));
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &item.title));
    if response.has_focus() {
        ui.painter().rect_stroke(rect, ROW_RADIUS, Stroke::new(1.5_f32, p.accent), StrokeKind::Inside);
    }
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&item.title)
}

fn list_body(
    ui: &mut Ui, p: Palette, dialog: &mut PlaylistDialog, items: &[PlaylistItem],
    loading: bool, error: &str, can_create: bool,
) -> Action {
    let adding = matches!(dialog.kind, Kind::Choose(_));
    let busy = dialog.pending.is_some();
    if let Kind::Choose(track) = &dialog.kind {
        heading(ui, p, "Добавить в плейлист", format!("Выберите плейлист для «{}».", track.title));
    } else {
        heading(ui, p, "Мои плейлисты", "Откройте сохранённый плейлист или создайте новый.");
    }
    let edit = ui.add_enabled(!busy, TextEdit::singleline(&mut dialog.input)
        .id(Id::new("playlist-search")).desired_width(ui.available_width()).hint_text("Найти плейлист"));
    if std::mem::take(&mut dialog.focus) { edit.request_focus(); }
    ui.add_space(6.);
    if dialog_button(ui, p, "+  Создать плейлист", true, false, can_create && !busy).clicked() {
        return Action::New;
    }
    if loading {
        ui.horizontal(|ui| { ui.spinner(); ui.weak("Загружаем плейлисты…"); });
    } else if !error.is_empty() {
        ui.colored_label(ui.visuals().error_fg_color, error);
        if ui.add_enabled(!busy, Button::new("Обновить список")).clicked() { return Action::Retry; }
    }
    let query = dialog.input.trim().to_lowercase();
    let mut found = false;
    for item in items.iter().filter(|item| item.title.to_lowercase().contains(&query)) {
        found = true;
        if ui.add_enabled_ui(!busy, |ui| playlist_row(ui, p, item)).inner.clicked() { return Action::Pick(key(item)); }
    }
    if !found && !loading {
        let text = if !query.is_empty() { "Ничего не найдено. Измените запрос." }
            else if adding { "Нет доступных собственных плейлистов. Создайте новый." }
            else { "У вас пока нет плейлистов. Создайте первый." };
        Frame::new().fill(p.high).corner_radius(14).inner_margin(12).show(ui, |ui| { ui.weak(text); });
    }
    ui.add_space(8.);
    if dialog_button(ui, p, "Закрыть", false, false, true).clicked() { Action::Cancel } else { Action::None }
}

fn modal_width(screen: Rect) -> f32 { (screen.width() - 72.).clamp(180., 420.) }
fn modal_height(screen: Rect) -> f32 { (screen.height() - 72.).max(60.) }

impl App {
    fn playlist_owner(&mut self) -> Option<i64> {
        if let Some(account) = self.s.auth.account() { Some(account.uid) }
        else {
            self.tab = 3;
            self.go(Page::Settings);
            self.toast = Some((std::time::Instant::now(), "Войдите, чтобы работать с плейлистами".into()));
            None
        }
    }

    pub(super) fn open_create_playlist(&mut self, track: Option<TrackItem>) {
        if let Some(owner) = self.playlist_owner() {
            self.catalog.playlist_dialog = Some(PlaylistDialog::new(owner, Kind::Create(track)));
        }
    }

    pub(super) fn open_choose_playlist(&mut self, track: TrackItem) {
        if let Some(owner) = self.playlist_owner() {
            self.catalog.playlist_dialog = Some(PlaylistDialog::new(owner, Kind::Choose(track)));
        }
    }

    pub(super) fn open_browse_playlists(&mut self) {
        if let Some(owner) = self.playlist_owner() {
            self.catalog.playlist_dialog = Some(PlaylistDialog::new(owner, Kind::Browse));
        }
    }

    pub(super) fn open_delete_playlist(&mut self, key: PlaylistKey) {
        if self.s.library.can_edit_playlist(key) {
            self.catalog.playlist_dialog = Some(PlaylistDialog::new(key.uid, Kind::Delete(key)));
        }
    }

    pub(super) fn open_remove_playlist_track(&mut self, key: PlaylistKey, track: TrackItem, occurrence: usize) {
        if self.s.library.can_edit_playlist(key) {
            self.catalog.playlist_dialog = Some(PlaylistDialog::new(key.uid, Kind::Remove(key, track, occurrence)));
        }
    }

    pub(super) fn show_playlist(&mut self, key: PlaylistKey) {
        self.s.library.load_playlist(key);
        self.go(Page::Playlist(key));
    }

    pub(super) fn playlist_dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.catalog.playlist_dialog.take() else { return };
        // Account-switch events are asynchronous: don't submit a dialog opened for a previous owner.
        if self.s.auth.account().map(|a| a.uid) != Some(dialog.owner) { return; }
        if let Some(result) = &dialog.pending {
            match result.try_recv() {
                Ok(Ok(())) => return,
                Ok(Err(error)) => { dialog.error = error; dialog.pending = None; }
                Err(mpsc::TryRecvError::Disconnected) => {
                    dialog.error = "Запрос не завершён. Обновите список перед повтором.".into();
                    dialog.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
        let busy = dialog.pending.is_some();
        let library = self.s.library.clone();
        let mut items = library.playlists();
        if matches!(dialog.kind, Kind::Choose(_)) {
            items.retain(|p| library.can_edit_playlist(key(p)));
        }
        let can_create = library.can_create_playlist(dialog.owner);
        let loading = library.playlists_loading();
        let error = library.error_text();
        let p = self.p;
        let screen = ctx.screen_rect();
        let modal = Modal::new(Id::new("playlist-dialog")).frame(
            Frame::new().fill(p.panel).corner_radius(24).inner_margin(20)
                .stroke(Stroke::new(1_f32, p.high))
        ).show(ctx, |ui| {
            ui.set_width(modal_width(screen));
            ui.set_max_width(modal_width(screen));
            ui.spacing_mut().item_spacing = vec2(8., 10.);
            ScrollArea::vertical().id_salt("playlist-dialog-body")
                .max_height(modal_height(screen)).auto_shrink([false, true]).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if busy {
                    ui.horizontal_wrapped(|ui| { ui.spinner(); ui.weak("Выполняем запрос. Можно закрыть окно, операция продолжится."); });
                } else if !dialog.error.is_empty() {
                    Frame::new().fill(p.high).corner_radius(12).inner_margin(10).show(ui, |ui| {
                        ui.colored_label(ui.visuals().error_fg_color, &dialog.error);
                    });
                }
                match &dialog.kind {
                    Kind::Browse | Kind::Choose(_) => list_body(ui, p, &mut dialog, &items, loading, &error, can_create),
                    Kind::Create(track) => {
                        let description = track.as_ref().map(|t| format!("Создадим плейлист и добавим «{}».", t.title))
                            .unwrap_or_else(|| "Создайте плейлист и добавляйте любимые треки.".to_owned());
                        heading(ui, p, "Новый плейлист", description);
                        ui.label(RichText::new("Название").strong().color(p.ink));
                        let response = ui.add_enabled(!busy, TextEdit::singleline(&mut dialog.input)
                            .id(Id::new("playlist-title")).hint_text("Например, В дорогу")
                            .char_limit(100).desired_width(ui.available_width()));
                        if std::mem::take(&mut dialog.focus) { response.request_focus(); }
                        ui.weak(format!("{} / 100 · Публичный плейлист", dialog.input.trim().chars().count()));
                        let ready = can_create && !busy && valid_name(&dialog.input);
                        if !can_create {
                            ui.horizontal(|ui| { ui.spinner(); ui.weak("Подключаем аккаунт…"); });
                        }
                        if ready && response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            Action::Submit
                        } else { controls(ui, p, "Создать", false, ready, false, busy) }
                    }
                    Kind::Delete(k) | Kind::Remove(k, _, _) => {
                        let Some(item) = items.iter().find(|p| key(p) == *k) else { return Action::Cancel };
                        let ready = !busy && library.can_edit_playlist(*k);
                        let (title, description, button) = if let Kind::Remove(_, track, _) = &dialog.kind {
                            ("Удалить трек?", format!("«{}» исчезнет из плейлиста «{}». Сам трек останется в вашей библиотеке, если был сохранён.", track.title, item.title), "Удалить трек")
                        } else {
                            ("Удалить плейлист?", format!("«{}» (треков: {}) будет удалён из аккаунта. Отменить удаление нельзя.", item.title, item.track_count.max(0)), "Удалить")
                        };
                        heading(ui, p, title, description);
                        controls(ui, p, button, true, ready, std::mem::take(&mut dialog.focus), busy)
                    }
                }
            }).inner
        });
        let action = if modal.should_close() { Action::Cancel } else { modal.inner };
        match action {
            Action::None => self.catalog.playlist_dialog = Some(dialog),
            Action::Cancel => {},
            Action::Retry => { library.refresh(); self.catalog.playlist_dialog = Some(dialog); }
            Action::New => {
                let track = match dialog.kind { Kind::Choose(t) => Some(t), _ => None };
                self.catalog.playlist_dialog = Some(PlaylistDialog::new(dialog.owner, Kind::Create(track)));
            }
            Action::Pick(k) => match &dialog.kind {
                Kind::Browse => self.show_playlist(k),
                Kind::Choose(t) => {
                    let result = library.add_to_playlist(t.clone(), k);
                    dialog.begin(result);
                    self.catalog.playlist_dialog = Some(dialog);
                }
                _ => {}
            },
            Action::Submit => {
                let result = match &dialog.kind {
                    Kind::Create(track) if can_create && valid_name(&dialog.input) => {
                        library.create_playlist(dialog.owner, dialog.input.trim().into(), track.clone())
                    }
                    Kind::Delete(k) => library.delete_playlist(*k),
                    Kind::Remove(k, track, occurrence) => library.remove_from_playlist(track.clone(), *k, *occurrence),
                    _ => None,
                };
                dialog.begin(result);
                self.catalog.playlist_dialog = Some(dialog);
            }
        }
    }
}

#[test]
fn playlist_rows_stay_inside_narrow_modal_with_long_names() {
    let ctx = Context::default();
    fonts(&ctx);
    let mut dialog = PlaylistDialog::new(12, Kind::Browse);
    let items = (0..20).map(|kind| PlaylistItem {
        uid: 12, kind: 100 + kind, track_count: 21,
        title: format!("Длинное название плейлиста {} {kind}", "очень ".repeat(18)),
        ..Default::default()
    }).collect::<Vec<_>>();
    for size in [vec2(375., 260.), vec2(1150., 740.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let _ = ctx.run(RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
            let frame = Modal::new(Id::new("test-playlist")).frame(Frame::new().inner_margin(20))
                .show(ctx, |ui| {
                    ui.set_width(modal_width(screen));
                    ui.set_max_width(modal_width(screen));
                    ScrollArea::vertical().max_height(modal_height(screen)).show(ui, |ui| {
                        assert_eq!(list_body(ui, Palette::default(), &mut dialog, &items, false, "", true), Action::None);
                    });
                });
            assert!(screen.contains_rect(frame.response.rect), "{:?}", frame.response.rect);
        });
    }
}

#[test]
fn playlist_row_handles_clicks_on_text_and_modal_escape() {
    let ctx = Context::default();
    fonts(&ctx);
    let list = PlaylistItem {
        uid: 12, kind: 100, title: "Тестовый плейлист".into(),
        track_count: 7, ..Default::default()
    };
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(375., 260.));
    let mut row_rect = Rect::ZERO;
    let mut clicked = false;
    let input = |events| RawInput { screen_rect: Some(screen), events, ..Default::default() };
    let mut render = |events| {
        let _ = ctx.run(input(events), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let response = playlist_row(ui, Palette::default(), &list);
                row_rect = response.rect;
                clicked = response.clicked();
            });
        });
        (row_rect, clicked)
    };
    let (row, _) = render(vec![]);
    let at = pos2(row.left() + 100., row.center().y);
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    render(vec![Event::PointerMoved(at), button(true)]);
    assert!(render(vec![button(false)]).1);
    let mut close = false;
    let layout = |ctx: &Context| Modal::new(Id::new("escape-playlist")).show(ctx, |ui| {
        let cancel = ui.button("Отмена");
        if !cancel.has_focus() { cancel.request_focus(); }
    }).should_close();
    let _ = ctx.run(input(vec![]), |ctx| { let _ = layout(ctx); });
    let _ = ctx.run(input(vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]), |ctx| {
        close = layout(ctx);
    });
    assert!(close);
    assert!(!valid_name("  "));
    assert!(!valid_name("два\nслова"));
    assert!(valid_name(" В дорогу "));
}
