#ifdef TEST_STUB
#import "Platform.h"
typedef void *CFMutableDataRef;
typedef unsigned CGBitmapInfo;
typedef struct CGImageDestination *CGImageDestinationRef;
extern void CFRelease(CFTypeRef);
extern CGImageDestinationRef CGImageDestinationCreateWithData(CFMutableDataRef,CFStringRef,NSUInteger,CFDictionaryRef);
extern void CGImageDestinationAddImage(CGImageDestinationRef,CGImageRef,CFDictionaryRef);
extern BOOL CGImageDestinationFinalize(CGImageDestinationRef);
extern void CGContextSetRGBFillColor(CGContextRef,double,double,double,double);
extern void CGContextFillRect(CGContextRef,CGRect);
@interface NSMutableData (Fixture)
+ (NSMutableData *)data;
@end
#else
#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ImageIO/ImageIO.h>
#endif
#import "CoverDecoder.h"
#import "CoverArtworkURL.h"
static NSData *fixture(NSUInteger width,NSUInteger height){
  CGColorSpaceRef space=CGColorSpaceCreateDeviceRGB();
  CGContextRef ctx=CGBitmapContextCreate(0,width,height,8,width*4,space,(CGBitmapInfo)kCGImageAlphaPremultipliedLast);CGColorSpaceRelease(space);
  if(!ctx)return nil;
  CGContextSetRGBFillColor(ctx,.2,.6,.8,1);CGContextFillRect(ctx,((CGRect){{0,0},{width,height}}));
  CGImageRef image=CGBitmapContextCreateImage(ctx);CGContextRelease(ctx);if(!image)return nil;
  NSMutableData *data=[NSMutableData data];CGImageDestinationRef dest=CGImageDestinationCreateWithData((__bridge CFMutableDataRef)data,(__bridge CFStringRef)@"public.png",1,0);
  if(!dest){CGImageRelease(image);return nil;}
  CGImageDestinationAddImage(dest,image,0);BOOL ok=CGImageDestinationFinalize(dest);CFRelease(dest);CGImageRelease(image);return ok?data:nil;
}
int main(void){@autoreleasepool {
  NSData *large=fixture(1400,1400);CGImageRef a=boundedCoverDecode(large);
  if(!a||CGImageGetWidth(a)!=1000||CGImageGetHeight(a)!=1000)return 1;
  CGImageRelease(a);
  NSData *small=fixture(400,400);CGImageRef b=boundedCoverDecode(small);
  if(!b||CGImageGetWidth(b)!=400||CGImageGetHeight(b)!=400)return 2;
  CGImageRelease(b);
  const unsigned char invalid[]={1,2,3,4};if(boundedCoverDecode([NSData dataWithBytes:invalid length:sizeof invalid]))return 3;
  CGImageRef largeCard=boundedCoverDecodeTo(large,1280);
  if(!largeCard||CGImageGetWidth(largeCard)!=1280||CGImageGetHeight(largeCard)!=1280)return 4;
  CGImageRelease(largeCard);
  NSData *rect=fixture(2400,1600);CGImageRef crop=boundedCoverDecodeTo(rect,1280);
  if(!crop||CGImageGetWidth(crop)!=1920||CGImageGetHeight(crop)!=1280)return 5;
  CGImageRelease(crop);
  NSString *expected=@"https://avatars.yandex.net/get-music-content/fixture/orig";
  if(![coverVariantURL(@"avatars.yandex.net/get-music-content/fixture/%%",@"orig") isEqualToString:expected]||
     ![coverVariantURL(@"https://avatars.yandex.net/get-music-content/fixture/100x100",@"orig") isEqualToString:expected]||
     ![coverVariantURL(@"http://avatars.yandex.net/get-music-content/fixture/400x400",@"orig") isEqualToString:expected])return 6;
  NSString *fixed=@"https://example.test/get-music-content/fixture/100x100";
  if(![coverVariantURL(fixed,@"orig") isEqualToString:fixed]||coverProviderURL([NSURL URLWithString:fixed]))return 7;
  // A low-resolution source is not upscaled into a fake HD decoded bitmap;
  // UIImageView's explicit scale-aspect-fill handles the on-screen filling instead.
  NSData *low=fixture(100,100);CGImageRef placeholder=boundedCoverDecodeTo(low,1280);
  if(!placeholder||CGImageGetWidth(placeholder)!=100||CGImageGetHeight(placeholder)!=100)return 8;
  CGImageRelease(placeholder);
  NSString *ru=@"https://avatars.yandex.ru/get-music-content/fixture/200x200";
  NSString *net=@"https://avatars.mds.yandex.net/get-music-content/fixture/200x200";
  if(![coverVariantURL(ru,@"1000x1000") isEqualToString:@"https://avatars.yandex.ru/get-music-content/fixture/1000x1000"]||
     ![coverVariantURL(net,@"orig") isEqualToString:@"https://avatars.mds.yandex.net/get-music-content/fixture/orig"])return 9;
  NSString *raw=@"avatars.yandex.net/get-music-content/fixture/%%";
  if(![coverMetadataSource(@{@"cover":@{@"itemsUri":@[raw]}}) isEqualToString:raw]||
     ![coverMetadataSource(@{@"albums":@[@{@"ogImage":raw}]}) isEqualToString:raw]||
     ![coverMetadataSource(@{@"ogImage":raw}) isEqualToString:raw]||
     ![coverMetadataSource(@{@"coverUri":raw,@"albums":@[@{@"coverUri":ru}]}) isEqualToString:raw])return 10;
  return 0;
}}
