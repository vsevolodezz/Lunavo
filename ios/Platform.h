#ifdef WITH_APPLE_SDK
#import <AVFoundation/AVFoundation.h>
#import <CommonCrypto/CommonHMAC.h>
#import <MediaPlayer/MediaPlayer.h>
#import <QuartzCore/QuartzCore.h>
#import <Security/Security.h>
#import <UIKit/UIKit.h>
#import <JavaScriptCore/JavaScriptCore.h>
#import <ImageIO/ImageIO.h>
#include <time.h>
#else
// ABI declarations for the Windows cross-build. Apple builds import the SDK
// above.
typedef signed char int8_t;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef double CGFloat;
typedef _Bool BOOL;
typedef struct {
  double x, y;
} CGPoint;
typedef struct {
  double width, height;
} CGSize;
typedef struct {
  CGPoint origin;
  CGSize size;
} CGRect;
typedef struct {
  double top, left, bottom, right;
} UIEdgeInsets;
typedef struct {
  long long value;
  int timescale;
  unsigned flags;
  long long epoch;
} CMTime;
#define nil ((id)0)
@class NSString, NSData, NSURL, NSURLResponse, NSError, NSArray, NSDictionary,
    NSCharacterSet, UIColor, UIFont, CALayer, UIImage, UIView, NSNotification;
@protocol UIApplicationDelegate
@end
@protocol UIWindowSceneDelegate
@end
@protocol UITextFieldDelegate
@end
@protocol UIDocumentPickerDelegate
@end
enum { UIDocumentPickerModeImport=0 };
@protocol NSURLSessionTaskDelegate
@end
@protocol NSURLSessionDataDelegate
@end
__attribute__((objc_root_class))
@interface NSObject {
  Class isa;
}
+ (id)alloc;
+ (id)new;
+ (Class)class;
- (id)init;
- (BOOL)isKindOfClass:(Class)c;
- (BOOL)isEqual:(id)object;
- (NSString *)description;
@end
@interface NSNull : NSObject
+ (NSNull *)null;
@end
@interface NSString : NSObject
- (NSInteger)compare:(NSString *)other options:(NSUInteger)options;
- (NSInteger)localizedStandardCompare:(NSString *)other;
- (NSString *)stringByTrimmingCharactersInSet:(NSCharacterSet *)set;
+ (id)stringWithFormat:(NSString *)fmt, ...;
- (id)initWithData:(NSData *)data encoding:(NSUInteger)enc;
- (id)initWithCharacters:(const unsigned short *)characters length:(NSUInteger)len;
- (NSString *)stringByAppendingString:(NSString *)s;
- (NSString *)stringByReplacingOccurrencesOfString:(NSString *)s
                                        withString:(NSString *)r;
- (NSString *)stringByAddingPercentEncodingWithAllowedCharacters:
    (NSCharacterSet *)set;
- (NSArray *)componentsSeparatedByString:(NSString *)sep;
- (NSString *)substringFromIndex:(NSUInteger)i;
- (unsigned short)characterAtIndex:(NSUInteger)i;
- (BOOL)hasSuffix:(NSString *)s;
- (BOOL)hasPrefix:(NSString *)s;
- (BOOL)isEqualToString:(NSString *)s;
- (NSData *)dataUsingEncoding:(NSUInteger)e;
@property(readonly) NSUInteger length;
@property(readonly) const char *UTF8String;
@property(readonly) double doubleValue;
@property(readonly) NSInteger integerValue;
@property(readonly) NSString *lowercaseString;
@property(readonly) NSString *pathExtension;
@property(readonly) NSString *stringByDeletingPathExtension;
@end
@interface NSCharacterSet : NSObject
+ (id)whitespaceAndNewlineCharacterSet;
+ (id)characterSetWithCharactersInString:(NSString *)characters;
+ (id)alphanumericCharacterSet;
@end
@interface NSArray : NSObject
- (NSArray *)sortedArrayUsingSelector:(SEL)selector;
- (BOOL)isEqualToArray:(NSArray *)array;
- (NSArray *)sortedArrayUsingSelector:(SEL)selector;
+ (id)arrayWithObjects:(const id[])objects count:(NSUInteger)n;
- (id)objectAtIndexedSubscript:(NSUInteger)i;
@property(readonly) NSUInteger count;
@property(readonly) id firstObject;
- (NSString *)componentsJoinedByString:(NSString *)sep;
- (BOOL)containsObject:(id)b;
@end
@interface NSMutableArray : NSArray
- (void)addObjectsFromArray:(NSArray *)array;
- (void)setObject:(id)object atIndexedSubscript:(NSUInteger)index;
- (void)removeObjectAtIndex:(NSUInteger)index;
- (void)addObject:(id)o;
- (void)removeAllObjects;
- (void)removeObject:(id)o;
@end
@interface NSMutableSet : NSObject
- (void)addObjectsFromArray:(NSArray *)array;
- (BOOL)containsObject:(id)key;
@property(readonly) NSUInteger count;
@end
@interface NSDictionary : NSObject
@property(readonly) NSArray *allKeys;
+ (id)dictionaryWithObjects:(const id[])objects
                    forKeys:(const id[])keys
                      count:(NSUInteger)n;
- (id)objectForKeyedSubscript:(id)key;
@end
@interface NSData : NSObject
+ (id)dataWithBytes:(const void *)bytes length:(NSUInteger)len;
@property(readonly) const void *bytes;
@property(readonly) NSUInteger length;
- (NSString *)base64EncodedStringWithOptions:(NSUInteger)opt;
@end
@interface NSMutableData : NSData
- (void)appendData:(NSData *)data;
@end
@interface NSURL : NSObject
@property(readonly) NSString *host, *user, *password, *query, *fragment, *absoluteString;
+ (id)URLWithString:(NSString *)url;
+ (NSURL *)fileURLWithPath:(NSString *)path;
@end
@interface NSURLResponse : NSObject
@property(readonly) long long expectedContentLength;
@property(readonly) NSString *MIMEType;
@end
@interface NSHTTPURLResponse : NSURLResponse
@property(readonly) NSInteger statusCode;
- (NSString *)valueForHTTPHeaderField:(NSString *)field;
@end
@interface NSMutableURLRequest : NSObject
+ (id)requestWithURL:(NSURL *)url;
@property(copy) NSString *HTTPMethod;
@property(copy) NSData *HTTPBody;
@property double timeoutInterval;
- (void)setValue:(NSString *)s forHTTPHeaderField:(NSString *)h;
@end
@interface NSURLRequest : NSObject
@property(readonly) NSURL *URL;
@end
@interface NSMutableURLRequest (HistoryCache)
@property NSInteger cachePolicy;
@end
enum { NSURLRequestReloadIgnoringLocalCacheData=1 };
@interface NSURLSessionTask : NSObject
- (void)cancel;
@end
@interface NSURLSessionDataTask : NSURLSessionTask
- (void)resume;
- (void)cancel;
@end
typedef NSInteger NSURLSessionResponseDisposition;
enum { NSURLSessionResponseCancel=0, NSURLSessionResponseAllow=1 };
@interface NSURLSessionConfiguration : NSObject
+ (instancetype)ephemeralSessionConfiguration;
@property BOOL HTTPShouldSetCookies;
@property(strong) id HTTPCookieStorage, URLCredentialStorage, URLCache;
@property double timeoutIntervalForRequest, timeoutIntervalForResource;
@end
@class NSOperationQueue;
@interface NSURLSession : NSObject
+ (instancetype)sessionWithConfiguration:(NSURLSessionConfiguration *)configuration delegate:(id)delegate delegateQueue:(NSOperationQueue *)queue;
- (NSURLSessionDataTask *)dataTaskWithRequest:(id)request;
- (void)finishTasksAndInvalidate;
+ (NSURLSession *)sharedSession;
- (NSURLSessionDataTask *)
    dataTaskWithRequest:(id)req
      completionHandler:(void (^)(NSData *, NSURLResponse *, NSError *))handler;
@end
@interface NSThread : NSObject
+ (BOOL)isMainThread;
@end
@interface NSOperationQueue : NSObject
@property NSInteger maxConcurrentOperationCount;
- (void)cancelAllOperations;
+ (NSOperationQueue *)mainQueue;
- (void)addOperationWithBlock:(void (^)(void))block;
@end
@interface NSJSONSerialization : NSObject
+ (NSData *)dataWithJSONObject:(id)obj
                       options:(NSUInteger)o
                         error:(NSError **)e;
+ (id)JSONObjectWithData:(NSData *)data
                 options:(NSUInteger)o
                   error:(NSError **)e;
@end
@interface NSFileManager : NSObject
+ (NSFileManager *)defaultManager;
- (BOOL)fileExistsAtPath:(NSString *)path;
- (NSDictionary *)attributesOfItemAtPath:(NSString *)path error:(NSError **)error;
- (BOOL)moveItemAtPath:(NSString *)from toPath:(NSString *)to error:(NSError **)error;
- (NSArray *)contentsOfDirectoryAtPath:(NSString *)path error:(NSError **)e;
@end
@interface NSUserDefaults : NSObject
- (id)objectForKey:(NSString *)key;
- (NSArray *)arrayForKey:(NSString *)key;
- (NSString *)stringForKey:(NSString *)key;
- (void)setObject:(id)value forKey:(NSString *)key;
- (void)removeObjectForKey:(NSString *)key;
+ (NSUserDefaults *)standardUserDefaults;
- (BOOL)boolForKey:(NSString *)key;
- (void)setBool:(BOOL)v forKey:(NSString *)key;
@end
@interface NSTimer : NSObject
+ (NSTimer *)timerWithTimeInterval:(double)t repeats:(BOOL)r block:(void (^)(NSTimer *))b;
+ (id)scheduledTimerWithTimeInterval:(double)t
                             repeats:(BOOL)r
                               block:(void (^)(NSTimer *))b;
- (void)invalidate;
@end
@interface NSRunLoop : NSObject
+ (NSRunLoop *)mainRunLoop;
- (void)addTimer:(NSTimer *)timer forMode:(NSString *)mode;
@end
extern NSString *const NSRunLoopCommonModes;
@interface UIApplication : NSObject
+ (UIApplication *)sharedApplication;
- (void)openURL:(NSURL *)url
              options:(NSDictionary *)options
    completionHandler:(void (^)(BOOL))completion;
@end
@interface UIPasteboard : NSObject
+ (UIPasteboard *)generalPasteboard;
@property(copy) NSString *string;
@end
@interface NSNotificationCenter : NSObject
+ (NSNotificationCenter *)defaultCenter;
- (void)addObserver:(id)o selector:(SEL)s name:(NSString *)n object:(id)obj;
- (void)removeObserver:(id)o;
- (void)removeObserver:(id)o name:(NSString *)name object:(id)obj;
@end
@interface UIColor : NSObject
+ (UIColor *)colorWithRed:(double)r
                    green:(double)g
                     blue:(double)b
                    alpha:(double)a;
@end
@interface UIFont : NSObject
+ (UIFont *)systemFontOfSize:(double)s weight:(double)w;
@end
@interface UIFontMetrics : NSObject
+ (UIFontMetrics *)defaultMetrics;
- (UIFont *)scaledFontForFont:(UIFont *)font;
@end
@interface CALayer : NSObject
@property(strong) id contents;
@property double cornerRadius;
@property NSUInteger maskedCorners;
@property(strong) CALayer *mask;
@property CGRect frame;
@end
typedef struct CGPath const *CGPathRef;
typedef struct CGImage *CGImageRef;
typedef struct CGContext *CGContextRef;
typedef struct CGColorSpace *CGColorSpaceRef;
enum { kCGImageAlphaPremultipliedLast=1, kCGBitmapByteOrder32Big=4<<12 };
extern CGColorSpaceRef CGColorSpaceCreateDeviceRGB(void);
extern void CGColorSpaceRelease(CGColorSpaceRef);
extern CGContextRef CGBitmapContextCreate(void *,NSUInteger,NSUInteger,NSUInteger,NSUInteger,CGColorSpaceRef,unsigned);
extern void CGContextDrawImage(CGContextRef,CGRect,CGImageRef);
extern void CGContextRelease(CGContextRef);
extern NSUInteger CGImageGetWidth(CGImageRef),CGImageGetHeight(CGImageRef);
@interface CAShapeLayer : CALayer
@property CGPathRef path;
@end
@interface UIColor (Paths)
- (void)setStroke;
- (void)setFill;
@end
@interface UIBezierPath : NSObject
+ (instancetype)bezierPath;
@property double lineWidth;
@property(readonly) CGPathRef CGPath;
- (void)moveToPoint:(CGPoint)p;
- (void)addLineToPoint:(CGPoint)p;
- (void)closePath;
- (void)stroke;
- (void)fill;
@end
@interface UIImage : NSObject
@property(readonly) CGImageRef CGImage;
+ (UIImage *)imageNamed:(NSString *)name;
+ (UIImage *)systemImageNamed:(NSString *)name;
+ (UIImage *)imageWithData:(NSData *)data;
@end
@interface UIView : NSObject
@property(readonly) UIView *superview;
@property CGRect frame;
@property(readonly) CGRect bounds;
@property(readonly) CGSize intrinsicContentSize;
- (void)sizeToFit;
@property(readonly) UIEdgeInsets safeAreaInsets;
@property(readonly) CALayer *layer;
@property(readonly) NSArray *subviews;
@property(strong) UIColor *backgroundColor, *tintColor;
@property BOOL clipsToBounds;
@property(getter=isHidden) BOOL hidden;
@property(getter=isUserInteractionEnabled) BOOL userInteractionEnabled;
@property(getter=isOpaque) BOOL opaque;
@property BOOL isAccessibilityElement;
@property(copy) NSString *accessibilityLabel;
- (void)setNeedsDisplay;
- (void)setNeedsLayout;
@property NSInteger tag, contentMode;
- (void)addSubview:(UIView *)v;
- (void)removeFromSuperview;
- (BOOL)endEditing:(BOOL)force;
@end
enum { UIViewContentModeScaleAspectFit=1, UIViewContentModeScaleAspectFill=2 };
@interface UIImageView : UIView
@property(strong) UIImage *image;
@end
@interface UILabel : UIView
@property(copy) NSString *text;
@property(strong) UIFont *font;
@property(strong) UIColor *textColor;
@property NSInteger textAlignment, numberOfLines;
@property BOOL adjustsFontSizeToFitWidth;
@property CGFloat minimumScaleFactor;
@end
@interface UIControl : UIView
- (void)addTarget:(id)t action:(SEL)a forControlEvents:(NSUInteger)e;
@property(readonly, getter=isTracking) BOOL tracking;
@property(getter=isEnabled) BOOL enabled;
@end
@interface UIButton : UIControl
+ (UIButton *)buttonWithType:(NSInteger)t;
@property(readonly) UILabel *titleLabel;
- (void)setTitle:(NSString *)t forState:(NSUInteger)s;
- (void)setTitleColor:(UIColor *)c forState:(NSUInteger)s;
- (void)setImage:(UIImage *)i forState:(NSUInteger)s;
@end
@interface UISwitch : UIControl
@property(copy) NSString *accessibilityLabel;
@property(getter=isOn) BOOL on;
@property(strong) UIColor *onTintColor;
@end
@interface UISlider : UIControl
@property float value;
@end
@interface UITextField : UIControl
@property(copy) NSString *accessibilityLabel;
@property(copy) NSString *text, *placeholder;
@property(strong) UIColor *textColor;
@property(getter=isSecureTextEntry) BOOL secureTextEntry;
@property(strong) UIView *leftView;
@property NSInteger leftViewMode;
@property NSInteger autocapitalizationType, autocorrectionType, returnKeyType;
@property(weak) id delegate;
@end
@interface UIScrollView : UIView
@property(getter=isScrollEnabled) BOOL scrollEnabled;
- (void)scrollRectToVisible:(CGRect)rect animated:(BOOL)animated;
@property CGSize contentSize;
@property CGPoint contentOffset;
@property(readonly, getter=isDragging) BOOL dragging;
- (void)setContentOffset:(CGPoint)p animated:(BOOL)a;
@end
@interface UIViewController : NSObject
@property(strong) UIView *view;
@property(readonly) UIViewController *presentedViewController;
- (void)viewDidLoad;
- (void)viewDidAppear:(BOOL)animated;
- (void)viewDidLayoutSubviews;
@end
@class UISheetPresentationController;
@interface UIViewController (TrackMenuSheet)
@property NSInteger modalPresentationStyle;
@property(readonly) UISheetPresentationController *sheetPresentationController;
- (void)dismissViewControllerAnimated:(BOOL)animated completion:(void (^)(void))completion;
@end
@interface UISheetPresentationControllerDetent : NSObject
+ (instancetype)mediumDetent;
+ (instancetype)largeDetent;
@end
@interface UISheetPresentationController : NSObject
@property(copy) NSArray *detents;
@property BOOL prefersGrabberVisible;
@property CGFloat preferredCornerRadius;
@end
enum { UIModalPresentationPageSheet=1 };
typedef NSInteger UIAlertControllerStyle;
typedef NSInteger UIAlertActionStyle;
enum {UIAlertControllerStyleAlert=1,UIAlertActionStyleDefault=0,UIAlertActionStyleCancel=1};
@interface UIAlertAction : NSObject
+ (UIAlertAction *)actionWithTitle:(NSString *)title style:(UIAlertActionStyle)style handler:(void (^)(UIAlertAction *))handler;
@end
@interface UIAlertController : UIViewController
+ (UIAlertController *)alertControllerWithTitle:(NSString *)title message:(NSString *)message preferredStyle:(UIAlertControllerStyle)style;
- (void)addAction:(UIAlertAction *)action;
- (void)addTextFieldWithConfigurationHandler:(void (^)(UITextField *))handler;
@property(readonly) NSArray *textFields;
@end
@interface MPVolumeView : UIView
@property BOOL showsVolumeSlider;
- (void)setVolumeThumbImage:(UIImage *)image forState:(NSUInteger)state;
@end
@interface UIDocumentPickerViewController : UIViewController
- (instancetype)initWithDocumentTypes:(NSArray *)types inMode:(NSUInteger)mode;
@property(weak) id<UIDocumentPickerDelegate> delegate;
@end
@interface UIResponder : NSObject
@end
@interface UIScene : NSObject
@end
@interface UIWindowScene : UIScene
@end
@interface UISceneSession : NSObject
@end
@interface UISceneConnectionOptions : NSObject
@end
@interface UIWindow : UIView
- (id)initWithWindowScene:(UIWindowScene *)scene;
@property(strong) UIViewController *rootViewController;
- (void)makeKeyAndVisible;
@end
extern NSString *const AVAudioSessionInterruptionNotification,*const AVAudioSessionInterruptionTypeKey,*const AVAudioSessionInterruptionOptionKey,
    *const AVAudioSessionRouteChangeNotification,*const AVAudioSessionRouteChangeReasonKey,*const AVAudioSessionMediaServicesWereResetNotification;
enum { AVAudioSessionInterruptionTypeEnded=0, AVAudioSessionInterruptionTypeBegan=1,
       AVAudioSessionInterruptionOptionShouldResume=1, AVAudioSessionRouteChangeReasonOldDeviceUnavailable=2 };
typedef NSInteger AVPlayerTimeControlStatus;
enum { AVPlayerTimeControlStatusPaused=0, AVPlayerTimeControlStatusWaitingToPlayAtSpecifiedRate=1, AVPlayerTimeControlStatusPlaying=2 };
@interface AVAudioSession : NSObject
+ (AVAudioSession *)sharedInstance;
- (BOOL)setCategory:(NSString *)c error:(NSError **)error;
- (BOOL)setActive:(BOOL)b error:(NSError **)error;
@end
@interface AVPlayerItem : NSObject
+ (instancetype)playerItemWithURL:(NSURL *)url;
@property(readonly) NSInteger status;
@property(readonly) CMTime duration;
@end
@interface AVPlayer : NSObject
+ (instancetype)playerWithPlayerItem:(AVPlayerItem *)item;
+ (AVPlayer *)playerWithURL:(NSURL *)url;
@property(readonly) AVPlayerItem *currentItem;
@property(readonly) CMTime currentTime;
@property(readonly) AVPlayerTimeControlStatus timeControlStatus;
@property float volume, rate;
- (void)play;
- (void)pause;
- (void)seekToTime:(CMTime)t;
@end
extern NSString *NSHomeDirectory(void);
extern int UIApplicationMain(int, char **, NSString *, NSString *);
extern NSData *UIImageJPEGRepresentation(UIImage *,CGFloat);
extern void CCHmac(unsigned, const void *, NSUInteger, const void *, NSUInteger,
                   void *);
extern long time(long *);
extern unsigned arc4random_uniform(unsigned);
typedef const void *CFTypeRef;
typedef const void *CFDictionaryRef;
extern CFTypeRef const kSecClass, kSecClassGenericPassword, kSecAttrService,
    kSecAttrAccount, kSecValueData, kSecReturnData, kSecAttrAccessible,
    kSecAttrAccessibleWhenUnlockedThisDeviceOnly, kCFBooleanTrue, kCFBooleanFalse;
extern int SecItemCopyMatching(CFDictionaryRef, CFTypeRef *);
extern int SecItemDelete(CFDictionaryRef);
extern int SecItemUpdate(CFDictionaryRef, CFDictionaryRef);
extern int SecItemAdd(CFDictionaryRef, CFTypeRef *);
#endif
#ifndef WITH_APPLE_SDK
@interface NSNumber : NSObject
- (const char *)objCType;
+ (id)numberWithBool:(BOOL)v;
@property(readonly) unsigned long long unsignedLongLongValue;
@end
extern NSString *const NSFileType, *const NSFileTypeRegular, *const NSFileSize;
@interface NSNumber (Lunavo)
+ (NSNumber *)numberWithDouble:(double)v;
@end
@interface MPRemoteCommand : NSObject
- (void)addTarget:(id)t action:(SEL)a;
- (void)removeTarget:(id)t;
@end
@interface MPRemoteCommandCenter : NSObject
+ (MPRemoteCommandCenter *)sharedCommandCenter;
@property(readonly) MPRemoteCommand *playCommand, *pauseCommand,
    *nextTrackCommand, *previousTrackCommand;
@end
@interface UIImage (ArtworkSize)
@property(readonly) CGSize size;
@end
@interface MPMediaItemArtwork : NSObject
- (instancetype)initWithBoundsSize:(CGSize)size
                    requestHandler:(UIImage * (^)(CGSize))handler;
@end
@interface NSMutableDictionary : NSDictionary
- (void)setObject:(id)obj forKeyedSubscript:(id)key;
@end
extern NSString *const MPMediaItemPropertyArtwork;
@interface MPNowPlayingInfoCenter : NSObject
+ (MPNowPlayingInfoCenter *)defaultCenter;
@property(copy) NSDictionary *nowPlayingInfo;
@end
extern NSString *const MPMediaItemPropertyTitle,
    *const MPMediaItemPropertyArtist,
        *const MPMediaItemPropertyPlaybackDuration,
            *const MPNowPlayingInfoPropertyElapsedPlaybackTime,
                *const MPNowPlayingInfoPropertyPlaybackRate;
@interface NSObject (Copying)
- (id)copy;
- (id)mutableCopy;
@end
@interface NSNotification : NSObject
@property(readonly) id object;
@property(readonly) NSDictionary *userInfo;
@end
#endif
#ifndef WITH_APPLE_SDK
@interface MPRemoteCommandEvent : NSObject
@property(readonly) MPRemoteCommand *command;
@end
#endif

#ifndef WITH_APPLE_SDK
@interface UIViewController (Present)
- (void)presentViewController:(UIViewController *)vc
                     animated:(BOOL)animated
                   completion:(void (^)(void))completion;
@end
@interface NSURL (Local)
@property(readonly) NSString *lastPathComponent, *path;
@end
@interface NSFileManager (Import)
- (BOOL)copyItemAtPath:(NSString *)src
                toPath:(NSString *)dest
                 error:(NSError **)error;
@end
#endif

#ifndef WITH_APPLE_SDK
extern BOOL UIAccessibilityIsReduceMotionEnabled(void);
extern const unsigned UIAccessibilityAnnouncementNotification;
extern void UIAccessibilityPostNotification(unsigned notification,id argument);
@interface NSCache : NSObject
@property NSUInteger totalCostLimit, countLimit;
- (id)objectForKey:(id)key;
- (void)setObject:(id)object forKey:(id)key cost:(NSUInteger)cost;
@end
@interface NSMutableSet (Requests)
- (void)addObject:(id)object;
- (void)removeObject:(id)object;
@end
@interface UIView (Motion)
@property double alpha;
- (CGSize)sizeThatFits:(CGSize)size;
+ (void)animateWithDuration:(double)duration
                      delay:(double)delay
                    options:(NSUInteger)options
                 animations:(void (^)(void))animations
                 completion:(void (^)(BOOL))completion;
@end
@interface UIScrollView (Motion)
@property(weak) id delegate;
@property(readonly, getter=isDecelerating) BOOL decelerating;
@end
#endif

#ifndef WITH_APPLE_SDK
extern double CACurrentMediaTime(void);
typedef struct {
  NSUInteger location, length;
} NSRange;
extern NSString *const NSForegroundColorAttributeName;
extern NSString *const NSFontAttributeName;
extern NSString *const NSUnderlineStyleAttributeName;
@interface NSMutableAttributedString : NSObject
- (id)initWithString:(NSString *)s;
- (void)addAttribute:(NSString *)key value:(id)v range:(NSRange)range;
@end
@interface UILabel (Lyrics)
@property(copy) NSMutableAttributedString *attributedText;
@end
@interface UIButton (Accessibility)
@property(copy) NSString *accessibilityLabel;
@property NSUInteger accessibilityTraits;
@end
@interface UISlider (Accessibility)
@property(copy) NSString *accessibilityLabel;
@end
extern const NSUInteger UIAccessibilityTraitSelected;
@interface AVPlayer (Lyrics)
- (void)seekToTime:(CMTime)t
    toleranceBefore:(CMTime)before
     toleranceAfter:(CMTime)after;
@end
#endif

#ifndef WITH_APPLE_SDK
@interface NSData (LocalAudio)
+ (NSData *)dataWithContentsOfURL:(NSURL *)url;
@end
@interface NSMutableArray (QueueChanges)
- (void)insertObject:(id)o atIndex:(NSUInteger)i;
@end
#endif

#ifndef WITH_APPLE_SDK
@interface NSURLResponse (Offline)
@property(readonly) NSString *MIMEType;
@property(readonly) NSURL *URL;
@property(readonly) long long expectedContentLength;
@end
@interface NSURL (Offline)
@property(readonly) NSString *scheme;
@end
@interface NSURLSession (Offline)
- (NSURLSessionDataTask *)
    downloadTaskWithURL:(NSURL *)url
      completionHandler:(void (^)(NSURL *, NSURLResponse *, NSError *))handler;
@end
#endif

#ifndef WITH_APPLE_SDK
@protocol NSURLSessionDownloadDelegate
@end
@interface NSURLSessionTask (DownloadResponse)
@property(readonly) NSURLResponse *response;
- (void)resume;
@end
@interface NSURLSessionDownloadTask : NSURLSessionTask
@end
@interface NSURLSession (ManagedDownload)
- (NSURLSessionDownloadTask *)downloadTaskWithRequest:(NSURLRequest *)request;
@end
@interface NSFileManager (SavedSongs)
- (BOOL)createDirectoryAtPath:(NSString *)path withIntermediateDirectories:(BOOL)intermediates attributes:(NSDictionary *)attributes error:(NSError **)error;
- (BOOL)removeItemAtPath:(NSString *)path error:(NSError **)error;
@end
@interface NSData (SavedSongs)
- (BOOL)writeToFile:(NSString *)path options:(NSUInteger)options error:(NSError **)error;
@end
@interface UIApplication (Foreground)
@property(readonly) NSInteger applicationState;
@end
#endif

#ifndef WITH_APPLE_SDK
@interface NSFileHandle : NSObject
+ (NSFileHandle *)fileHandleForReadingAtPath:(NSString *)path;
- (NSData *)readDataOfLength:(NSUInteger)length;
- (void)closeFile;
@end
#endif

#ifndef WITH_APPLE_SDK
@interface NSError : NSObject
@property(readonly) NSInteger code;
@end
#endif

#ifndef WITH_APPLE_SDK
@interface UIImageSymbolConfiguration : NSObject
+ (UIImageSymbolConfiguration *)configurationWithPointSize:(CGFloat)size weight:(NSInteger)weight;
@end
@interface UIImage (SymbolSize)
+ (UIImage *)systemImageNamed:(NSString *)name withConfiguration:(UIImageSymbolConfiguration *)configuration;
@end
#endif

#ifndef WITH_APPLE_SDK
typedef struct CGColor *CGColorRef;
typedef struct { CGFloat a,b,c,d,tx,ty; } CGAffineTransform;
@interface UIColor (PlaybackTint)
@property(readonly) CGColorRef CGColor;
@end
@interface UIView (PlaybackTransform)
@property CGAffineTransform transform;
@end
@interface UISlider (CustomSeek)
@property(strong) UIColor *minimumTrackTintColor,*maximumTrackTintColor,*thumbTintColor;
- (void)setThumbImage:(UIImage *)image forState:(NSUInteger)state;
- (CGRect)trackRectForBounds:(CGRect)bounds;
- (CGRect)thumbRectForBounds:(CGRect)bounds trackRect:(CGRect)trackRect value:(float)value;
@end
@interface UIImage (TintedSymbol)
- (UIImage *)imageWithTintColor:(UIColor *)color renderingMode:(NSInteger)mode;
@end
@interface UIBezierPath (StrokeStyles)
@property NSInteger lineCapStyle,lineJoinStyle;
@end
@interface UIImage (ReducedCover)
+ (UIImage *)imageWithCGImage:(CGImageRef)image;
@end
extern CGImageRef CGBitmapContextCreateImage(CGContextRef context);
extern void CGImageRelease(CGImageRef image);
@interface CALayer (PlaybackLayers)
- (void)addSublayer:(CALayer *)layer;
- (void)addAnimation:(id)animation forKey:(NSString *)key;
@end
@interface CAGradientLayer : CALayer
@property(copy) NSArray *colors,*locations;
@property CGPoint startPoint,endPoint;
@property(copy) NSString *type;
@end
@interface CATransition : NSObject
+ (CATransition *)animation;
@property(copy) NSString *type,*subtype;
@property double duration;
@end
@interface CABasicAnimation : NSObject
+ (CABasicAnimation *)animationWithKeyPath:(NSString *)keyPath;
@property(strong) id fromValue,toValue;
@property double duration;
@end
#endif

#ifndef WITH_APPLE_SDK
@interface NSBundle : NSObject
+ (NSBundle *)mainBundle;
- (id)objectForInfoDictionaryKey:(NSString *)key;
- (NSString *)pathForResource:(NSString *)name ofType:(NSString *)type;
@end
@interface NSData (ThemeFile)
+ (NSData *)dataWithContentsOfFile:(NSString *)path;
@end
@interface JSValue : NSObject
- (JSValue *)invokeMethod:(NSString *)name withArguments:(NSArray *)arguments;
- (NSArray *)toArray;
- (unsigned)toUInt32;
@end
@interface JSContext : NSObject
- (JSValue *)evaluateScript:(NSString *)script;
- (JSValue *)objectForKeyedSubscript:(NSString *)key;
@end
@interface NSNumber (Theme)
+ (NSNumber *)numberWithUnsignedInt:(unsigned)value;
+ (NSNumber *)numberWithInteger:(NSInteger)value;
@property(readonly) NSInteger integerValue;
@end
@interface UITraitCollection : NSObject
@property(readonly) NSString *preferredContentSizeCategory;
@property(readonly) NSInteger userInterfaceStyle;
@property(readonly) double displayScale;
@end
@interface UIViewController (Theme)
@property NSInteger overrideUserInterfaceStyle;
@property(readonly) UITraitCollection *traitCollection;
- (void)traitCollectionDidChange:(UITraitCollection *)previousTraitCollection;
- (void)setNeedsStatusBarAppearanceUpdate;
@end
@interface UIResponder (Focus)
- (BOOL)isFirstResponder;
- (BOOL)becomeFirstResponder;
@end
typedef NSInteger UIStatusBarStyle;
@interface UIView (Snapshot)
@property BOOL accessibilityElementsHidden;
- (UIView *)snapshotViewAfterScreenUpdates:(BOOL)after;
- (CGRect)convertRect:(CGRect)rect toView:(UIView *)view;
- (void)bringSubviewToFront:(UIView *)view;
- (void)insertSubview:(UIView *)view aboveSubview:(UIView *)sibling;
- (BOOL)isFirstResponder;
- (BOOL)becomeFirstResponder;
@end
@interface CAShapeLayer (ThemeMask)
@property(copy) NSString *fillRule;
@end
@interface CATransaction : NSObject
+ (void)begin;
+ (void)commit;
+ (void)setDisableActions:(BOOL)flag;
@end
extern void *CGBitmapContextGetData(CGContextRef);
#endif

#ifndef WITH_APPLE_SDK
/* ImageIO C API, available on iOS 15+ and used only for bounded cover decoding. */
typedef const void *CFDataRef;
typedef const void *CFStringRef;
typedef struct CGImageSource *CGImageSourceRef;
extern CGImageSourceRef CGImageSourceCreateWithData(CFDataRef,CFDictionaryRef);
extern CFDictionaryRef CGImageSourceCopyPropertiesAtIndex(CGImageSourceRef,NSUInteger,CFDictionaryRef);
extern CGImageRef CGImageSourceCreateThumbnailAtIndex(CGImageSourceRef,NSUInteger,CFDictionaryRef);
extern CFStringRef const kCGImagePropertyPixelWidth,kCGImagePropertyPixelHeight,
  kCGImageSourceCreateThumbnailFromImageAlways,kCGImageSourceCreateThumbnailWithTransform,
  kCGImageSourceShouldCacheImmediately,kCGImageSourceThumbnailMaxPixelSize;
#endif

#ifndef WITH_APPLE_SDK
@protocol UIGestureRecognizerDelegate
@end
@interface UIGestureRecognizer : NSObject
- (instancetype)initWithTarget:(id)target action:(SEL)action;
@property(readonly,weak) UIView *view;
@property(readonly) NSInteger state;
@property(weak) id<UIGestureRecognizerDelegate> delegate;
@property BOOL cancelsTouchesInView,delaysTouchesEnded;
- (void)requireGestureRecognizerToFail:(UIGestureRecognizer *)other;
@end
enum { UIGestureRecognizerStatePossible=0,UIGestureRecognizerStateBegan=1,UIGestureRecognizerStateChanged=2,UIGestureRecognizerStateEnded=3,UIGestureRecognizerStateCancelled=4,UIGestureRecognizerStateFailed=5 };
@interface UITapGestureRecognizer : UIGestureRecognizer
@property NSUInteger numberOfTapsRequired,numberOfTouchesRequired;
@end
@interface UILongPressGestureRecognizer : UIGestureRecognizer
@property double minimumPressDuration;
@end
extern const NSUInteger UIAccessibilityTraitButton;
@interface UIPanGestureRecognizer : UIGestureRecognizer
@property NSUInteger maximumNumberOfTouches;
- (CGPoint)translationInView:(UIView *)view;
- (CGPoint)velocityInView:(UIView *)view;
@end
@interface UIAccessibilityCustomAction : NSObject
- (instancetype)initWithName:(NSString *)name target:(id)target selector:(SEL)selector;
@end
@interface UIView (LunavoSwipes)
- (void)addGestureRecognizer:(UIGestureRecognizer *)recognizer;
@property(copy) NSArray *accessibilityCustomActions;
@end
#endif
#ifndef WITH_APPLE_SDK
@interface NSDate : NSObject
+ (NSDate *)date;
@property(readonly) double timeIntervalSince1970;
@end
enum { NSISO8601DateFormatWithInternetDateTime=1907,NSISO8601DateFormatWithFractionalSeconds=2048 };
@interface NSISO8601DateFormatter : NSObject
@property NSUInteger formatOptions;
- (NSString *)stringFromDate:(NSDate *)date;
@end
@interface NSUUID : NSObject
+ (NSUUID *)UUID;
@property(readonly) NSString *UUIDString;
@end
@interface AVPlayer (ListeningSeek)
- (void)seekToTime:(CMTime)t toleranceBefore:(CMTime)before toleranceAfter:(CMTime)after completionHandler:(void (^)(BOOL))completion;
@end
@interface NSMutableArray (ListeningQueue)
- (void)removeObjectAtIndex:(NSUInteger)index;
@end
#endif
