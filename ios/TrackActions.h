/* Player's account-scoped metadata actions. Include inside @implementation Player.
 * No playback or authorization policy is changed here. */
- (NSURLSessionDataTask *)menuRequest:(NSString *)path method:(NSString *)method body:(NSString *)payload
           completion:(void (^)(id result, NSInteger responseCode, NSString *error, BOOL revisionError))done {
  if(!LUNAVO_NETWORK_ENABLED||!token.length||!menuID(uid)){done(nil,0,@"Войдите в аккаунт",0);return nil;}
  NSInteger generation=authEpoch;
  NSURL *url=[NSURL URLWithString:[@"https://api.music.yandex.net" stringByAppendingString:path]];
  if(!url){done(nil,0,@"Некорректный запрос",0);return nil;}
  NSMutableURLRequest *req=[NSMutableURLRequest requestWithURL:url];
  req.timeoutInterval=15;req.HTTPMethod=method;
  BOOL historyGET=[method isEqualToString:@"GET"]&&[path hasPrefix:@"/music-history?"],historyItems=[path isEqualToString:@"/music-history/items"],playReport=[path hasPrefix:@"/plays?clientNow="];
  BOOL roomRoute=serviceRoomRoute(path),collectionRoute=serviceCollectionRoute(path);
  BOOL roomRead=[method isEqualToString:@"GET"]&&(roomRoute||collectionRoute);
  BOOL artistDislikesGET=[method isEqualToString:@"GET"]&&([path hasSuffix:@"/dislikes/artists"]||[path componentsSeparatedByString:@"/likes/artists/page?"].count>1);
  if(historyGET||artistDislikesGET||roomRead){req.cachePolicy=NSURLRequestReloadIgnoringLocalCacheData;[req setValue:@"no-cache" forHTTPHeaderField:@"Cache-Control"];}
  [req setValue:YM_CLIENT forHTTPHeaderField:@"X-Yandex-Music-Client"];
  [req setValue:@"ru" forHTTPHeaderField:@"Accept-Language"];
  [req setValue:F(@"OAuth %@",token) forHTTPHeaderField:@"Authorization"];
  if(playReport)listeningScopeAccountRequest(req,uid);
  if(payload){req.HTTPBody=[payload dataUsingEncoding:4];
    [req setValue:[payload hasPrefix:@"{"]?@"application/json":@"application/x-www-form-urlencoded" forHTTPHeaderField:@"Content-Type"];}
  // Personal preference mutations must not be replayed via redirects either.
  BOOL personalMutation=[method isEqualToString:@"POST"]&&([path componentsSeparatedByString:@"/likes/"].count>1||[path componentsSeparatedByString:@"/dislikes/"].count>1);
  // Account listening history must not be persisted in NSURLCache. A no-cache
  // request alone bypasses reads but permits storage of the response.
  BOOL privateRead=historyGET||historyItems||[path isEqualToString:@"/tracks"];
  // Room membership must be fresh. No cached responses or redirect/replay
  // of create, join, rename and exit; apply the same guard to collection sync.
  BOOL roomCreate=[method isEqualToString:@"POST"]&&[path isEqualToString:@"/wave/rooms"];
  BOOL guarded=playReport||personalMutation||privateRead||roomRoute||collectionRoute||artistDislikesGET;
  NSURLSession *transport=guarded?listeningReportSession():[NSURLSession sharedSession];
  NSURLSessionDataTask *task=[transport dataTaskWithRequest:req
     completionHandler:^(NSData *data, NSURLResponse *response, NSError *issue) {
    if(guarded)[transport finishTasksAndInvalidate];
    NSInteger responseCode=[response isKindOfClass:[NSHTTPURLResponse class]]?[(NSHTTPURLResponse *)response statusCode]:0;
    [[NSOperationQueue mainQueue] addOperationWithBlock:^{
      if(generation!=self->authEpoch||!self->uid){done(nil,0,@"Аккаунт изменился",0);return;}
      id envelope=json(data);if(playReport&&data.length&&!envelope)envelope=[NSJSONSerialization JSONObjectWithData:data options:4 error:0];
      id serverError=get(envelope,@"error");if([serverError isKindOfClass:[NSNull class]])serverError=nil;
      if(guarded)serverError=historyExplicitError(envelope);
      NSString *description=F(@"%@ %@ %@ %@",str(serverError),str(get(serverError,@"name")),str(get(serverError,@"code")),str(get(serverError,@"message")));
      BOOL stale=[description.lowercaseString componentsSeparatedByString:@"revision"].count>1;
      NSString *error=nil;
      if(issue||responseCode==0)error=@"Нет связи с Яндексом. Повторите попытку";
      else if(responseCode<200||responseCode>=300||serverError)error=F(@"Запрос не выполнен (HTTP %ld)",(long)responseCode);
      if(roomCreate&&error){
        NSString *name=str(get(serverError,@"name"));
        error=[name isEqualToString:@"ROOM_LIMIT_EXCEEDED"]?@"Достигнут лимит совместных волн.":@"Яндекс не подтвердил создание волны. Проверьте список волн.";
      }
      id result=get(envelope,@"result");
      if(!error&&(historyGET||historyItems)){result=serviceHistoryEnvelope(envelope,historyItems);if(!result)error=@"Некорректный ответ истории";}
      if(!error&&playReport&&!envelope&&(responseCode!=204||data.length))error=@"Ответ об отправке не подтверждён";
      if(!error&&[path isEqualToString:@"/tracks"]&&!result&&arr(envelope))result=envelope;
      done(error?nil:result,responseCode,error,stale);
    }];
  }];
  [task resume];return task;
}
- (void)resetTrackMenuData {
  menuPins=nil;menuDisliked=nil;
  menuPinsFresh=menuPinsLoading=menuPinWriting=menuDislikesLoading=0;
  ++menuPinRevision;
  NSArray *cancelled=[menuPlaylistJobs copy];
  menuPlaylistJobs=[NSMutableArray new];menuDeletedPlaylistKinds=[NSMutableArray new];menuPlaylistBusy=0;
  for(NSUInteger i=0;i<cancelled.count;i++){
    void (^cancel)(void)=cancelled[i][1];cancel();
  }
}
- (NSString *)menuPinCacheKey { return F(@"trackWavePins.v1.%@",uid); }
- (NSArray *)trackWavePins { return menuPins?:[NSArray new]; }
- (BOOL)trackWavePinned:(id)item { return menuPinByID(menuPins,menuTrackID(item))!=nil; }
- (void)menuPublishPins:(NSArray *)records {
  menuPins=records;++menuPinRevision;
  if(uid)[DEF setObject:records forKey:[self menuPinCacheKey]];
  if(page==Home)[self draw];
}
/* Hydrate pins saved on other devices with metadata only. A newer pin operation
 * invalidates this snapshot, so a delayed response cannot resurrect a removed pin. */
- (void)menuHydratePins {
  NSMutableArray *ids=[NSMutableArray new];
  for(NSUInteger i=0;i<menuPins.count&&ids.count<150;i++){
    id p=menuPins[i];if([str(get(p,@"title")) isEqualToString:@"Волна по треку"])[ids addObject:sid(p)];
  }
  if(!ids.count)return;
  NSInteger revision=menuPinRevision,generation=authEpoch;
  [self menuRequest:@"/tracks" method:@"POST" body:F(@"track-ids=%@",esc([ids componentsJoinedByString:@","]))
     completion:^(id result, NSInteger responseCode, NSString *error, BOOL stale) {
    if(generation!=self->authEpoch||revision!=self->menuPinRevision||error||!arr(result))return;
    NSMutableArray *records=[NSMutableArray new];NSArray *details=arr(result);
    for(NSUInteger i=0;i<self->menuPins.count;i++){
      id p=self->menuPins[i];NSString *tid=sid(p);
      id row=menuPinByID(details,tid);
      [records addObject:row?menuPinRow(tid,row):p];
    }
    [self menuPublishPins:records];
  }];
}
- (void)menuLoadPins:(void (^)(NSString *error))completion {
  if(menuPinsLoading){if(completion)completion(@"Закреплённое ещё загружается. Повторите попытку");return;}
  menuPinsLoading=1;NSInteger generation=authEpoch;
  [self menuRequest:@"/pins" method:@"GET" body:nil completion:^(id result, NSInteger responseCode, NSString *error, BOOL stale){
    if(generation!=self->authEpoch){if(completion)completion(@"Аккаунт изменился");return;}
    self->menuPinsLoading=0;
    NSArray *records=error?nil:menuParsePins(result,self->menuPins);
    if(records){self->menuPinsFresh=1;[self menuPublishPins:records];[self menuHydratePins];}
    if(completion)completion(records?nil:(error?:@"Не удалось загрузить закреплённые волны"));
  }];
}
- (void)setTrackWavePin:(id)item pinned:(BOOL)pin {
  NSString *tid=menuTrackID(item),*seed=menuPinSeed(item);
  if(!uid||!tid||get(item,@"local")){[self notify:@"Нет доступной волны для этого трека"];return;}
  if(menuPinWriting){[self notify:@"Подождите изменения закреплённой волны"];return;}
  if(!menuPinsFresh){
    NSInteger generation=authEpoch;
    [self menuLoadPins:^(NSString *error){if(generation!=self->authEpoch)return;if(error)[self notify:error];else [self setTrackWavePin:item pinned:pin];}];return;
  }
  if(!menuDesiredMutation([self trackWavePinned:item],pin)){[self notify:pin?@"Волна уже закреплена":@"Волна уже откреплена"];return;}
  menuPinWriting=1;
  NSInteger generation=authEpoch;
  [self menuRequest:@"/pin/wave" method:pin?@"PUT":@"DELETE"
                 body:F(@"{\"seeds\":\"%@\"}",seed)
           completion:^(id result, NSInteger responseCode, NSString *error, BOOL stale){
    if(generation!=self->authEpoch)return;
    self->menuPinWriting=0;
    if(error){self->menuPinsFresh=0;[self notify:error];return;}
    NSMutableArray *records=[NSMutableArray new];
    if(pin)[records addObject:menuPinRow(tid,item)];
    for(NSUInteger i=0;i<self->menuPins.count;i++)
      if(![sid(self->menuPins[i]) isEqualToString:tid])[records addObject:self->menuPins[i]];
    [self menuPublishPins:records];[self notify:pin?@"Волна закреплена":@"Волна откреплена"];
  }];
}
- (BOOL)trackDisliked:(id)item {
  NSString *tid=menuTrackID(item);return tid&&[menuDisliked containsObject:tid];
}
- (void)menuLoadDislikes {
  if(menuDislikesLoading||!uid)return;
  menuDislikesLoading=1;NSInteger generation=authEpoch;
  [self menuRequest:F(@"/users/%@/dislikes/tracks?if_modified_since_revision=0",uid)
     method:@"GET" body:nil completion:^(id result, NSInteger responseCode, NSString *error, BOOL stale){
    if(generation!=self->authEpoch)return;
    self->menuDislikesLoading=0;
    NSArray *raw=arr(get(get(result,@"library"),@"tracks"));
    if(!error&&raw&&raw.count<=100000){
      NSMutableArray *ids=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
      for(NSUInteger i=0;i<raw.count;i++){
        NSString *tid=menuTrackID(raw[i]);
        if(tid&&![seen containsObject:tid]){[ids addObject:tid];[seen addObject:tid];}
      }
      self->menuDisliked=ids;
      if(self->page==Now||self->page==Lyrics)[self draw];
    }else{
      BOOL hadAction=0;
      for(NSUInteger i=self->likeActions.count;i>0;i--)
        if(get(self->likeActions[i-1],@"menuDislikeItem")){[self->likeActions removeObjectAtIndex:i-1];hadAction=1;}
      if(hadAction)[self notify:error?:@"Не удалось загрузить отметки «Не рекомендовать»"];
    }
    [self drainLikeActions];
  }];
}
- (void)loadTrackMenuData {
  if(!uid)return;
  NSArray *cached=[DEF arrayForKey:[self menuPinCacheKey]];
  NSMutableArray *safe=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<cached.count&&i<10000;i++){
    NSString *tid=menuTrackID(cached[i]);
    if(tid&&![seen containsObject:tid]){[safe addObject:menuPinRow(tid,cached[i])];[seen addObject:tid];}
  }
  menuPins=safe;
  [self menuLoadPins:nil];[self menuLoadDislikes];
}
- (void)dislikeTrack:(id)item {
  if(!uid||!menuTrackID(item)||get(item,@"local")){[self notify:@"Нет доступного действия для этого трека"];return;}
  [likeActions addObject:@{@"menuDislikeItem":item,@"menuDislikeEpoch":[NSNumber numberWithInteger:epoch],@"menuDislikeDesired":[NSNumber numberWithBool:![self trackDisliked:item]]}];
  if(!favoriteIDs&&!readingLikes)[self loadLikes];
  [self drainLikeActions];
}
/* Likes and dislikes share one FIFO, including feedback from menus. Both
 * library states change only after confirmation and never across authEpoch. */
- (void)drainLikeActions {
  if(!uid||readingLikes||menuDislikesLoading||writingLike||!likeActions.count)return;
  id action=likeActions.firstObject,dislikeItem=get(action,@"menuDislikeItem");
  BOOL dislike=dislikeItem!=nil;
  if(dislike&&!menuDisliked){[self menuLoadDislikes];return;}
  [likeActions removeObjectAtIndex:0];
  id item=dislike?dislikeItem:action;
  NSString *tid=menuTrackID(item),*fullID=menuFullID(item);
  if(!tid||!fullID){[self drainLikeActions];return;}
  BOOL desired=[get(action,@"menuDislikeDesired") integerValue];
  if(dislike&&!menuDesiredMutation([self trackDisliked:item],desired)){[self draw];[self drainLikeActions];return;}
  BOOL remove=dislike?!desired:[favoriteIDs containsObject:tid];
  // The UI may show a currently available edition of an older liked track.
  // Remove the actual known liked references, never the substituted album.
  if(remove&&!dislike){NSArray *refs=serviceLikedRefsForTrack(favoriteRefs,tid);fullID=refs.count?[refs componentsJoinedByString:@","]:tid;}
  NSInteger generation=authEpoch,submittedEpoch=[get(action,@"menuDislikeEpoch") integerValue];
  writingLike=1;
  [self menuRequest:F(@"/users/%@/%@/tracks/%@",uid,dislike?@"dislikes":@"likes",remove?@"remove":@"add-multiple")
        method:@"POST" body:F(@"track-ids=%@",esc(fullID))
    completion:^(id result, NSInteger responseCode, NSString *error, BOOL stale){
    if(generation!=self->authEpoch)return;
    self->writingLike=0;
    if(serviceTrackMutationAccepted(result,error)){
      [self serviceInvalidateCollection];
      if(dislike||self->menuDisliked){
        NSMutableArray *list=[self->menuDisliked mutableCopy]?:[NSMutableArray new];
        if(dislike||!remove)[list removeObject:tid];
        if(dislike&&!remove)[list addObject:tid];
        self->menuDisliked=list;
      }
      if(!dislike||!remove){
        BOOL refreshRows=self->likesViewRows!=nil||self->likesOffset>0||self->favoriteRefs.count>=ServiceLikesPageLimit;
        for(NSUInteger i=self->likes.count;i>0;i--)
          if([sid(self->likes[i-1]) isEqualToString:tid])[self->likes removeObjectAtIndex:i-1];
        NSMutableArray *known=[self->favoriteIDs mutableCopy]?:[NSMutableArray new];
        [known removeObject:tid];
        if(!dislike&&!remove){if(!self->likesOffset){[self->likes insertObject:item atIndex:0];if(self->likes.count>ServiceLikesPageLimit)[self->likes removeObjectAtIndex:self->likes.count-1];}[known insertObject:tid atIndex:0];}
        self->favoriteIDs=known;
        // A mixed list's indices belong to the previous snapshot.
        self->likesViewRows=nil;if(refreshRows)self->likesLoadNote=nil;
        NSMutableArray *refs=[self->favoriteRefs mutableCopy]?:[NSMutableArray new];NSArray *removed=serviceLikedRefsForTrack(refs,tid);
        for(NSUInteger i=0;i<removed.count;i++)[refs removeObject:removed[i]];
        if(!dislike&&!remove)[refs insertObject:fullID atIndex:0];self->favoriteRefs=refs;
        if(refreshRows||self->favoriteRefs.count>ServiceLikesPageLimit)[self loadLikes];
      }
      if(dislike){
        [self notify:remove?@"Отметка «Не рекомендовать» снята":@"Трек больше не рекомендуется"];
        if(!remove&&submittedEpoch==self->epoch&&[sid(self->track) isEqualToString:tid])[self next];
      }
      [self draw];
    }else{
      [self notify:dislike?@"Не удалось подтвердить отметку «Не рекомендовать»":@"Не удалось подтвердить отметку «Нравится»"];
      [self serviceInvalidateCollection];self->likesIDsFresh=0;[self loadLikes];[self menuLoadDislikes];
    }
    [self drainLikeActions];
  }];
}
/* Every playlist read/write shares one per-account FIFO. A read that started
 * before deletion completes before the delete; later reads cannot resurrect it. */
- (void)menuPlaylistDrain {
  if(menuPlaylistBusy||!menuPlaylistJobs.count||!uid)return;
  NSArray *job=menuPlaylistJobs.firstObject;[menuPlaylistJobs removeObjectAtIndex:0];
  void (^work)(void (^)(void))=job[0];
  NSInteger generation=authEpoch;menuPlaylistBusy=1;
  work(^{
    if(generation!=self->authEpoch)return;
    self->menuPlaylistBusy=0;[self menuPlaylistDrain];
  });
}
- (void)menuEnqueuePlaylist:(void (^)(void (^)(void)))work cancelled:(void (^)(void))cancel {
  if(!uid){cancel();return;}
  if(!menuPlaylistJobs)menuPlaylistJobs=[NSMutableArray new];
  [menuPlaylistJobs addObject:@[[work copy],[cancel copy]]];[self menuPlaylistDrain];
}
- (void)menuLoadOwnPlaylists:(void (^)(NSArray *, NSString *error))done {
  if(!menuID(uid)){done(nil,@"Войдите в аккаунт");return;}
  NSString *owner=[uid copy];
  [self menuEnqueuePlaylist:^(void (^finish)(void)){
    [self menuRequest:F(@"/users/%@/playlists/list",owner) method:@"GET" body:nil
           completion:^(id result, NSInteger responseCode, NSString *error, BOOL stale) {
      NSArray *records=error?nil:menuVisiblePlaylists(result,owner,self->menuDeletedPlaylistKinds);
      done(records,records?nil:(error?:@"Не удалось загрузить список плейлистов"));finish();
    }];
  } cancelled:^{done(nil,@"Аккаунт изменился");}];
}
- (BOOL)menuCanEditOwnPlaylist:(id)playlist {
  return uid&&[menuPlaylistOwner(playlist) isEqualToString:uid]&&menuOwnedPlaylist(playlist,uid)!=nil;
}
- (void)menuFetchPlaylistTrackDetails:(NSArray *)wanted offset:(NSUInteger)offset collected:(NSMutableDictionary *)collected
                  completion:(void (^)(NSString *error))done {
  if(offset>=wanted.count){done(nil);return;}
  NSMutableArray *chunk=[NSMutableArray new];
  NSUInteger cursor=offset;
  while(cursor<wanted.count&&chunk.count<200)[chunk addObject:wanted[cursor++]];
  [self menuRequest:@"/tracks" method:@"POST" body:F(@"track-ids=%@",esc([chunk componentsJoinedByString:@","]))
    completion:^(id result, NSInteger code, NSString *error, BOOL stale){
      NSArray *details=arr(result);
      if(error||!details){done(error?:@"Не удалось загрузить треки плейлиста");return;}
      for(NSUInteger i=0;i<details.count;i++){
        id item=menuPlaylistEmbeddedTrack(details[i]);NSString *tid=menuTrackID(item);
        if(tid)collected[tid]=item;
      }
      [self menuFetchPlaylistTrackDetails:wanted offset:cursor collected:collected completion:done];
    }];
}
- (void)menuLoadPlaylistTracks:(id)playlist completion:(void (^)(NSArray *tracks, NSString *error))done {
  if(![self menuCanEditOwnPlaylist:playlist]){done(nil,@"Недоступный плейлист");return;}
  NSString *owner=menuPlaylistOwner(playlist),*kind=menuID(get(playlist,@"kind"));
  [self menuEnqueuePlaylist:^(void (^finish)(void)){
    if([self->menuDeletedPlaylistKinds containsObject:kind]){done(nil,@"Плейлист уже удалён");finish();return;}
    [self menuRequest:F(@"/users/%@/playlists/%@",owner,kind) method:@"GET" body:nil
       completion:^(id result, NSInteger code, NSString *error, BOOL stale) {
      id p=arr(result)?arr(result).firstObject:result;
      NSArray *shorts=!error&&menuPlaylistMatches(p,owner,kind)?menuPlaylistShorts(p):nil;
      if(!shorts){done(nil,error?:@"Не удалось загрузить плейлист");finish();return;}
      NSMutableDictionary *details=[NSMutableDictionary new];
      [self menuFetchPlaylistTrackDetails:menuMissingPlaylistTrackIDs(shorts) offset:0 collected:details completion:^(NSString *failure){
        if(failure){done(nil,failure);finish();return;}
        NSArray *merged=menuMergePlaylistTracks(shorts,details);
        NSMutableArray *filtered=[NSMutableArray new],*chunk=[NSMutableArray new];
        for(NSUInteger i=0;i<merged.count;i++){
          [chunk addObject:merged[i]];
          if(chunk.count==200){[filtered addObjectsFromArray:[self tracks:chunk]];[chunk removeAllObjects];}
        }
        if(chunk.count)[filtered addObjectsFromArray:[self tracks:chunk]];
        done(filtered,nil);finish();
      }];
    }];
  } cancelled:^{done(nil,@"Аккаунт изменился");}];
}
- (void)menuInsertTrack:(id)item owner:(NSString *)owner kind:(NSString *)kind retried:(BOOL)retried
                 completion:(void (^)(NSString *error))done {
  NSString *path=F(@"/users/%@/playlists/%@",owner,kind);
  [self menuRequest:path method:@"GET" body:nil completion:^(id result, NSInteger responseCode, NSString *error, BOOL stale){
    if(error){done(error);return;}
    id playlist=arr(result)?arr(result).firstObject:result;
    if(!menuPlaylistMatches(playlist,owner,kind)){done(@"Недоступный плейлист");return;}
    NSString *revision=menuID(get(playlist,@"revision"));
    NSString *form=revision?menuTrackInsertForm(kind,revision,item):nil;
    if(!form){done(@"Не удалось получить ревизию плейлиста");return;}
    [self menuRequest:F(@"%@/change",path) method:@"POST" body:form
           completion:^(id changed, NSInteger code, NSString *failure, BOOL revisionError){
      if(failure&&menuRetryRevision(code,revisionError,retried))
        [self menuInsertTrack:item owner:owner kind:kind retried:1 completion:done];
      else done(failure);
    }];
  }];
}
- (void)menuAddTrack:(id)item toPlaylist:(id)playlist completion:(void (^)(NSString *error))done {
  if(![self menuCanEditOwnPlaylist:playlist]||!menuTrackID(item)||get(item,@"local")){
    done(@"Можно изменять только собственные плейлисты");return;}
  NSString *owner=menuPlaylistOwner(playlist),*kind=menuID(get(playlist,@"kind"));
  [self menuEnqueuePlaylist:^(void (^finish)(void)){
    if([self->menuDeletedPlaylistKinds containsObject:kind]){done(@"Плейлист уже удалён");finish();return;}
    [self menuInsertTrack:item owner:owner kind:kind retried:0 completion:^(NSString *error){
      if(!error)[self notify:F(@"Добавлено в «%@»",str(get(playlist,@"title")))];
      done(error);finish();
    }];
  } cancelled:^{done(@"Аккаунт изменился");}];
}
- (void)menuCreatePlaylist:(NSString *)title track:(id)item completion:(void (^)(NSString *error))done {
  NSString *name=[title stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
  if(!uid||!dialogValidName(name,100)||(item&&(!menuTrackID(item)||get(item,@"local")))){done(@"Введите корректное название плейлиста");return;}
  NSString *owner=[uid copy];
  [self menuEnqueuePlaylist:^(void (^finish)(void)){
    [self menuRequest:F(@"/users/%@/playlists/create",owner) method:@"POST" body:F(@"title=%@&visibility=public",esc(name))
          completion:^(id result, NSInteger responseCode, NSString *error, BOOL stale){
      if(error){done(error);finish();return;}
      id p=menuOwnedPlaylist(result,owner);NSString *kind=menuID(get(p,@"kind"));
      if(!kind){done(@"Плейлист создан, но не удалось получить его идентификатор");finish();return;}
      [self->menuDeletedPlaylistKinds removeObject:kind];
      if(!item){[self notify:F(@"Плейлист «%@» создан",name)];done(nil);finish();return;}
      [self menuInsertTrack:item owner:owner kind:kind retried:0 completion:^(NSString *failure){
        if(!failure)[self notify:F(@"Плейлист «%@» создан, трек добавлен",name)];
        done(failure?F(@"Плейлист создан, но трек не добавлен: %@",failure):nil);finish();
      }];
    }];
  } cancelled:^{done(@"Аккаунт изменился");}];
}
- (void)menuDeleteOwnPlaylist:(id)playlist completion:(void (^)(NSString *error))done {
  if(![self menuCanEditOwnPlaylist:playlist]){done(@"Нельзя удалить чужой плейлист");return;}
  NSString *owner=menuPlaylistOwner(playlist),*kind=menuID(get(playlist,@"kind"));
  [self menuEnqueuePlaylist:^(void (^finish)(void)){
    // Multiple taps queued during the request do not send a second delete.
    if([self->menuDeletedPlaylistKinds containsObject:kind]){done(nil);finish();return;}
    [self menuRequest:F(@"/users/%@/playlists/%@/delete",owner,kind) method:@"POST" body:nil
        completion:^(id result, NSInteger code, NSString *error, BOOL stale){
      if(!error){
        if(!self->menuDeletedPlaylistKinds)self->menuDeletedPlaylistKinds=[NSMutableArray new];
        [self->menuDeletedPlaylistKinds addObject:kind];
        [self notify:F(@"Плейлист «%@» удалён",str(get(playlist,@"title")))];
      }
      done(error);finish();
    }];
  } cancelled:^{done(@"Аккаунт изменился");}];
}
