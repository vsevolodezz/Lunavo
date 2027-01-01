#pragma once
/* Metadata contracts checked against MarshalX/yandex-music-api f54eaa4.
 * Independently implemented; never invent room IDs/seeds or resolve media URLs. */
static NSString *serviceJSON(id object){
  NSData *bytes=[NSJSONSerialization dataWithJSONObject:object options:0 error:0];
  return bytes.length?[[NSString alloc] initWithData:bytes encoding:4]:nil;
}
static NSString *serviceToken(id value){
  if(![value isKindOfClass:[NSString class]])return nil;
  NSString *s=value;if(!s.length||s.length>256||[s isEqualToString:@"."]||[s isEqualToString:@".."])return nil;
  for(NSUInteger i=0;i<s.length;i++){
    unsigned short c=[s characterAtIndex:i];
    if(!((c>='0'&&c<='9')||(c>='a'&&c<='z')||(c>='A'&&c<='Z')||c=='-'||c=='_'||c=='.'||c=='~'))return nil;
  }
  return s;
}
static NSArray *serviceSeeds(id value){
  NSArray *a=arr(value);if(!a.count||a.count>24)return nil;
  for(NSUInteger i=0;i<a.count;i++){
    id raw=a[i];if(![raw isKindOfClass:[NSString class]]||![raw length]||[raw length]>256)return nil;
    for(NSUInteger j=0;j<[raw length];j++){unsigned short c=[raw characterAtIndex:j];if(c<32||c==127)return nil;}
  }
  return a;
}
// IDs returned by Yandex are opaque. Reject whitespace/control and dot
// segments without trimming or normalizing the server's value.
static NSString *serviceOpaqueRoomID(id value){
  if(![value isKindOfClass:[NSString class]])return nil;
  NSString *raw=value;
  if(!raw.length||raw.length>1024||[raw isEqualToString:@"."]||[raw isEqualToString:@".."])return nil;
  NSData *utf8=[raw dataUsingEncoding:4];
  if(!utf8.length||utf8.length>1024)return nil;
  for(NSUInteger i=0;i<raw.length;i++){
    unsigned short c=[raw characterAtIndex:i];
    if(c<=0x20||(c>=0x7f&&c<=0x9f)||c==0xa0||c==0x1680||(c>=0x2000&&c<=0x200a)||
       c==0x2028||c==0x2029||c==0x202f||c==0x205f||c==0x3000||c==0xfeff)return nil;
  }
  return raw;
}
static NSString *serviceRoomID(id room){return serviceOpaqueRoomID(get(room,@"id"));}
static NSString *serviceRoomSegment(NSString *rid){
  // Exact JavaScript encodeURIComponent allow-list. A slash or percent sign
  // in the actual ID remains data within one URL path segment.
  NSCharacterSet *safe=[NSCharacterSet characterSetWithCharactersInString:@"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.!~*'()"];
  return [serviceOpaqueRoomID(rid) stringByAddingPercentEncodingWithAllowedCharacters:safe];
}
// Yandex Music Collection (web v4.1880.2) formats the successful creation
// result's id as /multivibe/:roomId. /myvibe is a different, personal share.
static BOOL serviceCopyCreatedRoomInvite(id createdRoom,void (^writeText)(NSString *)){
  NSString *segment=serviceRoomSegment(get(createdRoom,@"id"));
  if(!segment.length||!writeText)return 0;
  writeText([@"https://music.yandex.ru/multivibe/" stringByAppendingString:segment]);return 1;
}
// ACTIVE is Yandex's durable membership status, not online presence or playback.
static BOOL serviceRoomMember(id room,NSString *uid){
  if(!menuID(uid))return 0;
  id raw=get(room,@"members");NSArray *members=arr(raw);if((raw&&!members&&![raw isKindOfClass:[NSNull class]])||members.count>1000)return 0;BOOL found=0;
  for(NSUInteger i=0;i<members.count;i++)if([menuID(get(members[i],@"uid")) isEqualToString:uid]){
    found=1;if(![str(get(members[i],@"status")) isEqualToString:@"ACTIVE"])return 0;}
  if(found)return 1;
  id owner=get(room,@"owner");
  return [menuID(get(owner,@"uid")) isEqualToString:uid]&&[str(get(owner,@"status")) isEqualToString:@"ACTIVE"];
}
static NSArray *servicePlayableRoomSeeds(id room,NSString *expected,NSString *uid){
  if(!expected.length||![serviceRoomID(room) isEqualToString:expected]||![str(get(room,@"status")) isEqualToString:@"ENABLED"]||!serviceRoomMember(room,uid))return nil;
  return serviceSeeds(get(get(room,@"wave"),@"seeds"));
}
// These metadata operations require current, account-scoped server state.
static BOOL serviceRoomRoute(NSString *path){
  return [path isEqualToString:@"/wave/rooms"]||[path hasPrefix:@"/wave/rooms/"];
}
static BOOL serviceCollectionRoute(NSString *path){
  return [path isEqualToString:@"/collection/sync"]||
    ([path hasPrefix:@"/users/"]&&[path componentsSeparatedByString:@"/likes/tracks?"].count==2);
}
static BOOL servicePendingRoom(id room){return serviceRoomID(room)&&[str(get(room,@"status")) isEqualToString:@"DRAFT"];}
static BOOL serviceOutgoingDraft(id room,NSString *uid,NSString *createdID){
  if(!servicePendingRoom(room)||!menuID(uid))return 0;
  id owner=get(get(room,@"owner"),@"uid");
  return owner?[menuID(owner) isEqualToString:uid]:[serviceRoomID(room) isEqualToString:createdID];
}
static NSString *serviceRoomName(id room){NSString *name=str(get(room,@"name"));return name.length&&![name isEqualToString:serviceRoomID(room)]?name:@"Совместная волна";}
static NSString *serviceRoomPeople(id room,NSString *uid){
  NSMutableArray *names=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  NSArray *members=arr(get(room,@"members"))?:[NSArray new];id owner=get(room,@"owner");
  for(NSUInteger i=0;i<=members.count&&i<1000;i++){
    id member=i<members.count?members[i]:owner;NSString *idValue=menuID(get(member,@"uid"));
    if(!idValue||[seen containsObject:idValue])continue;[seen addObject:idValue];
    if([idValue isEqualToString:uid]||!serviceRoomMember(room,idValue))continue;
    NSString *name=str(get(member,@"name"));if(!name.length||menuID(name)||[name isEqualToString:idValue])continue;
    [names addObject:name];if(names.count>=4)break;
  }
  return [names componentsJoinedByString:@", "];
}
// The list may contain sparse/ID-only room summaries. Selection always
// verifies the actual fresh detail; missing display metadata is not denial.
static NSDictionary *serviceRoomChoice(id room,NSString *uid,NSString *fallbackTitle,NSString *note){
  NSString *people=serviceRoomPeople(room,uid),*title=serviceRoomName(room);
  if([title isEqualToString:@"Совместная волна"]&&fallbackTitle.length)title=fallbackTitle;
  BOOL confirmed=servicePlayableRoomSeeds(room,serviceRoomID(room),uid)!=nil;
  return @{@"room":room,@"title":title,@"name":title,@"detail":note.length?note:confirmed?people:@"Проверить доступ",@"accessVerified":[NSNumber numberWithBool:0]};
}
static NSArray *serviceRoomChoices(id response,NSString *uid){
  NSArray *rooms=arr(response);if(!rooms||rooms.count>10000)return nil;
  NSMutableArray *out=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<rooms.count&&out.count<200;i++){
    id room=rooms[i];NSString *rid=serviceRoomID(room),*state=str(get(room,@"status"));
    if(!rid||[seen containsObject:rid]||(state.length&&![state isEqualToString:@"ENABLED"]))continue;
    [seen addObject:rid];[out addObject:serviceRoomChoice(room,uid,nil,nil)];
  }return out;
}
static NSDictionary *serviceVerifiedRoomChoice(id room,NSString *uid,NSString *title,NSString *note){
  NSMutableDictionary *choice=[serviceRoomChoice(room,uid,title,note) mutableCopy];
  choice[@"accessVerified"]=[NSNumber numberWithBool:servicePlayableRoomSeeds(room,serviceRoomID(room),uid)!=nil];return choice;
}
static BOOL serviceRoomChoiceReady(id choice,NSString *uid){
  id room=get(choice,@"room");return [get(choice,@"accessVerified") integerValue]&&servicePlayableRoomSeeds(room,serviceRoomID(room),uid)!=nil;
}
static NSDictionary *serviceRoomChoiceDetail(id candidate,id detail,NSString *uid){
  id summary=get(candidate,@"room");NSString *rid=serviceRoomID(summary),*title=str(get(candidate,@"title"));
  if(!rid||![serviceRoomID(detail) isEqualToString:rid])return serviceRoomChoice(summary,uid,title,@"Не удалось проверить · повторить");
  NSString *state=str(get(detail,@"status"));
  if(state.length&&![state isEqualToString:@"ENABLED"])return serviceRoomChoice(detail,uid,title,@"Волна недоступна");
  if(!servicePlayableRoomSeeds(detail,rid,uid))return serviceRoomChoice(detail,uid,title,@"Доступ не подтверждён");
  // Confirmed room access is sufficient; another member's display name,
  // presence or current playback is not a requirement for using the wave.
  return serviceVerifiedRoomChoice(detail,uid,title,nil);
}
// Keep provenance on the queue item, not just the current room/session flag.
static BOOL servicePrivateRoomTrack(id item){return [get(item,@"lunavoPrivateRoom") integerValue]!=0;}
static id serviceMarkRoomTrack(id item){if(![item isKindOfClass:[NSDictionary class]])return nil;NSMutableDictionary *copy=[item mutableCopy];copy[@"lunavoPrivateRoom"]=[NSNumber numberWithBool:1];return copy;}
static NSString *serviceRoomStatus(id room){NSString *state=str(get(room,@"status"));return [state isEqualToString:@"ENABLED"]?@"Активна":[state isEqualToString:@"DRAFT"]?@"Ожидает принятия":@"Недоступна";}
static id serviceModelForRef(id model,NSString *ref);
static BOOL serviceLikeIdentity(id model,NSString *ref);
static BOOL serviceLikeExplicitlyUnavailable(id item);
static id historyExplicitError(id envelope){
  id error=get(envelope,@"error");if(error&&![error isKindOfClass:[NSNull class]])return error;
  error=get(get(envelope,@"result"),@"error");return error&&![error isKindOfClass:[NSNull class]]?error:nil;
}
static BOOL historyPresent(id value){return value&&![value isKindOfClass:[NSNull class]];}
// Documented client parsing permits a root payload as well as result. The
// history API also returns direct-tab or top-level track arrays.
static id serviceHistoryEnvelope(id envelope,BOOL items){
  if(historyExplicitError(envelope))return nil;
  id result=get(envelope,@"result");if(!historyPresent(result))result=envelope;
  if(items)return arr(get(result,@"items"))?result:nil;
  id tabs=get(result,@"historyTabs");if(historyPresent(tabs)&&!arr(tabs))return nil;
  return arr(tabs)||arr(get(result,@"historyTracks"))?result:nil;
}
static NSDictionary *serviceHistoryRow(id entry){
  NSString *type=str(get(entry,@"type"));if(type.length&&![type isEqualToString:@"track"])return nil;
  id data=get(entry,@"data"),identity=get(data,@"itemId"),raw=get(data,@"fullModel"),rawID=get(identity,@"trackId"),rawAlbum=get(identity,@"albumId");
  if(historyPresent(identity)&&![identity isKindOfClass:[NSDictionary class]])return nil;
  // A typed full-model ID is usable only if the optional item ID is absent.
  // Preserve a genuine id:album identity, rejecting malformed/conflicting IDs.
  if(!historyPresent(rawID)&&[type isEqualToString:@"track"])rawID=get(raw,@"id");
  NSArray *parts=[str(rawID) componentsSeparatedByString:@":"];NSString *tid=menuID(parts.firstObject),*aid=menuID(rawAlbum),*suffix=parts.count==2?menuID(parts[1]):nil;
  if(!tid||parts.count>2||(parts.count==2&&!suffix)||(historyPresent(rawAlbum)&&!aid)||(suffix&&aid&&![suffix isEqualToString:aid]))return nil;
  aid=aid?:suffix;
  NSString *key=aid?F(@"%@:%@",tid,aid):tid;
  NSMutableDictionary *out=[@{@"key":key,@"trackId":tid} mutableCopy];
  if(aid)out[@"request"]=@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":tid,@"albumId":aid}}};
  id model=serviceModelForRef(raw,key);
  if(serviceLikeIdentity(raw,key)&&serviceLikeExplicitlyUnavailable(raw))out[@"unavailableModel"]=raw;
  else if(model)out[@"model"]=model;
  else {id fallback=serviceModelForRef(raw,tid);if(fallback)out[@"fallbackModel"]=fallback;}
  if([menuTrackID(raw) isEqualToString:tid]&&str(get(raw,@"title")).length)out[@"title"]=str(get(raw,@"title"));
  return out;
}
static id serviceHistoryDisplayModel(id row,NSDictionary *details){
  return get(row,@"unavailableModel")?:get(row,@"model")?:get(details,str(get(row,@"key")))?:get(row,@"fallbackModel")?:get(details,str(get(row,@"trackId")));
}
enum { ServiceHistoryLimit=500 };
static void serviceAppendHistoryRows(NSArray *tracks,NSMutableArray *out,NSUInteger *budget,BOOL *malformed){
  for(NSUInteger i=0;i<tracks.count&&out.count<ServiceHistoryLimit&&*budget;i++,--*budget){
    NSDictionary *row=serviceHistoryRow(tracks[i]);if(row)[out addObject:row];
    else if(![tracks[i] isKindOfClass:[NSDictionary class]]||!str(get(tracks[i],@"type")).length||[str(get(tracks[i],@"type")) isEqualToString:@"track"])*malformed=1;
  }
}
static NSArray *serviceHistoryRows(id result){
  if(!serviceHistoryEnvelope(result,0))return nil;
  NSArray *tabs=arr(get(result,@"historyTabs"));if(tabs.count>1000)return nil;
  NSMutableArray *out=[NSMutableArray new];BOOL malformed=0,tabNodes=0;NSUInteger budget=10000;
  for(NSUInteger i=0;i<tabs.count&&out.count<ServiceHistoryLimit&&budget;i++,--budget){
    if(![tabs[i] isKindOfClass:[NSDictionary class]]){malformed=1;continue;}
    id direct=get(tabs[i],@"tracks");NSArray *tracks=arr(direct);
    if(historyPresent(direct)&&!tracks){malformed=1;continue;}
    // Direct and nested are alternate representations, not additional plays.
    if(tracks.count){tabNodes=1;serviceAppendHistoryRows(tracks,out,&budget,&malformed);if(!budget)break;continue;}
    id rawGroups=get(tabs[i],@"items");NSArray *groups=arr(rawGroups);if(historyPresent(rawGroups)&&!groups){malformed=1;continue;}
    for(NSUInteger j=0;j<groups.count&&out.count<ServiceHistoryLimit&&budget;j++,--budget){
      if(![groups[j] isKindOfClass:[NSDictionary class]]){malformed=1;continue;}
      id rawTracks=get(groups[j],@"tracks");tracks=arr(rawTracks);if(historyPresent(rawTracks)&&!tracks){malformed=1;continue;}
      if(tracks.count){tabNodes=1;serviceAppendHistoryRows(tracks,out,&budget,&malformed);if(!budget)break;}
    }
    if(!budget)break;
  }
  if(!tabNodes&&!malformed&&budget){
    id rawTop=get(result,@"historyTracks");NSArray *top=arr(rawTop);if(historyPresent(rawTop)&&!top)return nil;
    serviceAppendHistoryRows(top,out,&budget,&malformed);
  }
  return (malformed||!budget)&&!out.count?nil:out;
}
static NSUInteger serviceHistoryOccurrenceCount(NSArray *entries,NSString *trackID){
  if(!menuID(trackID))return 0;NSUInteger count=0;
  for(NSUInteger i=0;i<entries.count&&i<ServiceHistoryLimit;i++)if([str(get(entries[i],@"trackId")) isEqualToString:trackID])count++;
  return count;
}
static BOOL serviceCollectionError(id section){id error=get(section,@"error");return error&&![error isKindOfClass:[NSNull class]];}
static BOOL serviceCollectionUnchanged(id result,NSString *revision){
  id section=get(get(result,@"values"),@"likedTracks");NSString *rev=menuID(get(get(section,@"info"),@"revision"));
  return [section isKindOfClass:[NSDictionary class]]&&!serviceCollectionError(section)&&!get(section,@"values")&&rev&&[rev isEqualToString:revision];
}
static NSArray *serviceCollectionRefs(id section){
  if(serviceCollectionError(section))return nil;
  NSArray *liked=arr(get(get(section,@"values"),@"liked"));if(!liked||liked.count>100000)return nil;
  NSMutableArray *out=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<liked.count;i++){
    id albumValue=get(liked[i],@"albumId");if([albumValue isKindOfClass:[NSNull class]])albumValue=nil;
    NSString *tid=menuID(get(liked[i],@"trackId")),*aid=menuID(albumValue);if(!tid||(albumValue&&!aid))return nil;
    NSString *ref=aid?F(@"%@:%@",tid,aid):tid;
    if(![seen containsObject:ref]){[seen addObject:ref];[out addObject:ref];}
  }
  return out;
}
static NSArray *serviceCollectionIDs(NSArray *refs){
  NSMutableArray *out=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  if(refs.count>100000)return nil;
  for(NSUInteger i=0;i<refs.count;i++){
    if(![refs[i] isKindOfClass:[NSString class]])return nil;
    NSArray *parts=[refs[i] componentsSeparatedByString:@":"];NSString *tid=menuID(parts.firstObject);
    if(!tid||parts.count>2||(parts.count==2&&!menuID(parts[1])))return nil;
    if(![seen containsObject:tid]){[seen addObject:tid];[out addObject:tid];}
  }
  return out;
}
/* Keep actual liked references separate from the model used to render a row.
 * Legacy IDs are track-global; retain known exact refs only for still-liked IDs. */
static NSArray *serviceLikedRefsForTrack(NSArray *refs,NSString *tid){
  NSMutableArray *out=[NSMutableArray new];for(NSUInteger i=0;i<refs.count&&i<100000;i++){
    NSString *ref=str(refs[i]);NSArray *parts=[ref componentsSeparatedByString:@":"];
    if([menuID(parts.firstObject) isEqualToString:tid]&&parts.count<=2&&(parts.count==1||menuID(parts[1])))[out addObject:ref];}
  return out;
}
static NSArray *serviceReconcileLikedRefs(NSArray *ids,NSArray *known){
  NSMutableDictionary *byTrack=[NSMutableDictionary new];
  for(NSUInteger i=0;i<known.count&&i<100000;i++){NSString *ref=str(known[i]);NSArray *parts=[ref componentsSeparatedByString:@":"];NSString *tid=menuID(parts.firstObject);
    if(!tid||parts.count>2||(parts.count==2&&!menuID(parts[1])))continue;
    NSMutableArray *group=get(byTrack,tid);if(!group){group=[NSMutableArray new];byTrack[tid]=group;}[group addObject:ref];}
  NSMutableArray *out=[NSMutableArray new];for(NSUInteger i=0;i<ids.count&&i<100000;i++){NSString *tid=menuID(ids[i]);if(!tid)continue;
    NSArray *group=get(byTrack,tid);if(group.count)[out addObjectsFromArray:group];else [out addObject:tid];}return out;
}
static BOOL serviceUnavailableTrack(id model){
  id available=get(model,@"available"),error=get(model,@"error");
  NSString *value=str(available).lowercaseString;
  return [value isEqualToString:@"0"]||[value isEqualToString:@"false"]||str(error).length||([error isKindOfClass:[NSDictionary class]]&&[error allKeys].count);
}
static id serviceModelForRef(id model,NSString *ref){
  NSArray *parts=[ref componentsSeparatedByString:@":"],*returned=[str(get(model,@"id")) componentsSeparatedByString:@":"];NSString *tid=menuID(parts.firstObject);
  NSString *actualSuffix=returned.count==2?menuID(returned[1]):nil;
  if(!tid||parts.count>2||returned.count>2||(returned.count==2&&!actualSuffix)||![menuTrackID(model) isEqualToString:tid]||!str(get(model,@"title")).length||serviceUnavailableTrack(model))return nil;
  if(parts.count==1)return model;
  NSString *aid=menuID(parts[1]);if(!aid)return nil;NSArray *albums=arr(get(model,@"albums"));
  for(NSUInteger i=0;i<albums.count;i++)if([menuID(get(albums[i],@"id")) isEqualToString:aid]){
    NSMutableDictionary *copy=[model mutableCopy];copy[@"albumId"]=aid;
    NSMutableArray *ordered=[NSMutableArray new];[ordered addObject:albums[i]];for(NSUInteger j=0;j<albums.count;j++)if(j!=i)[ordered addObject:albums[j]];copy[@"albums"]=ordered;return copy;
  }
  // An explicit returned edition is evidence only when not contradicted by
  // another explicit album field (the array match above is authoritative).
  NSString *actualAlbum=menuID(get(model,@"albumId"));
  if((actualAlbum&&![actualAlbum isEqualToString:aid])||(actualSuffix&&![actualSuffix isEqualToString:aid]))return nil;
  if(actualAlbum||actualSuffix){NSMutableDictionary *copy=[model mutableCopy];copy[@"albumId"]=aid;return copy;}return nil;
}
// A bare retry may retrieve extra editions: never attach one to a different
// liked reference. Missing album evidence is not evidence that the ID is dead.
static BOOL serviceLikeIdentity(id model,NSString *ref){
  NSArray *want=[ref componentsSeparatedByString:@":"],*got=[str(get(model,@"id")) componentsSeparatedByString:@":"];
  if(!menuID(want.firstObject)||want.count>2||got.count>2||![want.firstObject isEqualToString:menuID(got.firstObject)])return 0;
  NSString *suffix=got.count==2?menuID(got[1]):nil,*album=menuID(get(model,@"albumId"));
  if((got.count==2&&!suffix)||(historyPresent(get(model,@"albumId"))&&!album)||(suffix&&album&&![suffix isEqualToString:album]))return 0;
  if(want.count==1)return 1;
  NSString *aid=menuID(want[1]);if(!aid||(suffix&&![suffix isEqualToString:aid])||(album&&![album isEqualToString:aid]))return 0;
  if(suffix||album)return 1;
  NSArray *albums=arr(get(model,@"albums"));for(NSUInteger i=0;i<albums.count&&i<1000;i++)if([aid isEqualToString:menuID(get(albums[i],@"id"))])return 1;
  return 0;
}
static BOOL serviceLikeExplicitlyUnavailable(id item){
  NSString *flag=str(get(item,@"available")).lowercaseString;
  return [flag isEqualToString:@"false"]||[flag isEqualToString:@"0"];
}
enum { ServiceLikesPageLimit=150, ServiceLikesBatchSize=50, ServiceLikesRetryBatchSize=25 };
// Each page is a window of the authoritative ordered membership, not a
// truncated replacement membership. Clamp after a server-side deletion.
static NSUInteger serviceLikesPageStart(NSUInteger count,NSUInteger requested){
  if(!count)return 0;
  NSUInteger last=(count-1)/ServiceLikesPageLimit*ServiceLikesPageLimit,start=requested/ServiceLikesPageLimit*ServiceLikesPageLimit;
  return start<last?start:last;
}
static NSArray *serviceLikesPageRefs(NSArray *refs,NSUInteger requested){
  NSUInteger start=serviceLikesPageStart(refs.count,requested),end=start+ServiceLikesPageLimit;if(end>refs.count)end=refs.count;
  NSMutableArray *out=[NSMutableArray new];for(NSUInteger i=start;i<end;i++)[out addObject:refs[i]];return out;
}

static void serviceMergeLikes(NSArray *requested,id value,NSMutableDictionary *models,NSMutableDictionary *denied){
  NSArray *raw=arr(value);if(!raw||raw.count>1000||requested.count>ServiceLikesPageLimit)return;
  for(NSUInteger i=0;i<requested.count;i++){NSString *ref=requested[i];id match=nil,unavailable=nil;
    for(NSUInteger j=0;j<raw.count;j++){
      id item=raw[j];if(!serviceLikeIdentity(item,ref))continue;
      if(serviceLikeExplicitlyUnavailable(item)){unavailable=item;continue;}
      if(!match)match=serviceModelForRef(item,ref);
    }
    if(unavailable)denied[ref]=unavailable;
    else if(match&&!get(denied,ref))models[ref]=match;
  }
}
static NSArray *serviceMissingLikes(NSArray *wanted,NSDictionary *models,NSDictionary *denied){
  NSMutableArray *out=[NSMutableArray new];
  for(NSUInteger i=0;i<wanted.count&&i<ServiceLikesPageLimit;i++)if(!get(models,wanted[i])&&!get(denied,wanted[i]))[out addObject:wanted[i]];
  return out;
}
static NSDictionary *serviceLikesView(NSArray *wanted,NSDictionary *models,NSDictionary *denied,NSArray *prior){
  NSMutableArray *songs=[NSMutableArray new],*rows=[NSMutableArray new];NSUInteger missing=0,unavailable=0,cached=0;
  for(NSUInteger i=0;i<wanted.count&&i<ServiceLikesPageLimit;i++){
    id unavailableModel=get(denied,wanted[i]),item=get(models,wanted[i]);
    if(!unavailableModel&&!item){for(NSUInteger j=0;j<prior.count&&j<ServiceLikesPageLimit;j++){
      if(serviceLikeIdentity(prior[j],wanted[i])&&(item=serviceModelForRef(prior[j],wanted[i]))){++cached;break;}
    }}
    if(unavailableModel){++unavailable;
      if([get(unavailableModel,@"title") isKindOfClass:[NSString class]]&&[get(unavailableModel,@"title") length])[rows addObject:@{@"disabled":unavailableModel}];
    }else if(item){[rows addObject:@{@"index":[NSNumber numberWithInteger:songs.count]}];[songs addObject:item];}
    else ++missing;
  }
  return @{@"models":songs,@"rows":rows,@"missing":[NSNumber numberWithInteger:missing],@"cached":[NSNumber numberWithInteger:cached],@"unavailable":[NSNumber numberWithInteger:unavailable]};
}
// Legacy snapshots may also contain an exact album in either supported field.
static NSArray *serviceLegacyRefs(id value,NSArray *known){
  NSArray *rows=arr(value);if(!rows||rows.count>100000)return nil;
  NSMutableArray *refs=[NSMutableArray new],*bareIDs=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<rows.count;i++){
    NSArray *parts=[str(get(rows[i],@"id")) componentsSeparatedByString:@":"];
    NSString *tid=menuID(parts.firstObject),*suffix=parts.count==2?menuID(parts[1]):nil;id album=get(rows[i],@"albumId");NSString *aid=historyPresent(album)?menuID(album):nil;
    if(!tid||parts.count>2||(parts.count==2&&!suffix)||(historyPresent(album)&&!aid)||(suffix&&aid&&![suffix isEqualToString:aid]))return nil;
    NSString *ref=aid||suffix?F(@"%@:%@",tid,aid?:suffix):tid;if([seen containsObject:ref])continue;[seen addObject:ref];[refs addObject:ref];
    if(!aid&&!suffix)[bareIDs addObject:tid];
  }
  if(!known.count||!bareIDs.count)return refs;
  NSMutableDictionary *groups=[NSMutableDictionary new];NSArray *legacy=serviceReconcileLikedRefs(bareIDs,known);
  for(NSUInteger i=0;i<legacy.count;i++){NSString *r=legacy[i],*tid=[r componentsSeparatedByString:@":"].firstObject;
    NSMutableArray *group=get(groups,tid);if(!group){group=[NSMutableArray new];groups[tid]=group;}[group addObject:r];}
  NSMutableSet *emitted=[NSMutableSet new];NSMutableArray *out=[NSMutableArray new];
  for(NSUInteger i=0;i<refs.count;i++){NSArray *group=get(groups,refs[i])?:@[refs[i]];for(NSUInteger j=0;j<group.count;j++)
    if(![emitted containsObject:group[j]]){[emitted addObject:group[j]];[out addObject:group[j]];}}
  return out;
}
static NSDictionary *serviceFavoriteRow(id like,BOOL artist){
  id model=get(like,artist?@"artist":@"album");if(artist&&!model)model=like;NSString *key=menuTrackID(model);
  NSString *name=str(get(model,artist?@"name":@"title"));
  if(!key||!name.length)return nil;
  return @{@"name":name,@"detail":artist?@"Исполнитель":@"Альбом",@"model":model};
}
static NSArray *serviceRetiredHistoryKeys(NSString *account){
  NSString *key=menuID(account);
  return key?@[@"recent.v1.device",F(@"recent.v1.%@",key),F(@"waveHeard.v1.%@",key)]:@[@"recent.v1.device"];
}

static NSArray *servicePlaylistTracks(NSArray *tracks,id playlist){
  NSString *owner=menuPlaylistOwner(playlist),*kind=menuID(get(playlist,@"kind"));if(!owner||!kind)return tracks;
  NSMutableArray *out=[NSMutableArray new];for(NSUInteger i=0;i<tracks.count;i++){
    if(![tracks[i] isKindOfClass:[NSDictionary class]])continue;
    NSMutableDictionary *item=[tracks[i] mutableCopy];item[@"lunavoPlaylistID"]=F(@"%@:%@",owner,kind);[out addObject:item];
  }return out;
}


// MarshalX client: /tracks/{id}/similar, /artists/{id}/similar,
// /users/{uid}/dislikes/artists and add/remove form "artist-ids".
// A precise "ok" is the artist-mutation acknowledgement; HTTP 2xx alone isn't.
static NSString *serviceSimilarPath(id subject,BOOL artist){
  NSString *key=menuTrackID(subject);return key?F(@"/%@/%@/similar",artist?@"artists":@"tracks",key):nil;
}
static NSArray *serviceSimilarItems(id result,id subject,BOOL artist){
  NSString *expected=menuTrackID(subject);
  id anchor=get(result,artist?@"artist":@"track");
  NSString *actual=menuTrackID(anchor);
  NSArray *raw=arr(get(result,artist?@"similarArtists":@"similarTracks"));
  if(!expected||!raw||raw.count>10000||(anchor&&![anchor isKindOfClass:[NSNull class]]&&(!actual||![actual isEqualToString:expected])))return nil;
  NSMutableArray *out=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<raw.count&&out.count<200;i++){
    id item=raw[i];NSString *key=menuTrackID(item);
    if(!key||[key isEqualToString:expected]||[seen containsObject:key]||!str(get(item,artist?@"name":@"title")).length)continue;
    [seen addObject:key];[out addObject:item];
  }
  return out;
}
static NSString *serviceDislikedArtistsPath(NSString *uid,NSInteger desired){
  if(!menuID(uid)||desired< -1||desired>1)return nil;
  NSString *base=F(@"/users/%@/dislikes/artists",uid);
  return desired<0?base:[base stringByAppendingString:desired?@"/add-multiple":@"/remove"];
}
static NSString *serviceDislikedArtistBody(id artist){
  NSString *key=menuTrackID(artist);return key?F(@"artist-ids=%@",key):nil;
}
static BOOL serviceArtistMutationAccepted(id result,NSString *error){
  return !error&&[result isKindOfClass:[NSString class]]&&[result isEqualToString:@"ok"];
}
static NSArray *serviceDislikedArtistModels(id result){
  NSArray *raw=arr(result);if(!raw||raw.count>10000)return nil;
  NSMutableArray *out=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<raw.count;i++){
    id item=raw[i];NSString *key=menuTrackID(item);if(!key)return nil; // malformed is never an empty/negative answer
    if([seen containsObject:key])continue;[seen addObject:key];[out addObject:item];
  }
  return out;
}
static BOOL serviceArtistDisliked(NSArray *models,id artist){
  NSString *key=menuTrackID(artist);if(!key)return 0;
  for(NSUInteger i=0;i<models.count;i++)if([menuTrackID(models[i]) isEqualToString:key])return 1;
  return 0;
}
static NSDictionary *serviceDislikedArtistRow(id model){
  if(!menuTrackID(model))return nil;
  NSString *name=str(get(model,@"name"));return @{@"name":name.length?name:@"Недоступный исполнитель",@"detail":@"Рекомендовать снова",@"model":model};
}
static NSArray *serviceArtistModelsAfterMutation(NSArray *known,id artist,BOOL desired){
  NSString *key=menuTrackID(artist);if(!known||!key)return nil;
  NSMutableArray *out=[NSMutableArray new];
  for(NSUInteger i=0;i<known.count;i++)if(![menuTrackID(known[i]) isEqualToString:key])[out addObject:known[i]];
  if(desired)[out addObject:artist];
  return out;
}
static BOOL serviceTrackMutationAccepted(id result,NSString *error){
  return !error&&[result isKindOfClass:[NSDictionary class]]&&menuID(get(result,@"revision"))!=nil;
}
