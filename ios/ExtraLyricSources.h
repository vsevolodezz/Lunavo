#pragma once
#import "LyricPayload.h"
/* Maintainer confirmed Lunavo is a free personal project. Reassess the
   service's eligibility and underlying lyric rights before changing its distribution. */
#ifndef LUNAVO_UNISON_ENABLED
#define LUNAVO_UNISON_ENABLED 1
#endif
static const BOOL unisonLyricsEnabled = LUNAVO_UNISON_ENABLED != 0;
static inline BOOL unisonRefreshDue(BOOL opening,double now,double checked) {
  return now<checked||now-checked>=(opening?15:300);
}
static inline BOOL lyricNotModified(BOOL conditional,NSInteger status,BOOL valid,BOOL error) {
  return conditional&&status==304&&valid&&!error;
}
static NSString *unisonETagValue(id value) {
  if(![value isKindOfClass:[NSString class]])return nil;
  NSString *tag=value;NSUInteger start=[tag hasPrefix:@"W/"]?2:0;
  if(tag.length<start+2||tag.length>256||[tag characterAtIndex:start]!='"'||[tag characterAtIndex:tag.length-1]!='"')return nil;
  for(NSUInteger i=start+1;i+1<tag.length;i++){
    unsigned short c=[tag characterAtIndex:i];if(c<33||c>126||c=='"')return nil;
  }
  return tag;
}
static NSString *lyricString(id value) {
  return [value isKindOfClass:[NSString class]] ? trimText(value) : nil;
}
static NSString *lyricTrackTitle(id row) {
  NSString *title=lyricString(get(row,@"title")),*version=lyricString(get(row,@"version"));
  if(!title.length)return nil;
  return version.length?F(@"%@ (%@)",title,version):title;
}
static BOOL lyricQueryOK(NSString *title, NSString *artist) {
  return title.length && title.length<=512 && artist.length && artist.length<=512;
}
static NSURL *extraLyricsURL(BOOL unison,NSString *title,NSString *artist,NSString *album,double duration) {
  if((unison&&!unisonLyricsEnabled)||!lyricQueryOK(title,artist)||!(duration>=1&&duration<86400)||album.length>512)return nil;
  NSString *url = unison ? F(@"https://unison.betterlyrics.org/lyrics?song=%@&artist=%@&duration=%.0f",esc(title),esc(artist),duration)
      : F(@"https://api.betterlyrics.org/kugou/getLyrics?s=%@&a=%@&d=%.0f",esc(title),esc(artist),duration);
  if(album.length)url=[url stringByAppendingString:F(@"&%@=%@",unison?@"album":@"al",esc(album))];
  return [NSURL URLWithString:url];
}
static NSString *unisonIdentifier(id value) {
  NSString *s=lyricString(value);
  if(!s.length||s.length>128)return nil;
  for(NSUInteger i=0;i<s.length;i++){
    unsigned short c=[s characterAtIndex:i];
    if(!((c>='a'&&c<='z')||(c>='A'&&c<='Z')||(c>='0'&&c<='9')||c=='-'||c=='_'))return nil;
  }
  return s;
}
static BOOL lyricSame(NSString *a,NSString *b){return [matchKey(a) isEqualToString:matchKey(b)];}
static NSDictionary *externalLyricResult(id payload,BOOL unison,NSString *title,NSString *artist,NSString *album,double duration) {
  if((unison&&!unisonLyricsEnabled)||!lyricQueryOK(title,artist)||!(duration>=1&&duration<86400))return nil;
  id row=unison?get(payload,@"data"):payload;
  NSString *raw=lyricString(get(row,@"lyrics"));
  if(!raw.length||raw.length>65536||[raw hasPrefix:@"<"])return nil;
  NSArray *rows=[raw componentsSeparatedByString:@"\n"];
  if(rows.count>1000)return nil;
  NSString *format=@"lrc",*song=nil,*key=nil,*name=nil;
  if(unison){
    if(get(payload,@"success")!=(__bridge id)kCFBooleanTrue)return nil;
    if(!lyricSame(lyricString(get(row,@"song")),title)||!lyricSame(lyricString(get(row,@"artist")),artist))return nil;
    if(album.length&&!lyricSame(lyricString(get(row,@"album")),album))return nil;
    id d=get(row,@"duration");if(d){
      if(![d isKindOfClass:[NSNumber class]]||[d doubleValue]<1)return nil;
      double delta=[d doubleValue]-duration;if(!(delta>=-4&&delta<=4))return nil;
    }
    song=unisonIdentifier(get(row,@"videoId"));id submitter=get(row,@"submitter");
    key=unisonIdentifier(get(submitter,@"keyId"));name=lyricString(get(submitter,@"displayName"));
    format=lyricString(get(row,@"format"));
    if(!song||!key||!name.length||name.length>128||(![format isEqualToString:@"lrc"]&&![format isEqualToString:@"plain"]))return nil;
  }else if(![lyricString(get(row,@"provider")) isEqualToString:@"kugou"]||get(row,@"error"))return nil;
  if([format isEqualToString:@"plain"]){raw=lyricUsablePlain(raw);if(!raw)return nil;}
  if([format isEqualToString:@"lrc"]){
    BOOL timed=0;NSMutableArray *timedRows=[NSMutableArray new];
    for(NSUInteger i=0;i<rows.count;i++){
      NSString *line=trimText([rows objectAtIndexedSubscript:i]);NSArray *p=[line componentsSeparatedByString:@"]"];
      if(p.count!=2||![line hasPrefix:@"["])continue;
      NSString *tag=[[p objectAtIndexedSubscript:0] substringFromIndex:1];
      if([tag.lowercaseString hasPrefix:@"ti:"]&&!lyricSame([tag substringFromIndex:3],title))return nil;
      if([tag.lowercaseString hasPrefix:@"ar:"]&&!lyricSame([tag substringFromIndex:3],artist))return nil;
      if(album.length&&[tag.lowercaseString hasPrefix:@"al:"]&&!lyricSame([tag substringFromIndex:3],album))return nil;
      NSArray *t=[tag componentsSeparatedByString:@":"];
      if(t.count!=2||!stampOK([t objectAtIndexedSubscript:0],0)||!stampOK([t objectAtIndexedSubscript:1],1)||[[t objectAtIndexedSubscript:1] doubleValue]>=60||!trimText([p objectAtIndexedSubscript:1]).length)continue;
      if([[t objectAtIndexedSubscript:0] doubleValue]*60+[[t objectAtIndexedSubscript:1] doubleValue]>duration+4)return nil;
      timed=1;[timedRows addObject:trimText([p objectAtIndexedSubscript:1])];
    }
    if(!timed||!lyricUsablePlain([timedRows componentsJoinedByString:@"\n"]))return nil;
  }
  if(!unison)return @{@"raw":raw,@"format":format};
  /* The result always carries BOTH credits; never cache text separately from this envelope. */
  return @{@"raw":raw,@"format":format,@"credit":name,
    @"songURL":F(@"https://unison.betterlyrics.org/song/%@",song),
    @"curatorURL":F(@"https://unison.betterlyrics.org/curator/%@",key)};
}
