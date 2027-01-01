//! Experimental metadata APIs validated against MarshalX/yandex-music-api f54eaa4.
//! No media/download endpoints are used here.
use super::*;
use crate::items::{AlbumItem, ArtistItem, TrackItem};
use crate::models::Artist;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LikedSync {
    Unchanged(u64),
    Snapshot { revision: u64, ids: Vec<String> },
}

fn invalid(what: &str) -> ApiError {
    ApiError::Decode(what.into())
}
fn positive_id(v: &Value) -> Option<String> {
    let id = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!id.is_empty()
        && id.len() <= 32
        && id.bytes().all(|c| c.is_ascii_digit())
        && id.bytes().any(|c| c != b'0'))
    .then_some(id)
}
fn revision(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}
fn strict_array<'a>(v: &'a Value, msg: &str) -> Result<&'a Vec<Value>> {
    v.as_array().ok_or_else(|| invalid(msg))
}
fn artist_api_result(body: &[u8]) -> Result<Value> {
    let envelope: Value=serde_json::from_slice(body)?;
    let result=envelope.get("result").unwrap_or(&envelope);
    if logical_report_error(&envelope)||logical_report_error(result) {
        return Err(invalid("Сервер не подтвердил действие"));
    }
    Ok(result.clone())
}
fn artist_items(value: &Value, message: &str) -> Result<Vec<ArtistItem>> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for row in strict_array(value, message)? {
        let id = positive_id(&row["id"]).ok_or_else(||invalid("Некорректный исполнитель"))?;
        let artist: Artist = decode(row.clone())?;
        let item = ArtistItem::from_artist(&artist);
        if item.artist_id != id {
            return Err(invalid("Некорректный исполнитель"));
        }
        if seen.insert(id) {
            items.push(item);
        }
    }
    Ok(items)
}
fn ok_result(v: &Value) -> Result<()> {
    if v.as_str() == Some("ok") {
        Ok(())
    } else {
        Err(invalid("Сервер не подтвердил действие"))
    }
}
fn parse_liked(v: &Value, requested: Option<u64>) -> Result<LikedSync> {
    let section = v
        .pointer("/values/likedTracks")
        .ok_or_else(|| invalid("Нет раздела любимых треков"))?;
    if section.get("error").is_some_and(|e| !e.is_null()) {
        return Err(invalid("Ошибка синхронизации коллекции"));
    }
    let r = section
        .pointer("/info/revision")
        .and_then(revision)
        .ok_or_else(|| invalid("Нет ревизии коллекции"))?;
    let Some(values) = section.get("values") else {
        return if requested == Some(r) {
            Ok(LikedSync::Unchanged(r))
        } else {
            Err(invalid("Неполный ответ коллекции"))
        };
    };
    let liked = values
        .get("liked")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("Нет списка понравившихся треков"))?;
    let ids = liked
        .iter()
        .map(|v| {
            let t = positive_id(&v["trackId"])
                .ok_or_else(|| invalid("Некорректный трек в коллекции"))?;
            let a = v
                .get("albumId")
                .filter(|a| !a.is_null())
                .map(|a| positive_id(a).ok_or_else(|| invalid("Некорректный альбом в коллекции")))
                .transpose()?;
            Ok(a.map_or(t.clone(), |a| format!("{t}:{a}")))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(LikedSync::Snapshot { revision: r, ids })
}

// A history reference belongs to the actual returned occurrence, independent of
// whether its metadata is complete. A bare track ID is valid; never invent an album.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct HistoryId { track: String, album: Option<String> }
impl HistoryId {
    fn full_id(&self) -> String { self.album.as_ref().map_or_else(||self.track.clone(),|a|format!("{}:{a}",self.track)) }
}
#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub reference: String,
    pub track: Option<TrackItem>,
    /// A known unavailable model must never be replaced with stale cached playable metadata.
    pub unavailable: bool,
}
#[derive(Clone, Debug, Default)]
pub struct CloudHistory {
    pub entries: Vec<HistoryEntry>,
    pub partial_count: usize,
    pub invalid_count: usize,
}
impl CloudHistory {
    pub fn total(&self)->usize { self.entries.len()+self.invalid_count }
    pub fn visible(&self)->Vec<TrackItem> {
        self.entries.iter().filter_map(|e|e.track.as_ref()).filter(|t|t.available&&!t.blocked()).cloned().collect()
    }
    /// Recover previously read metadata only for occurrences that the latest response
    /// actually confirms. This doesn't change its partial status or cloud identity.
    pub fn retain_known_models(&mut self, previous:&Self) {
        let old:HashMap<_,_>=previous.entries.iter().filter_map(|e|e.track.as_ref().filter(|t|t.available).map(|t|(e.reference.as_str(),t))).collect();
        for entry in &mut self.entries {
            if entry.track.is_none()&&!entry.unavailable {
                entry.track=old.get(entry.reference.as_str()).map(|t|(*t).clone());
            }
        }
    }
}
fn history_id(v:&Value)->Option<HistoryId>{
    if v["type"].as_str()!=Some("track"){return None;}
    let id=&v["data"]["itemId"];
    if !id.is_null()&&!id.is_object(){return None;}
    if !id["trackId"].is_null(){
        // An explicitly provided but invalid identity is not repaired from a model.
        return Some(HistoryId{track:positive_id(&id["trackId"])?,album:positive_id(&id["albumId"])});
    }
    // MarshalX MusicHistoryItemData.item_id is optional. A typed track's
    // own full model can establish its bare ID, never a guessed album reference.
    let model:Track=serde_json::from_value(v["data"]["fullModel"].clone()).ok()?;
    let (track,_)=track_parts(&model)?;
    Some(HistoryId{track,album:None})
}
fn track_parts(t:&Track)->Option<(String,Option<String>)>{
    let raw=t.id.as_ref()?.as_str();
    let (track,album)=raw.split_once(':').map_or((raw,None),|(t,a)|(t,Some(a)));
    let track=positive_id(&Value::String(track.to_owned()))?;
    let album=match album {Some(a)=>Some(positive_id(&Value::String(a.to_owned()))?),None=>None};
    Some((track,album))
}
fn history_track(v:&Value,id:&HistoryId)->Option<Track>{
    let t:Track=serde_json::from_value(v["data"]["fullModel"].clone()).ok()?;
    (track_parts(&t)?.0==id.track).then_some(t)
}
fn best_history_model(id:&HistoryId,models:&[Track])->Option<(TrackItem,bool)>{
    let mut fallback=None;
    for t in models {
        let Some((track,suffix))=track_parts(t) else{continue};
        if track!=id.track||t.available==Some(false)||t.title.as_ref().is_none_or(|x|x.trim().is_empty()){continue;}
        let mut normalized=t.clone();normalized.id=Some(crate::models::IdString(track));
        if let Some(album)=id.album.as_deref(){
            let known=normalized.albums.as_ref().is_some_and(|a|a.iter().any(|a|a.id.as_ref().is_some_and(|a|a.as_str()==album)));
            let suffix_only=suffix.as_deref()==Some(album)&&normalized.albums.as_ref().is_none_or(Vec::is_empty);
            if (known||suffix_only)&&let Some(item)=TrackItem::from_identity(&normalized,&id.track,Some(album)){return Some((item,true));}
        }
        let mut item=TrackItem::from_track(&normalized);
        if item.album_id.is_empty() {if let Some(album)=suffix{item.album_id=album;}}
        if !item.album_id.is_empty()&&positive_id(&Value::String(item.album_id.clone())).is_none(){item.album_id.clear();item.album.clear();}
        if id.album.is_none(){return Some((item,true));}
        if fallback.is_none(){fallback=Some((item,false));}
    }
    fallback
}
fn denied_history(id:&HistoryId,models:&[Track])->bool {
    models.iter().any(|t|track_parts(t).is_some_and(|(track,_)|track==id.track)&&t.available==Some(false))
}
fn history_rows(v:&Value)->Result<(Vec<(HistoryId,Option<Track>)>,usize)>{
    // Modern server history can use one of three observed representations of
    // the same typed HistoryItems. Never concatenate duplicate representations.
    let tabs=match v.get("historyTabs"){None|Some(Value::Null)=>None,Some(v)=>Some(strict_array(v,"Некорректные вкладки облачной истории")?)};
    let mut rows=Vec::new();let mut invalid_count=0;let mut tab_arrays_nonempty=false;
    let mut add=|tracks:&[Value]|{
        for track in tracks {
            if rows.len()+invalid_count>=500{break;}
            if track["type"].as_str().is_some_and(|kind|kind!="track"){continue;}
            if let Some(id)=history_id(track){let model=history_track(track,&id);rows.push((id,model));}
            else {invalid_count+=1;}
        }
        rows.len()+invalid_count>=500
    };
    if tabs.is_none_or(Vec::is_empty){
        match v.get("historyTracks"){
            None|Some(Value::Null) if tabs.is_some()=>{},
            None|Some(Value::Null)=>return Err(invalid("Нет облачной истории")),
            Some(v)=>{add(strict_array(v,"Некорректный список истории")?);}
        }
    }else if let Some(tabs)=tabs{
        'days:for tab in tabs{
            if !tab.is_object(){return Err(invalid("Некорректная вкладка истории"));}
            if let Some(direct)=tab.get("tracks").filter(|v|!v.is_null()) {
                let tracks=strict_array(direct,"Некорректный список истории")?;
                if !tracks.is_empty(){tab_arrays_nonempty=true;if add(tracks){break;}continue;}
            }
            let items=match tab.get("items"){None|Some(Value::Null)=>continue,Some(v)=>strict_array(v,"Некорректная вкладка истории")?};
            for item in items{
                let tracks=match item.get("tracks"){None|Some(Value::Null)=>continue,Some(v)=>strict_array(v,"Некорректный список истории")?};
                tab_arrays_nonempty|=!tracks.is_empty();if add(tracks){break 'days;}
            }
        }
        if !tab_arrays_nonempty && let Some(top)=v.get("historyTracks").filter(|v|!v.is_null()){add(strict_array(top,"Некорректный список истории")?);}
    }
    if rows.is_empty()&&invalid_count>0{return Err(invalid("Не удалось подтвердить записи облачной истории"));}
    Ok((rows,invalid_count))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FavoriteKind {
    Album,
    Artist,
}
impl FavoriteKind {
    fn parts(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Album => ("albums", "album", "album-ids"),
            Self::Artist => ("artists", "artist", "artist-ids"),
        }
    }
}

impl YmClient {
    /// A clone of the same authenticated client. Never compare/log the token.
    pub fn same_session(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
    pub async fn collection_liked_tracks(&self, rev: Option<u64>) -> Result<LikedSync> {
        self.need_token()?;
        let section = rev.map_or(json!({"allValuesRequired":true}), |r| json!({"revision":r}));
        let v = self
            .call_value(
                self.post("/collection/sync")
                    .json(json!({"likedTracks":section})),
            )
            .await?;
        parse_liked(&v, rev)
    }
    pub async fn library_all_ids(&self) -> Result<Value> {
        self.need_token()?;
        self.call_value(self.get("/library/all-ids")).await
    }
    /// Metadata-only history for bounded Rotor exclusions; never hydrate or fetch media.
    pub async fn cloud_history_ids(&self,uid:i64)->Result<Vec<String>> {
        self.need_token()?;if uid<=0{return Err(ApiError::NoToken);}
        let v=self.call_value(self.get("/music-history").fresh().query(vec![("fullModelsCount","0".into())])).await?;
        Ok(history_rows(&v)?.0.into_iter().map(|(id,_)|id.full_id()).collect())
    }
    pub async fn cloud_history(&self,uid:i64)->Result<CloudHistory> {self.cloud_history_scoped(uid,||true).await}
    pub async fn cloud_history_scoped(&self,uid:i64,current:impl Fn()->bool)->Result<CloudHistory> {
        use tokio::time::{Instant,timeout_at};
        self.need_token()?;
        let check=||if uid>0&&current(){Ok(())}else{Err(ApiError::NoToken)};
        check()?;
        let value=self.call_value(self.get("/music-history").fresh().query(vec![("fullModelsCount","100".into())])).await;
        check()?;
        let (rows,invalid_count)=history_rows(&value?)?;
        let mut models:HashMap<String,Vec<Track>>=HashMap::new();
        for (id,m) in &rows{if let Some(m)=m{models.entry(id.track.clone()).or_default().push(m.clone());}}
        let candidates=|id:&HistoryId,models:&HashMap<String,Vec<Track>>|{
            let tracks=models.get(&id.track).map(Vec::as_slice).unwrap_or_default();
            !denied_history(id,tracks)&&best_history_model(id,tracks).is_none_or(|(_,exact)|!exact)
        };
        // Bounded metadata-only hydration; a failed/empty batch never erases other occurrences.
        let deadline=Instant::now()+Duration::from_secs(8);
        let mut seen=HashSet::new();
        let missing:Vec<_>=rows.iter().filter(|(id,_)|id.album.is_some()&&candidates(id,&models)).map(|(id,_)|id.clone()).filter(|id|seen.insert(id.clone())).collect();
        for batch in missing.chunks(100){
            check()?;
            if Instant::now()>=deadline{break;}
            let items:Vec<_>=batch.iter().map(|id|json!({"type":"track","data":{"itemId":{"trackId":id.track,"albumId":id.album}}})).collect();
            let allowed:HashSet<_>=batch.iter().map(|id|id.track.as_str()).collect();
            let cutoff=deadline.min(Instant::now()+Duration::from_secs(2));
            if let Ok(Ok(value))=timeout_at(cutoff,self.call_value(self.post("/music-history/items").json(json!({"items":items})))).await {
                if let Some(items)=value["items"].as_array(){
                    for v in items {
                        if let Some(id)=history_id(v)&&allowed.contains(id.track.as_str())&&let Some(model)=history_track(v,&id){models.entry(id.track).or_default().push(model);}
                    }
                }
            }
            check()?;
        }
        // Track IDs are global; a bare metadata lookup works for sparse/moved album records.
        // It never supplies a fabricated album or new listening event.
        let mut seen=HashSet::new();
        let bare:Vec<_>=rows.iter().filter(|(id,_)|candidates(id,&models)).map(|(id,_)|id.track.clone()).filter(|id|seen.insert(id.clone())).collect();
        for batch in bare.chunks(100){
            check()?;
            if Instant::now()>=deadline{break;}
            let cutoff=deadline.min(Instant::now()+Duration::from_secs(3));
            if let Ok(Ok(items))=timeout_at(cutoff,self.tracks(batch)).await{
                let allowed:HashSet<_>=batch.iter().map(String::as_str).collect();
                for t in items{if let Some((id,_))=track_parts(&t)&&allowed.contains(id.as_str()){models.entry(id).or_default().push(t);}}
            }
            check()?;
        }
        check()?;
        let mut result=CloudHistory{entries:Vec::with_capacity(rows.len()),partial_count:invalid_count,invalid_count};
        for (id,_) in rows {
            let tracks=models.get(&id.track).map(Vec::as_slice).unwrap_or_default();
            let model=best_history_model(&id,tracks);
            let unavailable=model.is_none()&&denied_history(&id,tracks);
            if model.as_ref().is_none_or(|(_,exact)|!*exact){result.partial_count+=1;}
            result.entries.push(HistoryEntry{reference:id.full_id(),track:model.map(|(t,_)|t),unavailable});
        }
        Ok(result)
    }
    pub async fn favorite_albums(&self, uid: i64) -> Result<Vec<AlbumItem>> {
        self.need_token()?;
        let v = self
            .call_value(
                self.get(&format!("/users/{uid}/likes/albums"))
                    .query(vec![("rich", py_bool(true))]),
            )
            .await?;
        strict_array(&v, "Нет списка альбомов")?
            .iter()
            .map(|x| {
                let a: Album = decode(x["album"].clone())?;
                let i = AlbumItem::from_album(&a);
                if i.album_id.is_empty() {
                    Err(invalid("Некорректный альбом"))
                } else {
                    Ok(i)
                }
            })
            .collect()
    }
    pub async fn favorite_artists(&self, uid: i64) -> Result<Vec<ArtistItem>> {
        self.need_token()?;
        let v = self
            .call_value(
                self.get(&format!("/users/{uid}/likes/artists"))
                    .query(vec![("with-timestamps", py_bool(true))]),
            )
            .await?;
        strict_array(&v, "Нет списка исполнителей")?
            .iter()
            .map(|x| {
                let a: Artist = decode(x.get("artist").unwrap_or(x).clone())?;
                let i = ArtistItem::from_artist(&a);
                if i.artist_id.is_empty() {
                    Err(invalid("Некорректный исполнитель"))
                } else {
                    Ok(i)
                }
            })
            .collect()
    }
    pub async fn set_favorite_entity(
        &self,
        uid: i64,
        kind: FavoriteKind,
        id: &str,
        liked: bool,
    ) -> Result<()> {
        self.need_token()?;
        if positive_id(&json!(id)).is_none() {
            return Err(invalid("Некорректный ID"));
        }
        let (plural, _, field) = kind.parts();
        let action = if liked { "add-multiple" } else { "remove" };
        let v = self
            .call_value(
                self.post(&format!("/users/{uid}/likes/{plural}/{action}"))
                    .form(vec![(field, id.into())])
                    .once(),
            )
            .await?;
        ok_result(&v)
    }
    /// MarshalX f54eaa4: the dislike list is a direct array of Artist models.
    pub async fn users_dislikes_artists(&self, uid: i64) -> Result<Vec<ArtistItem>> {
        self.need_token()?;
        if uid <= 0 { return Err(ApiError::NoToken); }
        let body = self.send(&self.get(&format!("/users/{uid}/dislikes/artists")).fresh()).await?;
        let value=artist_api_result(&body)?;
        artist_items(&value, "Нет списка исполнителей с отметкой «Не рекомендовать»")
    }
    async fn artist_dislike_action(&self, uid: i64, id: &str, dislike: bool) -> Result<()> {
        self.need_token()?;
        if uid <= 0 { return Err(ApiError::NoToken); }
        if positive_id(&json!(id)).is_none() {
            return Err(invalid("Некорректный ID исполнителя"));
        }
        let action = if dislike { "add-multiple" } else { "remove" };
        let body = self.send(&self.post(&format!("/users/{uid}/dislikes/artists/{action}"))
            .form(vec![("artist-ids", id.into())]).once()).await?;
        ok_result(&artist_api_result(&body)?)
    }
    pub async fn users_dislikes_artists_add(&self,uid:i64,id:&str)->Result<()>{
        self.artist_dislike_action(uid,id,true).await
    }
    pub async fn users_dislikes_artists_remove(&self,uid:i64,id:&str)->Result<()>{
        self.artist_dislike_action(uid,id,false).await
    }
    pub async fn similar_artists(&self, id: &str) -> Result<Vec<ArtistItem>> {
        self.need_token()?;
        if positive_id(&json!(id)).is_none() {
            return Err(invalid("Некорректный ID исполнителя"));
        }
        let body=self.send(&self.get(&format!("/artists/{id}/similar"))).await?;
        let value=artist_api_result(&body)?;
        artist_items(&value["similarArtists"],"Нет списка похожих исполнителей")
    }
    pub async fn favorite_playlists(&self, uid: i64) -> Result<Vec<Playlist>> {
        self.need_token()?;
        let v = self
            .call_value(self.get(&format!("/users/{uid}/likes/playlists")))
            .await?;
        strict_array(&v, "Нет списка плейлистов")?
            .iter()
            .map(|x| decode(x["playlist"].clone()))
            .collect()
    }
    pub async fn similar_tracks(&self, id: &str) -> Result<Vec<TrackItem>> {
        self.need_token()?;
        if positive_id(&json!(id)).is_none() {
            return Err(invalid("Некорректный ID трека"));
        }
        let body=self.send(&self.get(&format!("/tracks/{id}/similar"))).await?;
        let value=artist_api_result(&body)?;
        if let Some(subject)=value.get("track").filter(|v|!v.is_null()){
            if positive_id(&subject["id"]).as_deref()!=Some(id){return Err(invalid("Сервер вернул другой трек"));}
        }
        let rows=strict_array(&value["similarTracks"],"Нет списка похожих треков")?;
        let valid:Vec<_>=rows.iter().filter_map(|row|{
            let track:Track=decode(row.clone()).ok()?;
            let item=TrackItem::from_track(&track);
            (crate::items::catalog_identity(&item).is_some()&&!item.title.trim().is_empty()).then_some(item)
        }).collect();
        if !rows.is_empty()&&valid.is_empty(){return Err(invalid("Нет доступных сведений о похожих треках"));}
        Ok(valid)
    }
    pub async fn playlist_recommendations(&self, uid: i64, kind: i64) -> Result<Vec<TrackItem>> {
        self.need_token()?;
        let v = self
            .call_value(self.get(&format!("/users/{uid}/playlists/{kind}/recommendations")))
            .await?;
        strict_array(&v["tracks"], "Нет списка рекомендаций")?
            .iter()
            .map(|v| {
                let t: Track = decode(v.clone())?;
                let item = TrackItem::from_track(&t);
                if item.track_id.is_empty() {
                    Err(invalid("Некорректная рекомендация"))
                } else {
                    Ok(item)
                }
            })
            .collect()
    }
    pub async fn playlist_cover_upload(
        &self,
        uid: i64,
        kind: i64,
        bytes: Vec<u8>,
        png: bool,
    ) -> Result<Playlist> {
        self.need_token()?;
        if bytes.is_empty()
            || bytes.len() > 20 * 1024 * 1024
            || (png && !bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
            || (!png && !bytes.starts_with(b"\xff\xd8\xff"))
        {
            return Err(invalid("Обложка должна быть PNG или JPEG до 20 МБ"));
        }
        let mut boundary: String;
        loop {
            boundary = std::iter::repeat_with(fastrand::alphanumeric)
                .take(48)
                .collect();
            if !bytes
                .windows(boundary.len())
                .any(|x| x == boundary.as_bytes())
            {
                break;
            }
        }
        let (name, mime) = if png {
            ("cover.png", "image/png")
        } else {
            ("cover.jpg", "image/jpeg")
        };
        let mut body=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").into_bytes();
        body.extend(bytes);
        body.extend(format!("\r\n--{boundary}--\r\n").bytes());
        let mut call = self
            .post(&format!("/users/{uid}/playlists/{kind}/cover/upload"))
            .once();
        call.body = Body::ImageMultipart(body, format!("multipart/form-data; boundary={boundary}"));
        call.timeout = Some(Duration::from_secs(60));
        self.call(call).await
    }
    pub async fn playlist_cover_clear(&self, uid: i64, kind: i64) -> Result<Playlist> {
        self.need_token()?;
        self.call(
            self.post(&format!("/users/{uid}/playlists/{kind}/cover/clear"))
                .once(),
        )
        .await
    }
}

#[test]
fn sync_does_not_clear_on_absent_or_malformed_section() {
    let unchanged = json!({"values":{"likedTracks":{"info":{"revision":8}}}});
    assert_eq!(
        parse_liked(&unchanged, Some(8)).unwrap(),
        LikedSync::Unchanged(8)
    );
    assert!(parse_liked(&unchanged, None).is_err());
    assert!(parse_liked(&unchanged, Some(7)).is_err());
    let empty = json!({"values":{"likedTracks":{"info":{"revision":9},"values":{"liked":[],"disliked":[]}}}});
    assert_eq!(
        parse_liked(&empty, Some(8)).unwrap(),
        LikedSync::Snapshot {
            revision: 9,
            ids: vec![]
        }
    );
    let full = json!({"values":{"likedTracks":{"info":{"revision":10},"values":{"liked":[{"trackId":"12","albumId":"34"}],"disliked":[{"trackId":"15"}]}}}});
    assert_eq!(
        parse_liked(&full, Some(9)).unwrap(),
        LikedSync::Snapshot {
            revision: 10,
            ids: vec!["12:34".into()]
        }
    );
    let bad = json!({"values":{"likedTracks":{"info":{"revision":10},"values":{"liked":[{}]}}}});
    assert!(parse_liked(&bad, None).is_err());
}
#[test]
fn history_preserves_composite_identity_and_repeats() {
    let one = json!({"type":"track","data":{"itemId":{"trackId":"12","albumId":"34"},"fullModel":{"id":"12","title":"Local fixture","albums":[{"id":"999","title":"Wrong"},{"id":"34","title":"Expected"}]}}});
    let two = json!({"type":"track","data":{"itemId":{"trackId":"12","albumId":"56"}}});
    let v = json!({"historyTabs":[{"items":[{"tracks":[one.clone(),two,one]}]}]});
    let (rows,invalid) = history_rows(&v).unwrap();
    assert_eq!(invalid,0);assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].0.full_id(), "12:34");
    assert_eq!(rows[1].0.full_id(), "12:56");
    let model=best_history_model(&rows[0].0,&[rows[0].1.clone().unwrap()]).unwrap();
    assert_eq!(model.0.full_id(), "12:34");
    assert_eq!(rows[0].0, rows[2].0);
    assert_eq!(model.0.album, "Expected");
}

#[tokio::test]
async fn metadata_routes_and_mutation_once_on_loopback() {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let client = YmClient::with_config(
        Some("fixture".into()),
        ClientConfig {
            base_url: url.clone(),
            oauth_url: url,
            ..Default::default()
        },
    )
    .unwrap();
    let server = tokio::spawn(async move {
        for step in 0..7 {
            let (socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(socket);
            let mut first = String::new();
            reader.read_line(&mut first).await.unwrap();
            let mut headers = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).await.unwrap();
                if line.trim().is_empty() {
                    break;
                }
                headers.push_str(&line);
            }
            assert!(
                headers
                    .to_ascii_lowercase()
                    .contains("authorization: oauth fixture")
            );
            let len = headers
                .lines()
                .find_map(|s| {
                    s.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|n| n.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            let mut body = vec![0; len];
            reader.read_exact(&mut body).await.unwrap();
            let status = "200 OK";
            let result = match step {
                0 => {
                    assert!(first.starts_with("POST /collection/sync "));
                    assert_eq!(
                        serde_json::from_slice::<Value>(&body).unwrap(),
                        json!({"likedTracks":{"revision":8}})
                    );
                    json!({"values":{"likedTracks":{"info":{"revision":8}}}})
                }
                1 => {
                    assert!(first.starts_with("GET /music-history?fullModelsCount=100 "));
                    json!({"historyTabs":[{"items":[{"tracks":[{"type":"track","data":{"itemId":{"trackId":"12","albumId":"34"}}}]}]}]})
                }
                2 => {
                    assert!(first.starts_with("POST /music-history/items "));
                    assert_eq!(
                        serde_json::from_slice::<Value>(&body).unwrap(),
                        json!({"items":[{"type":"track","data":{"itemId":{"trackId":"12","albumId":"34"}}}]})
                    );
                    json!({"items":[{"type":"track","data":{"itemId":{"trackId":"12","albumId":"34"},"fullModel":{"id":"12","title":"Local fixture","albums":[{"id":"34","title":"Album fixture"}]}}}]})
                }
                3 => {
                    assert!(first.starts_with("GET /users/12/likes/albums?rich=True "));
                    json!([{"album":{"id":"34","title":"Fixture"}}])
                }
                4 => {
                    assert!(first.starts_with("GET /users/12/likes/artists?with-timestamps=True "));
                    json!([{"artist":{"id":"42","name":"Fixture"}}])
                }
                5 => {
                    assert!(first.starts_with("POST /users/12/likes/artists/add-multiple "));
                    assert_eq!(String::from_utf8_lossy(&body), "artist-ids=42");
                    json!("ok")
                }
                _ => {
                    assert!(first.starts_with("POST /users/12/playlists/15/cover/upload "));
                    assert!(headers.contains("multipart/form-data; boundary="));
                    let b = String::from_utf8_lossy(&body);
                    assert!(b.contains("name=\"image\"; filename=\"cover.png\""));
                    assert!(b.contains("Content-Type: image/png"));
                    json!({"uid":12,"kind":15,"title":"Fixture"})
                }
            };
            let response = json!({"result":result}).to_string();
            let head = format!(
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                response.len()
            );
            let mut socket = reader.into_inner();
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(response.as_bytes()).await.unwrap();
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(100), listener.accept())
                .await
                .is_err()
        );
    });
    assert_eq!(
        client.collection_liked_tracks(Some(8)).await.unwrap(),
        LikedSync::Unchanged(8)
    );
    let history = client.cloud_history(12).await.unwrap();
    assert_eq!(history.visible()[0].full_id(), "12:34");
    assert_eq!(client.favorite_albums(12).await.unwrap()[0].album_id, "34");
    assert_eq!(
        client.favorite_artists(12).await.unwrap()[0].artist_id,
        "42"
    );
    client
        .set_favorite_entity(12, FavoriteKind::Artist, "42", true)
        .await
        .unwrap();
    assert_eq!(
        client
            .playlist_cover_upload(12, 15, b"\x89PNG\r\n\x1a\nfixture".to_vec(), true)
            .await
            .unwrap()
            .kind,
        Some(15)
    );
    server.await.unwrap();
}

#[tokio::test]
async fn history_sparse_album_metadata_and_partial_fallback_preserve_real_occurrences(){
    use tokio::io::{AsyncBufReadExt,AsyncReadExt,AsyncWriteExt,BufReader};
    let one=json!({"type":"track","data":{"itemId":{"trackId":"101","albumId":"201"},"fullModel":{"id":"101","title":"Synthetic exact","albums":[{"id":"999","title":"Other"},{"id":"201","title":"Exact"}]}}});
    let history=json!({"historyTabs":[{"items":[{"context":{"type":"playlist"},"tracks":[
        one.clone(),
        {"type":"track","data":{"itemId":{"trackId":102}}},
        {"type":"track","data":{"itemId":{"trackId":"103","albumId":"303"},"fullModel":{"id":"103","title":"Synthetic alternate","albums":[{"id":"313","title":"Actual alternate"}]}}},
        one,
        {"type":"track","data":{"itemId":{"trackId":"104","albumId":"404"},"fullModel":{"id":"104","title":"Unavailable","available":false}}},
        {"type":"track","data":{"itemId":{"trackId":"105","albumId":"505"},"fullModel":{"id":"900","title":"Wrong track"}}},
        {"type":"track","data":{"itemId":{"trackId":"106","albumId":"not-a-number"},"fullModel":{"id":"106","title":"Synthetic bare","albums":[{"id":"606"}]}}},
        {"type":"track","data":{"itemId":{"trackId":"107"}}},
        {"type":"track","data":{"itemId":{}}}
    ]}]}]});
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let url=format!("http://{}",listener.local_addr().unwrap());
    let client=YmClient::with_config(Some("fixture".into()),ClientConfig{base_url:url.clone(),oauth_url:url,..Default::default()}).unwrap();
    let server=tokio::spawn(async move{
        for step in 0..4 {
            let (socket,_)=listener.accept().await.unwrap();let mut reader=BufReader::new(socket);let mut first=String::new();reader.read_line(&mut first).await.unwrap();let mut headers=String::new();
            loop {let mut line=String::new();reader.read_line(&mut line).await.unwrap();if line.trim().is_empty(){break;}headers.push_str(&line);}
            assert!(headers.to_ascii_lowercase().contains("authorization: oauth fixture"));
            assert!(!headers.to_ascii_lowercase().contains("x-yandex-music-multi-auth-user-id:"));
            if step<2{assert!(headers.to_ascii_lowercase().contains("cache-control: no-cache, no-store"));}
            let len=headers.lines().find_map(|s|s.to_ascii_lowercase().strip_prefix("content-length:").and_then(|n|n.trim().parse::<usize>().ok())).unwrap_or(0);
            let mut request=vec![0;len];reader.read_exact(&mut request).await.unwrap();
            let data=match step {
                0=>{assert!(first.starts_with("GET /music-history?fullModelsCount=0 "));history.clone()}
                1=>{assert!(first.starts_with("GET /music-history?fullModelsCount=100 "));history.clone()}
                2=>{assert!(first.starts_with("POST /music-history/items "));assert_eq!(serde_json::from_slice::<Value>(&request).unwrap(),json!({"items":[{"type":"track","data":{"itemId":{"trackId":"103","albumId":"303"}}},{"type":"track","data":{"itemId":{"trackId":"105","albumId":"505"}}}]}));
                    json!({"items":[{"type":"track","data":{"itemId":{"trackId":"103","albumId":"303"},"fullModel":{"id":"900","title":"Wrong"}}}]})}
                _=>{assert!(first.starts_with("POST /tracks "));assert_eq!(String::from_utf8_lossy(&request),"track-ids=102%2C103%2C105%2C107&with-positions=True");
                    json!([{"id":"107","title":"Synthetic no album"},null,{"id":"102","title":"Synthetic actual","albums":[{"id":"202"}]},{"id":"900","title":"Unsolicited"}])}
            };let body=json!({"result":data}).to_string();let head=format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",body.len());let mut conn=reader.into_inner();conn.write_all(head.as_bytes()).await.unwrap();conn.write_all(body.as_bytes()).await.unwrap();
        }
        assert!(tokio::time::timeout(Duration::from_millis(100),listener.accept()).await.is_err());
    });
    let expected=["101:201","102","103:303","101:201","104:404","105:505","106","107"];
    assert_eq!(client.cloud_history_ids(12).await.unwrap(),expected);
    let snapshot=client.cloud_history(12).await.unwrap();server.await.unwrap();
    assert_eq!(snapshot.entries.iter().map(|e|e.reference.as_str()).collect::<Vec<_>>(),expected);
    assert_eq!(snapshot.total(),9);assert_eq!(snapshot.partial_count,4);assert_eq!(snapshot.invalid_count,1);
    assert_eq!(snapshot.visible().iter().map(TrackItem::full_id).collect::<Vec<_>>(),["101:201","102:202","103:313","101:201","106:606","107"]);
    assert!(snapshot.entries[4].unavailable&&snapshot.entries[4].track.is_none());assert!(!snapshot.entries[5].unavailable&&snapshot.entries[5].track.is_none());
    let mut partial=snapshot.clone();partial.retain_known_models(&CloudHistory{entries:vec![HistoryEntry{reference:"104:404".into(),track:Some(TrackItem{track_id:"104".into(),available:true,..Default::default()}),unavailable:false},HistoryEntry{reference:"105:505".into(),track:Some(TrackItem{track_id:"105".into(),album_id:"505".into(),available:true,..Default::default()}),unavailable:false},HistoryEntry{reference:"999:1".into(),track:Some(TrackItem{track_id:"999".into(),available:true,..Default::default()}),unavailable:false}],..Default::default()});
    assert!(partial.entries[4].track.is_none());assert_eq!(partial.entries[5].track.as_ref().unwrap().full_id(),"105:505");assert_eq!(partial.entries.len(),8);assert_eq!(partial.partial_count,4);
}
#[test]
fn malformed_history_is_not_empty_and_album_id_is_not_invented(){
    for value in [json!({}),json!({"historyTabs":[{"items":[{"tracks":{}}]}]}),json!({"historyTabs":[{"items":[{"tracks":[{"type":"track","data":{"itemId":{}}}]}]}]})]{assert!(history_rows(&value).is_err());}
    assert!(history_rows(&json!({"historyTabs":[]})).unwrap().0.is_empty());
    let id=HistoryId{track:"55".into(),album:Some("66".into())};
    let model:Track=serde_json::from_value(json!({"id":"55","title":"Local fixture"})).unwrap();
    let (item,exact)=best_history_model(&id,&[model]).unwrap();assert!(!exact);assert_eq!(item.full_id(),"55");
    let model:Track=serde_json::from_value(json!({"id":"55:66","title":"Local fixture"})).unwrap();
    let (item,exact)=best_history_model(&id,&[model]).unwrap();assert!(exact);assert_eq!(item.full_id(),"55:66");
}
#[tokio::test]
async fn old_history_session_does_not_hydrate_after_account_changes(){
    use std::sync::atomic::{AtomicBool,Ordering};use tokio::io::{AsyncBufReadExt,AsyncWriteExt,BufReader};
    let live=std::sync::Arc::new(AtomicBool::new(true));let flag=live.clone();
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let url=format!("http://{}",listener.local_addr().unwrap());
    let client=YmClient::with_config(Some("fixture".into()),ClientConfig{base_url:url.clone(),oauth_url:url,..Default::default()}).unwrap();
    let server=tokio::spawn(async move{
        let (conn,_)=listener.accept().await.unwrap();let mut reader=BufReader::new(conn);let mut first=String::new();reader.read_line(&mut first).await.unwrap();assert!(first.starts_with("GET /music-history?fullModelsCount=100 "));
        loop{let mut line=String::new();reader.read_line(&mut line).await.unwrap();if line.trim().is_empty(){break;}}
        flag.store(false,Ordering::SeqCst);
        let body=json!({"result":{"historyTabs":[{"items":[{"tracks":[{"type":"track","data":{"itemId":{"trackId":"12","albumId":"34"}}}]}]}]}}).to_string();let head=format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",body.len());let mut conn=reader.into_inner();conn.write_all(head.as_bytes()).await.unwrap();conn.write_all(body.as_bytes()).await.unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(100),listener.accept()).await.is_err());
    });
    assert!(matches!(client.cloud_history_scoped(12,||live.load(Ordering::SeqCst)).await,Err(ApiError::NoToken)));server.await.unwrap();
}
#[test]
fn history_optional_item_id_and_empty_day_are_valid_but_explicit_bad_ids_are_not(){
    let full_only=json!({"type":"track","data":{"fullModel":{"id":"12","title":"Local fixture","albums":[{"id":"34"}]}}});
    let composite_only=json!({"type":"track","data":{"itemId":null,"fullModel":{"id":"56:78","title":"Local fixture composite"}}});
    let explicit_bad=json!({"type":"track","data":{"itemId":{"trackId":"broken"},"fullModel":{"id":"99","title":"Do not substitute"}}});
    let explicit_nonobject=json!({"type":"track","data":{"itemId":[],"fullModel":{"id":"99","title":"Do not substitute"}}});
    let null_track=json!({"type":"track","data":{"itemId":{"trackId":null},"fullModel":{"id":"23","title":"Local fixture null reference"}}});
    let value=json!({"historyTabs":[{"date":"fixture-empty"},{"date":"fixture-null","items":null},{"items":[{"tracks":[full_only,composite_only,explicit_bad,explicit_nonobject,null_track]}]}]});
    let (rows,invalid)=history_rows(&value).unwrap();assert_eq!(invalid,2);
    assert_eq!(rows.iter().map(|(id,_)|id.full_id()).collect::<Vec<_>>(),["12","56","23"]);
    assert_eq!(best_history_model(&rows[0].0,&[rows[0].1.clone().unwrap()]).unwrap().0.full_id(),"12:34");
    assert_eq!(best_history_model(&rows[1].0,&[rows[1].1.clone().unwrap()]).unwrap().0.full_id(),"56:78");
    assert!(history_rows(&json!({"historyTabs":[{"items":{}}]})).is_err());
}
#[test]
fn history_alternate_typed_arrays_are_read_once_not_combined(){
    let item=json!({"type":"track","data":{"itemId":{"trackId":"12","albumId":"34"},"fullModel":{"id":"12","title":"Local fixture"}}});
    let direct=json!({"historyTabs":[{"tracks":[item.clone(),item.clone()],"items":[{"tracks":[item.clone()]}]},{"tracks":[],"items":[{"tracks":[item.clone()]}]}],"historyTracks":[item.clone()]});
    assert_eq!(history_rows(&direct).unwrap().0.len(),3);
    for value in [json!({"historyTabs":[],"historyTracks":[item.clone(),item.clone()]}),json!({"historyTracks":[item.clone(),item.clone()]}),json!({"historyTabs":[{"items":null},{"tracks":[],"items":[{"tracks":[]}]}],"historyTracks":[item.clone(),item.clone()]})]{let(rows,bad)=history_rows(&value).unwrap();assert_eq!(bad,0);assert_eq!(rows.iter().map(|(id,_)|id.full_id()).collect::<Vec<_>>(),["12:34","12:34"]);}
    assert!(history_rows(&json!({"historyTabs":[],"historyTracks":{}})).is_err());
    assert!(history_rows(&json!({"historyTabs":[{"tracks":{}}]})).is_err());
}


#[tokio::test]
async fn artist_preferences_and_similar_catalog_http_contract() {
    use tokio::io::{AsyncBufReadExt,AsyncReadExt,AsyncWriteExt,BufReader};
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client=YmClient::with_config(Some("fixture".into()),ClientConfig{
        base_url:format!("http://{}",listener.local_addr().unwrap()),timeout:Duration::from_secs(3),..Default::default()
    }).unwrap();
    let server=tokio::spawn(async move {
        let cases=[
            ("GET /tracks/17/similar ","","200 OK",json!({"result":{"similarTracks":[null,{"id":"18","title":"Fixture"},{"id":{}},{"title":"broken"}]}})),
            ("GET /artists/42/similar ","","200 OK",json!({"result":{"similarArtists":[{"id":43,"name":"Fixture"}]}})),
            ("GET /users/12/dislikes/artists ","","200 OK",json!({"result":[{"id":42,"name":"Fixture"},{"id":"42","name":"Repeated"},{"id":"43"}]})),
            ("POST /users/12/dislikes/artists/add-multiple ","artist-ids=43","200 OK",json!({"result":"ok"})),
            ("POST /users/12/dislikes/artists/remove ","artist-ids=43","200 OK",json!({"result":"ok"})),
            ("POST /users/12/dislikes/artists/add-multiple ","artist-ids=43","200 OK",json!({"result":"not-ok"})),
            ("POST /users/12/dislikes/artists/remove ","artist-ids=43","200 OK",json!({"result":"ok","error":{"name":"denied"}})),
            ("POST /users/12/dislikes/artists/add-multiple ","artist-ids=43","503 Service Unavailable",json!({"error":{"name":"busy"}})),
            ("GET /users/12/dislikes/artists ","","200 OK",json!({"result":[{"id":"not-an-id"}]})),
        ];
        for (request,body,status,result) in cases {
            let (socket,_)=tokio::time::timeout(Duration::from_secs(4),listener.accept()).await.unwrap().unwrap();
            let mut reader=BufReader::new(socket);
            let mut first=String::new();reader.read_line(&mut first).await.unwrap();
            assert!(first.starts_with(request),"{first:?} expected {request:?}");
            let mut headers=String::new();
            loop {
                let mut line=String::new();
                assert!(reader.read_line(&mut line).await.unwrap()>0);
                if line.trim().is_empty(){break;}
                headers.push_str(&line);
            }
            assert!(headers.to_ascii_lowercase().contains("authorization: oauth fixture"));
            let len=headers.lines().find_map(|s|s.to_ascii_lowercase().strip_prefix("content-length:").and_then(|n|n.trim().parse::<usize>().ok())).unwrap_or(0);
            let mut bytes=vec![0;len];reader.read_exact(&mut bytes).await.unwrap();
            assert_eq!(String::from_utf8_lossy(&bytes),body);
            if request.starts_with("GET /users/12/dislikes/artists "){assert!(headers.to_ascii_lowercase().contains("cache-control: no-cache, no-store"));}
            let json=result.to_string();
            let response=format!("HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",json.len(),json);
            reader.get_mut().write_all(response.as_bytes()).await.unwrap();
        }
        // No retries of uncertain mutations or playback/Rotor requests.
        assert!(tokio::time::timeout(Duration::from_millis(100),listener.accept()).await.is_err());
    });
    assert_eq!(client.similar_tracks("17").await.unwrap()[0].track_id,"18");
    assert_eq!(client.similar_artists("42").await.unwrap()[0].artist_id,"43");
    let list=client.users_dislikes_artists(12).await.unwrap();
    assert_eq!(list.iter().map(|a|a.artist_id.as_str()).collect::<Vec<_>>(),["42","43"]);
    client.users_dislikes_artists_add(12,"43").await.unwrap();
    client.users_dislikes_artists_remove(12,"43").await.unwrap();
    assert!(client.users_dislikes_artists_add(12,"43").await.is_err());
    assert!(client.users_dislikes_artists_remove(12,"43").await.is_err());
    assert!(client.users_dislikes_artists_add(12,"43").await.is_err());
    assert!(client.users_dislikes_artists(12).await.is_err());
    assert!(client.users_dislikes_artists_add(12,"0").await.is_err());
    assert!(client.users_dislikes_artists_remove(0,"43").await.is_err());
    assert!(client.similar_artists("bad/id").await.is_err());
    server.await.unwrap();
}

#[test]
fn playlist_envelopes_never_promote_logical_error_or_empty_model(){
    assert!(confirmed_playlist_value(br#"{"result":"ok","error":{"name":"denied"}}"#).is_err());
    assert!(confirmed_playlist_value(br#"{"result":false}"#).is_err());
    assert!(decode_playlist(json!({})).is_err());
    let p=decode_playlist(json!({"uid":12,"kind":99,"revision":3})).unwrap();
    assert!(p.matches_identity(12,99)&&!p.matches_identity(12,98));
}
