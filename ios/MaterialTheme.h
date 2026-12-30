#pragma once
/* Material Color Utilities 2021; see material/README.md. */
#include "CoverRoles.h"
static int materialRoles[MaterialRoleCount]={0xd8b9ff,0x450086,0xae71ff,0x170033,0xd8b9ff,0x401b6e,0x5a3689,0xcda8ff,0xffaedb,0x610048,0xf151bc,0x240018,0x16111b,0xe9dfee,0x16111b,0x16111b,0x3d3742,0x110c16,0x1e1a24,0x221e28,0x2d2833,0x38333e,0xe9dfee,0x4c4355,0xcec2d7,0x978da1,0x4c4355,0xe9dfee,0x342e39,0x7e26e0,0xd8b9ff,0x000000,0x000000,0xffb4ab,0x690005,0x93000a,0xffdad6,0xeddcff,0xd8b9ff,0x290055,0x6300bb,0xeddcff,0xd8b9ff,0x290055,0x573486,0xffd8ea,0xffaedb,0x3c002b,0x880066,0x9849fb,0x8a66bb,0xd538a4,0x7b7481,0x7d7386};
static BOOL materialDark=1;
static int materialRevision;
static JSValue *materialEngine(void){
  static JSContext *context;static JSValue *value;static BOOL tried;
  if(!tried){tried=1;
    NSString *path=[[NSBundle mainBundle] pathForResource:@"LunavoMaterial" ofType:@"js"];
    NSData *data=path.length?[NSData dataWithContentsOfFile:path]:nil;
    NSString *code=data?[[NSString alloc] initWithData:data encoding:4]:nil;
    if(code.length){context=[JSContext new];[context evaluateScript:code];value=context[@"LunavoMaterial"];}
  }return value;
}
static void materialPalette(int seed,NSInteger variant,BOOL dark){
  static int oldSeed=-1;static NSInteger oldVariant=-1;static BOOL oldDark;
  if(seed==oldSeed&&variant==oldVariant&&dark==oldDark)return;
  @try{
    NSArray *a=[[materialEngine() invokeMethod:@"palette" withArguments:@[@((unsigned)seed),@(variant),@(dark)]] toArray];
    if(a.count!=MaterialRoleCount)return;
    for(NSInteger j=0;j<MaterialRoleCount;j++)if(![a[j] isKindOfClass:[NSNumber class]]||[a[j] integerValue]<0||[a[j] integerValue]>0xffffff)return;
    for(NSInteger j=0;j<MaterialRoleCount;j++)materialRoles[j]=(int)[a[j] integerValue];
    oldSeed=seed;oldVariant=variant;oldDark=dark;materialDark=dark;materialRevision++;
  }@catch(id exception){}
}
static CGContextRef rgbBitmap(NSUInteger w,NSUInteger h){
  if(!w||!h||w>4096||h>4096)return 0;
  CGColorSpaceRef space=CGColorSpaceCreateDeviceRGB();if(!space)return 0;
  CGContextRef ctx=CGBitmapContextCreate(0,w,h,8,w*4,space,kCGBitmapByteOrder32Big|kCGImageAlphaPremultipliedLast);CGColorSpaceRelease(space);return ctx;
}
static CGContextRef reducedBitmap(UIImage *img,int side){
  CGImageRef image=img.CGImage;if(!image)return 0;
  NSUInteger w=CGImageGetWidth(image),h=CGImageGetHeight(image);
  if(!w||!h)return 0;
  // Decode the bounded original once; Android's box mean uses floor partitions.
  if(w>2048||h>2048){double f=2048./(w>h?w:h);w=(NSUInteger)(w*f);h=(NSUInteger)(h*f);if(!w)w=1;if(!h)h=1;}
  CGContextRef src=rgbBitmap(w,h);if(!src)return 0;
  CGContextDrawImage(src,((CGRect){{0,0},{w,h}}),image);
  if(side>=w||side>=h)return src;
  CGContextRef dst=rgbBitmap(side,side);if(!dst){CGContextRelease(src);return 0;}
  unsigned char *pixels=CGBitmapContextGetData(src),*out=CGBitmapContextGetData(dst);
  if(!pixels||!out){CGContextRelease(src);CGContextRelease(dst);return 0;}
  for(int y=0;y<side;y++)for(int x=0;x<side;x++){
    NSUInteger l=x*w/side,r=(x+1)*w/side,t=y*h/side,b=(y+1)*h/side;unsigned sums[3]={0};
    for(NSUInteger v=t;v<b;v++)for(NSUInteger u=l;u<r;u++){
      unsigned char *p=pixels+4*(v*w+u);unsigned a=p[3];
      if(a)for(int c=0;c<3;c++){unsigned value=p[c]*255/a;sums[c]+=value>255?255:value;}
    }
    NSUInteger n=(r-l)*(b-t);unsigned char *q=out+4*(y*side+x);
    for(int c=0;c<3;c++)q[c]=(unsigned char)(sums[c]/n);q[3]=255;
  }
  CGContextRelease(src);return dst;
}
extern NSUInteger CGBitmapContextGetWidth(CGContextRef),CGBitmapContextGetHeight(CGContextRef);
static int materialSeed(UIImage *image){
  CGContextRef ctx=reducedBitmap(image,64);if(!ctx)return 0;
  NSUInteger w=CGBitmapContextGetWidth(ctx),h=CGBitmapContextGetHeight(ctx),n=w*h;
  unsigned char *p=CGBitmapContextGetData(ctx);NSMutableArray *colors=[NSMutableArray new];
  if(p&&n<=4194304){NSUInteger step=n>4096?(n+4095)/4096:1;
    for(NSUInteger j=0;j<n;j+=step){unsigned char *q=p+j*4;unsigned a=q[3],r=a?q[0]*255/a:0,g=a?q[1]*255/a:0,b=a?q[2]*255/a:0;
      [colors addObject:@(((r>255?255:r)<<16)|((g>255?255:g)<<8)|(b>255?255:b))];}
  }
  CGContextRelease(ctx);if(!colors.count)return 0;
  @try{return (int)([[materialEngine() invokeMethod:@"seed" withArguments:@[colors]] toUInt32]&0xffffff);}@catch(id exception){return 0;}
}
