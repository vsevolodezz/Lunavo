#import <Foundation/Foundation.h>
#ifdef GNUSTEP
#define kCFBooleanTrue ((void *)[NSNumber numberWithBool:YES])
#endif
#define F(...) [NSString stringWithFormat:__VA_ARGS__]
#import "LyricRoute.h"
static id get(id x,NSString *k){return [x isKindOfClass:[NSDictionary class]]?[x objectForKey:k]:nil;}
static NSString *trimText(NSString *s){return [s stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];}
static NSString *matchKey(NSString *s){return trimText(s).lowercaseString;}
static NSString *esc(NSString *s){return [s stringByAddingPercentEncodingWithAllowedCharacters:[NSCharacterSet alphanumericCharacterSet]];}
static BOOL stampOK(NSString *s,BOOL seconds){
  NSUInteger n=s.length;if(!n||n>8)return NO;unsigned short c[8];[s getCharacters:c range:NSMakeRange(0,n)];
  return validStamp(c,(unsigned)n,seconds);
}
#import "ExtraLyricSources.h"
static id parseFixture(id row){
  return externalLyricResult(@{@"success":@(YES),@"data":row},YES,@"A&B",@"K+Q",@"Only?#",72);
}
int main(void){
 @autoreleasepool {
  if(unisonLyricsEnabled!=(LUNAVO_UNISON_ENABLED!=0)||!allowYandex(0,Automatic))return 1;
  if(lyricUsablePlain(@" УДАЛИТЬ   ТЕКСТ \n удалить\tтекст ")||
     lyricUsablePlain(@"\uFEFF удалить текст")||lyricUsablePlain(@"<!DOCTYPE HTML><html>UI</html>")||
     lyricUsablePlain(@"<BODY>UI</BODY>")||!lyricUsablePlain(@"Да")||
     !lyricUsablePlain(@"Удалить текст\nИскусственная строка")||
     !lyricUsablePlain(@"<hello>"))return 22;
  if(![unisonETagValue(@"W/\"fixture\"") isEqualToString:@"W/\"fixture\""]||
     ![unisonETagValue(@"\"tag\"") isEqualToString:@"\"tag\""]||
     unisonETagValue(@"tag")||unisonETagValue(@"W/")||unisonETagValue(@"\"invalid\r\n\"")||
     unisonETagValue(@"\"multi, \"\"")||unisonETagValue(@12))return 10;
  if(unisonRefreshDue(YES,20,19)||!unisonRefreshDue(YES,30,15)||unisonRefreshDue(NO,299,0)||
     !unisonRefreshDue(NO,300,0)||!unisonRefreshDue(NO,0,10))return 11;
  if(!lyricNotModified(YES,304,YES,NO)||lyricNotModified(NO,304,YES,NO)||
     lyricNotModified(YES,404,YES,NO)||lyricNotModified(YES,304,NO,NO)||lyricNotModified(YES,304,YES,YES))return 15;
  NSString *title=@"A&B",*artist=@"K+Q",*album=@"Only?#";
  NSString *versioned=lyricTrackTitle(@{@"title":title,@"version":@"Live & New"});
  if(![versioned isEqualToString:@"A&B (Live & New)"]||
     ![lyricTrackTitle(@{@"title":title}) isEqualToString:title]||
     ![lyricTrackTitle(@{@"title":title,@"version":@"  "}) isEqualToString:title]||
     lyricTrackTitle(@{@"version":@"Live"}))return 16;
  if(![extraLyricsURL(NO,versioned,artist,album,71.8).query hasPrefix:@"s=A%26B%20%28Live%20%26%20New%29&"])return 17;
  NSURL *u=extraLyricsURL(NO,title,artist,album,71.8);
  if(![u.host isEqualToString:@"api.betterlyrics.org"]||![u.query isEqualToString:@"s=A%26B&a=K%2BQ&d=72&al=Only%3F%23"])return 2;
  if(extraLyricsURL(NO,@"",artist,nil,72)||extraLyricsURL(NO,title,artist,nil,0))return 3;
  NSString *raw=@"[ti:a&b]\n[ar:K+Q]\n[al:Only?#]\n[00:02.30]Artificial first marker\n[01:10.20]Second fixture marker";
  NSDictionary *valid=@{@"provider":@"kugou",@"lyrics":raw};
  if(![get(externalLyricResult(valid,NO,title,artist,album,72),@"raw") isEqualToString:raw])return 4;
  if(externalLyricResult(valid,NO,versioned,artist,album,72))return 18;
  NSDictionary *versionedKugou=@{@"provider":@"kugou",@"lyrics":@"[ti:A&B (Live & New)]\n[00:02.30]Fictional marker"};
  if(!externalLyricResult(versionedKugou,NO,versioned,artist,album,72))return 19;
  if(externalLyricResult(valid,NO,@"Other",artist,album,72)||externalLyricResult(valid,NO,title,@"other",album,72)||
     externalLyricResult(valid,NO,title,artist,@"Other",72)||externalLyricResult(valid,NO,title,artist,album,45))return 5;
  for(id x in @[@{},@{@"provider":@"qq",@"lyrics":raw},@{@"error":@"missing",@"provider":@"kugou",@"lyrics":raw},
                @{@"provider":@"kugou",@"lyrics":@"no time"},@{@"provider":@"kugou",@"lyrics":@"[00:70]bad"},
                @{@"provider":@"kugou",@"lyrics":@"<html>"},@{@"provider":@"kugou",@"lyrics":@"[00:02] УДАЛИТЬ  ТЕКСТ "},@{@"provider":@"kugou",@"lyrics":@12}]){
    if(externalLyricResult(x,NO,title,artist,album,72))return 6;
  }
  NSDictionary *entry=@{@"song":title,@"artist":artist,@"album":album,@"duration":@72,
    @"format":@"plain",@"lyrics":@"Only invented fixture text.",@"videoId":@"sample_-ID",
    @"submitter":@{@"displayName":@"Fixture editor",@"keyId":@"key-ID"}};
  NSURL *unisonURL=extraLyricsURL(YES,title,artist,album,71.8);
  id parsed=parseFixture(entry);
  if(!unisonLyricsEnabled)return (unisonURL||parsed)?12:0;
  if(![extraLyricsURL(YES,versioned,artist,album,72).query hasPrefix:@"song=A%26B%20%28Live%20%26%20New%29&"]||
     externalLyricResult(@{@"success":@(YES),@"data":entry},YES,versioned,artist,album,72))return 20;
  NSMutableDictionary *versionedEntry=[entry mutableCopy];[versionedEntry setObject:versioned forKey:@"song"];
  if(!externalLyricResult(@{@"success":@(YES),@"data":versionedEntry},YES,versioned,artist,album,72))return 21;
  if(![unisonURL.host isEqualToString:@"unison.betterlyrics.org"]||
     ![unisonURL.query isEqualToString:@"song=A%26B&artist=K%2BQ&duration=72&album=Only%3F%23"])return 13;
  if(![get(parsed,@"songURL") isEqualToString:@"https://unison.betterlyrics.org/song/sample_-ID"]||
     ![get(parsed,@"curatorURL") isEqualToString:@"https://unison.betterlyrics.org/curator/key-ID"]||
     ![get(parsed,@"credit") isEqualToString:@"Fixture editor"])return 7;
  for(id override in @[@{@"submitter":@{}},@{@"submitter":@{@"displayName":@"Fixture",@"keyId":@"../x"}},
      @{@"videoId":@"../id"},@{@"format":@"ttml"},@{@"duration":@300},@{@"song":@"Other"},
      @{@"artist":@"Elsewhere"},@{@"album":@"Other"},@{@"duration":@"72whatever"}]){
    NSMutableDictionary *m=[entry mutableCopy];[m addEntriesFromDictionary:override];if(parseFixture(m))return 8;
  }
  if(externalLyricResult(@{@"success":@(NO),@"data":entry},YES,title,artist,album,72)||
     externalLyricResult(nil,YES,title,artist,album,72))return 9;
  NSMutableDictionary *placeholder=[entry mutableCopy];[placeholder setObject:@"\uFEFF  Удалить текст  " forKey:@"lyrics"];
  if(parseFixture(placeholder))return 23;
  NSMutableDictionary *updated=[entry mutableCopy];
  [updated addEntriesFromDictionary:@{@"lyrics":@"Edited fictional marker.",@"submitter":@{@"displayName":@"New editor",@"keyId":@"new_key"}}];
  id revised=parseFixture(updated);
  if(![get(revised,@"raw") isEqualToString:@"Edited fictional marker."]||
     ![get(revised,@"credit") isEqualToString:@"New editor"]||
     ![get(revised,@"curatorURL") isEqualToString:@"https://unison.betterlyrics.org/curator/new_key"])return 14;
 }
 return 0;
}
