/* Include inside Player. Never report a private room or an unverified local
 * or substitute recording as an actual Yandex catalogue playback. */
- (NSString *)listeningNow {
  NSISO8601DateFormatter *formatter=[NSISO8601DateFormatter new];formatter.formatOptions=NSISO8601DateFormatWithInternetDateTime|NSISO8601DateFormatWithFractionalSeconds;return [formatter stringFromDate:[NSDate date]];
}
- (void)resetListening {
  listeningClock=(ListeningClock){0};waveActualHeard=(WaveHistory){0};listeningIdentity=nil;listeningPlayer=nil;listeningEpoch=-1;listeningAccount=-1;
  listeningSeeking=0;++listeningSeekGeneration;listeningJobs=nil;listeningSending=0;++listeningSendGeneration;
  listeningRadioStarted=nil;waveCloudIDs=nil;waveCloudAt=0;historyReportPending=0;historyReportState=0;historyReportCode=0;historyAckRevision=0;historyAckPlayed=historyAckDuration=0;historyObserved=nil;historyReportedTrack=historyReportedPlay=nil;historyBaseline=-1;historyProof=0;historyReplacementHeard=0;listeningSourceKind=ListeningSourceNone;
}
// Developer diagnostic only: no binding to history screens.
#ifdef LUNAVO_HISTORY_DIAGNOSTICS
- (NSString *)historyReportSummary {
  if(historyReportPending)return @"Отправляем фактическое прослушивание…";
  if(listeningSourceKind==ListeningSourceReplacement&&listeningClock.started)return @"Этот трек учитывается только в Lunavo";
  if(historyReportState==1){
    NSString *proof=historyProof==1?@"новая запись в ответе истории":historyProof==2?@"трек найден; новизна не подтверждена":historyProof==3?@"в истории ещё не найдено":historyProof==4?@"историю не удалось проверить":@"обновите историю";
    return F(@"Трек %@: принято %.1f из %.1f с · %@",historyReportedTrack,historyAckPlayed,historyAckDuration,proof);
  }
  if(historyReportState==2)return historyReportCode>0?F(@"Отправка не подтверждена (HTTP %ld)",(long)historyReportCode):@"Отправка не подтверждена";
  if(historyReplacementHeard)return @"Замены учитываются только в Lunavo";
  return @"Фактических отчётов в этом сеансе пока нет";
}

#endif // LUNAVO_HISTORY_DIAGNOSTICS
- (void)historyReadbackFailed:(NSUInteger)requested {if(requested==historyAckRevision&&historyReportState==1&&historyProof!=1){historyProof=4;}}
- (void)drainListeningJobs {
  if(listeningSending||!listeningJobs.count||!uid.length)return;
  NSDictionary *job=listeningJobs[0];[listeningJobs removeObjectAtIndex:0];
  if([get(job,@"account") integerValue]!=authEpoch){[self drainListeningJobs];return;}
  listeningSending=1;NSInteger generation=listeningSendGeneration,account=authEpoch;
  NSString *path=get(job,@"path");BOOL play=[path hasPrefix:@"/plays?clientNow="],heard=get(job,@"heardTrack")!=nil;
  // Event timestamp is immutable; clientNow describes the actual dispatch, not
  // the earlier moment when a buffered report was enqueued.
  if(play)path=F(@"/plays?clientNow=%@",esc([self listeningNow]));
  [self menuRequest:path method:@"POST" body:get(job,@"body") completion:^(id result,NSInteger response,NSString *error,BOOL stale){
    if(generation!=self->listeningSendGeneration||account!=self->authEpoch)return;
    if(heard){if(self->historyReportPending)self->historyReportPending--;self->historyReportState=listeningReportAccepted(response,error)?1:2;self->historyReportCode=response;
      if(self->historyReportState==1){self->historyAckRevision++;self->historyAckPlayed=[get(job,@"heardSeconds") doubleValue];self->historyAckDuration=[get(job,@"duration") doubleValue];NSString *playID=get(job,@"heardPlay");if(![self->historyReportedPlay isEqualToString:playID]){
        self->historyReportedPlay=playID;self->historyReportedTrack=get(job,@"heardTrack");self->historyBaseline=[get(job,@"baseline") integerValue];self->historyProof=0;}
      }}
    self->listeningSending=0;[self drainListeningJobs]; // No automatic replay of ambiguous POSTs.
  }];
}
- (void)queueListening:(NSString *)path body:(NSDictionary *)body {
  if(!LUNAVO_NETWORK_ENABLED||!path.length||!body||listeningAccount!=authEpoch||!uid.length)return;
  NSString *data=serviceJSON(body);if(!data.length)return;
  id event=[path hasPrefix:@"/plays?clientNow="]?arr(get(body,@"plays")).firstObject:nil;
  NSString *tid=menuID(get(event,@"trackId")),*playID=str(get(event,@"playId"));BOOL heard=tid&&playID.length&&[get(event,@"totalPlayedSeconds") doubleValue]>0;
  if(!listeningJobs)listeningJobs=[NSMutableArray new];if(listeningJobs.count>=96){if(heard){historyReportState=2;historyReportCode=0;}return;}
  NSMutableDictionary *job=[@{@"account":@(authEpoch),@"path":path,@"body":data} mutableCopy];
  if(heard){job[@"heardTrack"]=tid;job[@"heardPlay"]=playID;job[@"baseline"]=@(listeningEpisodeBaseline);job[@"heardSeconds"]=get(event,@"totalPlayedSeconds");job[@"duration"]=get(event,@"trackLengthSeconds");historyReportPending++;}
  [listeningJobs addObject:job];[self drainListeningJobs];
}
- (void)rememberActualListen:(NSString *)fullID {
  if(!uid.length||!fullID.length||privateRoomTrack||servicePrivateRoomTrack(track))return;
  // Session-only rotor deduplication: never persist personal listening IDs.
  waveHistoryRemember(&waveActualHeard,fullID.UTF8String);
}
- (void)rememberCloudHistory:(NSArray *)entries revision:(NSUInteger)requested {
  NSMutableArray *ids=[NSMutableArray new];WaveHistory seen={0};for(NSUInteger i=0;i<entries.count&&ids.count<WaveHistoryLimit;i++){
    NSString *full=str(get(entries[i],@"key"));if(!waveHistoryContains(&seen,full.UTF8String)&&waveHistoryRemember(&seen,full.UTF8String))[ids addObject:full];
  }waveCloudIDs=ids;waveCloudAt=CACurrentMediaTime();
  // Keep the raw metadata occurrence list only in the current account/session.
  // Presence alone may be an older play or another device: compare a prior count.
  NSMutableDictionary *counts=[NSMutableDictionary new];for(NSUInteger i=0;i<entries.count&&i<ServiceHistoryLimit;i++){
    NSString *tid=menuID(get(entries[i],@"trackId"));if(tid)counts[tid]=@([get(counts,tid) integerValue]+1);}
  historyObserved=counts;
  if(requested==historyAckRevision&&historyReportState==1&&historyReportedTrack.length){NSUInteger count=serviceHistoryOccurrenceCount(entries,historyReportedTrack);if(historyProof!=1)historyProof=listeningReadbackState(historyBaseline,(unsigned)count);}
}
- (void)listeningRotor:(NSString *)type now:(NSString *)now total:(double)total duration:(double)duration {
  NSString *radio=serviceReportID(get(listeningIdentity,@"radioSessionId"));if(!radio)return;
  NSString *full=get(listeningIdentity,@"albumId")?F(@"%@:%@",get(listeningIdentity,@"trackId"),get(listeningIdentity,@"albumId")):get(listeningIdentity,@"trackId");
  [self queueListening:F(@"/rotor/session/%@/feedback",esc(radio)) body:listeningRotorEvent(type,now,full,get(listeningIdentity,@"batchId"),total,duration)];
}
- (void)emitListening:(NSString *)reason initial:(BOOL)initial now:(NSString *)now {
  if(!listeningIdentity||listeningAccount!=authEpoch||!listeningClock.started||!uid.length)return;
  double start=listeningClock.start,end=initial?0:listeningClock.end,duration=listeningDuration,total=initial?0:listeningClock.total;
  NSDictionary *event=listeningEvent(listeningIdentity,now,start,end,duration,total,reason);
  [self queueListening:F(@"/plays?clientNow=%@",esc(now)) body:event];if(!initial)listeningClock.lastReport=total;
}
- (void)observeListening:(BOOL)finishing {
  ListeningSource source=listeningSource(privateRoomTrack||servicePrivateRoomTrack(track),localPlaybackPath.length||get(track,@"local"),s3Playback||replaced);
  if(!LUNAVO_NETWORK_ENABLED||!player||loading||!uid.length||!token.length||authBusy||listeningPlaybackOwner!=authEpoch||source==ListeningSourceNone||player.currentItem.status!=1||listeningSeeking){listeningDiscontinuity(&listeningClock);return;}
  NSString *tid=menuTrackID(track);if(!tid){listeningDiscontinuity(&listeningClock);return;}
  double position=seconds(player.currentTime),duration=itemSeconds(player),wall=CACurrentMediaTime();
  if(!(duration>0&&duration<86400))return;
  if(listeningAccount!=authEpoch||listeningEpoch!=epoch||listeningSourceKind!=source){listeningClock=(ListeningClock){0};listeningIdentity=nil;listeningAccount=authEpoch;listeningEpoch=epoch;listeningPlayer=nil;listeningSourceKind=source;}
  if(listeningPlayer!=player){listeningDiscontinuity(&listeningClock);listeningPlayer=player;}
  BOOL wasStarted=listeningClock.started;listeningDuration=duration;
  if(!listeningSample(&listeningClock,position,wall,duration,[self playingRate]>0,finishing))return;
  if(source==ListeningSourceReplacement){if(!wasStarted){[self rememberActualListen:tid];historyReplacementHeard=1;}return;}
  if(!wasStarted){
    NSString *now=[self listeningNow],*album=listeningAlbumID(track),*play=[[NSUUID UUID] UUIDString];
    NSMutableDictionary *identity=[@{@"from":@"lunavo-ios",@"playId":play,@"trackId":tid,@"startTimestamp":now,@"fromCache":[NSNumber numberWithBool:0],@"context":@"various"} mutableCopy];
    if(album.length)identity[@"albumId"]=album;
    NSString *radio=waveID.length?serviceReportID(get(track,@"lunavoRadioSession")):nil,*batch=serviceReportID(get(track,@"lunavoRadioBatch"));
    if(radio&&batch){identity[@"context"]=@"radio";identity[@"radioSessionId"]=radio;identity[@"batchId"]=batch;NSString *seedContext=str(get(track,@"lunavoRadioContext"));if(seedContext.length)identity[@"contextItem"]=seedContext;}
    else{NSString *playlist=str(get(track,@"lunavoPlaylistID"));NSArray *parts=[playlist componentsSeparatedByString:@":"];if(parts.count==2&&menuID(parts[0])&&menuID(parts[1])){identity[@"context"]=@"playlist";identity[@"contextItem"]=playlist;identity[@"playlistId"]=playlist;}}
    listeningEpisodeBaseline=historyObserved?(NSInteger)[get(historyObserved,tid) integerValue]:-1;
    listeningIdentity=identity;[self rememberActualListen:album.length?F(@"%@:%@",tid,album):tid];
    if(radio&&batch){if(!listeningRadioStarted)listeningRadioStarted=[NSMutableSet new];
      if(![listeningRadioStarted containsObject:radio]){if(listeningRadioStarted.count>=64)listeningRadioStarted=[NSMutableSet new];[listeningRadioStarted addObject:radio];[self listeningRotor:@"radioStarted" now:now total:0 duration:duration];}
      [self listeningRotor:@"trackStarted" now:now total:0 duration:duration];}
    [self emitListening:nil initial:1 now:now];
  }
  if(!finishing&&listeningProgressDue(&listeningClock,listeningDuration,0))[self emitListening:@"in_progress" initial:0 now:[self listeningNow]];
}
- (void)flushListening {
  [self observeListening:0];if(listeningProgressDue(&listeningClock,listeningDuration,1))[self emitListening:@"in_progress" initial:0 now:[self listeningNow]];
  listeningDiscontinuity(&listeningClock);
}
- (void)finishListening:(ListeningEnd)end {
  [self observeListening:end==ListeningNatural];
  if(listeningIdentity&&listeningAccount==authEpoch&&listeningClock.started&&listeningClock.total>0){NSString *now=[self listeningNow];
    [self emitListening:F(@"%s",listeningEndReason(end)) initial:0 now:now];
    [self listeningRotor:F(@"%s",listeningRotorEndReason(end)) now:now total:listeningClock.total duration:listeningDuration];}
  listeningClock=(ListeningClock){0};listeningIdentity=nil;listeningPlayer=nil;listeningEpoch=-1;listeningSeeking=0;++listeningSeekGeneration;
}
- (void)seekListening:(CMTime)target exact:(BOOL)exact {
  if(!player)return;[self flushListening];listeningSeeking=1;
  NSInteger generation=++listeningSeekGeneration,selection=epoch;AVPlayer *current=player;CMTime tolerance=exact?(CMTime){0,1,1,0}:(CMTime){0,0,5,0};
  [current seekToTime:target toleranceBefore:tolerance toleranceAfter:tolerance completionHandler:^(BOOL finished){
    [[NSOperationQueue mainQueue] addOperationWithBlock:^{if(generation==self->listeningSeekGeneration&&selection==self->epoch&&current==self->player){self->listeningSeeking=0;listeningDiscontinuity(&self->listeningClock);}}];
  }];
}
