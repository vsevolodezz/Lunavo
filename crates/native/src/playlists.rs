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
    body_id: Id,
    kind: Kind,
    input: String,
    focus: bool,
    pending: Option<ym_services::library::PlaylistResult>,
    error: String,
}

impl PlaylistDialog {
    pub(super) fn smoke_create()->Self{
        Self::new(12,Kind::Create(None))
    }
    fn new(owner: i64, kind: Kind) -> Self {
        // Each opening starts with a fresh scroll position (including Browse → Create).
        static NEXT_DIALOG:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(1);
        let body_id=Id::new(("playlist-dialog-instance",NEXT_DIALOG.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
        Self { owner, body_id, kind, input: String::new(), focus: true, pending: None, error: String::new() }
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

pub(super) fn dialog_button(ui: &mut Ui, p: Palette, label: &str, primary: bool, danger: bool, enabled: bool) -> Response {
    let (fill, ink) = if danger {
        (Color32::from_rgb(170, 45, 54), Color32::WHITE)
    } else if primary {
        (p.accent, p.on)
    } else {
        (p.high, p.ink)
    };
    let response=ui.add_enabled(enabled, Button::new(RichText::new(label).strong().color(ink))
        .fill(fill).corner_radius(18).min_size(vec2(0., 44.)));
    #[cfg(test)]
    ui.ctx().data_mut(|d| d.insert_temp(Id::new(("modal-button-rect",label)),(response.rect,response.interact_rect)));
    response
}

fn controls(ui: &mut Ui, p: Palette, label: &str, danger: bool, ready: bool, focus_cancel: bool, busy: bool) -> Action {
    let mut action = Action::None;
    ui.add_space(6.);
    ui.horizontal_wrapped(|ui| {
        let cancel = dialog_button(ui, p, if busy { "Закрыть" } else { "Отмена" }, false, false, true);
        if focus_cancel { cancel.request_focus(); }
        if cancel.clicked() { action = Action::Cancel; }
        if dialog_button(ui, p, label, true, danger, ready).clicked() { action = Action::Submit; }
    });
    action
}

pub(super) fn heading(ui: &mut Ui, p: Palette, title: &str, description: impl Into<String>) {
    ui.label(RichText::new(title).font(dock_font(24.,true)).color(p.ink));
    ui.add(Label::new(RichText::new(description.into()).size(14.).color(p.muted)).wrap());
    ui.add_space(8.);
}

pub(super) fn dialog_name_field(ui:&mut Ui,p:Palette,id:Id,input:&mut String,hint:&str,enabled:bool)->Response{
    ui.label(RichText::new("Название").size(14.).color(p.muted));
    ui.add_enabled_ui(enabled,|ui|ui.add_sized([ui.available_width(),42.],TextEdit::singleline(input)
        .id(id).hint_text(hint).char_limit(100).desired_width(ui.available_width())
        .margin(Margin::symmetric(12,11)))).inner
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
    loading: bool, error: &str,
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
    if !found && !loading && error.is_empty() {
        let text = if !query.is_empty() { "Ничего не найдено. Измените запрос." }
            else if adding { "Нет доступных собственных плейлистов. Создайте новый." }
            else { "У вас пока нет плейлистов. Создайте первый." };
        Frame::new().fill(p.high).corner_radius(14).inner_margin(12).show(ui, |ui| { ui.weak(text); });
    }
    Action::None
}

// Size the *scrolling body* against the viewport after reserving the fixed
// action bar and the frame. The actions are never children of the ScrollArea.
fn modal_margin(screen:Rect)->i8 {
    if screen.height()<260. || screen.width()<320. {12} else {20}
}
pub(super) fn modal_width(screen: Rect) -> f32 {
    ((screen.width()-24.).min(460.)-2.*f32::from(modal_margin(screen))-2.).max(1.)
}
pub(super) fn modal_frame(p:Palette,screen:Rect)->Frame{
    Frame::new().fill(p.panel).corner_radius(CARD_RADIUS).inner_margin(modal_margin(screen)).stroke(Stroke::new(1_f32,p.high))
}
pub(super) fn dialog_surface(id:Id,p:Palette,screen:Rect)->Modal {
    Modal::new(id).frame(modal_frame(p,screen)).backdrop_color(Color32::from_black_alpha(112))
}
pub(super) fn modal_layout(ui:&mut Ui,screen:Rect){
    let width=modal_width(screen);
    ui.set_width(width);ui.set_max_width(width);ui.spacing_mut().item_spacing=vec2(8.,10.);
}
fn modal_body_height(screen:Rect,footer_buttons:usize)->f32{
    let width=modal_width(screen);
    let one_row_min:f32=if footer_buttons==3{340.}else{270.};
    let rows=if footer_buttons<=1||width>=one_row_min{1}
        else if footer_buttons==3&&width<170.{3}else{2};
    let footer=rows as f32*54.+16.;
    (screen.height()-2.*f32::from(modal_margin(screen))-22.-footer).max(12.)
}
pub(super) fn modal_body<T>(ui:&mut Ui,screen:Rect,footer_buttons:usize,body:impl FnOnce(&mut Ui)->T)->T{
    ScrollArea::vertical().id_salt("modal-scroll-body").max_height(modal_body_height(screen,footer_buttons))
        .auto_shrink([false,true]).show(ui,|ui|{
            ui.set_width(ui.available_width());body(ui)
        }).inner
}

fn playlist_content(
    ui:&mut Ui, screen:Rect, p:Palette, dialog:&mut PlaylistDialog, items:&[PlaylistItem],
    loading:bool,error:&str,can_create:bool,can_modify:bool,
)->Action{
    modal_layout(ui,screen);
    let busy=dialog.pending.is_some();
    let body_action=ui.push_id(dialog.body_id,|ui|modal_body(ui,screen,2,|ui|{
        if busy {
            ui.horizontal_wrapped(|ui| { ui.spinner(); ui.weak("Выполняем запрос. Можно закрыть окно, операция продолжится."); });
        } else if !dialog.error.is_empty() {
            Frame::new().fill(p.high).corner_radius(12).inner_margin(10).show(ui, |ui| {
                ui.colored_label(ui.visuals().error_fg_color, &dialog.error);
            });
        }
        match &dialog.kind {
            Kind::Browse | Kind::Choose(_) => list_body(ui,p,dialog,items,loading,error),
            Kind::Create(track) => {
                let description=track.as_ref().map(|t|format!("Создадим плейлист и добавим «{}».",t.title))
                    .unwrap_or_else(||"Создайте плейлист и добавляйте любимые треки.".to_owned());
                heading(ui,p,"Новый плейлист",description);
                let response=dialog_name_field(ui,p,Id::new("playlist-title"),&mut dialog.input,"Например, В дорогу",!busy);
                if std::mem::take(&mut dialog.focus){response.request_focus();}
                ui.weak(format!("{} / 100 · Публичный плейлист",dialog.input.trim().chars().count()));
                if !can_create{ui.horizontal(|ui|{ui.spinner();ui.weak("Подключаем аккаунт…");});}
                if can_create&&!busy&&valid_name(&dialog.input)&&response.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter)){
                    Action::Submit
                }else{Action::None}
            }
            Kind::Delete(k)|Kind::Remove(k,_,_)=>{
                let Some(item)=items.iter().find(|p|key(p)==*k)else{return Action::Cancel};
                let (title,description)=if let Kind::Remove(_,track,_)=&dialog.kind{
                    ("Удалить трек?",format!("«{}» исчезнет из плейлиста «{}». Сам трек останется в вашей библиотеке, если был сохранён.",track.title,item.title))
                }else{
                    ("Удалить плейлист?",format!("«{}» (треков: {}) будет удалён из аккаунта. Отменить удаление нельзя.",item.title,item.track_count.max(0)))
                };
                heading(ui,p,title,description);
                Action::None
            }
        }
    })).inner;
    let footer_action=match &dialog.kind{
        Kind::Browse|Kind::Choose(_)=>{
            let mut action=Action::None;ui.add_space(6.);
            ui.horizontal_wrapped(|ui|{
                if dialog_button(ui,p,"Закрыть",false,false,true).clicked(){action=Action::Cancel;}
                if dialog_button(ui,p,"+  Создать плейлист",true,false,can_create&&!busy).clicked(){action=Action::New;}
            });
            action
        }
        Kind::Create(_)=>controls(ui,p,"Создать",false,can_create&&!busy&&valid_name(&dialog.input),false,busy),
        Kind::Delete(_)=>controls(ui,p,"Удалить",true,!busy&&can_modify,std::mem::take(&mut dialog.focus),busy),
        Kind::Remove(..)=>controls(ui,p,"Удалить трек",true,!busy&&can_modify,std::mem::take(&mut dialog.focus),busy),
    };
    if footer_action!=Action::None{footer_action}else{body_action}
}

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
        if self.s.library.can_delete_playlist(key) {
            self.catalog.playlist_dialog = Some(PlaylistDialog::new(key.uid, Kind::Delete(key)));
        }
    }

    pub(super) fn open_remove_playlist_track(&mut self, key: PlaylistKey, track: TrackItem, occurrence: usize) {
        if self.s.library.can_edit_playlist(key) {
            if let Some(owner)=self.playlist_owner(){self.catalog.playlist_dialog = Some(PlaylistDialog::new(owner, Kind::Remove(key, track, occurrence)));}
        }
    }

    pub(super) fn show_playlist(&mut self, key: PlaylistKey) {
        self.s.library.load_playlist(key);
        self.go(Page::Playlist(key));
    }

    pub(super) fn playlist_dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.catalog.playlist_dialog.take() else { return };
        // Account-switch events are asynchronous: don't submit a dialog opened for a previous owner.
        let preview=self.smoke && dialog.owner==12;
        if !preview && self.s.auth.account().map(|a| a.uid) != Some(dialog.owner) { return; }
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
        let library = self.s.library.clone();
        let mut items = library.playlists();
        if matches!(dialog.kind, Kind::Choose(_)) {
            items.retain(|p| library.can_edit_playlist(key(p)));
        }
        let can_create = preview || library.can_create_playlist(dialog.owner);
        let loading = library.playlists_loading();
        let error = library.error_text();
        let p = self.p;
        let screen = ctx.screen_rect();
        let can_modify=match &dialog.kind{
            Kind::Delete(k)=>library.can_delete_playlist(*k),
            Kind::Remove(k,..)=>library.can_edit_playlist(*k),
            _=>false,
        };
        let modal=dialog_surface(Id::new("playlist-dialog"),p,screen).show(ctx,|ui|{
            playlist_content(ui,screen,p,&mut dialog,&items,loading,&error,can_create,can_modify)
        });
        // Offline fixtures may render an enabled form but must never submit a mutation.
        if preview && modal.inner==Action::Submit {return;}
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
            let frame = Modal::new(Id::new("test-playlist")).frame(modal_frame(Palette::default(),screen))
                .show(ctx,|ui|assert_eq!(playlist_content(ui,screen,Palette::default(),&mut dialog,&items,false,"",true,true),Action::None));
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

#[test]
fn modal_footer_is_visible_and_clickable_for_small_and_normal_viewports() {
    fn check(size:Vec2,mode:&str,kind:Kind,footer:&str,expected:Action,items:&[PlaylistItem],long_error:bool){
        let ctx=Context::default();fonts(&ctx);
        let settings=SettingsStore::in_memory();
        settings.set(K::ThemeMode,V::Str(mode.into()));
        let screen=Rect::from_min_size(Pos2::ZERO,size);
        let mut dialog=PlaylistDialog::new(12,kind);
        if matches!(dialog.kind,Kind::Create(_)){dialog.input="Новый плейлист".into();}
        if long_error{dialog.error="Не удалось обновить список — попробуйте ещё раз. ".repeat(20);}
        let mut render=|events:Vec<Event>|{
            let mut action=Action::None;
            let _=ctx.run(RawInput{screen_rect:Some(screen),events,..Default::default()},|ctx|{
                let p=Palette::apply(ctx,&settings,None);
                let modal=Modal::new(Id::new("responsive-test")).frame(modal_frame(p,screen))
                    .show(ctx,|ui|playlist_content(ui,screen,p,&mut dialog,items,false,"",true,true));
                action=modal.inner;
            });
            action
        };
        // Modal area sizes are measured across frames. Test stable layout, as well
        // as a real pointer interaction with the footer after the body overflows.
        assert_eq!(render(vec![]),Action::None);
        assert_eq!(render(vec![]),Action::None);
        let get=|label:&str|ctx.data(|d|d.get_temp::<(Rect,Rect)>(Id::new(("modal-button-rect",label)))).unwrap();
        let (button,hit)=get(footer);
        let cancel_label=if footer=="+  Создать плейлист"{"Закрыть"}else{"Отмена"};
        let (cancel,cancel_hit)=get(cancel_label);
        for (r,interaction) in [(button,hit),(cancel,cancel_hit)]{
            assert!(screen.contains_rect(r),"{size:?}: action outside viewport {r:?}");
            assert!(interaction.contains_rect(r),"{size:?}: clipped hitbox {interaction:?} vs {r:?}");
            assert!(r.height()>=44., "action height {}",r.height());
        }
        let at=button.center();
        let event=|pressed|Event::PointerButton{pos:at,button:PointerButton::Primary,pressed,modifiers:Modifiers::NONE};
        render(vec![Event::PointerMoved(at),event(true)]);
        assert_eq!(render(vec![event(false)]),expected,"{size:?}: footer action click");
    }
    let item=PlaylistItem{uid:12,kind:30,title:"Очень длинное название ".repeat(25),track_count:400,..Default::default()};
    let key=key(&item);
    let long_track=TrackItem{title:"Очень длинное название трека ".repeat(25),..Default::default()};
    let items=vec![item];
    // Exact user screenshot viewport plus narrower and ordinary desktop windows.
    for size in [vec2(627.,296.),vec2(375.,260.),vec2(1150.,740.)]{
        for mode in ["dark","light"]{
            check(size,mode,Kind::Create(None),"Создать",Action::Submit,&items,false);
            check(size,mode,Kind::Create(Some(long_track.clone())),"Создать",Action::Submit,&items,true);
            check(size,mode,Kind::Browse,"+  Создать плейлист",Action::New,&items,true);
            check(size,mode,Kind::Choose(long_track.clone()),"+  Создать плейлист",Action::New,&items,true);
            check(size,mode,Kind::Delete(key),"Удалить",Action::Submit,&items,true);
            check(size,mode,Kind::Remove(key,long_track.clone(),0),"Удалить трек",Action::Submit,&items,true);
        }
    }
}
