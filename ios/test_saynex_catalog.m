#ifdef TEST_STUB
#import "Platform.h"
#else
#import <Foundation/Foundation.h>
#endif
#define F(...) [NSString stringWithFormat:__VA_ARGS__]
static id get(id obj,NSString *key) {
  return [obj isKindOfClass:[NSDictionary class]] ? [(NSDictionary *)obj objectForKeyedSubscript:key] : nil;
}
static NSArray *arr(id x) {
  return [x isKindOfClass:[NSArray class]] ? x : nil;
}
#import "SaynexCatalog.h"
int main(void) {
 @autoreleasepool {
  // Fictional IDs and object keys; verify explicit rights and no invalid template expansion.
  NSString *audio=F(@"%s%s",SAYNEX_S3_ROOT,"fixture/audio.m4a");
  NSString *text=F(@"%s%s",SAYNEX_TEXT_ROOT,"fixture/text.txt");
  NSDictionary *catalog=@{@"sources":@[@{
    @"tracks":@{@"123":@{@"__fckCensor":@{@"lyrics":text}}},
    @"tracksStorages":@[
      @{@"trackIds":@[@"456"],@"urlTemplate":@"fixture/{ID}.m4a"},
      @{@"tracks":@{@"123":@{@"url":audio,@"playbackAllowed":@((BOOL)1),@"lyricsAllowed":@((BOOL)1),@"downloadAllowed":@((BOOL)1)},
        @"789":@{@"url":@"https://outside.example/other.m4a",@"playbackAllowed":@((BOOL)1)},
        @"999":@"fixture/no-permit.m4a",
        @"100":@{@"key":@"fixture/second.m4a",@"playbackAllowed":@((BOOL)1)},
        @"101":@{@"key":@"fixture/no-permit.m4a",@"playbackAllowed":@"true"},
        @"102":@{@"key":@"fixture/no-permit.m4a",@"playbackAllowed":@((BOOL)0)},
        @"../":@{@"key":@"fixture/invalid.m4a",@"playbackAllowed":@((BOOL)1)}}}
    ]}]};
  NSDictionary *entries=saynexEntries(catalog);
  id e=get(entries,@"123");
  NSURL *a=get(e,@"audio"),*t=get(e,@"lyrics");
  if(entries.allKeys.count!=3||![a.absoluteString isEqualToString:audio]||![t.absoluteString isEqualToString:text]||
      !ownerPermission(e,@"downloadAllowed"))return 2;
  if(get(entries,@"456")||get(entries,@"789")||!get(entries,@"999")||get(entries,@"101")||get(entries,@"102")||get(entries,@"../"))return 3;
  if(!get(entries,@"100")||ownerPermission(get(entries,@"100"),@"downloadAllowed"))return 4;
  NSDictionary *flat=@{@"tracks":@{@"456":@{@"key":@"fixture/opaque-key",@"playbackAllowed":@((BOOL)1),@"lyricsAllowed":@((BOOL)1),@"lyrics":@"https://outside.example/text.txt"}}};
  e=get(saynexEntries(flat),@"456");
  if(!get(e,@"audio")||get(e,@"lyrics"))return 5;
  if(saynexEntries(@{@"invalid":@"shape"}))return 6;
  NSDictionary *templates=@{@"sources":@[@{@"tracksStorages":@[@{@"trackIds":@[@"1"],@"urlTemplate":@"fixture/{id}.m4a"}]}]};
  if(!saynexEntries(templates)||saynexEntries(templates).allKeys.count) return 9;
  // Authorized mock library only. Descriptor is lazy, wrong ID cannot resolve.
  NSString *mockRoot=@"https://owned.example/catalog/";
  NSString *mockPattern=@"https://owned.example/catalog/fixture/%%";
  NSNumber *n123=[NSNumber numberWithDouble:123],*n456=[NSNumber numberWithDouble:456];
  NSNumber *n789=[NSNumber numberWithDouble:789],*n42=[NSNumber numberWithDouble:42];
  NSDictionary *mock=@{@"sources":@[@{@"tracksStorages":@[
    @{@"urlTemplate":mockPattern,@"trackIds":@[n123,@{@"id":n456,@"v":n42},@((BOOL)1),
        @{@"id":n789,@"playbackAllowed":@((BOOL)0)}]}
  ]}]};
  NSDictionary *mockEntries=saynexEntriesForRoot(mock,mockRoot);
  id lazy=get(mockEntries,@"456");
  if(mockEntries.allKeys.count!=2||get(lazy,@"audio")||get(mockEntries,@"789")||
     ownerPermission(lazy,@"downloadAllowed")||saynexAudioURLForRoot(lazy,@"123",mockRoot))return 16;
  NSURL *mockURL=saynexAudioURLForRoot(lazy,@"456",mockRoot);
  if(![mockURL.absoluteString isEqualToString:@"https://owned.example/catalog/fixture/456?v=42"])return 17;
  if(![saynexAudioURLForRoot(get(mockEntries,@"123"),@"123",mockRoot).absoluteString isEqualToString:@"https://owned.example/catalog/fixture/123"])return 18;
  NSDictionary *priority=@{@"sources":@[
    @{@"tracksStorages":@[@{@"urlTemplate":mockPattern,@"trackIds":@[n123,n456]}]},
    @{@"tracksStorages":@[@{@"tracks":@{@"123":@{@"url":@"https://owned.example/catalog/direct.m4a"}},
       @"urlTemplate":@"https://owned.example/catalog/later/%%",@"trackIds":@[n123,n456]}]}
  ]};
  NSDictionary *preferred=saynexEntriesForRoot(priority,mockRoot);
  if(![saynexAudioURLForRoot(get(preferred,@"123"),@"123",mockRoot).absoluteString isEqualToString:@"https://owned.example/catalog/direct.m4a"]||
     ![saynexAudioURLForRoot(get(preferred,@"456"),@"456",mockRoot).absoluteString isEqualToString:@"https://owned.example/catalog/later/456"])return 19;
  NSDictionary *deniedAudio=@{@"sources":@[
    @{@"tracks":@{@"123":@{@"__fckCensor":@{@"playbackAllowed":@((BOOL)0)}}}},
    @{@"tracksStorages":@[@{@"urlTemplate":mockPattern,@"trackIds":@[n123,n456],
        @"downloadAllowed":@((BOOL)1)}]}
  ]};
  NSDictionary *allowed=saynexEntriesForRoot(deniedAudio,mockRoot);
  if(get(allowed,@"123")||!ownerPermission(get(allowed,@"456"),@"downloadAllowed"))return 20;
  if(saynexAudioURLForRoot(get(preferred,@"123"),@"456",mockRoot))return 22;
  // Over-budget catalog fails closed instead of silently ignoring denials.
  NSMutableArray *large=[NSMutableArray new];
  for(NSUInteger i=0;i<=100000;i++)[large addObject:n123];
  NSDictionary *oversized=@{@"sources":@[@{@"tracksStorages":@[
    @{@"urlTemplate":mockPattern,@"trackIds":large}]}]};
  if(saynexEntriesForRoot(oversized,mockRoot))return 23;
  // A favourite batch may include ordinary, allowed-playback-only, and
  // explicitly downloadable records. Only the latter qualify.
  NSDictionary *favoriteFixture=@{@"sources":@[@{@"tracksStorages":@[
      @{@"urlTemplate":mockPattern,@"trackIds":@[n123,@{@"id":n456,@"downloadAllowed":@((BOOL)1)}]}]}]};
  NSDictionary *favorites=saynexEntriesForRoot(favoriteFixture,mockRoot);
  NSArray *favoriteIDs=@[@"123",@"456",@"789"];NSUInteger eligible=0,unavailable=0;
  for(NSUInteger i=0;i<favoriteIDs.count;i++){
    id record=get(favorites,favoriteIDs[i]);
    if(s3SaveGate(1,1,record!=nil,ownerPermission(record,@"downloadAllowed"))==SaveReady)eligible++;
    else unavailable++;
  }
  if(eligible!=1||unavailable!=2)return 24;
  // Direct helper only for a mock fixture, no network requests.
  if(saynexAudioURL(nil,@"1"))return 21;
  // Text-only legacy metadata: literal scheme-less host/path, cache v, no audio.
  NSString *bare=F(@"%s%s",SAYNEX_TEXT_HOST_PATH,"fixture/read.lrc?v=123");
  NSString *resolved=F(@"https://%@",bare);
  NSDictionary *textOnly=@{@"sources":@[@{
    @"tracks":@{
      @"1":@{@"__fckCensor":@{@"lyrics":bare}},
      @"2":@{@"__fckCensor":@{@"lyrics":text,@"lyricsAllowed":@((BOOL)1)}},
      @"3":@{@"__fckCensor":@{@"lyrics":text,@"lyricsAllowed":@((BOOL)0)}},
      @"4":@{@"__fckCensor":@{@"lyrics":@"evil.example/lyrics/fixture.txt"}},
      @"5":@{@"__fckCensor":@{@"lyrics":F(@"%sfixture/outside.txt",SAYNEX_S3_ROOT)}},
      @"6":@{@"__fckCensor":@{@"lyrics":F(@"%sfixture/track.txt?token=forbidden",SAYNEX_TEXT_ROOT)}},
      @"7":@{@"__fckCensor":@{@"lyrics":text,@"lyricsAllowed":@"true"}},
      @"8":@{@"__fckCensor":@{@"lyrics":F(@"%sfixture/track.txt?v=1&v=2",SAYNEX_TEXT_ROOT)}}
    },@"tracksStorages":@[@{@"trackIds":@[@"1"],@"urlTemplate":@"fixture/{ID}.m4a"}]}]};
  NSDictionary *texts=saynexTextEntries(textOnly);
  NSURL *link=get(texts,@"1");
  if(saynexEntries(textOnly).allKeys.count||texts.allKeys.count!=2||
     ![link.absoluteString isEqualToString:resolved]||!get(texts,@"2"))return 10;
  if(get(texts,@"3")||get(texts,@"4")||get(texts,@"5")||get(texts,@"6")||get(texts,@"7")||get(texts,@"8"))return 11;
  NSDictionary *flatText=@{@"tracks":@{@"9":@{@"lyrics":@"lyrics/fixture/one.txt",@"lyricsAllowed":@((BOOL)1)}}};
  if(!get(saynexTextEntries(flatText),@"9")||saynexEntries(flatText).allKeys.count)return 12;
  NSDictionary *denial=@{@"sources":@[
    @{@"tracks":@{@"1":@{@"__fckCensor":@{@"lyrics":bare}}}},
    @{@"tracks":@{@"1":@{@"__fckCensor":@{@"lyricsAllowed":@((BOOL)0)}}}}]};
  if(saynexTextEntries(denial).allKeys.count)return 13;
  NSDictionary *storageDenial=@{@"sources":@[@{
    @"tracks":@{
      @"1":@{@"__fckCensor":@{@"lyrics":bare}},
      @"2":@{@"lyricsAllowed":@((BOOL)0),@"__fckCensor":@{@"lyrics":text}}
    },@"tracksStorages":@[@{@"tracks":@{@"1":@{@"lyricsAllowed":@((BOOL)0)}}}]}]};
  if(saynexTextEntries(storageDenial).allKeys.count)return 14;
  NSDictionary *flatDenial=@{@"tracks":@{@"9":@{
    @"lyrics":@"lyrics/fixture/one.txt",@"__fckCensor":@{@"lyricsAllowed":@((BOOL)0)}}}};
  if(saynexTextEntries(flatDenial).allKeys.count)return 15;
  const unsigned char invalid[]={0xff,0x01},control[]={65,0,66};
  if(saynexDecodeText([NSData dataWithBytes:invalid length:2])||saynexDecodeText([NSData dataWithBytes:control length:3]))return 6;
  if(![saynexDecodeText([@"fixture text" dataUsingEncoding:4]) isEqualToString:@"fixture text"])return 7;
  if(!s3TextMIME("text/plain")||s3TextMIME("audio/mpeg"))return 8;
 }
 return 0;
}
