#pragma once
#import "ListeningClock.h"
/* Actual listening only, one play ID per measured episode. Modern /plays
 * explicitly supports start, progress, and final updates sharing that ID. */
static NSString *serviceReportID(id value){
  if(![value isKindOfClass:[NSString class]]||![value length]||[value length]>1024)return nil;
  for(NSUInteger i=0;i<[value length];i++){unsigned short c=[value characterAtIndex:i];if(c<32||c==127)return nil;}return value;
}
// The actual authenticated account scopes /plays in compatible client requests.
// Keep this account header off every other route and never infer identity.
static void listeningScopeAccountRequest(NSMutableURLRequest *request,NSString *accountUID){
  NSString *url=[(NSURLRequest *)request URL].absoluteString;
  if([request.HTTPMethod isEqualToString:@"POST"]&&([url hasPrefix:@"https://api.music.yandex.net/plays?clientNow="]||[url hasPrefix:@"https://api.music.yandex.net:443/plays?clientNow="])&&menuID(accountUID))
    [request setValue:accountUID forHTTPHeaderField:@"X-Yandex-Music-Multi-Auth-User-Id"];
}
// A listening report is a non-idempotent, account-scoped POST. Neither
// credentials nor the report itself should follow a redirect, even on-host.
@interface ListeningReportRedirectGuard : NSObject <NSURLSessionTaskDelegate>
@end
@implementation ListeningReportRedirectGuard
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
  willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
  completionHandler:(void (^)(NSURLRequest *))completionHandler { completionHandler(nil); }
@end
static NSURLSession *listeningReportSession(void){
  NSURLSessionConfiguration *cfg=[NSURLSessionConfiguration ephemeralSessionConfiguration];
  cfg.HTTPShouldSetCookies=0;cfg.HTTPCookieStorage=nil;cfg.URLCredentialStorage=nil;cfg.URLCache=nil;
  cfg.timeoutIntervalForRequest=15;cfg.timeoutIntervalForResource=15;
  return [NSURLSession sessionWithConfiguration:cfg delegate:[ListeningReportRedirectGuard new] delegateQueue:nil];
}
// A composite ID identifies the actual edition, not the first listed album.
// A contradictory album is omitted rather than falsely attributing playback.
static NSString *listeningAlbumID(id item){
  NSArray *parts=[str(get(item,@"id")) componentsSeparatedByString:@":"];id raw=get(item,@"albumId");
  NSString *album=menuID(raw),*suffix=parts.count==2?menuID(parts[1]):nil;
  if(parts.count>2||(parts.count==2&&!suffix)||(raw&&![raw isKindOfClass:[NSNull class]]&&!album)||(album&&suffix&&![album isEqualToString:suffix]))return nil;
  return suffix?:album?:menuID(get(arr(get(item,@"albums")).firstObject,@"id"));
}
static NSDictionary *listeningEvent(NSDictionary *identity,NSString *now,double start,double position,double duration,double total,NSString *reason){
  if(!menuID(get(identity,@"trackId"))||!str(get(identity,@"playId")).length||!now.length||!(duration>0&&duration<86400&&start>=0&&start<=duration&&position>=0&&position<=duration&&total>=0&&total<86400))return nil;
  NSMutableDictionary *event=[identity mutableCopy];event[@"timestamp"]=now;event[@"startPositionSeconds"]=@(start);event[@"endPositionSeconds"]=@(position);event[@"trackLengthSeconds"]=@(duration);event[@"totalPlayedSeconds"]=@(total);
  if(reason.length)event[@"changeReason"]=reason;return @{@"plays":@[event]};
}
static NSDictionary *listeningRotorEvent(NSString *type,NSString *now,NSString *trackID,NSString *batch,double total,double duration){
  if(!type.length||!now.length)return nil;
  NSMutableDictionary *event=[@{@"type":type,@"timestamp":now} mutableCopy];
  if(![type isEqualToString:@"radioStarted"]){if(!trackID.length)return nil;event[@"trackId"]=trackID;}
  if([type isEqualToString:@"trackFinished"]||[type isEqualToString:@"skip"]){if(!(total>0&&total<86400&&duration>0&&duration<86400))return nil;event[@"totalPlayedSeconds"]=@(total);if([type isEqualToString:@"trackFinished"])event[@"trackLengthSeconds"]=@(duration);}
  NSMutableDictionary *body=[@{@"event":event} mutableCopy];if(batch.length)body[@"batchId"]=batch;
  if([type isEqualToString:@"radioStarted"])body[@"from"]=@"lunavo-ios";return body;
}

// MarshalX /plays ignores response body and succeeds on a completed HTTP request.
// This does not prove that the follow-up music-history item is already visible.
static BOOL listeningReportAccepted(NSInteger response,NSString *error){return response>=200&&response<300&&!error.length;}
