//! Account-scoped preferences sourced from Yandex's artist-dislike endpoints.
//! These actions never send track dislikes, playback or Rotor feedback.
use super::*;
use ym_api::{ArtistItem, YmClient};
use std::time::Instant;

#[derive(Default)]
pub(super) struct ArtistTaste {
    scope: Option<(YmClient,i64)>,
    rows: Option<Vec<ArtistItem>>,
    confirm:Option<(ArtistItem,bool)>,
    last_loaded: Option<Instant>,
    pending: Option<(bool,mpsc::Receiver<Result<TasteOutcome,String>>)>,
    error: Option<String>,
}
enum TasteOutcome {
    Loaded(Vec<ArtistItem>),
    Changed(ArtistItem,bool),
}
pub(super) fn valid_artist_id(id:&str)->bool {
    !id.is_empty() && id.len()<=32 && id.bytes().all(|b|b.is_ascii_digit()) && id.bytes().any(|b|b!=b'0')
}
impl ArtistTaste {
    pub(super) fn smoke_confirmation()->Self {
        Self{confirm:Some((ArtistItem{artist_id:"42".into(),name:"Тестовый исполнитель".into(),..Default::default()},true)),rows:Some(vec![]),..Default::default()}
    }
    pub(super) fn confirmation_open(&self)->bool{self.confirm.is_some()}
    fn ready(&self)->bool { self.rows.is_some() && self.pending.is_none() && self.error.is_none() }
    fn contains(&self,id:&str)->bool {self.rows.as_ref().is_some_and(|rows|rows.iter().any(|a|a.artist_id==id))}
    fn apply_confirmed(&mut self, artist:ArtistItem, disliked:bool) {
        if let Some(rows)=&mut self.rows {
            rows.retain(|a|a.artist_id!=artist.artist_id);
            if disliked {rows.push(artist);}
        }
    }
}

impl App {
    fn sync_artist_taste(&mut self) {
        let session=self.s.auth.session().map(|(c,a)|(c,a.uid));
        let same=match (self.artist_taste.scope.as_ref(),session.as_ref()) {
            (Some((a,u)),Some((b,v)))=>u==v&&a.same_session(b),
            (None,None)=>true,
            _=>false,
        };
        if !same {self.artist_taste=ArtistTaste{scope:session,..Default::default()};}
    }
    pub(super) fn artist_taste_busy(&self)->bool {self.artist_taste.pending.is_some()}
    pub(super) fn invalidate_artist_taste(&mut self) {
        // An artist like may change the corresponding server dislike setting.
        self.artist_taste.rows=None;
        self.artist_taste.last_loaded=None;
        self.artist_taste.error=None;
    }
    fn start_artist_taste_request(&mut self, change:Option<(ArtistItem,bool)>) {
        self.sync_artist_taste();
        if self.smoke || self.artist_taste.pending.is_some() || self.experimental_request_busy(){return;}
        let Some((client,uid))=self.artist_taste.scope.clone().filter(|(_,uid)|*uid>0) else{return};
        if let Some((a,dislike))=&change {
            if !self.artist_taste.ready() || !valid_artist_id(&a.artist_id)
                || self.artist_taste.contains(&a.artist_id)==*dislike {return;}
        }
        let changing=change.is_some();
        let auth=self.s.auth.clone();
        let (tx,rx)=mpsc::channel();
        self.artist_taste.error=None;
        self.artist_taste.pending=Some((changing,rx));
        tokio::spawn(async move {
            let current=||auth.session().is_some_and(|(c,a)|a.uid==uid&&c.same_session(&client));
            if !current(){return;}
            let result=if let Some((artist,dislike))=change {
                let ack=if dislike {client.users_dislikes_artists_add(uid,&artist.artist_id).await}
                    else {client.users_dislikes_artists_remove(uid,&artist.artist_id).await};
                ack.map(|_|TasteOutcome::Changed(artist,dislike))
                    .map_err(|_|"Не удалось подтвердить изменение. Обновите список перед повтором.".into())
            } else {
                client.users_dislikes_artists(uid).await.map(TasteOutcome::Loaded)
                    .map_err(|_|"Не удалось загрузить список исполнителей.".into())
            };
            if current(){let _=tx.send(result);}
        });
    }
    pub(super) fn load_artist_taste(&mut self,force:bool) {
        self.sync_artist_taste();
        let stale=self.artist_taste.last_loaded.is_none_or(|t|t.elapsed()>=Duration::from_secs(60));
        if force || (self.artist_taste.error.is_none()&&stale){self.start_artist_taste_request(None);}
    }
    pub(super) fn poll_artist_taste(&mut self,ctx:&Context) {
        self.sync_artist_taste();
        let Some((changing,rx))=self.artist_taste.pending.as_ref() else{return};
        let changing=*changing;
        let result=match rx.try_recv(){
            Ok(result)=>result,
            Err(mpsc::TryRecvError::Empty)=>{ctx.request_repaint_after(Duration::from_millis(100));return;},
            Err(_)=>Err("Запрос прерван. Обновите список исполнителей.".into()),
        };
        self.artist_taste.pending=None;
        match result {
            Ok(TasteOutcome::Loaded(rows))=>{
                self.artist_taste.rows=Some(rows);
                self.artist_taste.last_loaded=Some(Instant::now());
            }
            Ok(TasteOutcome::Changed(artist,disliked))=>{
                self.artist_dislike_confirmed(&artist.artist_id,disliked);
                self.artist_taste.apply_confirmed(artist,disliked);
                self.toast=Some((Instant::now(),if disliked{
                    "Отметка «Не рекомендовать» сохранена в Яндекс Музыке.".into()
                }else{"Отметка «Не рекомендовать» снята.".into()}));
            }
            Err(error)=>{
                if changing {self.toast=Some((Instant::now(),error.clone()));}
                self.artist_taste.error=Some(error);
            }
        }
    }

    pub(super) fn artist_actions(&mut self,ui:&mut Ui,id:&str,name:&str) {
        let available=valid_artist_id(id)&&self.s.auth.account().is_some();
        if ui.add_enabled(available,Button::new("Похожие исполнители")).clicked(){
            self.similar_artist(id,name);
            ui.close_menu();
        }
        if !available{return;}
        self.load_artist_taste(false);
        if let Some(error)=self.artist_taste.error.clone(){
            ui.weak(error);
            if ui.button("Повторить загрузку списка").clicked(){self.load_artist_taste(true);}
        }else if self.artist_taste.pending.is_some()||self.artist_taste.rows.is_none(){
            ui.weak("Проверяем настройки рекомендаций…");
        }else{
            let disliked=self.artist_taste.contains(id);
            if ui.add_enabled(self.artist_taste.ready()&&!self.experimental_request_busy(),
                Button::new(if disliked{"Снять отметку «Не рекомендовать»"}else{"Не рекомендовать исполнителя"}))
                .on_hover_text(if disliked{"Отменить настройку в Яндекс Музыке"}else{"Яндекс Музыка также снимет отметку «Нравится» с исполнителя"})
                .clicked(){
                self.artist_taste.confirm=Some((ArtistItem{artist_id:id.to_owned(),name:name.to_owned(),..Default::default()},!disliked));
                ui.close_menu();
            }
        }
        if ui.button("Управлять списком исполнителей").clicked(){
            self.open_experiment(experiments::Tab::ArtistDislikes);
            ui.close_menu();
        }
    }

    pub(super) fn artist_taste_confirmation(&mut self,ctx:&Context){
        self.sync_artist_taste();
        let Some((artist,dislike))=self.artist_taste.confirm.clone() else{return};
        let (title,action,description)=if dislike {
            ("Не рекомендовать исполнителя?","Не рекомендовать",format!("Яндекс Музыка перестанет рекомендовать треки исполнителя «{}» и снимет отметку «Нравится», если она есть.",artist.name))
        }else{
            ("Вернуть рекомендации?","Вернуть",format!("Яндекс Музыка снова сможет рекомендовать треки исполнителя «{}».",artist.name))
        };
        let screen=ctx.screen_rect();let p=self.p;
        let ready=self.artist_taste.ready()&&!self.experimental_request_busy();
        use crate::playlists::*;
        let modal=dialog_surface(Id::new("artist-preference-confirm"),p,screen).show(ctx,|ui|{
            modal_layout(ui,screen);
            modal_body(ui,screen,2,|ui|heading(ui,p,title,description));
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui|{
                if dialog_button(ui,p,"Отмена",false,false,true).clicked(){return Some(false);}
                if dialog_button(ui,p,action,true,dislike,ready).clicked(){return Some(true);}
                None
            }).inner
        });
        if modal.should_close()||modal.inner.is_some(){
            self.artist_taste.confirm=None;
            if modal.inner==Some(true) && !modal.should_close(){self.start_artist_taste_request(Some((artist,dislike)));}
        }
    }

    pub(super) fn artist_taste_page(&mut self,ui:&mut Ui) {
        self.load_artist_taste(false);
        ui.weak("Отметки «Не рекомендовать» хранятся в вашем аккаунте Яндекс Музыки.");
        if ui.add_enabled(!self.artist_taste_busy()&&!self.experimental_request_busy(),Button::new("Обновить список")).clicked(){
            self.load_artist_taste(true);
        }
        if let Some(error)=&self.artist_taste.error {ui.colored_label(ui.visuals().error_fg_color,error);}
        if self.artist_taste_busy(){ui.horizontal(|ui|{ui.spinner();ui.weak("Обновляем список…");});}
        let Some(rows)=self.artist_taste.rows.clone() else{return};
        if rows.is_empty()&&self.artist_taste.error.is_none()&&!self.artist_taste_busy(){
            ui.weak("В списке пока нет исполнителей.");
        }
        let ready=self.artist_taste.ready()&&!self.experimental_request_busy();
        ScrollArea::vertical().show(ui,|ui|{
            for artist in rows {
                ui.push_id(&artist.artist_id,|ui|{
                    ui.horizontal_wrapped(|ui|{
                        let name=if artist.name.trim().is_empty(){"Исполнитель (имя недоступно)"}else{&artist.name};
                        if ui.link(name).clicked(){self.artist(artist.artist_id.clone());}
                        if ui.add_enabled(ready,Button::new("Снять отметку")).clicked(){
                            self.artist_taste.confirm=Some((artist.clone(),false));
                        }
                    });
                });
            }
        });
    }
}

#[test]
fn artist_dislike_state_changes_only_after_confirmed_mutation() {
    let a=ArtistItem{artist_id:"11".into(),name:"Тестовый исполнитель".into(),..Default::default()};
    let mut state=ArtistTaste{rows:Some(vec![]),..Default::default()};
    assert!(state.ready());assert!(!state.contains("11"));
    state.error=Some("failed".into());assert!(!state.ready());assert!(!state.contains("11"));
    state.error=None;state.apply_confirmed(a.clone(),true);assert!(state.contains("11"));
    state.apply_confirmed(a.clone(),true);assert_eq!(state.rows.as_ref().unwrap().len(),1);
    state.apply_confirmed(a,false);assert!(!state.contains("11"));
    assert!(!valid_artist_id("0")&&!valid_artist_id("1/2")&&!valid_artist_id("offline-12"));
}
