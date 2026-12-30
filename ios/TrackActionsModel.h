#pragma once
#import "TrackActionsPolicy.h"

static NSString *menuID(id raw) {
  NSString *value=str(raw);
  return menuNumericID(s3ASCII(value))?value:nil;
}
static NSString *menuTrackID(id item) { return menuID(sid(item)); }
static NSString *menuAlbumID(id item) {
  NSString *album=menuID(get(item,@"albumId"));
  if(!album)album=menuID(get(arr(get(item,@"albums")).firstObject,@"id"));
  return album?:@"";
}
static NSString *menuFullID(id item) {
  NSString *tid=menuTrackID(item),*album=menuAlbumID(item);
  if(!tid)return nil;
  return album.length?F(@"%@:%@",tid,album):tid;
}
static NSString *menuPinSeed(id item) {
  NSString *tid=menuTrackID(item);
  return tid?F(@"track:%@",tid):nil;
}
static NSString *menuPinnedTrackID(id raw) {
  id seeds=raw;
  if(arr(seeds)) {
    if(arr(seeds).count!=1)return nil;
    seeds=arr(seeds).firstObject;
  }
  NSString *text=str(seeds);
  if(![text hasPrefix:@"track:"])return nil;
  return menuID([text substringFromIndex:6]); // Reject combined seeds, foreign types and malformed IDs.
}
static NSArray *menuSafeArtists(id item) {
  NSMutableArray *out=[NSMutableArray new];
  NSArray *people=arr(get(item,@"artists"));
  for(NSUInteger i=0;i<people.count&&i<32;i++){
    NSString *aid=menuID(get(people[i],@"id"))?:@"",*name=str(get(people[i],@"name"));
    if(name.length)[out addObject:@{@"id":aid,@"name":name}];
  }
  return out;
}
static NSDictionary *menuPinRow(NSString *tid,id trackMetadata) {
  NSString *title=str(get(trackMetadata,@"title"));
  NSString *cover=str(get(trackMetadata,@"coverUri"));
  if(!cover.length)cover=str(get(arr(get(trackMetadata,@"albums")).firstObject,@"coverUri"));
  return @{@"seed":F(@"track:%@",tid),@"id":tid,
           @"title":title.length?title:@"Волна по треку",
           @"artists":menuSafeArtists(trackMetadata),@"coverUri":cover?:@""};
}
static NSDictionary *menuPinByID(NSArray *rows,NSString *tid) {
  for(NSUInteger i=0;i<rows.count;i++)if([sid(rows[i]) isEqualToString:tid])return rows[i];
  return nil;
}
static NSArray *menuParsePins(id result,NSArray *cached) {
  NSArray *raw=arr(result)?:arr(get(result,@"pins"));
  if(!raw||raw.count>10000)return nil;
  NSMutableArray *out=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<raw.count;i++){
    id data=get(raw[i],@"data"),wave=get(data,@"wave");
    NSString *tid=menuPinnedTrackID(get(data,@"seeds")?:get(wave,@"seeds")?:get(data,@"seed"));
    if(!tid||[seen containsObject:tid])continue;
    id details=get(data,@"track")?:get(wave,@"track")?:menuPinByID(cached,tid)?:data;
    [out addObject:menuPinRow(tid,details)];
    [seen addObject:tid];
  }
  return out;
}
static NSString *menuPlaylistOwner(id p) { return menuID(get(p,@"uid"))?:menuID(get(get(p,@"owner"),@"uid")); }
static NSDictionary *menuOwnedPlaylist(id p,NSString *ownerUID) {
  if(![p isKindOfClass:[NSDictionary class]]||!menuNumericID(s3ASCII(ownerUID)))return nil;
  NSString *owner=menuPlaylistOwner(p),*kind=menuID(get(p,@"kind"));
  if(!kind||[kind isEqualToString:@"0"]||[kind isEqualToString:@"3"]||(owner&&![owner isEqualToString:ownerUID]))return nil;
  NSMutableDictionary *out=[p mutableCopy];out[@"uid"]=ownerUID;out[@"kind"]=kind;
  return out;
}
static NSArray *menuOwnPlaylistRows(id result,NSString *ownerUID) {
  NSArray *rows=arr(result);
  if(!rows||rows.count>10000)return nil;
  NSMutableArray *out=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<rows.count;i++){
    NSDictionary *p=menuOwnedPlaylist(rows[i],ownerUID);id kind=get(p,@"kind");
    if(p&&![seen containsObject:kind]){[out addObject:p];[seen addObject:kind];}
  }
  return out;
}
static NSString *menuTrackInsertForm(NSString *kind,NSString *revision,id item) {
  NSString *tid=menuTrackID(item),*album=menuAlbumID(item);
  if(!menuID(kind)||!menuID(revision)||!tid)return nil;
  NSArray *diff=@[@{@"op":@"insert",@"at":[NSNumber numberWithInteger:0],@"tracks":@[@{@"id":tid,@"albumId":album}]}];
  NSData *bytes=[NSJSONSerialization dataWithJSONObject:diff options:0 error:0];
  NSString *jsonDiff=bytes.length?[[NSString alloc] initWithData:bytes encoding:4]:nil;
  return jsonDiff?F(@"kind=%@&revision=%@&diff=%@",kind,revision,esc(jsonDiff)):nil;
}
static NSArray *menuVisiblePlaylists(id result,NSString *ownerUID,NSArray *deletedKinds) {
  NSArray *own=menuOwnPlaylistRows(result,ownerUID);
  if(!own)return nil;
  NSMutableArray *out=[NSMutableArray new];
  for(NSUInteger i=0;i<own.count;i++)if(![deletedKinds containsObject:get(own[i],@"kind")])[out addObject:own[i]];
  return out;
}
// Some API revisions include the owner and kind in the returned playlist, others omit them.
static BOOL menuPlaylistMatches(id result,NSString *owner,NSString *kind) {
  if(![result isKindOfClass:[NSDictionary class]])return 0;
  NSString *returnedOwner=menuPlaylistOwner(result),*returnedKind=menuID(get(result,@"kind"));
  return (!returnedOwner||[returnedOwner isEqualToString:owner])&&(!returnedKind||[returnedKind isEqualToString:kind]);
}
static NSArray *menuPlaylistShorts(id playlist) {
  NSArray *list=arr(get(playlist,@"tracks"));
  if(!list){NSString *count=menuID(get(playlist,@"trackCount"));return count&&[count integerValue]==0?[NSArray new]:nil;}
  return list.count<=10000?list:nil;
}
static id menuPlaylistEmbeddedTrack(id entry) {
  id item=get(entry,@"track")?:entry;
  return menuTrackID(item)&&str(get(item,@"title")).length?item:nil;
}
static NSArray *menuMissingPlaylistTrackIDs(NSArray *list) {
  NSMutableArray *ids=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
  for(NSUInteger i=0;i<list.count;i++){
    id entry=list[i];if(menuPlaylistEmbeddedTrack(entry))continue;
    NSString *full=menuFullID(entry);
    if(full&&![seen containsObject:full]){[ids addObject:full];[seen addObject:full];}
  }
  return ids;
}
static NSArray *menuMergePlaylistTracks(NSArray *shorts,NSDictionary *fetched) {
  NSMutableArray *out=[NSMutableArray new];
  for(NSUInteger i=0;i<shorts.count;i++){
    id row=menuPlaylistEmbeddedTrack(shorts[i]);
    if(!row){NSString *tid=menuTrackID(shorts[i]);if(tid)row=get(fetched,tid);}
    if(row)[out addObject:row];
  }
  return out;
}
