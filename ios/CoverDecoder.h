#pragma once
#include "CoverQuality.h"
/* Decode one still image with ImageIO's thumbnail path, avoiding a full-size
 * UIKit bitmap and preserving orientation and decoding only enough pixels for aspect-fill. */
static CGImageRef boundedCoverDecodeTo(NSData *data,unsigned targetShort){
  if(!data.length||data.length>CoverMaxBytes)return 0;
  CGImageSourceRef source=CGImageSourceCreateWithData((__bridge CFDataRef)data,0);if(!source)return 0;
  NSDictionary *properties=(__bridge_transfer NSDictionary *)CGImageSourceCopyPropertiesAtIndex(source,0,0);
  id w=properties[(__bridge id)kCGImagePropertyPixelWidth],h=properties[(__bridge id)kCGImagePropertyPixelHeight];
  if(![w isKindOfClass:[NSNumber class]]||![h isKindOfClass:[NSNumber class]]||
      !coverSourceOK(data.length,[w unsignedLongLongValue],[h unsignedLongLongValue])){CFRelease(source);return 0;}
  unsigned limit=coverDecodeLimit([w unsignedLongLongValue],[h unsignedLongLongValue],targetShort);
  if(!limit){CFRelease(source);return 0;}
  NSDictionary *options=@{(__bridge id)kCGImageSourceCreateThumbnailFromImageAlways:@((BOOL)1),
    (__bridge id)kCGImageSourceCreateThumbnailWithTransform:@((BOOL)1),
    (__bridge id)kCGImageSourceShouldCacheImmediately:@((BOOL)1),
    (__bridge id)kCGImageSourceThumbnailMaxPixelSize:@((unsigned)limit)};
  CGImageRef image=CGImageSourceCreateThumbnailAtIndex(source,0,(__bridge CFDictionaryRef)options);CFRelease(source);
  if(image&&!coverDecodedOK(CGImageGetWidth(image),CGImageGetHeight(image))){CGImageRelease(image);return 0;}
  return image;
}
static inline CGImageRef boundedCoverDecode(NSData *data){return boundedCoverDecodeTo(data,CoverStandardPixels);}
