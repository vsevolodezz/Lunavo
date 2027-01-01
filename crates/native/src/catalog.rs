use super::*;
use ym_services::ServiceError;

/// A virtualized track row owns one exact rectangle. Child widgets are clipped
/// to their cells and cannot shrink the row or move the trailing controls.
struct TrackRow {
    cover: Rect,
    text: Rect,
    duration: Option<Rect>,
    like: Option<Rect>,
    menu: Rect,
}

impl TrackRow {
    fn new(row: Rect) -> Self {
        let inset = 5_f32.min(row.width() / 4.);
        let gap = 8.;
        let mut right = row.right() - inset;
        let mut trailing = |width: f32, height: f32| {
            let r = Rect::from_center_size(pos2(right - width / 2., row.center().y), vec2(width, height));
            right -= width + gap;
            r
        };
        let menu = trailing(34_f32.min(row.width() - 2. * inset), 34.);
        let like = (row.width() >= 196.).then(|| trailing(34., 34.));
        let duration = (row.width() >= 290.).then(|| trailing(56., 34.));
        let left = row.left() + inset;
        let art_size = TRACK_ART_SIZE.min((right - left - 12.).max(0.));
        let cover = Rect::from_min_size(
            pos2(left, row.center().y - art_size / 2.),
            Vec2::splat(art_size),
        );
        let text_left = (cover.right() + gap).min(right.max(left));
        let text = Rect::from_min_max(pos2(text_left, row.top()), pos2(right.max(text_left), row.bottom()));
        Self { cover, text, duration, like, menu }
    }

    fn cell(ui: &mut Ui, id: &'static str, rect: Rect, layout: Layout) -> Ui {
        let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect).layout(layout));
        child.set_clip_rect(ui.clip_rect().intersect(rect));
        child
    }
}
fn same_catalog_scope(a:Option<&(ym_api::YmClient,i64)>,b:Option<&(ym_api::YmClient,i64)>)->bool{
    match (a,b){(Some((c,u)),Some((d,v)))=>u==v&&c.same_session(d),(None,None)=>true,_=>false}
}
impl App {
    fn sync_catalog_scope(&mut self){
        if self.smoke{return;}
        let now=self.s.auth.session().map(|(client,account)|(client,account.uid));
        if same_catalog_scope(self.catalog.scope.as_ref(),now.as_ref()){return;}
        self.clear_account_views(now);
    }
    pub(super) fn clear_account_views(&mut self,scope:Option<(ym_api::YmClient,i64)>){
        self.catalog=Catalog{scope,..Default::default()};
        self.likes=None;
        self.playlist=None;
        self.experimental=Default::default();
        self.artist_taste=Default::default();
        self.toast=None;
        self.dock=None;
        // Back navigation must not restore private catalog/list snapshots from
        // a previous account or token session.
        self.history.clear();
        if matches!(self.page,Page::Detail|Page::Playlist(_)){self.page=Page::Wave;}
    }
    fn fetch(
        &mut self,
        detail: bool,
        task: impl Future<Output = Result<Listing, ServiceError>> + Send + 'static,
    ) {
        self.sync_catalog_scope();
        let (tx, rx) = mpsc::channel();
        let scope=self.catalog.scope.clone();
        let auth=self.s.auth.clone();
        if detail {
            self.go(Page::Detail);
            self.catalog.detail = Arc::default();
        } else {
            self.catalog.results = Arc::default();
            self.go(Page::Search)
        }
        self.catalog.pending = Some((detail, rx));
        self.catalog.error.clear();
        tokio::spawn(async move {
            let current=||auth.session().is_some_and(|(live,account)|scope.as_ref().is_some_and(|(client,uid)|*uid==account.uid&&live.same_session(client)));
            if !current(){let _=tx.send(Err("Войдите в аккаунт".into()));return;}
            let result=task.await.map(|mut page|{
                page.items.tracks.retain(|t| !t.blocked());
                if matches!(&page.items.best,Some(ym_services::SearchBest::Track(t)) if t.blocked()){page.items.best=None;}
                page
            }).map_err(|e|e.to_string());
            if current(){let _=tx.send(result);}
        });
    }
    pub fn poll(&mut self) {
        self.sync_catalog_scope();
        if let Some((detail, rx)) = &self.catalog.pending {
            let detail = *detail;
            let result = match rx.try_recv() {
                Ok(x) => x,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err("Загрузка прервана".into()),
            };
            self.catalog.pending = None;
            match result {
                Ok(page) if detail => self.catalog.detail = Arc::new(page),
                Ok(page) => self.catalog.results = Arc::new(page),
                Err(e) => self.catalog.error = e,
            }
        }
    }
    fn search(&mut self) {
        self.catalog.search_at = None;
        if self.s.auth.account().is_none() {
            return;
        }
        let query = self.catalog.query.trim().to_owned();
        if query.is_empty() {
            return;
        }
        let kind = self.catalog.kind;
        let c = self.s.catalog.clone();
        self.fetch(false, async move {
            Ok(Listing {
                items: c.search(&query, kind).await?,
                ..Default::default()
            })
        })
    }
    pub fn album(&mut self, id: String) {
        let c = self.s.catalog.clone();
        self.fetch(true, async move {
            let a = c.album(&id).await?;
            let item = a.info.item;
            Ok(Listing {
                title: item.title,
                subtitle: format!(
                    "{}  ·  {}  ·  {}  ·  {}",
                    item.artists,
                    item.year,
                    item.kind,
                    clock(a.info.duration_ms)
                ),
                cover: item.cover,
                favorite:Some((ym_api::client::experiments_collection::FavoriteKind::Album,item.album_id)),
                items: SearchResults {
                    tracks: a.tracks,
                    ..Default::default()
                },
            })
        })
    }
    pub fn artist(&mut self, id: String) {
        let c = self.s.catalog.clone();
        self.fetch(true, async move {
            let mut a = c.artist(&id).await?;
            a.albums.append(&mut a.also_albums);
            Ok(Listing {
                title: a.info.item.name,
                subtitle: format!(
                    "{} слушателей за месяц  ·  {}",
                    a.info.listeners, a.info.item.genres
                ),
                cover: a.info.item.cover,
                favorite:Some((ym_api::client::experiments_collection::FavoriteKind::Artist,a.info.item.artist_id)),
                items: SearchResults {
                    tracks: a.popular,
                    artists: a.similar,
                    albums: a.albums,
                    ..Default::default()
                },
            })
        })
    }
    // These are catalog GETs only; opening the browser does not touch the player.
    pub(super) fn similar_to(&mut self, track: &TrackItem) {
        let Some((track_id,_))=ym_api::items::catalog_identity(track) else{return};
        let Some((client,account))=self.s.auth.session() else{return};
        let auth=self.s.auth.clone();let id=track_id.to_owned();let title=track.title.clone();
        self.fetch(true,async move{
            let mut tracks=client.similar_tracks(&id).await?;
            if !auth.session().is_some_and(|(c,a)|a.uid==account.uid&&c.same_session(&client)){return Err(ServiceError::NotSignedIn);}
            tracks.retain(|t|t.available&&!t.blocked()&&ym_api::items::catalog_identity(t).is_some_and(|(tid,_)|tid!=id));
            Ok(Listing{title:format!("Похожие треки · {title}"),
                subtitle:if tracks.is_empty(){"Похожие треки не найдены.".into()}else{"Похожие треки".into()},
                items:SearchResults{tracks,..Default::default()},..Default::default()})
        });
    }
    pub(super) fn similar_artist(&mut self,id:&str,name:&str) {
        if !artist_actions::valid_artist_id(id){return;}
        let Some((client,account))=self.s.auth.session() else{return};
        let auth=self.s.auth.clone();let id=id.to_owned();let name=name.to_owned();
        self.fetch(true,async move{
            let mut artists=client.similar_artists(&id).await?;
            if !auth.session().is_some_and(|(c,a)|a.uid==account.uid&&c.same_session(&client)){return Err(ServiceError::NotSignedIn);}
            artists.retain(|a|!a.name.trim().is_empty()&&a.artist_id!=id);
            Ok(Listing{title:format!("Похожие исполнители · {name}"),
                subtitle:if artists.is_empty(){"Похожие исполнители не найдены.".into()}else{"Похожие исполнители".into()},
                items:SearchResults{artists,..Default::default()},..Default::default()})
        });
    }
    pub(super) fn artist_card(&mut self,ui:&mut Ui,a:&ym_api::ArtistItem)->bool{
        ui.vertical(|ui|{
            let clicked=self.card(ui,&a.name,&a.cover,"Исполнитель");
            ui.menu_button(symbol("more_horiz",20.),|ui|self.artist_actions(ui,&a.artist_id,&a.name))
                .response.on_hover_text("Действия с исполнителем");
            clicked
        }).inner
    }
    pub fn context(&mut self, ui: &mut Ui, t: &TrackItem) {
        self.track_context(ui, t, None);
    }
    fn track_context(&mut self, ui: &mut Ui, t: &TrackItem, source: Option<(PlaylistKey, usize)>) {
        let s = self.s.clone();
        let seed = format!("track:{}", t.track_id);
        let pinned = s.library.is_wave_pinned(&seed);
        if ui
            .button(if pinned {
                "Открепить волну"
            } else {
                "Закрепить волну"
            })
            .clicked()
        {
            if pinned {
                s.library.unpin_wave(seed)
            } else {
                s.library.pin_wave(seed)
            }
            ui.close_menu()
        }
        if ui.button("Добавить в очередь").clicked() {
            s.player.enqueue(t.clone());
            ui.close_menu();
        }
        if ui.button("Волна по треку").clicked() {
            s.wave
                .play_station(format!("track:{}", t.track_id), t.title.clone());
            ui.close_menu()
        }
        for artist in &t.artist_refs {
            if ui
                .button(format!("Исполнитель · {}", artist.name))
                .clicked()
            {
                self.artist(artist.id.clone());
                ui.close_menu()
            }
            if ui.button(format!("Волна · {}", artist.name)).clicked() {
                s.wave
                    .play_station(format!("artist:{}", artist.id), artist.name.clone());
                ui.close_menu()
            }
            ui.menu_button(format!("Рекомендации · {}",artist.name),|ui|self.artist_actions(ui,&artist.id,&artist.name));
        }
        if !t.album_id.is_empty() && ui.button("Открыть альбом").clicked() {
            self.album(t.album_id.clone());
            ui.close_menu()
        }
        if ui.add_enabled(!t.blocked()&&ym_api::items::catalog_identity(t).is_some_and(|(_,album)|album.is_some())&&s.auth.account().is_some(),
            Button::new("Добавить в плейлист…")).clicked()
        {
            self.open_choose_playlist(t.clone());
            ui.close_menu();
        }
        if let Some((key, occurrence)) = source.filter(|(k, _)| s.library.can_edit_playlist(*k)) {
            if ui.button("Удалить из плейлиста…").clicked() {
                self.open_remove_playlist_track(key, t.clone(), occurrence);
                ui.close_menu();
            }
        }
        if ui.button("Не нравится").clicked() {
            s.library.dislike(t.clone());
            ui.close_menu()
        }
        ui.menu_button("Поделиться", |ui| {
            let mut share = |label: &str, path: String| {
                if ui.button(label).clicked() {
                    ui.ctx()
                        .copy_text(format!("https://music.yandex.ru/{path}"));
                    self.toast = Some((std::time::Instant::now(), "Ссылка скопирована".into()));
                    ui.close_menu();
                }
            };
            share("Ссылка на трек", format!("track/{}", t.track_id));
            if !t.album_id.is_empty() {
                share("Ссылка на альбом", format!("album/{}", t.album_id));
            }
            for artist in &t.artist_refs {
                share(
                    &format!("Ссылка на {}", artist.name),
                    format!("artist/{}", artist.id),
                );
            }
        });
        if ui.add_enabled(ym_api::items::catalog_identity(t).is_some()&&s.auth.account().is_some(),Button::new("Похожие треки")).clicked(){
            self.similar_to(t);ui.close_menu();
        }
        ui.separator();
        if ui.button("Открыть очередь").clicked() {
            if self.dock != Some(Page::Queue) {
                self.go(Page::Queue);
            }
            ui.close_menu();
        }
        if ui.button("Настройки звука").clicked() {
            self.tab = 1;
            self.go(Page::Settings);
            ui.close_menu();
        }
    }
    pub fn tracks(&mut self, ui: &mut Ui, tracks: &[TrackItem], now: &PlayerSnapshot) {
        self.track_list(ui, tracks, now, self.page)
    }
    pub fn track_list(
        &mut self,
        ui: &mut Ui,
        tracks: &[TrackItem],
        now: &PlayerSnapshot,
        page: Page,
    ) {
        let s = self.s.clone();
        let filter_id = Id::new(if self.dock.is_some() && page == Page::Queue {
            "queue-filter"
        } else {
            "list-filter"
        });
        use ym_api::items::contexts;
        let pair=match page{Page::Likes=>contexts::LIKED,Page::Playlist(_)=>contexts::PLAYLIST,Page::Search=>contexts::SEARCH,Page::Detail=>match self.catalog.detail.favorite.as_ref().map(|(kind,_)|kind){Some(ym_api::client::experiments_collection::FavoriteKind::Album)=>contexts::ALBUM,Some(ym_api::client::experiments_collection::FavoriteKind::Artist)=>contexts::ARTIST,_=>("track",contexts::DEFAULT_FROM)},_=>("track",contexts::DEFAULT_FROM)};
        let mut context=PlayContext::new(pair.0,pair.1);
        if let Page::Playlist(k) = page {
            context.kind = "playlist".into();
            context.playlist_id = Some(k.id())
        }
        if tracks.is_empty() && page==Page::Likes {
            let total=s.library.liked_total();
            if total>0 { ui.weak(format!("Треков · {total}")); }
        }
        if !tracks.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.weak(format!("Треков · {}", if page==Page::Likes {s.library.liked_total()} else {tracks.len()}));
                if self.catalog.filter.is_none() && icon(ui, "search", "Найти в списке")
                {
                    self.catalog.filter = Some(String::new());
                    ui.memory_mut(|m| m.request_focus(filter_id));
                }
                if page != Page::Queue && ui.add_enabled(page!=Page::Likes || tracks.iter().any(|t|t.available),Button::new("Вперемешку")).clicked() {
                    s.player.shuffle_from(tracks.to_vec(), context.clone());
                }
            });
        }
        let mut close = false;
        if let Some(filter) = self.catalog.filter.as_mut() {
            ui.horizontal(|ui| {
                let r = ui.add(
                    TextEdit::singleline(filter)
                        .id(filter_id)
                        .desired_width((ui.available_width() - 54.).max(60.))
                        .hint_text("Найти в списке"),
                );
                close = icon(ui, "close", "Закрыть фильтр")
                    || r.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape));
            });
        }
        if close {
            self.catalog.filter = None
        }
        let found = self
            .catalog
            .filter
            .as_deref()
            .filter(|q| !q.trim().is_empty())
            .map(|query| {
                use ym_services::trackfilter::{matches, normalize, query_words};
                let words = query_words(query);
                tracks
                    .iter()
                    .enumerate()
                    .filter_map(|(i, t)| {
                        let text = normalize(&format!(
                            "{} {} {} {}",
                            t.title, t.version, t.artists, t.album
                        ));
                        matches(&text, &words).then_some(i)
                    })
                    .collect::<Vec<_>>()
            });
        let count = found.as_ref().map_or(tracks.len(), Vec::len);
        if count == 0 && found.is_some() {
            ui.weak("Нет совпадений. Попробуйте другое название или имя.");
            return;
        }
        ScrollArea::vertical()
            .id_salt((page, self.catalog.filter.as_deref()))
            .auto_shrink([false, false])
            .show_rows(ui, TRACK_ROW_HEIGHT, count, |ui, range| {
                for row in range {
                    let i = found.as_ref().map_or(row, |idx| idx[row]);
                    let t = &tracks[i];
                    let active = if page == Page::Queue {
                        now.current_index == i as i32
                    } else {
                        now.track.as_ref().is_some_and(|x| x.track_id == t.track_id)
                    };
                    let source = if let Page::Playlist(key) = page {
                        let occurrence = tracks[..i].iter().filter(|item| item.track_id == t.track_id && item.album_id == t.album_id).count();
                        Some((key, occurrence))
                    } else { None };
                    let size = vec2(ui.available_width(), TRACK_ROW_HEIGHT);
                    let row_rect = Rect::from_min_size(ui.next_widget_position(), size);
                    ui.allocate_new_ui(UiBuilder::new().id_salt(i)
                        .max_rect(row_rect).layout(Layout::top_down(Align::Min)), |ui| {
                        // Reserve precisely one row in the scroll area's virtual grid.
                        ui.set_min_size(size);
                        if page == Page::Likes && !t.available {
                            // This row is information only: no cover/links, menus, or queue hitboxes.
                            ui.add_space(8.);
                            ui.add(Label::new(RichText::new(&t.title).color(self.p.muted)).truncate());
                            let detail=if t.artists.trim().is_empty() {"Недоступен".to_owned()} else {format!("{} · Недоступен", t.artists)};
                            ui.add(Label::new(RichText::new(detail).size(13.).color(self.p.muted)).truncate());
                            return;
                        }
                        let row = TrackRow::new(row_rect);
                        ui.painter().rect_filled(
                            row_rect, ROW_RADIUS,
                            if active { self.p.panel.lerp_to_gamma(self.p.accent, 0.12) }
                            else if ui.rect_contains_pointer(row_rect) { self.p.high }
                            else { self.p.panel },
                        );
                        let cover_clicked = if row.cover.width() > 0. {
                            let mut cover_ui = TrackRow::cell(ui, "cover", row.cover, Layout::top_down(Align::Min));
                            let cover = self.art.draw(&mut cover_ui, &t.cover, row.cover.width(), self.p);
                            cover.context_menu(|ui| self.track_context(ui, t, source));
                            cover.clicked()
                        } else { false };

                        if row.text.width() > 0. {
                            let mut text_ui = TrackRow::cell(ui, "labels", row.text, Layout::top_down(Align::Min));
                            text_ui.spacing_mut().item_spacing.y = 2.;
                            text_ui.spacing_mut().interact_size.y = 18.;
                            text_ui.add_space(10.);
                            text_ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.;
                                if t.explicit && ui.available_width() >= 36. {
                                    ui.label(symbol("explicit", 16.).color(self.p.muted))
                                        .on_hover_text("Ненормативная лексика");
                                }
                                ui.add(Label::new(RichText::new(t.title.trim()).size(16.).color(
                                    if active { self.p.accent } else { self.p.ink }
                                )).truncate().selectable(false));
                            });
                            text_ui.add(Label::new(RichText::new(&t.artists).size(13.).color(self.p.muted))
                                .truncate().selectable(false));
                        }
                        let response = ui.interact(row.text, ui.id().with("track-text"), Sense::click())
                            .on_hover_text(format!("{}\n{}", t.title, t.artists));
                        response.context_menu(|ui| self.track_context(ui, t, source));
                        if response.clicked() || cover_clicked {
                            if page == Page::Queue {
                                if active { s.player.toggle_play() }
                                else { s.player.play_index(i) }
                            } else {
                                s.player.play_items(tracks.to_vec(), i, context.clone(), None)
                            }
                        }

                        if let Some(rect) = row.duration {
                            ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(
                                rect.right_center(), Align2::RIGHT_CENTER, clock(t.duration_ms),
                                FontId::proportional(13.), self.p.muted,
                            );
                        }
                        if let Some(rect) = row.like {
                            let mut cell = TrackRow::cell(ui, "like", rect, Layout::centered_and_justified(Direction::TopDown));
                            cell.spacing_mut().button_padding = vec2(0., 0.);
                            let liked = s.library.is_liked(&t.track_id);
                            if cell.add(Button::new(heart(liked, 20.).color(if liked {
                                self.p.accent
                            } else {
                                self.p.muted
                            })).frame(false).min_size(rect.size()))
                                .on_hover_text(if liked { "Убрать из любимых" } else { "Нравится" })
                                .clicked()
                            {
                                s.library.toggle_like(t.clone());
                            }
                        }
                        let mut menu_ui = TrackRow::cell(ui, "more", row.menu, Layout::centered_and_justified(Direction::TopDown));
                        menu_ui.spacing_mut().button_padding = vec2(0., 0.);
                        menu::menu_custom_button(
                            &mut menu_ui,
                            Button::new(symbol("more_horiz", 22.)).frame(false).min_size(row.menu.size()),
                            |ui| self.track_context(ui, t, source),
                        ).response.on_hover_text("Действия с треком");
                    });
                }
            });
    }
    pub fn browser(&mut self, ui: &mut Ui, now: &PlayerSnapshot) {
        let s = self.s.clone();
        if !s.library.error_text().is_empty() {
            ui.label(s.library.error_text());
        }
        match self.page {
            Page::Likes => {
                ui.horizontal_wrapped(|ui| {
                    ui.heading("Мне нравится");
                    if ui.button("Альбомы и исполнители").clicked(){self.open_experiment(experiments::Tab::Favorites);}
                    if ui.button("Не рекомендовать исполнителей").clicked(){self.open_experiment(experiments::Tab::ArtistDislikes);}
                    if ui.button("Обновить коллекцию").clicked(){s.library.refresh();}
                    if ui.ctx().screen_rect().width() < 880. && ui.button("Плейлисты…").clicked() {
                        self.open_browse_playlists();
                    }
                    if ui.button("Сохранённые файлы").clicked(){self.open_experiment(experiments::Tab::SavedFiles);}
                });
                if s.auth.account().is_none() {
                    ui.add_space(16.);
                    ui.label("Войдите, чтобы слушать любимые треки на этом устройстве.");
                    if ui.button("Войти в Яндекс").clicked() {
                        self.tab = 3;
                        self.go(Page::Settings)
                    }
                    return;
                }
                if s.library.liked_loading() {
                    ui.horizontal(|ui| { ui.spinner(); ui.weak("Загрузка любимых треков…"); });
                }
                let likes = self
                    .likes
                    // Explicit account likes are not a recommendation feed. The
                    // hard-coded feed artist filter must not hide collection members.
                    .get_or_insert_with(|| Arc::new(s.library.liked()))
                    .clone();
                let notice=s.library.liked_notice();
                if let Some(text)=&notice { ui.weak(text); }
                if likes.is_empty() && notice.is_none() && !s.library.liked_loading() && s.library.error_text().is_empty() {
                    ui.add_space(16.);
                    ui.weak("Здесь появятся треки, которым вы поставите отметку «Нравится»." );
                } else {
                    self.tracks(ui, &likes, now);
                }
                return;
            }
            Page::Playlist(k) => {
                let title = s.library.playlists().into_iter()
                    .find(|x| x.uid == k.uid && x.kind == k.kind)
                    .map(|p| p.title).unwrap_or_else(|| if self.smoke{"Тестовый плейлист".into()}else{"Плейлист".into()});
                if playlist_heading(ui, self.p, &title, s.library.can_delete_playlist(k))
                    .is_some_and(|r| r.clicked()) {
                    self.open_delete_playlist(k);
                }
                self.playlist_actions(ui,k);
                if self.playlist.as_ref().is_none_or(|(id, _)| *id != k) {
                    self.playlist = s.library.playlist_tracks(k).map(|mut list| {
                        list.retain(|t| !t.blocked());
                        (k, Arc::new(list))
                    })
                }
                if let Some((_, rows)) = self.playlist.clone() {
                    if rows.is_empty() { ui.weak("В этом плейлисте пока нет треков."); }
                    else { self.tracks(ui, &rows, now); }
                } else if s.library.error_text().is_empty() {
                    ui.horizontal(|ui| { ui.spinner(); ui.weak("Загрузка плейлиста…"); });
                } else if ui.button("Повторить загрузку").clicked() {
                    s.library.load_playlist(k);
                }
                return;
            }
            Page::Queue => {
                ui.heading("Очередь");
                if now.queue.is_empty() {
                    ui.weak("Включите трек, чтобы увидеть очередь.");
                }
                self.tracks(ui, &now.queue, now);
                return;
            }
            Page::Search => {
                ui.heading("Поиск");
                ui.add_space(12.);
                let mut submit = false;
                let mut reset = false;
                let mut changed = false;
                Frame::new()
                    .fill(self.p.high)
                    .corner_radius(13)
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 36.),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                submit = icon(ui, "search", "Искать сейчас");
                                let input = ui.add(
                                    TextEdit::singleline(&mut self.catalog.query)
                                        .id(Id::new("query"))
                                        .frame(false)
                                        .font(FontId::proportional(17.))
                                        .hint_text("Трек, альбом, исполнитель или плейлист")
                                        .desired_width((ui.available_width() - 54.).max(40.)),
                                );
                                changed = input.changed();
                                submit |=
                                    input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                if !self.catalog.query.is_empty() {
                                    reset = icon(ui, "close", "Очистить запрос");
                                }
                            },
                        );
                    });
                if reset {
                    self.catalog.query.clear();
                    ui.memory_mut(|m| m.request_focus(Id::new("query")));
                }
                if changed || reset {
                    self.catalog.pending = None;
                    self.catalog.results = Arc::default();
                    self.catalog.error.clear();
                    self.catalog.search_at = (!self.catalog.query.trim().is_empty()
                        && s.auth.account().is_some())
                    .then(|| std::time::Instant::now() + Duration::from_millis(350));
                }
                if submit
                    || self
                        .catalog
                        .search_at
                        .is_some_and(|t| t <= std::time::Instant::now())
                {
                    self.search()
                } else if let Some(t) = self.catalog.search_at {
                    ui.ctx().request_repaint_after(
                        t.saturating_duration_since(std::time::Instant::now()),
                    );
                }
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui| {
                    for (k, name) in [
                        (SearchKind::All, "Всё"),
                        (SearchKind::Tracks, "Треки"),
                        (SearchKind::Albums, "Альбомы"),
                        (SearchKind::Artists, "Исполнители"),
                        (SearchKind::Playlists, "Плейлисты"),
                    ] {
                        if ui
                            .selectable_value(&mut self.catalog.kind, k, name)
                            .changed()
                        {
                            self.search()
                        }
                    }
                });
            }
            _ => {
                if icon(ui, "arrow_back", "Назад") {
                    self.back();
                    return;
                }
            }
        }
        if self.catalog.pending.is_some() || self.catalog.search_at.is_some() {
            ui.add_space(20.);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Загрузка…");
            });
            return;
        }
        if !self.catalog.error.is_empty() {
            ui.label(&self.catalog.error);
            if self.page == Page::Search && ui.button("Повторить поиск").clicked() {
                self.search()
            }
            return;
        }
        if self.page == Page::Search
            && self.catalog.results.items.is_empty()
            && self.catalog.results.items.best.is_none()
        {
            let login = s.auth.account().is_none();
            let idle = self.catalog.query.trim().is_empty();
            ui.add_space((ui.available_height() - 145.).clamp(0., 48.));
            ui.vertical_centered(|ui| {
                ui.label(
                    symbol(
                        if login {
                            "account_circle"
                        } else if idle {
                            "travel_explore"
                        } else {
                            "search_off"
                        },
                        48.,
                    )
                    .color(self.p.accent),
                );
                ui.add_space(10.);
                ui.heading(if login {
                    "Войдите, чтобы искать"
                } else if idle {
                    "Что послушаем?"
                } else {
                    "Ничего не нашлось"
                });
                ui.add_space(6.);
                if login {
                    if ui.button("Войти в Яндекс Музыку").clicked() {
                        self.tab = 3;
                        self.go(Page::Settings)
                    }
                } else {
                    ui.weak(if idle {
                        "Начните вводить название или имя исполнителя"
                    } else {
                        "Измените запрос или выберите другую категорию"
                    });
                }
            });
            return;
        }
        let page = if self.page == Page::Detail {
            self.catalog.detail.clone()
        } else {
            self.catalog.results.clone()
        };
        let r = &page.items;
        if self.page == Page::Search && self.catalog.kind == SearchKind::All {
            use ym_services::SearchBest;
            if let Some(best) = &r.best {
                let (title, cover, label): (&str, &str, &str) = match best {
                    SearchBest::Album(a) => (&a.title, &a.cover, "Альбом"),
                    SearchBest::Artist(a) => (&a.name, &a.cover, "Исполнитель"),
                    SearchBest::Track(t) => (&t.title, &t.cover, "Трек"),
                    SearchBest::Playlist(p) => (&p.title, &p.cover, "Плейлист"),
                };
                let card = Frame::new()
                    .fill(self.p.panel)
                    .corner_radius(26)
                    .inner_margin(14)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let img = self.art.draw(ui, cover, 78., self.p);
                            ui.vertical(|ui| {
                                ui.colored_label(self.p.accent, label);
                                ui.heading(title);
                            });
                            img.clicked()
                        })
                        .inner
                    });
                if let SearchBest::Artist(a)=best {
                    ui.menu_button("Действия с исполнителем",|ui|self.artist_actions(ui,&a.artist_id,&a.name));
                }
                if card.inner || card.response.interact(Sense::click()).clicked() {
                    match best {
                        SearchBest::Album(a) => self.album(a.album_id.clone()),
                        SearchBest::Artist(a) => self.artist(a.artist_id.clone()),
                        SearchBest::Track(t) => s.player.play_items(
                            vec![t.clone()],
                            0,
                            PlayContext::new("track", "desktop"),
                            None,
                        ),
                        SearchBest::Playlist(p) => {
                            let key = PlaylistKey {
                                uid: p.uid,
                                kind: p.kind,
                            };
                            s.library.load_playlist(key);
                            self.go(Page::Playlist(key))
                        }
                    }
                }
            }
        }
        if !page.title.is_empty() {
            ui.horizontal(|ui| {
                self.art.draw(ui, &page.cover, 100., self.p);
                ui.vertical(|ui| {
                    ui.heading(&page.title);
                    ui.label(&page.subtitle);
                    if !r.tracks.is_empty() && ui.button("Слушать").clicked() {
                        use ym_api::items::contexts;
                        let pair=match page.favorite.as_ref().map(|(kind,_)|kind){
                            Some(ym_api::client::experiments_collection::FavoriteKind::Album)=>contexts::ALBUM,
                            Some(ym_api::client::experiments_collection::FavoriteKind::Artist)=>contexts::ARTIST,
                            _=>("track",contexts::DEFAULT_FROM),
                        };
                        s.player.play_items(r.tracks.clone(),0,PlayContext::new(pair.0,pair.1),None)
                    }
                });
            });
        }
        if let Some((kind,id))=&page.favorite {
            ui.horizontal_wrapped(|ui|{
                self.favorite_controls(ui,*kind,id);
                if *kind==ym_api::client::experiments_collection::FavoriteKind::Artist {
                    ui.menu_button("Действия с исполнителем",|ui|self.artist_actions(ui,id,&page.title));
                }
            });
        }
        if !r.albums.is_empty() || !r.artists.is_empty() || !r.playlists.is_empty() {
            ScrollArea::horizontal().id_salt("cards").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for artist in &r.artists {
                        if self.artist_card(ui, artist) {
                            self.artist(artist.artist_id.clone())
                        }
                    }
                    for album in &r.albums {
                        if self.card(ui, &album.title, &album.cover, &album.artists) {
                            self.album(album.album_id.clone())
                        }
                    }
                    for list in &r.playlists {
                        if self.card(ui, &list.title, &list.cover, "Плейлист") {
                            let k = PlaylistKey {
                                uid: list.uid,
                                kind: list.kind,
                            };
                            s.library.load_playlist(k);
                            self.go(Page::Playlist(k));
                        }
                    }
                });
            });
        }
        self.tracks(ui, &r.tracks, now);
    }
    pub(super) fn card(&mut self, ui: &mut Ui, title: &str, cover: &str, subtitle: &str) -> bool {
        Frame::new()
            .fill(self.p.panel)
            .corner_radius(CARD_RADIUS)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(124.);
                ui.vertical(|ui| {
                    let r = self.art.draw(ui, cover, 116., self.p);
                    let name = ui.add(Label::new(title).truncate().sense(Sense::click()));
                    ui.add(
                        Label::new(RichText::new(subtitle).size(12.).color(self.p.muted))
                            .truncate(),
                    );
                    r.clicked() || name.clicked()
                })
                .inner
            })
            .inner
    }
}


#[test]
fn track_row_columns_stay_aligned_and_inside_every_row() {
    for width in [48., 120., 195., 196., 289., 290., 320., 410., 1280.] {
        let first = Rect::from_min_size(pos2(19., 50.), vec2(width, TRACK_ROW_HEIGHT));
        let second = first.translate(vec2(0., TRACK_ROW_HEIGHT + 8.));
        let cols = TrackRow::new(first);
        let next = TrackRow::new(second);
        assert!(first.contains_rect(cols.cover) && first.contains_rect(cols.text) && first.contains_rect(cols.menu), "{width}: {first:?}");
        assert_eq!(cols.menu.right(), next.menu.right());
        assert_eq!(cols.cover.center().y, first.center().y);
        assert_eq!(cols.cover.size().x, cols.cover.size().y);
        assert!(cols.cover.width() <= TRACK_ART_SIZE);
        assert!(cols.text.right() <= cols.menu.left());
        assert!(!cols.cover.intersects(next.cover));
        if let Some(like) = cols.like {
            assert!(first.contains_rect(like));
            assert!(cols.text.right() < like.left() && like.right() < cols.menu.left());
        }
        if let Some(duration) = cols.duration {
            assert!(first.contains_rect(duration));
            assert!(cols.text.right() < duration.left());
            assert!(duration.right() < cols.like.unwrap().left());
        }
    }
}

#[test]
fn track_row_children_do_not_change_parent_height_or_right_edge() {
    let ctx = Context::default();
    fonts(&ctx);
    let mut art = Art::default();
    for width in [270., 1060.] {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 420.))), ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                ScrollArea::vertical().show_rows(ui, TRACK_ROW_HEIGHT, 50, |ui, range| {
                    let mut last: Option<Rect> = None;
                    let long_title = "Очень длинное название".repeat(12);
                    for i in range {
                        let title = if i % 2 == 0 { "Короткое" } else { long_title.as_str() };
                        let size = vec2(ui.available_width(), TRACK_ROW_HEIGHT);
                        let row_rect = Rect::from_min_size(ui.next_widget_position(), size);
                        let spacing = ui.spacing().item_spacing.y;
                        let cells = TrackRow::new(row_rect);
                        let response = ui.allocate_new_ui(UiBuilder::new().id_salt(i)
                            .max_rect(row_rect).layout(Layout::top_down(Align::Min)), |row| {
                            row.set_min_size(size);
                            let mut cover = TrackRow::cell(row, "cover", cells.cover, Layout::top_down(Align::Min));
                            let cover_response = art.draw(&mut cover, "", cells.cover.width(), Palette::default());
                            assert!(cells.cover.contains_rect(cover_response.rect));
                            let mut text = TrackRow::cell(row, "text", cells.text, Layout::top_down(Align::Min));
                            text.add(Label::new(title).truncate().selectable(false));
                            let mut menu = TrackRow::cell(row, "menu", cells.menu, Layout::centered_and_justified(Direction::TopDown));
                            menu.spacing_mut().button_padding = Vec2::ZERO;
                            let response = menu::menu_custom_button(&mut menu, Button::new(symbol("more_horiz", 22.))
                                .frame(false).min_size(cells.menu.size()), |_| {}).response;
                            assert!(cells.menu.contains_rect(response.rect));
                        }).response;
                        assert_eq!(response.rect, row_rect);
                        if let Some(prev) = last {
                            assert!((row_rect.top() - prev.bottom() - spacing).abs() <= 0.01);
                            assert_eq!(prev.right(), row_rect.right());
                        }
                        last = Some(row_rect);
                    }
                });
            });
        });
    }
}

#[test]
fn catalog_scope_distinguishes_reauth_and_account_changes(){
    let client=ym_api::YmClient::new(Some("fixture-a".into())).unwrap();
    let same=(client.clone(),12);
    let initial=(client.clone(),12);
    let other_uid=(client,13);
    let reauth=(ym_api::YmClient::new(Some("fixture-a".into())).unwrap(),12);
    assert!(same_catalog_scope(Some(&initial),Some(&same)));
    assert!(!same_catalog_scope(Some(&initial),Some(&other_uid)));
    assert!(!same_catalog_scope(Some(&initial),Some(&reauth)));
    assert!(!same_catalog_scope(Some(&initial),None));
}
