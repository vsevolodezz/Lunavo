#import <Foundation/Foundation.h>
#include <assert.h>
#include <stdlib.h>
#include <stdio.h>
#define CHECK(...) do{if(!(__VA_ARGS__)){fprintf(stderr,"Failed line %d\n",__LINE__);return 1;}}while(0)
#define F(...) [NSString stringWithFormat:__VA_ARGS__]
static NSString *str(id x){return [x isKindOfClass:[NSString class]]||[x isKindOfClass:[NSNumber class]]?[x description]:@"";}
static id get(id x,NSString *k){return [x isKindOfClass:[NSDictionary class]]?[(NSDictionary *)x objectForKeyedSubscript:k]:nil;}
static NSArray *arr(id x){return [x isKindOfClass:[NSArray class]]?x:nil;}
#import "TrackActionsPolicy.h"
static NSString *menuID(id raw){NSString *value=str(raw);return menuNumericID(value.UTF8String)?value:nil;}
static NSString *menuTrackID(id item){return menuID([str(get(item,@"id")) componentsSeparatedByString:@":"].firstObject);}
static NSString *menuPlaylistOwner(id item){return menuID(get(item,@"uid"))?:menuID(get(get(item,@"owner"),@"uid"));}
#import "MusicServicesModel.h"
#import "ListeningModel.h"
int main(void){@autoreleasepool{
  CHECK(serviceToken(@"fixture-room_1"));
  CHECK(!serviceToken(@"../escape")&&!serviceToken(@"a?token=x")&&!serviceSeeds(@[]));
  __block int writes=0;__block NSString *copied=@"old clipboard";
  void (^writeInvite)(NSString *)=^(NSString *url){copied=url;++writes;};
  for(id invalid in @[[NSNull null],@{},@{@"roomId":@"not-the-create-id"},@{@"id":@42},@{@"id":@"."},@{@"id":@".."},@{@"id":@" a"},@{@"id":@"a\nb"},@{@"id":@"a\u2003b"},@{@"id":@"\ufeffid"},@{@"id":@"a\177b"}])
    CHECK(!serviceCopyCreatedRoomInvite(invalid,writeInvite));
  CHECK(writes==0&&[copied isEqualToString:@"old clipboard"]);
  NSDictionary *created=@{@"id":@"fixture-1_A.~",@"status":@"DRAFT",@"shareUrl":@"https://other.invalid/not-an-invite"};
  CHECK(!serviceCopyCreatedRoomInvite(created,nil)&&serviceCopyCreatedRoomInvite(created,writeInvite));
  CHECK(writes==1&&[copied isEqualToString:@"https://music.yandex.ru/multivibe/fixture-1_A.~"]);
  NSString *maxID=[@"" stringByPaddingToLength:1024 withString:@"x" startingAtIndex:0];
  CHECK(serviceOpaqueRoomID(maxID)&&!serviceOpaqueRoomID([maxID stringByAppendingString:@"x"]));
  CHECK(serviceOpaqueRoomID([@"" stringByPaddingToLength:512 withString:@"я" startingAtIndex:0]));
  CHECK(!serviceOpaqueRoomID([@"" stringByPaddingToLength:513 withString:@"я" startingAtIndex:0]));
  CHECK(serviceCopyCreatedRoomInvite(@{@"id":@"room:я"},writeInvite)&&[copied hasSuffix:@"/room%3A%D1%8F"]);
  CHECK(serviceCopyCreatedRoomInvite(@{@"id":@"a/?#%.."},writeInvite)&&[copied hasSuffix:@"/a%2F%3F%23%25.."]);
  CHECK(serviceCopyCreatedRoomInvite(@{@"id":@"-_.!~*'()"},writeInvite)&&[copied hasSuffix:@"/-_.!~*'()"]);

  CHECK(serviceRoomRoute(@"/wave/rooms")&&serviceRoomRoute(@"/wave/rooms/id/exit")&&!serviceRoomRoute(@"/wave/rooms-other"));
  CHECK(serviceCollectionRoute(@"/collection/sync")&&serviceCollectionRoute(@"/users/42/likes/tracks?if-modified-since-revision=0")&&!serviceCollectionRoute(@"/search?text=/likes/tracks?"));
  CHECK(serviceSeeds(@[@"fixture:server"])&&!serviceSeeds(@[@"bad\nseed"]));
  NSDictionary *owner=@{@"uid":@"42",@"status":@"ACTIVE"};
  NSDictionary *room=@{@"id":@"fixture-room",@"owner":owner,@"status":@"ENABLED",@"wave":@{@"seeds":@[@"fixture:actual-server-seed"]}};
  CHECK([servicePlayableRoomSeeds(room,@"fixture-room",@"42") isEqualToArray:@[@"fixture:actual-server-seed"]]);
  CHECK(!servicePlayableRoomSeeds(room,@"other-room",@"42")&&!servicePlayableRoomSeeds(room,@"fixture-room",@"41"));
  NSMutableDictionary *inactive=[room mutableCopy];inactive[@"members"]=@[@{@"uid":@42,@"status":@"INACTIVE_SUBSCRIPTION"}];
  CHECK(!servicePlayableRoomSeeds(inactive,@"fixture-room",@"42"));inactive=[room mutableCopy];inactive[@"status"]=@"DRAFT";CHECK(!servicePlayableRoomSeeds(inactive,@"fixture-room",@"42"));
  CHECK(servicePendingRoom(inactive)&&serviceOutgoingDraft(inactive,@"42",nil)&&!serviceOutgoingDraft(inactive,@"43",@"fixture-room"));
  CHECK(serviceOutgoingDraft(created,@"42",get(created,@"id"))&&!serviceOutgoingDraft(created,@"42",nil));
  CHECK(!servicePendingRoom(room)&&!serviceOutgoingDraft(room,@"42",@"fixture-room"));
  CHECK(!serviceRoomChoices(@[inactive],@"42").count&&serviceRoomChoices(@[room],@"42").count==1);
  NSMutableDictionary *withFriend=[room mutableCopy];withFriend[@"name"]=@"fixture-room";withFriend[@"members"]=@[@{@"uid":@42,@"name":@"Self",@"status":@"ACTIVE"},@{@"uid":@43,@"name":@"Anna",@"status":@"ACTIVE"},@{@"uid":@44,@"name":@"Inactive",@"status":@"INACTIVE_EXIT"}];
  NSDictionary *summary=@{@"id":@"fixture-room",@"name":@"Evening wave",@"status":@"ENABLED"};
  NSArray *choices=serviceRoomChoices(@[summary,inactive,summary,@{@"id":@"sparse-2"}],@"42");CHECK(choices.count==2&&[get(choices[0],@"name") isEqualToString:@"Evening wave"]&&!servicePlayableRoomSeeds(summary,@"fixture-room",@"42"));
  CHECK([get(choices[1],@"detail") isEqualToString:@"Проверить доступ"]&&!serviceRoomChoices(@{},@"42"));
  CHECK(!serviceRoomChoiceReady(choices[0],@"42")&&!serviceRoomChoiceReady(choices[1],@"42"));
  id fullSummary=serviceRoomChoices(@[room],@"42").firstObject;CHECK(!serviceRoomChoiceReady(fullSummary,@"42"));
  id hydrated=serviceRoomChoiceDetail(choices[0],withFriend,@"42");CHECK([get(hydrated,@"name") isEqualToString:@"Evening wave"]&&[get(hydrated,@"detail") isEqualToString:@"Anna"]&&servicePlayableRoomSeeds(get(hydrated,@"room"),@"fixture-room",@"42"));
  CHECK(serviceRoomChoiceReady(hydrated,@"42"));
  CHECK(!serviceRoomChoiceReady(serviceRoomChoiceDetail(fullSummary,nil,@"42"),@"42"));
  id failed=serviceRoomChoiceDetail(choices[0],nil,@"42");CHECK([get(failed,@"name") isEqualToString:@"Evening wave"]&&[get(failed,@"detail") isEqualToString:@"Не удалось проверить · повторить"]&&!servicePlayableRoomSeeds(get(failed,@"room"),@"fixture-room",@"42"));
  id noName=serviceRoomChoiceDetail(choices[0],room,@"42");CHECK([get(noName,@"name") isEqualToString:@"Evening wave"]&&![str(get(noName,@"detail")) length]&&servicePlayableRoomSeeds(get(noName,@"room"),@"fixture-room",@"42"));
  CHECK(serviceRoomChoiceReady(noName,@"42")&&!serviceRoomChoiceReady(noName,@"41"));
  // ACTIVE is membership: no live partner or printable partner name is
  // required. Preserve current-account/seed/ENABLED requirements unchanged.
  NSMutableDictionary *solo=[room mutableCopy];solo[@"members"]=@[owner,@{@"uid":@43,@"status":@"INACTIVE_EXIT",@"name":@"Left"}];
  id soloChoice=serviceRoomChoiceDetail(choices[0],solo,@"42");
  CHECK(serviceRoomChoiceReady(soloChoice,@"42")&&![str(get(soloChoice,@"detail")) length]);
  solo[@"members"]=@[owner,@{@"uid":@43,@"status":@"ACTIVE"}];
  id unnamed=serviceRoomChoiceDetail(choices[0],solo,@"42");
  CHECK(serviceRoomChoiceReady(unnamed,@"42")&&![str(get(unnamed,@"detail")) length]);
  CHECK(serviceRoomMember(solo,@"43")&&servicePlayableRoomSeeds(solo,@"fixture-room",@"42"));
  solo[@"members"]=@[owner,@{@"uid":@43,@"status":@"ACTIVE",@"name":@"Anna",@"online":@NO,@"isPlaying":@NO}];
  id offline=serviceRoomChoiceDetail(choices[0],solo,@"42");
  CHECK(serviceRoomChoiceReady(offline,@"42")&&[str(get(offline,@"detail")) isEqualToString:@"Anna"]);
  solo[@"wave"]=@{@"seeds":@[]};CHECK(!serviceRoomChoiceReady(serviceRoomChoiceDetail(choices[0],solo,@"42"),@"42"));
  CHECK([get(serviceRoomChoiceDetail(choices[0],inactive,@"42"),@"detail") isEqualToString:@"Волна недоступна"]&&!serviceRoomChoiceReady(serviceRoomChoiceDetail(choices[0],inactive,@"42"),@"42"));
  withFriend[@"members"]=@[@{@"uid":@42,@"status":@"ACTIVE"},@{@"uid":@42,@"status":@"INACTIVE_EXIT"},@{@"uid":@43,@"name":@"Anna",@"status":@"ACTIVE"}];
  CHECK(!serviceRoomMember(@{@"owner":owner,@"members":@"invalid"},@"42"));
  CHECK(!serviceRoomMember(withFriend,@"42")&&!servicePlayableRoomSeeds(withFriend,@"fixture-room",@"42")&&[get(serviceRoomChoiceDetail(choices[0],withFriend,@"41"),@"detail") isEqualToString:@"Доступ не подтверждён"]);
  NSDictionary *track=@{@"id":@"9",@"title":@"Synthetic recording",@"albums":@[@{@"id":@"2"},@{@"id":@"1"}]};
  id privateTrack=serviceMarkRoomTrack(track);CHECK(servicePrivateRoomTrack(privateTrack)&&!servicePrivateRoomTrack(track)&&[get(privateTrack,@"id") isEqual:get(track,@"id")]);
  NSArray *retainedQueue=@[privateTrack];CHECK(servicePrivateRoomTrack(retainedQueue[0])&&!servicePrivateRoomTrack(@{@"id":@"9",@"title":@"Fresh ordinary selection"}));
  id matching=serviceModelForRef(track,@"9:1");CHECK([get(matching,@"albumId") isEqualToString:@"1"]&&[get(arr(get(matching,@"albums")).firstObject,@"id") isEqualToString:@"1"]);
  CHECK(!serviceModelForRef(track,@"9:3")&&!serviceModelForRef(track,@"10:1"));
  id history=@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"9",@"albumId":@"1"},@"fullModel":track}};
  id bareHistory=@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"10",@"albumId":[NSNull null]}}};
  id sparseHistory=@{@"data":@{@"itemId":@{@"trackId":@"11"}}};
  id historyBody=@{@"historyTabs":@[@{@"items":@[@{@"tracks":@[history,bareHistory,history,sparseHistory]}]}]};
  NSArray *entries=serviceHistoryRows(historyBody);CHECK(entries.count==4&&[get(entries[0],@"key") isEqualToString:@"9:1"]&&get(entries[0],@"model")&&[get(entries[1],@"key") isEqualToString:@"10"]&&!get(entries[1],@"request")&&[get(entries[3],@"trackId") isEqualToString:@"11"]);
  CHECK(serviceHistoryOccurrenceCount(entries,@"9")==2&&serviceHistoryOccurrenceCount(entries,@"10")==1&&serviceHistoryOccurrenceCount(entries,@"999")==0);
  CHECK(serviceHistoryEnvelope(historyBody,NO)==historyBody&&serviceHistoryEnvelope(@{@"result":historyBody},NO)==historyBody&&serviceHistoryEnvelope(@{@"items":@[history]},YES));
  CHECK(!serviceHistoryEnvelope(@{@"result":@{@"historyTabs":@[],@"error":@"failed"}},NO)&&!serviceHistoryEnvelope(@{@"historyTabs":@{}},NO)&&historyExplicitError(@{@"result":@{@"error":@"failed"}}));
  CHECK(!serviceHistoryRows(@{@"historyTabs":@[@{@"items":@[@{@"tracks":@[@{@"type":@"track",@"data":@{}}]}]}]}));
  id fullOnly=serviceHistoryRow(@{@"type":@"track",@"data":@{@"fullModel":track}});CHECK([get(fullOnly,@"key") isEqualToString:@"9"]&&get(fullOnly,@"model"));
  CHECK(!serviceHistoryRow(@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"bad"},@"fullModel":track}}));
  CHECK(!serviceHistoryRow(@{@"type":@"track",@"data":@{@"itemId":@"malformed",@"fullModel":track}}));
  id edition=@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"9",@"albumId":@"3"},@"fullModel":track}};
  id alternate=serviceHistoryRow(edition);CHECK([get(alternate,@"key") isEqualToString:@"9:3"]&&!get(alternate,@"model")&&get(alternate,@"fallbackModel")&&!get(get(alternate,@"fallbackModel"),@"albumId"));
  id deniedHistory=@{@"id":@"9:3",@"albumId":@"3",@"title":@"Unavailable edition",@"available":@NO};
  id deniedRow=serviceHistoryRow(@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"9",@"albumId":@"3"},@"fullModel":deniedHistory}});
  CHECK(get(deniedRow,@"unavailableModel")==deniedHistory&&!get(deniedRow,@"model")&&serviceHistoryDisplayModel(deniedRow,@{@"9":track})==deniedHistory);
  CHECK(serviceHistoryDisplayModel(alternate,@{@"9:3":deniedHistory})==deniedHistory);
  CHECK(!serviceHistoryDisplayModel(sparseHistory,@{}));
  id composite=@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"9:1"},@"fullModel":track}};
  id compositeRow=serviceHistoryRow(composite);CHECK([get(compositeRow,@"key") isEqualToString:@"9:1"]&&[get(compositeRow,@"trackId") isEqualToString:@"9"]&&get(compositeRow,@"model")&&[get(get(get(get(compositeRow,@"request"),@"data"),@"itemId"),@"albumId") isEqualToString:@"1"]);
  CHECK([get(serviceHistoryRow(@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"9:1",@"albumId":@"1"}}}),@"key") isEqualToString:@"9:1"]);
  CHECK(!serviceHistoryRow(@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"9:1",@"albumId":@"2"}}})&&!serviceHistoryRow(@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"9:bad"}}})&&!serviceHistoryRow(@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"9",@"albumId":@"bad"}}}));
  id direct=@{@"historyTabs":@[@{@"tracks":@[composite,bareHistory,composite],@"items":@[@{@"tracks":@[composite]}]},@{@"tracks":@[],@"items":@[@{@"tracks":@[sparseHistory]}]}],@"historyTracks":@[composite]};
  NSArray *directRows=serviceHistoryRows(direct);CHECK(directRows.count==4&&serviceHistoryOccurrenceCount(directRows,@"9")==2&&[get(directRows[1],@"key") isEqualToString:@"10"]&&[get(directRows[3],@"key") isEqualToString:@"11"]);
  id top=@{@"historyTracks":@[history,bareHistory,history]};CHECK(serviceHistoryEnvelope(top,NO)==top&&serviceHistoryOccurrenceCount(serviceHistoryRows(top),@"9")==2&&serviceHistoryRows(@{@"historyTabs":@[],@"historyTracks":@[history]}).count==1);
  CHECK(serviceHistoryRows(@{@"historyTabs":@[@{@"items":@[]}],@"historyTracks":@[history]}).count==1&&!serviceHistoryRows(@{@"historyTabs":@[@{@"tracks":@"invalid"}],@"historyTracks":@[history]})&&!serviceHistoryRows(@{@"historyTracks":@{}}));
  NSMutableArray *longHistory=[NSMutableArray new];for(NSUInteger i=0;i<520;i++)[longHistory addObject:history];
  NSArray *boundedHistory=serviceHistoryRows(@{@"historyTracks":longHistory});
  CHECK(boundedHistory.count==ServiceHistoryLimit&&serviceHistoryOccurrenceCount(boundedHistory,@"9")==ServiceHistoryLimit);
  NSMutableArray *malformedRows=[NSMutableArray new];for(NSUInteger i=0;i<10001;i++)[malformedRows addObject:[NSNull null]];CHECK(!serviceHistoryRows(@{@"historyTracks":malformedRows}));
  id sec=@{@"info":@{@"revision":@7},@"values":@{@"liked":@[@{@"trackId":@"9",@"albumId":@"1"},@{@"trackId":@"9",@"albumId":@"2"}],@"disliked":@[]}};
  NSArray *refs=serviceCollectionRefs(sec);CHECK([refs isEqualToArray:@[@"9:1",@"9:2"]]&&[serviceCollectionIDs(refs) isEqualToArray:@[@"9"]]);
  CHECK(!serviceCollectionUnchanged(@{},@"7")&&!serviceCollectionUnchanged(@{@"values":@{@"likedTracks":@{}}},@"7"));
  CHECK(serviceCollectionUnchanged(@{@"values":@{@"likedTracks":@{@"info":@{@"revision":@7}}}},@"7"));CHECK(!serviceCollectionRefs(@{@"error":@{@"code":@"FAIL"}}));
  CHECK(serviceCollectionRefs(@{@"values":@{@"liked":@[]}}).count==0);
  NSMutableArray *pageRefs=[NSMutableArray new];for(NSUInteger i=1;i<=301;i++)[pageRefs addObject:F(@"%lu",i)];
  NSArray *page1=serviceLikesPageRefs(pageRefs,0),*page2=serviceLikesPageRefs(pageRefs,150),*page3=serviceLikesPageRefs(pageRefs,300);
  CHECK(page1.count==150&&[page1.firstObject isEqualToString:@"1"]&&page2.count==150&&[page2.firstObject isEqualToString:@"151"]&&page3.count==1&&[page3.firstObject isEqualToString:@"301"]&&pageRefs.count==301);
  CHECK(serviceLikesPageStart(301,399)==300&&serviceLikesPageStart(300,300)==150&&serviceLikesPageStart(150,300)==0&&serviceLikesPageStart(0,300)==0);

  CHECK(!serviceLegacyRefs(@[@{@"id":@"invalid"}],nil)&&!serviceLegacyRefs(@[@{@"id":@"9:bad"}],nil));
  CHECK(!serviceLegacyRefs(@[@{@"id":@"9:2",@"albumId":@"1"}],nil));
  CHECK([serviceLegacyRefs(@[@{@"id":@"9:1"},@{@"id":@"9:2"},@{@"id":@"10"}],@[@"9:3",@"10:4"]) isEqualToArray:@[@"9:1",@"9:2",@"10:4"]]);
  CHECK(serviceLegacyRefs(@[],nil).count==0);
  NSDictionary *prior=@{@"id":@"10",@"title":@"Cached",@"albums":@[@{@"id":@"4"}]};
  NSDictionary *unavailable=@{@"id":@"10",@"available":@NO,@"availableForPremiumUsers":@YES,@"title":@"Unavailable",@"albumId":@"4"};
  NSMutableDictionary *found=[NSMutableDictionary new],*denied=[NSMutableDictionary new];
  NSArray *want=@[@"9:1",@"10:4",@"9:2",@"11:7",@"12:3",@"13"],*first=@[[NSNull null],unavailable,track,@{@"id":@"12:2",@"albumId":@"3",@"title":@"Conflicting"},@{@"id":@"11",@"albumId":@"1",@"available":@NO},@{@"id":@"13",@"error":@"timeout"}];
  serviceMergeLikes(want,first,found,denied);
  NSArray *missing=serviceMissingLikes(want,found,denied);
  CHECK([missing isEqualToArray:@[@"11:7",@"12:3",@"13"]]);
  serviceMergeLikes(missing,@[@{@"id":@"11",@"title":@"Recovered",@"albums":@[@{@"id":@"7"}]},@{@"id":@"12",@"title":@"Wrong edition",@"albumId":@"2"},@{@"id":@"14",@"title":@"Not liked"}],found,denied);
  id view=serviceLikesView(want,found,denied,@[prior]);NSArray *available=get(view,@"models"),*visualRows=get(view,@"rows");
  CHECK(available.count==3&&visualRows.count==4&&[get(view,@"missing") integerValue]==2&&[get(view,@"unavailable") integerValue]==1&&! [get(view,@"cached") integerValue]);
  CHECK([get(available[0],@"albumId") isEqualToString:@"1"]&&[get(available[1],@"albumId") isEqualToString:@"2"]&&[get(available[2],@"title") isEqualToString:@"Recovered"]);
  CHECK(get(visualRows[1],@"disabled")==unavailable&&[get(visualRows[2],@"index") integerValue]==1);
  view=serviceLikesView(@[@"10:4",@"10:5"],@{},@{},@[prior]);
  CHECK([get(view,@"models") count]==1&&[get(view,@"cached") integerValue]==1&&[get(view,@"missing") integerValue]==1);
  // Real-world-sized omission: 143/150 first pass; a single replay needs only seven refs.
  NSMutableArray *large=[NSMutableArray new],*bulk=[NSMutableArray new],*recovered=[NSMutableArray new];
  for(NSUInteger i=1;i<=150;i++){NSString *key=F(@"%lu",i);[large addObject:key];
    [(i<=143?bulk:recovered) addObject:@{@"id":key,@"title":F(@"Track %@",key)}];}
  found=[NSMutableDictionary new];denied=[NSMutableDictionary new];serviceMergeLikes(large,bulk,found,denied);
  missing=serviceMissingLikes(large,found,denied);CHECK(missing.count==7&&[missing.firstObject isEqualToString:@"144"]);
  serviceMergeLikes(missing,recovered,found,denied);view=serviceLikesView(large,found,denied,@[]);CHECK([get(view,@"models") count]==150&&![get(view,@"unavailable") integerValue]&&![get(view,@"missing") integerValue]);
  id explicitID=@{@"id":@"9:1",@"title":@"Actual edition"};CHECK(serviceModelForRef(explicitID,@"9:1")&&!serviceModelForRef(explicitID,@"9:2")&&!serviceModelForRef(explicitID,@"9:1:2"));
  CHECK(!serviceModelForRef(@{@"id":@"9:1",@"albumId":@"2",@"title":@"Conflicting edition"},@"9:1"));
  NSArray *nullable=serviceCollectionRefs(@{@"values":@{@"liked":@[@{@"trackId":@"9",@"albumId":[NSNull null]}]}});CHECK([nullable isEqualToArray:@[@"9"]]);
  NSArray *reconciled=serviceReconcileLikedRefs(@[@"9",@"11"],@[@"9:1",@"9:2",@"10:4"]);CHECK([reconciled isEqualToArray:@[@"9:1",@"9:2",@"11"]]&&[serviceLikedRefsForTrack(reconciled,@"9") isEqualToArray:@[@"9:1",@"9:2"]]&&!serviceLikedRefsForTrack(reconciled,@"10").count);
  CHECK(serviceFavoriteRow(@{@"id":@"8",@"name":@"Synthetic artist"},YES));
  CHECK([serviceRetiredHistoryKeys(nil) isEqualToArray:@[@"recent.v1.device"]]);
  CHECK([serviceRetiredHistoryKeys(@"42") isEqualToArray:@[@"recent.v1.device",@"recent.v1.42",@"waveHeard.v1.42"]]);
  CHECK([serviceRetiredHistoryKeys(@"../other") isEqualToArray:@[@"recent.v1.device"]]);
  CHECK([serviceRoomStatus(room) isEqualToString:@"Активна"]&&serviceJSON(@{@"fixture":@YES}).length);
  NSArray *playlist=servicePlaylistTracks(@[track],@{@"uid":@42,@"kind":@7});CHECK([get(playlist[0],@"lunavoPlaylistID") isEqualToString:@"42:7"]&&!get(track,@"lunavoPlaylistID"));
  CHECK(serviceReportID(@"fixture:session=1")&&!serviceReportID(@"unsafe\nvalue"));
  NSMutableURLRequest *report=[NSMutableURLRequest requestWithURL:[NSURL URLWithString:@"https://api.music.yandex.net/plays?clientNow=2026-01-01T00%3A00%3A00Z"]];report.HTTPMethod=@"POST";
  listeningScopeAccountRequest(report,@"123456");CHECK([[report valueForHTTPHeaderField:@"X-Yandex-Music-Multi-Auth-User-Id"] isEqualToString:@"123456"]);
  for(NSString *url in @[@"https://api.music.yandex.net/music-history?fullModelsCount=0",@"https://untrusted.invalid/plays?clientNow=now",@"https://api.music.yandex.net:8443/plays?clientNow=now",@"https://api.music.yandex.net/other/plays?clientNow=now"]){
    NSMutableURLRequest *request=[NSMutableURLRequest requestWithURL:[NSURL URLWithString:url]];request.HTTPMethod=@"POST";listeningScopeAccountRequest(request,@"123456");CHECK(![request valueForHTTPHeaderField:@"X-Yandex-Music-Multi-Auth-User-Id"]);
  }
  NSMutableURLRequest *invalidReport=[NSMutableURLRequest requestWithURL:report.URL];invalidReport.HTTPMethod=@"POST";listeningScopeAccountRequest(invalidReport,@"bad\nuid");CHECK(![invalidReport valueForHTTPHeaderField:@"X-Yandex-Music-Multi-Auth-User-Id"]);
  invalidReport.HTTPMethod=@"GET";listeningScopeAccountRequest(invalidReport,@"123456");CHECK(![invalidReport valueForHTTPHeaderField:@"X-Yandex-Music-Multi-Auth-User-Id"]);
  NSURLSession *guardedSession=listeningReportSession();CHECK([guardedSession.delegate isKindOfClass:[ListeningReportRedirectGuard class]]);
  NSURLSessionDataTask *guardedTask=[guardedSession dataTaskWithRequest:report];CHECK(guardedTask&&guardedTask.state==NSURLSessionTaskStateSuspended); // Never resumed.
  for(NSNumber *code in @[@301,@302,@303,@307,@308])for(NSString *url in @[@"https://api.music.yandex.net/plays?clientNow=retry",@"https://untrusted.invalid/collect"]){
    NSMutableURLRequest *redirect=[report mutableCopy];redirect.URL=[NSURL URLWithString:url];
    NSHTTPURLResponse *response=[[NSHTTPURLResponse alloc] initWithURL:report.URL statusCode:code.integerValue HTTPVersion:@"HTTP/1.1" headerFields:@{@"Location":url}];
    __block BOOL called=NO;__block NSURLRequest *forwarded=redirect;
    [(ListeningReportRedirectGuard *)guardedSession.delegate URLSession:guardedSession task:guardedTask willPerformHTTPRedirection:response newRequest:redirect completionHandler:^(NSURLRequest *next){called=YES;forwarded=next;}];
    CHECK(called&&!forwarded);
  }
  [guardedTask cancel];[guardedSession finishTasksAndInvalidate];
  CHECK([listeningAlbumID(@{@"id":@"9:1",@"albums":@[@{@"id":@"2"},@{@"id":@"1"}]}) isEqualToString:@"1"]&&[listeningAlbumID(track) isEqualToString:@"2"]);
  CHECK(!listeningAlbumID(@{@"id":@"9:1",@"albumId":@"2"})&&!listeningAlbumID(@{@"id":@"9:bad",@"albums":@[@{@"id":@"1"}]}));
  id identity=@{@"playId":@"fixture-play",@"trackId":@"9",@"albumId":@"1",@"from":@"lunavo-ios",@"startTimestamp":@"2026-01-01T00:00:00Z",@"radioSessionId":@"fixture-radio",@"batchId":@"fixture-batch"};
  id startEvent=arr(get(listeningEvent(identity,@"2026-01-01T00:00:01.000Z",80,0,180,0,nil),@"plays")).firstObject;
  id finalEvent=arr(get(listeningEvent(identity,@"2026-01-01T00:00:06Z",80,85,180,5,@"skip"),@"plays")).firstObject;
  CHECK([get(startEvent,@"playId") isEqual:get(finalEvent,@"playId")]&&[get(startEvent,@"startPositionSeconds") doubleValue]==80&&[get(startEvent,@"endPositionSeconds") doubleValue]==0&&[get(startEvent,@"totalPlayedSeconds") doubleValue]==0&&[get(finalEvent,@"totalPlayedSeconds") doubleValue]==5&&[get(finalEvent,@"batchId") isEqualToString:@"fixture-batch"]);
  CHECK(!listeningEvent(identity,@"now",0,181,180,5,@"skip"));
  id feedback=listeningRotorEvent(@"skip",@"2026-01-01T00:00:06Z",@"9:1",@"fixture-batch",5,180);CHECK([get(feedback,@"batchId") isEqualToString:@"fixture-batch"]&&[get(get(feedback,@"event"),@"trackId") isEqualToString:@"9:1"]&&[get(get(feedback,@"event"),@"totalPlayedSeconds") doubleValue]==5);
  CHECK(!listeningRotorEvent(@"skip",@"now",@"9:1",@"fixture-batch",0,180));
  CHECK(listeningReportAccepted(200,nil)&&listeningReportAccepted(204,nil)&&!listeningReportAccepted(200,@"Server error")&&!listeningReportAccepted(403,nil)&&!listeningReportAccepted(0,@"Network"));
  // Similar catalogs and artist recommendation dislike are separate contracts.
  id artist=@{@"id":@"77",@"name":@"Synthetic artist"},otherArtist=@{@"id":@"78",@"name":@"Other"};
  id similarTrack=@{@"id":@"10",@"title":@"Related fixture"};
  CHECK([serviceSimilarPath(track,0) isEqualToString:@"/tracks/9/similar"]);
  CHECK([serviceSimilarPath(artist,1) isEqualToString:@"/artists/77/similar"]);
  CHECK(!serviceSimilarPath(@{@"id":@"../escape"},1));
  CHECK([serviceSimilarItems(@{@"track":track,@"similarTracks":@[track,similarTrack,similarTrack]},track,0) isEqualToArray:@[similarTrack]]);
  CHECK(!serviceSimilarItems(@{@"track":similarTrack,@"similarTracks":@[track]},track,0));
  CHECK([serviceSimilarItems(@{@"artist":artist,@"similarArtists":@[artist,otherArtist]},artist,1) isEqualToArray:@[otherArtist]]);
  CHECK(!serviceSimilarItems(@{@"similarArtists":@"bad"},artist,1));
  CHECK([serviceDislikedArtistsPath(@"42",-1) isEqualToString:@"/users/42/dislikes/artists"]);
  CHECK([serviceDislikedArtistsPath(@"42",1) isEqualToString:@"/users/42/dislikes/artists/add-multiple"]);
  CHECK([serviceDislikedArtistsPath(@"42",0) isEqualToString:@"/users/42/dislikes/artists/remove"]);
  CHECK(!serviceDislikedArtistsPath(@"../escape",1)&&!serviceDislikedArtistsPath(@"42",2));
  CHECK([serviceDislikedArtistBody(artist) isEqualToString:@"artist-ids=77"]&&!serviceDislikedArtistBody(@{}));
  CHECK(serviceTrackMutationAccepted(@{@"revision":@7},nil)&&serviceTrackMutationAccepted(@{@"revision":@"0"},nil));
  CHECK(!serviceTrackMutationAccepted(@"ok",nil)&&!serviceTrackMutationAccepted(@{},nil)&&!serviceTrackMutationAccepted(@{@"revision":@"invalid"},nil)&&!serviceTrackMutationAccepted(@{@"revision":@7},@"failure"));
  CHECK(serviceArtistMutationAccepted(@"ok",nil)&&!serviceArtistMutationAccepted(@YES,nil)&&!serviceArtistMutationAccepted(@"not_ok",nil)&&!serviceArtistMutationAccepted(@"ok",@"failure"));
  NSArray *disliked=serviceDislikedArtistModels(@[artist,artist,otherArtist]);
  CHECK(disliked.count==2&&serviceArtistDisliked(disliked,artist)&&!serviceArtistDisliked(disliked,@{@"id":@"99"}));
  CHECK(!serviceDislikedArtistModels(@{@"library":@{@"tracks":@[]}})&&!serviceDislikedArtistModels(@[artist,@{}])&&serviceDislikedArtistModels(@[]).count==0);
  CHECK([get(serviceDislikedArtistRow(artist),@"detail") isEqualToString:@"Рекомендовать снова"]);
  NSArray *removed=serviceArtistModelsAfterMutation(disliked,artist,0);CHECK(removed.count==1&&!serviceArtistDisliked(removed,artist)&&serviceArtistDisliked(removed,otherArtist));
  CHECK(serviceArtistDisliked(serviceArtistModelsAfterMutation(removed,artist,1),artist)&&!serviceArtistModelsAfterMutation(nil,artist,1));
  puts("Music services synthetic metadata/room/listening contracts: PASS");
 }return 0;}
