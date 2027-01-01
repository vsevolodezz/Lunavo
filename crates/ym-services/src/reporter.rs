//! Modern history reports: one UUID per measured catalog episode, original source
//! context, ordered non-retryable /plays writes. No replay or legacy fallback.
use std::{collections::HashMap,sync::Arc};
use tokio::{runtime::Handle,sync::broadcast};
use ym_api::{PlayReport,YmClient};
use ym_api::items::{PlayContext,TrackItem,catalog_identity};
use ym_api::client::experiments_collection::CloudHistory;
use ym_player::{HeardStart,PlayerEvent,PlayerHandle};
use crate::{auth::AuthService,wave::{RadioContext,WaveService}};

// This is our network cadence, not Yandex's acceptance threshold.
const INTERVAL:f64=30.;
// Yandex documents listening to at least half a song for its web history.
// Report the first observed crossing, not a seek position or invented duration.
fn crosses_half(previous: f64, heard: f64, duration: f64) -> bool {
    previous < duration / 2. && heard >= duration / 2.
}
const FROM:&str="lunavo-desktop";
fn valid_playlist(id:&str)->bool{
    let mut p=id.split(':');let numeric=|s:&str|!s.is_empty()&&s.len()<=32&&s.bytes().all(|b|b.is_ascii_digit())&&s.bytes().any(|b|b!=b'0');
    p.next().is_some_and(numeric)&&p.next().is_some_and(numeric)&&p.next().is_none()
}
fn reportable(track:&TrackItem,context:&PlayContext)->bool {
    let explicit_likes=(context.kind.as_str(),context.from.as_str())==ym_api::items::contexts::LIKED;
    (!track.blocked()||explicit_likes)&&catalog_identity(track).is_some()&&context.from!=ym_api::items::contexts::PRIVATE_ROOM_FROM
}
fn measured_seconds(value:f64)->f64{(value*10.).round()/10.}
struct Attempt {
    attempt:u64,client:YmClient,uid:i64,track:TrackItem,context:PlayContext,
    play_id:String,radio:Option<RadioContext>,heard:Option<HeardStart>,reported:Option<f64>,
}
impl Attempt {
    fn current(&self,auth:&AuthService)->bool{auth.session().is_some_and(|(c,a)|a.uid==self.uid&&c.same_session(&self.client))}
    fn matches(&self,attempt:u64,track:&TrackItem,context:&PlayContext)->bool{
        self.attempt==attempt&&self.track.full_id()==track.full_id()&&self.context==*context
    }
    fn report(&self,played:f64,end:f64,reason:Option<&str>)->Option<PlayReport>{
        let heard=self.heard.as_ref()?;let duration=heard.duration_seconds;
        let (track,album)=catalog_identity(&self.track)?;
        if !(duration.is_finite()&&duration>0.&&duration<86400.&&heard.position_seconds.is_finite()&&heard.position_seconds>=0.&&heard.position_seconds<=duration&&played.is_finite()&&played>=0.&&played<86400.&&end.is_finite()&&end>=0.){return None;}
        let playlist=self.context.playlist_id.as_deref().filter(|id|self.context.kind=="playlist"&&valid_playlist(id)).map(str::to_owned);
        let (context,context_item,session,batch)=if let Some(radio)=&self.radio{
            ("radio",Some(radio.seeds.clone()),Some(radio.session.clone()),Some(radio.batch.clone()))
        }else if let Some(id)=&playlist{("playlist",Some(id.clone()),None,None)}else{("various",None,None,None)};
        Some(PlayReport{from:FROM.into(),play_id:self.play_id.clone(),track_id:track.to_owned(),album_id:album.map(str::to_owned),playlist_id:playlist,
            timestamp:ym_api::utc_now_iso(),start_timestamp:heard.timestamp.clone(),total_played_seconds:played,
            start_position_seconds:heard.position_seconds,end_position_seconds:end.min(duration),track_length_seconds:duration,
            change_reason:reason.map(str::to_owned),context:context.into(),context_item,radio_session_id:session,batch_id:batch,from_cache:false})
    }
    fn start_report(&mut self,heard:HeardStart)->Option<PlayReport>{
        if self.reported.is_some(){return None;}
        self.heard=Some(heard);
        let report=self.report(0.,0.,None)?;self.reported=Some(0.);Some(report)
    }
    fn next_report(&mut self,played:f64,end:f64,reason:&str,force:bool)->Option<PlayReport>{
        if !played.is_finite()||!end.is_finite()||played<=0.||end<0.{return None;}
        // Round down: neither a skip just before halfway nor a tiny final event
        // should be promoted to a milestone (or a second start report).
        let played=(played*10.).floor()/10.;
        if played<=0.{return None;}
        let last=self.reported?;
        let half=crosses_half(last,played,self.heard.as_ref()?.duration_seconds);
        let final_event=reason!="in_progress";
        // A genuine end closes the same episode even when its cumulative total
        // equals the last progress report. No additional listened time is invented.
        if played<last||(!final_event&&(played<=last||(!force&&!half&&played-last<INTERVAL))){return None;}
        let report=self.report(played,measured_seconds(end),Some(reason))?;self.reported=Some(played);Some(report)
    }
}

/// The API's status is separate from evidence of a newly read cloud occurrence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HistoryReadback { #[default] Unknown, Waiting, Found, NotFound }
#[derive(Clone, Debug, PartialEq)]
pub struct AcceptedListen {
    pub at:String,
    pub track_id:String,
    pub played_seconds:f64,
    pub duration_seconds:f64,
    pub reason:Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryReportStatus {
    pub start_accepted:bool,
    pub accepted:Option<AcceptedListen>,
    /// A unique accepted audible episode, for bounded readback refreshes.
    pub progress_revision:u64,
    pub pending:bool,
    pub failed:bool,
    pub readback:HistoryReadback,
}
#[derive(Clone)]
struct ObservedAttempt{play:String,track:String,baseline:Option<usize>}
struct HistoryState{
    client:YmClient,uid:i64,status:HistoryReportStatus,
    counts:Option<HashMap<String,usize>>,prepared:Option<ObservedAttempt>,positive:Option<ObservedAttempt>,
}
#[derive(Default)]
pub(crate) struct HistoryReporter{inner:std::sync::Mutex<Option<HistoryState>>}
impl HistoryReporter {
    fn scope<'a>(inner:&'a mut Option<HistoryState>,client:&YmClient,uid:i64)->&'a mut HistoryState{
        if !inner.as_ref().is_some_and(|s|s.uid==uid&&s.client.same_session(client)){
            *inner=Some(HistoryState{client:client.clone(),uid,status:HistoryReportStatus::default(),counts:None,prepared:None,positive:None});
        }
        inner.as_mut().unwrap()
    }
    pub(crate) fn snapshot(&self,auth:&AuthService)->HistoryReportStatus{
        let session=auth.session();crate::lock(&self.inner).as_ref().filter(|s|session.as_ref().is_some_and(|(c,a)|a.uid==s.uid&&c.same_session(&s.client))).map(|s|s.status.clone()).unwrap_or_default()
    }
    /// Called only on an actual server history response, never local candidates,
    /// report ACKs or synthetic status. Only complete identity counts are comparable.
    pub(crate) fn observe(&self,auth:&AuthService,client:&YmClient,history:&CloudHistory,requested_revision:u64){
        let Some((live,account))=auth.session().filter(|(c,_)|c.same_session(client))else{return};
        if history.invalid_count!=0{return;}
        let mut counts=HashMap::<String,usize>::new();
        for entry in &history.entries{let key=entry.reference.split(':').next().unwrap_or_default();*counts.entry(key.to_owned()).or_default()+=1;}
        let mut inner=crate::lock(&self.inner);let state=Self::scope(&mut inner,&live,account.uid);
        // A GET already in flight when the POST was acknowledged is not a
        // post-ACK readback, even if its model hydration finishes later.
        if requested_revision==state.status.progress_revision && let Some(positive)=&state.positive {
            if let Some(before)=positive.baseline {
                let after=counts.get(&positive.track).copied().unwrap_or_default();
                // Prior presence alone is not proof; a fresh actual occurrence count must increase.
                if after>before{state.status.readback=HistoryReadback::Found;}
                else if state.status.readback!=HistoryReadback::Found{state.status.readback=HistoryReadback::NotFound;}
            }
        }
        state.counts=Some(counts);
    }
    fn begin(&self,client:&YmClient,uid:i64,report:&PlayReport){
        let mut inner=crate::lock(&self.inner);let state=Self::scope(&mut inner,client,uid);
        if state.prepared.as_ref().is_none_or(|a|a.play!=report.play_id){
            // Baseline must predate the first dispatch of this actual episode.
            let baseline=state.counts.as_ref().map(|counts|counts.get(&report.track_id).copied().unwrap_or_default());
            // A new zero-time start is not a new positive ACK. Keep displaying and
            // verifying the previous identified episode until a later audible ACK.
            state.status.start_accepted=false;
            state.prepared=Some(ObservedAttempt{play:report.play_id.clone(),track:report.track_id.clone(),baseline});
        }
        state.status.pending=true;state.status.failed=false;
    }
    fn finish(&self,client:&YmClient,uid:i64,report:&PlayReport,accepted_at:Option<String>){
        let mut inner=crate::lock(&self.inner);
        let Some(state)=inner.as_mut().filter(|s|s.uid==uid&&s.client.same_session(client))else{return};
        state.status.pending=false;state.status.failed=accepted_at.is_none();
        if let Some(time)=accepted_at {
            if report.total_played_seconds>0.&&report.total_played_seconds.is_finite(){
                let previous=state.status.accepted.as_ref().map_or(0.,|ack|ack.played_seconds);
                let half=crosses_half(previous,report.total_played_seconds,report.track_length_seconds);
                state.status.accepted=Some(AcceptedListen{at:time,track_id:report.track_id.clone(),played_seconds:report.total_played_seconds,duration_seconds:report.track_length_seconds,reason:report.change_reason.clone()});
                if state.positive.as_ref().is_none_or(|p|p.play!=report.play_id){
                    state.positive=state.prepared.as_ref().filter(|p|p.play==report.play_id).cloned();
                    state.status.progress_revision=state.status.progress_revision.saturating_add(1);
                    state.status.readback=if state.positive.as_ref().is_some_and(|p|p.baseline.is_some()){HistoryReadback::Waiting}else{HistoryReadback::Unknown};
                }else if (half || report.change_reason.as_deref().is_some_and(|r|r!="in_progress")) && state.status.readback!=HistoryReadback::Found{
                    // Recheck after the first half-track ACK or the closing ACK,
                    // retaining the original baseline. Ordinary progress is not polled.
                    state.status.progress_revision=state.status.progress_revision.saturating_add(1);
                    if state.positive.as_ref().is_some_and(|p|p.baseline.is_some()){state.status.readback=HistoryReadback::Waiting;}
                }
            }else if report.total_played_seconds==0.{state.status.start_accepted=true;}
        }
    }
}

pub(crate) type Drain=Arc<std::sync::Mutex<std::sync::mpsc::Receiver<()>>>;
pub(crate) fn spawn(rt:&Handle,auth:Arc<AuthService>,player:PlayerHandle,wave:Arc<WaveService>,no_report:bool,history:Arc<HistoryReporter>)->Option<Drain>{
    if no_report{return None;}
    let(done,drain)=std::sync::mpsc::channel();let mut events=player.subscribe().events;
    let(tx,mut rx)=tokio::sync::mpsc::channel::<(YmClient,i64,PlayReport)>(64);let dispatch_auth=auth.clone();
    rt.spawn(async move {
        while let Some((client,uid,report))=rx.recv().await{
            if !dispatch_auth.session().is_some_and(|(c,a)|a.uid==uid&&c.same_session(&client)){continue;}
            history.begin(&client,uid,&report);
            let accepted=matches!(tokio::time::timeout(std::time::Duration::from_secs(8),client.plays(uid,&report)).await,Ok(Ok(())));
            if !accepted{tracing::warn!("Сервис не подтвердил прослушивание");}
            if dispatch_auth.session().is_some_and(|(c,a)|a.uid==uid&&c.same_session(&client)){
                history.finish(&client,uid,&report,accepted.then(||chrono::Local::now().format("%H:%M:%S").to_string()));
            }
        }
        let _=done.send(());
    });
    rt.spawn(async move{
        let mut attempt:Option<Attempt>=None;
        // Backpressure the listener (not the audio actor) rather than silently
        // dropping a measured midpoint or final report when the FIFO is full.
        let send=|a:&Attempt,report:PlayReport|tx.send((a.client.clone(),a.uid,report));
        loop{
            let event=events.recv().await;
            if attempt.as_ref().is_some_and(|a|!a.current(&auth)){attempt=None;}
            match event {
                Ok(PlayerEvent::TrackStarted(ev))=>{
                    attempt=auth.session_at(ev.selected_at).filter(|_|reportable(&ev.track,&ev.context)).map(|(client,account)|{
                        let radio=wave.radio_context(&ev.track,&ev.context,&client);
                        Attempt{attempt:ev.attempt,client,uid:account.uid,track:ev.track,context:ev.context,play_id:uuid::Uuid::new_v4().to_string(),radio,heard:None,reported:None}
                    });
                }
                Ok(PlayerEvent::TrackAudible(ev))=>{
                    if let Some(a)=attempt.as_mut().filter(|a|ev.catalog&&a.matches(ev.attempt,&ev.track,&ev.context)&&a.reported.is_none())&&let Some(heard)=ev.heard_start{
                        if let Some(report)=a.start_report(heard) && send(a,report).await.is_err(){return;}
                    }
                }
                Ok(PlayerEvent::PositionChanged)|Ok(PlayerEvent::StateChanged)=>{
                    let snap=player.snapshot();let pause=matches!(event,Ok(PlayerEvent::StateChanged))&&!snap.playing&&!snap.buffering;
                    if let Some(a)=attempt.as_mut().filter(|a|snap.track.as_ref().is_some_and(|t|a.matches(snap.attempt,t,&snap.context))&&((snap.playing&&!snap.buffering)||pause)){
                        if let Some(report)=a.next_report(snap.played_seconds,snap.position_ms as f64/1000.,"in_progress",pause) && send(a,report).await.is_err(){return;}
                    }
                }
                Ok(PlayerEvent::TrackEnded(ev))=>{
                    if let Some(mut a)=attempt.take().filter(|a|a.matches(ev.attempt,&ev.track,&ev.context)){
                        if let Some(report)=a.next_report(ev.played,ev.end,if ev.natural{"finish"}else{"skip"},true) && send(&a,report).await.is_err(){return;}
                    }
                }
                Ok(PlayerEvent::PlaybackShutdown)=>return,
                Err(broadcast::error::RecvError::Lagged(_))=>{attempt=None;}
                Err(broadcast::error::RecvError::Closed)=>return,
                _=>{}
            }
        }
    });
    Some(Arc::new(std::sync::Mutex::new(drain)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn attempt()->Attempt{
        let client=YmClient::new(Some("synthetic".into())).unwrap();let track=TrackItem{track_id:"42:21".into(),album_id:"999".into(),duration_ms:120000,..Default::default()};
        let mut context=PlayContext::new("playlist",ym_api::items::contexts::PLAYLIST.1);context.playlist_id=Some("12:15".into());
        Attempt{attempt:7,client,uid:12,track,context,play_id:"fixture-play".into(),radio:None,heard:None,reported:None}
    }
    fn heard()->HeardStart{HeardStart{position_seconds:59.,timestamp:"2026-01-02T03:04:05.000Z".into(),duration_seconds:120.}}
    #[test]
    fn modern_episode_preserves_actual_identity_context_and_equal_total_final(){
        let mut a=attempt();assert!(a.next_report(50.,90.,"finish",true).is_none());
        let initial=a.start_report(heard()).unwrap();assert_eq!((initial.track_id.as_str(),initial.album_id.as_deref()),("42",Some("21")));assert_eq!(initial.context,"playlist");assert_eq!(initial.playlist_id.as_deref(),Some("12:15"));assert_eq!(initial.start_position_seconds,59.);assert_eq!((initial.total_played_seconds,initial.end_position_seconds),(0.,0.));assert!(initial.change_reason.is_none());assert!(a.start_report(heard()).is_none());
        assert!(a.next_report(29.,90.,"in_progress",false).is_none());let progress=a.next_report(31.03,90.,"in_progress",false).unwrap();assert_eq!(progress.play_id,initial.play_id);assert_eq!(progress.start_timestamp,initial.start_timestamp);assert_eq!(progress.total_played_seconds,31.);
        assert!(a.next_report(31.,2.,"in_progress",true).is_none());let end=a.next_report(31.,2.,"skip",true).unwrap();assert_eq!(end.total_played_seconds,progress.total_played_seconds);assert_eq!(end.change_reason.as_deref(),Some("skip"));assert_eq!(end.end_position_seconds,2.);assert_eq!(end.play_id,progress.play_id);
        let mut a=attempt();a.context=PlayContext::new("wave","desktop");a.radio=Some(RadioContext{session:"fixture-session".into(),batch:"batch-1".into(),seeds:"user:onyourwave,settingMoodEnergy:calm".into()});let first=a.start_report(heard()).unwrap();assert_eq!(first.context,"radio");assert_eq!(first.radio_session_id.as_deref(),Some("fixture-session"));assert_eq!(first.batch_id.as_deref(),Some("batch-1"));assert_eq!(first.context_item.as_deref(),Some("user:onyourwave,settingMoodEnergy:calm"));
    }
    #[test]
    fn private_and_local_tracks_never_report_and_invalid_measurements_fail(){
        let t=TrackItem{track_id:"42".into(),..Default::default()};assert!(!reportable(&t,&PlayContext::new("wave",ym_api::items::contexts::PRIVATE_ROOM_FROM)));assert!(reportable(&t,&PlayContext::new("wave","desktop")));assert!(!reportable(&TrackItem{track_id:"offline-demo.wav".into(),..t},&PlayContext::default()));
        let mut a=attempt();let mut invalid=heard();invalid.duration_seconds=0.;assert!(a.start_report(invalid).is_none());assert!(a.start_report(heard()).is_some());assert!(a.next_report(f64::NAN,0.,"finish",true).is_none());
    }
    #[test]
    fn actual_explicit_like_play_matches_queue_policy_without_changing_private_reporting() {
        let track=TrackItem{track_id:"42".into(),artists:"SHAMAN".into(),available:true,..Default::default()};
        assert!(track.blocked());
        let likes=PlayContext::new(ym_api::items::contexts::LIKED.0,ym_api::items::contexts::LIKED.1);
        assert!(reportable(&track,&likes));
        assert!(!reportable(&track,&PlayContext::new("liked",ym_api::items::contexts::PRIVATE_ROOM_FROM)));
        assert!(!reportable(&track,&PlayContext::default()));
        assert!(!reportable(&TrackItem{track_id:"offline-fixture.wav".into(),..track},&likes));
    }
    #[test]
    fn half_track_checkpoint_uses_elapsed_audio_not_seek_position() {
        let mut a=attempt(); let mut h=heard();
        h.duration_seconds=83.; h.position_seconds=0.;
        a.start_report(h).unwrap();
        assert!(a.next_report(3.,72.,"in_progress",false).is_none());
        assert_eq!(a.next_report(30.,79.,"in_progress",false).unwrap().total_played_seconds,30.);
        assert!(a.next_report(41.49,80.,"in_progress",false).is_none());
        assert_eq!(a.next_report(41.5,29.,"in_progress",false).unwrap().total_played_seconds,41.5);
        assert!(a.next_report(41.6,29.1,"in_progress",false).is_none());
        assert!(a.next_report(41.6,29.1,"finish",true).is_some());
        // Short tracks can cross halfway before the very first 30 s heartbeat.
        let mut short=attempt(); let mut h=heard();h.position_seconds=0.;h.duration_seconds=12.;
        short.start_report(h).unwrap();
        assert!(short.next_report(0.01,0.01,"skip",true).is_none());
        assert!(short.next_report(5.99,11.,"in_progress",false).is_none());
        assert!(short.next_report(6.,11.1,"in_progress",false).is_some());
    }
    #[tokio::test]
    async fn halfway_ack_rechecks_and_auto_transition_preserves_last_identified_proof(){
        let auth=AuthService::new(Handle::current(),ym_platform::TokenStore::new());
        let client=YmClient::new(Some("fixture".into())).unwrap();auth.install_test_session(client.clone(),42);
        let status=HistoryReporter::default();status.observe(&auth,&client,&refs(1),0);
        let mut a=attempt();let init=a.start_report(heard()).unwrap();
        status.begin(&client,42,&init);status.finish(&client,42,&init,Some("t0".into()));
        let first=a.next_report(30.,80.,"in_progress",false).unwrap();
        status.begin(&client,42,&first);status.finish(&client,42,&first,Some("t1".into()));
        assert_eq!(status.snapshot(&auth).progress_revision,1);
        let half=a.next_report(60.,70.,"in_progress",false).unwrap();
        status.begin(&client,42,&half);status.finish(&client,42,&half,Some("t2".into()));
        let snapshot=status.snapshot(&auth);
        assert_eq!(snapshot.progress_revision,2);
        let ack=snapshot.accepted.unwrap();
        assert_eq!((ack.played_seconds,ack.duration_seconds,ack.reason.as_deref()),(60.,120.,Some("in_progress")));
        status.observe(&auth,&client,&refs(2),1);
        assert_eq!(status.snapshot(&auth).readback,HistoryReadback::Waiting);
        let mut b=attempt();b.play_id="another-play".into();b.track.track_id="43:21".into();
        let start=b.start_report(heard()).unwrap();
        status.begin(&client,42,&start);status.finish(&client,42,&start,Some("t3".into()));
        let fresh=status.snapshot(&auth);
        assert!(fresh.start_accepted);
        assert_eq!(fresh.accepted.unwrap().track_id,"42");
        // Even when playback moved on while the GET was running, the previous
        // positive remains verifiable, and is never attributed to track 43.
        status.observe(&auth,&client,&refs(2),2);
        assert_eq!(status.snapshot(&auth).readback,HistoryReadback::Found);
        let new_progress=b.next_report(3.,62.,"in_progress",true).unwrap();
        status.begin(&client,42,&new_progress);status.finish(&client,42,&new_progress,Some("t4".into()));
        let updated=status.snapshot(&auth);
        assert_eq!(updated.progress_revision,3);
        assert_eq!(updated.accepted.unwrap().track_id,"43");
        assert_eq!(updated.readback,HistoryReadback::Waiting);
    }
    fn refs(count:usize)->CloudHistory{CloudHistory{entries:(0..count).map(|_|ym_api::client::experiments_collection::HistoryEntry{reference:"42:21".into(),track:None,unavailable:false}).collect(),..Default::default()}}
    #[tokio::test]
    async fn history_ack_is_not_fabricated_and_resets_on_session_change(){
        let auth=AuthService::new(Handle::current(),ym_platform::TokenStore::new());let first=YmClient::new(Some("synthetic-first".into())).unwrap();let second=YmClient::new(Some("synthetic-second".into())).unwrap();auth.install_test_session(first.clone(),42);let status=HistoryReporter::default();
        let mut a=attempt();let init=a.start_report(heard()).unwrap();let progress=a.next_report(30.,89.,"in_progress",false).unwrap();assert_eq!(status.snapshot(&auth),HistoryReportStatus::default());
        status.observe(&auth,&first,&refs(2),0);status.begin(&first,42,&init);status.finish(&first,42,&init,Some("12:00:00".into()));assert!(status.snapshot(&auth).start_accepted);assert!(status.snapshot(&auth).accepted.is_none());assert_eq!(status.snapshot(&auth).progress_revision,0);
        status.begin(&first,42,&progress);status.finish(&first,42,&progress,Some("12:00:30".into()));assert_eq!(status.snapshot(&auth).readback,HistoryReadback::Waiting);assert_eq!(status.snapshot(&auth).progress_revision,1);
        status.observe(&auth,&first,&refs(3),0);assert_eq!(status.snapshot(&auth).readback,HistoryReadback::Waiting);
        status.observe(&auth,&first,&refs(2),1);assert_eq!(status.snapshot(&auth).readback,HistoryReadback::NotFound);
        let final_event=a.next_report(30.,89.,"finish",true).unwrap();
        status.begin(&first,42,&final_event);status.finish(&first,42,&final_event,Some("12:00:31".into()));
        assert_eq!(status.snapshot(&auth).progress_revision,2);assert_eq!(status.snapshot(&auth).readback,HistoryReadback::Waiting);
        status.observe(&auth,&first,&refs(3),2);assert_eq!(status.snapshot(&auth).readback,HistoryReadback::Found);
        status.begin(&first,42,&progress);status.finish(&first,42,&progress,None);assert!(status.snapshot(&auth).failed);assert_eq!(status.snapshot(&auth).accepted.as_ref().map(|ack|ack.at.as_str()),Some("12:00:31"));
        auth.install_test_session(second.clone(),42);assert_eq!(status.snapshot(&auth),HistoryReportStatus::default());status.begin(&second,42,&init);status.finish(&first,42,&progress,Some("12:01:00".into()));status.observe(&auth,&first,&refs(4),2);assert_eq!(status.snapshot(&auth),HistoryReportStatus{pending:true,..Default::default()});
    }
}
