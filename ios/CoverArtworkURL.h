#pragma once
#import "CoverQuality.h"
static BOOL coverProviderURL(NSURL *url){
  NSString *host=url.host.lowercaseString;
  return [url.scheme isEqualToString:@"https"]&&!url.user.length&&!url.password.length&&
    ([host hasSuffix:@".yandex.net"]||[host hasSuffix:@".yandex.ru"]);
}
/* Only a recognized provider's final music-art size is rewritten. Fixed or
 * third-party URLs otherwise remain unchanged. */
static NSString *coverVariantURL(NSString *raw,NSString *size){
  if(!raw.length)return @"";
  NSString *path=[raw stringByReplacingOccurrencesOfString:@"%%" withString:size];
  if([path hasPrefix:@"http://"]){
    NSString *secure=[@"https://" stringByAppendingString:[path substringFromIndex:7]];
    if(!coverProviderURL([NSURL URLWithString:secure]))return @"";
    path=secure;
  }else if(![path hasPrefix:@"https://"])path=[@"https://" stringByAppendingString:path];
  NSURL *url=[NSURL URLWithString:path];
  if(!coverProviderURL(url)||url.query.length||url.fragment.length)return path;
  NSArray *parts=[path componentsSeparatedByString:@"/"];
  if(parts.count<5||![parts[3] hasPrefix:@"get-music"])return path;
  NSString *last=parts[parts.count-1];
  if(!coverSizedComponent(last.UTF8String)||[last isEqualToString:size])return path;
  NSMutableArray *replacement=[parts mutableCopy];
  [replacement removeObjectAtIndex:replacement.count-1];[replacement addObject:size];
  return [replacement componentsJoinedByString:@"/"];
}
static id coverField(id row,NSString *name){
  return [row isKindOfClass:[NSDictionary class]]?[(NSDictionary *)row objectForKeyedSubscript:name]:nil;
}
static id coverFirst(id array){return [array isKindOfClass:[NSArray class]]?[(NSArray *)array firstObject]:nil;}
static NSString *coverText(id value){return [value isKindOfClass:[NSString class]]?value:@"";}
static NSString *coverMetadataSource(id row){
  id album=coverFirst(coverField(row,@"albums")),cover=coverField(row,@"cover");
  NSString *path=coverText(coverField(row,@"coverUri"));
  if(!path.length)path=coverText(coverField(album,@"coverUri"));
  if(!path.length)path=coverText(coverField(cover,@"uri"));
  if(!path.length)path=coverText(coverFirst(coverField(cover,@"itemsUri")));
  if(!path.length)path=coverText(coverField(row,@"ogImage"));
  if(!path.length)path=coverText(coverField(album,@"ogImage"));
  return path;
}
