#import "Audio.h"
#import <LunavoPrivateConfig.h>
#import "LyricRoute.h"
#import "ReleaseVersion.h"
#import "LyricTiming.h"
#import "LyricWordTiming.h"
#import "Platform.h"
#import "Visual.h"
#import "SystemVolume.h"
#import "PlaybackQuality.h"
#import "AudioInterruption.h"
#import "MiniMotion.h"
#import "ThemeTransition.h"
#import "S3Policy.h"
#import "TrackMenu.h"
#import "WaveHistory.h"
#import "ListeningClock.h"
#define F(...) [NSString stringWithFormat:__VA_ARGS__]
#define R(a, b, c, d) ((CGRect){{a, b}, {c, d}})
#define DEF [NSUserDefaults standardUserDefaults]
static TrackRepeatMode currentRepeatMode(void){
  id stored=[DEF objectForKey:@"repeat.mode"];
  return trackRepeatMode(stored?[stored integerValue]:-1,[DEF boolForKey:@"repeat"]);
}
static BOOL losslessPreferred(void){
  return playbackLosslessPreference([DEF objectForKey:@"lossless"]!=nil,[DEF boolForKey:@"lossless"]);
}
static BOOL fckCensorEnabled(void){
  NSString *key=@"fckCensor.v3";
  return s3EnabledPreference([DEF objectForKey:key]!=nil,[DEF boolForKey:key]);
}
// Only the CI Simulator binary can suppress all outbound requests and remote playback.
#ifdef LUNAVO_CI_OFFLINE
#if !TARGET_OS_SIMULATOR
#error LUNAVO_CI_OFFLINE is restricted to Simulator builds.
#endif
#define LUNAVO_NETWORK_ENABLED 0
#else
#define LUNAVO_NETWORK_ENABLED 1
#endif
#define TAP 64
#define CHANGE 4096
#define KEY(x) ((__bridge id)(x))
#define ACCOUNT                                                                \
  KEY(kSecClass)                                                               \
      : KEY(kSecClassGenericPassword), KEY(kSecAttrService)                    \
      : @"com.vsevolodezz.lunavo", KEY(kSecAttrAccount) : @"music"
static NSString *readAccount(void) {
  if ([DEF boolForKey:@"account.skipRestore"]) return nil;
  CFTypeRef value = 0;
  NSDictionary *q = @{ACCOUNT, KEY(kSecReturnData) : KEY(kCFBooleanTrue)};
  if (SecItemCopyMatching((__bridge CFDictionaryRef)q, &value) || !value)
    return nil;
  return [[NSString alloc] initWithData:(__bridge_transfer NSData *)value
                               encoding:4];
}
static BOOL saveAccount(NSString *s) {
  NSDictionary *q = @{ACCOUNT};
  if (!s.length) {
    // Don't restore a logged-out session if Keychain is temporarily locked.
    [DEF setBool:1 forKey:@"account.skipRestore"];
    int status = SecItemDelete((__bridge CFDictionaryRef)q);
    return status == 0 || status == -25300; // errSecItemNotFound
  }
  NSDictionary *update = @{KEY(kSecValueData): [s dataUsingEncoding:4]};
  int status = SecItemUpdate((__bridge CFDictionaryRef)q, (__bridge CFDictionaryRef)update);
  if (status == 0) { [DEF setBool:0 forKey:@"account.skipRestore"]; return 1; }
  [DEF setBool:1 forKey:@"account.skipRestore"];
  if (status != -25300) return 0;
  NSDictionary *entry = @{
    ACCOUNT,
    KEY(kSecValueData) : [s dataUsingEncoding:4],
    KEY(kSecAttrAccessible) : KEY(kSecAttrAccessibleWhenUnlockedThisDeviceOnly)
  };
  BOOL saved = SecItemAdd((__bridge CFDictionaryRef)entry, 0) == 0;
  if (saved) [DEF setBool:0 forKey:@"account.skipRestore"];
  return saved;
}
static NSString *str(id x);
static id get(id obj,NSString *key);
#import "SaynexCatalog.h"
#import "MaterialTheme.h"
#import "LunavoStyle.h"
#import "CoverDecoder.h"
static NSInteger visualScheme;
static int visualAccent=LunavoBrandSeed;
static UIColor *rgb(int c) {
  c=lunavoResolveColor(materialRoles,c);
  return [UIColor colorWithRed:(c>>16)/255. green:((c>>8)&255)/255. blue:(c&255)/255. alpha:1];
}
static NSString *str(id x) {
  return
      [x isKindOfClass:[NSString class]] || [x isKindOfClass:[NSNumber class]]
          ? [x description]
          : @"";
}
static NSArray *arr(id x) {
  return [x isKindOfClass:[NSArray class]] ? x : nil;
}
static id get(id obj, NSString *key) {
  return [obj isKindOfClass:[NSDictionary class]]
             ? [(NSDictionary *)obj objectForKeyedSubscript:key]
             : nil;
}
#import "CoverArtworkURL.h"
static NSString *artSource(id row) { return coverMetadataSource(row); }
static NSString *artURL(id row, NSString *size) {
  return coverVariantURL(artSource(row),size);
}
static NSString *sid(id row) {
  return [[str(get(row, @"id")) componentsSeparatedByString:@":"] firstObject];
}
static NSString *artists(id row) {
  NSArray *a = arr(get(row, @"artists"));
  NSMutableArray *names = [NSMutableArray new];
  for (NSUInteger i = 0; i < a.count; i++)
    [names addObject:str(get(a[i], @"name"))];
  return !names.count && get(row, @"local") ? @"Сохранённые" : [names componentsJoinedByString:@", "];
}
static NSString *savedFolder(void) { return [NSHomeDirectory() stringByAppendingString:@"/Library/Application Support/LunavoSaved"]; }
static NSString *savedPath(NSString *name) { return F(@"%@/%@",savedFolder(),name); }
static BOOL regularFile(NSString *path) {
  if(!path.length)return 0;
  NSDictionary *a = [[NSFileManager defaultManager] attributesOfItemAtPath:path error:0];
  return [a[NSFileType] isEqualToString:NSFileTypeRegular];
}
static NSString *savedItemPath(id entry){
  NSString *tid=sid(entry),*name=str(get(entry,@"savedFile"));
  if(!s3SavedFilename(s3ASCII(tid),s3ASCII(name)))return nil;
  NSString *path=savedPath(name);
  return regularFile(path)?path:nil;
}
static NSString *trimText(NSString *s) {
  return
      [s stringByTrimmingCharactersInSet:[NSCharacterSet
                                             whitespaceAndNewlineCharacterSet]];
}
static NSString *matchKey(NSString *s) {
  NSString *key = trimText(s).lowercaseString;
  key = [key stringByReplacingOccurrencesOfString:@"ё" withString:@"е"];
  key = [key stringByReplacingOccurrencesOfString:@"’" withString:@"'"];
  return [key stringByReplacingOccurrencesOfString:@"  " withString:@" "];
}
static BOOL artistMatches(NSString *value, NSString *artist, NSString *all) {
  NSString *v = matchKey(value), *key = matchKey(artist);
  if ([v isEqualToString:key] || [v isEqualToString:matchKey(all)])
    return 1;
  NSArray *separators = @[ @", ", @" & ", @" feat. ", @" ft. ", @" x " ];
  for (NSUInteger i = 0; i < separators.count; i++)
    if ([v hasPrefix:[key stringByAppendingString:separators[i]]])
      return 1;
  return 0;
}
static BOOL stampOK(NSString *s, BOOL secondsPart) {
  NSUInteger count = s.length;
  if (!count || count > 8)
    return 0;
  unsigned short buf[8] = {0};
  for (NSUInteger i = 0; i < count; i++)
    buf[i] = [s characterAtIndex:i];
  return validStamp(buf, (unsigned)count, secondsPart);
}
static BOOL lyricHasTimedMarkup(NSString *raw){
  NSArray *rows=[raw componentsSeparatedByString:@"\n"];
  for(NSUInteger i=0;i<rows.count;i++){
    NSArray *p=[trimText(rows[i]) componentsSeparatedByString:@"]"];
    if(p.count<2||![p[0] hasPrefix:@"["])continue;
    NSArray *t=[[p[0] substringFromIndex:1] componentsSeparatedByString:@":"];
    if(t.count==2&&stampOK(t[0],0)&&stampOK(t[1],1)&&[t[1] doubleValue]<60)return 1;
  }
  return 0;
}
static NSString *esc(NSString *s) {
  return [s stringByAddingPercentEncodingWithAllowedCharacters:
                [NSCharacterSet alphanumericCharacterSet]];
}
#import "ExtraLyricSources.h"
static NSString *signData(NSString *s, NSString *key) {
  NSData *k = [key dataUsingEncoding:4], *d = [s dataUsingEncoding:4];
  unsigned char bytes[32];
  CCHmac(2, k.bytes, k.length, d.bytes, d.length, bytes);
  return [[NSData dataWithBytes:bytes
                         length:32] base64EncodedStringWithOptions:0];
}
static BOOL https(NSString *s) { return [s hasPrefix:@"https://"]; }
static NSURLSessionDataTask *fetch(NSString *path, NSString *token,
                                   NSString *body, void (^done)(NSData *)) {
  BOOL api = [path hasPrefix:@"/"];
  NSURL *url = [NSURL URLWithString:api ? [@"https://api.music.yandex.net"
                                              stringByAppendingString:path]
                                        : path];
  if (!LUNAVO_NETWORK_ENABLED || !url || (!api && !https(path))) {
    done(nil);
    return nil;
  }
  NSMutableURLRequest *req = [NSMutableURLRequest requestWithURL:url];
  req.timeoutInterval = 15;
  if ([path hasPrefix:@"https://music.163.com/"]) {
    req.timeoutInterval = 5;
    [req setValue:@"https://music.163.com/" forHTTPHeaderField:@"Referer"];
  }
  if ([path hasPrefix:@"https://lrclib.net/"]) {
    req.timeoutInterval = 6;
    [req setValue:@"Lunavo iOS/0.4.2" forHTTPHeaderField:@"Lrclib-Client"];
  }
  if (api) {
    [req setValue:[path hasPrefix:@"/get-file-info"]
                      ? YM_SIGN_CLIENT
                      : YM_CLIENT
        forHTTPHeaderField:@"X-Yandex-Music-Client"];
    [req setValue:@"ru" forHTTPHeaderField:@"Accept-Language"];
    if (token.length)
      [req setValue:F(@"OAuth %@", token) forHTTPHeaderField:@"Authorization"];
  }
  if (body) {
    req.HTTPMethod = @"POST";
    req.HTTPBody = [body dataUsingEncoding:4];
    [req setValue:[body hasPrefix:@"{"] ? @"application/json"
                                        : @"application/x-www-form-urlencoded"
        forHTTPHeaderField:@"Content-Type"];
  }
  NSURLSessionDataTask *task = [[NSURLSession sharedSession]
      dataTaskWithRequest:req
        completionHandler:^(NSData *d, NSURLResponse *r, NSError *error) {
          NSInteger code = [(NSHTTPURLResponse *)r statusCode];
          [[NSOperationQueue mainQueue] addOperationWithBlock:^{
            BOOL pending =
                code == 400 &&
                [path isEqualToString:@"https://oauth.yandex.ru/token"];
            done(!error && ((code >= 200 && code < 300) || pending) ? d : nil);
          }];
        }];
  [task resume];
  return task;
}
static id json(NSData *d) {
  return d.length ? [NSJSONSerialization JSONObjectWithData:d options:0 error:0]
                  : nil;
}
static NSArray *savedIndex(void){
  NSString *path=savedPath(@"index.json");
  NSError *error=nil;
  NSDictionary *attrs=[[NSFileManager defaultManager] attributesOfItemAtPath:path error:&error];
  if(!attrs)return (error.code==4||error.code==260)?[NSArray new]:nil;
  if(!regularFile(path)||[attrs[NSFileSize] unsignedLongLongValue]>16*1024*1024)return nil;
  NSArray *entries=arr(json([NSData dataWithContentsOfURL:[NSURL fileURLWithPath:path]]));
  if(!entries)return nil;
  NSMutableSet *seen=[NSMutableSet new];
  NSMutableArray *available=[NSMutableArray new];
  for(NSUInteger i=0;i<entries.count;i++){
    NSString *tid=sid(entries[i]), *name=str(get(entries[i],@"savedFile"));
    if(!s3SavedFilename(s3ASCII(tid),s3ASCII(name))||[seen containsObject:tid])return nil;
    [seen addObject:tid];
    NSError *issue=nil;
    NSDictionary *file=[[NSFileManager defaultManager] attributesOfItemAtPath:savedPath(name) error:&issue];
    if(!file && (issue.code==4 || issue.code==260))continue; // one missing file must not hide the rest
    if(![file[NSFileType] isEqualToString:NSFileTypeRegular])return nil;
    [available addObject:entries[i]];
  }
  return available;
}
static BOOL writeSavedIndex(NSArray *entries){
  NSData *data=[NSJSONSerialization dataWithJSONObject:entries options:0 error:0];
  return data.length&&data.length<=16*1024*1024&&[data writeToFile:savedPath(@"index.json") options:1 error:0];
}
enum { MaxSavedAudio=100*1024*1024 };
@interface SavedDownload : NSObject <NSURLSessionDownloadDelegate> {
  BOOL rejected;
  void (^done)(NSString *,NSString *);
}
- (NSURLSessionDownloadTask *)start:(NSURL *)url completion:(void (^)(NSString *,NSString *))completion;
@end
@implementation SavedDownload
- (NSURLSessionDownloadTask *)start:(NSURL *)url completion:(void (^)(NSString *,NSString *))completion{
  if(!LUNAVO_NETWORK_ENABLED){completion(nil,nil);return nil;}
  done=completion;
  NSURLSessionConfiguration *cfg=[NSURLSessionConfiguration ephemeralSessionConfiguration];
  cfg.HTTPShouldSetCookies=0;cfg.HTTPCookieStorage=nil;cfg.URLCredentialStorage=nil;cfg.URLCache=nil;
  cfg.timeoutIntervalForRequest=20;cfg.timeoutIntervalForResource=180;
  NSURLSession *session=[NSURLSession sessionWithConfiguration:cfg delegate:self delegateQueue:[NSOperationQueue mainQueue]];
  NSMutableURLRequest *request=[NSMutableURLRequest requestWithURL:url];
  [request setValue:@"audio/*" forHTTPHeaderField:@"Accept"];
  NSURLSessionDownloadTask *task=[session downloadTaskWithRequest:(NSURLRequest *)request];
  [task resume];return task;
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
    completionHandler:(void (^)(NSURLRequest *))completionHandler{
  rejected=1;completionHandler(nil);
}
- (void)URLSession:(NSURLSession *)session downloadTask:(NSURLSessionDownloadTask *)task
    didWriteData:(long long)bytesWritten totalBytesWritten:(long long)total
    totalBytesExpectedToWrite:(long long)expected{
  if(total>MaxSavedAudio||expected>MaxSavedAudio){rejected=1;[task cancel];}
}
- (void)URLSession:(NSURLSession *)session downloadTask:(NSURLSessionDownloadTask *)task
    didFinishDownloadingToURL:(NSURL *)location{
  NSURLResponse *response=task.response;
  const char *ext=s3AudioExtension(s3ASCII(response.MIMEType.lowercaseString));
  unsigned long long bytes=[[[NSFileManager defaultManager] attributesOfItemAtPath:location.path error:0][NSFileSize] unsignedLongLongValue];
  NSFileHandle *handle=regularFile(location.path)?[NSFileHandle fileHandleForReadingAtPath:location.path]:nil;
  NSData *header=nil;
  @try {header=[handle readDataOfLength:12];[handle closeFile];} @catch(id exception) {header=nil;}
  BOOL ok=!rejected&&[response isKindOfClass:[NSHTTPURLResponse class]]&&
    [(NSHTTPURLResponse *)response statusCode]==200&&ext&&regularFile(location.path)&&bytes>0&&bytes<=MaxSavedAudio&&
    (response.expectedContentLength<0||(unsigned long long)response.expectedContentLength==bytes)&&s3AudioHeader(ext,header.bytes,header.length);
  void (^callback)(NSString *,NSString *)=done;done=nil;
  if(callback)callback(ok?location.path:nil,ok?F(@"%s",ext):nil);
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error{
  void (^callback)(NSString *,NSString *)=done;done=nil;
  [session finishTasksAndInvalidate];if(callback)callback(nil,nil);
}
@end
enum { MaxS3Manifest = 16*1024*1024, MaxS3Lyrics = 1024*1024 };
@interface S3CatalogRequest : NSObject <NSURLSessionDataDelegate> {
  NSMutableData *bytes;
  NSUInteger byteLimit,imageRedirects;
  BOOL accepted,textOnly,imageOnly,conditional;
  NSString *responseETag;
  NSInteger responseCode;
  void (^done)(NSData *,NSString *,BOOL);
}
- (NSURLSessionDataTask *)start:(NSURL *)url limit:(NSUInteger)limit accept:(NSString *)mime completion:(void (^)(NSData *))completion;
- (NSURLSessionDataTask *)start:(NSURL *)url limit:(NSUInteger)limit accept:(NSString *)mime checking:(NSString *)etag completion:(void (^)(NSData *,NSString *,BOOL))completion;
@end
@implementation S3CatalogRequest
- (NSURLSessionDataTask *)start:(NSURL *)url limit:(NSUInteger)limit accept:(NSString *)mime completion:(void (^)(NSData *))completion {
  return [self start:url limit:limit accept:mime checking:nil completion:^(NSData *data,NSString *tag,BOOL unchanged){completion(data);}];
}
- (NSURLSessionDataTask *)start:(NSURL *)url limit:(NSUInteger)limit accept:(NSString *)mime checking:(NSString *)etag completion:(void (^)(NSData *,NSString *,BOOL))completion {
  if(!LUNAVO_NETWORK_ENABLED){[[NSOperationQueue mainQueue] addOperationWithBlock:^{completion(nil,nil,0);}];return nil;}
  etag=unisonETagValue(etag);conditional=etag!=nil;
  done=completion;byteLimit=limit;textOnly=[mime isEqualToString:@"text/plain"];imageOnly=[mime isEqualToString:@"image/*"];
  bytes=[NSMutableData new];
  NSURLSessionConfiguration *cfg=[NSURLSessionConfiguration ephemeralSessionConfiguration];
  cfg.HTTPShouldSetCookies=0;
  cfg.HTTPCookieStorage=nil;
  cfg.URLCredentialStorage=nil;
  cfg.URLCache=nil;
  cfg.timeoutIntervalForRequest=7;
  cfg.timeoutIntervalForResource=8;
  NSURLSession *session=[NSURLSession sessionWithConfiguration:cfg delegate:self delegateQueue:[NSOperationQueue mainQueue]];
  NSMutableURLRequest *req=[NSMutableURLRequest requestWithURL:url];
  req.timeoutInterval=7;
  [req setValue:mime forHTTPHeaderField:@"Accept"];
  if(conditional)[req setValue:etag forHTTPHeaderField:@"If-None-Match"];
  if([mime isEqualToString:@"application/vnd.github+json"])[req setValue:@"Lunavo-iOS/0.4.2" forHTTPHeaderField:@"User-Agent"];
  NSURLSessionDataTask *task=[session dataTaskWithRequest:req];
  [task resume];
  return task;
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response
    newRequest:(NSURLRequest *)request completionHandler:(void (^)(NSURLRequest *))completionHandler {
  // Artwork only: tolerate a small safe CDN redirect chain without changing
  // manifest, text, update or audio request policies.
  if(imageOnly&&imageRedirects<2&&coverProviderURL(request.URL)){
    imageRedirects++;completionHandler(request);return;
  }
  completionHandler(nil);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
    didReceiveResponse:(NSURLResponse *)response
    completionHandler:(void (^)(NSURLSessionResponseDisposition))completionHandler {
  long long size=response.expectedContentLength;
  NSHTTPURLResponse *http=[response isKindOfClass:[NSHTTPURLResponse class]]?(NSHTTPURLResponse *)response:nil;
  responseCode=http.statusCode;
  responseETag=unisonETagValue([http valueForHTTPHeaderField:@"ETag"]);
  accepted=lyricNotModified(conditional,responseCode,1,0)||(responseCode==200 && (size<0||(unsigned long long)size<=byteLimit) &&
      (!textOnly||s3TextMIME(s3ASCII(response.MIMEType.lowercaseString)))&&
      (!imageOnly||[response.MIMEType.lowercaseString hasPrefix:@"image/"]));
  completionHandler(accepted ? NSURLSessionResponseAllow : NSURLSessionResponseCancel);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
  if(!accepted||data.length>byteLimit-bytes.length){
    accepted=0;[task cancel];return;
  }
  [bytes appendData:data];
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
  void (^callback)(NSData *,NSString *,BOOL)=done; done=nil;
  [session finishTasksAndInvalidate];
  if(callback)callback(!error&&accepted&&responseCode==200?bytes:nil,responseETag,lyricNotModified(conditional,responseCode,accepted,error!=nil));
}
@end
static NSTimer *visualTimer(double interval,void (^callback)(NSTimer *)) {
  NSTimer *timer=[NSTimer timerWithTimeInterval:interval repeats:1 block:callback];
  [[NSRunLoop mainRunLoop] addTimer:timer forMode:NSRunLoopCommonModes];return timer;
}
static double seconds(CMTime t) {return safeMediaSeconds(t.value,t.timescale,t.flags);}
static double itemSeconds(AVPlayer *p){AVPlayerItem *item=p?p.currentItem:nil;return item?seconds(item.duration):0;}
static NSString *clockText(double n) {
  long s = n > 0 && n < 864000 ? (long)n : 0;
  return F(@"%ld:%02ld", s / 60, s % 60);
}
static void rounded(UIView *v, double radius) {
  v.clipsToBounds = 1;
  v.layer.cornerRadius = radius;
}
static UILabel *label(UIView *p, CGRect frame, NSString *s, double size,
                      int color) {
  UILabel *l = [UILabel new];
  l.frame = frame;
  l.text = s;
  l.textColor = rgb(color);
  l.font = [UIFont systemFontOfSize:size weight:size >= 20 ? 0.6 : size>=16 ? 0.35 : 0.15];
  [p addSubview:l];
  return l;
}
static UIImageView *art(UIView *p, CGRect frame, UIImage *image,
                        double radius) {
  UIImageView *v = [UIImageView new];
  v.image = image;
  // Aspect-fill scales even a tiny placeholder UP to the full card.
  v.contentMode = UIViewContentModeScaleAspectFill;
  v.frame = frame;
  rounded(v, radius);
  [p addSubview:v];
  return v;
}
static void maskPlayerCover(UIView *view) {
  double side=view.bounds.size.width;
  UIBezierPath *path=[UIBezierPath bezierPath];
  for(int step=0;step<160;step++){
    double angle=step*(6.283185307179586/160), radius=side*(0.463+0.035*cos(8*angle));
    CGPoint point={side*.5+radius*cos(angle),side*.5+radius*sin(angle)};
    if(!step)[path moveToPoint:point]; else [path addLineToPoint:point];
  }
  [path closePath];
  CAShapeLayer *mask=[CAShapeLayer new]; mask.frame=view.bounds;
  mask.path=path.CGPath; view.layer.mask=mask;
}
// These decorative paths use UIKit only; no embedded fonts, images or render loop.
static void symbolView(UIView *parent, CGRect frame, NSString *symbol, int color) {
  UIImageView *v = art(parent, frame, [UIImage systemImageNamed:symbol], 0);
  v.contentMode = UIViewContentModeScaleAspectFit;
  v.tintColor = rgb(color);
}
@interface LunavoLyricsGlyph : UIView
@end
@implementation LunavoLyricsGlyph
- (void)drawRect:(CGRect)dirty {
  // Shared lyrics motif: a page with a folded corner and three text lines.
  double s=self.bounds.size.width/24;
  [self.tintColor setStroke];
  UIBezierPath *path=[UIBezierPath bezierPath];path.lineWidth=1.8*s;path.lineCapStyle=path.lineJoinStyle=1;
  [path moveToPoint:(CGPoint){5*s,3*s}];[path addLineToPoint:(CGPoint){14*s,3*s}];
  [path addLineToPoint:(CGPoint){19*s,8*s}];[path addLineToPoint:(CGPoint){19*s,21*s}];
  [path addLineToPoint:(CGPoint){5*s,21*s}];[path closePath];
  [path moveToPoint:(CGPoint){14*s,3*s}];[path addLineToPoint:(CGPoint){14*s,8*s}];
  [path addLineToPoint:(CGPoint){19*s,8*s}];
  for(int i=0;i<3;i++){
    double y=(11+3*i)*s;[path moveToPoint:(CGPoint){8*s,y}];[path addLineToPoint:(CGPoint){(i==2?13:16)*s,y}];
  }
  [path stroke];
}
@end
static void lyricsGlyph(UIView *parent,CGRect frame,int color){
  LunavoLyricsGlyph *v=[LunavoLyricsGlyph new];v.frame=frame;v.tintColor=rgb(color);
  v.opaque=0;v.userInteractionEnabled=0;v.isAccessibilityElement=0;[parent addSubview:v];
}
static UIImage *controlImage(NSString *name,double height){
  double point=height*.46;
  if(point>34)point=34;
  if(point<18)point=18;
  return [UIImage systemImageNamed:name withConfiguration:
    [UIImageSymbolConfiguration configurationWithPointSize:point weight:5]];
}
static UIImage *editorialControlImage(NSString *name,double height){
  return [UIImage systemImageNamed:name withConfiguration:
    [UIImageSymbolConfiguration configurationWithPointSize:height>=56?24:19 weight:4]];
}

static UIColor *visualColor(int color,double alpha);
#import "DialogUI.h"
#import "TrackMenuUI.h"
@interface LunavoWaveHalo : UIView
@end
@implementation LunavoWaveHalo
- (void)drawRect:(CGRect)dirty {
  double w=self.bounds.size.width,h=self.bounds.size.height;
  WaveLayout g=waveLayout(w);
  if(w<100)return;
  for(int ring=0;ring<3;ring++){
    UIBezierPath *path=[UIBezierPath bezierPath];path.lineWidth=ring==1?2:1;
    double radius=g.radius*(.60+.13*ring);
    for(int step=0;step<=120;step++){
      double a=step*6.28318530718/120;
      double r=radius*(1+.045*cos(6*a+ring*.5));
      CGPoint point={w*.5+r*cos(a),h*.5+r*sin(a)};
      if(!step)[path moveToPoint:point];else [path addLineToPoint:point];
    }
    [path closePath];
    [rgb(ring==1?LunavoSecondaryPanel:LunavoRaisedPanel) setStroke];[path stroke];
  }
}
@end
#import "PlaybackVisuals.h"
@interface LunavoRibbon : UIView
@property double fraction,phase,leftInset,rightInset;
@property BOOL large,playing,editorial;
@end
@implementation LunavoRibbon
- (void)drawRect:(CGRect)dirty {
  double w=self.bounds.size.width,h=self.bounds.size.height;
  double x0=self.large?self.leftInset:2,x1=w-(self.large?self.rightInset:2),cy=h/2;
  if(x1<=x0)return;
  double end=x0+(x1-x0)*visualClamp(self.fraction,0,1),gap=self.large?5:3;
  UIBezierPath *rest=[UIBezierPath bezierPath];rest.lineWidth=self.editorial?1.5:self.large?3:2;
  rest.lineCapStyle=1;
  double restStart=end>x0?end+gap:x0;
  if(restStart<x1){
    [rest moveToPoint:(CGPoint){restStart,cy}];[rest addLineToPoint:(CGPoint){x1,cy}];
    [visualColor(visualAccent,.34) setStroke];[rest stroke];
  }
  if(end>x0){
    UIBezierPath *played=[UIBezierPath bezierPath];played.lineWidth=self.editorial?2:self.large?3:2.5;
    played.lineCapStyle=played.lineJoinStyle=1;
    double amp=self.editorial?2:self.large?2.6:1.9,phase=self.playing?self.phase:0;
    double frequency=self.editorial?.105:.32;
    [played moveToPoint:(CGPoint){x0,cy+amp*sin(-phase)}];
    for(double x=x0+1;x<end;x+=1)
      [played addLineToPoint:(CGPoint){x,cy+amp*sin((x-x0)*frequency-phase)}];
    [played addLineToPoint:(CGPoint){end,cy+amp*sin((end-x0)*frequency-phase)}];
    [visualColor(visualAccent,1) setStroke];[played stroke];
  }
}
@end
@interface LunavoLyricsLoader : UIView
@property double phase;
@end
@implementation LunavoLyricsLoader
- (void)drawRect:(CGRect)dirty {
  double w=self.bounds.size.width,h=self.bounds.size.height;
  UIBezierPath *path=[UIBezierPath bezierPath];
  for(int step=0;step<96;step++){
    double a=6.28318530718*step/96, x,y;
    lyricBlobPoint(a,self.phase,&x,&y);
    CGPoint point={w*.5+x,h*.5+y};
    if(!step)[path moveToPoint:point];else [path addLineToPoint:point];
  }
  [path closePath];[rgb(LunavoAccent) setFill];[path fill];
}
@end
enum { Home, Search, Likes, Queue, Prefs, Now, Lyrics, Collection, Recordings, PlaylistSongs, Services };
enum { ServiceRooms=1, ServiceRoom, ServiceHistory=4, ServiceArtists, ServiceAlbums, ServiceRecommendations, ServiceSimilarTracks, ServiceSimilarArtists, ServiceDislikedArtists };
enum { RoomCreate=1,RoomEnter,RoomExit,RoomRename,RoomPlay };

@interface Player
    : UIViewController <UITextFieldDelegate,UIGestureRecognizerDelegate,UIDocumentPickerDelegate> {
  NSUInteger queueOffset, recordingOffset, playlistOffset;
  NSInteger page, previous, index, epoch, request, activeLine;
  PlayerReturnScroll playerReturnScroll;
  double width, height, top, bottom, legacyVolumeGain;
  BOOL volumeNoticePresented;
  NSInteger remoteSecond;double remoteRate;
  NSArray *recordings;
  NSString *localPlaybackPath;
  NSString *updateVersion;
  NSURLSessionDataTask *updateTask;
  long updateLastCheck;double updateLastElapsed;
  IOSReleaseVersion installedUpdateVersion;BOOL updateVersionValid;
  UIView *updateBanner;
  NSString *resumeID;
  BOOL playedCurrent;
  NSString *token, *uid, *message, *query, *waveID;
  NSArray *rows, *queue, *lines, *times,*lyricInlineRows;
  __weak NSArray *lyricInlineLines,*lyricInlineTimes;
  NSData *wordPaintSpans;
  NSInteger wordPaintLine,lastPaintCurrent,lastPaintCompleted;
  NSMutableArray *likes, *likeActions;NSArray *likesViewRows;NSUInteger likesOffset;NSString *likesLoadNote;BOOL likesIDsFresh;
  NSArray *menuPins,*menuDisliked;
  BOOL menuPinsFresh,menuPinsLoading,menuPinWriting,menuDislikesLoading,menuPlaylistBusy;
  NSMutableArray *menuPlaylistJobs,*menuDeletedPlaylistKinds;
  NSInteger menuPinRevision;
  BOOL readingLikes, writingLike;
  NSArray *favoriteIDs,*favoriteRefs;
  NSDictionary *track;
  UIImage *cover, *logo, *backdropCover,*highResCover;
  NSString *highResPath;NSInteger coverGeneration;double highResRetryAt;
  unsigned highResTarget;BOOL highResBusy,highResDecoded;

  NSURLSessionDataTask *highResTask;NSOperationQueue *coverDecodeQueue;
  int coverSeed,customSeed;
  BOOL accentFromCover;NSInteger themeMode;
  UIView *themeOverlay,*themeBackground;CALayer *themeMask;NSTimer *themeClock;
  double themeElapsed,themeLast,themeSeed;CGPoint themeOrigin;NSInteger themeKind,themeDirection,themeBackgroundDepth;
  NSInteger visualTransition,visualBackdrop,visualDirection;
  double visualBlur,visualDrift,visualPhase,lastVisualTick,pulseAverage,pulseScale,lastMeterTick;
  NSInteger lastMeterSerial;
  BOOL visualSpin,visualPulse,visualAtmosphere;
  NSTimer *visualClock;
  LunavoBackdrop *backdrop;
  UIView *coverShell;
  LunavoCoverFrame *coverFrame;
  LunavoRibbon *seekRibbon;
  UIButton *activeNav;
  MPMediaItemArtwork *artwork;
  NSString *lyricsSource;
  NSDictionary *extraLyricCredits;
  NSString *unisonETag,*unisonQuery;double unisonCheckedAt;
  NSInteger lyricGeneration, lyricMode;
  BOOL sourceFailure;
  LyricViewState lyricState;
  LunavoLyricsLoader *lyricsLoader;
  AVPlayer *player, *outgoing;
  BOOL blending, manualTail;
  double fadeLength;
  UILabel *fadeLabel;
  NSMutableArray *thumbs, *images;
  NSCache *imageCache;
  NSMutableSet *pendingThumbs;
  NSTimer *lyricsClock;
  NSMutableArray *lyricViews,*lyricJumpButtons;
  LunavoLyricColors lyricColors;
  UIFont *lyricIdleFont,*lyricActiveFont;
  UIView *lyricCreditsPanel;
  double lyricRowsStart,lyricRowsEnd;
  NSArray *displayedRows,*renderedLyricLines,*renderedLyricTimes;NSInteger renderedLyricEpoch;
  BOOL followAgain;
  double followAt, scrollStart, scrollFrom, scrollTo, scrollTime, lastPaint;
  NSInteger lastPaintLine;
  UIImageView *dockImage, *nowImage;
  UIScrollView *body;
  CGRect bodyDefaultFrame;
  BOOL headerStatusVisible;
  UIView *queueToastView;
  NSString *queueToastTitle,*queueToastTrack;
  double queueToastDeadline;
  UITextField *field;
  UISlider *progress;
  MPVolumeView *systemVolumeView;
  int systemVolumeAccent;
  UILabel *timerLabel, *durationLabel, *status,*miniSubtitle,*nowBadge;
  UIView *lyricFocusBar;
  CAGradientLayer *lyricEdgeMask;
  UILabel *visualValueLabels[2];
  UIButton *playButton, *waveButton,*miniOpenButton,*lyricsTrackMenuButton;
  UIView *miniDock,*miniViewport,*miniContent,*miniPreview,*miniOutgoingStage,*miniOutgoingContent,*cardMotionStage;
  id miniPreviewTrack;NSInteger miniPreviewStep;
  NSTimer *miniMotionClock;NSInteger miniMotionKind,miniMotionStep,miniPendingStep,miniPendingGeneration;
  double miniOffset,miniOpacity,miniDragStart,miniMotionFromOffset,miniMotionFromOpacity,miniMotionIncomingOpacity,miniMotionElapsed,miniMotionLast,miniPendingDeadline;
  BOOL miniDragging,miniPanIgnored;
  UIImageView *waveImage;
  UILabel *waveCaption;
  NSArray *waveGroups;
  BOOL filtersOpen, queuePanel;
  NSInteger filterGroup;
  double rowsTop,soundSettingsTop;
  LunavoRibbon *ribbon;
  NSURLSessionDataTask *waveRequest;BOOL wavePreparing;
  NSArray *waveSeeds;
  WaveHistory waveHistory,roomWaveHistory,waveActualHeard;
  NSArray *waveCloudIDs;double waveCloudAt;
  ListeningClock listeningClock;NSDictionary *listeningIdentity;AVPlayer *listeningPlayer;double listeningDuration;
  NSInteger listeningAccount,listeningEpoch,listeningPlaybackOwner,listeningSeekGeneration,listeningSendGeneration;BOOL listeningSeeking,listeningSending;
  NSMutableArray *listeningJobs;NSMutableSet *listeningRadioStarted;NSInteger historyReportPending,historyReportState,historyReportCode;NSDictionary *historyObserved;NSString *historyReportedTrack,*historyReportedPlay;NSInteger historyBaseline,historyProof,listeningEpisodeBaseline;NSUInteger historyAckRevision;double historyAckPlayed,historyAckDuration;BOOL historyReplacementHeard;ListeningSource listeningSourceKind;
#ifdef LUNAVO_CI_OFFLINE
  BOOL previewSetup;NSArray *previewRoomResponse;NSDictionary *previewRoomDetails;
#endif
  NSInteger renderedPage, waveAdvance;
  BOOL renderedQueuePanel;
  double searchParentOffset;
  NSTimer *ticker;
  BOOL replaced, loading, wantsPlay;
  AudioInterruption audioInterruption;double unexpectedlyPausedAt;
  NSString *interruptionPreviousMessage;
  NSURLSessionDataTask *streamTask, *lyricsTask, *imageTask;
  NSURLSessionDataTask *authTask, *s3Task;
  NSString *s3Message, *saveID, *s3LyricsMessage;
  NSDictionary *s3Entries,*s3TextEntries;
  NSURL *s3LyricsURL,*s3MediaURL,*saveURL,*s3AutoLyricsURL;
  NSInteger s3AutoLyricsEpoch,s3FallbackLyricsEpoch;
  NSURLSessionDownloadTask *saveTask;
  NSURLSessionDataTask *batchTask;
  NSArray *batchIDs;
  NSDictionary *batchMetadata;
  BOOL batchActive;
  NSInteger batchGeneration;
  NSUInteger batchIndex,batchTotal,batchSaved,batchAlready,batchUnavailable,batchFailed;
  NSString *batchMessage;
  UIButton *batchButton;
  UILabel *batchStatus;
  UISwitch *s3EnabledSwitch;
  BOOL s3LyricsLoading, s3Fresh, s3Waiting, s3Playback, savedIndexError;
  UILabel *s3Status;
  double s3RefreshAt;
  long s3PlaybackDeadline;
  NSString *userCode, *deviceCode, *accountName;
  NSInteger authEpoch, pollDelay;
  long deadline, nextPoll;
  BOOL waiting, authBusy;
  AVPlayerItem *pendingEQ;
  NSURL *pendingURL, *mixURL;
  long eqDeadline;
  BOOL mixReady;
  UIButton *curveButtons[4];
  UIButton *gainButtons[10];
  UISlider *eqSliders[10];
  BOOL eqRedrawPending;

  NSInteger serviceSection,serviceOrigin,serviceGeneration,servicePage;
  NSInteger roomPickerRequest;BOOL roomPickerLoading;
  BOOL serviceBusy,detailArtist,privateRoomTrack;
  HistoryRefreshClock historyRefresh;NSURLSessionDataTask *historyRequestTask;
  NSArray *serviceRows;
  id serviceRoom,servicePlaylist,detailEntity,serviceCoverPlaylist,serviceSubject;
  BOOL artistDislikeBusy,serviceOriginQueuePanel;NSArray *artistDislikeModels;

  NSString *serviceNext,*serviceError,*servicePlayingRoom,*serviceCreatedInviteID;
  UIDocumentPickerViewController *serviceCoverPicker;UIImage *servicePlaylistCover;NSURLSessionDataTask *serviceCoverArtTask;
  NSInteger serviceCoverAccount,serviceCoverSelection;BOOL serviceCoverBusy;
  NSInteger searchMode;
  NSArray *searchParent;
  NSString *detailName,*detailFocusID;
  NSArray *displayedPins,*playlistSongs;
  id activePlaylist;
  NSInteger playlistRequest;
  BOOL playlistLoading;
  NSString *playlistError;
  NSInteger restoreEpoch;
  double resumeSeconds;
}
- (void)draw;
- (NSString *)serviceTitle;
- (void)resetMusicServices;
- (void)refreshCloudHistory;
- (void)pauseCloudHistory;
- (double)serviceEntry:(double)y width:(double)w section:(NSInteger)section title:(NSString *)title;
- (double)drawMusicServices:(double)w;
- (void)serviceOpen:(UIButton *)b;
- (void)serviceLoad:(BOOL)append;
- (void)serviceFavoriteEntity;
- (void)openSimilarCatalog:(id)item artist:(BOOL)artist;
- (void)serviceArtistDislike:(id)artist;
- (void)similarDetailArtists;
- (void)dislikeDetailArtist;
- (BOOL)serviceOwnPlaylist:(id)list;
- (void)serviceRefreshPlaylistCover;
- (void)serviceChooseCover;
- (void)serviceClearCover;
- (void)serviceOpenSection:(NSInteger)section;
- (void)resetListening;
#ifdef LUNAVO_HISTORY_DIAGNOSTICS
- (NSString *)historyReportSummary;
#endif
- (void)historyReadbackFailed:(NSUInteger)requested;
- (void)rememberCloudHistory:(NSArray *)entries revision:(NSUInteger)requested;
- (void)finishListening:(ListeningEnd)end;
- (void)observeListening:(BOOL)finishing;
- (void)flushListening;
- (void)seekListening:(CMTime)target exact:(BOOL)exact;
#ifdef LUNAVO_CI_OFFLINE
- (void)previewRoomProof:(NSString *)scene root:(UIView *)view labels:(NSArray *)labels;
- (void)previewLibraryAudit;
#endif
- (void)removeRetiredHistoryForAccount:(NSString *)account;
- (void)serviceStartSeeds:(NSArray *)seeds room:(NSString *)room;
- (TrackRepeatMode)playbackRepeatMode;
- (void)start:(NSInteger)i;
- (void)tick;
- (BOOL)liked;
- (void)drainLikeActions;
- (void)serviceInvalidateCollection;
- (void)loadLikesLegacy;
- (double)drawLikesPager:(double)y width:(double)w;
- (void)pageLikes:(UIButton *)b;
- (void)loadLikes;
- (void)loadTrackMenuData;
- (void)resetTrackMenuData;
- (NSArray *)trackWavePins;
- (BOOL)trackWavePinned:(id)item;
- (void)setTrackWavePin:(id)item pinned:(BOOL)pin;
- (BOOL)trackDisliked:(id)item;
- (void)dislikeTrack:(id)item;
- (void)menuLoadOwnPlaylists:(void (^)(NSArray *, NSString *error))done;
- (void)menuLoadPlaylistTracks:(id)playlist completion:(void (^)(NSArray *tracks, NSString *error))done;
- (void)menuDeleteOwnPlaylist:(id)playlist completion:(void (^)(NSString *error))done;
- (void)menuAddTrack:(id)item toPlaylist:(id)playlist completion:(void (^)(NSString *error))done;
- (void)menuCreatePlaylist:(NSString *)title track:(id)item completion:(void (^)(NSString *error))done;
- (void)showTrackMenu:(id)item queueIndex:(NSInteger)rowIndex;
- (BOOL)isDisplayedRow:(UIButton *)button;
@end
static const int eqCurves[][10] = {LUNAVO_BALANCED_BASS,
                                   {-4, -3, -2, 0, 2, 4, 4, 2, 0, -1},
                                   {4, 3, 1, -1, -2, 0, 2, 3, 4, 3},
                                   {5, 4, 2, 0, -2, -1, 1, 2, 4, 5}};
#import "TrackActionsModel.h"
#import "MusicServicesModel.h"
#import "ListeningModel.h"
@implementation Player
- (void)viewDidLoad {
  [super viewDidLoad];
  AVAudioSession *audioSession=[AVAudioSession sharedInstance];
  NSNotificationCenter *audioEvents=[NSNotificationCenter defaultCenter];
  [audioEvents addObserver:self selector:@selector(audioInterrupted:) name:AVAudioSessionInterruptionNotification object:audioSession];
  [audioEvents addObserver:self selector:@selector(audioRouteChanged:) name:AVAudioSessionRouteChangeNotification object:audioSession];
  [audioEvents addObserver:self selector:@selector(audioServicesReset:) name:AVAudioSessionMediaServicesWereResetNotification object:audioSession];
  eqEnabled = [DEF boolForKey:@"eqEnabled"];
  int storedBands[10]; unsigned presentBands=0;
  for (int j = 0; j < 10; j++) {
    NSString *stored=[DEF stringForKey:F(@"band%d", j)];
    storedBands[j]=(int)stored.integerValue;
    if ([stored isEqualToString:F(@"%d",storedBands[j])]) presentBands|=1u<<j;
  }
  if (![DEF boolForKey:@"eq.bass.v2"]) {
    if (migrateLegacyBass(storedBands,presentBands,0))
      for (int j=0;j<10;j++) [DEF setObject:F(@"%d",storedBands[j]) forKey:F(@"band%d",j)];
    [DEF setBool:1 forKey:@"eq.bass.v2"];
  }
  for (int j=0;j<10;j++) levels[j]=eqClampGain(storedBands[j]);
  filterGroup = -1;
  // Existing stored on/off choices take precedence over the new default.
  [self readRecordings];
  searchMode = 3;
  self.view.backgroundColor = rgb(LunavoCanvas);
  imageCache = [NSCache new];
  imageCache.totalCostLimit = 24 * 1024 * 1024;
  imageCache.countLimit = 240;
  pendingThumbs = [NSMutableSet new];
  logo = [UIImage imageNamed:@"Icon180.png"];
  index = -1;
  visualScheme=(NSInteger)visualClamp([DEF stringForKey:@"visual.scheme"].integerValue,0,6);
  visualTransition=(NSInteger)visualClamp([DEF stringForKey:@"visual.transition"].integerValue,0,3);
  visualBackdrop=(NSInteger)visualClamp([DEF stringForKey:@"visual.backdrop"].integerValue,0,3);
  visualBlur=[DEF stringForKey:@"visual.blur"]?visualClamp([DEF stringForKey:@"visual.blur"].doubleValue,0,1):1;
  visualDrift=[DEF stringForKey:@"visual.drift"]?visualClamp([DEF stringForKey:@"visual.drift"].doubleValue,0,1):.5;
  visualSpin=[DEF stringForKey:@"visual.spin"]?[DEF stringForKey:@"visual.spin"].integerValue!=0:1;
  visualPulse=[DEF stringForKey:@"visual.pulse"]?[DEF stringForKey:@"visual.pulse"].integerValue!=0:1;
  visualAtmosphere=[DEF stringForKey:@"visual.atmosphere"]?[DEF stringForKey:@"visual.atmosphere"].integerValue!=0:1;
  themeMode=[DEF stringForKey:@"visual.theme"]?[DEF stringForKey:@"visual.theme"].integerValue:2;
  if(themeMode<0||themeMode>2)themeMode=2;
  accentFromCover=[DEF stringForKey:@"visual.fromCover"]?[DEF stringForKey:@"visual.fromCover"].integerValue!=0:0;
  customSeed=[DEF stringForKey:@"visual.seed"]?(int)[DEF stringForKey:@"visual.seed"].integerValue:LunavoBrandSeed;
  if(customSeed<0||customSeed>0xffffff)customSeed=LunavoBrandSeed;
  self.overrideUserInterfaceStyle=themeMode==0?0:themeMode==1?1:2;
  [self refreshMaterial];pulseScale=1;
  fadeLength = [DEF stringForKey:@"fade"].doubleValue;
  NSString *priorVolume=[DEF stringForKey:@"volume"];
  legacyVolumeGain=systemVolumeLegacyGain([DEF boolForKey:@"volume.system.v1"],
      [DEF objectForKey:@"volume"]!=nil,priorVolume.doubleValue);
  if(legacyVolumeGain>=1)[DEF setBool:1 forKey:@"volume.system.v1"];
  likes = [NSMutableArray new]; likeActions = [NSMutableArray new];
  message = @"Войдите в аккаунт в настройках";
  lyricState=LyricIdle;
  __weak Player *weak = self;
  ticker = [NSTimer scheduledTimerWithTimeInterval:0.25
                                           repeats:1
                                             block:^(NSTimer *t) {
                                               if (!weak)
                                                 [t invalidate];
                                               else
                                                 [weak tick];
                                             }];
#ifdef LUNAVO_CI_OFFLINE
  // Only an explicitly requested offline Simulator run gets demo media.
  NSArray *args=NSProcessInfo.processInfo.arguments;
  if([args containsObject:@"-LunavoPreviewNow"]||[args containsObject:@"-LunavoPreviewLyrics"]||
      [args containsObject:@"-LunavoPreviewLyricsEarly"]||[args containsObject:@"-LunavoPreviewLyricsPlain"]||
      [args containsObject:@"-LunavoPreviewProfile"]||[args containsObject:@"-LunavoPreviewRooms"]||[args containsObject:@"-LunavoPreviewRoomDetail"]){
    NSURL *file=[NSBundle.mainBundle URLForResource:@"LunavoPreviewSilence" withExtension:@"wav"];
    NSCAssert(file,@"Missing Simulator-only silent fixture");
    track=@{@"id":@"preview-01",@"title":@"После дождя",@"artists":@[@{@"name":@"Северный свет"}],@"durationMs":@228000};
    uid=([args containsObject:@"-LunavoPreviewRooms"]||[args containsObject:@"-LunavoPreviewRoomDetail"])?@"4242":@"synthetic";queue=@[track];index=0;message=@"";localPlaybackPath=file.path;replaced=1;
    UIImage *fixture=[UIImage imageNamed:@"PreviewCover.png"]?:logo;
    highResCover=fixture;[self updateCoverImage:fixture];
    player=[AVPlayer playerWithURL:file];player.muted=YES;
    lines=@[@"Стихает дождь на мостовой",@"В витринах тёплый, жёлтый свет",@"И город снова дышит светом",@"Там, где растаял шум дождя",@"Останется лишь этот вечер"];
    times=@[@18,@45,@78,@109,@137];lyricState=LyricFound;
    if([args containsObject:@"-LunavoPreviewLyrics"]){
      [self parseLyrics:@"[00:18.00]Стихает дождь на мостовой\n[00:45.00]В витринах тёплый, жёлтый свет\n[01:18.00]<01:18.00>И <01:18.70>город <01:19.40>снова <01:20.20>дышит <01:21.10>светом<01:22.00>\n[01:49.00]Там, где растаял шум дождя\n[02:17.00]Останется лишь этот вечер"];
      NSCAssert(lyricInlineRows.count==lines.count&&[lyricInlineRows[2] length]>0,@"Simulator enhanced LRC fixture was not parsed");
    }
    if([args containsObject:@"-LunavoPreviewLyricsPlain"]){times=nil;lines=[lines arrayByAddingObjectsFromArray:lines];}
    long fixtureTime=[args containsObject:@"-LunavoPreviewLyricsEarly"]?19:[args containsObject:@"-LunavoPreviewLyrics"]?79:81;
    [player seekToTime:(CMTime){fixtureTime,1,1,0} toleranceBefore:(CMTime){0,1,1,0} toleranceAfter:(CMTime){0,1,1,0}];
    return;
  }
#endif
  [self removeRetiredHistoryForAccount:nil];
  updateLastCheck=[DEF stringForKey:@"update.iOS.lastCheck"].integerValue;
  NSString *known=[DEF stringForKey:@"update.iOS.version"],*installed=str([[NSBundle mainBundle] objectForInfoDictionaryKey:@"CFBundleShortVersionString"]);
  IOSReleaseVersion cached;updateVersionValid=iosReleaseVersionString(installed.UTF8String,&installedUpdateVersion);
  if(updateVersionValid&&iosReleaseVersionString(known.UTF8String,&cached)&&iosReleaseNewer(cached,installedUpdateVersion))updateVersion=known;
  [self checkForUpdate];
  [self configureWave:nil];
  NSString *saved = readAccount();
  if (saved.length)
    [self authenticate:saved remember:0];
}
- (void)viewDidAppear:(BOOL)animated {
  [super viewDidAppear:animated];
#ifdef LUNAVO_CI_OFFLINE
  NSArray *args=NSProcessInfo.processInfo.arguments;
  if([args containsObject:@"-LunavoPreviewNow"]||[args containsObject:@"-LunavoPreviewLyrics"]||
      [args containsObject:@"-LunavoPreviewLyricsEarly"]||[args containsObject:@"-LunavoPreviewLyricsPlain"]||
      [args containsObject:@"-LunavoPreviewProfile"]||[args containsObject:@"-LunavoPreviewRooms"]||[args containsObject:@"-LunavoPreviewRoomDetail"]){
    if(previewSetup)return;previewSetup=1;
    [self open];
    // This offline-only path exercises the same production draw and panel
    // transitions, without inspecting the private native slider or its value.
    MPVolumeView *volume=systemVolumeView;
    NSCAssert(volume&&volume.superview==self.view&&!volume.hidden,@"Missing Simulator preview volume control");
    [self draw];[self applyPlaybackColors];[self draw];
    NSCAssert(systemVolumeView==volume&&volume.superview==self.view&&!volume.hidden,@"System volume view replaced during player redraw");
    [self go:Lyrics];
    NSCAssert(systemVolumeView==volume&&volume.superview==self.view&&volume.hidden,@"Volume view left visible or replaced in lyrics");
    [self go:Now];
    NSCAssert(systemVolumeView==volume&&volume.superview==self.view&&!volume.hidden,@"Volume view replaced on player return");
    if([args containsObject:@"-LunavoPreviewProfile"]){[self go:Prefs];}
    else if([args containsObject:@"-LunavoPreviewRooms"]||[args containsObject:@"-LunavoPreviewRoomDetail"]){
      NSDictionary *room=@{@"id":@"fixture-room-123",@"name":@"Вечерняя волна",@"status":@"ENABLED",@"owner":@{@"uid":uid,@"name":@"Тестовый владелец",@"status":@"ACTIVE"},@"members":@[@{@"uid":uid,@"name":@"Тестовый владелец",@"status":@"ACTIVE"},@{@"uid":@"12345",@"name":@"Анна",@"status":@"ACTIVE"}],@"wave":@{@"seeds":@[@"fixture:server-returned-room-seed"]}};
      NSCAssert(servicePlayableRoomSeeds(room,@"fixture-room-123",uid)!=nil,@"Preview room guard must recognize returned seed");
      if([args containsObject:@"-LunavoPreviewRoomDetail"]){[self previewLibraryAudit];serviceOrigin=Collection;serviceSection=ServiceRoom;serviceRoom=room;serviceRows=[NSArray new];[self go:Services];
        dispatch_after(dispatch_time(0,500000000),dispatch_get_main_queue(),^{NSCAssert(self->page==Services&&self->serviceSection==ServiceRoom,@"Wrong room management page");[self previewRoomProof:@"RoomDetail" root:self.view labels:@[@"Совместная волна",@"Вечерняя волна",@"Активна",@"Анна"]];});}
      else {[self go:Home];previewRoomResponse=@[@{@"id":@"fixture-room-123",@"name":@"Вечерняя волна",@"status":@"ENABLED"}];previewRoomDetails=@{@"fixture-room-123":room};NSCAssert(serviceRoomChoices(previewRoomResponse,uid).count==1,@"Sparse room summary must remain selectable");
        dispatch_after(dispatch_time(0,500000000),dispatch_get_main_queue(),^{[self chooseJointWave];});}
    }
    else if(![args containsObject:@"-LunavoPreviewNow"]){UIButton *tab=[UIButton new];tab.tag=Lyrics;[self panel:tab];}
    return;
  }
#endif
  [self maybeShowSystemVolumeNotice];
}
#ifdef LUNAVO_CI_OFFLINE
static BOOL previewHasLabel(UIView *root,NSString *expected){
  if(root.hidden||root.alpha<.01)return 0;
  if([root isKindOfClass:[UILabel class]]&&[((UILabel *)root).text isEqualToString:expected]&&root.bounds.size.width>0&&root.bounds.size.height>0)return 1;
  for(UIView *child in root.subviews)if(previewHasLabel(child,expected))return 1;return 0;
}
// Only the explicitly launched offline Simulator fixture uses this path.
// No requests or audio playback; check actual saved index, migration and the
// native views removed/retained by the user-facing history simplification.
- (void)previewLibraryAudit {
  NSCAssert([uid isEqualToString:@"4242"],@"Expected isolated library fixture account");
  LunavoTrackMenuController *menu=[LunavoTrackMenuController new];menu.collectionMode=1;
  [[menu playlistForm:0] assertPlaylistFormAndSave:@"Compact" width:320 height:285];
  [[menu playlistForm:0] assertPlaylistFormAndSave:@"Phone" width:393 height:680];
  NSFileManager *fm=[NSFileManager defaultManager];
  NSCAssert([fm createDirectoryAtPath:savedFolder() withIntermediateDirectories:YES attributes:nil error:0],@"Fixture saved folder unavailable");
  NSString *indexPath=savedPath(@"index.json");
  NSData *priorBytes=[NSData dataWithContentsOfURL:[NSURL fileURLWithPath:indexPath]];
  NSArray *prior=savedIndex();NSCAssert(prior!=nil,@"Fixture saved index malformed");
  NSString *fixtureID,*fixtureName,*fixturePath;
  do{fixtureID=F(@"%u",900000000u+arc4random_uniform(100000000));fixtureName=F(@"%@.wav",fixtureID);fixturePath=savedPath(fixtureName);}while([fm fileExistsAtPath:fixturePath]);
  NSData *wave=[NSData dataWithContentsOfURL:[[NSBundle mainBundle] URLForResource:@"LunavoPreviewSilence" withExtension:@"wav"]];
  NSCAssert(wave.length&&[wave writeToFile:fixturePath options:1 error:0],@"Fixture silent saved file unavailable");
  NSDictionary *saved=@{@"id":fixtureID,@"title":@"Тестовая сохранённая запись",@"artists":@[@{@"name":@"Тестовый исполнитель"}],@"savedFile":fixtureName,@"durationMs":@228000};
  NSMutableArray *newIndex=[prior mutableCopy];[newIndex addObject:saved];
  NSCAssert(writeSavedIndex(newIndex),@"Fixture saved index write failed");

  NSString *other=@"recent.v1.4243";id otherPrior=[DEF objectForKey:other];
  [DEF setObject:@[@"retired"] forKey:@"recent.v1.device"];[DEF setObject:@[@"retired"] forKey:@"recent.v1.4242"];[DEF setObject:@[@"retired"] forKey:@"waveHeard.v1.4242"];
  [DEF setObject:@[@"other account fixture"] forKey:other];
  [self removeRetiredHistoryForAccount:uid];
  NSCAssert(![DEF objectForKey:@"recent.v1.device"]&&![DEF objectForKey:@"recent.v1.4242"]&&![DEF objectForKey:@"waveHeard.v1.4242"]&&[[DEF objectForKey:other] isEqual:@[@"other account fixture"]],@"History migration touched the wrong account");
  if(otherPrior)[DEF setObject:otherPrior forKey:other];else [DEF removeObjectForKey:other];
  NSCAssert([savedIndex().lastObject isEqual:saved]&&regularFile(fixturePath),@"History migration damaged saved audio");

  [self readRecordings];[self go:Collection];
  NSCAssert(previewHasLabel(self.view,@"Мои плейлисты")&&previewHasLabel(self.view,@"Сохранённые")&&previewHasLabel(self.view,@"Совместная волна")&&!previewHasLabel(self.view,@"Совместные плейлисты")&&!previewHasLabel(self.view,@"На этом устройстве"),@"Collection controls do not match cloud-only history/room contract");
  [self go:Recordings];
  NSCAssert(previewHasLabel(self.view,@"Сохранённые из Lunavo · без интернета")&&previewHasLabel(self.view,@"Тестовая сохранённая запись")&&[self savedEntry:fixtureID],@"Saved recordings native view was lost");
  id demo=@{@"id":@"42001",@"title":@"Тестовый трек облачной истории",@"artists":@[@{@"name":@"Тестовый исполнитель"}],@"durationMs":@180000};
  activePlaylist=@{@"uid":uid,@"kind":@"12",@"title":@"Тестовый обычный плейлист"};
  playlistSongs=@[demo];playlistLoading=0;playlistError=nil;[self go:PlaylistSongs];
  NSCAssert(previewHasLabel(self.view,@"Тестовый обычный плейлист")&&previewHasLabel(self.view,@"Тестовый трек облачной истории")&&[self serviceOwnPlaylist:activePlaylist],@"Ordinary owned playlist native view was lost");

  serviceOrigin=Collection;serviceSection=ServiceHistory;serviceBusy=0;serviceError=nil;serviceRows=nil;[self go:Services];
  NSArray *cloud=serviceHistoryRows(@{@"historyTracks":@[@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"42001"},@"fullModel":demo}},@{@"type":@"track",@"data":@{@"itemId":@{@"trackId":@"42002"}}}]});
  NSCAssert(cloud.count==2,@"Cloud fixture parser failed");
  [self serviceHistoryFinish:cloud details:[NSDictionary new]];
  NSCAssert(previewHasLabel(self.view,@"История")&&previewHasLabel(self.view,@"Тестовый трек облачной истории")&&previewHasLabel(self.view,@"Трек не загружен")&&!previewHasLabel(self.view,@"На этом устройстве")&&!previewHasLabel(self.view,@"Обновить")&&!previewHasLabel(self.view,@"Совместные плейлисты"),@"Cloud-only history controls incorrect");
  id pending=@{@"id":@"fixture-pending",@"status":@"DRAFT",@"name":@"Новая совместная волна",@"owner":@{@"uid":uid,@"status":@"ACTIVE"}};
  serviceSection=ServiceRooms;serviceRows=@[@{@"pending":pending}];[self draw];[self.view layoutIfNeeded];
  NSCAssert(previewHasLabel(self.view,@"Ждём принятия приглашения")&&previewHasLabel(self.view,@"Скопировать ссылку")&&!previewHasLabel(self.view,@"Новая совместная волна"),@"Pending invite must not be a wave card");
  serviceSection=ServiceRoom;serviceRoom=pending;serviceRows=@[];[self draw];[self.view layoutIfNeeded];
  NSCAssert(previewHasLabel(self.view,@"Скопировать ссылку")&&!previewHasLabel(self.view,@"Запустить общую волну")&&!previewHasLabel(self.view,@"Переименовать"),@"Pending owner controls must be invitation-only");
  // Exercise the real details renderer and chooser row projection with
  // a confirmed room whose only other member has left, then unnamed membership.
  id owner=@{@"uid":uid,@"status":@"ACTIVE"};
  NSMutableDictionary *ready=[@{@"id":@"fixture-async",@"name":@"Тестовая волна",@"status":@"ENABLED",@"owner":owner,@"members":@[owner,@{@"uid":@"4343",@"name":@"Бывший участник",@"status":@"INACTIVE_EXIT"}],@"wave":@{@"seeds":@[@"fixture:async"]}} mutableCopy];
  NSArray *choices=serviceRoomChoices(@[ready],uid);
  id candidate=serviceRoomChoiceDetail(choices.firstObject,ready,uid);
  NSArray *rows=[self roomChooserRows:@[candidate]];
  NSCAssert(rows.count==1&&[get(rows.firstObject,@"action") integerValue]==MenuRoomPlay&&[get(rows.firstObject,@"title") isEqualToString:@"Тестовая волна"]&&![str(get(rows.firstObject,@"note")) length],@"No named partner must not gate a confirmed wave");
  serviceRoom=ready;[self draw];[self.view layoutIfNeeded];
  BOOL playEnabled=0;
  for(UIView *view in body.subviews)if([view isKindOfClass:[UIButton class]]&&view.tag==RoomPlay)playEnabled=((UIButton *)view).enabled;
  NSCAssert(playEnabled&&!previewHasLabel(self.view,@"Участники")&&!previewHasLabel(self.view,@"Пока нет активных участников")&&!previewHasLabel(self.view,@"Нет активных собеседников"),@"Unknown partner names should not add placeholder labels");
  ready[@"members"]=@[owner,@{@"uid":@"4343",@"name":@"Друг",@"status":@"ACTIVE",@"online":@NO}];
  [self draw];[self.view layoutIfNeeded];
  NSCAssert(previewHasLabel(self.view,@"Участники")&&previewHasLabel(self.view,@"Друг")&&!previewHasLabel(self.view,@"Слушаете с"),@"Membership is not current playback or online status");
  id denied=@{@"id":@"42002",@"available":@NO,@"title":@"Тестовая недоступная запись"};
  id mixed=serviceLikesView(@[@"42002",@"42001",@"42003"],@{@"42001":demo},@{@"42002":denied},@[]);
  likes=[get(mixed,@"models") mutableCopy];likesViewRows=get(mixed,@"rows");[self go:Likes];[self.view layoutIfNeeded];
  NSCAssert(previewHasLabel(self.view,@"Тестовая недоступная запись")&&previewHasLabel(self.view,@"Недоступен")&&previewHasLabel(self.view,@"Тестовый трек облачной истории")&&displayedRows.count==1&&displayedRows[0]==demo,@"Unavailable row must not enter the playback list");
  likesViewRows=nil;[likes removeAllObjects];
  NSMutableArray *longLikes=[NSMutableArray new];
  for(NSUInteger i=1;i<=301;i++)[longLikes addObject:F(@"%lu",i)];
  favoriteRefs=longLikes;favoriteIDs=serviceCollectionIDs(longLikes);likesOffset=150;likesIDsFresh=1;[self draw];[self.view layoutIfNeeded];
  NSCAssert(previewHasLabel(self.view,@"151–300 из 301"),@"Liked pager did not preserve total membership");
  UIButton *next=nil,*previous=nil;
  for(UIView *view in body.subviews)if([view isKindOfClass:[UIButton class]]){
    if([view.accessibilityLabel isEqualToString:@"Следующая страница"])next=(UIButton *)view;
    if([view.accessibilityLabel isEqualToString:@"Предыдущая страница"])previous=(UIButton *)view;
  }
  NSCAssert(next&&previous&&next.enabled&&previous.enabled&&next.tag==300&&previous.tag==0&&next.bounds.size.width>=44&&CGRectGetMaxX(next.frame)<=body.bounds.size.width,@"Liked pager controls clipped or target wrong page");
  readingLikes=1;[self pageLikes:next];NSCAssert(likesOffset==150,@"A pending read must block another page turn");readingLikes=0;
  favoriteRefs=favoriteIDs=nil;likesIDsFresh=0;likesOffset=0;
  NSCAssert([fm removeItemAtPath:fixturePath error:0],@"Fixture audio cleanup failed");
  if(priorBytes)NSCAssert([priorBytes writeToFile:indexPath options:1 error:0],@"Fixture index restore failed");
  else NSCAssert([fm removeItemAtPath:indexPath error:0],@"Fixture index cleanup failed");
  [self readRecordings];activePlaylist=nil;playlistSongs=nil;
  NSString *proof=[NSHomeDirectory() stringByAppendingString:@"/tmp/lunavo-preview-library-audit.txt"];
  NSData *evidence=[@"cloud-history saved-files ordinary-playlists scoped-migration" dataUsingEncoding:4];
  NSCAssert([evidence writeToFile:proof options:1 error:0],@"Library audit proof unavailable");
}
- (void)previewRoomProof:(NSString *)scene root:(UIView *)view labels:(NSArray *)labels {
  if(!(view.window&&view.bounds.size.width>100&&view.bounds.size.height>100)){NSCAssert(0,@"Room preview did not visibly present");return;}
  for(NSString *expected in labels)if(!previewHasLabel(view,expected)){NSCAssert(0,@"Missing rendered room label %@",expected);return;}
  if(previewHasLabel(view,@"Скопировать ID")){NSCAssert(0,@"Room UI leaked internal ID control");return;}
  NSData *proof=[scene dataUsingEncoding:4];NSString *path=[NSHomeDirectory() stringByAppendingString:@"/tmp/lunavo-preview-room-scene.txt"];
  BOOL written=[proof writeToFile:path options:1 error:0];if(!written)NSCAssert(0,@"Unable to write Simulator room scene proof");
}
#endif
- (void)viewDidLayoutSubviews {
  [super viewDidLayoutSubviews];
  CGSize size = self.view.bounds.size;
  UIEdgeInsets insets = self.view.safeAreaInsets;
  if (width == size.width && height == size.height && top == insets.top &&
      bottom == insets.bottom)
    return;
  if(width>0&&height>0){[self cancelThemeTransition];[self cancelMiniMotion];[self cancelCardMotion];}
  width = size.width;
  height = size.height;
  top = insets.top;
  bottom = insets.bottom;
  [self draw];
}
- (UIButton *)button:(UIView *)parent
                rect:(CGRect)r
               title:(NSString *)title
              action:(SEL)action
                fill:(int)fill {
  UIButton *b = [UIButton buttonWithType:1];
  b.frame = r;
  [b setTitle:title forState:0];
  b.titleLabel.font = [UIFont systemFontOfSize:15 weight:0.35];
  b.titleLabel.adjustsFontSizeToFitWidth=1;b.titleLabel.minimumScaleFactor=.78;
  b.tintColor = rgb(fill==LunavoAccent?LunavoOnAccent:fill==LunavoSecondaryPanel?LunavoOnSecondaryPanel:LunavoInk);
  [b setTitleColor:b.tintColor forState:0];
  if (fill)
    b.backgroundColor = rgb(fill);
  rounded(b, lunavoControlRadius(r.size.height));
  [b addTarget:self action:action forControlEvents:TAP];
  [parent addSubview:b];
  return b;
}
- (LunavoTrackButton *)trackButton:(UIView *)parent rect:(CGRect)r row:(BOOL)row {
  LunavoTrackButton *b=[LunavoTrackButton new];b.frame=r;
  __weak Player *weak=self;
  b.primaryAction=^(LunavoTrackButton *sender){
    Player *owner=weak;if(!owner||!sender.superview)return;
    if(row)[owner selectRow:sender];
    else if(sender==owner->miniOpenButton)[owner open];
    else if(sender==owner->lyricsTrackMenuButton||(owner->track&&owner->page==Now&&sender.superview==owner->coverShell))
      [owner showTrackMenu:owner->track queueIndex:-1];
  };
  b.trackMenuAction=^(LunavoTrackButton *sender){
    Player *owner=weak;if(!owner||!sender.superview)return;
    if(row){[owner rowTrackMenu:sender];return;}
    if(sender==owner->miniOpenButton||sender==owner->lyricsTrackMenuButton||(owner->page==Now&&sender.superview==owner->coverShell))
      [owner showTrackMenu:owner->track queueIndex:-1];
  };
  [b installTrackGestures];[parent addSubview:b];return b;
}
- (UIButton *)icon:(UIView *)parent
              rect:(CGRect)r
              name:(NSString *)name
            action:(SEL)action
              fill:(int)fill {
  UIButton *b = [self button:parent rect:r title:nil action:action fill:fill];
  [b setImage:controlImage(name,r.size.height) forState:0];
  return b;
}
- (UIButton *)editorialIcon:(UIView *)parent rect:(CGRect)r name:(NSString *)name action:(SEL)action fill:(int)fill {
  UIButton *b=[self button:parent rect:r title:nil action:action fill:fill];
  [b setImage:editorialControlImage(name,r.size.height) forState:0];return b;
}
- (UISwitch *)profileToggle:(UIView *)parent width:(double)w y:(double)y rowHeight:(double)h
                  trailing:(double)trailing on:(BOOL)on label:(NSString *)name action:(SEL)action {
  UISwitch *sw=[UISwitch new];sw.on=on;sw.onTintColor=rgb(LunavoAccent);sw.accessibilityLabel=name;
  [sw addTarget:self action:action forControlEvents:CHANGE];[parent addSubview:sw];
  [sw sizeToFit];
  CGSize measured=sw.bounds.size,intrinsic=sw.intrinsicContentSize;
  if(intrinsic.width>measured.width)measured.width=intrinsic.width;
  if(intrinsic.height>measured.height)measured.height=intrinsic.height;
  ProfileToggleLayout g=profileToggleLayout(w,y,h,trailing,0,measured.width,measured.height);
  sw.frame=R(g.x,g.y,g.w,g.h);
#ifdef LUNAVO_CI_OFFLINE
  // Check real UIKit intrinsic sizes for both states, without invoking actions.
  sw.on=!on;CGSize alternate=sw.intrinsicContentSize;sw.on=on;
  NSCAssert(sw.frame.size.width>=alternate.width&&sw.frame.size.height>=alternate.height&&
      sw.frame.origin.x+sw.frame.size.width<=w-trailing+.01,@"Profile toggle does not fit its native state");
#endif
  return sw;
}
- (BOOL)hideNowStatus:(NSString *)s {
  return !s.length||[s isEqualToString:@"Яндекс Музыка"]||
    [s isEqualToString:@"Играет версия без цензуры"]||[s isEqualToString:@"Версия без цензуры"];
}
// The history screen owns its own loading/error message. Do not duplicate
// its source name or display background player status above its track list.
- (BOOL)showsHeaderStatus:(NSString *)s {
  return s.length>0&&!(page==Services&&serviceSection==ServiceHistory);
}
- (void)notify:(NSString *)s {
  message = s;
  status.text = s;
  if(page==Now)status.hidden=[self hideNowStatus:s];
  BOOL full=page==Now||page==Lyrics||(page==Queue&&queuePanel);
  BOOL visible=[self showsHeaderStatus:s];
  if(status&&!full&&body&&renderedPage==page&&headerStatusVisible!=visible){
    headerStatusVisible=visible;
    double delta=headerStatusVisible?22:-22;
    bodyDefaultFrame.origin.y+=delta;bodyDefaultFrame.size.height-=delta;
    if(updateBanner){CGRect banner=updateBanner.frame;banner.origin.y+=delta;updateBanner.frame=banner;}
    status.hidden=!headerStatusVisible;
    [self layoutQueueFeedback];
  }
}
- (void)layoutQueueFeedback {
  [queueToastView removeFromSuperview];queueToastView=nil;
  if(!body)return;
  CGPoint offset=body.contentOffset;
  BOOL visible=queueToastTitle.length&&CACurrentMediaTime()<queueToastDeadline&&page!=Now&&page!=Lyrics&&!(page==Queue&&queuePanel);
  double inset=visible?queueFeedbackInset(bodyDefaultFrame.size.height):0;
  CGRect scroll=bodyDefaultFrame;scroll.size.height-=inset;body.frame=scroll;
  body.contentOffset=(CGPoint){0,clampScrollOffset(offset.y,body.contentSize.height,body.bounds.size.height)};
  if(!inset)return;
  double w=bodyDefaultFrame.size.width;
  UIView *toast=[UIView new];
  toast.frame=R(bodyDefaultFrame.origin.x,scroll.origin.y+scroll.size.height+4,w,inset-8);
  toast.backgroundColor=rgb(LunavoAccent);rounded(toast,16);
  toast.userInteractionEnabled=0;
  [self.view addSubview:toast];queueToastView=toast;
  symbolView(toast,R(12,14,24,24),@"checkmark.circle.fill",LunavoOnAccent);
  UILabel *heading=label(toast,R(44,4,w-56,24),queueToastTitle,16,LunavoOnAccent);
  heading.font=[UIFont systemFontOfSize:16 weight:0.55];
  label(toast,R(44,27,w-56,20),queueToastTrack,13,LunavoOnAccent);
}
- (void)queueFeedback:(NSString *)heading item:(id)item {
  queueToastTitle=heading;queueToastTrack=str(get(item,@"title"));
  queueToastDeadline=CACurrentMediaTime()+3.0;
  [self layoutQueueFeedback];
  UIAccessibilityPostNotification(UIAccessibilityAnnouncementNotification,
    F(@"%@ · %@",queueToastTitle,queueToastTrack));
}
- (void)go:(NSInteger)n restoringPlayerScroll:(BOOL)returning {
  if(page==Services&&serviceSection==ServiceHistory&&n!=Services)[self pauseCloudHistory];
  if(page==Home&&n!=Home){++roomPickerRequest;roomPickerLoading=0;}
  if(n!=page||(n==Queue&&renderedQueuePanel!=queuePanel)){[self cancelThemeTransition];[self cancelMiniMotion];[self cancelCardMotion];}
  [self.view endEditing:1];
  BOOL full=n==Now||n==Lyrics||(n==Queue&&queuePanel);
  PlayerReturnScroll saved=playerReturnScroll;
  BOOL restore=returning&&!full&&returnScrollMatches(saved,n,n==Search?request:0);
  if(!full)playerReturnScroll.valid=0;
  if (n == Recordings && (page != Recordings || restore)) {
    [self readRecordings];recordingOffset=restore?clampListCursor(saved.cursor,recordings.count):0;
  }
  if (n == Queue && (page != Queue || restore))
    queueOffset=restore?clampListCursor(saved.cursor,queue.count):(index>0?(index/60)*60:0);
  if(n==PlaylistSongs&&restore)playlistOffset=clampListCursor(saved.cursor,playlistSongs.count);
  BOOL openingLyrics=n==Lyrics&&page!=Lyrics;
  page = n;
  [self draw];
  // draw's ordinary same-screen retention does not cover a modal round trip.
  // Restore after the new body's content size and safe-area layout are set.
  if(restore&&body&&renderedPage==n)
    body.contentOffset=(CGPoint){0,clampScrollOffset(saved.offset,body.contentSize.height,body.bounds.size.height)};
  if(page==Lyrics){[self maybeAutoFckLyrics];if(openingLyrics)[self refreshUnison:1];}
}
- (void)go:(NSInteger)n { [self go:n restoringPlayerScroll:0]; }
- (void)tab:(UIButton *)b {
  queuePanel = 0;
  [self go:b.tag];
}
- (void)panel:(UIButton *)b {
  if (!track) return;
  if (page == b.tag) { queuePanel = 0; [self go:Now]; return; }
  queuePanel = b.tag == Queue;
  [self go:b.tag];
}
- (BOOL)miniStep:(NSInteger)step {
  if(!track||!miniOpenButton||!miniStepAvailable((int)step,index,queue.count,waveID.length>0||repeatAtEnd([self playbackRepeatMode],0,queue.count)))return 0;
  if(step>0)[self next];else [self prev];return 1;
}
- (void)clearMiniPreview {[miniPreview removeFromSuperview];miniPreview=nil;miniPreviewTrack=nil;miniPreviewStep=0;}
- (void)updateMiniPreview:(double)x {
  int step=x<0?1:x>0?-1:0;NSInteger neighbor=index+step;
  if(!miniViewport||!step||miniAbs(x)<.1||neighbor<0||neighbor>=(NSInteger)queue.count){[self clearMiniPreview];return;}
  id item=queue[neighbor];double w=miniViewport.bounds.size.width;
  if(miniPreviewStep!=step||miniPreviewTrack!=item||!miniPreview){
    [self clearMiniPreview];miniPreviewStep=step;miniPreviewTrack=item;
    UIView *preview=miniPreview=[UIView new];preview.frame=miniViewport.bounds;preview.userInteractionEnabled=0;preview.accessibilityElementsHidden=1;
    // Peek uses already cached list art only; no request while following the finger.
    UIImage *thumb=[imageCache objectForKey:artURL(item,@"100x100")];
    art(preview,R(9,12,48,48),thumb?:logo,LunavoMiniCoverRadius);
    label(preview,R(65,10,w-73,23),str(get(item,@"title")),16,LunavoInk);
    label(preview,R(65,32,w-73,20),artists(item),13,LunavoMutedInk);
    LunavoRibbon *line=[LunavoRibbon new];line.frame=R(65,52,w-73,8);line.opaque=0;line.userInteractionEnabled=0;[preview addSubview:line];
    [miniViewport addSubview:preview];[miniViewport bringSubviewToFront:miniContent];[miniViewport bringSubviewToFront:miniOpenButton];
  }
  miniPreview.transform=(CGAffineTransform){1,0,0,1,miniSlideIn(x,w,step,0),0};
  miniPreview.alpha=.35+.65*miniClamp(miniAbs(x)/w,0,1);
}
- (void)applyMiniOffset:(double)x opacity:(double)opacity {
  miniOffset=x;miniOpacity=opacity;
  miniContent.transform=(CGAffineTransform){1,0,0,1,x,0};miniContent.alpha=opacity;
  if(miniDragging||miniMotionKind==1)[self updateMiniPreview:x];else [self clearMiniPreview];
}
- (void)resetMiniVisuals {
  [miniMotionClock invalidate];miniMotionClock=nil;
  [miniOutgoingStage removeFromSuperview];miniOutgoingStage=nil;miniOutgoingContent=nil;
  miniMotionKind=0;miniDragging=0;miniPanIgnored=0;
  [self applyMiniOffset:0 opacity:1];
}
- (void)cancelMiniMotion {miniPendingStep=0;[self resetMiniVisuals];}
- (void)miniMotionFrame {
  if(!miniContent||[UIApplication sharedApplication].applicationState!=0||UIAccessibilityIsReduceMotionEnabled()){
    [self cancelMiniMotion];return;
  }
  double now=CACurrentMediaTime(),duration=miniMotionKind==2?.30:.23;
  miniMotionElapsed=themeAdvance(miniMotionElapsed,now-miniMotionLast,duration);miniMotionLast=now;
  double p=miniMotionEase(miniMotionElapsed/duration);
  if(miniMotionKind==2){
    double w=miniViewport.bounds.size.width;
    miniOutgoingContent.transform=(CGAffineTransform){1,0,0,1,miniSlideOut(miniMotionFromOffset,w,(int)miniMotionStep,p),0};
    miniOutgoingContent.alpha=miniMotionFromOpacity*(1-p);
    [self applyMiniOffset:miniSlideIn(miniMotionFromOffset,w,(int)miniMotionStep,p) opacity:miniMotionIncomingOpacity+(1-miniMotionIncomingOpacity)*p];
  }else if(miniMotionKind==1){
    [self applyMiniOffset:miniMotionFromOffset*(1-p) opacity:miniMotionFromOpacity+(1-miniMotionFromOpacity)*p];
  }
  if(miniMotionElapsed>=duration)[self resetMiniVisuals];
}
- (void)showMiniMotion {
  if(!miniMotionKind)return;
  if(!miniContent||!miniViewport){[self resetMiniVisuals];return;}
  if(miniMotionKind==2&&miniOutgoingStage){
    miniOutgoingStage.frame=[miniViewport convertRect:miniViewport.bounds toView:self.view];
    [self.view bringSubviewToFront:miniDock];[self.view bringSubviewToFront:miniOutgoingStage];
  }
  if(!miniMotionClock){miniMotionElapsed=0;miniMotionLast=CACurrentMediaTime();__weak Player *weak=self;
    miniMotionClock=visualTimer(1./60,^(NSTimer *timer){if(!weak)[timer invalidate];else [weak miniMotionFrame];});}
  [self miniMotionFrame];
}
- (void)returnMiniContent {
  [miniMotionClock invalidate];miniMotionClock=nil;miniDragging=0;
  if(!miniContent||UIAccessibilityIsReduceMotionEnabled()||miniAbs(miniOffset)<.1){[self resetMiniVisuals];return;}
  miniMotionKind=1;miniMotionFromOffset=miniOffset;miniMotionFromOpacity=miniOpacity;
  [self showMiniMotion];
}
- (void)prepareMiniSlide {
  NSInteger step=miniPendingStep;miniPendingStep=0;
  if(!step||miniPendingGeneration!=coverGeneration||CACurrentMediaTime()>miniPendingDeadline||!miniViewport||!miniContent||UIAccessibilityIsReduceMotionEnabled()){
    [self resetMiniVisuals];return;
  }
  // Reparent only the previous song content; actual play/next buttons remain.
  [miniMotionClock invalidate];miniMotionClock=nil;[miniOutgoingStage removeFromSuperview];
  UIView *stage=[UIView new];stage.frame=[miniViewport convertRect:miniViewport.bounds toView:self.view];
  rounded(stage,LunavoDockRadius);stage.userInteractionEnabled=0;stage.accessibilityElementsHidden=1;
  miniOutgoingStage=stage;miniOutgoingContent=miniContent;
  miniMotionFromOffset=miniOffset;miniMotionFromOpacity=miniContent.alpha;miniMotionIncomingOpacity=miniPreview?miniPreview.alpha:.35;[self clearMiniPreview];
  miniOutgoingContent.transform=(CGAffineTransform){1,0,0,1,0,0};miniOutgoingContent.frame=stage.bounds;
  [stage addSubview:miniOutgoingContent];[self.view addSubview:stage];
  miniOutgoingContent.transform=(CGAffineTransform){1,0,0,1,miniMotionFromOffset,0};
  miniMotionKind=2;miniMotionStep=step;miniDragging=0;
  miniOffset=miniSlideIn(miniMotionFromOffset,stage.bounds.size.width,(int)step,0);miniOpacity=miniMotionIncomingOpacity;
  // Do not let the new cover update mutate the old view while it slides out.
  miniContent=nil;dockImage=nil;ribbon=nil;
}
- (BOOL)gestureRecognizerShouldBegin:(UIGestureRecognizer *)gesture {return gesture.view==miniOpenButton&&track!=nil;}
- (void)miniPan:(UIPanGestureRecognizer *)gesture {
  if(gesture.view!=miniOpenButton||!miniViewport)return;
  CGPoint v=[gesture velocityInView:self.view],delta=[gesture translationInView:self.view];
  if(gesture.state==UIGestureRecognizerStateBegan){
    // Recognize vertical drags as no-ops so a dragged button cannot open the card.
    miniPanIgnored=miniMotionKind==2||!(miniHorizontal(v.x,v.y)||(miniAbs(v.x)+miniAbs(v.y)<1&&miniHorizontal(delta.x,delta.y)));
    if(miniPanIgnored)return;
    miniPendingStep=0;[miniMotionClock invalidate];miniMotionClock=nil;miniMotionKind=0;
    miniDragging=1;miniDragStart=miniOffset;
  }
  if(miniPanIgnored){if(gesture.state>=UIGestureRecognizerStateEnded)miniPanIgnored=0;return;}
  if(!miniDragging)return;
  BOOL canPrev=miniStepAvailable(-1,index,queue.count,waveID.length>0||repeatAtEnd([self playbackRepeatMode],0,queue.count)),canNext=miniStepAvailable(1,index,queue.count,waveID.length>0||repeatAtEnd([self playbackRepeatMode],0,queue.count));
  if(gesture.state==UIGestureRecognizerStateBegan||gesture.state==UIGestureRecognizerStateChanged){
    double w=miniViewport.bounds.size.width,x=UIAccessibilityIsReduceMotionEnabled()?0:miniPanOffset(miniDragStart+delta.x,w,canPrev,canNext);
    [self applyMiniOffset:x opacity:miniPanOpacity(x,w)];return;
  }
  if(gesture.state!=UIGestureRecognizerStateEnded){miniDragging=0;[self returnMiniContent];return;}
  double w=miniViewport.bounds.size.width,finalX=UIAccessibilityIsReduceMotionEnabled()?0:miniPanOffset(miniDragStart+delta.x,w,canPrev,canNext);
  [self applyMiniOffset:finalX opacity:miniPanOpacity(finalX,w)];
  miniDragging=0;int step=miniHorizontal(delta.x,delta.y)?miniPanStep(delta.x,v.x,miniDock.bounds.size.width,canPrev,canNext):0;
  if(!step){[self returnMiniContent];return;}
  if(UIAccessibilityIsReduceMotionEnabled()){[self cancelMiniMotion];[self miniStep:step];return;}
  // One switch per ended gesture. Async wave advance may take a little time;
  // keep the current song visible until its replacement really arrives.
  miniPendingStep=step;miniPendingGeneration=coverGeneration;miniPendingDeadline=CACurrentMediaTime()+6;
  if(![self miniStep:step]){miniPendingStep=0;[self returnMiniContent];return;}
  if(miniMotionKind!=2)[self returnMiniContent];
}
- (BOOL)miniPreviousAction:(UIAccessibilityCustomAction *)action { return [miniOpenButton.accessibilityCustomActions containsObject:action]&&[self miniStep:-1]; }
- (BOOL)miniNextAction:(UIAccessibilityCustomAction *)action { return [miniOpenButton.accessibilityCustomActions containsObject:action]&&[self miniStep:1]; }
- (void)installMiniSwipes:(UIButton *)button {
  UIPanGestureRecognizer *pan=[[UIPanGestureRecognizer alloc] initWithTarget:self action:@selector(miniPan:)];
  pan.delegate=self;pan.maximumNumberOfTouches=1;pan.cancelsTouchesInView=1;pan.delaysTouchesEnded=1;
  [button addGestureRecognizer:pan];
  NSMutableArray *actions=[button.accessibilityCustomActions mutableCopy];
  if(miniStepAvailable(-1,index,queue.count,waveID.length>0||repeatAtEnd([self playbackRepeatMode],0,queue.count)))
    [actions addObject:[[UIAccessibilityCustomAction alloc] initWithName:@"Предыдущий трек" target:self selector:@selector(miniPreviousAction:)]];
  if(miniStepAvailable(1,index,queue.count,waveID.length>0||repeatAtEnd([self playbackRepeatMode],0,queue.count)))
    [actions addObject:[[UIAccessibilityCustomAction alloc] initWithName:@"Следующий трек" target:self selector:@selector(miniNextAction:)]];
  button.accessibilityCustomActions=actions;
}
- (void)cancelCardMotion {[cardMotionStage removeFromSuperview];cardMotionStage=nil;}
- (UIView *)cardSnapshot {
  if(UIAccessibilityIsReduceMotionEnabled()||width<100||height<200||[UIApplication sharedApplication].applicationState!=0)return nil;
  UIView *shot=[self.view snapshotViewAfterScreenUpdates:0];shot.userInteractionEnabled=0;shot.accessibilityElementsHidden=1;return shot;
}
- (void)showCardMotion:(UIView *)old opening:(BOOL)opening {
  if(!old||UIAccessibilityIsReduceMotionEnabled())return;
  [self cancelCardMotion];UIView *incoming=opening?[self.view snapshotViewAfterScreenUpdates:1]:nil;
  UIView *stage=[UIView new];stage.frame=self.view.bounds;stage.clipsToBounds=1;stage.userInteractionEnabled=0;stage.accessibilityElementsHidden=1;
  old.frame=stage.bounds;[stage addSubview:old];
  if(incoming){incoming.frame=stage.bounds;incoming.userInteractionEnabled=0;incoming.accessibilityElementsHidden=1;
    incoming.transform=(CGAffineTransform){1,0,0,1,0,cardMotionY(height,1,0)};incoming.alpha=.94;[stage addSubview:incoming];}
  cardMotionStage=stage;[self.view addSubview:stage];double travel=height;__weak Player *weak=self;
  [UIView animateWithDuration:opening?.40:.32 delay:0 options:6 animations:^{
    if(incoming){incoming.transform=(CGAffineTransform){1,0,0,1,0,0};incoming.alpha=1;}
    else{old.transform=(CGAffineTransform){1,0,0,1,0,opening?-travel*.20:cardMotionY(travel,0,1)};old.alpha=0;}
  } completion:^(BOOL done){Player *owner=weak;if(owner&&owner->cardMotionStage==stage)[owner cancelCardMotion];}];
}
- (void)open {
  if (track) {
    BOOL fromMini=page!=Now&&page!=Lyrics&&!queuePanel;
    UIView *old=fromMini?[self cardSnapshot]:nil;
    if (fromMini) {
      previous=page;
      playerReturnScroll=(PlayerReturnScroll){page,page==Search?request:0,
        page==Queue?queueOffset:page==Recordings?recordingOffset:page==PlaylistSongs?playlistOffset:0,
        body?body.contentOffset.y:0,body&&renderedPage==page};
    }
    queuePanel = 0;
    [self go:Now];
    if(fromMini)[self showCardMotion:old opening:1];
  }
}
- (void)close {
  UIView *old=[self cardSnapshot];queuePanel=0;
  [self go:previous restoringPlayerScroll:1];
  [self showCardMotion:old opening:0];
}
- (void)lyrics {
  [self go:Lyrics];
}
- (void)refreshMaterial {
  BOOL dark=themeMode==2||(themeMode==0&&self.traitCollection.userInterfaceStyle!=1);
  materialPalette(accentFromCover&&coverSeed?coverSeed:customSeed,visualScheme,dark);
  visualAccent=materialRoles[Primary];[self setNeedsStatusBarAppearanceUpdate];
}
- (UIStatusBarStyle)preferredStatusBarStyle {return (UIStatusBarStyle)(materialDark?1:3);}
- (void)traitCollectionDidChange:(UITraitCollection *)previousTraitCollection {
  [super traitCollectionDidChange:previousTraitCollection];
  if(themeMode==0&&width>100&&materialDark!=(self.traitCollection.userInterfaceStyle!=1)){
    [self beginThemeChange];[self refreshMaterial];[self draw];
  }else if((page==Lyrics||page==Now)&&width>100&&previousTraitCollection&&
      ![self.traitCollection.preferredContentSizeCategory isEqualToString:previousTraitCollection.preferredContentSizeCategory]){
    [self draw];
  }
}
- (void)cancelThemeTransition {
  [themeClock invalidate];themeClock=nil;[themeOverlay removeFromSuperview];themeOverlay=nil;
  [themeBackground removeFromSuperview];themeBackground=nil;themeMask=nil;
  themeElapsed=themeLast=0;themeBackgroundDepth=0;
}
- (void)beginThemeChange {
  if(width<100||height<200||UIAccessibilityIsReduceMotionEnabled()||[UIApplication sharedApplication].applicationState!=0){[self cancelThemeTransition];return;}
  // Capture the *presented* mixture before removing an in-flight transition.
  UIView *snapshot=[self.view snapshotViewAfterScreenUpdates:0];
  UIView *frozen=[UIView new];frozen.frame=self.view.bounds;
  frozen.backgroundColor=self.view.backgroundColor;frozen.userInteractionEnabled=0;frozen.accessibilityElementsHidden=1;
  if(backdrop&&!backdrop.hidden){UIView *old=[backdrop frozenView];if(old)[frozen addSubview:old];}
  UIView *prior=themeBackground;NSInteger depth=themeBackgroundDepth;
  if(prior&&depth>=6){UIView *flat=[prior snapshotViewAfterScreenUpdates:0];flat.frame=prior.frame;flat.alpha=prior.alpha;prior=flat;depth=0;}
  [self cancelThemeTransition];
  if(prior){[frozen addSubview:prior];themeBackgroundDepth=depth+1;}else themeBackgroundDepth=1;
  themeBackground=frozen;
  if(backdrop.superview==self.view)[self.view insertSubview:frozen aboveSubview:backdrop];
  themeOverlay=snapshot;
  if(snapshot){snapshot.userInteractionEnabled=0;snapshot.accessibilityElementsHidden=1;snapshot.frame=self.view.bounds;[self.view addSubview:snapshot];}
  UIImageView *visible=nowImage?:dockImage;
  if(visible){CGRect r=[visible convertRect:visible.bounds toView:self.view];themeOrigin=(CGPoint){r.origin.x+r.size.width/2,r.origin.y+r.size.height/2};}
  else if(miniOutgoingStage){CGRect r=miniOutgoingStage.frame;themeOrigin=(CGPoint){r.origin.x+33,r.origin.y+36};}
  else themeOrigin=(CGPoint){width*.5,height*.5};
  themeKind=visualTransition;themeDirection=visualDirection<0?-1:1;themeSeed=arc4random_uniform(5000)/100.;
}
- (void)themeFrame {
  if(!themeBackground&&!themeOverlay){[self cancelThemeTransition];return;}
  if([UIApplication sharedApplication].applicationState!=0||UIAccessibilityIsReduceMotionEnabled()){
    [self cancelThemeTransition];return;
  }
  double now=CACurrentMediaTime(),duration=themeDuration((int)themeKind);
  themeElapsed=themeAdvance(themeElapsed,now-themeLast,duration);themeLast=now;
  if(themeElapsed>=duration){[self cancelThemeTransition];return;}
  double p=themeEase((int)themeKind,themeElapsed/duration);
  // Native background crossfade is independent of the window snapshot, so a
  // snapshot unavailable on a particular GPU cannot make the art jump.
  themeBackground.alpha=themeBackdropAlpha(p);
  if(!themeOverlay)return;
  if(themeKind==2||!themeMask){themeOverlay.alpha=1-p;return;}
  double w=width,h=height,largest=w>h?w:h;
  int mw=(int)(w/largest*160+.5),mh=(int)(h/largest*160+.5);
  if(mw<1||mh<1)return;
  CGContextRef ctx=rgbBitmap(mw,mh);unsigned char *pixels=ctx?CGBitmapContextGetData(ctx):0;
  if(!pixels){if(ctx)CGContextRelease(ctx);themeOverlay.layer.mask=nil;themeMask=nil;themeOverlay.alpha=1-p;return;}
  double ox=bgLimit(themeOrigin.x/w,0,1),oy=bgLimit(themeOrigin.y/h,0,1);
  for(int y=0;y<mh;y++)for(int x=0;x<mw;x++){
    double a=themeOldAlpha((int)themeKind,p,(int)themeDirection,w/h,(x+.5)/mw,(y+.5)/mh,ox,oy,themeSeed);
    unsigned char alpha=(unsigned char)(bgLimit(a,0,1)*255+.5),*q=pixels+4*(y*mw+x);
    q[0]=q[1]=q[2]=q[3]=alpha;
  }
  CGImageRef mask=CGBitmapContextCreateImage(ctx);CGContextRelease(ctx);
  if(!mask){themeOverlay.layer.mask=nil;themeMask=nil;themeOverlay.alpha=1-p;return;}
  [CATransaction begin];[CATransaction setDisableActions:1];
  themeMask.contents=(__bridge id)mask;[CATransaction commit];CGImageRelease(mask);
}
- (void)showThemeTransition {
  if(!themeOverlay&&!themeBackground)return;
  if(themeBackground&&themeBackground.superview!=self.view&&backdrop.superview==self.view)
    [self.view insertSubview:themeBackground aboveSubview:backdrop];
  if(themeOverlay){if(themeOverlay.superview!=self.view)[self.view addSubview:themeOverlay];[self.view bringSubviewToFront:themeOverlay];}
  if(themeClock)return;
  if(themeOverlay&&themeKind!=2){themeMask=[CALayer new];themeMask.frame=themeOverlay.bounds;themeOverlay.layer.mask=themeMask;}
  themeElapsed=0;themeLast=CACurrentMediaTime();__weak Player *weak=self;
  themeClock=visualTimer(1./60,^(NSTimer *t){if(!weak)[t invalidate];else [weak themeFrame];});
  [self themeFrame];
}
- (void)applyPlaybackColors {
  UIColor *accent=visualColor(visualAccent,1);
  playButton.backgroundColor=waveButton.backgroundColor=activeNav.backgroundColor=accent;
  progress.thumbTintColor=accent;
  if(progress){
    UIImage *thumb=[[UIImage systemImageNamed:seekRibbon.editorial?@"circle.fill":@"capsule.portrait.fill"
      withConfiguration:[UIImageSymbolConfiguration configurationWithPointSize:seekRibbon.editorial?10:16 weight:seekRibbon.editorial?4:6]]
      imageWithTintColor:accent renderingMode:1];
    [progress setThumbImage:thumb forState:0];
    CGRect tr=[progress trackRectForBounds:progress.bounds];
    CGRect from=[progress thumbRectForBounds:progress.bounds trackRect:tr value:0];
    CGRect to=[progress thumbRectForBounds:progress.bounds trackRect:tr value:1];
    seekRibbon.leftInset=from.origin.x+from.size.width/2;
    seekRibbon.rightInset=progress.bounds.size.width-to.origin.x-to.size.width/2;
  }
  if(systemVolumeView&&systemVolumeAccent!=visualAccent){
    systemVolumeAccent=visualAccent;systemVolumeView.tintColor=accent;
    UIImage *thumb=[[UIImage systemImageNamed:@"circle.fill" withConfiguration:[UIImageSymbolConfiguration configurationWithPointSize:11 weight:4]]
        imageWithTintColor:accent renderingMode:1];
    [systemVolumeView setVolumeThumbImage:thumb forState:0];
  }
  timerLabel.textColor=accent;
  [ribbon setNeedsDisplay];[seekRibbon setNeedsDisplay];
  coverFrame.accent=visualAccent;[coverFrame setNeedsDisplay];
  miniDock.backgroundColor=rgb(LunavoRaisedPanel);
  BOOL full=page==Now||page==Lyrics||(page==Queue&&queuePanel);
  self.view.backgroundColor=rgb(LunavoCanvas);
  if(backdrop){
    backdrop.frame=self.view.bounds;
    NSInteger mode=!full&&visualBackdrop==1?0:visualBackdrop;
    backdrop.hidden=(!full&&!visualAtmosphere)||(!backdropCover&&mode!=2);
    if(!backdrop.hidden)[backdrop configure:backdropCover mode:mode blur:full?visualBlur:1 full:full editorial:page==Now||page==Lyrics tint:mode==2?0:coverSeed
      phase:visualPhase*(.15+.85*visualDrift) flow:UIAccessibilityIsReduceMotionEnabled()?0:visualDrift];
  }
}
- (BOOL)updateCoverImage:(UIImage *)image {
  BOOL changed=image!=cover||(image&&image!=backdropCover);
  if(image&&image!=backdropCover){[self beginThemeChange];backdropCover=image;coverSeed=materialSeed(image);}
  cover=image;
  if(!track&&!image){changed=changed||backdropCover!=nil;if(changed)[self beginThemeChange];backdropCover=nil;coverSeed=0;}
  if(highResCover&&image){CGImageRef a=highResCover.CGImage,b=image.CGImage;
    if(!a||!b||!coverBetter(CGImageGetWidth(a),CGImageGetHeight(a),CGImageGetWidth(b),CGImageGetHeight(b)))highResCover=nil;}
  [self refreshMaterial];nowImage.image=highResCover?:image?:logo;dockImage.image=image?:logo;
  [self applyPlaybackColors];return changed;
}
- (void)resetHighResCover {
  coverGeneration++;[highResTask cancel];highResTask=nil;[coverDecodeQueue cancelAllOperations];
  highResCover=nil;highResPath=nil;highResRetryAt=0;highResTarget=0;highResBusy=highResDecoded=0;
}
- (void)installHighResCover:(UIImage *)image {
  CGImageRef next=image.CGImage;
  unsigned long old=[self bestCoverPixels];
  if(!next||!coverBetter(CGImageGetWidth(next),CGImageGetHeight(next),old,old))return;
  highResCover=image;if(page==Now)nowImage.image=image;
  // Deliberately do not refresh Material, backdrop, or draw a new screen.
}
- (unsigned long)bestCoverPixels {
  CGImageRef hi=highResCover.CGImage,base=cover.CGImage;
  unsigned long a=hi?coverShortSide(CGImageGetWidth(hi),CGImageGetHeight(hi)):0;
  unsigned long b=base?coverShortSide(CGImageGetWidth(base),CGImageGetHeight(base)):0;
  return a>b?a:b;
}
- (void)finishHighResAttempt:(UIImage *)picture original:(BOOL)original {
  if(picture){highResDecoded=1;[self installHighResCover:picture];}
  if(original&&[self bestCoverPixels]<CoverStandardPixels&&
      page==Now&&![artURL(track,@"1000x1000") isEqualToString:highResPath]){
    [self attemptHighResCover:0];return;
  }
  highResBusy=0;highResPath=nil;
  // A genuinely low-resolution source cannot be improved by fetching it forever.
  // Network failures, unlike a successful small decode, can be retried while visible.
  highResRetryAt=highResDecoded?0:CACurrentMediaTime()+30;
}
- (void)attemptHighResCover:(BOOL)original {
  NSString *path=artURL(track,original?@"orig":@"1000x1000");
  if(!path.length||!coverProviderURL([NSURL URLWithString:path])){
    highResBusy=0;highResPath=nil;highResRetryAt=0;return;
  }
  highResPath=path;
  unsigned target=original?highResTarget:CoverStandardPixels;
  // The same orig URL may have been decoded for a smaller display earlier.
  NSString *key=F(@"%@|cover:%u",path,target);
  UIImage *cached=[imageCache objectForKey:key];
  if(cached){[self finishHighResAttempt:cached original:original];return;}
  if(!coverDecodeQueue){coverDecodeQueue=[NSOperationQueue new];coverDecodeQueue.maxConcurrentOperationCount=1;}
  NSInteger generation=coverGeneration;NSDictionary *currentTrack=track;
  __block NSURLSessionDataTask *task=nil;__weak Player *weak=self;
  S3CatalogRequest *artRequest=[S3CatalogRequest new];
  task=[artRequest start:[NSURL URLWithString:path] limit:CoverMaxBytes accept:@"image/*" completion:^(NSData *data){
    Player *owner=weak;BOOL current=owner&&owner->highResTask==task;task=nil;
    if(!current||!coverReplyCurrent(generation,owner->coverGeneration,owner->track==currentTrack,
                                   [owner->highResPath isEqualToString:path]))return;
    owner->highResTask=nil;if(!data.length){[owner finishHighResAttempt:nil original:original];return;}
    [owner->coverDecodeQueue addOperationWithBlock:^{@autoreleasepool {
      CGImageRef decoded=boundedCoverDecodeTo(data,target);UIImage *picture=decoded?[UIImage imageWithCGImage:decoded]:nil;
      if(decoded)CGImageRelease(decoded);
      [[NSOperationQueue mainQueue] addOperationWithBlock:^{
        Player *targetPlayer=weak;
        if(!targetPlayer||!coverReplyCurrent(generation,targetPlayer->coverGeneration,targetPlayer->track==currentTrack,
            [targetPlayer->highResPath isEqualToString:path]))return;
        CGImageRef cg=picture.CGImage;
        if(cg)[targetPlayer->imageCache setObject:picture forKey:key cost:CGImageGetWidth(cg)*CGImageGetHeight(cg)*4];
        [targetPlayer finishHighResAttempt:picture original:original];
      }];
    }}];
  }];
  highResTask=task;
}
- (void)requestHighResCover {
  if(page!=Now||!track||!nowImage||highResBusy||
      [UIApplication sharedApplication].applicationState!=0)return;
  unsigned wanted=coverScreenTarget(nowImage.bounds.size.width,self.traitCollection.displayScale);
  if([self bestCoverPixels]>=wanted)return;
  if(get(track,@"savedFile")){
    // A saved recording may reuse decoded artwork but never needs the network.
    if(highResTarget<wanted){
      highResTarget=wanted;
      if(wanted>CoverStandardPixels)[self installHighResCover:[imageCache objectForKey:F(@"%@|cover:%u",artURL(track,@"orig"),wanted)]];
      [self installHighResCover:[imageCache objectForKey:F(@"%@|cover:%u",artURL(track,@"1000x1000"),(unsigned)CoverStandardPixels)]];
    }
    return;
  }
  if(highResTarget>=wanted&&(!highResRetryAt||CACurrentMediaTime()<highResRetryAt))return;
  highResTarget=wanted;highResBusy=1;highResDecoded=0;highResRetryAt=0;
  [self attemptHighResCover:wanted>CoverStandardPixels];
}
- (void)paintVisualFrame {
  double now=CACurrentMediaTime(),dt=lastVisualTick?visualClamp(now-lastVisualTick,0,.08):0;
  lastVisualTick=now;
  BOOL playing=[self playingRate]>0&&[UIApplication sharedApplication].applicationState==0;
  BOOL motion=playing&&!UIAccessibilityIsReduceMotionEnabled();
  if(motion)visualPhase+=dt;
  double duration=itemSeconds(player);
  if(!(duration>0))duration=str(get(track,@"durationMs")).doubleValue/1000;
  double pos=player?seconds(player.currentTime):resumeSeconds;
  double fraction=progress.tracking?progress.value:playbackFraction(pos,duration);
  if(progress&&!progress.tracking)progress.value=fraction;
  ribbon.fraction=seekRibbon.fraction=fraction;
  ribbon.phase=seekRibbon.phase=visualPhase*5;
  ribbon.playing=seekRibbon.playing=motion;
  [ribbon setNeedsDisplay];[seekRibbon setNeedsDisplay];
  if(lyricsLoader){lyricsLoader.phase=UIAccessibilityIsReduceMotionEnabled()?0:now;[lyricsLoader setNeedsDisplay];}
  coverFrame.phase=visualPhase*.035;coverFrame.moving=motion&&visualSpin;
  [coverFrame setNeedsDisplay];
  int serial=visualMeterSerial;
  if(serial!=lastMeterSerial){lastMeterSerial=serial;lastMeterTick=now;}
  BOOL measured=motion&&visualPulse&&mixReady&&now-lastMeterTick<.35;
  double level=measured?visualMeterLevel/1000.:0;
  pulseAverage+=(level-pulseAverage)*.06;
  double excess=visualClamp(level-pulseAverage,0,.5);
  double target=measured?1+visualClamp(excess*.18,0,.035):1;
  pulseScale+=(target-pulseScale)*.22;if(!motion)pulseScale=1;
  coverShell.transform=(CGAffineTransform){pulseScale,0,0,pulseScale,0,0};
  BOOL full=page==Now||page==Lyrics||(page==Queue&&queuePanel);
  if(backdrop&&!backdrop.hidden)[backdrop drift:visualPhase*(.15+.85*visualDrift)
      amount:UIAccessibilityIsReduceMotionEnabled()?0:visualDrift blur:full&&visualBackdrop!=2?visualBlur:1];
}
- (void)syncVisualClock {
  BOOL active=[UIApplication sharedApplication].applicationState==0&&!audioInterruption.active;
  BOOL motion=active&&[self playingRate]>0&&!UIAccessibilityIsReduceMotionEnabled();
  visualMeterEnabled=motion&&page==Now&&visualPulse;
  BOOL animate=motion||(active&&lyricsLoader&&!UIAccessibilityIsReduceMotionEnabled());
  if(animate&&!visualClock){
    __weak Player *weak=self;
    lastVisualTick=0;
    visualClock=visualTimer(1./30,^(NSTimer *timer){
      if(!weak)[timer invalidate];else [weak paintVisualFrame];
    });
  }else if(!animate&&visualClock){[visualClock invalidate];visualClock=nil;lastVisualTick=0;}
  if(!animate)[self paintVisualFrame];
}
- (int)versionBadge {
  return replacementBadge(replaced,player&&player.currentItem.status==1&&!loading,[self playingRate]>0);
}
- (NSString *)miniSubtitleText {
  if(!player&&resumeID)return F(@"%@ · %@",clockText(resumeSeconds),artists(track));
  return [self versionBadge]?@"Без цензуры":artists(track);
}
- (void)updateMiniVersionLabel {
  if(nowBadge)nowBadge.hidden=[self versionBadge]==0;
  if(!miniSubtitle||!miniOpenButton)return;
  NSString *subtitle=[self miniSubtitleText];
  if(![miniSubtitle.text isEqualToString:subtitle])miniSubtitle.text=subtitle;
  int badge=[self versionBadge];
  NSString *description=badge==2?@" · Играет версия без цензуры":badge==1?@" · Версия без цензуры":@"";
  NSString *name=F(@"Открыть плеер · %@ · %@%@",str(get(track,@"title")),artists(track),description);
  if(![miniOpenButton.accessibilityLabel isEqualToString:name])miniOpenButton.accessibilityLabel=name;
}
- (void)draw {
  if (width < 100 || height < 200) return;
  if(page==Prefs&&renderedPage==Prefs){
    for(int j=0;j<10;j++)if(eqSliders[j].tracking){eqRedrawPending=1;return;}
  }
  eqRedrawPending=0;
  BOOL retainLyrics=body&&renderedPage==Lyrics&&page==Lyrics&&lines.count&&
      sameLyricContent(renderedLyricEpoch,epoch,renderedLyricLines==lines,renderedLyricTimes==times);
  BOOL retainPosition = body&&renderedPage==page&&page!=Now&&
      (page!=Lyrics||retainLyrics)&&(page!=Queue||renderedQueuePanel==queuePanel);
  double oldFollow=retainLyrics?lyricsFollowDeadline(followAt,CACurrentMediaTime(),body.dragging||body.decelerating):0;
  CGPoint oldOffset = retainPosition ? body.contentOffset : (CGPoint){0, 0};
  renderedLyricEpoch=page==Lyrics?epoch:-1;renderedLyricLines=page==Lyrics?lines:nil;renderedLyricTimes=page==Lyrics?times:nil;
  BOOL keepFocus=retainPosition&&field&&[field isFirstResponder];
  NSString *editText=keepFocus?field.text:nil;
  displayedRows=nil;displayedPins=nil;
  renderedPage = page;renderedQueuePanel=queuePanel;
  waveButton = nil;
  waveCaption = nil;
  waveImage = nil;
  self.view.backgroundColor = rgb(LunavoCanvas);
  [lyricsClock invalidate];
  lyricsClock = nil;
  lyricViews=lyricJumpButtons=nil;lyricCreditsPanel=nil;lyricIdleFont=lyricActiveFont=nil;lyricEdgeMask=nil;
  thumbs = [NSMutableArray new];
  images = [NSMutableArray new];
  if(miniDragging){miniDragging=0;miniPendingStep=0;[miniMotionClock invalidate];miniMotionClock=nil;
    miniMotionKind=1;miniMotionFromOffset=miniOffset;miniMotionFromOpacity=miniOpacity;}
  nowImage=nil;dockImage=nil;miniOpenButton=nil;lyricsTrackMenuButton=nil;miniDock=nil;miniViewport=nil;miniContent=nil;miniPreview=nil;miniPreviewTrack=nil;miniPreviewStep=0;coverShell=nil;coverFrame=nil;
  ribbon=seekRibbon=nil;activeNav=nil;
  NSArray *old=self.view.subviews;
  // MPVolumeView owns native route-volume observation. Recreating or restyling
  // it on each player redraw briefly displays zero while that observer starts.
  for(NSUInteger i=0;i<old.count;i++)if(old[i]!=backdrop&&old[i]!=themeOverlay&&old[i]!=themeBackground&&old[i]!=miniOutgoingStage&&old[i]!=cardMotionStage&&old[i]!=systemVolumeView)[(UIView *)old[i] removeFromSuperview];
  if(systemVolumeView&&page!=Now&&!systemVolumeView.hidden)systemVolumeView.hidden=1;
  if(!backdrop){backdrop=[LunavoBackdrop new];backdrop.frame=self.view.bounds;[self.view addSubview:backdrop];}
  field = nil;
  s3EnabledSwitch=nil; s3Status=nil;batchButton=nil;batchStatus=nil;
  progress=nil;
  durationLabel=timerLabel=nil;
  for(int j=0;j<4;j++)curveButtons[j]=nil;
  for(int j=0;j<10;j++){gainButtons[j]=nil;eqSliders[j]=nil;}
  miniSubtitle=nil;nowBadge=nil;lyricFocusBar=nil;
  playButton = nil;
  double w = width - 36, y = top + 8;
  BOOL full = page == Now || page == Lyrics || (page == Queue && queuePanel);
  if (full) {
    [self editorialIcon:self.view rect:R(12,y,44,44) name:@"chevron.down" action:@selector(close)
          fill:0].accessibilityLabel = @"Свернуть";
    NSArray *titles = @[ @"Текст", @"Очередь" ];
    NSInteger pages[] = { Lyrics, Queue };
    double cell = (width - 120) / 2;
    if (cell > 105) cell = 105;
    UIView *tabs=[UIView new];tabs.frame=R((width-2*cell)/2,y,2*cell,44);
    UIView *pill=[UIView new];pill.frame=R(0,5,2*cell,34);
    pill.backgroundColor=visualColor(materialRoles[SurfaceContainer],.58);
    rounded(pill,12);pill.userInteractionEnabled=0;[tabs addSubview:pill];[self.view addSubview:tabs];
    for(NSInteger i=0;i<2;i++){
      if(page==pages[i]){
        UIView *selection=[UIView new];selection.frame=R(i*cell+2,7,cell-4,30);
        selection.backgroundColor=visualColor(materialRoles[OnSurface],materialDark?.14:.10);
        rounded(selection,10);selection.userInteractionEnabled=0;[tabs addSubview:selection];
      }
      UIButton *b=[self button:tabs rect:R(i*cell,0,cell,44)
                       title:i==0?nil:titles[i] action:@selector(panel:) fill:0];
      b.titleLabel.font=[UIFont systemFontOfSize:14 weight:.20];
      if(i==0){
        int ink=LunavoInk;
        double x=(cell-3-66)/2;
        lyricsGlyph(b,R(x+2,14,16,16),ink);
        UILabel *caption=label(b,R(x+22,0,44,44),titles[i],14,ink);
        caption.font=[UIFont systemFontOfSize:14 weight:.20];caption.textAlignment=1;
        caption.adjustsFontSizeToFitWidth=1;caption.minimumScaleFactor=.78;caption.isAccessibilityElement=0;
        b.accessibilityLabel=@"Текст песни";
      }
      b.tag = pages[i];
      if(page==pages[i])b.accessibilityTraits|=UIAccessibilityTraitSelected;
    }
  } else {
    NSString *title=page==Home?@"Моя волна":page==Collection?@"Коллекция":
      page==Search?@"Поиск":page==Prefs?@"Профиль":page==Likes?@"Мне нравится":
      page==Recordings?@"Сохранённые":page==PlaylistSongs?@"Плейлист":page==Services?[self serviceTitle]:@"Очередь";
    UILabel *pageTitle=label(self.view,R(18,y,w-42,44),title,32,LunavoInk);if(page==Services){pageTitle.adjustsFontSizeToFitWidth=1;pageTitle.minimumScaleFactor=.72;}
    art(self.view,R(width-48,y+7,30,30),logo,10);
  }
  status = nil;updateBanner=nil;
  lyricsLoader = nil;
  if (page == Lyrics) {
    art(self.view,R(22,y+56,50,50),cover?:logo,11);
    UILabel *headerTitle=label(self.view,R(84,y+55,width-106,29),str(get(track,@"title")),18,LunavoInk);
    headerTitle.font=[UIFont systemFontOfSize:18 weight:.55];headerTitle.adjustsFontSizeToFitWidth=1;headerTitle.minimumScaleFactor=.82;
    label(self.view,R(84,y+83,width-106,21),artists(track),14,LunavoMutedInk);
    if(track){lyricsTrackMenuButton=[self trackButton:self.view rect:R(18,y+53,width-36,56) row:0];
      lyricsTrackMenuButton.accessibilityLabel=F(@"Меню трека · %@",str(get(track,@"title")));}

  } else {
    headerStatusVisible=[self showsHeaderStatus:message];
    status=label(self.view,R(20,y+44,w-4,20),message,13,LunavoMutedInk);
    if(page==Now)status.hidden=[self hideNowStatus:message];
    else if(!full)status.hidden=!headerStatusVisible;
  }
  double end = height - bottom - 6;
  if (full) {
    BOOL editorial=page==Now||page==Lyrics;
    double extra=page==Now?nowFooterExtra(height-top-bottom):0;
    double footerH=editorial?(page==Now?198+extra:154):124;
    end -= footerH+4;
    UIView *footer = [UIView new];
    footer.frame = R(16,end,width-32,footerH);
    if(!editorial){footer.backgroundColor=rgb(LunavoPanel);rounded(footer,LunavoPanelRadius);}
    [self.view addSubview:footer];
    double fw = width-32, cx = fw/2;
    progress = [UISlider new];
    double inset=editorial?6:16;
    progress.frame = R(inset,1,fw-2*inset,44);
    progress.accessibilityLabel=@"Позиция воспроизведения";
    progress.minimumTrackTintColor=progress.maximumTrackTintColor=visualColor(0,0);
    progress.thumbTintColor=rgb(LunavoAccent);
    [progress addTarget:self action:@selector(commitSeek:) forControlEvents:64 | 128];
    [progress addTarget:self action:@selector(seekChanged:) forControlEvents:CHANGE];
    seekRibbon=[LunavoRibbon new];seekRibbon.frame=progress.frame;seekRibbon.large=1;seekRibbon.editorial=editorial;
    seekRibbon.userInteractionEnabled=0;seekRibbon.opaque=0;[footer addSubview:seekRibbon];
    [footer addSubview:progress];
    timerLabel = label(footer,R(inset,editorial?33:46,60,18),@"0:00",12,LunavoAccent);
    durationLabel = label(footer,R(fw-60-inset,editorial?33:46,60,18),@"–:––",12,LunavoMutedInk);
    durationLabel.textAlignment=2;
    [self displayPosition];
    double control=editorial?56:50,cy=editorial?81+extra*.23:91,step=editorial?fw*.19:86;
    UIButton *previousButton=[self icon:footer rect:R(cx-step-24,cy-24,48,48) name:@"backward.end.fill"
        action:@selector(prev) fill:editorial?0:LunavoRaisedPanel];previousButton.accessibilityLabel=@"Предыдущий трек";
    playButton=[self icon:footer rect:R(cx-control/2,cy-control/2,control,control)
        name:wantsPlay?@"pause.fill":@"play.fill" action:@selector(toggle) fill:LunavoAccent];
    playButton.accessibilityLabel=wantsPlay?@"Пауза":@"Воспроизвести";
    UIButton *nextButton=[self icon:footer rect:R(cx+step-24,cy-24,48,48) name:@"forward.end.fill"
        action:@selector(next) fill:editorial?0:LunavoRaisedPanel];nextButton.accessibilityLabel=@"Следующий трек";
    if(editorial){
      [previousButton setImage:editorialControlImage(@"backward.end.fill",48) forState:0];
      [playButton setImage:editorialControlImage(wantsPlay?@"pause.fill":@"play.fill",control) forState:0];
      [nextButton setImage:editorialControlImage(@"forward.end.fill",48) forState:0];
    }
    if(editorial) {
      [self editorialIcon:footer rect:R(2,cy-22,44,44) name:@"shuffle" action:@selector(shuffle) fill:0].accessibilityLabel=@"Перемешать";
      TrackRepeatMode repeat=[self playbackRepeatMode];
      UIButton *loopButton=[self editorialIcon:footer rect:R(fw-46,cy-22,44,44) name:repeat==RepeatOne?@"repeat.1":@"repeat" action:@selector(loop) fill:repeat==RepeatOff?0:LunavoSecondaryPanel];
      loopButton.accessibilityLabel=repeat==RepeatOne?@"Повторять трек":repeat==RepeatAll?@"Повторять очередь":@"Повтор выключен";
      if(repeat!=RepeatOff)loopButton.accessibilityTraits|=UIAccessibilityTraitSelected;
      NSString *tid=sid(track);BOOL saving=[saveID isEqualToString:tid],saved=[self savedEntry:tid]!=nil;
      BOOL accountTrack=track&&!get(track,@"local"),canDislike=accountTrack&&uid.length;
      BOOL canSave=saving||saved||(!batchActive&&[self canSaveID:tid]);
      NSInteger count=accountTrack+canDislike+canSave;
      if(count){
        double cell=fw/(count+1),x=cell;
        if(accountTrack){BOOL likedNow=[self liked];UIButton *b=[self editorialIcon:footer rect:R(x-22,110+extra*.56,44,44)
            name:likedNow?@"heart.fill":@"heart" action:@selector(like) fill:0];x+=cell;
          b.accessibilityLabel=@"Мне нравится";if(likedNow){b.tintColor=rgb(LunavoAccent);b.accessibilityTraits|=UIAccessibilityTraitSelected;}}
        if(canDislike){BOOL disliked=[self trackDisliked:track];UIButton *b=[self editorialIcon:footer rect:R(x-22,110+extra*.56,44,44)
            name:disliked?@"hand.thumbsdown.fill":@"hand.thumbsdown" action:@selector(dislikeCurrent) fill:0];x+=cell;
          b.accessibilityLabel=disliked?@"Отменить дизлайк":@"Не рекомендовать";if(disliked){b.tintColor=rgb(LunavoAccent);b.accessibilityTraits|=UIAccessibilityTraitSelected;}}
        if(canSave)[self editorialIcon:footer rect:R(x-22,110+extra*.56,44,44) name:saving?@"xmark.circle":saved?@"trash":@"arrow.down.to.line"
            action:@selector(saveCurrent) fill:0].accessibilityLabel=saving?@"Отменить загрузку":saved?@"Удалить из сохранённых":@"Сохранить офлайн";
      }
      if(page==Now){
        SystemVolumeLayout vol=systemVolumeLayout(fw-12);
        symbolView(footer,R(6,164+extra*.83,22,22),@"speaker.wave.2.fill",LunavoMutedInk);
        if(!systemVolumeView){
          systemVolumeView=[MPVolumeView new];systemVolumeView.showsVolumeSlider=1;systemVolumeAccent=-1;
        }
        // Keep the OS control attached to a stable root rather than the transient footer.
        if(systemVolumeView.superview!=self.view)[self.view addSubview:systemVolumeView];
        CGRect frame=R(16+6+vol.x,end+154+extra*.83,vol.width,vol.height),previousFrame=systemVolumeView.frame;
        if(frame.origin.x!=previousFrame.origin.x||frame.origin.y!=previousFrame.origin.y||
            frame.size.width!=previousFrame.size.width||frame.size.height!=previousFrame.size.height)systemVolumeView.frame=frame;
        if(systemVolumeView.hidden)systemVolumeView.hidden=0;
      }
    }
  }
  if (!full) {
    end -= 48;
    double edge = 16, circle = 44, gap = 4;
    double pill = navPillWidth(width);
    const NSInteger destinations[] = { Home, Collection, Search, Prefs };
    NSArray *names = @[ @"Моя волна", @"Коллекция", @"Поиск", @"Профиль" ];
    NSArray *glyphs = @[ @"waveform", @"square.stack.fill", @"magnifyingglass", @"person.crop.circle.fill" ];
    double left = edge;
    for (NSInteger i = 0; i < 4; i++) {
      double dw = i < 2 ? pill : circle;
      NSInteger navPage=page==Services?serviceOrigin:page;
      if(page==Services&&(navPage==Now||navPage==Lyrics))navPage=previous;
      BOOL active=navPage==destinations[i]||(destinations[i]==Collection&&(navPage==Likes||navPage==Queue||navPage==Recordings||navPage==PlaylistSongs||navPage==Services));
      UIButton *b = [self button:self.view rect:R(left,end,dw,44) title:nil action:@selector(tab:)
                         fill:active ? LunavoAccent : LunavoPanel];
      b.tag = destinations[i];
      b.accessibilityLabel = names[i];
      if(active){b.accessibilityTraits|=UIAccessibilityTraitSelected;activeNav=b;}
      if (i >= 2) {
        symbolView(b,R((dw-22)/2,11,22,22),glyphs[i],active ? LunavoOnAccent : LunavoInk);
      } else {
        BOOL badge = dw >= 117;
        if (badge) {
          UIView *tile = [UIView new];
          tile.frame = R(6,8,28,28);
          tile.userInteractionEnabled = 0;
          rounded(tile,9);
          if(active)tile.backgroundColor=rgb(LunavoAccent);
          [b addSubview:tile];
          symbolView(tile,R(5,5,18,18),glyphs[i],active ? LunavoOnAccent : LunavoInk);
        }
        double x = badge ? 34 : 2;
        label(b,R(x,0,dw-x-2,44),names[i],dw < 117 ? 13 : 14,active?LunavoOnAccent:LunavoInk).textAlignment = 1;
      }
      left += dw + gap;
    }
    end -= 8;
    if (track) {
      end -= LunavoDockHeight+4;
      double dw = width - 32;
      UIView *dock = miniDock=[UIView new];
      dock.frame = R(16,end,dw,LunavoDockHeight);
      dock.backgroundColor = rgb(LunavoPanel);
      rounded(dock,LunavoDockRadius);
      [self.view addSubview:dock];
      miniViewport=[UIView new];miniViewport.frame=R(0,0,dw-110,LunavoDockHeight);miniViewport.clipsToBounds=1;[dock addSubview:miniViewport];
      miniContent=[UIView new];miniContent.frame=miniViewport.bounds;[miniViewport addSubview:miniContent];
      dockImage = art(miniContent,R(9,12,48,48),cover ?: logo,LunavoMiniCoverRadius);
      label(miniContent,R(65,10,dw-183,23),str(get(track,@"title")),16,LunavoInk);
      miniSubtitle=label(miniContent,R(65,32,dw-183,20),[self miniSubtitleText],13,LunavoMutedInk);
      ribbon = [LunavoRibbon new];
      ribbon.frame = R(65,52,dw-183,8);
      ribbon.opaque=0;ribbon.userInteractionEnabled=0;
      [miniContent addSubview:ribbon];
      [self displayPosition];
      miniOpenButton=[self trackButton:miniViewport rect:R(0,0,dw-110,LunavoDockHeight) row:0];
      miniContent.accessibilityElementsHidden=1;
      [self updateMiniVersionLabel];
      [self installMiniSwipes:miniOpenButton];
      playButton = [self icon:dock rect:R(dw-110,10,52,52)
                         name:wantsPlay ? @"pause.fill" : @"play.fill"
                       action:@selector(toggle) fill:LunavoAccent];
      playButton.accessibilityLabel = wantsPlay?@"Пауза":@"Воспроизвести";
      [self icon:dock rect:R(dw-54,14,44,44) name:@"forward.end.fill" action:@selector(next) fill:0]
          .accessibilityLabel=@"Следующий трек";
    }
  }
  double bodyTop=y+(page==Lyrics?118:page==Now?68:full?72:(headerStatusVisible?66:44));
  double bannerHeight=iosUpdateBannerHeight(full,updateVersion.length>0);
  if(bannerHeight){
    updateBanner=[UIView new];updateBanner.frame=R(18,bodyTop,w,bannerHeight);
    [self.view addSubview:updateBanner];
    UIButton *notice=[self button:updateBanner rect:R(0,0,w,44)
        title:F(@"Доступно обновление · %@",updateVersion) action:@selector(openRelease) fill:LunavoSecondaryPanel];
    notice.accessibilityLabel=F(@"Доступно обновление iOS %@. Открыть релиз на GitHub",updateVersion);
    UILabel *note=label(updateBanner,R(0,44,w,20),@"Неподписанная IPA · нужна подпись",12,LunavoMutedInk);note.textAlignment=1;
    bodyTop+=bannerHeight;
  }
  double h=end-bodyTop-4;
  body = [UIScrollView new];
  if(page==Now)body.scrollEnabled=0;
  if (page == Lyrics)
    body.delegate = (id)self;
  bodyDefaultFrame = R(18,bodyTop,w,h);
  body.frame = bodyDefaultFrame;
  [self.view addSubview:body];
  double pos = 0;
  if (page == Prefs || page == Search) {
    BOOL auth = page == Prefs;
    if(!auth){
      UIView *searchCard=[UIView new];searchCard.frame=R(0,4,w,52);
      searchCard.backgroundColor=rgb(LunavoPanel);rounded(searchCard,LunavoPanelRadius);[body addSubview:searchCard];
      field=[self input:searchCard y:2 hint:@"Трек, альбом, исполнитель" text:query];
      field.frame=R(8,2,w-66,48);field.returnKeyType=6;
      [self icon:searchCard rect:R(w-48,2,48,48) name:@"magnifyingglass"
          action:@selector(submit) fill:LunavoAccent].accessibilityLabel=@"Найти";
      NSArray *filters = @[ @"Всё", @"Треки", @"Альбомы", @"Артисты" ];
      const NSInteger ids[] = {3,0,2,1};
      for (NSInteger k = 0; k < 4; k++) {
        UIButton *pill = [self button:body rect:R(k*w/4,66,w/4-3,44)
                                   title:filters[k] action:@selector(filter:)
                                    fill:ids[k] == searchMode ? LunavoAccent : LunavoPanel];
        pill.titleLabel.font = [UIFont systemFontOfSize:w < 340 ? 12 : 14 weight:0.35];
        pill.tag = ids[k];
        if(ids[k]==searchMode)pill.accessibilityTraits|=UIAccessibilityTraitSelected;
      }
      pos = 122;
      if (searchParent) {
        [self button:body
                rect:R(0, pos, w, 44)
               title:F(@"‹  %@", detailName)
              action:@selector(backResults)
                fill:LunavoRaisedPanel];
        pos += 54;
        if(detailEntity){[self button:body rect:R(0,pos,w,44) title:@"Избранное исполнителя / альбома" action:@selector(serviceFavoriteEntity) fill:LunavoSecondaryPanel];pos+=50;
          if(detailArtist){[self button:body rect:R(0,pos,w,44) title:@"Похожие исполнители" action:@selector(similarDetailArtists) fill:LunavoPanel];pos+=50;
            [self button:body rect:R(0,pos,w,44) title:serviceArtistDisliked(artistDislikeModels,detailEntity)?@"Рекомендовать исполнителя снова":@"Не рекомендовать исполнителя" action:@selector(dislikeDetailArtist) fill:LunavoPanel].enabled=!artistDislikeBusy;pos+=50;}}
      }
    } else {
      pos = 8;
      if (uid) {
        label(body, R(0, pos, w, 30),
              accountName.length ? accountName : @"Яндекс Музыка", 19,
              LunavoInk);
        pos += 38;
        [self button:body
                rect:R(0, pos, w, 46)
               title:@"Выйти из аккаунта"
              action:@selector(submit)
                fill:LunavoRaisedPanel];
        pos += 62;
      } else if (userCode.length) {
        UILabel *c = label(body, R(0, pos, w, 64), userCode, 32, LunavoAccent);
        c.textAlignment = 1;
        c.backgroundColor = rgb(LunavoPanel);
        rounded(c, 18);
        pos += 76;
        UILabel *help = label(body, R(0, pos, w, 62),
                              @"Вставьте код на странице Яндекса, подтвердите "
                              @"вход и вернитесь в Lunavo.",
                              15, LunavoMutedInk);
        help.numberOfLines = 3;
        pos += 70;
        [self button:body
                rect:R(0, pos, w, 50)
               title:@"Скопировать код и открыть Яндекс"
              action:@selector(openCode)
                fill:LunavoAccent];
        pos += 58;
        [self button:body
                rect:R(0, pos, w, 44)
               title:@"Отменить вход"
              action:@selector(cancelLogin)
                fill:LunavoPanel];
        pos += 55;
      } else {
        [self button:body
                rect:R(0, pos, w, 52)
               title:waiting ? @"Отменить вход" : @"Войти с Яндекс ID"
              action:waiting ? @selector(cancelLogin) : @selector(beginLogin)
                fill:LunavoAccent];
        pos += 68;
      }
      label(body,R(0,pos,w,36),@"Оформление",22,LunavoInk);pos+=42;
      label(body,R(0,pos,w,26),@"Тема",16,LunavoInk);pos+=30;
      NSArray *modes=@[@"Системная",@"Светлая",@"Тёмная"];double themeCell=(w-12)/3;
      for(NSInteger j=0;j<3;j++){UIButton *b=[self button:body rect:R(j*(themeCell+6),pos,themeCell,44) title:modes[j] action:@selector(themeModeChoice:) fill:j==themeMode?LunavoAccent:LunavoPanel];b.tag=j;if(j==themeMode)b.accessibilityTraits|=UIAccessibilityTraitSelected;}
      pos+=54;
      UISwitch *from=[self profileToggle:body width:w y:pos rowHeight:44 trailing:8 on:accentFromCover label:@"Цвет из обложки" action:@selector(themeCoverChoice:)];
      UILabel *fromTitle=label(body,R(0,pos,from.frame.origin.x-12,44),@"Цвет из обложки",17,LunavoInk);fromTitle.numberOfLines=2;
      pos+=50;
      label(body,R(0,pos,w,26),accentFromCover?@"Резервный цвет":@"Акцентный цвет",16,LunavoInk);pos+=30;
      const int seeds[]={0xffcc00,0xff6d00,0xe8175d,0x9c4dff,0x6750a4,0x00a3ff,0x00bfa5,0x1db954};
      double swatchCell=w/4;
      for(NSInteger j=0;j<8;j++){UIButton *swatch=[self button:body rect:R((j%4)*swatchCell+(swatchCell-44)/2,pos+(j/4)*48,44,44) title:seeds[j]==customSeed?@"✓":nil action:@selector(themeSeedChoice:) fill:0];swatch.backgroundColor=visualColor(seeds[j],1);[swatch setTitleColor:visualColor(lunavoContrastInk(seeds[j]),1) forState:0];swatch.tag=seeds[j];swatch.accessibilityLabel=F(@"Акцент #%06X",seeds[j]);if(seeds[j]==customSeed)swatch.accessibilityTraits|=UIAccessibilityTraitSelected;}
      pos+=104;
      NSArray *groups=@[@[@"По обложке",@"Спокойная",@"Яркая",@"Выразительная",@"Точная",@"Нейтральная",@"Монохром"],
        @[@"Шторка",@"Волна от обложки",@"Растворение",@"Перетекание"],
        @[@"Мягкое",@"Матовое стекло",@"Градиент",@"Пятна"]];
      NSArray *groupTitles=@[@"Цветовая схема",@"Смена цветов и фона",@"Фон из обложки"];
      NSInteger selected[]={visualScheme,visualTransition,visualBackdrop};
      for(NSInteger g=0;g<3;g++){
        label(body,R(0,pos,w,26),groupTitles[g],16,LunavoInk);pos+=30;
        NSArray *items=groups[g];NSInteger cols=g==0?3:2;
        double cell=(w-(cols-1)*6)/cols;
        for(NSUInteger j=0;j<items.count;j++){
          UIButton *b=[self button:body rect:R((j%cols)*(cell+6),pos+(j/cols)*50,cell,44)
            title:items[j] action:@selector(visualChoice:) fill:j==selected[g]?LunavoAccent:LunavoPanel];
          b.titleLabel.font=[UIFont systemFontOfSize:g==0?12:14 weight:.40];
          b.titleLabel.adjustsFontSizeToFitWidth=1;b.titleLabel.minimumScaleFactor=.72;
          b.tag=g*100+j;if(j==selected[g])b.accessibilityTraits|=UIAccessibilityTraitSelected;
        }
        pos+=((items.count+cols-1)/cols)*50+8;
      }
      NSArray *sliderTitles=@[@"Размытие фона плеера",@"Плавание размытия"];
      double sliderValues[]={visualBlur,visualDrift};
      for(NSInteger j=0;j<2;j++){
        label(body,R(0,pos,w-54,28),sliderTitles[j],16,LunavoInk);
        visualValueLabels[j]=label(body,R(w-56,pos,56,28),F(@"%.0f%%",sliderValues[j]*100),14,LunavoAccent);
        visualValueLabels[j].textAlignment=2;
        pos+=30;UISlider *slider=[UISlider new];slider.frame=R(0,pos,w,44);slider.value=sliderValues[j];
        slider.tag=j;slider.tintColor=rgb(LunavoAccent);slider.accessibilityLabel=sliderTitles[j];
        [slider addTarget:self action:@selector(visualSlider:) forControlEvents:CHANGE|64|128];
        [body addSubview:slider];pos+=50;
      }
      NSArray *toggleTitles=@[@"Рамка обложки вращается",@"Обложка дышит в такт",@"Атмосферный фон"];
      NSArray *toggleHints=@[@"Картинка остаётся неподвижной",@"Пульсация по уровню звука",@"Цвета обложки за приложением"];
      BOOL onValues[]={visualSpin,visualPulse,visualAtmosphere};
      for(NSInteger j=0;j<3;j++){
        UISwitch *sw=[self profileToggle:body width:w y:pos rowHeight:62 trailing:8 on:onValues[j] label:toggleTitles[j] action:@selector(visualToggle:)];sw.tag=j;
        double textWidth=sw.frame.origin.x-12;
        UILabel *title=label(body,R(0,pos,textWidth,38),toggleTitles[j],15,LunavoInk);title.numberOfLines=2;
        label(body,R(0,pos+38,textWidth,24),toggleHints[j],11,LunavoMutedInk).numberOfLines=2;
        pos+=68;
      }
      soundSettingsTop=pos;
      UISwitch *lossless=[self profileToggle:body width:w y:pos rowHeight:44 trailing:8 on:losslessPreferred() label:@"Без потерь при наличии" action:@selector(quality:)];
      label(body,R(0,pos,lossless.frame.origin.x-12,44),@"Без потерь при наличии",16,LunavoInk).numberOfLines=2;
      pos += 58;
      fadeLabel =
          label(body, R(0, pos, w, 28),
                F(@"Плавный переход · %.0f с", fadeLength), 16, LunavoInk);
      pos += 34;
      UISlider *fade = [UISlider new];
      fade.frame = R(0, pos, w, 44);fade.accessibilityLabel=@"Плавный переход";
      fade.value = fadeLength / 12;
      fade.tintColor = rgb(LunavoAccent);
      [fade addTarget:self action:@selector(fade:) forControlEvents:CHANGE];
      [body addSubview:fade];
      pos += 50;
      UISwitch *eq=[self profileToggle:body width:w y:pos rowHeight:44 trailing:8 on:eqEnabled label:@"Эквалайзер" action:@selector(enableEQ:)];
      UILabel *eqTitle=label(body,R(0,pos,eq.frame.origin.x-12,44),@"Эквалайзер",22,LunavoInk);eqTitle.adjustsFontSizeToFitWidth=1;eqTitle.minimumScaleFactor=.8;
      pos += 50;
      if (eqEnabled) {
        NSArray *presets = @[ @"Бас", @"Вокал", @"Рок", @"Электроника" ];
        for (int k = 0; k < 4; k++) {
          UIButton *b =
              [self button:body
                      rect:R((k % 2) * w / 2, pos + (k / 2) * 50, w / 2 - 5, 44)
                     title:presets[k]
                    action:@selector(preset:)
                      fill:LunavoSecondaryPanel];
          curveButtons[k] = b;
          b.tag = k;
        }
        [self highlightCurve];
        pos += 104;
        label(body,R(0,pos,w,30),@"Нажмите значение, чтобы сбросить полосу",12,LunavoMutedInk);pos+=34;
        EQRowLayout g=eqRowLayout(w);
        for (int j = 0; j < 10; j++) {
          label(body, R(0, pos, g.frequencyW, 44),
                centers[j] < 1000 ? F(@"%d Гц", centers[j])
                                  : F(@"%d кГц", centers[j] / 1000),
                14, LunavoMutedInk);
          UISlider *slider=eqSliders[j]=[UISlider new];slider.tag=j;
          slider.frame=R(g.sliderX,pos,g.sliderW,44);slider.tintColor=rgb(LunavoAccent);
          [slider addTarget:self action:@selector(band:) forControlEvents:CHANGE];
          [slider addTarget:self action:@selector(eqEditEnded:) forControlEvents:64|128|256];
          [body addSubview:slider];
          UIButton *reset=gainButtons[j]=[self button:body rect:R(g.gainX,pos,g.gainW,44)
             title:nil action:@selector(resetBand:) fill:LunavoSecondaryPanel];reset.tag=j;
          reset.titleLabel.font=[UIFont systemFontOfSize:13 weight:.35];
          [self updateBandControl:j];
          pos += 50;
        }
        [self button:body
                rect:R(0, pos, w, 44)
               title:@"Сбросить полосы"
              action:@selector(flat)
                fill:LunavoRaisedPanel];
        pos += 62;
      }
      UIView *module=[UIView new];module.frame=R(0,pos,w,132);
      module.backgroundColor=rgb(LunavoPanel);rounded(module,22);[body addSubview:module];
      s3EnabledSwitch=[self profileToggle:module width:w y:6 rowHeight:44 trailing:14 on:fckCensorEnabled() label:@"F#ck Censor" action:@selector(personal:)];
      UILabel *moduleTitle=label(module,R(14,8,s3EnabledSwitch.frame.origin.x-26,40),@"F#ck Censor",22,LunavoInk);moduleTitle.adjustsFontSizeToFitWidth=1;moduleTitle.minimumScaleFactor=.8;
      label(module,R(14,48,w-28,22),@"Обновление списка: каждую минуту",13,LunavoMutedInk);
      s3Status=label(module,R(14,76,w-28,46),s3Message?: (s3EnabledSwitch.on?
          @"Ожидаем обновления списка":@"Выключено"),14,LunavoMutedInk);
      s3Status.numberOfLines=2;pos+=144;
    }
  }
  if (page == Home) {
    WaveLayout g=waveLayout(w);
    UIView *scene=[UIView new];scene.frame=R(0,4,w,g.height);
    [body addSubview:scene];
    LunavoWaveHalo *ring=[LunavoWaveHalo new];ring.frame=R(0,0,w,g.height);
    ring.opaque=0;ring.userInteractionEnabled=0;[scene addSubview:ring];
    double midX=w/2,midY=g.height/2,side=g.core;
    UIView *core=[UIView new];core.frame=R(midX-side/2,midY-side/2,side,side);
    core.backgroundColor=rgb(LunavoSecondaryPanel);[scene addSubview:core];maskPlayerCover(core);
    double playSide=side*.57;
    waveButton=[self icon:core rect:R((side-playSide)/2,(side-playSide)/2,playSide,playSide)
        name:@"play.fill" action:@selector(wave) fill:LunavoAccent];
    NSArray *titles=@[@"Занятие",@"Характер",@"Настроение",@"Язык"];
    NSArray *glyphs=@[@"figure.walk",@"sparkles",@"face.smiling",@"globe"];
    const int colors[]={LunavoAlternateCard,LunavoAccentCard,LunavoSecondaryPanel,LunavoSecondaryPanel};
    const int foreground[]={LunavoOnAlternateCard,LunavoOnAccentCard,LunavoOnSecondaryPanel,LunavoOnSecondaryPanel};
    for(NSInteger n=0;n<4;n++){
      double a=(n+.5)*1.57079632679;
      BOOL on=(filtersOpen&&n==filterGroup)||[DEF stringForKey:[self waveKey:n]].length;
      UIButton *b=[self button:scene
          rect:R(midX+g.radius*cos(a)-g.satelliteW/2,midY+g.radius*sin(a)-g.satelliteH/2,g.satelliteW,g.satelliteH)
          title:nil action:@selector(orbitGroup:) fill:on?LunavoAccent:colors[n]];
      rounded(b,g.satelliteH*.40);b.tag=n;b.accessibilityLabel=titles[n];if(on)b.accessibilityTraits|=UIAccessibilityTraitSelected;
      symbolView(b,R((g.satelliteW-22)/2,8,22,22),glyphs[n],on?LunavoOnAccent:foreground[n]);
      label(b,R(3,g.satelliteH-27,g.satelliteW-6,23),titles[n],12,on?LunavoOnAccent:foreground[n]).textAlignment=1;
    }
    pos=4+g.height;    waveCaption = label(body,R(0,pos,w,26),@"",15,LunavoMutedInk);
    waveCaption.textAlignment = 1;
    [self updateWave];
    pos += 38;
    UIButton *joint=[self button:body rect:R(0,pos,w,52) title:nil action:@selector(chooseJointWave) fill:LunavoSecondaryPanel];
    rounded(joint,LunavoRowRadius);symbolView(joint,R(16,14,24,24),@"person.2.fill",LunavoOnSecondaryPanel);
    label(joint,R(52,0,w-100,52),roomPickerLoading?@"Загрузка…":@"Совместная волна",17,LunavoOnSecondaryPanel).isAccessibilityElement=0;
    symbolView(joint,R(w-34,16,20,20),@"chevron.down",LunavoOnSecondaryPanel);joint.accessibilityLabel=@"Совместная волна · выбрать волну";joint.enabled=!roomPickerLoading;pos+=62;
    if (filtersOpen) {
      for (NSInteger g = 0; g < 4; g++) {
        if (g != filterGroup) continue;
        label(body, R(2, pos, w, 38), titles[g], 20, LunavoInk);
        pos += 42;
        NSArray *items = waveGroups[g];
        NSString *selected = [DEF stringForKey:[self waveKey:g]];
        for (NSUInteger j = 0; j < items.count; j++) {
          NSArray *choice = items[j];
          BOOL on = [selected isEqualToString:choice[1]];
          UIButton *b = [self button:body
                                rect:R((j % 2) * (w + 8) / 2,
                                       pos + (j / 2) * 50, (w - 8) / 2, 44)
                               title:choice[0]
                              action:@selector(selectFilter:)
                                fill:on ? LunavoAccent : LunavoPanel];
          b.tag = g * 100 + j;if(on)b.accessibilityTraits|=UIAccessibilityTraitSelected;
        }
        pos += ((items.count + 1) / 2) * 50 + 8;
      }
      [self button:body
              rect:R(0, pos, w, 46)
             title:@"Сбросить настройки волны"
            action:@selector(resetFilters)
              fill:LunavoSecondaryPanel];
      pos += 60;
    }
    displayedPins=[[self trackWavePins] copy];
    if(displayedPins.count){
      label(body,R(2,pos,w,36),@"Закреплённые волны",22,LunavoInk);pos+=42;
      for(NSUInteger i=0;i<displayedPins.count;i++){
        id pin=displayedPins[i];UIButton *card=[self button:body rect:R(0,pos,w,64) title:nil action:@selector(openPinnedWave:) fill:LunavoPanel];
        rounded(card,LunavoRowRadius);card.tag=i;
        UIView *tile=[UIView new];tile.frame=R(8,8,48,48);tile.userInteractionEnabled=0;tile.backgroundColor=rgb(LunavoAccentCard);rounded(tile,14);[card addSubview:tile];
        symbolView(tile,R(12,12,24,24),@"radio",LunavoOnAccentCard);
        NSString *name=str(get(pin,@"title"));label(card,R(68,6,w-120,26),name,16,LunavoInk);
        label(card,R(68,34,w-120,21),artists(pin).length?artists(pin):@"Моя волна по треку",13,LunavoMutedInk);
        symbolView(card,R(w-34,20,20,24),@"play.fill",LunavoAccent);card.accessibilityLabel=F(@"Моя волна · %@",name);pos+=72;
      }
    }
    [self button:body
            rect:R(0, pos, w, 50)
           title:@"История"
          action:@selector(showCloudHistory)
            fill:LunavoRaisedPanel];
    pos += 60;
    if (!uid) {
      [self button:body
              rect:R(0, pos, w, 46)
             title:@"Войти в Яндекс Музыку"
            action:@selector(login)
              fill:LunavoPanel];
      pos += 54;
    }
  }
  if (page == Collection) {
    NSArray *titles=@[@"Мне нравится",@"Сохранённые",@"История",@"Очередь"];
    NSArray *glyphs=@[@"heart.fill",@"arrow.down.circle.fill",@"clock.fill",@"music.note.list"];
    NSArray *subtitles=@[@"Любимые треки",@"Без интернета",@"Яндекс Музыка",@"Что играет дальше"];
    NSInteger dest[]={Likes,Recordings,Services,Queue};
    BOOL showSaved=recordings.count||savedIndexError||[self anyDownloads]||saveTask||batchActive;
    double cw=showSaved?(w-8)/2:w;pos=4;
    for(NSInteger i=0;i<(showSaved?2:1);i++){
      UIButton *card=[self button:body rect:R(i*(cw+8),pos,cw,118) title:nil action:@selector(tab:) fill:i==0?LunavoAccentCard:LunavoAlternateCard];
      rounded(card,LunavoCardRadius);card.tag=dest[i];card.accessibilityLabel=titles[i];
      UIView *tile=[UIView new];tile.frame=R(12,12,46,46);
      tile.backgroundColor=rgb(i==0?LunavoAccent:LunavoAlternateAccent);tile.userInteractionEnabled=0;rounded(tile,15);
      [card addSubview:tile];symbolView(tile,R(11,11,24,24),glyphs[i],i==0?LunavoOnAccent:LunavoOnAlternateAccent);
      UILabel *cardTitle=label(card,R(12,65,cw-24,23),titles[i],cw<145?14:16,i==0?LunavoOnAccentCard:LunavoOnAlternateCard);cardTitle.adjustsFontSizeToFitWidth=1;cardTitle.minimumScaleFactor=.65;
      label(card,R(12,89,cw-24,18),subtitles[i],12,i==0?LunavoOnAccentCard:LunavoOnAlternateCard);
    }
    pos+=132;
    for(NSInteger i=2;i<4;i++){
      UIButton *row=[self button:body rect:R(0,pos,w,64) title:nil
          action:i==2?@selector(showCloudHistory):@selector(tab:) fill:LunavoMutedPanel];
      rounded(row,LunavoRowRadius);row.tag=dest[i];row.accessibilityLabel=titles[i];
      UIView *tile=[UIView new];tile.frame=R(8,8,48,48);tile.backgroundColor=rgb(LunavoSecondaryPanel);
      tile.userInteractionEnabled=0;rounded(tile,16);[row addSubview:tile];
      symbolView(tile,R(12,12,24,24),glyphs[i],LunavoOnSecondaryPanel);
      label(row,R(68,8,w-110,24),titles[i],17,LunavoInk);
      label(row,R(68,33,w-110,20),subtitles[i],13,LunavoMutedInk);
      symbolView(row,R(w-34,22,20,20),@"chevron.right",LunavoMutedInk);
      pos+=72;
    }
    UIButton *playlists=[self button:body rect:R(0,pos,w,64) title:nil action:@selector(showManagedPlaylists) fill:LunavoMutedPanel];
    rounded(playlists,LunavoRowRadius);playlists.accessibilityLabel=@"Мои плейлисты";
    UIView *tile=[UIView new];tile.frame=R(8,8,48,48);tile.userInteractionEnabled=0;tile.backgroundColor=rgb(LunavoSecondaryPanel);rounded(tile,16);[playlists addSubview:tile];
    symbolView(tile,R(12,12,24,24),@"music.note.list",LunavoOnSecondaryPanel);label(playlists,R(68,8,w-110,24),@"Мои плейлисты",17,LunavoInk);
    label(playlists,R(68,33,w-110,20),@"Создать, открыть или удалить",13,LunavoMutedInk);symbolView(playlists,R(w-34,22,20,20),@"chevron.right",LunavoMutedInk);pos+=72;
    pos=[self serviceEntry:pos width:w section:ServiceArtists title:@"Любимые исполнители"];
    pos=[self serviceEntry:pos width:w section:ServiceDislikedArtists title:@"Не рекомендовать исполнителей"];
    pos=[self serviceEntry:pos width:w section:ServiceAlbums title:@"Любимые альбомы"];
    pos=[self serviceEntry:pos width:w section:ServiceRooms title:@"Совместная волна"];
  }
  if(page==Services)pos=[self drawMusicServices:w];
  if(page==PlaylistSongs){
    [self button:body rect:R(0,4,w,44) title:@"‹ Мои плейлисты" action:@selector(backToPlaylists) fill:LunavoPanel];
    art(body,R(0,56,70,70),servicePlaylistCover?:logo,16);label(body,R(82,60,w-82,32),str(get(activePlaylist,@"title")),21,LunavoInk);
    label(body,R(82,94,w-82,24),@"Плейлист",13,LunavoMutedInk);pos=136;
    if([self serviceOwnPlaylist:activePlaylist]){[self button:body rect:R(0,pos,w*.59-4,44) title:@"Загрузить обложку" action:@selector(serviceChooseCover) fill:LunavoPanel].enabled=!serviceCoverBusy;[self button:body rect:R(w*.59+4,pos,w*.41-4,44) title:@"Убрать" action:@selector(serviceClearCover) fill:LunavoPanel].enabled=!serviceCoverBusy;pos+=52;}
    if(activePlaylist)pos=[self serviceEntry:pos width:w section:ServiceRecommendations title:@"Рекомендации к плейлисту"];
    if(playlistLoading){label(body,R(0,pos,w,44),@"Загружаем плейлист…",15,LunavoMutedInk);pos+=52;}
    else if(playlistError.length){UILabel *note=label(body,R(0,pos,w,52),playlistError,15,LunavoMutedInk);note.numberOfLines=2;pos+=56;
      [self button:body rect:R(0,pos,w,44) title:@"Повторить" action:@selector(retryPlaylistSongs) fill:LunavoSecondaryPanel];pos+=50;}
  }
  if (page == Likes || page == Queue || page == Recordings) {
    pos=4;
    if(full&&page==Queue){label(body,R(0,0,w,42),@"Очередь",28,LunavoInk);pos=48;}
    if(page==Likes&&likesLoadNote.length){label(body,R(0,pos,w,50),likesLoadNote,14,LunavoMutedInk).numberOfLines=3;pos+=54;
      [self button:body rect:R(0,pos,w,44) title:readingLikes?@"Обновляем…":@"Повторить обновление" action:@selector(loadLikes) fill:LunavoPanel].enabled=!readingLikes;pos+=52;}
    else if(page==Likes&&readingLikes&&!likes.count){label(body,R(0,pos,w,42),@"Загружаем избранное…",15,LunavoMutedInk);pos+=48;}
    if(page==Likes&&(batchActive||[self canSaveFavorites])){
      batchButton=[self button:body rect:R(0,pos,w,48)
          title:batchActive?@"Остановить сохранение":@"Сохранить все доступные офлайн"
          action:@selector(saveFavorites) fill:LunavoSecondaryPanel];pos+=54;
      if(batchMessage.length){batchStatus=label(body,R(0,pos,w,46),batchMessage,13,LunavoMutedInk);batchStatus.numberOfLines=2;pos+=52;}
    }
    if (page == Recordings) {
      label(body,R(0,pos,w,42),savedIndexError?@"Список недоступен · файлы сохранены":@"Сохранённые из Lunavo · без интернета",15,LunavoMutedInk);pos+=46;
      if(saveTask){
        [self button:body rect:R(0,pos,w,46) title:@"Отменить загрузку"
            action:@selector(cancelSavedDownload) fill:LunavoRaisedPanel];pos+=56;
      }
    }
  }
  if (page == Search || page == Likes || page == Queue ||
      page == Recordings || page==PlaylistSongs) {
    NSArray *items = page == Queue    ? queue
                     : page == Likes  ? likes
                     : page == Search ? rows
                     : page == Recordings ? recordings : playlistSongs;
    displayedRows=[items copy];
    if(page==Likes)pos=[self drawLikesPager:pos width:w];
    if (!items.count&&!(page==Likes&&likesViewRows.count)&&!(page==PlaylistSongs&&(playlistLoading||playlistError.length))) {
      UIView *empty=[UIView new];empty.frame=R(0,pos,w,116);empty.backgroundColor=rgb(LunavoMutedPanel);
      rounded(empty,22);[body addSubview:empty];
      symbolView(empty,R(w/2-14,16,28,28),page==Search?@"magnifyingglass":@"music.note.list",LunavoMutedInk);
      UILabel *note=label(empty,R(12,52,w-24,52),
          page==Search?(query.length?(rows?@"Ничего не нашлось":@"Результаты появятся здесь"):@"Найдите трек, альбом или исполнителя"):page==Likes&&(likesLoadNote.length||readingLikes)?@"Записи пока не получены":@"Здесь пока пусто",
          15,LunavoMutedInk);note.numberOfLines=2;note.textAlignment=1;pos+=124;
    }
    NSUInteger start=clampListCursor(page==Queue?queueOffset:page==Recordings?recordingOffset:page==PlaylistSongs?playlistOffset:0,items.count);
    if(page==Queue)queueOffset=start;
    if(page==Recordings)recordingOffset=start;
    if(page==PlaylistSongs)playlistOffset=start;
    NSUInteger endRow = page==Likes&&likesViewRows?likesViewRows.count:items.count;
    if ((page == Queue || page == Recordings || page==PlaylistSongs) && items.count > 60) {
      if (endRow > start + 60)
        endRow = start + 60;
      label(body, R(52, pos, w - 104, 44),
            F(@"%lu–%lu из %lu", start + 1, endRow, items.count), 15, LunavoMutedInk)
          .textAlignment = 1;
      if(start){UIButton *b=[self icon:body rect:R(0,pos,44,44) name:@"chevron.left"
          action:@selector(pageSongs:) fill:LunavoRaisedPanel];b.tag=start-60;b.accessibilityLabel=@"Предыдущая страница";}
      if(endRow<items.count){UIButton *b=[self icon:body rect:R(w-44,pos,44,44) name:@"chevron.right"
          action:@selector(pageSongs:) fill:LunavoRaisedPanel];b.tag=endRow;b.accessibilityLabel=@"Следующая страница";}
      pos += 54;
    }
    rowsTop = pos;
    for (NSUInteger i = start; i < endRow; i++) {
      id projection=page==Likes&&likesViewRows?likesViewRows[i]:nil,disabled=get(projection,@"disabled");
      NSUInteger actionIndex=projection?[get(projection,@"index") integerValue]:i;
      id t = disabled?:items[actionIndex];
      NSInteger kind = page == Search && !searchParent ? [self resultKind:t] : 0;
      BOOL group = kind != 0;
      BOOL sameTrack=!disabled&&!group&&track&&[sid(t) isEqualToString:sid(track)];
      BOOL current=page==Queue?queueRowIsCurrent(i,index,sameTrack):sameTrack;
      UIView *row = [UIView new];
      row.frame = R(0,pos,w,TrackRowHeight);
      BOOL focused=page==Search&&searchParent&&detailFocusID.length&&[detailFocusID isEqualToString:sid(t)];
      row.backgroundColor = rgb(focused?LunavoAlternateCard:current?LunavoSecondaryPanel:LunavoMutedPanel);
      rounded(row,LunavoRowRadius);
      [body addSubview:row];
      double reserve = group||disabled ? 0 : 48;
      NSString *src = artURL(t, @"100x100");
      UIImage *preview =
          current && cover ? cover : [imageCache objectForKey:src];
      UIImageView *thumb = art(row,R(7,7,52,52), preview ?: logo, 14);
      thumb.tag = preview ? 1 : 0;
      [thumbs addObject:thumb];
      [images addObject:src];
      UILabel *rowTitle=label(row, R(68,9,w-82-reserve,24),
            str(get(t, group && kind == 1 ? @"name" : @"title")), 16,
            focused?LunavoOnAlternateCard:current?LunavoOnSecondaryPanel:LunavoInk);
      UILabel *rowSubtitle=label(row, R(68,34,w-82-reserve,20),
            disabled?(artists(t).length?F(@"%@ · Недоступен",artists(t)):@"Недоступен"):group && kind == 1 ? @"Исполнитель"
            : current && [self versionBadge] ? @"Без цензуры"
                                       : artists(t),
            13, focused?LunavoOnAlternateCard:current?LunavoOnSecondaryPanel:LunavoMutedInk);
      rowTitle.adjustsFontSizeToFitWidth=1;rowTitle.minimumScaleFactor=.82;rowSubtitle.adjustsFontSizeToFitWidth=1;rowSubtitle.minimumScaleFactor=.85;
      rowTitle.isAccessibilityElement=0;rowSubtitle.isAccessibilityElement=0;
      if(disabled){row.isAccessibilityElement=1;row.accessibilityLabel=F(@"%@ · %@",rowTitle.text,rowSubtitle.text);pos+=TrackRowStride;continue;}
      UIButton *b = group?[self button:row rect:R(0,0,w,TrackRowHeight) title:nil action:@selector(selectRow:) fill:0]
        :[self trackButton:row rect:R(0,0,w-reserve,TrackRowHeight) row:1];
      b.tag = actionIndex;
      b.accessibilityLabel=F(@"%@ · %@",rowTitle.text,current&&[self versionBadge]?F(@"%@ · Версия без цензуры",artists(t)):rowSubtitle.text);if(current)b.accessibilityTraits|=UIAccessibilityTraitSelected;
      if (!group) {
        UIButton *edit =
            [self icon:row
                  rect:R(w-48,11,44,44)
                  name:@"ellipsis"
                action:@selector(rowTrackMenu:)
                  fill:0];
        edit.tag = actionIndex;
        edit.accessibilityLabel = @"Меню трека";
      }
      pos+=TrackRowStride;
    }
    if(page==Likes&&favoriteRefs.count>ServiceLikesPageLimit&&endRow>8)pos=[self drawLikesPager:pos width:w];
  }
  if (page == Now) {
    double textW=w-16;
    UIFontMetrics *metrics=[UIFontMetrics defaultMetrics];
    UIFont *titleFont=[metrics scaledFontForFont:[UIFont systemFontOfSize:28 weight:.52]];
    UIFont *artistFont=[metrics scaledFontForFont:[UIFont systemFontOfSize:16 weight:.12]];
    UILabel *title=label(body,R(8,0,textW,40),str(get(track,@"title")),30,LunavoInk);
    UILabel *artist=label(body,R(8,0,textW,24),artists(track),17,LunavoMutedInk);
    title.font=titleFont;artist.font=artistFont;title.numberOfLines=2;artist.numberOfLines=2;
    double titleH=[title sizeThatFits:(CGSize){textW,10000}].height,artistH=[artist sizeThatFits:(CGSize){textW,10000}].height;
    NowLayout layout=nowLayout(w,h,titleH,artistH);double side=layout.cover;
    coverShell=[UIView new];coverShell.frame=R((w-side)/2,layout.coverY,side,side);[body addSubview:coverShell];
    nowImage=art(coverShell,R(3,3,side-6,side-6),highResCover?:cover?:logo,lunavoArtworkRadius(side-6));
    coverFrame=[LunavoCoverFrame new];coverFrame.frame=coverShell.bounds;
    coverFrame.opaque=0;coverFrame.userInteractionEnabled=0;[coverShell addSubview:coverFrame];
    if(track){LunavoTrackButton *artButton=[self trackButton:coverShell rect:coverShell.bounds row:0];
      artButton.accessibilityLabel=F(@"Меню трека · %@",str(get(track,@"title")));}
    title.frame=R(8,layout.titleY,textW,titleH);
    artist.frame=R(8,layout.titleY+titleH+2,textW,artistH);
    nowBadge=label(body,R(8,artist.frame.origin.y+artistH+4,80,18),@"Заменено",12,LunavoOnSecondaryPanel);
    nowBadge.textAlignment=1;nowBadge.backgroundColor=visualColor(materialRoles[OnSurface],materialDark?.15:.10);nowBadge.textColor=rgb(LunavoInk);rounded(nowBadge,9);
    nowBadge.accessibilityLabel=@"Версия без цензуры";nowBadge.hidden=[self versionBadge]==0;
    pos=layout.contentHeight;body.scrollEnabled=pos>h;[self requestHighResCover];
  }
  if (page == Lyrics) {
    activeLine=lastPaintLine=wordPaintLine=-1;wordPaintSpans=nil;lastPaintCurrent=lastPaintCompleted=-2;
    followAt=oldFollow;scrollTime=0;
    lastPaint = -1;
    followAgain=retainLyrics&&times.count;
    lyricViews = [NSMutableArray new];
    if (!lines.count) {
      LyricViewState state=lyricsViewState(lyricState,0,loading);
      BOOL canRetry=lyricCanRetry(state,player!=nil,localPlaybackPath.length||get(track,@"savedFile"));
      if(state==LyricSearching){
        lyricsLoader=[LunavoLyricsLoader new];lyricsLoader.frame=R((w-56)/2,(h-56)/2,56,56);
        lyricsLoader.opaque=0;lyricsLoader.userInteractionEnabled=0;
        lyricsLoader.isAccessibilityElement=1;lyricsLoader.accessibilityLabel=@"Загружаем текст";
        [body addSubview:lyricsLoader];
      }else{
        LyricsCardLayout g=lyricsCardLayout(w,h,canRetry);
        UIView *card=[UIView new];card.frame=R(g.x,g.y,g.w,g.h);
        card.backgroundColor=rgb(LunavoPanel);rounded(card,22);[body addSubview:card];
        UIView *tile=[UIView new];tile.frame=R((g.w-56)/2,22,56,56);
        tile.backgroundColor=rgb(LunavoAccentCard);rounded(tile,18);[card addSubview:tile];
        lyricsGlyph(tile,R(14,14,28,28),LunavoOnAccentCard);
        NSString *title=state==LyricIdle?@"Начните воспроизведение":state==LyricOffline?@"Текст недоступен офлайн":@"Текст не найден";
        UILabel *heading=label(card,R(10,88,g.w-20,48),title,20,LunavoInk);
        heading.numberOfLines=2;heading.textAlignment=1;heading.adjustsFontSizeToFitWidth=1;heading.minimumScaleFactor=.82;
        if(canRetry){
          UIButton *retry=[self button:card rect:R((g.w-124)/2,140,124,44) title:@"Повторить"
             action:@selector(retryLyrics) fill:LunavoSecondaryPanel];
          retry.accessibilityLabel=@"Повторить поиск текста";
        }
        pos=g.y+g.h;
      }
      body.scrollEnabled=pos>h;
    }
    // Natural opening: center a timed line only when prior content permits it.
    if(lines.count)pos=10;
    if(times.count){
      lyricFocusBar=[UIView new];lyricFocusBar.backgroundColor=rgb(LunavoAccent);rounded(lyricFocusBar,1.5);
      lyricFocusBar.userInteractionEnabled=0;lyricFocusBar.hidden=1;[body addSubview:lyricFocusBar];
    }
    double lx=times.count?16:6,lyricWidth=w-lx-6;
    UIFontMetrics *metrics=[UIFontMetrics defaultMetrics];
    lyricIdleFont=[metrics scaledFontForFont:[UIFont systemFontOfSize:20 weight:.05]];
    lyricActiveFont=[metrics scaledFontForFont:[UIFont systemFontOfSize:28 weight:.55]];
    UIFont *plainFont=[metrics scaledFontForFont:[UIFont systemFontOfSize:21 weight:.08]];
    lyricColors=lunavoEditorialLyricColors(materialRoles[Surface],materialRoles[OnSurface],materialRoles[Primary],visualBackdrop==2?0:coverSeed,materialDark);
    lyricJumpButtons=[NSMutableArray new];lyricRowsStart=pos;
    for(NSUInteger i=0;i<lines.count;i++){
      UILabel *line=label(body,R(lx,pos,lyricWidth,32),lines[i],20,times.count?lyricColors.upcoming:LunavoInk);
      line.numberOfLines=0;line.font=times.count?lyricIdleFont:plainFont;
      double textH=[line sizeThatFits:(CGSize){lyricWidth,10000}].height+4;
      double rowH=times.count?lyricTapRowHeight(textH):textH+13;
      line.frame=R(lx,pos+(rowH-textH)/2,lyricWidth,textH);
      [lyricViews addObject:line];
      if(times.count){
        line.isAccessibilityElement=0;
        UIButton *jump=[self button:body rect:R(0,pos,w,rowH) title:nil action:@selector(jumpToLine:) fill:0];
        jump.tag=i;jump.accessibilityLabel=F(@"%@ · %@",clockText([times[i] doubleValue]),lines[i]);
        [lyricJumpButtons addObject:jump];
      }
      pos+=rowH+(times.count?8:0);
    }
    lyricRowsEnd=pos;
    /* Credit views stay linked and keep their positions relative to the last row. */
    lyricCreditsPanel=[UIView new];double creditTop=pos;pos=0;
    [body addSubview:lyricCreditsPanel];
    if(lines.count&&[lyricsSource isEqualToString:@"Kugou"]){
      label(lyricCreditsPanel,R(6,pos,w-12,32),@"Текст: Kugou · Better Lyrics",14,LunavoMutedInk);pos+=32;
    }
    if(lines.count&&[lyricsSource isEqualToString:@"Unison"]&&extraLyricCredits){
      [self button:lyricCreditsPanel rect:R(6,pos,w-12,44) title:@"Lyrics from Unison" action:@selector(openUnisonSong) fill:LunavoSecondaryPanel];pos+=50;
      UIButton *contributor=[self button:lyricCreditsPanel rect:R(6,pos,w-12,44) title:extraLyricCredits[@"credit"] action:@selector(openUnisonCurator) fill:LunavoSecondaryPanel];
      contributor.titleLabel.numberOfLines=0;contributor.titleLabel.textAlignment=1;
      double creditHeight=[contributor.titleLabel sizeThatFits:(CGSize){w-36,1000}].height+16;
      contributor.frame=R(6,pos,w-12,creditHeight>44?creditHeight:44);
      contributor.accessibilityLabel=F(@"Пользователь Unison · %@",extraLyricCredits[@"credit"]);pos+=contributor.frame.size.height+6;
    }
    lyricCreditsPanel.frame=R(0,creditTop,w,pos);pos+=creditTop;
    if (times.count) {
      pos += h * .45;
      [self syncLyricsClock];
    }
    if(lines.count){
      // Alpha mask follows the scroll view's bounds, fading only the bottom
      // edge into the live backdrop instead of abruptly chopping a line.
      lyricEdgeMask=[CAGradientLayer new];lyricEdgeMask.startPoint=(CGPoint){.5,0};lyricEdgeMask.endPoint=(CGPoint){.5,1};
      lyricEdgeMask.colors=@[(__bridge id)visualColor(0,1).CGColor,(__bridge id)visualColor(0,1).CGColor,(__bridge id)visualColor(0,0).CGColor];
      [self updateLyricEdgeMask];
      pos+=12; // trailing breathing room keeps the last line above the fade.
    }
  }
  [self applyPlaybackColors];
  [self syncVisualClock];
  body.contentSize = (CGSize){w, page==Now?(pos>h?pos:h):page==Lyrics&&!lines.count?(pos>h?pos+12:h):pos+24};
  [self layoutQueueFeedback];
  if(keepFocus&&field){field.text=editText;[field becomeFirstResponder];}
  if (retainPosition) body.contentOffset=(CGPoint){0,clampScrollOffset(oldOffset.y,body.contentSize.height,body.bounds.size.height)};
  if(page==Now&&systemVolumeView)[self.view bringSubviewToFront:systemVolumeView];
  [self showThemeTransition];[self showMiniMotion];
  if(cardMotionStage)[self.view bringSubviewToFront:cardMotionStage];
}
- (UITextField *)input:(UIView *)parent
                     y:(double)y
                  hint:(NSString *)hint
                  text:(NSString *)text {
  UITextField *f = [UITextField new];
  f.frame = R(0, y, width - 36, 48);
  f.backgroundColor = rgb(LunavoPanel);
  f.textColor = rgb(LunavoInk);
  f.placeholder = hint;
  f.autocapitalizationType = 0;
  f.autocorrectionType = 1;
  f.returnKeyType = 9;
  f.delegate = self;
  f.text = text;
  UIView *padding = [UIView new];
  padding.frame = R(0,0,16,1);
  f.leftView = padding;
  f.leftViewMode = 3;
  rounded(f, LunavoCardRadius);
  [parent addSubview:f];
  return f;
}
- (void)login {
  [self go:Prefs];
  if (!waiting && !uid)
    [self beginLogin];
}
- (void)stopAuth:(NSString *)reason {
  ++authEpoch;
  [authTask cancel];
  authTask = nil;
  waiting = authBusy = 0;
  deviceCode = userCode = nil;
  [self notify:reason];
  if (page == Prefs)
    [self draw];
}
- (void)cancelLogin {
  [self stopAuth:@"Вход отменён"];
}
- (void)openCode {
  if (!userCode.length || time(0) >= deadline) {
    [self stopAuth:@"Код истёк. Запросите новый"];
    return;
  }
  [UIPasteboard generalPasteboard].string = userCode;
  [[UIApplication sharedApplication]
                openURL:[NSURL URLWithString:@"https://oauth.yandex.ru/device"]
                options:[NSDictionary new]
      completionHandler:^(BOOL ok) {
        if (!ok)
          [self notify:@"Откройте oauth.yandex.ru/device"];
      }];
}
- (void)beginLogin {
  if (waiting || uid)
    return;
  NSInteger generation = ++authEpoch;
  waiting = 1;
  authBusy = 1;
  token = nil;
  [self notify:@"Запрашиваем код…"];
  [self draw];
  NSString *did = [DEF stringForKey:@"device"];
  if (!did.length) {
    did = F(@"%08x%08x", arc4random_uniform(0xffffffff),
            arc4random_uniform(0xffffffff));
    [DEF setObject:did forKey:@"device"];
  }
  authTask = fetch(
      @"https://oauth.yandex.ru/device/code", nil,
      F(@"client_id=%@&device_id=%@&device_name=Lunavo%%20iPhone", YM_CLIENT_ID,
        did),
      ^(NSData *d) {
        if (generation != self->authEpoch)
          return;
        id r = json(d);
        self->deviceCode = str(get(r, @"device_code"));
        self->userCode = str(get(r, @"user_code"));
        NSInteger expires = str(get(r, @"expires_in")).integerValue;
        if (!self->deviceCode.length || !self->userCode.length || expires < 1) {
          [self stopAuth:@"Яндекс не выдал код. Попробуйте ещё раз"];
          return;
        }
        self->pollDelay = str(get(r, @"interval")).integerValue;
        if (self->pollDelay < 2)
          self->pollDelay = 5;
        self->deadline = time(0) + expires;
        self->nextPoll = time(0) + self->pollDelay;
        self->authBusy = 0;
        [self notify:@"Ожидаем подтверждения в Яндексе"];
        if (self->page == Prefs)
          [self draw];
      });
}
- (void)poll {
  if (!waiting || authBusy || !deviceCode.length)
    return;
  if (time(0) >= deadline) {
    [self stopAuth:@"Код истёк. Войдите ещё раз"];
    return;
  }
  if (time(0) < nextPoll)
    return;
  NSInteger generation = authEpoch;
  authBusy = 1;
  NSString *form =
      F(@"grant_type=device_code&code=%@&client_id=%@&client_secret=%@",
        esc(deviceCode), YM_CLIENT_ID, YM_CLIENT_SECRET);
  authTask = fetch(@"https://oauth.yandex.ru/token", nil, form, ^(NSData *d) {
    if (generation != self->authEpoch)
      return;
    id r = json(d);
    NSString *access = str(get(r, @"access_token")),
             *err = str(get(r, @"error"));
    if (access.length) {
      self->deviceCode = self->userCode = nil;
      [self authenticate:access remember:1];
      return;
    }
    if ([err isEqualToString:@"slow_down"])
      self->pollDelay += 5;
    else if (d && ![err isEqualToString:@"authorization_pending"]) {
      [self stopAuth:@"Вход отклонён или код устарел"];
      return;
    }
    self->nextPoll = time(0) + self->pollDelay;
    self->authBusy = 0;
  });
}
- (NSInteger)remote:(id)event {
  MPRemoteCommand *command = [event command];
  MPRemoteCommandCenter *center = [MPRemoteCommandCenter sharedCommandCenter];
  [[NSOperationQueue mainQueue] addOperationWithBlock:^{
    if (command == center.nextTrackCommand)
      [self next];
    else if (command == center.previousTrackCommand)
      [self prev];
    else if(command==center.pauseCommand)[self pauseRequested];
    else if(command==center.playCommand)[self playRequested];
  }];
  return 0;
}
- (void)commands:(BOOL)enabled {
  MPRemoteCommandCenter *c = [MPRemoteCommandCenter sharedCommandCenter];
  NSArray *all = @[
    c.playCommand, c.pauseCommand, c.nextTrackCommand, c.previousTrackCommand
  ];
  for (NSUInteger i = 0; i < all.count; i++) {
    MPRemoteCommand *cmd = all[i];
    [cmd removeTarget:self];
    if (enabled)
      [cmd addTarget:self action:@selector(remote:)];
  }
  if (!enabled)
    [MPNowPlayingInfoCenter defaultCenter].nowPlayingInfo = nil;
  remoteSecond=-1;remoteRate=-1;
}
- (void)quality:(UISwitch *)s {
  [DEF setBool:s.on forKey:@"lossless"];
}
- (void)checkForUpdate {
  long now=time(0);double elapsed=CACurrentMediaTime();
  if(!updateVersionValid||!iosReleaseCheckDue([UIApplication sharedApplication].applicationState==0,updateTask!=nil,now,updateLastCheck,elapsed,updateLastElapsed))return;
  __block NSURLSessionDataTask *task=nil;__weak Player *weak=self;
  S3CatalogRequest *releaseRequest=[S3CatalogRequest new];
  task=[releaseRequest start:[NSURL URLWithString:@"https://api.github.com/repos/vsevolodezz/Lunavo/releases/latest"]
               limit:1024*1024 accept:@"application/vnd.github+json" completion:^(NSData *data){
    Player *owner=weak;BOOL current=owner&&owner->updateTask==task;task=nil;
    if(!current)return;
    owner->updateTask=nil;
    if([UIApplication sharedApplication].applicationState!=0)return;
    owner->updateLastCheck=time(0);owner->updateLastElapsed=CACurrentMediaTime();
    [DEF setObject:F(@"%ld",owner->updateLastCheck) forKey:@"update.iOS.lastCheck"];
    id release=json(data);NSArray *assets=arr(get(release,@"assets"));
    if(!iosReleaseStable(get(release,@"draft")==(__bridge id)kCFBooleanFalse,
        get(release,@"prerelease")==(__bridge id)kCFBooleanFalse,assets!=nil&&assets.count<=200))return;
    NSString *tag=str(get(release,@"tag_name"));
    IOSReleaseVersion best=owner->installedUpdateVersion;BOOL found=0;
    for(NSUInteger i=0;i<assets.count;i++){
      NSString *name=str(get(assets[i],@"name")),*url=str(get(assets[i],@"browser_download_url"));
      if(iosReleaseCandidate(name.UTF8String,url.UTF8String,tag.UTF8String,&best))found=1;
    }
    NSString *version=found?F(@"%d.%d.%d",best.major,best.minor,best.patch):nil;
    BOOL changed=version!=owner->updateVersion&&![version isEqualToString:owner->updateVersion];
    owner->updateVersion=version;
    [DEF setObject:version?:@"" forKey:@"update.iOS.version"];
    if(changed&&owner->page!=Now&&owner->page!=Lyrics&&!(owner->page==Queue&&owner->queuePanel))[owner draw];
  }];
  updateTask=task;
}
- (void)pauseUpdateCheck {
  NSURLSessionDataTask *task=updateTask;updateTask=nil;[task cancel];
}
- (void)openRelease {
  [[UIApplication sharedApplication]
                openURL:[NSURL URLWithString:@"https://github.com/vsevolodezz/"
                                             @"Lunavo/releases/latest"]
                options:[NSDictionary new]
      completionHandler:nil];
}
- (void)pageSongs:(UIButton *)b {
  if (page == Queue)
    queueOffset = b.tag;
  else if (page == Recordings)
    recordingOffset = b.tag;
  else if(page==PlaylistSongs)playlistOffset=b.tag;
  [self draw];
  body.contentOffset = (CGPoint){0, 0};
}
- (void)redrawVisualSettings {
  [self draw];
}
- (void)visualChoice:(UIButton *)button {
  NSInteger group=button.tag/100,choice=button.tag%100;
  if(group==0&&choice<7){[self beginThemeChange];visualScheme=choice;[DEF setObject:F(@"%ld",choice) forKey:@"visual.scheme"];[self refreshMaterial];}
  else if(group==1&&choice<4){visualTransition=choice;[DEF setObject:F(@"%ld",choice) forKey:@"visual.transition"];}
  else if(group==2&&choice<4){visualBackdrop=choice;[DEF setObject:F(@"%ld",choice) forKey:@"visual.backdrop"];}
  [self redrawVisualSettings];
}
- (void)themeModeChoice:(UIButton *)b {
  [self beginThemeChange];themeMode=b.tag;[DEF setObject:F(@"%ld",themeMode) forKey:@"visual.theme"];
  self.overrideUserInterfaceStyle=themeMode==0?0:themeMode==1?1:2;[self refreshMaterial];[self draw];
}
- (void)themeCoverChoice:(UISwitch *)sender {
  [self beginThemeChange];accentFromCover=sender.on;[DEF setObject:accentFromCover?@"1":@"0" forKey:@"visual.fromCover"];[self refreshMaterial];[self draw];
}
- (void)themeSeedChoice:(UIButton *)b {
  [self beginThemeChange];customSeed=(int)b.tag;[DEF setObject:F(@"%d",customSeed) forKey:@"visual.seed"];[self refreshMaterial];[self draw];
}
- (void)visualSlider:(UISlider *)slider {
  if(slider.tag==0){visualBlur=slider.value;[DEF setObject:F(@"%.3f",visualBlur) forKey:@"visual.blur"];}
  else {visualDrift=slider.value;[DEF setObject:F(@"%.3f",visualDrift) forKey:@"visual.drift"];}
  if(slider.tag>=0&&slider.tag<2)visualValueLabels[slider.tag].text=F(@"%.0f%%",slider.value*100);
  if(!slider.tracking)[self redrawVisualSettings];
}
- (void)visualToggle:(UISwitch *)sender {
  if(sender.tag==0){visualSpin=sender.on;[DEF setObject:sender.on?@"1":@"0" forKey:@"visual.spin"];}
  else if(sender.tag==1){visualPulse=sender.on;[DEF setObject:sender.on?@"1":@"0" forKey:@"visual.pulse"];}
  else {visualAtmosphere=sender.on;[DEF setObject:sender.on?@"1":@"0" forKey:@"visual.atmosphere"];}
  [self redrawVisualSettings];
}
- (void)fade:(UISlider *)s {
  fadeLength = (int)(s.value * 12 + 0.5);
  fadeLabel.text = F(@"Плавный переход · %.0f с", fadeLength);
  [DEF setObject:F(@"%.0f", fadeLength) forKey:@"fade"];
}
- (void)updateThumbs {
  if (!thumbs.count)
    return;
  double y = body.contentOffset.y;
  NSInteger first = (NSInteger)((y - rowsTop) / TrackRowStride);
  if (first < 0)
    first = 0;
  NSInteger last = first + (NSInteger)(body.bounds.size.height / TrackRowStride) + 2;

  for (NSInteger j = first; j < last && j < (NSInteger)thumbs.count; j++) {
    UIImageView *v = thumbs[j];
    NSString *src = images[j];
    if (v.tag || !src.length)
      continue;
    UIImage *cached = [imageCache objectForKey:src];
    if (cached) {
      v.image = cached;
      v.tag = 1;
      continue;
    }
    if ([pendingThumbs containsObject:src])
      continue;
    v.tag = 1;
    NSURL *url = [NSURL URLWithString:src];
    if (![url.host hasSuffix:@".yandex.net"] &&
        ![url.host hasSuffix:@".yandex.ru"])
      continue;
    [pendingThumbs addObject:src];
    fetch(src, nil, nil, ^(NSData *d) {
      [self->pendingThumbs removeObject:src];
      UIImage *pic =
          d.length && d.length < 512000 ? [UIImage imageWithData:d] : nil;
      if (!pic)
        return;
      [self->imageCache
          setObject:pic
             forKey:src
               cost:(NSUInteger)(pic.size.width * pic.size.height * 4)];
      for (NSUInteger k = 0; k < self->images.count; k++) {
        if ([src isEqualToString:self->images[k]]) {
          UIImageView *view = self->thumbs[k];
          if (view.image == self->logo)
            view.image = pic;
          view.tag = 1;
        }
      }
    });
  }
}
- (void)enableEQ:(UISwitch *)sw {
  eqEnabled = sw.on;
  [DEF setBool:sw.on forKey:@"eqEnabled"];
  if (sw.on && player && !mixReady && !loading)
    [self notify:@"Для этой записи эквалайзер недоступен"];
  [self draw];
}
- (void)highlightCurve {
  for (int k = 0; k < 4; k++) {
    BOOL match = 1;
    for (int j = 0; j < 10; j++)
      if (levels[j] != eqCurves[k][j])
        match = 0;
    UIButton *b = curveButtons[k];
    b.backgroundColor = rgb(match ? LunavoAccent : LunavoSecondaryPanel);
    [b setTitleColor:rgb(match ? LunavoOnAccent : LunavoOnSecondaryPanel) forState:0];
    if(match)b.accessibilityTraits|=UIAccessibilityTraitSelected;else b.accessibilityTraits&=~UIAccessibilityTraitSelected;
  }
}
- (void)updateBandControl:(int)j {
  int db=levels[j];UISlider *slider=eqSliders[j];UIButton *reset=gainButtons[j];
  slider.value=eqSliderPosition(db);slider.accessibilityLabel=F(@"%d Гц · %+d дБ",centers[j],db);
  [reset setTitle:F(@"%+d дБ",db) forState:0];
  reset.accessibilityLabel=F(@"Сбросить полосу %d Гц до нуля · сейчас %+d дБ",centers[j],db);
}
- (void)setBand:(int)j gain:(int)db {
  if(j<0||j>=10)return;
  db=eqClampGain(db);
  if(levels[j]!=db){levels[j]=db;[DEF setObject:F(@"%d",db) forKey:F(@"band%d",j)];}
  [self updateBandControl:j];
}
- (void)preset:(UIButton *)sender {
  if(sender.tag<0||sender.tag>=4||sender!=curveButtons[sender.tag])return;
  for(int j=0;j<10;j++)[self setBand:j gain:eqCurves[sender.tag][j]];
  [self highlightCurve];
}
- (void)flat {
  for(int j=0;j<10;j++)[self setBand:j gain:0];
  [self highlightCurve];
}
- (void)resetBand:(UIButton *)sender {
  int j=(int)sender.tag;if(j<0||j>=10||sender!=gainButtons[j])return;
  [self setBand:j gain:0];[self highlightCurve];
}
- (void)band:(UISlider *)slider {
  int j=(int)slider.tag;if(j<0||j>=10||slider!=eqSliders[j])return;
  [self setBand:j gain:eqSliderGain(slider.value)];[self highlightCurve];
}
- (void)eqEditEnded:(UISlider *)slider {
  int j=(int)slider.tag;if(j<0||j>=10||slider!=eqSliders[j])return;
  if(eqRedrawPending)[self draw];
}
- (void)s3Note:(NSString *)messageText {
  s3Message=messageText;
  s3Status.text=messageText;
}
- (void)cancelS3 {
  NSURLSessionDataTask *task=s3Task;s3Task=nil;[task cancel];
}
- (BOOL)saynexAllowed {
  return fckCensorEnabled()&&s3TrackID(s3ASCII(sid(track)));
}
- (NSURL *)availableFckLyrics {
  if(![self saynexAllowed]||!s3Fresh||localPlaybackPath.length||get(track,@"savedFile"))return nil;
  return get(s3TextEntries,sid(track));
}
- (BOOL)sameTextURL:(NSURL *)first other:(NSURL *)second {
  return first==second||[first.absoluteString isEqualToString:second.absoluteString];
}
- (void)replacementLyricsFallback {
  if(page!=Lyrics||!s3Playback||!player||player.currentItem.status!=1||lines.count||
     s3FallbackLyricsEpoch==epoch)return;
  s3FallbackLyricsEpoch=epoch;lyricMode=Automatic;
  [self loadLyrics];[self draw];
}
- (void)maybeAutoFckLyrics {
  NSURL *url=[self availableFckLyrics];
  BOOL ready=player&&player.currentItem.status==1&&!loading;
  if(page!=Lyrics||!s3Playback||!ready||![self saynexAllowed])return;
  if(!url){
    if(!s3Task||s3Fresh)[self replacementLyricsFallback];
    return;
  }
  BOOL loaded=s3LyricsURL&&[self sameTextURL:s3LyricsURL other:url]&&
      [lyricsSource isEqualToString:@"F#ck Censor"]&&lines.count;
  BOOL attempted=s3AutoLyricsEpoch==epoch&&s3AutoLyricsURL&&[self sameTextURL:s3AutoLyricsURL other:url];
  if(!s3AutoReadText([self saynexAllowed],s3Fresh,url!=nil,page==Lyrics,
          s3Playback,ready,s3LyricsLoading,loaded,attempted))return;
  s3AutoLyricsEpoch=epoch;s3AutoLyricsURL=url;
  [self requestFckLyrics:url];
}
- (BOOL)clearFckLyrics {
  if(!s3LyricsURL&&!s3LyricsLoading)return 0;
  [lyricsTask cancel];lyricsTask=nil;++lyricGeneration;
  s3LyricsURL=nil;s3LyricsLoading=0;
  if([lyricsSource isEqualToString:@"F#ck Censor"]){lyricsSource=nil;lines=times=nil;}
  return 1;
}
- (void)fallbackAfterFck:(NSString *)note {
  BOOL cleared=[self clearFckLyrics];
  s3LyricsMessage=note;
  if(cleared&&!lines.count){
    lyricState=LyricMissing;
    if(s3Playback)[self replacementLyricsFallback];
    else if(player&&!localPlaybackPath.length)[self loadLyrics];
  }
  if(page==Lyrics)[self draw];
}
- (void)updateBatchStatus {
  if(batchTotal)batchMessage=F(@"Сохранено: %lu · Уже есть: %lu\nОшибок: %lu",
    batchSaved,batchAlready,batchFailed);
  else if(batchActive)batchMessage=@"Проверяем понравившиеся треки…";
  batchStatus.text=batchMessage;
  [batchButton setTitle:batchActive?@"Остановить сохранение":@"Сохранить все доступные офлайн" forState:0];
}
- (void)cancelSave {
  NSURLSessionDownloadTask *task=saveTask;saveTask=nil;saveID=nil;saveURL=nil;[task cancel];
  NSURLSessionDataTask *metadata=batchTask;batchTask=nil;[metadata cancel];
  if(batchActive){
    batchActive=0;++batchGeneration;batchIDs=nil;batchMetadata=nil;
    [self updateBatchStatus];
    batchMessage=F(@"Остановлено · сохранено: %lu · ошибок: %lu",batchSaved,batchFailed);
    batchStatus.text=batchMessage;
  }
}
- (void)stopReplacement {
  if(!s3Playback)return;
  audioInterruptionCancelResume(&audioInterruption);
  ++epoch;++lyricGeneration;
  [lyricsTask cancel];lyricsTask=nil;s3LyricsLoading=0;s3LyricsURL=nil;s3MediaURL=nil;s3LyricsMessage=nil;
  [self finishFade];[player pause];player=nil;
  [[NSNotificationCenter defaultCenter] removeObserver:self name:@"AVPlayerItemDidPlayToEndTimeNotification" object:nil];
  pendingEQ=nil;pendingURL=nil;mixReady=0;mixURL=nil;
  s3Playback=replaced=0;s3PlaybackDeadline=0;resumeSeconds=0;restoreEpoch=0;resumeID=nil;
  times=lines=nil;lyricsSource=nil;extraLyricCredits=nil;unisonETag=unisonQuery=nil;lyricState=LyricSearching;loading=1;
  [self original];
}
- (void)resetS3AndContinue {
  [self cancelS3];[self cancelSave];s3Entries=s3TextEntries=nil;s3Fresh=0;s3RefreshAt=0;s3AutoLyricsURL=nil;
  if(s3Waiting){s3Waiting=0;if(loading&&track)[self original];}
  if(s3Playback)[self stopReplacement];
  else if(s3LyricsURL||s3LyricsLoading)[self fallbackAfterFck:nil];
  s3LyricsMessage=nil;
}
- (void)personal:(UISwitch *)sender {
  [DEF setBool:sender.on forKey:@"fckCensor.v3"];
  if(sender.on){s3RefreshAt=0;[self refreshS3];}
  else {[self resetS3AndContinue];[self s3Note:@"Замены выключены"];}
  [self notify:sender.on?@"F#ck Censor включён":@"F#ck Censor выключен"];[self draw];
}
- (void)playS3EntryOrOriginal {
  id entry=([self saynexAllowed]&&s3Fresh)?get(s3Entries,sid(track)):nil;
  NSURL *url=saynexAudioURL(entry,sid(track));
  if(url){
    s3MediaURL=url;
    s3Playback=replaced=1;s3PlaybackDeadline=time(0)+18;
    [self playURL:url];return;
  }
  [self original];
}
- (void)refreshS3 {
  double now=CACurrentMediaTime();
  if(!s3RefreshDue(fckCensorEnabled(),[UIApplication sharedApplication].applicationState==0,
                    s3Task!=nil,now,s3RefreshAt))return;
  s3RefreshAt=now+60;
  [self s3Note:@"Обновляем список…"];
  __block NSURLSessionDataTask *task=nil;
  S3CatalogRequest *catalogRequest=[S3CatalogRequest new];
  task=[catalogRequest start:[NSURL URLWithString:F(@"%s",SAYNEX_S3_LIST)] limit:MaxS3Manifest accept:@"application/json"
      completion:^(NSData *data){
    BOOL current=self->s3Task==task;
    task=nil;
    if(!current||!fckCensorEnabled())return;
    self->s3Task=nil;
    NSURL *previousText=[self availableFckLyrics];BOOL previousFresh=self->s3Fresh;
    id catalog=json(data);
    NSDictionary *entries=saynexEntries(catalog),*textEntries=saynexTextEntries(catalog);
    self->s3Fresh=entries!=nil&&textEntries!=nil;
    if(self->s3Fresh){
      self->s3Entries=entries;self->s3TextEntries=textEntries;
      [self s3Note:F(@"Список обновлён · замен: %lu · текстовых ссылок: %lu",
                    entries.allKeys.count,textEntries.allKeys.count)];
      if(self->s3Playback){
        id permitted=get(entries,sid(self->track));
        if(!permitted||![saynexAudioURL(permitted,sid(self->track)).absoluteString isEqualToString:self->s3MediaURL.absoluteString])
          [self stopReplacement];
      }
    }else{
      self->s3AutoLyricsURL=nil;
      [self s3Note:@"Не удалось обновить список. Новые замены недоступны."];
    }
    NSURL *currentText=[self availableFckLyrics];
    BOOL changed=![self sameTextURL:previousText other:currentText];
    if(self->s3LyricsURL&&![self sameTextURL:self->s3LyricsURL other:currentText]){
      if(self->s3Playback&&currentText&&self->page==Lyrics){
        [self clearFckLyrics];self->s3FallbackLyricsEpoch=-1;self->lyricState=LyricSearching;
      }else [self fallbackAfterFck:@"Текст не найден"];
    }else if(self->page==Lyrics&&(changed||previousFresh!=self->s3Fresh||!self->s3Fresh))[self draw];
    id savePermit=get(self->s3Entries,self->saveID ?: @"");
    if((self->batchActive&&!self->s3Fresh)||(self->saveTask&&(!self->s3Fresh||!ownerPermission(savePermit,@"downloadAllowed")||
          ![saynexAudioURL(savePermit,self->saveID).absoluteString isEqualToString:self->saveURL.absoluteString]))){
      [self cancelSave];[self notify:@"Загрузка отменена: запись больше недоступна"];
    }
    if(self->s3Waiting){self->s3Waiting=0;[self playS3EntryOrOriginal];}
    if(self->page==Now||self->page==Recordings||self->page==Likes||self->page==Collection)[self draw];
    if(self->page==Lyrics)[self maybeAutoFckLyrics];
  }];
  s3Task=task;
}
- (void)remoteReplacement {
  if(![self saynexAllowed]){[self original];return;}
  if(s3Fresh){[self playS3EntryOrOriginal];return;}
  [self refreshS3];
  if(s3Task){s3Waiting=1;return;}
  [self original];
}
- (void)pauseCatalog {
  audioInterruptionInactive(&audioInterruption);
  [lyricsClock invalidate];lyricsClock=nil;
  [visualClock invalidate];visualClock=nil;lastVisualTick=0;visualMeterEnabled=0;[self cancelThemeTransition];[self cancelMiniMotion];[self cancelCardMotion];
  [self cancelS3];s3RefreshAt=0;s3Fresh=0;
  if(saveTask||batchActive){[self cancelSave];[self notify:@"Загрузка отменена · приложение неактивно"];}
  if(s3LyricsLoading){[self clearFckLyrics];s3AutoLyricsURL=nil;s3LyricsMessage=@"Загрузка текста отменена";if(!lines.count)lyricState=LyricMissing;}
  if(s3Waiting){s3Waiting=0;[self original];}
  if(page==Now||page==Likes||page==Collection||page==Recordings)[self draw];
}
- (void)requestFckLyrics:(NSURL *)url {
  if(page!=Lyrics||!s3MayReadText([self saynexAllowed],s3Fresh,url!=nil,1,localPlaybackPath.length>0)||
      ![self sameTextURL:url other:[self availableFckLyrics]]||s3LyricsLoading)return;
  s3FallbackLyricsEpoch=-1;
  [lyricsTask cancel];lyricsTask=nil;
  NSInteger generation=++lyricGeneration, trackEpoch=epoch;
  s3LyricsURL=url;s3LyricsLoading=1;s3LyricsMessage=nil;
  if(!lines.count)lyricState=LyricSearching;
  [self draw];
  __block NSURLSessionDataTask *task=nil;
  S3CatalogRequest *textRequest=[S3CatalogRequest new];
  task=[textRequest start:url limit:MaxS3Lyrics accept:@"text/plain" completion:^(NSData *data){
    BOOL current=self->lyricsTask==task;
    task=nil;
    if(!current||generation!=self->lyricGeneration||trackEpoch!=self->epoch||
        ![self sameTextURL:url other:[self availableFckLyrics]])return;
    self->lyricsTask=nil;self->s3LyricsLoading=0;
    NSString *raw=saynexDecodeText(data);
    if(!raw.length){[self fallbackAfterFck:@"Текст не найден"];return;}
    self->lyricsSource=@"F#ck Censor";self->sourceFailure=0;self->extraLyricCredits=nil;self->unisonETag=self->unisonQuery=nil;
    [self parseLyrics:raw];
    if(!self->lines.count&&!lyricHasTimedMarkup(raw)&&(raw=lyricUsablePlain(raw))){
      NSArray *all=[raw componentsSeparatedByString:@"\n"];
      NSMutableArray *plain=[NSMutableArray new];
      for(NSUInteger i=0;i<all.count&&plain.count<500;i++){
        NSString *line=trimText(all[i]);
        if(line.length)[plain addObject:line];
      }
      self->lines=plain;self->times=nil;
    }
    if(!self->lines.count){[self fallbackAfterFck:@"Текст не найден"];return;}
    self->lyricsSource=@"F#ck Censor";self->lyricState=LyricFound;
    // A replacement may differ in length from the ordinary recording.
    if(!self->s3Playback)self->times=nil;
    if(self->page==Lyrics)[self draw];
  }];
  lyricsTask=task;
}
- (void)readRecordings {
  NSMutableArray *out=[NSMutableArray new];NSArray *entries=savedIndex();
  savedIndexError=entries==nil;
  for(NSUInteger i=0;i<entries.count;i++){
    NSMutableDictionary *entry=[entries[i] mutableCopy];
    NSString *path=savedItemPath(entry);
    if(!path)continue;
    entry[@"local"]=path;[out addObject:entry];
  }
  recordings=out;
}
- (id)savedEntry:(NSString *)tid{
  for(NSUInteger i=0;i<recordings.count;i++)if([sid(recordings[i]) isEqualToString:tid])return recordings[i];
  return nil;
}
- (void)removeSaved:(id)entry{
  NSString *path=savedItemPath(entry);
  if(!path)return;
  NSArray *items=savedIndex();if(!items){[self notify:@"Не удалось прочитать список сохранённых"];return;}
  NSMutableArray *left=[NSMutableArray new];NSString *tid=sid(entry);
  for(NSUInteger i=0;i<items.count;i++)if(![sid(items[i]) isEqualToString:tid])[left addObject:items[i]];
  if(!writeSavedIndex(left)){[self notify:@"Не удалось обновить сохранённые"];return;}
  if([localPlaybackPath isEqualToString:path]){
    audioInterruptionCancelResume(&audioInterruption);
    ++epoch;++lyricGeneration;[lyricsTask cancel];[self finishFade];[player pause];
    player=nil;pendingEQ=nil;pendingURL=nil;loading=wantsPlay=0;localPlaybackPath=nil;
    track=nil;queue=nil;index=-1;[imageTask cancel];[self resetHighResCover];[self updateCoverImage:nil];[self commands:0];
    [MPNowPlayingInfoCenter defaultCenter].nowPlayingInfo=nil;
    page=Recordings;playerReturnScroll.valid=0;
  }
  BOOL removed=[[NSFileManager defaultManager] removeItemAtPath:path error:0];
  [self readRecordings];[self draw];
  [self notify:removed?@"Удалено из сохранённых":@"Убрано из списка; файл не удалось удалить"];
}
- (void)cancelSavedDownload { [self cancelSave];[self draw];[self notify:@"Загрузка отменена"]; }
- (NSInteger)saveGateForID:(NSString *)tid {
  id entry=get(s3Entries,tid);
  return s3SaveGate(fckCensorEnabled(),s3Fresh,
      s3TrackID(s3ASCII(tid))&&entry!=nil,ownerPermission(entry,@"downloadAllowed"));
}
- (BOOL)canSaveID:(NSString *)tid {
  return !savedIndexError&&[self saveGateForID:tid]==SaveReady&&saynexAudioURL(get(s3Entries,tid),tid)!=nil;
}
- (BOOL)anyDownloads {
  if(!s3Fresh||!fckCensorEnabled()||savedIndexError)return 0;
  NSArray *keys=s3Entries.allKeys;
  for(NSUInteger i=0;i<keys.count;i++)if([self canSaveID:keys[i]])return 1;
  return 0;
}
- (BOOL)canSaveFavorites {
  if(!uid.length||!s3Fresh||!fckCensorEnabled()||savedIndexError)return 0;
  for(NSUInteger i=0;i<favoriteIDs.count;i++)if([self canSaveID:favoriteIDs[i]]&&![self savedEntry:favoriteIDs[i]])return 1;
  return 0;
}
- (BOOL)startSaveItem:(id)item completion:(void (^)(BOOL))done {
  NSString *tid=sid(item);
  if(!tid.length||saveTask||[self savedEntry:tid]||!savedIndex()||
      [self saveGateForID:tid]!=SaveReady)return 0;
  id entry=get(s3Entries,tid);
  NSURL *url=saynexAudioURL(entry,tid);
  if(!url)return 0;
  NSFileManager *fm=[NSFileManager defaultManager];
  if(![fm createDirectoryAtPath:savedFolder() withIntermediateDirectories:1 attributes:nil error:0])return 0;
  NSMutableArray *people=[NSMutableArray new];NSArray *names=arr(get(item,@"artists"));
  for(NSUInteger j=0;j<names.count;j++)[people addObject:@{@"name":str(get(names[j],@"name"))}];
  NSDictionary *snapshot=@{@"id":tid,@"title":str(get(item,@"title")),@"artists":people,
                          @"durationMs":str(get(item,@"durationMs")),@"coverUri":artSource(item),@"source":@"fck-authorized"};
  saveID=tid;saveURL=url;
  __block NSURLSessionDownloadTask *task=nil;
  SavedDownload *download=[SavedDownload new];
  task=[download start:url completion:^(NSString *temp,NSString *ext){
    BOOL current=self->saveTask==task;task=nil;
    if(!current)return;
    self->saveTask=nil;self->saveID=nil;self->saveURL=nil;
    id latest=get(self->s3Entries,tid);
    BOOL authorized=s3MaySave(fckCensorEnabled(),self->s3Fresh,
      latest!=nil,ownerPermission(latest,@"downloadAllowed"))&&
      [saynexAudioURL(latest,tid).absoluteString isEqualToString:url.absoluteString];
    BOOL saved=0;
    if(temp&&ext&&authorized){
      NSString *name=F(@"%@.%@",tid,ext),*dest=savedPath(name);
      NSMutableArray *items=[savedIndex() mutableCopy];
      if(items&&![self savedEntry:tid]){
        // moveItem refuses an existing destination; never overwrite an orphan.
        if(![fm fileExistsAtPath:dest]&&[fm moveItemAtPath:temp toPath:dest error:0]){
          NSMutableDictionary *record=[snapshot mutableCopy];record[@"savedFile"]=name;
          [items addObject:record];
          saved=writeSavedIndex(items);
          if(!saved)[fm removeItemAtPath:dest error:0];
        }
      }
    }
    [self readRecordings];if(done)done(saved);
  }];
  saveTask=task;
  if(!task){saveID=nil;saveURL=nil;}
  return task!=nil;
}
- (void)saveCurrent { [self saveTrackItem:track]; }
- (void)saveTrackItem:(id)item {
  NSString *tid=sid(item);if(!tid.length)return;
  if(batchActive){[self notify:@"Сохраняется избранное"];return;}
  if([saveID isEqualToString:tid]){[self cancelSave];[self draw];[self notify:@"Загрузка отменена"];return;}
  id existing=[self savedEntry:tid];
  if(existing){[self removeSaved:existing];return;}
  if(saveTask){[self notify:@"Подождите завершения текущей загрузки"];return;}
  if(!savedIndex()){[self notify:@"Не удалось прочитать список сохранённых"];return;}
  if(![self canSaveID:tid]){[self draw];return;}
  if(![self startSaveItem:item completion:^(BOOL saved){
    [self draw];[self notify:saved?@"Сохранено офлайн":@"Не удалось сохранить запись"];
  }]){
    [self notify:@"Не удалось начать сохранение"];return;
  }
  [self draw];[self notify:@"Сохраняем запись…"];
}
- (void)finishFavoriteBatch {
  batchActive=0;batchIDs=nil;batchMetadata=nil;batchTask=nil;
  [self updateBatchStatus];[self draw];
  [self notify:F(@"Избранное: сохранено %lu",batchSaved)];
}
- (void)advanceFavoriteBatch {
  if(!batchActive)return;
  NSInteger generation=batchGeneration;
  // Skip unavailable records synchronously; one controlled download at a time.
  while(batchIndex<batchIDs.count){
    NSString *tid=batchIDs[batchIndex++];
    if([self savedEntry:tid]){batchAlready++;continue;}
    if([self saveGateForID:tid]!=SaveReady){batchUnavailable++;continue;}
    id cached=get(batchMetadata,tid);
    if(cached){
      if([self startSaveItem:cached completion:^(BOOL saved){
        if(!self->batchActive||self->batchGeneration!=generation)return;
        if(saved)self->batchSaved++;else self->batchFailed++;
        [self updateBatchStatus];[self advanceFavoriteBatch];
      }]){[self updateBatchStatus];return;}
      batchFailed++;continue;
    }
    // The displayed collection is capped; request metadata for an eligible
    // favourite not in that display, not a stream or audio file.
    NSString *session=token;
    batchTask=fetch(@"/tracks",session,F(@"track-ids=%@",esc(tid)),^(NSData *data){
      if(!self->batchActive||self->batchGeneration!=generation||self->token!=session)return;
      self->batchTask=nil;
      if([self saveGateForID:tid]!=SaveReady){self->batchUnavailable++;[self advanceFavoriteBatch];return;}
      NSArray *items=[self tracks:arr(get(json(data),@"result"))];id detail=nil;
      for(NSUInteger j=0;j<items.count;j++)if([sid(items[j]) isEqualToString:tid]){detail=items[j];break;}
      if(!detail||![self startSaveItem:detail completion:^(BOOL saved){
        if(!self->batchActive||self->batchGeneration!=generation)return;
        if(saved)self->batchSaved++;else self->batchFailed++;
        [self updateBatchStatus];[self advanceFavoriteBatch];
      }]){
        self->batchFailed++;[self updateBatchStatus];[self advanceFavoriteBatch];
      }
    });
    if(!batchTask){batchFailed++;continue;}
    [self updateBatchStatus];return;
  }
  [self finishFavoriteBatch];
}
- (void)saveFavorites {
  if(batchActive){[self cancelSave];[self draw];[self notify:@"Сохранение избранного остановлено"];return;}
  if(saveTask){[self notify:@"Подождите завершения текущей загрузки"];return;}
  if(!token.length||![self canSaveFavorites]){[self draw];return;}
  if(!savedIndex()){[self notify:@"Не удалось прочитать список сохранённых"];return;}
  batchActive=1;NSInteger generation=++batchGeneration;
  batchIndex=batchTotal=batchSaved=batchAlready=batchUnavailable=batchFailed=0;
  NSMutableDictionary *metadata=[NSMutableDictionary new];
  for(NSUInteger j=0;j<likes.count;j++){
    NSString *tid=sid(likes[j]);if(s3TrackID(s3ASCII(tid)))metadata[tid]=likes[j];
  }
  batchMetadata=metadata;
  [self updateBatchStatus];[self draw];
  NSString *session=token;
  // Full favourite ID list, not the first 150 displayed track objects.
  batchTask=fetch(F(@"/users/%@/likes/tracks?if-modified-since-revision=0",uid),session,nil,^(NSData *data){
    if(!self->batchActive||self->batchGeneration!=generation||self->token!=session)return;
    self->batchTask=nil;
    NSArray *all=arr(get(get(get(json(data),@"result"),@"library"),@"tracks"));
    if(!all||all.count>100000){
      self->batchMessage=@"Не удалось прочитать избранное";self->batchActive=0;
      self->batchMetadata=nil;[self draw];[self notify:self->batchMessage];return;
    }
    NSMutableArray *eligible=[NSMutableArray new];NSMutableSet *seen=[NSMutableSet new];
    for(NSUInteger j=0;j<all.count;j++){
      NSString *tid=sid(all[j]);if(!s3TrackID(s3ASCII(tid))||[seen containsObject:tid])continue;
      [seen addObject:tid];self->batchTotal++;
      if([self savedEntry:tid])self->batchAlready++;
      else if([self saveGateForID:tid]!=SaveReady)self->batchUnavailable++;
      else [eligible addObject:tid];
    }
    self->batchIDs=eligible;
    if(!self->batchTotal){
      self->batchActive=0;self->batchIDs=nil;self->batchMetadata=nil;
      self->batchMessage=@"В избранном пока нет треков";[self draw];return;
    }
    [self updateBatchStatus];[self advanceFavoriteBatch];
  });
  if(!batchTask){
    batchActive=0;batchMetadata=nil;batchMessage=@"Не удалось прочитать избранное";
    [self draw];[self notify:batchMessage];
  }
}
- (BOOL)textFieldShouldReturn:(UITextField *)f {
  if (f == field)
    [self submit];
  return 1;
}
- (void)api:(NSString *)path body:(NSString *)payload done:(void (^)(id))done {
  NSString *session = token;
  fetch(path, session, payload, ^(NSData *d) {
    if (self->token != session)
      return;
    id result = get(json(d), @"result");
    if (!result) {
      [self notify:@"Ошибка запроса. Проверьте сеть и вход"];
      return;
    }
    done(result);
  });
}
- (NSArray *)tracks:(id)data {
  NSMutableArray *out = [NSMutableArray new];
  NSArray *a = arr(data);
  for (NSUInteger i = 0; i < a.count && out.count < 200; i++) {
    id t = get(a[i], @"track") ?: a[i];
    NSString *tid = sid(t);
    if (!tid.length || ![esc(tid) isEqualToString:tid] ||
        !str(get(t, @"title")).length)
      continue;
    NSArray *people = arr(get(t, @"artists"));
    BOOL blocked = 0;
    for (NSUInteger j = 0; j < people.count; j++) {
      NSString *artist = str(get(people[j], @"name")).lowercaseString;
      if ([@[ @"ivan zolo", @"иван золо", @"шаман", @"shaman" ]
              containsObject:artist])
        blocked = 1;
    }
    if (!blocked)
      [out addObject:t];
  }
  return out;
}
- (NSInteger)resultKind:(id)item {
  return searchMode == 3 ? [get(item,@"lunavoKind") integerValue] : searchMode;
}
- (void)filter:(UIButton *)sender {
  query = field.text;
  searchMode = sender.tag;
  if(body)body.contentOffset=(CGPoint){0,0};searchParentOffset=0;
  searchParent = nil;
  rows = nil;
  request++;
  [self draw];
  if (query.length)
    [self submit];
}
- (void)backResults {
  request++;
  rows = searchParent;
  searchParent = nil;detailFocusID=nil;detailEntity=nil;
  [self draw];body.contentOffset=(CGPoint){0,clampScrollOffset(searchParentOffset,body.contentSize.height,body.bounds.size.height)};
}
- (void)submit {
  [self.view endEditing:1];
  if (page == Prefs) {
    if (uid) {
      [self finishListening:ListeningOther];[self resetListening];
      audioInterruptionCancelResume(&audioInterruption);
      epoch++;
      request++;
      [DEF setBool:0 forKey:@"fckCensor.v3"];
      [self cancelS3];[self cancelSave];s3Entries=s3TextEntries=nil;s3Fresh=s3Waiting=0;s3RefreshAt=0;
      s3Playback=0;s3PlaybackDeadline=0;s3LyricsURL=nil;s3MediaURL=nil;s3LyricsLoading=0;s3LyricsMessage=nil;s3AutoLyricsURL=nil;
      lyricsSource=nil;lines=times=nil;extraLyricCredits=nil;unisonETag=unisonQuery=nil;lyricState=LyricIdle;
      [self finishFade];
      [player pause];
      player = nil;
      track = nil;
      localPlaybackPath = nil;
      token = nil;
      uid = nil;
      resumeID = nil;
      wantsPlay=loading=0;
      resumeSeconds = 0;
      pendingEQ = nil;
      pendingURL = nil;
      mixReady = 0;
      queue = rows = searchParent = nil;
      playlistSongs=nil;activePlaylist=nil;playlistError=nil;playlistLoading=0;++playlistRequest;
      artwork = nil;[self resetHighResCover];
      [self updateCoverImage:nil];
      [streamTask cancel];
      [lyricsTask cancel];
      lyricGeneration++;
      [imageTask cancel];
      saveAccount(nil);
      [self cancelWaveRequest];
      waveID = nil;servicePlayingRoom=nil;waveSeeds=nil;waveHistory=roomWaveHistory=(WaveHistory){0};
      filtersOpen = 0;
      [self configureWave:nil];
      [self commands:0];
      ++authEpoch; [self resetTrackMenuData];[self resetMusicServices]; [likeActions removeAllObjects]; readingLikes=writingLike=0;
      [likes removeAllObjects];favoriteIDs=favoriteRefs=nil;likesViewRows=nil;likesOffset=0;likesLoadNote=nil;likesIDsFresh=0;
      [self notify:@"Вы вышли из аккаунта"];
      [self draw];
      return;
    }
    [self beginLogin];
    return;
  }
  query = field.text;
  if (!query.length)
    return;
  if(body)body.contentOffset=(CGPoint){0,0};searchParentOffset=0;
  rows = nil;
  searchParent = nil;
  [self draw];
  NSInteger n = ++request;
  [self notify:@"Ищем…"];
  searchParent = nil;
  NSString *kind = @[ @"track", @"artist", @"album", @"all" ][searchMode];
  [self api:F(@"/search?type=%@&page=0&text=%@", kind, esc(query))
       body:nil
       done:^(id r) {
         if (n != self->request)
           return;
         NSArray *results =
             arr(get(get(r, [kind stringByAppendingString:@"s"]), @"results"));
         if (self->searchMode == 3) {
           NSMutableArray *all = [NSMutableArray new];
           [all addObjectsFromArray:[self tracks:arr(get(get(r,@"tracks"),@"results"))]];
           NSArray *buckets = @[ @"artists", @"albums" ];
           for (NSInteger j=0; j<2; j++) {
             NSArray *items = arr(get(get(r,buckets[j]),@"results"));
             for (NSUInteger k=0; k<items.count && k<20; k++) {
               if (![items[k] isKindOfClass:[NSDictionary class]]) continue;
               NSMutableDictionary *item = [items[k] mutableCopy];
               item[@"lunavoKind"] = j ? @"2" : @"1";
               [all addObject:item];
             }
           }
           self->rows = all;
         } else self->rows = self->searchMode ? results : [self tracks:results];
         [self notify:self->rows.count ? @"Результаты поиска"
                                       : @"Ничего не найдено"];
         if (self->page == Search)
           [self draw];
       }];
}
- (void)authenticate:(NSString *)candidate remember:(BOOL)remember {
  [self finishListening:ListeningOther];[self resetListening];
  NSInteger generation = ++authEpoch;
  waiting = authBusy = 1;
  [self notify:@"Проверяем аккаунт…"];
  authTask = fetch(@"/account/status", candidate, nil, ^(NSData *d) {
    if (generation != self->authEpoch)
      return;
    id account = get(get(json(d), @"result"), @"account");
    NSString *num = menuID(get(account, @"uid"));
    if (!num.length) {
      [self stopAuth:@"Не удалось проверить вход. Повторите попытку"];
      return;
    }
    [self->likeActions removeAllObjects]; [self->likes removeAllObjects];
    self->favoriteIDs=self->favoriteRefs=nil;self->likesViewRows=nil;self->likesOffset=0;self->likesLoadNote=nil;self->likesIDsFresh=0; self->readingLikes=self->writingLike=0;
    BOOL wasPrivateRoom=self->servicePlayingRoom.length||self->privateRoomTrack;
    [self resetTrackMenuData];[self resetMusicServices];
    if(wasPrivateRoom||![self->uid isEqualToString:num]){
      [self cancelWaveRequest];self->waveID=nil;self->servicePlayingRoom=nil;self->waveSeeds=nil;self->waveHistory=self->roomWaveHistory=(WaveHistory){0};
      if(wasPrivateRoom){[self pausePlayback:@"Совместная волна завершена" cancelResume:1];self->track=serviceMarkRoomTrack(self->track);self->privateRoomTrack=self->track!=nil;self->queue=self->track?@[self->track]:nil;self->index=self->track?0:-1;}
    }
    self->token = candidate;
    self->uid = num;
    fetch(@"/rotor/wave/settings?seeds=user%3Aonyourwave", candidate, nil,
          ^(NSData *bytes) {
            if (self->token != candidate)
              return;
            [self configureWave:get(json(bytes), @"result")];
            if (self->page == Home && self->filtersOpen)
              [self draw];
          });
    [self removeRetiredHistoryForAccount:num];
    self->accountName = str(get(account, @"displayName"));
    if (!self->accountName.length)
      self->accountName = str(get(account, @"login"));
    self->waiting = self->authBusy = 0;
    [self notify:remember && !saveAccount(candidate)
                     ? @"Вход выполнен только на этот сеанс"
                     : @"Аккаунт подключён"];
    if (remember)
      [self go:Home];
    else
      [self draw];
    [self loadTrackMenuData];
    [self loadLikes];
  });
}
#import "TrackActions.h"
#import "MusicServices.h"
#import "Listening.h"
- (void)loadLikesLegacy {
  if (!uid || authBusy || readingLikes || writingLike) return;
  readingLikes=1;NSInteger generation=authEpoch;
  [self menuRequest:F(@"/users/%@/likes/tracks?if-modified-since-revision=0",uid) method:@"GET" body:nil completion:^(id result,NSInteger response,NSString *failure,BOOL stale){
    if(generation!=self->authEpoch)return;
    NSArray *refs=failure?nil:serviceLegacyRefs(get(get(result,@"library"),@"tracks"),self->likesIDsFresh?self->favoriteRefs:nil);
    if(!refs){self->readingLikes=0;self->likesLoadNote=@"Не удалось обновить избранное. Сохранённые записи оставлены.";[self draw];
      if(self->likesIDsFresh)[self drainLikeActions];else{[self->likeActions removeAllObjects];self->likesLoadNote=@"Избранное не обновлено. Повторите попытку.";[self draw];}return;}
    [DEF setBool:1 forKey:[self serviceCollectionRetryKey]];
    [self serviceBeginLikedRefs:refs revision:nil start:self->likesOffset account:generation];
  }];
}
- (NSString *)waveKey:(NSInteger)g {
  return F(@"wave.%@.%ld", uid ?: @"guest", (long)g);
}
- (void)configureWave:(id)settings {
  NSArray *fallback = @[
    @[
      @[ @"Танцую", @"genre:dance" ], @[ @"Просыпаюсь", @"activity:wake-up" ],
      @[ @"В дороге", @"activity:road-trip" ],
      @[ @"Работаю", @"activity:work-background" ],
      @[ @"Тренируюсь", @"activity:workout" ], @[ @"Отдыхаю", @"mood:relaxed" ],
      @[ @"Засыпаю", @"activity:fall-asleep" ]
    ],
    @[
      @[ @"Любимое", @"settingDiversity:favorite" ],
      @[ @"Незнакомое", @"settingDiversity:discover" ],
      @[ @"Популярное", @"settingDiversity:popular" ]
    ],
    @[
      @[ @"Бодрое", @"settingMoodEnergy:active" ],
      @[ @"Весёлое", @"settingMoodEnergy:fun" ],
      @[ @"Спокойное", @"settingMoodEnergy:calm" ],
      @[ @"Грустное", @"settingMoodEnergy:sad" ]
    ],
    @[
      @[ @"Русский", @"settingLanguage:russian" ],
      @[ @"Иностранный", @"settingLanguage:not-russian" ],
      @[ @"Без слов", @"settingLanguage:without-words" ]
    ]
  ];
  NSMutableArray *result = [NSMutableArray new];
  NSArray *keys = @[ @"context", @"diversity", @"moodEnergy", @"language" ];
  for (NSUInteger g = 0; g < 4; g++) {
    NSMutableArray *choices = [NSMutableArray new];
    NSArray *values =
        arr(get(get(get(settings, @"settingRestrictions"), keys[g]),
                @"possibleValues"));
    if (!g) {
      NSArray *blocks = arr(get(settings, @"blocks"));
      for (NSUInteger i = 0; i < blocks.count; i++)
        if ([str(get(blocks[i], @"type")) isEqualToString:@"contexts"]) {
          values = arr(get(blocks[i], @"items"));
          break;
        }
    }
    for (NSUInteger i = 0; i < values.count && choices.count < 99; i++) {
      id item = values[i];
      if (!g)
        item = get(item, @"station") ?: item;
      if (str(get(item, @"unspecified")).integerValue)
        continue;
      NSString *name = str(get(item, @"name")),
               *seed = str(get(item, @"serializedSeed"));
      if (!g) {
        id ident = get(item, @"id");
        NSString *kind = str(get(ident, @"type")),
                 *tag = str(get(ident, @"tag"));
        if (kind.length && tag.length)
          seed = F(@"%@:%@", kind, tag);
      }
      if (name.length && seed.length)
        [choices addObject:@[ name, seed ]];
    }
    [result addObject:choices.count ? choices : fallback[g]];
  }
  waveGroups = result;
}
- (void)waveCircle {
  if (waveID && track)
    [self open];
  else if (!waveRequest&&!wavePreparing)
    [self wave];
}
- (void)orbitGroup:(UIButton *)b {
  if (!uid) {
    [self login];
    return;
  }
  filtersOpen = !filtersOpen || filterGroup != b.tag;
  filterGroup = filtersOpen ? b.tag : -1;
  [self draw];
  if(filtersOpen && body.contentSize.height > body.bounds.size.height) {
    double y=waveLayout(width-36).height+102;
    [body scrollRectToVisible:R(0,y,width-36,172) animated:!UIAccessibilityIsReduceMotionEnabled()];
  }
}
- (void)selectFilter:(UIButton *)b {
  NSInteger g = b.tag / 100, j = b.tag % 100;
  if (g < 0 || g >= 4 || j < 0 || j >= (NSInteger)[waveGroups[g] count])
    return;
  NSString *key = [self waveKey:g], *seed = waveGroups[g][j][1];
  filtersOpen = 0; filterGroup = -1;
  [DEF setObject:[[DEF stringForKey:key] isEqualToString:seed] ? @"" : seed
          forKey:key];
  [self filtersChanged];
}
- (void)resetFilters {
  for (NSInteger g = 0; g < 4; g++)
    [DEF setObject:@"" forKey:[self waveKey:g]];
  [self filtersChanged];
}
- (void)filtersChanged {
  BOOL pending = waveRequest != nil||wavePreparing;
  [self cancelWaveRequest];
  if ((waveID && track) || pending)
    [self requestWave:waveID && track];
  [self draw];
}
- (void)updateWave {
  BOOL active = waveID && track;
  NSString *title = ((waveRequest||wavePreparing) && !active) ? @"Отменить запуск"
                    : !active   ? @"Включить волну"
                    : wantsPlay ? @"Пауза"
                                : @"Продолжить волну";
  if(waveButton){[waveButton setImage:controlImage((waveRequest||wavePreparing)&&!active?@"xmark":
      active&&wantsPlay?@"pause.fill":@"play.fill",waveButton.bounds.size.height) forState:0];
    waveButton.accessibilityLabel=title;}
  waveCaption.text =
      (waveRequest||wavePreparing) ? @"Подбираем треки…"
      : active    ? F(@"%@ · %@", str(get(track, @"title")), artists(track))
                  : @"Персональная подборка";
}
- (void)cancelWaveRequest {
  waveAdvance++;
  [waveRequest cancel];
  waveRequest = nil;wavePreparing=0;
}
- (void)wave {
  if(roomPickerLoading){++roomPickerRequest;roomPickerLoading=0;[self draw];}
  if (!uid) {
    [self login];
    return;
  }
  if (waveID && track) {
    [self toggle];
    return;
  }
  if (waveRequest||wavePreparing) {
    [self cancelWaveRequest];if(!waveID.length)servicePlayingRoom=nil;
    [self updateWave];
    [self notify:@""];
    return;
  }
  [self requestWave:0];
}
- (void)requestWave:(BOOL)refresh { [self requestWave:refresh station:nil]; }
- (void)startTrackWave:(id)item {
  NSString *tid=menuTrackID(item);if(!uid.length||!tid.length)return;
  [self cancelWaveRequest];[self requestWave:0 station:F(@"track:%@",tid)];
}
- (void)openPinnedWave:(UIButton *)sender {
  if(page!=Home||sender.superview!=body||sender.tag<0||sender.tag>=(NSInteger)displayedPins.count)return;
  id item=displayedPins[sender.tag];if([self trackWavePinned:item])[self startTrackWave:item];
}
- (NSArray *)waveRecentIDs {
  WaveHistory combined={0};
  if(uid.length&&!servicePlayingRoom.length){
    for(NSUInteger i=waveCloudIDs.count;i>0;i--)waveHistoryRemember(&combined,str(waveCloudIDs[i-1]).UTF8String);
    for(unsigned i=0;i<waveActualHeard.count;i++)waveHistoryRemember(&combined,waveActualHeard.ids[i]);
  }
  WaveHistory *sessionHistory=servicePlayingRoom.length?&roomWaveHistory:&waveHistory;
  for(unsigned i=0;i<sessionHistory->count;i++)waveHistoryRemember(&combined,sessionHistory->ids[i]);
  BOOL sameScope=waveID.length&&(servicePlayingRoom.length?privateRoomTrack:!privateRoomTrack);
  if(sameScope){for(NSInteger i=index<0?0:index;i<(NSInteger)queue.count;i++)if(!get(queue[i],@"local")&&(servicePlayingRoom.length||!servicePrivateRoomTrack(queue[i])))waveHistoryRemember(&combined,[self waveFullTrackID:queue[i]].UTF8String);
    if(track&&!get(track,@"local")&&(servicePlayingRoom.length||!servicePrivateRoomTrack(track)))waveHistoryRemember(&combined,[self waveFullTrackID:track].UTF8String);}
  NSMutableArray *out=[NSMutableArray new];for(unsigned i=0;i<combined.count;i++)[out addObject:F(@"%s",combined.ids[i])];return out;
}
- (NSString *)waveFullTrackID:(id)item {
  NSString *full=menuFullID(item);
  if(!full.length||menuAlbumID(item).length)return full;
  NSArray *parts=[str(get(item,@"id")) componentsSeparatedByString:@":"];
  return parts.count==2&&menuID(parts[1])?F(@"%@:%@",full,parts[1]):full;
}
- (void)rememberWaveTrack:(id)item {
  if(item&&!get(item,@"local")&&(servicePlayingRoom.length||!servicePrivateRoomTrack(item)))waveHistoryRemember(servicePlayingRoom.length?&roomWaveHistory:&waveHistory,[self waveFullTrackID:item].UTF8String);
}
- (NSArray *)newWaveTracks:(id)sequence {
  NSMutableArray *out=[NSMutableArray new];
  WaveHistory excluded={0};NSArray *recentIDs=[self waveRecentIDs];for(NSUInteger i=0;i<recentIDs.count;i++)waveHistoryRemember(&excluded,str(recentIDs[i]).UTF8String);
  NSMutableSet *seen=[NSMutableSet new];
  // The server's bounded queue is only a hint; still reject locally known
  // recent recordings (by bare track ID across album editions) after a reply.
  if(!servicePlayingRoom.length&&uid.length){
    for(NSUInteger i=0;i<waveCloudIDs.count&&i<WaveHistoryLimit;i++){
      NSString *key=menuID([str(waveCloudIDs[i]) componentsSeparatedByString:@":"].firstObject);if(key)[seen addObject:key];
    }
    for(unsigned i=0;i<waveActualHeard.count;i++){
      NSString *key=menuID([F(@"%s",waveActualHeard.ids[i]) componentsSeparatedByString:@":"].firstObject);if(key)[seen addObject:key];
    }
  }
  if(waveID.length&&(servicePlayingRoom.length?privateRoomTrack:!privateRoomTrack))for(NSUInteger i=0;i<queue.count;i++){NSString *key=menuTrackID(queue[i]);if(key&&!get(queue[i],@"local")&&(servicePlayingRoom.length||!servicePrivateRoomTrack(queue[i])))[seen addObject:key];}
  NSArray *songs=[self tracks:sequence];
  for(NSUInteger i=0;i<songs.count;i++){
    id item=songs[i];NSString *full=[self waveFullTrackID:item],*key=sid(item);
    if(!full.length||waveHistoryContains(&excluded,full.UTF8String)||[seen containsObject:key])continue;
    [seen addObject:key];[out addObject:item];
  }
  return out;
}
- (void)requestWave:(BOOL)refresh station:(NSString *)station {
  if(roomPickerLoading){++roomPickerRequest;roomPickerLoading=0;}
  if(servicePlayingRoom){roomWaveHistory=(WaveHistory){0};refresh=0;}servicePlayingRoom=nil;
  BOOL autoplay=!audioInterruption.active&&!audioInterruption.retryPending;
  if(!refresh)audioInterruptionCancelResume(&audioInterruption);
  [self cancelWaveRequest];
  NSMutableArray *seeds = [NSMutableArray new];
  NSInteger order[] = {0, 1, 3, 2};
  if(station.length)[seeds addObject:station];
  for (int i = 0; !station.length&&i < 4; i++) {
    NSInteger g = order[i];
    NSString *seed = [DEF stringForKey:[self waveKey:g]];
    NSArray *options = waveGroups[g];
    for (NSUInteger j = 0; j < options.count; j++)
      if ([seed isEqualToString:options[j][1]]) {
        [seeds addObject:seed];
        break;
      }
    if (!i && !seeds.count)
      [seeds addObject:@"user:onyourwave"];
  }
  if(!privateRoomTrack)[self rememberWaveTrack:track];
  [self loadWaveBatch:seeds refresh:refresh advance:0 renew:1 retry:0 autoplay:autoplay];
}
- (void)loadWaveBatch:(NSArray *)seeds refresh:(BOOL)refresh advance:(BOOL)advance
           renew:(BOOL)renew retry:(BOOL)retry autoplay:(BOOL)autoplay {
  NSString *room=servicePlayingRoom;
  if(!room.length){
    if(renew&&!retry&&uid.length&&(!waveCloudAt||CACurrentMediaTime()-waveCloudAt>300)){
      if(wavePreparing)return;wavePreparing=1;NSInteger generation=++waveAdvance,account=authEpoch,playback=epoch;[self updateWave];
      NSUInteger historyRevision=historyAckRevision;
      [self menuRequest:@"/music-history?fullModelsCount=0" method:@"GET" body:nil completion:^(id result,NSInteger response,NSString *error,BOOL stale){
        if(generation!=self->waveAdvance||account!=self->authEpoch||playback!=self->epoch||self->servicePlayingRoom.length)return;
        self->wavePreparing=0;NSArray *entries=error?nil:serviceHistoryRows(result);if(entries)[self rememberCloudHistory:entries revision:historyRevision];else self->waveCloudAt=CACurrentMediaTime()-270;
        [self loadVerifiedWaveBatch:seeds refresh:refresh advance:advance renew:renew retry:retry autoplay:autoplay];
      }];return;
    }
    [self loadVerifiedWaveBatch:seeds refresh:refresh advance:advance renew:renew retry:retry autoplay:autoplay];return;}

  if(wavePreparing)return;
  wavePreparing=1;NSInteger generation=++waveAdvance,account=authEpoch,playback=epoch;[self updateWave];
  [self menuRequest:F(@"/wave/rooms/%@",serviceRoomSegment(room)) method:@"GET" body:nil completion:^(id result,NSInteger response,NSString *error,BOOL stale){
    if(generation!=self->waveAdvance||account!=self->authEpoch||playback!=self->epoch||![self->servicePlayingRoom isEqualToString:room])return;
    self->wavePreparing=0;[self updateWave];
    if(error&&response!=401&&response!=403&&response!=404){
      if(!self->waveID.length)self->servicePlayingRoom=nil;
      if(advance&&itemSeconds(self->player)>0&&seconds(self->player.currentTime)>=itemSeconds(self->player)-.1)[self pausePlayback:@"Не удалось проверить комнату" cancelResume:1];
      else [self notify:@"Не удалось проверить комнату. Повторите попытку."];return;
    }
    NSArray *verified=error?nil:servicePlayableRoomSeeds(result,room,self->uid);
    if(!verified){[self cancelWaveRequest];self->waveID=nil;self->waveSeeds=nil;self->servicePlayingRoom=nil;self->roomWaveHistory=(WaveHistory){0};
      self->queue=self->track?@[self->track]:nil;self->index=self->track?0:-1;
      [self pausePlayback:@"Совместная волна больше недоступна" cancelResume:1];[self updateWave];[self draw];return;}
    BOOL needsRenew=renew||![verified isEqualToArray:seeds];
    [self loadVerifiedWaveBatch:verified refresh:refresh advance:advance renew:needsRenew retry:retry autoplay:autoplay];
  }];
}
- (void)loadVerifiedWaveBatch:(NSArray *)seeds refresh:(BOOL)refresh advance:(BOOL)advance
           renew:(BOOL)renew retry:(BOOL)retry autoplay:(BOOL)autoplay {
  // Rotor's queue is the bounded recent recommendation exclusion list, not the playback index.
  NSMutableDictionary *payload=[(renew?@{@"seeds":seeds,@"queue":[self waveRecentIDs],
    @"includeTracksInResponse":[NSNumber numberWithBool:1]}:@{@"queue":[self waveRecentIDs]}) mutableCopy];
  if(renew&&servicePlayingRoom.length)payload[@"incognito"]=[NSNumber numberWithBool:1];
  NSString *path=renew?@"/rotor/session/new":F(@"/rotor/session/%@/tracks",esc(waveID));
  NSString *bodyText=[[NSString alloc] initWithData:[NSJSONSerialization dataWithJSONObject:payload options:0 error:0] encoding:4];
  NSInteger generation=++waveAdvance,account=authEpoch,playback=epoch;
  NSString *session=token;
  __block NSURLSessionDataTask *task=nil;
  task=fetch(path,session,bodyText,^(NSData *data){
    BOOL matching=self->waveRequest==task;
    BOOL valid=matching&&self->waveAdvance==generation&&
      self->authEpoch==account&&self->token==session&&self->epoch==playback;
    task=nil;
    if(!matching)return;
    self->waveRequest=nil;
    if(!valid){[self updateWave];return;}
    id result=get(json(data),@"result");
    NSString *newID=serviceReportID(get(result,@"radioSessionId"));
    NSArray *songs=[self newWaveTracks:get(result,@"sequence")];
    BOOL unavailable=!result||(renew&&!newID.length)||str(get(result,@"unknownSession")).integerValue;
    if((unavailable||!songs.count)&&(result||!renew)&&!retry){
      // A stale session or duplicate-only batch gets one replacement with the same seeds.
      [self loadWaveBatch:seeds refresh:refresh advance:advance renew:1 retry:1 autoplay:autoplay];
      return;
    }
    if(unavailable||!songs.count){
      if(renew&&!self->waveID.length)self->servicePlayingRoom=nil;
      [self updateWave];
      NSString *note=refresh||advance?@"Нет новых рекомендаций":@"Не удалось запустить волну";
      double duration=itemSeconds(self->player);
      if((refresh||advance)&&duration>0&&seconds(self->player.currentTime)>=duration-.1)
        [self pausePlayback:note cancelResume:1];
      else [self notify:note];
      return;
    }
    if(renew){self->waveID=newID;self->waveSeeds=[seeds copy];}
    NSString *batch=serviceReportID(get(result,@"batchId"));
    if(self->servicePlayingRoom.length){NSMutableArray *tagged=[NSMutableArray new];for(NSUInteger i=0;i<songs.count;i++){id item=serviceMarkRoomTrack(songs[i]);if(item)[tagged addObject:item];}songs=tagged;}
    else if(batch&&self->waveID.length){NSMutableArray *tagged=[NSMutableArray new];
      for(NSUInteger i=0;i<songs.count;i++){NSMutableDictionary *item=[songs[i] mutableCopy];item[@"lunavoRadioSession"]=self->waveID;item[@"lunavoRadioBatch"]=batch;item[@"lunavoRadioContext"]=[seeds componentsJoinedByString:@","];[tagged addObject:item];}songs=tagged;}
    for(NSUInteger i=0;i<songs.count;i++)[self rememberWaveTrack:songs[i]];
    if(refresh||advance){
      NSMutableArray *next=[NSMutableArray new];
      NSInteger first=self->index>=WaveHistoryLimit?self->index-WaveHistoryLimit+1:0;
      for(NSInteger i=first;i<=self->index&&i<(NSInteger)self->queue.count;i++)
        [next addObject:self->queue[i]];
      self->index-=first;
      [next addObjectsFromArray:songs];self->queue=next;
      double duration=itemSeconds(self->player);
      if(advance||(self->wantsPlay&&duration>0&&seconds(self->player.currentTime)>=duration-.1)){
        [self start:self->index+1 autoplay:autoplay];return;
      }
      [self updateWave];[self notify:@"Подборка обновлена"];
      if(self->page==Queue)[self draw];
    }else{
      self->queue=songs;
      [self start:0 autoplay:autoplay];
    }
  });
  waveRequest=task;
  [self updateWave];
}
- (BOOL)isDisplayedRow:(UIButton *)button {
  if(button.superview.superview!=body || button.tag<0 || button.tag>=(NSInteger)displayedRows.count)return 0;
  NSArray *live=page==Queue?queue:page==Likes?likes:page==Search?rows:page==Recordings?recordings:page==PlaylistSongs?playlistSongs:nil;
  return button.tag<(NSInteger)live.count && displayedRows[button.tag]==live[button.tag];
}
- (void)removeQueueItem:(id)item at:(NSInteger)at {
  if(at<0||at>=(NSInteger)queue.count||queue[at]!=item)return;
  if(at==index){[self notify:@"Сначала переключите текущий трек"];return;}
  NSMutableArray *q=[queue mutableCopy];[q removeObjectAtIndex:at];if(at<index)index--;queue=q;
  [self draw];
}
- (void)playNextItem:(id)item {
  if(!item)return;
  NSMutableArray *q=[queue mutableCopy]?:[NSMutableArray new];
  waveAdvance++;[self cancelWaveRequest];
  if(!track||index<0||index>=(NSInteger)q.count){
    waveID=nil;servicePlayingRoom=nil;queue=@[item];[self start:0];[self queueFeedback:@"Запускаем воспроизведение" item:item];return;
  }
  [q insertObject:item atIndex:index+1];queue=q;[self draw];[self queueFeedback:@"Добавлено следующим" item:item];
}
- (void)openMenuQueue {
  if(!track)return;
  BOOL full=page==Now||page==Lyrics||(page==Queue&&queuePanel);
  if(!full){previous=page;playerReturnScroll=(PlayerReturnScroll){page,page==Search?request:0,
    page==Queue?queueOffset:page==Recordings?recordingOffset:page==PlaylistSongs?playlistOffset:0,body?body.contentOffset.y:0,body&&renderedPage==page};}
  queuePanel=1;[self go:Queue];
}
- (void)rowTrackMenu:(UIButton *)sender {
  if(![self isDisplayedRow:sender])return;
  if(page==Search&&!searchParent&&[self resultKind:displayedRows[sender.tag]])return;
  [self showTrackMenu:displayedRows[sender.tag] queueIndex:page==Queue?sender.tag:-1];
}
- (void)openPlaylistSongs:(id)playlist {
  if(!uid.length||!playlist)return;
  activePlaylist=playlist;playlistSongs=nil;playlistOffset=0;playlistError=nil;playlistLoading=1;
  NSInteger n=++playlistRequest,accountGeneration=authEpoch;queuePanel=0;[self serviceRefreshPlaylistCover];[self notify:@""];[self go:PlaylistSongs];
  [self menuLoadPlaylistTracks:playlist completion:^(NSArray *tracks,NSString *error){
    if(n!=self->playlistRequest||accountGeneration!=self->authEpoch)return;
    self->playlistLoading=0;self->playlistSongs=tracks;self->playlistError=error;
    if(self->page==PlaylistSongs)[self draw];
  }];
}
- (void)retryPlaylistSongs {if(activePlaylist)[self openPlaylistSongs:activePlaylist];}
- (void)backToPlaylists {[self go:Collection];[self showManagedPlaylists];}
- (void)showManagedPlaylists {
  if(!uid.length){[self login];return;}if(self.presentedViewController)return;
  LunavoTrackMenuController *menu=[LunavoTrackMenuController new];menu.collectionMode=1;
  menu.songTitle=@"Мои плейлисты";menu.songArtists=@"Коллекция";menu.songCover=logo;
  NSInteger accountGeneration=authEpoch;__weak Player *weak=self;
  menu.loadPlaylists=^(void (^done)(NSArray *,NSString *)){Player *owner=weak;
    if(!owner||owner->authEpoch!=accountGeneration){done(nil,@"Аккаунт изменился");return;}[owner menuLoadOwnPlaylists:done];};
  menu.savePlaylist=^(id list,NSString *title,void (^done)(NSString *)){Player *owner=weak;
    if(!owner||owner->authEpoch!=accountGeneration){done(@"Аккаунт изменился");return;}
    [owner menuCreatePlaylist:title track:nil completion:done];};
  menu.deletePlaylist=^(id list,void (^done)(NSString *)){Player *owner=weak;
    if(!owner||owner->authEpoch!=accountGeneration){done(@"Аккаунт изменился");return;}[owner menuDeleteOwnPlaylist:list completion:done];};
  menu.onAction=^(NSInteger action,id payload){Player *owner=weak;
    if(owner&&owner->authEpoch==accountGeneration&&action==MenuOpenPlaylist)[owner openPlaylistSongs:payload];};
  prepareLunavoDialog(menu);
  [menu showList:MenuPlaylists];[self presentViewController:menu animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
- (void)dislikeCurrent { if(track)[self dislikeTrack:track]; }
- (NSArray *)artistReferences:(id)item {
  NSMutableArray *out=[NSMutableArray new];NSArray *entries=arr(get(item,@"artists"));
  for(NSUInteger i=0;i<entries.count;i++){
    id ref=entries[i];NSString *key=menuTrackID(ref);if(key.length&&str(get(ref,@"name")).length)[out addObject:ref];
  }
  return out;
}
- (id)albumReference:(id)item {
  NSArray *albums=arr(get(item,@"albums"));
  for(NSUInteger i=0;i<albums.count;i++){
    id ref=albums[i];if(menuTrackID(ref))return ref;
  }
  NSString *key=menuAlbumID(item);return key.length?@{@"id":key}:nil;
}
- (void)resolveMenuTrack:(id)item completion:(void (^)(id))done {
  NSString *session=token,*tid=sid(item);NSInteger generation=authEpoch;
  if(!uid.length||!tid.length){done(nil);return;}
  fetch(@"/tracks",session,F(@"track-ids=%@",esc(tid)),^(NSData *data){
    if(generation!=self->authEpoch||session!=self->token){done(nil);return;}
    NSArray *found=[self tracks:get(json(data),@"result")];
    for(NSUInteger i=0;i<found.count;i++)if([sid(found[i]) isEqualToString:tid]){done(found[i]);return;}
    done(nil);
  });
}
- (void)openMusicDetails:(id)item artist:(BOOL)artist focus:(NSString *)focus {
  NSString *key=menuTrackID(item);if(!key.length||!uid.length)return;
  if(page!=Search){queuePanel=0;[self go:Search];}
  NSInteger n=++request;
  NSString *path=artist?F(@"/artists/%@/tracks?page=0&page-size=100",key):F(@"/albums/%@/with-tracks",key);
  [self notify:@"Загружаем треки…"];
  [self api:path body:nil done:^(id r){
    if(n!=self->request||self->page!=Search)return;
    NSMutableArray *all=[NSMutableArray new];NSArray *volumes=artist?@[arr(get(r,@"tracks"))?:[NSArray new]]:arr(get(r,@"volumes"));
    for(NSUInteger i=0;i<volumes.count;i++){NSArray *disc=arr(volumes[i]);for(NSUInteger j=0;j<disc.count;j++)[all addObject:disc[j]];}
    if(!self->searchParent){self->searchParent=self->rows?:[NSArray new];self->searchParentOffset=self->body.contentOffset.y;}
    self->body.contentOffset=(CGPoint){0,0};self->rows=[self tracks:all];
    self->detailEntity=item;self->detailArtist=artist;
    self->detailName=str(get(item,artist?@"name":@"title"));if(!self->detailName.length)self->detailName=artist?@"Исполнитель":str(get(r,@"title"));if(!self->detailName.length)self->detailName=@"Альбом";
    self->detailFocusID=nil;NSInteger focusIndex=-1;
    if(focus.length){for(NSUInteger i=0;i<self->rows.count;i++)if([sid(self->rows[i]) isEqualToString:focus]){focusIndex=i;self->detailFocusID=focus;break;}}
    [self notify:focus.length&&focusIndex<0?@"Трек не найден в альбоме":self->rows.count?@"Выберите трек":@"Нет доступных треков"];
    [self draw];
    if(focusIndex>=0)self->body.contentOffset=(CGPoint){0,clampScrollOffset(self->rowsTop+focusIndex*TrackRowStride-self->body.bounds.size.height/3,self->body.contentSize.height,self->body.bounds.size.height)};
  }];
}
- (void)openMenuAlbum:(id)item focus:(BOOL)focus {
  id album=[self albumReference:item];NSString *tid=focus?sid(item):nil;
  if(album){[self openMusicDetails:album artist:0 focus:tid];return;}
  NSInteger n=++request,fromPage=page;
  [self notify:@"Загружаем альбом…"];
  [self resolveMenuTrack:item completion:^(id full){
    if(n!=self->request||self->page!=fromPage)return;
    id resolved=[self albumReference:full];if(resolved)[self openMusicDetails:resolved artist:0 focus:tid];else [self notify:@"Альбом недоступен"];
  }];
}
- (void)showTrackMenu:(id)item queueIndex:(NSInteger)rowIndex {
  if(!item||!sid(item).length||self.presentedViewController)return;
  [self.view endEditing:1];
  NSString *tid=sid(item);BOOL queued=rowIndex>=0&&rowIndex<(NSInteger)queue.count&&queue[rowIndex]==item;
  BOOL current=queued?index==rowIndex:track&&[tid isEqualToString:sid(track)]&&!!get(item,@"local")==!!get(track,@"local");
  BOOL saving=!batchActive&&[saveID isEqualToString:tid],saved=!batchActive&&[self savedEntry:tid]!=nil;
  BOOL online=uid.length&&!get(item,@"local")&&menuTrackID(item)!=nil;
  BOOL pinDesired=![self trackWavePinned:item];
  TrackMenuPlan plan=trackMenuPlan((TrackMenuContext){current,queued,track!=nil,saving,saved,!batchActive&&!saveTask&&[self canSaveID:tid],online});
  NSMutableArray *menuRows=[NSMutableArray new];TrackRepeatMode repeat=[self playbackRepeatMode];NSArray *artistRefs=[self artistReferences:item];
  for(int i=0;i<plan.count;i++){
    TrackMenuEntry e=plan.entries[i];NSString *name=nil,*glyph=nil,*note=nil;BOOL selected=0,more=0;id payload=nil;
    switch(e.action){
      case MenuPinWave:selected=!pinDesired;name=selected?@"Открепить Мою волну":@"Закрепить Мою волну";glyph=selected?@"pin.fill":@"pin";break;
      case MenuTrackWave:name=@"Моя волна по треку";glyph=@"radio";break;
      case MenuPlay:name=@"Воспроизвести";glyph=@"play.fill";break;
      case MenuNext:name=@"Играть следующим";glyph=@"text.badge.plus";break;
      case MenuRemoveQueue:name=@"Убрать из очереди";glyph=@"minus.circle";break;
      case MenuRepeat:name=@"Повторять";glyph=repeat==RepeatOne?@"repeat.1":@"repeat";selected=repeat!=RepeatOff;note=repeat==RepeatOne?@"Один трек":repeat==RepeatAll?@"Всю очередь":@"Выключено";break;
      case MenuQueue:name=@"Открыть очередь";glyph=@"list.bullet";break;
      case MenuSound:name=@"Настройки звука";glyph=@"slider.horizontal.3";break;
      case MenuSave:name=@"Сохранить офлайн";glyph=@"arrow.down.to.line";break;
      case MenuCancelSave:name=@"Отменить скачивание";glyph=@"xmark.circle";break;
      case MenuRemoveSaved:name=@"Удалить из сохранённых";glyph=@"trash";break;
      case MenuPlaylists:name=@"Добавить в плейлист";glyph=@"text.badge.plus";more=1;break;
      case MenuTrack:name=@"Перейти к треку";glyph=@"music.note";break;
      case MenuAlbum:name=@"Перейти к альбому";glyph=@"square.stack";break;
      case MenuArtist:name=@"Перейти к исполнителю";glyph=@"person";more=artistRefs.count!=1;payload=more?nil:artistRefs.firstObject;break;
      case MenuSimilarTracks:if(servicePrivateRoomTrack(item))continue;name=@"Похожие треки";glyph=@"music.note.list";break;
      case MenuSimilarArtists:if(servicePrivateRoomTrack(item))continue;name=@"Похожие исполнители";glyph=@"person.2";more=artistRefs.count!=1;payload=more?nil:artistRefs.firstObject;break;
      case MenuDislikeArtist:if(servicePrivateRoomTrack(item))continue;name=artistRefs.count==1&&serviceArtistDisliked(artistDislikeModels,artistRefs.firstObject)?@"Рекомендовать исполнителя снова":@"Не рекомендовать исполнителя";glyph=@"hand.thumbsdown";more=artistRefs.count!=1;payload=more?nil:artistRefs.firstObject;break;
      default:continue;
    }
    [menuRows addObject:menuRow(e.action,e.group,glyph,name,note,selected,more,payload)];
  }
  LunavoTrackMenuController *menu=[LunavoTrackMenuController new];menu.songTitle=str(get(item,@"title"));menu.songArtists=artists(item);
  menu.songCover=current&&cover?cover:[imageCache objectForKey:artURL(item,@"100x100")]?:logo;
  menu.mayLike=online;menu.liked=[favoriteIDs containsObject:tid];menu.menuRows=menuRows;
  NSInteger accountGeneration=authEpoch,trackGeneration=epoch;
  __weak Player *weak=self;
  menu.onRepeat=^NSInteger{Player *owner=weak;if(!owner||accountGeneration!=owner->authEpoch||trackGeneration!=owner->epoch)return -1;[owner loop];return [owner playbackRepeatMode];};
  menu.loadPlaylists=^(void (^done)(NSArray *,NSString *)){Player *owner=weak;
    if(!owner||accountGeneration!=owner->authEpoch){done(nil,@"Аккаунт изменился");return;}[owner menuLoadOwnPlaylists:done];};
  menu.savePlaylist=^(id list,NSString *title,void (^done)(NSString *)){Player *owner=weak;
    if(!owner||accountGeneration!=owner->authEpoch){done(@"Аккаунт изменился");return;}
    if(title)[owner menuCreatePlaylist:title track:item completion:done];else [owner menuAddTrack:item toPlaylist:list completion:done];};
  menu.loadArtists=^(void (^done)(NSArray *,NSString *)){Player *owner=weak;
    if(!owner||accountGeneration!=owner->authEpoch){done(nil,@"Аккаунт изменился");return;}
    if(artistRefs.count){done(artistRefs,nil);return;}
    [owner resolveMenuTrack:item completion:^(id full){NSArray *refs=[owner artistReferences:full];done(refs,refs.count?nil:@"Исполнители недоступны");}];};
  menu.onAction=^(NSInteger action,id payload){
    Player *owner=weak;if(!owner||accountGeneration!=owner->authEpoch)return;
    switch(action){
      case MenuPinWave:[owner setTrackWavePin:item pinned:pinDesired];break;
      case MenuTrackWave:[owner startTrackWave:item];break;
      case MenuPlay:
        if(queued){if(rowIndex<(NSInteger)owner->queue.count&&owner->queue[rowIndex]==item)[owner start:rowIndex];}
        else{owner->waveID=nil;owner->servicePlayingRoom=nil;owner->queue=@[item];[owner start:0];}break;
      case MenuNext:[owner playNextItem:item];break;
      case MenuRemoveQueue:[owner removeQueueItem:item at:rowIndex];break;
      case MenuQueue:[owner openMenuQueue];break;
      case MenuSound:owner->queuePanel=0;[owner go:Prefs];
        owner->body.contentOffset=(CGPoint){0,clampScrollOffset(owner->soundSettingsTop,owner->body.contentSize.height,owner->body.bounds.size.height)};break;
      case MenuSave:if(![owner savedEntry:tid]&&![owner->saveID isEqualToString:tid])[owner saveTrackItem:item];break;
      case MenuCancelSave:if(!owner->batchActive&&[owner->saveID isEqualToString:tid])[owner cancelSavedDownload];break;
      case MenuRemoveSaved:{id savedItem=[owner savedEntry:tid];if(savedItem)[owner removeSaved:savedItem];break;}
      case MenuLike:[owner likeTrackItem:item];break;
      case MenuTrack:[owner openMenuAlbum:item focus:1];break;
      case MenuAlbum:[owner openMenuAlbum:item focus:0];break;
      case MenuArtist:case MenuArtistItem:[owner openMusicDetails:payload artist:1 focus:nil];break;
      case MenuSimilarTracks:if(!servicePrivateRoomTrack(item))[owner openSimilarCatalog:item artist:0];break;
      case MenuSimilarArtists:if(!servicePrivateRoomTrack(item))[owner openSimilarCatalog:payload artist:1];break;
      case MenuDislikeArtist:if(!servicePrivateRoomTrack(item))[owner serviceArtistDislike:payload];break;
    }
  };
  prepareLunavoDialog(menu);
  [self presentViewController:menu animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
- (void)selectRow:(UIButton *)b {
  if(![self isDisplayedRow:b])return;
  if (page == Search && (b.tag < 0 || b.tag >= (NSInteger)rows.count)) return;
  NSInteger kind = page == Search && !searchParent ? [self resultKind:rows[b.tag]] : 0;
  if(kind){[self openMusicDetails:rows[b.tag] artist:kind==1 focus:nil];return;}
  NSArray *selected = page == Queue ? queue : page == Likes ? likes : page == Recordings ? recordings : page==PlaylistSongs?playlistSongs:rows;
  if (b.tag < 0 || b.tag >= (NSInteger)selected.count)
    return;
  if (page != Queue) {
    waveID = nil;servicePlayingRoom=nil;
    if (page == Search && searchMode == 3 && !searchParent) {
      NSMutableArray *tracksOnly = [NSMutableArray new];
      NSInteger selectedIndex = -1;
      for (NSUInteger i=0; i<rows.count; i++) {
        if ([self resultKind:rows[i]]) continue;
        if ((NSInteger)i == b.tag) selectedIndex = tracksOnly.count;
        [tracksOnly addObject:rows[i]];
      }
      queue = tracksOnly;
      [self start:selectedIndex];
      return;
    }
    queue = page==PlaylistSongs?servicePlaylistTracks(selected,activePlaylist):[selected copy];
  }
  [self start:b.tag];
}
- (BOOL)liked {
  return [favoriteIDs containsObject:sid(track)];
}
- (void)like { [self likeTrackItem:track]; }
- (void)likeTrackItem:(id)item {
  if(get(item,@"local")){[self notify:@"Эта запись сохранена офлайн"];return;}
  if(!uid){[self notify:@"Войдите в аккаунт"];return;}
  if(!item || !sid(item).length)return;
  [likeActions addObject:item];
  if(!favoriteIDs && !readingLikes)[self loadLikes];else [self drainLikeActions];
}
// The retired local history keys contained only app-owned listen metadata.
// Delete exactly the device/current authenticated account keys, not saved
// recordings, their index, credentials, other users or unrelated preferences.
- (void)removeRetiredHistoryForAccount:(NSString *)account {
  NSArray *keys=serviceRetiredHistoryKeys(account);
  for(NSUInteger i=0;i<keys.count;i++)[DEF removeObjectForKey:keys[i]];
}
- (void)showCloudHistory {if(uid.length)[self serviceOpenSection:ServiceHistory];else [self login];}
- (void)start:(NSInteger)i { [self start:i autoplay:!audioInterruption.retryPending]; }
- (void)start:(NSInteger)i autoplay:(BOOL)autoplay {
  if (i < 0 || i >= (NSInteger)queue.count)
    return;
  [self finishListening:ListeningOther];
  audioInterruptionCancelResume(&audioInterruption);unexpectedlyPausedAt=0;
  [self cancelCardMotion];[self prepareMiniSlide];
  [[NSNotificationCenter defaultCenter] removeObserver:self name:@"AVPlayerItemDidPlayToEndTimeNotification" object:nil];
  playedCurrent = 0;
  [self cancelWaveRequest];
  s3Waiting=0;
  if(s3Playback){[self finishFade];blending=0;}
  s3Playback=0;s3PlaybackDeadline=0;s3LyricsURL=nil;s3MediaURL=nil;s3LyricsLoading=0;s3LyricsMessage=nil;s3AutoLyricsURL=nil;
  [streamTask cancel];
  [imageTask cancel];[self resetHighResCover];
  [lyricsTask cancel];
  lyricGeneration++;extraLyricCredits=nil;unisonETag=unisonQuery=nil;
  if (!blending) {
    [self finishFade];
    [player pause];
  }
  blending = 0;
  manualTail = 0;
  player = nil;
  pendingEQ = nil;
  pendingURL = nil;
  localPlaybackPath = nil;
  mixReady = 0;
  visualDirection=i<index?-1:1;
  index = i;
  track = queue[i];privateRoomTrack=servicePrivateRoomTrack(track)||(servicePlayingRoom.length&&waveID.length);listeningPlaybackOwner=authEpoch;
  if(waveID.length)[self rememberWaveTrack:track];
  if (restoreEpoch != epoch + 1 || ![resumeID isEqualToString:sid(track)]) {
    resumeSeconds = 0;
    resumeID = nil;
    restoreEpoch = 0;
  }
  lyricMode = Automatic;
  NSString *path = artURL(track, @"400x400");
  if(!path.length||get(track,@"savedFile")){if(backdropCover)[self beginThemeChange];backdropCover=nil;coverSeed=0;}
  UIImage *fullCover = [imageCache objectForKey:path];
  artwork = nil;
  if(fullCover)[self updateCoverImage:fullCover];
  else {cover=[imageCache objectForKey:artURL(track,@"100x100")];[self refreshMaterial];}
  // The thumbnail is just a placeholder; use the actual 400px artwork once for the theme.
  lyricsSource = nil;
  lines = times = nil;
  lyricState=LyricSearching;
  NSInteger n = ++epoch;
  replaced = 0;
  loading=1;
  wantsPlay=autoplay&&!audioInterruption.active;
  [self notify:wantsPlay?@"Загрузка…":@"На паузе"];
  [self draw];
  NSString *filePath = savedItemPath(track);
  if (get(track, @"savedFile")) {
    localPlaybackPath = filePath ?: @"missing";
    [self playURL:filePath ? [NSURL fileURLWithPath:filePath] : nil];
    return;
  }
  if (path.length) {
    NSInteger baseGeneration=coverGeneration;NSDictionary *baseTrack=track;
    void (^showCover)(UIImage *) = ^(UIImage *image) {
      if (n != self->epoch || baseGeneration!=self->coverGeneration || baseTrack!=self->track || !image)
        return;
      if([self updateCoverImage:image])[self draw];
      if (image && image.size.width > 0 && image.size.height > 0) {
        self->artwork = [[MPMediaItemArtwork alloc]
            initWithBoundsSize:image.size
                requestHandler:^UIImage *(CGSize requested) {
                  return image;
                }];
        self->remoteSecond = -1;
      }

    };
    if (fullCover)
      showCover(fullCover);
    else
      imageTask = fetch(path, nil, nil, ^(NSData *d) {
        if(n!=self->epoch||baseGeneration!=self->coverGeneration||baseTrack!=self->track)return;
        CGImageRef decoded=boundedCoverDecodeTo(d,400);
        UIImage *pic=decoded?[UIImage imageWithCGImage:decoded]:nil;if(decoded)CGImageRelease(decoded);
        if(!pic){
          [self beginThemeChange];self->backdropCover=nil;self->coverSeed=0;[self refreshMaterial];[self draw];
          return;
        }
        [self->imageCache setObject:pic forKey:path cost:CGImageGetWidth(pic.CGImage)*CGImageGetHeight(pic.CGImage)*4];
        showCover(pic);
      });
  }
  [self route];
}
- (void)route {
  [self remoteReplacement];
}
- (void)original { [self originalWithLossless:losslessPreferred()]; }
- (void)originalWithLossless:(BOOL)high {
  NSString *tid = sid(track);
  NSInteger n = epoch;
  if (!uid) {
    loading = wantsPlay = 0;
    [self notify:@"Войдите в аккаунт для воспроизведения"];
    [self draw];
    return;
  }
  long ts = time(0);
  PlaybackQuality requested=playbackQuality(high);
  NSString *quality=F(@"%s",requested.quality),*codecs=F(@"%s",requested.codecs);
  NSString *sig = signData(F(@"%ld%@%@%@raw", ts, tid, quality,
                             [codecs stringByReplacingOccurrencesOfString:@","
                                                               withString:@""]),
                           YM_SIGN_KEY);
  sig = [sig stringByReplacingOccurrencesOfString:@"=" withString:@""];
  NSString *url = F(@"/get-file-info?ts=%ld&trackId=%@&quality=%@&codecs=%@&"
                    @"transports=raw&sign=%@",
                    ts, tid, quality, codecs, esc(sig));
  streamTask = fetch(url, token, nil, ^(NSData *d) {
    if (n != self->epoch)
      return;
    id info = get(get(json(d), @"result"), @"downloadInfo");
    NSString *link = str(get(info, @"url"));
    if (!https(link))
      link = str(arr(get(info, @"urls")).firstObject);
    NSURL *usable=https(link)?[NSURL URLWithString:link]:nil;
    if(!usable.host.length)usable=nil;
    if(playbackRetryHQ(high,usable!=nil)){[self originalWithLossless:0];return;}
    [self playURL:usable];
  });
}
- (void)playURL:(NSURL *)url {
  if(!LUNAVO_NETWORK_ENABLED && ![url.scheme isEqualToString:@"file"])url=nil;
  visualMeterGeneration++;visualMeterLevel=0;lastMeterTick=0;pulseAverage=0;pulseScale=1;
  loading = 0;
  if (!url) {
    [self finishFade];
    wantsPlay = 0;
    lyricState=localPlaybackPath.length?LyricOffline:LyricMissing;
    [self notify:localPlaybackPath.length ? @"Сохранённая запись не найдена" : @"Запись недоступна. Проверьте подписку"];
    [self draw];
    return;
  }
  mixReady = 0;
  // Build the mix on an item which has never been used by a player.
  AVPlayerItem *item = [AVPlayerItem playerItemWithURL:url];
  pendingEQ = item;
  pendingURL = url;
  eqDeadline = time(0) + 6;
  loading = 1;
  NSInteger generation = epoch;
  @try {
    [item.asset
        loadTracksWithMediaType:@"soun"
              completionHandler:^(NSArray *tracks, NSError *error) {
                [[NSOperationQueue mainQueue] addOperationWithBlock:^{
                  if (self->epoch != generation || self->pendingEQ != item)
                    return;
                  [self finishPreparation:error ? nil : tracks.firstObject];
                }];
              }];
  } @catch (id exception) {
    [self finishPreparation:nil];
  }
}
- (void)finishPreparation:(id)audioTrack {
  AVPlayerItem *item = pendingEQ;
  NSURL *url = pendingURL;
  pendingEQ = nil;
  pendingURL = nil;
  if (!item || !url)
    return;
  AVPlayer *prepared = nil;
  @try {
    if (audioTrack && attachEQ(item, audioTrack)) {
      prepared = [AVPlayer playerWithPlayerItem:item];
    }
  } @catch (id exception) {
    prepared = nil;
  }
  mixReady = prepared != nil;
  mixURL = mixReady ? url : nil;
  [self beginPlayback:prepared ?: [AVPlayer playerWithURL:url]];
}
- (void)beginPlayback:(AVPlayer *)ready {
  loading = 0;
  if (!ready) {
    if(s3Playback){[self clearFckLyrics];s3Playback=replaced=0;s3PlaybackDeadline=0;s3MediaURL=nil;s3LyricsMessage=nil;loading=1;[self original];return;}
    [self finishFade];
    wantsPlay = 0;
    lyricState=LyricMissing;
    [self notify:@"Не удалось открыть аудио"];
    [self draw];
    return;
  }
  player = ready;
  player.volume=systemVolumeMixGain(legacyVolumeGain,outgoing?0:1);
  [self commands:1];
  [[NSNotificationCenter defaultCenter] removeObserver:self name:@"AVPlayerItemDidPlayToEndTimeNotification" object:nil];
  [[NSNotificationCenter defaultCenter]
      addObserver:self
         selector:@selector(ended:)
             name:@"AVPlayerItemDidPlayToEndTimeNotification"
           object:player.currentItem];
  if (restoreEpoch == epoch && resumeSeconds > 0) {
    [self seekListening:(CMTime){(long long)(resumeSeconds * 1000), 1000, 1, 0} exact:1];
    resumeSeconds = 0;
    restoreEpoch = 0;
  }
  resumeID=nil;
  NSString *pausedNote=nil;
  if(wantsPlay&&!audioInterruption.active){
    if([self activatePlaybackSession])[self playPreparedPlayer];
    else{wantsPlay=0;[player pause];[self finishFade];pausedNote=@"Звук временно недоступен. Нажмите «Воспроизвести» позже.";}
  }else if(audioInterruption.active){wantsPlay=0;pausedNote=@"На паузе";}
  if (localPlaybackPath.length) {
    lyricState=LyricOffline;
    [self notify:pausedNote?:@"Сохранено офлайн"];
    [self draw];
    return;
  }
  if(s3Playback){
    if(!s3LyricsURL&&!lines.count)lyricState=LyricSearching;
    [self notify:pausedNote?:@"Подключение к F#ck Censor…"];
    [self draw];
    [self maybeAutoFckLyrics];
    return;
  }
  [self notify:pausedNote?:@"Яндекс Музыка"];
  if(!s3LyricsURL)[self loadLyrics];
  [self draw];
}
- (void)finishFade {
  [outgoing pause];
  outgoing = nil;
  player.volume=systemVolumeMixGain(legacyVolumeGain,1);
}
- (void)ended:(NSNotification *)note {
  [[NSOperationQueue mainQueue] addOperationWithBlock:^{
    if (!self->wantsPlay || note.object != self->player.currentItem)
      return;
    [self finishListening:ListeningNatural];
    if ([self playbackRepeatMode]==RepeatOne)
      [self start:self->index];
    else
      [self next];
  }];
}
- (void)next {
  BOOL autoplay=!audioInterruption.active&&!audioInterruption.retryPending;
  audioInterruptionCancelResume(&audioInterruption);
  if (index + 1 < (NSInteger)queue.count) {
    [self finishListening:ListeningSkip];
    [self start:index+1 autoplay:autoplay];
    return;
  }
  if (waveID.length) {
    if(waveRequest||wavePreparing)return;
    if(!privateRoomTrack||servicePlayingRoom.length)[self rememberWaveTrack:track];
    [self loadWaveBatch:waveSeeds?:@[@"user:onyourwave"] refresh:0 advance:1 renew:0 retry:0 autoplay:autoplay];
    return;
  }
  if(repeatAtEnd([self playbackRepeatMode],0,queue.count)){[self start:0 autoplay:autoplay];return;}
  [self finishListening:ListeningSkip];[player pause];
  wantsPlay = 0;
  [self notify:@"Конец очереди"];
  [self draw];
}
- (void)prev {
  [self finishListening:ListeningBack];[self start:index > 0 ? index - 1 : 0];
}
- (void)shuffle {
  if (queue.count < 2)
    return;
  NSUInteger next = arc4random_uniform((unsigned)queue.count - 1);
  if (next >= (NSUInteger)index)
    next++;
  [self finishListening:ListeningSkip];[self start:next];
}
- (TrackRepeatMode)playbackRepeatMode {
  return effectiveTrackRepeat(currentRepeatMode(),waveID.length>0);
}
- (void)loop {
  [DEF setObject:[NSNumber numberWithInteger:cycleTrackRepeatForContext([self playbackRepeatMode],waveID.length>0)] forKey:@"repeat.mode"];
  [self draw];
}
- (double)playingRate {
  return player&&wantsPlay&&!audioInterruption.active&&player.timeControlStatus==AVPlayerTimeControlStatusPlaying?player.rate:0;
}
- (BOOL)activatePlaybackSession {
  AVAudioSession *session=[AVAudioSession sharedInstance];
  return [session setCategory:@"AVAudioSessionCategoryPlayback" error:0]&&[session setActive:1 error:0];
}
- (void)playPreparedPlayer {
  unexpectedlyPausedAt=0;
  if(s3Playback&&player&&player.currentItem.status!=1)s3PlaybackDeadline=time(0)+18;
  [player play];
}
- (void)publishPlaybackInfo {
  if(!track||(!player&&!playedCurrent))return;
  double d=itemSeconds(player);if(!(d>0))d=str(get(track,@"durationMs")).doubleValue/1000;
  if(!(d>0))return;
  double t=player?seconds(player.currentTime):resumeSeconds;
  remoteSecond=(NSInteger)t;remoteRate=[self playingRate];
  NSMutableDictionary *info=[@{
    MPMediaItemPropertyTitle:str(get(track,@"title")),MPMediaItemPropertyArtist:artists(track),
    MPMediaItemPropertyPlaybackDuration:@(d),MPNowPlayingInfoPropertyElapsedPlaybackTime:@(t),
    MPNowPlayingInfoPropertyPlaybackRate:@(remoteRate)
  } mutableCopy];
  if(artwork)info[MPMediaItemPropertyArtwork]=artwork;
  [MPNowPlayingInfoCenter defaultCenter].nowPlayingInfo=info;
}
- (void)syncLyricsClock {
  BOOL active=page==Lyrics&&times.count&&!audioInterruption.active&&[UIApplication sharedApplication].applicationState==0;
  if(!active){[lyricsClock invalidate];lyricsClock=nil;return;}
  if(!lyricsClock){__weak Player *weak=self;
    lyricsClock=[NSTimer scheduledTimerWithTimeInterval:1./60 repeats:1 block:^(NSTimer *timer){
      if(!weak)[timer invalidate];else [weak followLyrics];
    }];
  }
}
- (void)syncPlaybackControls {
  [self updateMiniVersionLabel];
  [self updateWave];
  if(playButton){playButton.accessibilityLabel=wantsPlay?@"Пауза":@"Воспроизвести";
    NSString *name=wantsPlay?@"pause.fill":@"play.fill";double size=playButton.bounds.size.height;
    [playButton setImage:page==Now||page==Lyrics?editorialControlImage(name,size):controlImage(name,size) forState:0];}
  [self syncVisualClock];[self syncLyricsClock];[self displayPosition];
  [self publishPlaybackInfo];
}
- (void)pausePlayback:(NSString *)note cancelResume:(BOOL)cancel {
  if(cancel)audioInterruptionCancelResume(&audioInterruption);
  [self flushListening];wantsPlay=0;unexpectedlyPausedAt=0;waveAdvance++;[self cancelWaveRequest];
  [player pause];[self finishFade];blending=0;visualMeterEnabled=0;
  if(note&&track)[self notify:note];
  [self syncPlaybackControls];
}
- (void)pauseRequested { [self pausePlayback:nil cancelResume:1]; }
- (void)playRequested {
  if(!track||[self playingRate]>0)return;
  audioInterruptionCancelResume(&audioInterruption);
  BOOL activated=0;
  if(audioInterruption.active){
    if(![self activatePlaybackSession]){[self pausePlayback:@"Звук временно недоступен. Нажмите «Воспроизвести» позже." cancelResume:1];return;}
    audioInterruptionClear(&audioInterruption);interruptionPreviousMessage=nil;activated=1;
  }
  if(!player&&!loading){
    if([resumeID isEqualToString:sid(track)])restoreEpoch=epoch+1;
    [self start:index];return;
  }
  [self finishFade];[self cancelWaveRequest];
  if(player&&itemSeconds(player)>0&&seconds(player.currentTime)>=itemSeconds(player)-.05){
    if(waveID.length){[self next];return;}
    [self seekListening:(CMTime){0,1000,1,0} exact:1];
  }
  if(player&&!activated&&![self activatePlaybackSession]){
    [self pausePlayback:@"Звук временно недоступен. Нажмите «Воспроизвести» позже." cancelResume:1];return;
  }
  wantsPlay=1;[self playPreparedPlayer];[self syncPlaybackControls];
}
- (void)toggle {if(wantsPlay)[self pauseRequested];else [self playRequested];}
- (void)handleAudioInterruption:(NSNotification *)note {
  id kind=get(note.userInfo,AVAudioSessionInterruptionTypeKey);
  if(![kind isKindOfClass:[NSNumber class]])return;
  NSInteger type=[kind integerValue];
  if(type==AVAudioSessionInterruptionTypeBegan){
    if(!audioInterruptionBegin(&audioInterruption,wantsPlay,track!=nil,epoch))return;
    interruptionPreviousMessage=message;
    [self pausePlayback:@"Воспроизведение приостановлено" cancelResume:0];
  }else if(type==AVAudioSessionInterruptionTypeEnded&&audioInterruption.active){
    id option=get(note.userInfo,AVAudioSessionInterruptionOptionKey);
    BOOL shouldResume=[option isKindOfClass:[NSNumber class]]&&([option integerValue]&AVAudioSessionInterruptionOptionShouldResume);
    BOOL resume=audioInterruptionEnd(&audioInterruption,shouldResume,epoch,track&&(player||loading));
    if(resume&&[self activatePlaybackSession]){
      wantsPlay=1;[self playPreparedPlayer];[self notify:interruptionPreviousMessage?:@""];
      interruptionPreviousMessage=nil;[self syncPlaybackControls];
    }else if(resume){
      [self pausePlayback:@"На паузе" cancelResume:0];
      audioInterruptionScheduleRetry(&audioInterruption,epoch,CACurrentMediaTime());
    }else{interruptionPreviousMessage=nil;[self pausePlayback:@"На паузе" cancelResume:1];}
  }
}
- (void)audioInterrupted:(NSNotification *)note {
  if([NSThread isMainThread])[self handleAudioInterruption:note];
  else [[NSOperationQueue mainQueue] addOperationWithBlock:^{[self handleAudioInterruption:note];}];
}
- (void)audioRouteChanged:(NSNotification *)note {
  id reason=get(note.userInfo,AVAudioSessionRouteChangeReasonKey);
  if(![reason isKindOfClass:[NSNumber class]]||[reason integerValue]!=AVAudioSessionRouteChangeReasonOldDeviceUnavailable)return;
  void (^pause)(void)=^{[self pausePlayback:@"На паузе" cancelResume:1];};
  if([NSThread isMainThread])pause();else [[NSOperationQueue mainQueue] addOperationWithBlock:pause];
}
- (void)resetAudioAfterMediaServices {
  double saved=player?seconds(player.currentTime):resumeSeconds;
  audioInterruptionClear(&audioInterruption);interruptionPreviousMessage=nil;
  [self pausePlayback:nil cancelResume:1];[self finishListening:ListeningOther];
  ++epoch;++lyricGeneration;[streamTask cancel];streamTask=nil;[lyricsTask cancel];lyricsTask=nil;
  [[NSNotificationCenter defaultCenter] removeObserver:self name:@"AVPlayerItemDidPlayToEndTimeNotification" object:nil];
  pendingEQ=nil;pendingURL=nil;player=outgoing=nil;mixReady=0;mixURL=nil;loading=0;
  s3Waiting=s3Playback=replaced=s3LyricsLoading=0;s3PlaybackDeadline=0;s3MediaURL=s3LyricsURL=s3AutoLyricsURL=nil;
  lines=times=nil;lyricsSource=nil;extraLyricCredits=nil;unisonETag=unisonQuery=nil;lyricState=LyricIdle;localPlaybackPath=nil;
  resumeID=track?sid(track):nil;resumeSeconds=saved>=0&&saved<86400?saved:0;restoreEpoch=0;
  [self commands:track!=nil];[self publishPlaybackInfo];
  if(track)[self notify:@"На паузе. Нажмите «Воспроизвести»."];[self draw];
}
- (void)audioServicesReset:(NSNotification *)note {
  if([NSThread isMainThread])[self resetAudioAfterMediaServices];
  else [[NSOperationQueue mainQueue] addOperationWithBlock:^{[self resetAudioAfterMediaServices];}];
}
- (void)audioForeground {
  audioInterruptionForeground(&audioInterruption,CACurrentMediaTime());
  [self syncPlaybackControls];[self refreshUnison:1];
}
- (void)acknowledgeSystemVolume {
  if(legacyVolumeGain>=1)return;
  // Remove the old attenuation only after an explicit acknowledgement and silence.
  // Pending preparation may finish, but wantsPlay=false prevents automatic resume.
  audioInterruptionCancelResume(&audioInterruption);
  [self flushListening];wantsPlay=0;waveAdvance++;[self cancelWaveRequest];
  [player pause];[self finishFade];
  legacyVolumeGain=1;player.volume=1;
  [DEF setBool:1 forKey:@"volume.system.v1"];
  remoteSecond=-1;[self draw];
}
- (void)maybeShowSystemVolumeNotice {
  if(!systemVolumeNoticeRequired(legacyVolumeGain,volumeNoticePresented)||
      width<100||self.presentedViewController||[UIApplication sharedApplication].applicationState!=0)return;
  volumeNoticePresented=1;
  __weak Player *weak=self;
  LunavoDialog *notice=makeDialog(@"Громкость теперь системная",F(@"Старый уровень Lunavo: %.0f%%. Воспроизведение останется на паузе. Убавьте звук iPhone перед следующим воспроизведением.",legacyVolumeGain*100),@[@"Понятно"],0,-1,0,^(NSInteger i,NSString *text){[weak acknowledgeSystemVolume];});
  [self presentViewController:notice animated:!UIAccessibilityIsReduceMotionEnabled() completion:nil];
}
- (void)displayPosition {
  if((!player&&!resumeID)||(!progress&&!ribbon))return;
  double d=itemSeconds(player);
  if(!(d>0))d=str(get(track,@"durationMs")).doubleValue/1000;
  double t=player?seconds(player.currentTime):resumeSeconds;
  if(d>0){
    double ratio=progress.tracking?progress.value:playbackFraction(t,d);
    if(progress&&!progress.tracking)progress.value=ratio;
    ribbon.fraction=seekRibbon.fraction=ratio;[ribbon setNeedsDisplay];[seekRibbon setNeedsDisplay];
    timerLabel.text=clockText(scrubTime(t,d,ratio,progress.tracking));durationLabel.text=clockText(d);
  }
}
- (void)seekChanged:(UISlider *)slider {
  if(slider!=progress)return;
  if(slider.tracking)[self displayPosition];else [self seek];
}
- (void)commitSeek:(UISlider *)sender { if(sender==progress)[self seek]; }
- (void)seek {
  if(!progress)return;
  if (!player && resumeID) {
    double duration = str(get(track, @"durationMs")).doubleValue / 1000;
    if (duration > 1)
      resumeSeconds = limitTime(duration * progress.value, 0, duration - 1);
    [self displayPosition];
    return;
  }
  double duration = itemSeconds(player);
  if (player&&duration > 0) {
    [self finishFade];
    double pos = duration * progress.value;
    manualTail = duration - pos <= fadeLength + 1;
    if (pos > duration - 0.8)
      pos = duration > 0.8 ? duration - 0.8 : 0;
    [self seekListening:(CMTime){(long long)(pos * 1000), 1000, 1, 0} exact:0];
  }
}
- (void)tick {
  [self refreshCloudHistory];
  if(eqRedrawPending&&page==Prefs)[self draw];
  [self syncVisualClock];
  if(queueToastTitle.length&&CACurrentMediaTime()>=queueToastDeadline){
    queueToastTitle=queueToastTrack=nil;[self layoutQueueFeedback];
  }
  [self refreshS3];[self checkForUpdate];[self refreshUnison:0];
  if(audioInterruptionRecover(&audioInterruption,[UIApplication sharedApplication].applicationState==0,CACurrentMediaTime())){
    interruptionPreviousMessage=nil;[self pausePlayback:@"На паузе" cancelResume:1];
  }
  if(audioInterruptionTakeRetry(&audioInterruption,epoch,track&&(player||loading),CACurrentMediaTime())){
    if([self activatePlaybackSession]){
      wantsPlay=1;[self playPreparedPlayer];[self notify:interruptionPreviousMessage?:@""];[self syncPlaybackControls];
    }else [self pausePlayback:@"Звук временно недоступен. Нажмите «Воспроизвести» позже." cancelResume:1];
  }
  if(!audioInterruption.active&&!audioInterruption.retryPending)interruptionPreviousMessage=nil;
  if (pendingEQ && time(0) >= eqDeadline)
    [self finishPreparation:nil];
  [self updateThumbs];[self requestHighResCover];
  if (waiting)
    [self poll];
  if (!player)return;
  if(audioInterruption.active){listeningDiscontinuity(&listeningClock);[self displayPosition];return;}
  if(audioUnexpectedPause(&unexpectedlyPausedAt,wantsPlay&&!(waveID.length&&(waveRequest||wavePreparing)),player.currentItem.status==1,
      player.timeControlStatus==AVPlayerTimeControlStatusPaused,CACurrentMediaTime())){
    [self pausePlayback:@"На паузе" cancelResume:1];return;
  }
  if(s3Playback && s3PlaybackDeadline && player.currentItem.status==1){
    s3PlaybackDeadline=0;
    [self notify:[self versionBadge]==2?@"Играет версия без цензуры":@"Версия без цензуры"];
    [self maybeAutoFckLyrics];
  }
  [self updateMiniVersionLabel];
  int badge=[self versionBadge];
  if(badge&&([message isEqualToString:@"Версия без цензуры"]||[message isEqualToString:@"Играет версия без цензуры"])) {
    NSString *expected=badge==2?@"Играет версия без цензуры":@"Версия без цензуры";
    if(![message isEqualToString:expected])[self notify:expected];
  }
  if (player.currentItem.status == 2 ||
      (wantsPlay&&s3Playback&&s3PlaybackDeadline&&time(0)>=s3PlaybackDeadline)) {
    if (mixReady && mixURL && !s3Playback) {
      NSURL *retry = mixURL;
      mixReady = 0;
      mixURL = nil;
      double saved = seconds(player.currentTime);
      if (saved > 0) {
        resumeSeconds = saved;
        restoreEpoch = epoch;
      }
      [[NSNotificationCenter defaultCenter] removeObserver:self name:@"AVPlayerItemDidPlayToEndTimeNotification" object:nil];
      [lyricsTask cancel];
      lyricGeneration++;
      if(s3LyricsLoading){s3LyricsURL=nil;s3LyricsLoading=0;s3LyricsMessage=nil;}
      [player pause];
      player = nil;
      [self beginPlayback:[AVPlayer playerWithURL:retry]];
      if (eqEnabled)
        [self notify:@"Для этой записи эквалайзер недоступен"];
      return;
    }
    if (replaced) {
      [lyricsTask cancel];
      lyricGeneration++;
      [[NSNotificationCenter defaultCenter] removeObserver:self name:@"AVPlayerItemDidPlayToEndTimeNotification" object:nil];
      [player pause];
      player = nil;
      replaced=0;s3Playback=0;s3PlaybackDeadline=0;s3LyricsURL=nil;s3MediaURL=nil;s3LyricsLoading=0;s3LyricsMessage=nil;s3AutoLyricsURL=nil;
      lyricsTask=nil;times=lines=nil;lyricsSource=nil;extraLyricCredits=nil;unisonETag=unisonQuery=nil;lyricState=LyricSearching;
      localPlaybackPath=nil;
      loading=1;
      mixReady=0;mixURL=nil;
      [self notify:@"F#ck Censor недоступен · оригинал"];
      [self original];
      return;
    }
    [self finishListening:ListeningOther];[self finishFade];
    [self notify:@"Ошибка воспроизведения"];
    [player pause];
    player = nil;
    wantsPlay = 0;
    [lyricsTask cancel];lyricsTask=nil;++lyricGeneration;
    if(!lines.count)lyricState=localPlaybackPath.length?LyricOffline:LyricMissing;
    [self draw];
    return;
  }
  double t = seconds(player.currentTime),
         d = itemSeconds(player);
  [self observeListening:0];
  if (outgoing) {
    double remain =
        itemSeconds(outgoing) - seconds(outgoing.currentTime);
    if (remain <= 0.1 || fadeLength <= 0 || !outgoing.rate)
      [self finishFade];
    else if ([self playingRate]>0) {
      double r = remain / fadeLength;
      if (r > 1)
        r = 1;
      outgoing.volume=systemVolumeMixGain(legacyVolumeGain,r);
      player.volume=systemVolumeMixGain(legacyVolumeGain,1-r);
    }
  } else if (!s3Playback && fadeLength > 0 && [self playingRate]>0 && !manualTail &&
             [self playbackRepeatMode]!=RepeatOne && d > fadeLength * 2 && t > 0 &&
             d - t <= fadeLength && index + 1 < (NSInteger)queue.count) {
    // Automatic crossfade is a natural transition, not a user skip. Report measured time only.
    [self finishListening:ListeningNatural];
    outgoing = player;
    blending = 1;
    [self start:index + 1];
    return;
  }
  if ([self playingRate]>0 && t >= 0.25 && !playedCurrent) {
    playedCurrent = 1;
  }
  if(d>0&&(remoteSecond!=(NSInteger)t||remoteRate!=[self playingRate])){
    [self publishPlaybackInfo];
  }
  if (progress || ribbon)
    [self displayPosition];
}
- (void)updateLyricEdgeMask {
  if(page!=Lyrics||!lyricEdgeMask||!body)return;
  CGRect viewport=body.bounds;
  if(viewport.size.height<=0)return;
  double bottom=viewport.origin.y+viewport.size.height;
  NSInteger lo=0,hi=lyricViews.count;
  while(lo<hi){
    NSInteger mid=lo+(hi-lo)/2;UILabel *line=lyricViews[mid];
    if(line.frame.origin.y+line.frame.size.height<=bottom)lo=mid+1;else hi=mid;
  }
  double fade=0;
  if(lo<(NSInteger)lyricViews.count&&(!times.count||lo!=activeLine)){
    UILabel *line=lyricViews[lo];
    fade=lyricPartialFadeLength(line.frame.origin.y,line.frame.size.height,bottom,viewport.size.height);
  }
  [CATransaction begin];[CATransaction setDisableActions:1];
  if(fade>0){
    lyricEdgeMask.locations=@[@0.0,@(1-fade/viewport.size.height),@1.0];
    lyricEdgeMask.frame=viewport;
    if(body.layer.mask!=lyricEdgeMask)body.layer.mask=lyricEdgeMask;
  }else if(body.layer.mask==lyricEdgeMask)body.layer.mask=nil;
  [CATransaction commit];
}
- (void)scrollViewDidScroll:(UIScrollView *)scroll {
  if(scroll==body)[self updateLyricEdgeMask];
}
- (void)scrollViewWillBeginDragging:(UIScrollView *)scroll {
  if (scroll != body || page != Lyrics)
    return;
  scrollTime = 0;
  followAgain = 1;
  followAt = CACurrentMediaTime() + 4;
}
- (void)jumpToLine:(UIButton *)button {
  if (!player || page != Lyrics || button.superview != body || renderedLyricEpoch!=epoch || button.tag < 0 ||
      button.tag >= (NSInteger)times.count)
    return;
  double target = [times[button.tag] doubleValue],
         d = itemSeconds(player);
  if (!(target >= 0 && target < 86400) || (d > 0 && target >= d))
    return;
  [self finishFade];
  manualTail = d > 0 && d - target <= fadeLength + 1;
  [self cancelWaveRequest];[self updateWave];
  remoteSecond = -1;
  followAt = scrollTime = 0;
  followAgain = 1;
  [self seekListening:(CMTime){(long long)(target * 1000 + 0.5), 1000, 1, 0} exact:1];
}
- (void)paintWords:(NSInteger)i time:(double)t {
  if(i<0||!times.count||i>=(NSInteger)lyricViews.count)return;
  if(lastPaintLine==i&&t>=lastPaint&&t-lastPaint<.030)return;
  UILabel *labelView=lyricViews[i];NSString *text=lines[i];
  if(wordPaintLine!=i){
    wordPaintLine=i;wordPaintSpans=nil;
    if(text.length&&text.length<=LyricWordTextMax){
      unsigned short chars[LyricWordTextMax];
      for(NSUInteger j=0;j<text.length;j++)chars[j]=[text characterAtIndex:j];
      NSData *marks=nil;
      if(lines==lyricInlineLines&&times==lyricInlineTimes&&i<(NSInteger)lyricInlineRows.count)marks=lyricInlineRows[i];
      double start=[times[i] doubleValue],next=i+1<(NSInteger)times.count?[times[i+1] doubleValue]:itemSeconds(player);
      if(!(next>0))next=str(get(track,@"durationMs")).doubleValue/1000.;
      LyricTimedWord words[LyricWordMarksMax];int usedActual;
      unsigned count=lyricBuildWords(chars,(unsigned)text.length,marks.bytes,(unsigned)(marks.length/sizeof(LyricWordMark)),start,next,words,&usedActual);
      if(count)wordPaintSpans=[NSData dataWithBytes:words length:count*sizeof(LyricTimedWord)];
    }
  }
  const LyricTimedWord *words=wordPaintSpans.bytes;NSUInteger count=wordPaintSpans.length/sizeof(LyricTimedWord);
  if(!count){labelView.textColor=rgb(lyricColors.active);lastPaintLine=i;lastPaint=t;return;}
  NSInteger completed=0,current=-1;
  for(NSUInteger j=0;j<count;j++){
    LyricWordPhase phase=lyricWordPhase(t,words[j]);
    if(phase==LyricWordCompleted)completed++;
    else if(phase==LyricWordCurrent)current=j;
  }
  BOOL unchanged=lastPaintLine==i&&lastPaintCurrent==current&&lastPaintCompleted==completed;
  lastPaintLine=i;lastPaint=t;lastPaintCurrent=current;lastPaintCompleted=completed;
  if(unchanged)return;
  NSMutableAttributedString *styled=[[NSMutableAttributedString alloc] initWithString:text];
  [styled addAttribute:NSFontAttributeName value:labelView.font range:(NSRange){0,text.length}];
  [styled addAttribute:NSForegroundColorAttributeName value:rgb(lyricColors.past) range:(NSRange){0,text.length}];
  for(NSUInteger j=0;j<count;j++){
    LyricTimedWord w=words[j];if(w.from+w.length>text.length||!w.length)continue;
    LyricWordPhase phase=lyricWordPhase(t,w);
    int ink=phase==LyricWordCompleted?lyricColors.active:phase==LyricWordCurrent?lyricColors.word:lyricColors.past;
    NSRange range={w.from,w.length};
    [styled addAttribute:NSForegroundColorAttributeName value:rgb(ink) range:range];
    if(phase==LyricWordCurrent&&lyricColors.underlineWord)
      [styled addAttribute:NSUnderlineStyleAttributeName value:[NSNumber numberWithInteger:1] range:range];
  }
  labelView.attributedText=styled;
}
- (void)layoutLyricRowsKeepingAnchor:(BOOL)keep {
  if(!lyricViews.count||lyricViews.count!=lyricJumpButtons.count)return;
  double width=body.bounds.size.width,y=lyricRowsStart,offset=body.contentOffset.y;
  NSInteger anchor=-1;double anchorY=0;
  if(keep)for(NSUInteger i=0;i<lyricViews.count;i++){
    UILabel *line=lyricViews[i];
    if(line.frame.origin.y+line.frame.size.height>offset){anchor=i;anchorY=line.frame.origin.y;break;}
  }
  for(NSUInteger i=0;i<lyricViews.count;i++){
    UILabel *line=lyricViews[i];UIButton *jump=lyricJumpButtons[i];
    double textH=line.frame.size.height,rowH=lyricTapRowHeight(textH);
    line.frame=R(16,y+(rowH-textH)/2,width-22,textH);jump.frame=R(0,y,width,rowH);
    y+=rowH+8;
  }
  double delta=y-lyricRowsEnd;lyricRowsEnd=y;
  CGRect credit=lyricCreditsPanel.frame;credit.origin.y+=delta;lyricCreditsPanel.frame=credit;
  body.contentSize=(CGSize){width,body.contentSize.height+delta};
  if(anchor>=0){UILabel *line=lyricViews[anchor];body.contentOffset=(CGPoint){0,clampScrollOffset(offset+line.frame.origin.y-anchorY,body.contentSize.height,body.bounds.size.height)};}
}
- (void)followLyrics {
  if (page != Lyrics || !player || !times.count ||
      times.count != lyricViews.count)
    return;
  double clock = CACurrentMediaTime(), t = seconds(player.currentTime);
  double at=t+([self playingRate]>0?.25:0);
  NSInteger lo = 0, hi = times.count;
  while (lo < hi) {
    NSInteger mid = lo + (hi - lo) / 2;
    if ([times[mid] doubleValue] <= at)
      lo = mid + 1;
    else
      hi = mid;
  }
  NSInteger current = lo - 1;
  BOOL changed = current != activeLine;
  if (changed) {
    lastPaintLine=-1;wordPaintLine=-1;wordPaintSpans=nil;
    UILabel *before=activeLine>=0?lyricViews[activeLine]:nil;
    UILabel *after=current>=0?lyricViews[current]:nil;
    if(before){
      before.attributedText=nil;before.font=lyricIdleFont;before.textColor=rgb(activeLine<current?lyricColors.past:lyricColors.upcoming);before.text=lines[activeLine];
      CGRect rect=before.frame;rect.size.height=[before sizeThatFits:(CGSize){rect.size.width,10000}].height+4;before.frame=rect;
      UIButton *jump=lyricJumpButtons[activeLine];jump.accessibilityTraits&=~UIAccessibilityTraitSelected;
    }
    if(after){
      after.font=lyricActiveFont;after.textColor=rgb(lyricColors.active);after.text=lines[current];
      CGRect rect=after.frame;rect.size.height=[after sizeThatFits:(CGSize){rect.size.width,10000}].height+4;after.frame=rect;
      UIButton *jump=lyricJumpButtons[current];jump.accessibilityTraits|=UIAccessibilityTraitSelected;
    }
    // A seek can cross several lines; update only the rows whose past/future status changed.
    for(NSInteger j=0;j<(NSInteger)lyricViews.count;j++){
      if(j==current||j==activeLine||(j<current)==(j<activeLine))continue;
      UILabel *line=lyricViews[j];line.textColor=rgb(j<current?lyricColors.past:lyricColors.upcoming);
    }
    activeLine=current;
    [self layoutLyricRowsKeepingAnchor:body.dragging||body.decelerating||clock<followAt];
    lyricFocusBar.hidden=after==nil;
    if(after)lyricFocusBar.frame=R(4,after.frame.origin.y+4,3,after.frame.size.height-8);
    [self updateLyricEdgeMask];
  }
  [self paintWords:current time:t];
  if (body.dragging || body.decelerating) {
    followAt = clock + 4;
    followAgain = 1;
    scrollTime = 0;
    return;
  }
  if (clock < followAt)
    return;
  if (changed || followAgain) {
    followAgain = 0;
    UILabel *line = current >= 0 ? lyricViews[current] : nil;
    scrollFrom=body.contentOffset.y;
    scrollTo=line?lyricScrollTarget(line.frame.origin.y,line.frame.size.height,body.bounds.size.height,body.contentSize.height):0;
    scrollStart = clock;
    scrollTime = lineTravel(scrollTo - scrollFrom);
    if (UIAccessibilityIsReduceMotionEnabled()) {
      body.contentOffset = (CGPoint){0, scrollTo};
      scrollTime = 0;
    }
  }
  if (scrollTime > 0) {
    double p = limitTime((clock - scrollStart) / scrollTime, 0, 1);
    body.contentOffset = (CGPoint){0, scrollFrom + (scrollTo - scrollFrom) * p *
                                                       p * (3 - 2 * p)};
    if (p >= 1)
      scrollTime = 0;
  }
}
- (void)searching:(NSString *)provider {
  BOOL changed=lyricState!=LyricSearching;
  lyricState=LyricSearching;
  if(changed&&page==Lyrics&&!lines.count)[self draw];
}
- (void)retryLyrics {
  if(page!=Lyrics||lines.count||!lyricCanRetry(lyricsViewState(lyricState,0,loading),player!=nil,
      localPlaybackPath.length||get(track,@"savedFile")))return;
  [lyricsTask cancel];lyricsTask=nil;++lyricGeneration;
  s3AutoLyricsURL=nil;s3FallbackLyricsEpoch=-1;s3LyricsURL=nil;s3LyricsLoading=0;
  lyricState=LyricSearching;
  [self draw];
  if(s3Playback)[self maybeAutoFckLyrics];else [self loadLyrics];
}
- (void)openUnisonCredit:(NSString *)creditKey {
  if(unisonLyricsEnabled&&page==Lyrics&&lines.count&&[lyricsSource isEqualToString:@"Unison"]&&extraLyricCredits[creditKey])
    [[UIApplication sharedApplication] openURL:[NSURL URLWithString:extraLyricCredits[creditKey]] options:[NSDictionary new] completionHandler:nil];
}
- (void)openUnisonSong {[self openUnisonCredit:@"songURL"];}
- (void)openUnisonCurator {[self openUnisonCredit:@"curatorURL"];}
- (void)refreshUnison:(BOOL)opening {
  if(!unisonLyricsEnabled||page!=Lyrics||!player||lyricsTask||localPlaybackPath.length||
     [UIApplication sharedApplication].applicationState!=0||!lines.count||
     ![lyricsSource isEqualToString:@"Unison"]||!extraLyricCredits||
     !unisonRefreshDue(opening,CACurrentMediaTime(),unisonCheckedAt))return;
  [self lookupExtraLyrics:1];
}
- (void)lookupExtraLyrics:(BOOL)unison {
  if(lyricMode!=Automatic||localPlaybackPath.length||(unison&&!unisonLyricsEnabled)){[self missingLyrics];return;}
  NSString *title=lyricTrackTitle(track),*artist=lyricString(get(arr(get(track,@"artists")).firstObject,@"name"));
  if(unison)artist=trimText(artists(track));
  NSString *album=lyricString(get(arr(get(track,@"albums")).firstObject,@"title"));
  double d=itemSeconds(player);if(!(d>0))d=str(get(track,@"durationMs")).doubleValue/1000;
  NSURL *url=extraLyricsURL(unison,title,artist,album,d);
  if(!url){[self missingLyrics];return;}
  NSInteger generation=lyricGeneration,trackEpoch=epoch;
  BOOL refreshing=unison&&[lyricsSource isEqualToString:@"Unison"]&&lines.count&&extraLyricCredits;
  NSString *etag=refreshing&&[unisonQuery isEqualToString:url.absoluteString]?unisonETag:nil;
  lyricsTask=[[S3CatalogRequest new] start:url limit:256*1024 accept:@"application/json" checking:etag completion:^(NSData *data,NSString *newETag,BOOL unchanged){
    if(generation!=self->lyricGeneration||trackEpoch!=self->epoch||self->localPlaybackPath.length)return;
    if(unchanged&&refreshing){self->lyricsTask=nil;self->unisonCheckedAt=CACurrentMediaTime();return;}
    NSDictionary *entry=externalLyricResult(json(data),unison,title,artist,album,d);
    if(entry){
      self->extraLyricCredits=unison?entry:nil;self->unisonETag=unison?newETag:nil;self->unisonQuery=unison?url.absoluteString:nil;self->unisonCheckedAt=CACurrentMediaTime();
      self->lyricsSource=unison?@"Unison":@"Kugou";
      if([entry[@"format"] isEqualToString:@"plain"]){
        NSString *text=lyricUsablePlain(entry[@"raw"]);
        if(text){self->lines=[text componentsSeparatedByString:@"\n"];self->times=nil;
          self->lyricsTask=nil;self->lyricState=LyricFound;if(self->page==Lyrics)[self draw];return;}
      }
      [self parseLyrics:entry[@"raw"]];if(self->lines.count)return;
    }
    if(!unison&&unisonLyricsEnabled)[self lookupExtraLyrics:1];
    else [self missingLyrics];
  }];
}
- (void)missingLyrics {
  lyricsTask=nil;times=lines=nil;lyricsSource=nil;extraLyricCredits=nil;unisonETag=unisonQuery=nil;lyricState=LyricMissing;
  if(page==Lyrics)[self draw];
}
- (void)fallbackLyrics {
  if (lyricMode == YandexOnly)
    [self requestLyrics:0];
  else
    [self lookupLRCLIB];
}
- (void)lookupLRCLIB {
  NSString *title = lyricTrackTitle(track);
  NSString *artist = str(get(arr(get(track, @"artists")).firstObject, @"name"));
  if (!title.length || !artist.length) {
    if (allowYandex(replaced, lyricMode))
      [self requestLyrics:0];
    else
      [self missingLyrics];
    return;
  }
  [self searching:@"LRCLIB"];
  NSInteger generation = lyricGeneration;
  if (lyricMode == NetEaseOnly) {
    double d = itemSeconds(player);
    if (!(d > 0))
      d = str(get(track, @"durationMs")).doubleValue / 1000;
    [self lookupNetEase:title artist:artist duration:d plain:nil];
    return;
  }
  NSString *url =
      F(@"https://lrclib.net/api/search?track_name=%@&artist_name=%@",
        esc(title), esc(artist));
  lyricsTask = fetch(url, nil, nil, ^(NSData *data) {
    if (generation != self->lyricGeneration)
      return;
    NSArray *matches = arr(json(data));
    if (!matches)
      self->sourceFailure = 1;
    double duration = itemSeconds(self->player);
    if (!(duration > 0))
      duration = str(get(self->track, @"durationMs")).doubleValue / 1000;
    NSString *plain = nil, *synced = nil;
    double best = 4;
    for (NSUInteger i = 0; i < matches.count; i++) {
      id row = matches[i];
      if (![matchKey(str(get(row, @"trackName")))
              isEqualToString:matchKey(title)] ||
          !artistMatches(str(get(row, @"artistName")), artist,
                         artists(self->track)))
        continue;
      double delta = duration - str(get(row, @"duration")).doubleValue;
      if (delta < 0)
        delta = -delta;
      if (duration > 0 && delta > 4)
        continue;
      if (!plain.length)
        plain = lyricUsablePlain(str(get(row, @"plainLyrics")));
      NSString *candidate = str(get(row, @"syncedLyrics"));
      if (duration > 0 && delta <= best && candidate.length) {
        best = delta;
        synced = candidate;
      }
    }
    self->lyricsSource = @"Текст · LRCLIB";
    if (synced.length)
      [self parseLyrics:synced];
    if (self->lines.count)
      return;
    if (self->lyricMode == LRCLibOnly)
      [self finishPlain:plain];
    else
      [self lookupNetEase:title artist:artist duration:duration plain:plain];
  });
}
- (void)finishPlain:(NSString *)plain {
  plain=lyricUsablePlain(plain);
  if (!plain.length) {
    lyricsSource = nil;
    if (allowYandex(replaced, lyricMode))
      [self requestLyrics:0];
    else
      [self lookupExtraLyrics:0];
    return;
  }
  lyricsSource = @"Текст · LRCLIB";
  times = nil;
  lines = [plain componentsSeparatedByString:@"\n"];
  lyricsTask=nil;lyricState=LyricFound;
  if (page == Lyrics)
    [self draw];
}
- (void)lookupNetEase:(NSString *)title
               artist:(NSString *)artist
             duration:(double)d
                plain:(NSString *)plain {
  [self searching:@"NetEase"];
  if (!(d > 0)) {
    [self finishPlain:plain];
    return;
  }
  NSInteger generation = lyricGeneration;
  NSString *url = F(
      @"https://music.163.com/api/cloudsearch/pc?s=%@&type=1&limit=15&offset=0",
      esc(F(@"%@ %@", title, artist)));
  lyricsTask = fetch(url, nil, nil, ^(NSData *data) {
    if (generation != self->lyricGeneration)
      return;
    id result = get(json(data), @"result");
    if (!result)
      self->sourceFailure = 1;
    NSArray *songs = arr(get(result, @"songs"));
    double best = 4;
    NSString *match = nil;
    for (NSUInteger i = 0; i < songs.count; i++) {
      id song = songs[i];
      NSString *name = str(get(arr(get(song, @"ar")).firstObject, @"name"));
      if (!artistMatches(name, artist, artists(self->track)) ||
          ![matchKey(str(get(song, @"name"))) isEqualToString:matchKey(title)])
        continue;
      double delta = d - str(get(song, @"dt")).doubleValue / 1000;
      if (delta < 0)
        delta = -delta;
      if (delta <= best && [get(song, @"id") isKindOfClass:[NSNumber class]]) {
        best = delta;
        match = sid(song);
      }
    }
    if (!match.length) {
      [self finishPlain:plain];
      return;
    }
    self->lyricsTask =
        fetch(F(@"https://music.163.com/api/song/lyric?id=%@&lv=-1&kv=-1&tv=-1",
                esc(match)),
              nil, nil, ^(NSData *bytes) {
                if (generation != self->lyricGeneration)
                  return;
                if (!bytes.length)
                  self->sourceFailure = 1;
                self->lyricsSource = @"Текст · NetEase";
                [self parseLyrics:str(get(get(json(bytes), @"lrc"), @"lyric"))];
                if (!self->lines.count)
                  [self finishPlain:plain];
              });
  });
}
- (void)loadLyrics {
  lyricMode=Automatic;s3LyricsURL=nil;s3LyricsLoading=0;extraLyricCredits=nil;unisonETag=unisonQuery=nil;
  [lyricsTask cancel];
  lyricGeneration++;
  sourceFailure = 0;
  lyricsSource = nil;
  times = lines = nil;
  lyricState=LyricSearching;
  if (allowYandex(replaced, lyricMode))
    [self requestLyrics:1];
  else
    [self lookupLRCLIB];
}
- (void)requestLyrics:(BOOL)timed {
  if (!allowYandex(replaced, lyricMode)) {
    [self missingLyrics];
    return;
  }
  [self searching:@"Яндекс"];
  NSString *tid = sid(track);
  NSInteger n = lyricGeneration;
  long ts = time(0);
  NSString *sig = signData(F(@"%@%ld", tid, ts), YM_LYRICS_SIGN_KEY);
  lyricsTask = fetch(
      F(@"/tracks/%@/lyrics?format=%@&timeStamp=%ld&sign=%@", tid,
        timed ? @"LRC" : @"TEXT", ts, esc(sig)),
      token, nil, ^(NSData *d) {
        if (n != self->lyricGeneration)
          return;
        NSString *url = str(get(get(json(d), @"result"), @"downloadUrl"));
        if (!https(url)) {
          if (timed)
            [self fallbackLyrics];
          else
            [self lookupExtraLyrics:0];
          return;
        }
        self->lyricsTask = fetch(url, nil, nil, ^(NSData *bytes) {
          if (n != self->lyricGeneration)
            return;
          NSString *raw =
              bytes ? [[NSString alloc] initWithData:bytes encoding:4] : nil;
          if (timed) {
            self->lyricsSource = @"Текст · Яндекс";
            [self parseLyrics:raw];
            if (!self->lines.count) {
              [self fallbackLyrics];
            }
          } else {
            raw=lyricUsablePlain(raw);
            self->lyricsSource=raw.length?@"Текст · Яндекс":nil;
            self->times = nil;
            self->lines =
                raw.length ? [raw componentsSeparatedByString:@"\n"] : nil;
            if(self->lines.count){self->lyricsTask=nil;self->lyricState=LyricFound;if(self->page==Lyrics)[self draw];}
            else [self lookupExtraLyrics:0];
          }
        });
      });
}
- (void)parseLyrics:(NSString *)s {
  NSMutableArray *a=[NSMutableArray new],*b=[NSMutableArray new],*inlineRows=[NSMutableArray new];BOOL anyActual=0;
  NSArray *all = [s componentsSeparatedByString:@"\n"];
  for (NSUInteger i = 0; i < all.count && a.count < 500; i++) {
    NSArray *parts = [trimText(all[i]) componentsSeparatedByString:@"]"];
    if (parts.count != 2 || ![parts[0] hasPrefix:@"["])
      continue;
    NSArray *stamp =
        [[parts[0] substringFromIndex:1] componentsSeparatedByString:@":"];
    if (stamp.count != 2 || !trimText(str(parts[1])).length ||
        !stampOK(stamp[0], 0) || !stampOK(stamp[1], 1))
      continue;
    double sec = [stamp[1] doubleValue];
    if (sec < 0 || sec >= 60 || ![stamp[1] length])
      continue;
    double timestamp = [stamp[0] doubleValue] * 60 + sec;
    if (b.count && timestamp < [b[b.count - 1] doubleValue])
      continue;
    NSString *line=trimText(parts[1]);NSData *metadata=[NSData dataWithBytes:0 length:0];
    if(line.length<=LyricWordTextMax){
      unsigned short raw[LyricWordTextMax],clean[LyricWordTextMax];LyricWordMark marks[LyricWordMarksMax];unsigned count=0;
      for(NSUInteger j=0;j<line.length;j++)raw[j]=[line characterAtIndex:j];
      unsigned cleanLength=lyricStripWordMarks(raw,(unsigned)line.length,clean,marks,&count);
      if(cleanLength!=line.length)line=[[NSString alloc] initWithCharacters:clean length:cleanLength];
      if(count){metadata=[NSData dataWithBytes:marks length:count*sizeof(LyricWordMark)];anyActual=1;}
    }
    if(!line.length)continue;
    [a addObject:line];[inlineRows addObject:metadata];
    [b addObject:F(@"%.3f",
                   [stamp[0] doubleValue] * 60 + [stamp[1] doubleValue])];
  }
  if(!lyricUsablePlain([a componentsJoinedByString:@"\n"])){
    lines=times=lyricInlineRows=nil;lyricInlineLines=lyricInlineTimes=nil;lyricsSource=nil;return;
  }
  lines=a;
  times=lyricTimingMatches(s3LyricsURL!=nil,s3Playback)?b:nil;
  lyricInlineRows=times&&anyActual?inlineRows:nil;lyricInlineLines=lines;lyricInlineTimes=times;
  if(!lines.count){lyricsSource=nil;return;}
  lyricsTask=nil;lyricState=LyricFound;
  if(page==Lyrics)[self draw];
}
@end
@interface LunavoScene : UIResponder <UIWindowSceneDelegate>
@property(nonatomic, strong) UIWindow *window;
@end
@implementation LunavoScene
- (void)sceneDidBecomeActive:(UIScene *)scene {
  [(Player *)self.window.rootViewController audioForeground];
  [(Player *)self.window.rootViewController refreshS3];
  [(Player *)self.window.rootViewController checkForUpdate];
  [(Player *)self.window.rootViewController maybeShowSystemVolumeNotice];
}
- (void)sceneWillResignActive:(UIScene *)scene {
  [(Player *)self.window.rootViewController pauseCloudHistory];
  [(Player *)self.window.rootViewController pauseUpdateCheck];
  [(Player *)self.window.rootViewController pauseCatalog];
}
- (void)scene:(UIScene *)scene
    willConnectToSession:(UISceneSession *)s
                 options:(UISceneConnectionOptions *)o {
  if (![scene isKindOfClass:[UIWindowScene class]])
    return;
  self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
  self.window.rootViewController = [Player new];
  [self.window makeKeyAndVisible];
}
@end
@interface LunavoDelegate : UIResponder <UIApplicationDelegate>
@end
@implementation LunavoDelegate
@end
int main(int argc, char **argv) {
  @autoreleasepool {
    return UIApplicationMain(argc, argv, nil, @"LunavoDelegate");
  }
}
