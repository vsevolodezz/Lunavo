/* Account-scoped metadata UI for the existing Yandex account. All requests use
 * the account/epoch-guarded metadata transport; no service downloads media. */
- (NSString *)serviceTitle {
  switch(serviceSection){
    case ServiceRooms: case ServiceRoom:return @"Совместная волна";
    case ServiceHistory:return @"История";
    case ServiceArtists:return @"Исполнители";
    case ServiceAlbums:return @"Альбомы";
    case ServiceRecommendations:return @"Рекомендации";
    case ServiceSimilarTracks:return @"Похожие треки";
    case ServiceSimilarArtists:return @"Похожие исполнители";
    case ServiceDislikedArtists:return @"Не рекомендовать исполнителей";
    default:return @"Музыка";
  }
}
- (void)pauseCloudHistory {
  if(historyRefresh.inFlight||historyRequestTask){
    ++serviceGeneration;if(serviceSection==ServiceHistory)serviceBusy=0;
    [historyRequestTask cancel];historyRequestTask=nil;
  }
  historyRefreshReset(&historyRefresh);
}
- (void)refreshCloudHistory {
  BOOL active=LUNAVO_NETWORK_ENABLED&&page==Services&&serviceSection==ServiceHistory&&uid.length&&token.length&&!authBusy&&[UIApplication sharedApplication].applicationState==0;
  if(!active){if(historyRefresh.started||historyRequestTask)[self pauseCloudHistory];return;}
  if(historyRefreshDue(&historyRefresh,active,serviceBusy,CACurrentMediaTime(),historyAckRevision))[self serviceLoad:0];
}
- (void)resetMusicServices {
  [self pauseCloudHistory];
  ++roomPickerRequest;roomPickerLoading=0;roomWaveHistory=(WaveHistory){0};++serviceGeneration;serviceRows=nil;serviceRoom=nil;serviceCreatedInviteID=nil;serviceError=nil;serviceNext=nil;serviceBusy=0;
  servicePlaylist=nil;serviceSubject=nil;artistDislikeBusy=0;artistDislikeModels=nil;servicePlayingRoom=nil;servicePage=0;
  detailEntity=nil;detailArtist=0;serviceCoverPlaylist=nil;serviceCoverPicker=nil;serviceCoverBusy=0;[serviceCoverArtTask cancel];serviceCoverArtTask=nil;servicePlaylistCover=nil;
}
- (BOOL)serviceCurrent:(NSInteger)generation account:(NSInteger)account {
  return generation==serviceGeneration&&account==authEpoch&&uid.length;
}
- (void)serviceFinish:(NSArray *)rows error:(NSString *)error append:(BOOL)append {
  BOOL history=serviceSection==ServiceHistory;
  BOOL changed=!history||(rows&&(!serviceRows||![serviceRows isEqualToArray:rows]))||(serviceError!=error&&![serviceError isEqualToString:error]);
  if(history){historyRequestTask=nil;historyRefreshComplete(&historyRefresh,CACurrentMediaTime());}
  serviceBusy=0;serviceError=error;
  if(rows){
    if(append&&serviceRows.count){NSMutableArray *all=[serviceRows mutableCopy];for(NSUInteger i=0;i<rows.count&&all.count<1000;i++)[all addObject:rows[i]];serviceRows=all;}
    else serviceRows=rows;
    if(serviceRows.count>=1000)serviceNext=nil;
  }
  if(page==Services&&(changed||!serviceRows))[self draw];
}
- (void)serviceOpen:(UIButton *)b {[self serviceOpenSection:b.tag];}
- (void)serviceOpenSection:(NSInteger)section {
  if(!uid.length){[self login];return;}
  if(serviceSection==ServiceHistory)[self pauseCloudHistory];
  serviceOrigin=page==Home?Home:page==PlaylistSongs?PlaylistSongs:page==Recordings?Recordings:Collection;serviceOriginQueuePanel=0;serviceSubject=nil;
  serviceSection=section;serviceRows=nil;serviceRoom=nil;serviceNext=nil;serviceError=nil;servicePage=0;serviceBusy=0;++serviceGeneration;
  if(serviceSection==ServiceRecommendations)servicePlaylist=activePlaylist;else servicePlaylist=nil;
  [self go:Services];if(section==ServiceHistory)[self refreshCloudHistory];else [self serviceLoad:0];
}
- (void)serviceBack {
  ++serviceGeneration;serviceBusy=0;
  if(serviceSection==ServiceRoom){serviceSection=ServiceRooms;serviceRoom=nil;serviceRows=nil;[self draw];[self serviceLoad:0];return;}
  if(serviceSection==ServiceSimilarTracks||serviceSection==ServiceSimilarArtists){
    queuePanel=serviceOriginQueuePanel;[self go:serviceOrigin>=Home&&serviceOrigin<Services?serviceOrigin:Collection];return;
  }
  [self go:serviceOrigin==Home?Home:serviceOrigin==PlaylistSongs?PlaylistSongs:serviceOrigin==Recordings?Recordings:Collection];
}
- (void)serviceRefresh {if(serviceSection==ServiceHistory||(serviceSection==ServiceDislikedArtists&&artistDislikeBusy))return;if(!serviceBusy){servicePage=0;serviceNext=nil;[self serviceLoad:0];}}
- (void)serviceMore {if(!serviceBusy)[self serviceLoad:1];}
- (void)serviceHistoryFinish:(NSArray *)entries details:(NSDictionary *)details {
  NSMutableArray *out=[NSMutableArray new];
  for(NSUInteger i=0;i<entries.count;i++){
    id e=entries[i],model=serviceHistoryDisplayModel(e,details);
    // Each raw occurrence survives missing metadata; unavailable rows cannot
    // start playback, and a bare fallback retains its actual album rather than inventing one.
    if(!serviceModelForRef(model,str(get(e,@"trackId")))){
      BOOL unavailable=serviceLikeExplicitlyUnavailable(model);NSString *title=str(get(e,@"title"));if(!title.length)title=str(get(model,@"title"));
      [out addObject:@{@"name":title.length?title:(unavailable?@"Недоступный трек":@"Трек не загружен"),@"detail":unavailable?@"Недоступен":@"Не удалось загрузить",@"unavailable":[NSNumber numberWithBool:1]}];continue;
    }
    [out addObject:@{@"name":str(get(model,@"title")),@"detail":artists(model),@"model":model}];
  }
  // History itself loaded successfully. Keep unavailable occurrences without
  // presenting missing per-track details as a failed history refresh.
  [self serviceFinish:out error:nil append:0];
}
- (void)serviceHydrateHistoryBare:(NSArray *)entries wanted:(NSArray *)wanted offset:(NSUInteger)cursor details:(NSMutableDictionary *)details generation:(NSInteger)generation account:(NSInteger)account {
  if(![self serviceCurrent:generation account:account])return;
  if(cursor>=wanted.count){[self serviceHistoryFinish:entries details:details];return;}
  NSMutableArray *chunk=[NSMutableArray new];while(cursor<wanted.count&&chunk.count<100)[chunk addObject:wanted[cursor++]];
  historyRequestTask=[self menuRequest:@"/tracks" method:@"POST" body:F(@"track-ids=%@",esc([chunk componentsJoinedByString:@","])) completion:^(id result,NSInteger response,NSString *error,BOOL stale){
    if(![self serviceCurrent:generation account:account])return;
    NSArray *raw=error?nil:arr(result);if(!raw||raw.count>10000){[self serviceHydrateHistoryBare:entries wanted:wanted offset:cursor details:details generation:generation account:account];return;}
    for(NSUInteger i=0;i<raw.count;i++){NSString *tid=menuTrackID(raw[i]);id model=tid&&[chunk containsObject:tid]?serviceModelForRef(raw[i],tid):nil;if(tid&&[chunk containsObject:tid]&&serviceLikeIdentity(raw[i],tid)&&serviceLikeExplicitlyUnavailable(raw[i]))details[tid]=raw[i];else if(model&&!serviceLikeExplicitlyUnavailable(get(details,tid)))details[tid]=model;}
    [self serviceHydrateHistoryBare:entries wanted:wanted offset:cursor details:details generation:generation account:account];
  }];
}
- (void)serviceHistoryFallback:(NSArray *)entries details:(NSMutableDictionary *)details generation:(NSInteger)generation account:(NSInteger)account {
  NSMutableArray *wanted=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<entries.count;i++){id e=entries[i];NSString *tid=str(get(e,@"trackId"));
    if(tid.length&&!get(e,@"model")&&!get(e,@"unavailableModel")&&!get(e,@"fallbackModel")&&!get(details,str(get(e,@"key")))&&!get(details,tid)&&![seen containsObject:tid]){[seen addObject:tid];[wanted addObject:tid];}}
  [self serviceHydrateHistoryBare:entries wanted:wanted offset:0 details:details generation:generation account:account];
}
- (void)serviceHydrateHistory:(NSArray *)entries offset:(NSUInteger)cursor details:(NSMutableDictionary *)details generation:(NSInteger)generation account:(NSInteger)account {
  if(![self serviceCurrent:generation account:account])return;
  NSMutableArray *requests=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  while(cursor<entries.count&&requests.count<50){id row=entries[cursor++];NSString *key=str(get(row,@"key"));
    if(!get(row,@"model")&&!get(row,@"unavailableModel")&&!get(details,key)&&![seen containsObject:key]){id req=get(row,@"request");if(req){[seen addObject:key];[requests addObject:req];}}
  }
  if(!requests.count){[self serviceHistoryFallback:entries details:details generation:generation account:account];return;}
  historyRequestTask=[self menuRequest:@"/music-history/items" method:@"POST" body:serviceJSON(@{@"items":requests}) completion:^(id result,NSInteger code,NSString *error,BOOL stale){
    if(![self serviceCurrent:generation account:account])return;
    NSArray *rows=arr(get(result,@"items"));if(error||!rows||rows.count>10000){[self serviceHydrateHistory:entries offset:cursor details:details generation:generation account:account];return;}
    for(NSUInteger i=0;i<rows.count;i++){
      NSDictionary *r=serviceHistoryRow(rows[i]);NSString *key=get(r,@"key");id model=get(r,@"model");if(key&&[seen containsObject:key]){if(get(r,@"unavailableModel"))details[key]=get(r,@"unavailableModel");else if(model&&!serviceLikeExplicitlyUnavailable(get(details,key)))details[key]=model;else if(get(r,@"fallbackModel")&&!serviceLikeExplicitlyUnavailable(get(details,get(r,@"trackId"))))details[get(r,@"trackId")]=get(r,@"fallbackModel");}
    }
    [self serviceHydrateHistory:entries offset:cursor details:details generation:generation account:account];
  }];
}
// Similar-item catalogs are metadata navigation only. Playback changes only
// when the user explicitly selects a track from ServiceSimilarTracks.
- (void)openSimilarCatalog:(id)item artist:(BOOL)artist {
  if(!uid.length||!serviceSimilarPath(item,artist)||(!artist&&(get(item,@"local")||servicePrivateRoomTrack(item))))return;
  if(serviceSection==ServiceHistory)[self pauseCloudHistory];
  if(page!=Services){serviceOrigin=page;serviceOriginQueuePanel=queuePanel;}
  serviceSubject=item;serviceSection=artist?ServiceSimilarArtists:ServiceSimilarTracks;
  serviceRows=nil;serviceError=nil;serviceNext=nil;servicePage=0;serviceBusy=0;++serviceGeneration;
  [self go:Services];[self serviceLoad:0];
}
- (void)similarDetailArtists {if(detailArtist&&detailEntity)[self openSimilarCatalog:detailEntity artist:1];}
- (void)dislikeDetailArtist {if(detailArtist&&detailEntity)[self serviceArtistDislike:detailEntity];}

// Artist recommendations are account-scoped, separate from track dislikes.
// Always read the current server state before offering the explicit inverse
// action. No local optimistic state, no replay of a failed/ambiguous POST.
- (void)serviceSetArtistDislike:(id)artist desired:(BOOL)desired account:(NSInteger)account {
  NSString *path=serviceDislikedArtistsPath(uid,desired?1:0),*payload=serviceDislikedArtistBody(artist);
  if(account!=authEpoch||!path||!payload||artistDislikeBusy)return;
  artistDislikeBusy=1;
  [self menuRequest:path method:@"POST" body:payload completion:^(id result,NSInteger response,NSString *error,BOOL stale){
    if(account!=self->authEpoch)return;
    self->artistDislikeBusy=0;
    BOOL accepted=serviceArtistMutationAccepted(result,error);
    self->artistDislikeModels=accepted?serviceArtistModelsAfterMutation(self->artistDislikeModels,artist,desired):nil;
    if(accepted&&self->page==Services&&(self->serviceSection==ServiceDislikedArtists||(desired&&self->serviceSection==ServiceArtists))){
      // Change visible state only after the server acknowledged the mutation.
      NSMutableArray *out=[NSMutableArray new];NSString *key=menuTrackID(artist);
      for(NSUInteger i=0;i<self->serviceRows.count;i++){id row=self->serviceRows[i];if(![menuTrackID(get(row,@"model")) isEqualToString:key])[out addObject:row];}
      if(desired&&self->serviceSection==ServiceDislikedArtists)[out addObject:serviceDislikedArtistRow(artist)];
      self->serviceRows=out;
      if(self->serviceBusy){++self->serviceGeneration;self->serviceBusy=0;}
      [self serviceLoad:0];
    }else if(self->page==Services&&self->serviceSection==ServiceDislikedArtists&&!self->serviceBusy)[self serviceLoad:0];
    [self notify:accepted?(desired?@"Исполнитель исключён из рекомендаций":@"Исполнителя снова можно рекомендовать"):@"Не удалось подтвердить изменение рекомендаций. Проверьте и повторите."];
    if(self->page==Search&&self->detailArtist)[self draw];
  }];
}
- (void)serviceArtistDislike:(id)artist {
  NSString *path=serviceDislikedArtistsPath(uid,-1),*key=menuTrackID(artist);
  if(!path||!key||artistDislikeBusy||self.presentedViewController)return;
  NSInteger account=authEpoch,origin=page,viewRequest=request,generation=serviceGeneration;
  artistDislikeBusy=1;
  [self menuRequest:path method:@"GET" body:nil completion:^(id result,NSInteger response,NSString *error,BOOL stale){
    if(account!=self->authEpoch)return;
    self->artistDislikeBusy=0;
    if(self->page!=origin||(origin==Search&&self->request!=viewRequest)||(origin==Services&&self->serviceGeneration!=generation)||self.presentedViewController){
      if(self->page==Services&&self->serviceSection==ServiceDislikedArtists&&!self->serviceBusy)[self serviceLoad:0];return;
    }
    NSArray *models=error?nil:serviceDislikedArtistModels(result);
    if(!models){self->artistDislikeModels=nil;[self notify:@"Не удалось проверить рекомендации исполнителей. Попробуйте ещё раз."];return;}
    self->artistDislikeModels=models;
    BOOL disabled=serviceArtistDisliked(models,artist);
    if(origin==Services&&self->serviceSection==ServiceDislikedArtists&&!disabled){
      [self serviceLoad:0];[self notify:@"Отметка уже снята"];return;
    }
    NSString *name=str(get(artist,@"name"));if(!name.length)name=@"Исполнитель";
    NSString *note=disabled?F(@"Яндекс Музыка снова сможет рекомендовать треки исполнителя «%@».",name):F(@"Яндекс Музыка перестанет рекомендовать треки исполнителя «%@» и снимет отметку «Нравится», если она есть.",name);
    LunavoDialog *sheet=makeDialog(disabled?@"Вернуть рекомендации?":@"Не рекомендовать исполнителя?",note,@[@"Отмена",disabled?@"Вернуть":@"Не рекомендовать"],1,disabled?-1:1,0,^(NSInteger i,NSString *value){
      if(i==1&&account==self->authEpoch&&self->page==origin&&(origin!=Search||self->request==viewRequest)&&(origin!=Services||self->serviceGeneration==generation))
        [self serviceSetArtistDislike:artist desired:!disabled account:account];
    });
    [self presentViewController:sheet animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
  }];
}
- (void)serviceLoad:(BOOL)append {
  if(serviceBusy)return;
  if(!uid.length){[self serviceFinish:nil error:@"Войдите в аккаунт" append:0];return;}
  NSString *path=nil;NSInteger section=serviceSection;BOOL more=append;
  if(section==ServiceRooms)path=@"/wave/rooms";
  else if(section==ServiceRoom){NSString *rid=serviceRoomID(serviceRoom);if(rid)path=F(@"/wave/rooms/%@",serviceRoomSegment(rid));}
  else if(section==ServiceHistory){
    // Polling is metadata-only: never flush, create or alter listening reports.
    if(!historyRefreshDue(&historyRefresh,LUNAVO_NETWORK_ENABLED&&page==Services&&uid.length&&token.length&&!authBusy&&[UIApplication sharedApplication].applicationState==0,serviceBusy,CACurrentMediaTime(),historyAckRevision))return;
    historyRefreshBegin(&historyRefresh,historyAckRevision);
    path=@"/music-history?fullModelsCount=100";
  }
  else if(section==ServiceSimilarTracks||section==ServiceSimilarArtists)path=serviceSimilarPath(serviceSubject,section==ServiceSimilarArtists);
  else if(section==ServiceDislikedArtists){if(artistDislikeBusy)return;path=serviceDislikedArtistsPath(uid,-1);}
  else if(section==ServiceArtists||section==ServiceAlbums)path=F(@"/users/%@/likes/%@/page?page=%ld&pageSize=50&%@",uid,section==ServiceArtists?@"artists":@"albums",(long)(more?servicePage+1:0),section==ServiceArtists?@"withTimestamps=true":@"rich=true");
  else if(section==ServiceRecommendations){NSString *owner=menuPlaylistOwner(servicePlaylist),*kind=menuID(get(servicePlaylist,@"kind"));if(owner&&kind)path=F(@"/users/%@/playlists/%@/recommendations",owner,kind);}
  if(!path){[self serviceFinish:nil error:@"Недоступные сведения" append:0];return;}
  serviceBusy=1;if(section!=ServiceHistory)serviceError=nil;NSInteger generation=++serviceGeneration,account=authEpoch;
  NSUInteger historyRevision=historyAckRevision;
  NSString *expectedRoom=serviceRoomID(serviceRoom);
  if(page==Services&&(section!=ServiceHistory||(!serviceRows&&!serviceError.length)))[self draw];
  NSURLSessionDataTask *task=[self menuRequest:path method:@"GET" body:nil completion:^(id result,NSInteger code,NSString *error,BOOL stale){
    if(![self serviceCurrent:generation account:account])return;
    if(error){if(section==ServiceRoom&&expectedRoom)self->serviceRoom=@{@"id":expectedRoom};if(section==ServiceHistory){[self historyReadbackFailed:historyRevision];[self serviceFinish:nil error:@"Не удалось обновить историю. Повторим автоматически." append:0];}else if(section==ServiceDislikedArtists||section==ServiceSimilarTracks||section==ServiceSimilarArtists)[self serviceFinish:nil error:@"Не удалось загрузить список. Попробуйте ещё раз." append:0];else [self serviceFinish:nil error:error append:0];return;}
    if(section==ServiceRoom){if(![serviceRoomID(result) isEqualToString:expectedRoom]){if(expectedRoom)self->serviceRoom=@{@"id":expectedRoom};[self serviceFinish:nil error:@"Некорректный ответ комнаты" append:0];return;}self->serviceRoom=result;[self serviceFinish:[NSArray new] error:nil append:0];return;}
    if(section==ServiceHistory){NSArray *entries=serviceHistoryRows(result);if(!entries){[self historyReadbackFailed:historyRevision];[self serviceFinish:nil error:@"Не удалось обновить историю. Повторим автоматически." append:0];return;}
      [self rememberCloudHistory:entries revision:historyRevision];
      [self serviceHydrateHistory:entries offset:0 details:[NSMutableDictionary new] generation:generation account:account];return;}
    if(section==ServiceSimilarTracks||section==ServiceSimilarArtists||section==ServiceDislikedArtists){
      BOOL artist=section==ServiceSimilarArtists;
      NSArray *models=section==ServiceDislikedArtists?serviceDislikedArtistModels(result):serviceSimilarItems(result,self->serviceSubject,artist);
      if(!models){[self serviceFinish:nil error:@"Не удалось загрузить список. Попробуйте ещё раз." append:0];return;}
      if(section==ServiceDislikedArtists)self->artistDislikeModels=models;
      NSMutableArray *out=[NSMutableArray new];
      for(NSUInteger i=0;i<models.count;i++){
        id model=models[i];NSDictionary *row=nil;
        if(section==ServiceDislikedArtists)row=serviceDislikedArtistRow(model);
        else if(artist)row=serviceFavoriteRow(model,1);
        else if(!serviceUnavailableTrack(model)&&[self tracks:@[model]].count)row=@{@"name":str(get(model,@"title")),@"detail":artists(model),@"model":model};
        if(row)[out addObject:row];
      }
      [self serviceFinish:out error:nil append:0];return;
    }
    NSArray *raw=section==ServiceRooms?arr(result):arr(get(result,section==ServiceArtists?@"artists":section==ServiceAlbums?@"albums":@"tracks"));
    if(!raw||raw.count>10000){[self serviceFinish:nil error:@"Некорректный ответ сервиса" append:0];return;}
    NSMutableArray *out=[NSMutableArray new];
    for(NSUInteger i=0;i<raw.count&&out.count<200;i++){
      id item=raw[i];NSDictionary *row=nil;
      if(section==ServiceRooms&&servicePendingRoom(item)){
        row=@{@"pending":item};
      }else if(section==ServiceRooms&&serviceRoomID(item)){NSString *people=serviceRoomPeople(item,self->uid);row=@{@"name":serviceRoomName(item),@"detail":people.length?F(@"%@ · %@",people,serviceRoomStatus(item)):serviceRoomStatus(item),@"room":item};}
      else if(section==ServiceArtists||section==ServiceAlbums)row=serviceFavoriteRow(item,section==ServiceArtists);
      else if(section==ServiceRecommendations&&[self tracks:@[item]].count)row=@{@"name":str(get(item,@"title")),@"detail":artists(item),@"model":item};
      if(row)[out addObject:row];
    }
    if(section==ServiceArtists||section==ServiceAlbums){if(more)self->servicePage++;else self->servicePage=0;
      long total=str(get(get(result,@"pager"),@"total")).integerValue;self->serviceNext=raw.count==50&&(total<=0||(self->servicePage+1)*50<total)?@"more":nil;}
    else self->serviceNext=nil;
    [self serviceFinish:out error:nil append:more];
  }];
  if(section==ServiceHistory)historyRequestTask=task;
}
- (void)serviceOpenRoomID:(NSString *)rid {
  rid=serviceOpaqueRoomID(rid);if(!rid||serviceBusy)return;
  serviceSection=ServiceRoom;serviceRoom=@{@"id":rid};serviceRows=nil;serviceError=nil;serviceNext=nil;++serviceGeneration;[self draw];[self serviceLoad:0];
}
- (void)serviceRoomByInput {
  if(serviceBusy||self.presentedViewController||!uid.length)return;
  NSInteger account=authEpoch,generation=serviceGeneration;
  LunavoDialog *dialog=makeDialog(@"Присоединиться к волне",@"Вставьте полученный код волны. Приглашение по ссылке можно принять в Яндекс Музыке.",@[@"Отмена",@"Продолжить"],1,-1,0,^(NSInteger i,NSString *value){
    if(i!=1||![self serviceCurrent:generation account:account]||self->page!=Services||self->serviceSection!=ServiceRooms)return;
    NSString *rid=serviceToken(trimText(value));if(!rid){[self notify:@"Проверьте код волны"];return;}[self serviceOpenRoomID:rid];
  });dialog.hint=@"Код волны";[self presentViewController:dialog animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
- (void)serviceOpenWaveInvites {
  [[UIApplication sharedApplication] openURL:[NSURL URLWithString:@"https://music.yandex.ru/collection/multivibes"] options:[NSDictionary new] completionHandler:nil];
}
- (void)fetchRoomDetail:(NSString *)rid completion:(void (^)(id,NSInteger,NSString *,BOOL))completion {
#ifdef LUNAVO_CI_OFFLINE
  if(previewRoomResponse){id detail=get(previewRoomDetails,rid);completion(detail,detail?200:404,detail?nil:@"Не удалось проверить",0);return;}
#endif
  [self menuRequest:F(@"/wave/rooms/%@",serviceRoomSegment(rid)) method:@"GET" body:nil completion:completion];
}
- (void)startChosenRoom:(id)payload account:(NSInteger)account generation:(NSInteger)generation {
  NSString *rid=serviceRoomID(payload);if(!rid||page!=Home||authEpoch!=account||roomPickerRequest!=generation)return;
  NSInteger selection=++roomPickerRequest;roomPickerLoading=1;[self draw];
  [self fetchRoomDetail:rid completion:^(id room,NSInteger response,NSString *error,BOOL stale){
    if(self->page!=Home||self->authEpoch!=account||self->roomPickerRequest!=selection)return;
    self->roomPickerLoading=0;NSArray *seeds=error?nil:servicePlayableRoomSeeds(room,rid,self->uid);
    if(!seeds){[self draw];[self notify:error?:@"Волна недоступна: участие или настройки не подтверждены"];return;}
    // Leave the previous playback untouched until the exact room was verified.
    [self serviceStartSeeds:seeds room:rid];[self draw];
  }];
}
// Checking access opens the room details and performs only the existing
// read-only detail GET. Never touch the active wave or playback from this action.
- (void)checkChosenRoom:(id)payload account:(NSInteger)account generation:(NSInteger)generation {
  NSString *rid=serviceRoomID(payload);if(!rid||page!=Home||authEpoch!=account||roomPickerRequest!=generation)return;
  serviceOrigin=Home;serviceSection=ServiceRoom;serviceRoom=@{@"id":rid};serviceRows=nil;serviceError=nil;serviceNext=nil;servicePage=0;serviceBusy=0;++serviceGeneration;
  [self go:Services];[self serviceLoad:0];
}
- (NSArray *)roomChooserRows:(NSArray *)choices {
  NSMutableArray *rows=[NSMutableArray new];
  for(NSUInteger i=0;i<choices.count;i++){id choice=choices[i],room=get(choice,@"room");NSString *rid=serviceRoomID(room);
    if(servicePendingRoom(room))continue;BOOL ready=serviceRoomChoiceReady(choice,uid);
    if(ready)[rows addObject:menuRow(MenuRoomPlay,1,@"play.fill",get(choice,@"name"),get(choice,@"detail"),[servicePlayingRoom isEqualToString:rid],0,room)];
    else [rows addObject:menuRow(MenuRoomCheck,1,@"checkmark.shield",get(choice,@"name"),@"Проверить доступ",0,1,room)];}
  if(!rows.count)[rows addObject:menuRow(MenuRoomManage,1,@"person.2",@"Совместная волна",nil,0,1,nil)];return rows;
}
- (void)enrichRoomChooser:(LunavoTrackMenuController *)menu choices:(NSMutableArray *)choices account:(NSInteger)account generation:(NSInteger)generation {
  // Show the real list immediately. A bounded parallel refresh enriches names;
  // additional candidates always revalidate on tap rather than blocking UI.
  NSUInteger limit=choices.count<8?choices.count:8;__weak Player *weak=self;__weak LunavoTrackMenuController *weakMenu=menu;
  for(NSUInteger i=0;i<limit;i++){
    id candidate=choices[i];NSString *rid=serviceRoomID(get(candidate,@"room"));
    [self fetchRoomDetail:rid completion:^(id room,NSInteger response,NSString *error,BOOL stale){
      Player *owner=weak;LunavoTrackMenuController *visible=weakMenu;
      if(!owner||!visible||owner->page!=Home||owner->authEpoch!=account||owner->roomPickerRequest!=generation||owner.presentedViewController!=visible)return;
      choices[i]=serviceRoomChoiceDetail(candidate,error?nil:room,owner->uid);visible.menuRows=[owner roomChooserRows:choices];[visible refreshPage];
#ifdef LUNAVO_CI_OFFLINE
      if(owner->previewRoomResponse){[visible.view layoutIfNeeded];dispatch_after(dispatch_time(0,250000000),dispatch_get_main_queue(),^{
        if(owner.presentedViewController==visible&&owner->page==Home)[owner previewRoomProof:@"Rooms" root:visible.view labels:@[@"Выберите волну",@"Совместная волна",@"Анна",@"Вечерняя волна"]];});}
#endif
    }];
  }
}
- (void)showRoomChooser:(NSArray *)choices account:(NSInteger)account generation:(NSInteger)generation {
  if(page!=Home||authEpoch!=account||roomPickerRequest!=generation||self.presentedViewController)return;
  LunavoTrackMenuController *menu=[LunavoTrackMenuController new];menu.songTitle=@"Выберите волну";menu.songArtists=@"Совместная волна";menu.songCover=logo;
  NSMutableArray *mutable=[choices mutableCopy];NSUInteger limit=mutable.count<8?mutable.count:8;
  for(NSUInteger i=0;i<limit;i++){id choice=mutable[i],room=get(choice,@"room");if(!serviceRoomChoiceReady(choice,uid))mutable[i]=serviceRoomChoice(room,uid,str(get(choice,@"title")),@"Проверяем доступ…");}
  if(!choices.count){menu.songArtists=@"Пока нет доступных волн";menu.emptyNote=@"Создайте волну с другом в разделе управления.";}
  menu.menuRows=[self roomChooserRows:mutable];__weak Player *weak=self;
  menu.onAction=^(NSInteger action,id payload){Player *owner=weak;if(!owner||owner->page!=Home||owner->authEpoch!=account||owner->roomPickerRequest!=generation)return;
    if(action==MenuRoomPlay)[owner startChosenRoom:payload account:account generation:generation];
    else if(action==MenuRoomCheck)[owner checkChosenRoom:payload account:account generation:generation];
    else if(action==MenuRoomManage)[owner serviceOpenSection:ServiceRooms];
  };
  prepareLunavoDialog(menu);
  [self presentViewController:menu animated:!UIAccessibilityIsReduceMotionEnabled() completion:^{
    if(self->page==Home&&self->authEpoch==account&&self->roomPickerRequest==generation&&self.presentedViewController==menu)[self enrichRoomChooser:menu choices:mutable account:account generation:generation];
  }];
}
- (void)chooseJointWave {
  if(!uid.length){[self login];return;}if(page!=Home||self.presentedViewController||roomPickerLoading)return;
  NSInteger account=authEpoch,generation=++roomPickerRequest;roomPickerLoading=1;[self draw];
  void (^done)(id,NSInteger,NSString *,BOOL)=^(id result,NSInteger response,NSString *error,BOOL stale){
    if(self->roomPickerRequest!=generation||self->authEpoch!=account||self->page!=Home)return;
    self->roomPickerLoading=0;[self draw];NSArray *choices=error?nil:serviceRoomChoices(result,self->uid);
    if(!choices){[self notify:error?:@"Не удалось загрузить совместные волны"];return;}
    [self showRoomChooser:choices account:account generation:generation];
  };
#ifdef LUNAVO_CI_OFFLINE
  if(previewRoomResponse){done(previewRoomResponse,200,nil,0);return;}
#endif
  [self menuRequest:@"/wave/rooms" method:@"GET" body:nil completion:done];
}
- (void)serviceStartSeeds:(NSArray *)seeds room:(NSString *)room {
  NSArray *verified=serviceSeeds(seeds);if(!uid||!verified||!serviceOpaqueRoomID(room))return;
  [self cancelWaveRequest];waveID=nil;waveSeeds=nil;roomWaveHistory=(WaveHistory){0};servicePlayingRoom=room;
  // Room callers hold freshly verified detail/seeds. Every later batch still
  // revalidates membership; no duplicate first lookup before launching.
  [self loadVerifiedWaveBatch:verified refresh:0 advance:0 renew:1 retry:0 autoplay:!audioInterruption.active&&!audioInterruption.retryPending];
}
- (void)serviceRoomAction:(UIButton *)button {
  if(page!=Services||button.superview!=body||serviceBusy||!uid.length)return;
  NSInteger action=button.tag;if(action<RoomCreate||action>RoomPlay||self.presentedViewController)return;
  if(action==RoomCreate||action==RoomRename||action==RoomExit){
    NSString *rid=serviceRoomID(serviceRoom),*name=serviceRoomName(serviceRoom);NSInteger generation=serviceGeneration,account=authEpoch;
    BOOL rename=action==RoomRename,leave=action==RoomExit;
    BOOL pendingExit=leave&&serviceOutgoingDraft(serviceRoom,uid,serviceCreatedInviteID);
    NSString *caption=pendingExit?@"Отменить приглашение?":rename?@"Переименовать волну":leave?@"Покинуть волну?":@"Создать совместную волну";
    NSString *note=pendingExit?@"Вы выйдете из этой волны.":rename?@"Новое название увидят участники совместной волны.":leave?F(@"Вы больше не будете участником «%@». Общие рекомендации станут недоступны.",name):@"Ссылка-приглашение скопируется автоматически. Отправьте её другу: волна появится у вас обоих, когда он примет приглашение.";
    LunavoDialog *d=makeDialog(caption,note,@[@"Отмена",pendingExit?@"Отменить приглашение":rename?@"Сохранить":leave?@"Покинуть":@"Создать"],1,leave?1:-1,0,^(NSInteger i,NSString *value){
      if(i!=1||self->page!=Services||self->serviceBusy||![self serviceCurrent:generation account:account]||
        (action==RoomCreate?self->serviceSection!=ServiceRooms:![serviceRoomID(self->serviceRoom) isEqualToString:rid]))return;
      [self performRoomAction:action name:value];
    });
    if(rename){d.hint=@"Название волны";d.preset=name;d.maxLength=100;}
    [self presentViewController:d animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];return;
  }
  [self performRoomAction:action name:nil];
}
- (void)copyVerifiedInvite:(id)room {
  UIPasteboard *board=[UIApplication sharedApplication].applicationState==0?[UIPasteboard generalPasteboard]:nil;
  BOOL copied=board&&serviceCopyCreatedRoomInvite(room,^(NSString *link){board.string=link;});
  [self notify:copied?@"Ссылка-приглашение скопирована":@"Не удалось скопировать ссылку"];
}
- (void)copyCurrentRoomInvite {
  if(!uid.length||page!=Services||serviceSection!=ServiceRoom||serviceBusy||serviceError.length||
     !([serviceRoomID(serviceRoom) isEqualToString:serviceCreatedInviteID]||serviceOutgoingDraft(serviceRoom,uid,serviceCreatedInviteID)))return;
  [self copyVerifiedInvite:serviceRoom];
}
- (void)copyListedInvite:(UIButton *)b {
  if(!uid.length||page!=Services||serviceSection!=ServiceRooms||b.superview!=body||serviceBusy||serviceError.length||b.tag<0||b.tag>=(NSInteger)serviceRows.count)return;
  id room=get(serviceRows[b.tag],@"pending");if(serviceOutgoingDraft(room,uid,serviceCreatedInviteID))[self copyVerifiedInvite:room];
}
- (void)performRoomAction:(NSInteger)action name:(NSString *)inputName{
  NSString *rid=serviceRoomID(serviceRoom),*path=nil,*bodyText=nil,*method=@"PUT";
  if(action==RoomCreate){rid=nil;path=@"/wave/rooms";method=@"POST";}
  else if(rid){if(servicePendingRoom(serviceRoom)&&(action==RoomRename||action==RoomPlay))return;
    if(action==RoomExit&&!serviceRoomMember(serviceRoom,uid))return;
    path=F(@"/wave/rooms/%@",serviceRoomSegment(rid));
    if(action==RoomEnter)path=[path stringByAppendingString:@"/enter"];
    else if(action==RoomExit)path=[path stringByAppendingString:@"/exit"];
    else if(action==RoomRename){NSString *name=trimText(inputName);if(!dialogValidName(name,100)||![menuID(get(get(serviceRoom,@"owner"),@"uid")) isEqualToString:uid])return;bodyText=serviceJSON(@{@"name":name});}
    else if(action==RoomPlay)method=@"GET";
  }
  if(!path||(action==RoomCreate&&(page!=Services||serviceSection!=ServiceRooms||serviceBusy)))return;
  serviceBusy=1;serviceError=nil;NSInteger generation=++serviceGeneration,account=authEpoch;[self draw];
  [self menuRequest:path method:method body:bodyText completion:^(id result,NSInteger code,NSString *error,BOOL stale){
    if(account!=self->authEpoch)return;
    // Explicit, confirmed exit invalidates playing-room access even if the
    // user navigated back while the server was responding.
    if(action==RoomExit&&!error&&[self->servicePlayingRoom isEqualToString:rid]){
      [self cancelWaveRequest];self->waveID=nil;self->waveSeeds=nil;self->servicePlayingRoom=nil;self->roomWaveHistory=(WaveHistory){0};
      self->queue=self->track?@[self->track]:nil;self->index=self->track?0:-1;[self pausePlayback:@"Вы вышли из комнаты" cancelResume:1];
      if([rid isEqualToString:self->serviceCreatedInviteID])self->serviceCreatedInviteID=nil;[self draw];
    }
    if(![self serviceCurrent:generation account:account])return;
    if(action==RoomCreate&&(self->page!=Services||self->serviceSection!=ServiceRooms)){
      self->serviceBusy=0;return;
    }
    if(error){[self serviceFinish:nil error:error append:0];return;}
    if(action==RoomExit){
      if([rid isEqualToString:self->serviceCreatedInviteID])self->serviceCreatedInviteID=nil;self->serviceBusy=0;self->serviceRoom=nil;self->serviceRows=nil;self->serviceSection=ServiceRooms;[self serviceLoad:0];return;}
    NSString *actual=serviceRoomID(result);
    if(!actual||(rid&&![actual isEqualToString:rid])){
      [self serviceFinish:nil error:action==RoomCreate?@"Не удалось получить ссылку. Проверьте список волн.":@"Комната не подтверждена сервером" append:0];return;
    }
    if(action==RoomCreate)self->serviceCreatedInviteID=actual;
    self->serviceRoom=result;self->serviceSection=ServiceRoom;[self serviceFinish:[NSArray new] error:nil append:0];
    if(action==RoomCreate){[self copyCurrentRoomInvite];return;}
    if(action==RoomPlay&&self->page==Services&&self->serviceSection==ServiceRoom){NSArray *seeds=servicePlayableRoomSeeds(result,rid,self->uid);
      if(!seeds){[self serviceFinish:nil error:@"Комната ещё не активна или доступ не подтверждён" append:0];return;}
      [self serviceStartSeeds:seeds room:rid];}
  }];
}
- (void)serviceSelect:(UIButton *)b {
  if(page!=Services||b.superview!=body||(serviceBusy&&serviceSection!=ServiceHistory)||b.tag<0||b.tag>=(NSInteger)serviceRows.count)return;
  id row=serviceRows[b.tag],model=get(row,@"model");NSString *rid=serviceRoomID(get(row,@"room")?:get(row,@"pending"));
  if(rid){[self serviceOpenRoomID:rid];return;}
  if(serviceSection==ServiceDislikedArtists){[self serviceArtistDislike:model];return;}
  if(serviceSection==ServiceArtists||serviceSection==ServiceAlbums||serviceSection==ServiceSimilarArtists){[self openMusicDetails:model artist:serviceSection!=ServiceAlbums focus:nil];return;}
  if(serviceSection==ServiceHistory||serviceSection==ServiceRecommendations||serviceSection==ServiceSimilarTracks){
    NSMutableArray *models=[NSMutableArray new];NSInteger chosen=-1;for(NSUInteger i=0;i<serviceRows.count;i++){id t=get(serviceRows[i],@"model");if(!t)continue;if(i==(NSUInteger)b.tag)chosen=models.count;[models addObject:t];}
    if(chosen>=0){[self cancelWaveRequest];waveID=nil;waveSeeds=nil;servicePlayingRoom=nil;queue=models;[self start:chosen];}
  }
}
- (void)serviceFavoriteEntity {
  id item=detailEntity;BOOL artist=detailArtist;NSString *key=menuTrackID(item);if(!uid.length||!key||self.presentedViewController||(artist&&artistDislikeBusy))return;
  NSInteger account=authEpoch,viewRequest=request;
  LunavoDialog *sheet=makeDialog(@"Избранное",str(get(item,artist?@"name":@"title")),@[@"Отмена",@"Убрать из избранного",@"В избранное"],2,1,0,^(NSInteger i,NSString *value){if(!i)return;BOOL unliked=i==1;
      if(account!=self->authEpoch||viewRequest!=self->request||(artist&&self->artistDislikeBusy))return;
      if(artist)self->artistDislikeBusy=1;
      NSString *kind=artist?@"artist":@"album";
      [self menuRequest:F(@"/users/%@/likes/%@s/%@",self->uid,kind,unliked?@"remove":@"add-multiple") method:@"POST" body:F(@"%@-ids=%@",kind,key) completion:^(id result,NSInteger code,NSString *error,BOOL stale){
        if(account!=self->authEpoch)return;if(artist){self->artistDislikeBusy=0;if(!unliked&&serviceArtistMutationAccepted(result,error))self->artistDislikeModels=serviceArtistModelsAfterMutation(self->artistDislikeModels,item,0);else if(error)self->artistDislikeModels=nil;if(self->page==Services&&self->serviceSection==ServiceDislikedArtists)[self serviceLoad:0];if(self->page==Search&&self->detailArtist)[self draw];}[self notify:error?:([str(result) isEqualToString:@"ok"]?(unliked?@"Убрано из избранного":@"Добавлено в избранное"):@"Изменение не подтверждено")];}];
  });[self presentViewController:sheet animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
- (double)serviceEntry:(double)y width:(double)w section:(NSInteger)section title:(NSString *)title {
  UIButton *btn=[self button:body rect:R(0,y,w,50) title:title action:@selector(serviceOpen:) fill:LunavoMutedPanel];btn.tag=section;return y+58;
}
- (double)drawMusicServices:(double)w {
  double y=4;[self button:body rect:R(0,y,serviceSection==ServiceHistory?w:w*.55-4,44) title:@"‹ Назад" action:@selector(serviceBack) fill:LunavoPanel];
  if(serviceSection!=ServiceHistory){UIButton *refresh=[self button:body rect:R(w*.55+4,y,w*.45-4,44) title:@"Обновить" action:@selector(serviceRefresh) fill:LunavoSecondaryPanel];refresh.enabled=!serviceBusy;}y+=54;
  if(serviceSection==ServiceRooms){
    UIButton *create=[self button:body rect:R(0,y,w,48) title:@"Создать волну" action:@selector(serviceRoomAction:) fill:LunavoAccent];create.tag=RoomCreate;create.enabled=!serviceBusy;y+=56;
    [self button:body rect:R(0,y,w,44) title:@"Присоединиться" action:@selector(serviceRoomByInput) fill:LunavoPanel].enabled=!serviceBusy;y+=52;
    UILabel *note=label(body,R(0,y,w,58),@"Создайте приглашение и отправьте ссылку другу. Каждый сможет слушать волну в своём темпе.",13,LunavoMutedInk);note.numberOfLines=3;y+=64;
    [self button:body rect:R(0,y,w,44) title:@"Открыть в Яндекс Музыке" action:@selector(serviceOpenWaveInvites) fill:LunavoSecondaryPanel];y+=52;
    for(NSUInteger i=0;i<serviceRows.count;i++){id pending=get(serviceRows[i],@"pending");if(!pending)continue;
      BOOL own=serviceOutgoingDraft(pending,uid,serviceCreatedInviteID);
      label(body,R(0,y,w,28),own?@"Ждём принятия приглашения":@"Приглашение в волну",16,LunavoInk);y+=32;
      UIButton *entry=[self button:body rect:R(0,y,w,44) title:own?@"Скопировать ссылку":@"Открыть приглашение" action:own?@selector(copyListedInvite:):@selector(serviceSelect:) fill:LunavoPanel];entry.tag=i;entry.enabled=!serviceBusy&&!serviceError.length;y+=52;
      if(own&&serviceRoomMember(pending,uid)){UIButton *details=[self button:body rect:R(0,y,w,44) title:@"Управление приглашением" action:@selector(serviceSelect:) fill:LunavoSecondaryPanel];details.tag=i;details.enabled=!serviceBusy&&!serviceError.length;y+=52;}
    }
  }else if(serviceSection==ServiceRoom&&servicePendingRoom(serviceRoom)){
    BOOL own=serviceOutgoingDraft(serviceRoom,uid,serviceCreatedInviteID),member=serviceRoomMember(serviceRoom,uid);
    label(body,R(0,y,w,32),@"Приглашение в волну",20,LunavoInk);y+=38;
    label(body,R(0,y,w,48),own?@"Ждём, когда друг примет приглашение.":@"После принятия появится совместная волна.",15,LunavoMutedInk).numberOfLines=2;y+=52;
    if(!serviceBusy&&!serviceError.length){
      if(own){[self button:body rect:R(0,y,w,44) title:@"Скопировать ссылку" action:@selector(copyCurrentRoomInvite) fill:LunavoPanel];y+=52;}
      if(own&&member){UIButton *leave=[self button:body rect:R(0,y,w,44) title:@"Отменить приглашение" action:@selector(serviceRoomAction:) fill:LunavoSecondaryPanel];leave.tag=RoomExit;y+=52;}
      else if(!own&&!member){UIButton *join=[self button:body rect:R(0,y,w,44) title:@"Принять приглашение" action:@selector(serviceRoomAction:) fill:LunavoAccent];join.tag=RoomEnter;y+=52;}
    }
  }else if(serviceSection==ServiceRoom){
    UILabel *roomTitle=label(body,R(0,y,w,34),serviceRoomName(serviceRoom),22,LunavoInk);roomTitle.adjustsFontSizeToFitWidth=1;roomTitle.minimumScaleFactor=.75;y+=40;
    NSString *rid=serviceRoomID(serviceRoom);
    if(!serviceBusy&&!serviceError.length&&[rid isEqualToString:serviceCreatedInviteID]){
      [self button:body rect:R(0,y,w,44) title:@"Скопировать приглашение" action:@selector(copyCurrentRoomInvite) fill:LunavoPanel];y+=52;
    }
    if(str(get(serviceRoom,@"status")).length){label(body,R(0,y,w,26),serviceRoomStatus(serviceRoom),14,LunavoMutedInk);y+=34;
    NSString *people=serviceRoomPeople(serviceRoom,uid);
    if(people.length){label(body,R(0,y,w,26),@"Участники",14,LunavoMutedInk);y+=30;
      label(body,R(0,y,w,45),people,18,LunavoInk).numberOfLines=2;y+=52;}
    if(!serviceBusy&&!serviceError.length){label(body,R(0,y,w,26),servicePlayableRoomSeeds(serviceRoom,rid,uid)?@"Доступ подтверждён":@"Доступ не подтверждён",14,LunavoMutedInk);y+=32;}
    }
    BOOL verified=!serviceBusy&&!serviceError.length&&str(get(serviceRoom,@"status")).length;BOOL member=serviceRoomMember(serviceRoom,uid);NSArray *titles=!verified?[NSArray new]:member?@[@"Запустить общую волну",@"Выйти из волны"]:@[@"Присоединиться"];
    for(NSUInteger i=0;i<titles.count;i++){NSInteger action=member?(i?RoomExit:RoomPlay):RoomEnter;
      UIButton *a=[self button:body rect:R(0,y,w,46) title:titles[i] action:@selector(serviceRoomAction:) fill:action==RoomPlay||action==RoomEnter?LunavoAccent:LunavoPanel];a.tag=action;a.enabled=!serviceBusy&&(action!=RoomPlay||servicePlayableRoomSeeds(serviceRoom,rid,uid)!=nil);y+=54;}
    if(verified&&[menuID(get(get(serviceRoom,@"owner"),@"uid")) isEqualToString:uid]){
      UIButton *rename=[self button:body rect:R(0,y,w,44) title:@"Переименовать" action:@selector(serviceRoomAction:) fill:LunavoPanel];rename.tag=RoomRename;rename.enabled=!serviceBusy;y+=52;}
  }
  if(serviceError.length){UILabel *note=label(body,R(0,y,w,50),serviceError,14,LunavoMutedInk);note.numberOfLines=3;y+=58;}
  if(serviceBusy&&(serviceSection!=ServiceHistory||(!serviceRows&&!serviceError.length))){label(body,R(0,y,w,42),@"Загрузка…",15,LunavoMutedInk);y+=48;}
  else if(!serviceRows.count&&serviceSection!=ServiceRoom&&!serviceError.length){label(body,R(0,y,w,44),@"Здесь пока пусто",15,LunavoMutedInk);y+=52;}
  for(NSUInteger i=0;i<serviceRows.count&&i<1000;i++){
    id row=serviceRows[i];if(get(row,@"pending"))continue;
    UIButton *item=[self button:body rect:R(0,y,w,60) title:nil action:@selector(serviceSelect:) fill:LunavoPanel];rounded(item,LunavoRowRadius);item.tag=i;item.enabled=(!serviceBusy||serviceSection==ServiceHistory)&&!(serviceSection==ServiceDislikedArtists&&artistDislikeBusy)&&![get(row,@"unavailable") integerValue];
    NSString *name=str(get(row,@"name")),*detail=str(get(row,@"detail"));UILabel *title=label(item,R(12,7,w-24,24),name,16,LunavoInk);title.adjustsFontSizeToFitWidth=1;title.minimumScaleFactor=.82;title.isAccessibilityElement=0;UILabel *subtitle=label(item,R(12,32,w-24,20),detail,13,LunavoMutedInk);subtitle.adjustsFontSizeToFitWidth=1;subtitle.minimumScaleFactor=.85;subtitle.isAccessibilityElement=0;item.accessibilityLabel=F(@"%@ · %@",name,detail);
    y+=68;
  }
  if(serviceNext.length&&!serviceBusy){[self button:body rect:R(0,y,w,44) title:@"Показать ещё" action:@selector(serviceMore) fill:LunavoSecondaryPanel];y+=52;}
  return y;
}
/* Conditional collection sync returns a whole changed likedTracks section.
 * An unchanged response has no values; it never means an empty collection. */
- (NSString *)serviceCollectionKey {return F(@"collectionSync.v1.%@",uid?:@"device");}
- (void)serviceInvalidateCollection {if(uid)[DEF removeObjectForKey:[self serviceCollectionKey]];}
- (NSString *)serviceCollectionRetryKey {return F(@"collectionSync.retry.v1.%@",uid?:@"device");}
- (id)serviceReadCollection {
  id bytes=[DEF objectForKey:[self serviceCollectionKey]];
  if(![bytes isKindOfClass:[NSData class]]||[bytes length]>8*1024*1024)return nil;
  id snapshot=json(bytes);NSArray *refs=arr(get(snapshot,@"refs")),*models=arr(get(snapshot,@"models"));
  if(!menuID(get(snapshot,@"revision"))||[str(get(snapshot,@"revision")) length]>18||!refs||!serviceCollectionIDs(refs)||!models||models.count>ServiceLikesPageLimit)return nil;
  if(models.count!=(refs.count<ServiceLikesPageLimit?refs.count:ServiceLikesPageLimit))return nil;
  for(NSUInteger i=0;i<models.count;i++)if(!serviceLikeIdentity(models[i],refs[i])||!serviceModelForRef(models[i],refs[i]))return nil;
  return snapshot;
}
- (void)serviceLikesPagePresented:(NSUInteger)start {
  if(start!=likesOffset&&page==Likes)body.contentOffset=(CGPoint){0,0};
  likesOffset=start;
}
- (void)servicePublishCollection:(NSArray *)refs models:(NSArray *)models revision:(NSString *)revision start:(NSUInteger)start {
  [self serviceLikesPagePresented:start];
  favoriteIDs=serviceCollectionIDs(refs);favoriteRefs=refs;likesIDsFresh=1;likes=[models mutableCopy];likesViewRows=nil;readingLikes=0;likesLoadNote=nil;
  // The persisted verified snapshot describes only the first page.
  if(start&&revision){[self serviceInvalidateCollection];[DEF setBool:1 forKey:[self serviceCollectionRetryKey]];}
  if(revision&&!start){NSData *bytes=[NSJSONSerialization dataWithJSONObject:@{@"revision":revision,@"refs":refs,@"models":models} options:0 error:0];
    if(bytes.length&&bytes.length<=8*1024*1024)[DEF setObject:bytes forKey:[self serviceCollectionKey]];else [self serviceInvalidateCollection];
    [DEF removeObjectForKey:[self serviceCollectionRetryKey]];}
  [self draw];[self drainLikeActions];
}
// Two serial, bounded passes over a selected 150-reference page. Retry
// only unresolved references, by bare ID, then match the original edition.
- (void)serviceHydrateLikes:(NSArray *)wanted refs:(NSArray *)refs todo:(NSArray *)todo offset:(NSUInteger)offset retry:(BOOL)retry models:(NSMutableDictionary *)models denied:(NSMutableDictionary *)denied revision:(NSString *)revision start:(NSUInteger)start account:(NSInteger)account {
  if(account!=authEpoch||!uid.length)return;
  if(offset>=todo.count){
    if(!retry){
      NSArray *missing=serviceMissingLikes(wanted,models,denied);
      if(missing.count){[self serviceHydrateLikes:wanted refs:refs todo:missing offset:0 retry:1 models:models denied:denied revision:revision start:start account:account];return;}
    }
    NSDictionary *view=serviceLikesView(wanted,models,denied,likes);NSArray *songs=get(view,@"models");
    NSUInteger cached=[get(view,@"cached") integerValue],missing=[get(view,@"missing") integerValue],unavailable=[get(view,@"unavailable") integerValue];
    if(!missing&&!unavailable&&!cached){[self servicePublishCollection:refs models:songs revision:revision start:start];return;}
    // Membership is authoritative even when some details failed. Never
    // resurrect a previously full disk snapshot after an authoritative partial.
    [self serviceInvalidateCollection];[self serviceLikesPagePresented:start];
    favoriteIDs=serviceCollectionIDs(refs);favoriteRefs=refs;likesIDsFresh=1;likes=[songs mutableCopy];likesViewRows=get(view,@"rows");
    NSMutableArray *notes=[NSMutableArray new];if(unavailable)[notes addObject:F(@"Недоступно треков: %lu.",unavailable)];
    if(missing)[notes addObject:F(@"Не удалось загрузить: %lu.",missing)];
    if(cached)[notes addObject:@"Часть данных пока не обновилась."];
    likesLoadNote=[notes componentsJoinedByString:@" "];readingLikes=0;[DEF setBool:1 forKey:[self serviceCollectionRetryKey]];
    [self draw];[self drainLikeActions];return;
  }
  NSUInteger end=offset+(retry?ServiceLikesRetryBatchSize:ServiceLikesBatchSize);if(end>todo.count)end=todo.count;
  NSMutableArray *part=[NSMutableArray new],*ids=[NSMutableArray new];
  for(NSUInteger i=offset;i<end;i++){NSString *ref=todo[i],*wire=retry?[ref componentsSeparatedByString:@":"].firstObject:ref;
    [part addObject:ref];if(![ids containsObject:wire])[ids addObject:wire];}
  [self menuRequest:@"/tracks" method:@"POST" body:F(@"track-ids=%@",esc([ids componentsJoinedByString:@","])) completion:^(id raw,NSInteger status,NSString *failure,BOOL stale){
    if(account!=self->authEpoch)return;
    if(!failure)serviceMergeLikes(part,raw,models,denied);
    [self serviceHydrateLikes:wanted refs:refs todo:todo offset:end retry:retry models:models denied:denied revision:revision start:start account:account];
  }];
}
- (void)serviceBeginLikedRefs:(NSArray *)refs revision:(NSString *)revision start:(NSUInteger)requested account:(NSInteger)account {
  NSUInteger start=serviceLikesPageStart(refs.count,requested);NSArray *wanted=serviceLikesPageRefs(refs,start);
  [self serviceHydrateLikes:wanted refs:refs todo:wanted offset:0 retry:0 models:[NSMutableDictionary new] denied:[NSMutableDictionary new] revision:revision start:start account:account];
}
- (void)pageLikes:(UIButton *)b {
  if(page!=Likes||b.superview!=body||authBusy||readingLikes||writingLike||!uid.length||!likesIDsFresh||b.tag<0)return;
  NSUInteger next=(NSUInteger)b.tag,count=favoriteRefs.count;
  if(next>=count||next%ServiceLikesPageLimit||next==likesOffset)return;
  readingLikes=1;[self draw];
  [self serviceBeginLikedRefs:favoriteRefs revision:nil start:next account:authEpoch];
}
- (double)drawLikesPager:(double)y width:(double)w {
  NSUInteger count=favoriteRefs.count,start=likesOffset;
  if(count<=ServiceLikesPageLimit||start>=count)return y;
  NSUInteger end=start+ServiceLikesPageLimit;if(end>count)end=count;
  label(body,R(52,y,w-104,44),F(@"%lu–%lu из %lu",start+1,end,count),15,LunavoMutedInk).textAlignment=1;
  BOOL enabled=likesIDsFresh&&!readingLikes&&!writingLike&&!authBusy;
  if(start){UIButton *b=[self icon:body rect:R(0,y,44,44) name:@"chevron.left" action:@selector(pageLikes:) fill:LunavoRaisedPanel];b.tag=start-ServiceLikesPageLimit;b.enabled=enabled;b.accessibilityLabel=@"Предыдущая страница";}
  if(end<count){UIButton *b=[self icon:body rect:R(w-44,y,44,44) name:@"chevron.right" action:@selector(pageLikes:) fill:LunavoRaisedPanel];b.tag=end;b.enabled=enabled;b.accessibilityLabel=@"Следующая страница";}
  return y+54;
}
- (void)serviceCollectionFallback:(id)cached {
  if(cached&&!likesIDsFresh){favoriteRefs=get(cached,@"refs");favoriteIDs=serviceCollectionIDs(favoriteRefs);likes=[get(cached,@"models") mutableCopy];likesViewRows=nil;likesOffset=0;}
  readingLikes=0;[self loadLikesLegacy];
}
- (void)loadLikes {
  if(!uid.length||authBusy||readingLikes||writingLike)return;
  id cached=[self serviceReadCollection];NSString *revision=[DEF boolForKey:[self serviceCollectionRetryKey]]?nil:menuID(get(cached,@"revision"));
  readingLikes=1;NSInteger account=authEpoch;
  if(cached&&!likesIDsFresh){favoriteRefs=get(cached,@"refs");favoriteIDs=serviceCollectionIDs(favoriteRefs);likes=[get(cached,@"models") mutableCopy];likesViewRows=nil;likesOffset=0;[self draw];}
  NSDictionary *payload=@{@"likedTracks":revision?@{@"revision":[NSNumber numberWithInteger:revision.integerValue]}:@{@"allValuesRequired":[NSNumber numberWithBool:1]}};
  [self menuRequest:@"/collection/sync" method:@"POST" body:serviceJSON(payload) completion:^(id result,NSInteger code,NSString *error,BOOL stale){
    if(account!=self->authEpoch)return;
    id section=get(get(result,@"values"),@"likedTracks");NSString *rev=menuID(get(get(section,@"info"),@"revision"));
    if(!error&&cached&&serviceCollectionUnchanged(result,revision)){
      if(self->likesOffset)[self serviceBeginLikedRefs:get(cached,@"refs") revision:nil start:self->likesOffset account:account];
      else [self servicePublishCollection:get(cached,@"refs") models:get(cached,@"models") revision:nil start:0];return;
    }
    NSArray *refs=serviceCollectionRefs(section);
    if(error||!rev||rev.length>18||!refs){[self serviceCollectionFallback:cached];return;}
    [self serviceBeginLikedRefs:refs revision:rev start:self->likesOffset account:account];
  }];
}
/* Cover changes are explicit and use only a file the user chooses. Re-encoding
 * a bounded decoded image strips EXIF and other embedded personal metadata. */
- (void)serviceRefreshPlaylistCover {
  [serviceCoverArtTask cancel];servicePlaylistCover=nil;serviceCoverArtTask=nil;
  NSString *url=artURL(activePlaylist,@"400x400");
  if(!coverProviderURL([NSURL URLWithString:url]))return;
  NSInteger account=authEpoch,selection=playlistRequest;
  serviceCoverArtTask=fetch(url,nil,nil,^(NSData *data){
    if(account!=self->authEpoch||selection!=self->playlistRequest)return;
    self->serviceCoverArtTask=nil;CGImageRef image=boundedCoverDecode(data);
    if(image){self->servicePlaylistCover=[UIImage imageWithCGImage:image];CGImageRelease(image);if(self->page==PlaylistSongs)[self draw];}
  });
}
- (BOOL)serviceOwnPlaylist:(id)list {return [self menuCanEditOwnPlaylist:list];}
- (void)serviceCoverApply:(id)result playlist:(id)list error:(NSString *)error account:(NSInteger)account {
  if(account!=authEpoch)return;serviceCoverBusy=0;
  NSDictionary *updated=menuOwnedPlaylist(result,uid);
  if(error||!updated||![menuID(get(updated,@"kind")) isEqualToString:menuID(get(list,@"kind"))]){[self notify:error?:@"Сервер не подтвердил обложку"];if(page==PlaylistSongs)[self draw];return;}
  if([menuPlaylistOwner(activePlaylist) isEqualToString:menuPlaylistOwner(list)]&&[menuID(get(activePlaylist,@"kind")) isEqualToString:menuID(get(list,@"kind"))]){
    activePlaylist=updated;[self serviceRefreshPlaylistCover];if(page==PlaylistSongs)[self draw];
  }
  [self notify:@"Обложка обновлена"];
}
- (void)serviceCoverUpload:(NSData *)image playlist:(id)list {
  if(serviceCoverBusy||![self serviceOwnPlaylist:list]||!image.length||image.length>CoverMaxBytes)return;
  NSString *owner=menuPlaylistOwner(list),*kind=menuID(get(list,@"kind"));NSInteger account=authEpoch;serviceCoverBusy=1;[self draw];
  [self menuEnqueuePlaylist:^(void (^finish)(void)){
    if(account!=self->authEpoch||!LUNAVO_NETWORK_ENABLED||[self->menuDeletedPlaylistKinds containsObject:kind]){[self serviceCoverApply:nil playlist:list error:@"Плейлист недоступен" account:account];finish();return;}
    NSString *boundary=F(@"Lunavo%u%u%u%u",arc4random_uniform(0xffffffff),arc4random_uniform(0xffffffff),arc4random_uniform(0xffffffff),arc4random_uniform(0xffffffff));
    NSMutableData *multipart=[NSMutableData new];
    [multipart appendData:[F(@"--%@\r\nContent-Disposition: form-data; name=\"image\"; filename=\"cover.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n",boundary) dataUsingEncoding:4]];
    [multipart appendData:image];[multipart appendData:[F(@"\r\n--%@--\r\n",boundary) dataUsingEncoding:4]];
    NSURL *url=[NSURL URLWithString:F(@"https://api.music.yandex.net/users/%@/playlists/%@/cover/upload",owner,kind)];
    NSMutableURLRequest *req=[NSMutableURLRequest requestWithURL:url];req.timeoutInterval=60;req.HTTPMethod=@"POST";req.HTTPBody=multipart;
    [req setValue:YM_CLIENT forHTTPHeaderField:@"X-Yandex-Music-Client"];[req setValue:@"ru" forHTTPHeaderField:@"Accept-Language"];
    [req setValue:F(@"OAuth %@",self->token) forHTTPHeaderField:@"Authorization"];[req setValue:F(@"multipart/form-data; boundary=%@",boundary) forHTTPHeaderField:@"Content-Type"];
    NSURLSessionDataTask *task=[[NSURLSession sharedSession] dataTaskWithRequest:req completionHandler:^(NSData *data,NSURLResponse *r,NSError *issue){
      NSInteger status=[r isKindOfClass:[NSHTTPURLResponse class]]?[(NSHTTPURLResponse *)r statusCode]:0;
      [[NSOperationQueue mainQueue] addOperationWithBlock:^{id envelope=json(data);NSString *error=issue||status<200||status>=300||get(envelope,@"error")?@"Не удалось загрузить обложку":nil;
        [self serviceCoverApply:get(envelope,@"result") playlist:list error:error account:account];finish();}];
    }];[task resume];
  } cancelled:^{[self serviceCoverApply:nil playlist:list error:@"Аккаунт изменился" account:account];}];
}
- (void)serviceChooseCover {
  if(serviceCoverBusy||![self serviceOwnPlaylist:activePlaylist]||self.presentedViewController)return;
  serviceCoverPlaylist=activePlaylist;serviceCoverAccount=authEpoch;serviceCoverSelection=playlistRequest;
  UIDocumentPickerViewController *picker=[[UIDocumentPickerViewController alloc] initWithDocumentTypes:@[@"public.png",@"public.jpeg"] inMode:UIDocumentPickerModeImport];
  picker.delegate=self;serviceCoverPicker=picker;[self presentViewController:picker animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller {
  if(controller==serviceCoverPicker){serviceCoverPicker=nil;serviceCoverPlaylist=nil;}
}
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray *)urls {
  if(controller!=serviceCoverPicker)return;serviceCoverPicker=nil;
  id list=serviceCoverPlaylist;serviceCoverPlaylist=nil;
  if(serviceCoverAccount!=authEpoch||serviceCoverSelection!=playlistRequest||![self serviceOwnPlaylist:list]||urls.count!=1)return;
  NSURL *url=urls.firstObject;NSDictionary *attrs=[[NSFileManager defaultManager] attributesOfItemAtPath:url.path error:0];
  unsigned long long bytes=[get(attrs,NSFileSize) unsignedLongLongValue];
  if(![url.scheme isEqualToString:@"file"]||!bytes||bytes>CoverMaxBytes){[self notify:@"Выберите PNG или JPEG размером до 8 МБ"];return;}
  NSData *data=[NSData dataWithContentsOfURL:url];const unsigned char *p=data.bytes;
  BOOL png=data.length>=8&&p[0]==137&&p[1]==80&&p[2]==78&&p[3]==71&&p[4]==13&&p[5]==10&&p[6]==26&&p[7]==10;
  BOOL jpeg=data.length>=3&&p[0]==255&&p[1]==216&&p[2]==255;
  CGImageRef decoded=(png||jpeg)?boundedCoverDecodeTo(data,1200):0;
  if(!decoded){[self notify:@"Не удалось прочитать изображение"];return;}
  NSData *encoded=UIImageJPEGRepresentation([UIImage imageWithCGImage:decoded],.9);CGImageRelease(decoded);
  if(!encoded.length||encoded.length>CoverMaxBytes){[self notify:@"Изображение слишком большое"];return;}
  NSInteger account=authEpoch,selection=playlistRequest;
  LunavoDialog *alert=makeDialog(@"Загрузить обложку?",@"Выбранное изображение будет отправлено в Яндекс Музыку без EXIF-метаданных.",@[@"Отмена",@"Загрузить"],1,-1,0,^(NSInteger i,NSString *value){if(i==1&&account==self->authEpoch&&selection==self->playlistRequest)[self serviceCoverUpload:encoded playlist:list];});
  if(self.presentedViewController==controller)[controller dismissViewControllerAnimated:!UIAccessibilityIsReduceMotionEnabled() completion:^{[self presentViewController:alert animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];}];
  else [self presentViewController:alert animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
- (void)serviceClearCover {
  id list=activePlaylist;if(serviceCoverBusy||![self serviceOwnPlaylist:list]||self.presentedViewController)return;
  NSInteger account=authEpoch,selection=playlistRequest;NSString *kind=menuID(get(list,@"kind")),*owner=menuPlaylistOwner(list);
  LunavoDialog *alert=makeDialog(@"Убрать обложку?",@"Плейлист и его треки останутся на месте.",@[@"Отмена",@"Убрать"],1,1,0,^(NSInteger i,NSString *value){if(i!=1)return;
    if(account!=self->authEpoch||selection!=self->playlistRequest||self->serviceCoverBusy)return;self->serviceCoverBusy=1;[self draw];
    [self menuEnqueuePlaylist:^(void (^finish)(void)){
      if([self->menuDeletedPlaylistKinds containsObject:kind]){[self serviceCoverApply:nil playlist:list error:@"Плейлист удалён" account:account];finish();return;}
      [self menuRequest:F(@"/users/%@/playlists/%@/cover/clear",owner,kind) method:@"POST" body:nil completion:^(id result,NSInteger code,NSString *error,BOOL stale){[self serviceCoverApply:result playlist:list error:error account:account];finish();}];
    } cancelled:^{[self serviceCoverApply:nil playlist:list error:@"Аккаунт изменился" account:account];}];
  });[self presentViewController:alert animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
