#pragma once
#import "LyricWordTiming.h"

/* Do not treat a provider's bare UI action as lyrics. Compare the entire
 * normalized line, not substrings or a minimum lyric length. */
static inline BOOL lyricUIControlLine(NSString *row){
  NSString *s=row.lowercaseString,*needle=@"удалить текст";NSUInteger p=0;BOOL space=0;
  for(NSUInteger i=0;i<s.length;i++){
    unsigned short c=[s characterAtIndex:i];
    if(c==0xfeff)continue;
    if(lyricWordSpace(c)){if(p)space=1;continue;}
    if(space){if(p>=needle.length||[needle characterAtIndex:p++]!=' ')return 0;space=0;}
    if(p>=needle.length||[needle characterAtIndex:p++]!=c)return 0;
  }
  return p==needle.length;
}
static inline BOOL lyricHTMLPrefix(NSString *text,NSString *tag){
  if(![text hasPrefix:tag])return 0;
  if(text.length==tag.length)return 1;
  unsigned short next=[text characterAtIndex:tag.length];
  return next=='>'||next=='/'||lyricWordSpace(next);
}
static inline NSString *lyricUsablePlain(NSString *raw){
  NSString *text=[[[raw stringByReplacingOccurrencesOfString:@"\uFEFF" withString:@""] stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]] copy];
  if(!text.length)return nil;
  for(NSUInteger i=0;i<text.length;i++){
    unsigned short c=[text characterAtIndex:i];
    if(c<32&&c!='\t'&&c!='\r'&&c!='\n')return nil;
  }
  NSString *lower=text.lowercaseString;
  if(lyricHTMLPrefix(lower,@"<!doctype html")||lyricHTMLPrefix(lower,@"<html")||
     lyricHTMLPrefix(lower,@"<head")||lyricHTMLPrefix(lower,@"<body")||
     lyricHTMLPrefix(lower,@"<script")||[lower hasPrefix:@"<!--"])return nil;
  NSArray *rows=[text componentsSeparatedByString:@"\n"];
  for(NSUInteger i=0;i<rows.count;i++){
    NSString *line=[rows[i] stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
    if(line.length&&!lyricUIControlLine(line))return text;
  }
  return nil;
}
