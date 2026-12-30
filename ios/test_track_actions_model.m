#ifdef TEST_STUB
#import "Platform.h"
#else
#import <Foundation/Foundation.h>
#endif
#define F(...) [NSString stringWithFormat:__VA_ARGS__]
static id get(id obj,NSString *key){return [obj isKindOfClass:[NSDictionary class]]?[(NSDictionary *)obj objectForKeyedSubscript:key]:nil;}
static NSArray *arr(id x){return [x isKindOfClass:[NSArray class]]?x:nil;}
static NSString *str(id x){return [x isKindOfClass:[NSString class]]||[x isKindOfClass:[NSNumber class]]?[x description]:@"";}
static NSString *sid(id row){return [[str(get(row,@"id")) componentsSeparatedByString:@":"] firstObject];}
static const char *s3ASCII(NSString *s){return s.UTF8String;}
static NSString *esc(NSString *s){return [s stringByAddingPercentEncodingWithAllowedCharacters:[NSCharacterSet alphanumericCharacterSet]];}
#import "TrackActionsModel.h"
int main(void) {
 @autoreleasepool {
  NSArray *playlists=@[
   @{@"kind":@"11",@"owner":@{@"uid":@"42"},@"title":@"fixture own"},
   @{@"kind":@"11",@"uid":@"42"},
   @{@"kind":@"12",@"uid":@"43"}, @{@"kind":@"3",@"uid":@"42"}, @{@"kind":@"0",@"uid":@"42"},
   @{@"kind":@"13",@"title":@"fixture endpoint owner"},@{@"kind":@"bad"}
  ];
  NSArray *own=menuOwnPlaylistRows(playlists,@"42");
  if(own.count!=2||![str(get(own[0],@"kind")) isEqualToString:@"11"]||
      ![str(get(own[1],@"uid")) isEqualToString:@"42"]||menuOwnPlaylistRows(@{},@"42"))return 1;
  NSDictionary *item=@{@"id":@"77",@"title":@"Synthetic fixture",@"artists":@[@{@"id":@"9",@"name":@"Fixture"}],@"albums":@[@{@"id":@"88"}]};
  if(![menuFullID(item) isEqualToString:@"77:88"]||![menuPinSeed(item) isEqualToString:@"track:77"])return 2;
  NSArray *cached=@[menuPinRow(@"77",item),menuPinRow(@"90",nil)];
  NSArray *remote=@[@{@"data":@{@"seeds":@"track:77"}},
                   @{@"data":@{@"wave":@{@"seeds":@[@"track:79"]}}},
                   @{@"data":@{@"seed":@"track:77"}},@{@"data":@{@"seeds":@"artist:7"}},
                   @{@"data":@{@"seeds":@"track:11,track:12"}}];
  NSArray *pins=menuParsePins(@{@"pins":remote},cached);
  if(pins.count!=2||![str(get(pins[0],@"title")) isEqualToString:@"Synthetic fixture"]||
     menuPinByID(pins,@"90")||![str(get(pins[1],@"seed")) isEqualToString:@"track:79"]||menuParsePins(@{},cached))return 3;
  NSString *form=menuTrackInsertForm(@"11",@"7",item);
  if(![form hasPrefix:@"kind=11&revision=7&diff="]||!form.length||menuTrackInsertForm(@"11",@"bad",item))return 4;
  if(menuTrackInsertForm(@"bad",@"7",item)||menuFullID(@{@"id":@"1/../"}))return 5;
  NSArray *remaining=menuVisiblePlaylists(playlists,@"42",@[@"11"]);
  if(remaining.count!=1||![str(get(remaining[0],@"kind")) isEqualToString:@"13"]||menuVisiblePlaylists(@{},@"42",nil))return 6;
  if(!menuPlaylistMatches(@{@"owner":@{@"uid":@"42"},@"kind":@"11"},@"42",@"11")||
     menuPlaylistMatches(@{@"uid":@"43"},@"42",@"11")||menuPlaylistMatches(@{@"kind":@"12"},@"42",@"11")||
     menuPlaylistShorts(@{@"trackCount":@"2"})||!menuPlaylistShorts(@{@"trackCount":@"0"}))return 7;
  NSArray *shorts=@[@{@"id":@"77",@"track":item},@{@"id":@"79",@"albumId":@"91"},@{@"id":@"77",@"track":item},@{@"id":@"79",@"albumId":@"91"}];
  NSArray *missing=menuMissingPlaylistTrackIDs(shorts);
  if(missing.count!=1||![str(missing[0]) isEqualToString:@"79:91"])return 8;
  NSDictionary *fallback=@{@"id":@"79",@"title":@"Synthetic fixture second"};
  NSArray *merged=menuMergePlaylistTracks(shorts,@{@"79":fallback});
  if(merged.count!=4||![sid(merged[0]) isEqualToString:@"77"]||![sid(merged[1]) isEqualToString:@"79"]||
     ![sid(merged[2]) isEqualToString:@"77"]||![sid(merged[3]) isEqualToString:@"79"])return 9;
 }
 return 0;
}
