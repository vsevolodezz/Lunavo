#pragma once
#import "BackdropMath.h"
static UIColor *visualColor(int color,double alpha){
  return [UIColor colorWithRed:((color>>16)&255)/255. green:((color>>8)&255)/255.
      blue:(color&255)/255. alpha:alpha];
}
static UIImage *imageFromBitmap(CGContextRef ctx){
  if(!ctx)return nil;CGImageRef reduced=CGBitmapContextCreateImage(ctx);CGContextRelease(ctx);
  UIImage *out=reduced?[UIImage imageWithCGImage:reduced]:nil;if(reduced)CGImageRelease(reduced);return out;
}
static CGContextRef backdropTexture(UIImage *image,double blur,NSInteger mode){
  if(mode==2){
    const int palette[]={materialRoles[PrimaryKey],materialRoles[SecondaryContainer],materialRoles[TertiaryContainer],materialRoles[TertiaryKey],materialRoles[PrimaryContainer],materialRoles[PrimaryKey],materialRoles[SecondaryKey],materialRoles[TertiaryContainer],materialRoles[TertiaryKey],materialRoles[PrimaryContainer],materialRoles[PrimaryKey],materialRoles[SecondaryContainer]};
    CGContextRef ctx=rgbBitmap(4,3);if(!ctx)return 0;unsigned char *p=CGBitmapContextGetData(ctx);
    if(!p){CGContextRelease(ctx);return 0;}
    for(int i=0;i<12;i++){p[4*i]=palette[i]>>16;p[4*i+1]=palette[i]>>8;p[4*i+2]=palette[i];p[4*i+3]=255;}
    return ctx;
  }
  if(!image)return 0;
  return reducedBitmap(image,backdropSampleSide(blur,(int)mode));
}
@interface LunavoBackdrop : UIView {
  UIView *motionView,*veil;
  UIImageView *coverView;
  UIImage *lastSource;
  NSInteger lastMode,lastRevision;
  BOOL lastEditorial;int lastTintSeed;
  double lastBlur,lastRenderedAt,lastRenderedPhase,lastRenderedFlow,lastWidth,lastHeight;
  CGContextRef texture;
}
- (void)configure:(UIImage *)image mode:(NSInteger)mode blur:(double)blur full:(BOOL)full editorial:(BOOL)editorial tint:(int)tint phase:(double)phase flow:(double)flow;
- (void)drift:(double)phase amount:(double)amount blur:(double)blur;
- (UIView *)frozenView;
@end
@implementation LunavoBackdrop
- (void)configure:(UIImage *)image mode:(NSInteger)mode blur:(double)blur full:(BOOL)full editorial:(BOOL)editorial tint:(int)tint phase:(double)phase flow:(double)flow {
  if(!motionView){
    self.userInteractionEnabled=0;self.clipsToBounds=1;
    motionView=[UIView new];motionView.userInteractionEnabled=0;[self addSubview:motionView];
    coverView=[UIImageView new];coverView.clipsToBounds=1;[motionView addSubview:coverView];
    veil=[UIView new];veil.userInteractionEnabled=0;[self addSubview:veil];
  }
  motionView.transform=(CGAffineTransform){1,0,0,1,0,0};motionView.frame=self.bounds;
  coverView.frame=veil.frame=self.bounds;coverView.contentMode=0;
  if(lastSource!=image||lastMode!=mode||lastBlur!=blur||lastRevision!=materialRevision){
    if(texture)CGContextRelease(texture);texture=backdropTexture(image,blur,mode);
    lastSource=image;lastMode=mode;lastBlur=blur;lastRevision=materialRevision;lastRenderedAt=0;
    if(!texture)coverView.image=nil;
  }
  if(lastEditorial!=editorial||lastTintSeed!=tint){lastEditorial=editorial;lastTintSeed=tint;lastRenderedAt=0;}
  self.alpha=full?1:materialDark?.30:.35;
  veil.backgroundColor=visualColor(materialRoles[Surface],full&&!editorial?(materialDark?.62:.55):0);
  // Build the first target frame at the current phase and configured flow,
  // never at a different zero-flow texture before playback paints again.
  if(lastRenderedAt==0)[self drift:phase amount:flow blur:mode==2?1:blur];
}
- (void)drift:(double)phase amount:(double)amount blur:(double)blur {
  if(!texture)return;
  double w=self.bounds.size.width,h=self.bounds.size.height;if(w<1||h<1)return;
  if(w!=lastWidth||h!=lastHeight){lastWidth=w;lastHeight=h;lastRenderedAt=0;}
  if(blur<=.2)amount=0;
  double now=CACurrentMediaTime();BOOL flowing=amount>0;
  if(lastRenderedAt&&lastRenderedFlow==amount&&(!flowing||phase==lastRenderedPhase||now-lastRenderedAt<1./18))return;
  int sw=(int)CGBitmapContextGetWidth(texture),sh=(int)CGBitmapContextGetHeight(texture);
  const unsigned char *src=CGBitmapContextGetData(texture);if(!src||!sw||!sh)return;
  // The Android shader is translated pixel-for-pixel; low-res while moving,
  // and a higher-res still texture. Linear interpolation is left to UIKit.
  int limit=flowing?144:blur<.25?800:320;double largest=w>h?w:h;
  int ow=(int)(w/largest*limit+.5),oh=(int)(h/largest*limit+.5);if(ow<1||oh<1)return;
  CGContextRef dst=rgbBitmap(ow,oh);if(!dst)return;
  unsigned char *pixels=CGBitmapContextGetData(dst);if(!pixels){CGContextRelease(dst);return;}
  double time=phase;
  for(int y=0;y<oh;y++)for(int x=0;x<ow;x++){
    unsigned char *pixel=pixels+4*(y*ow+x);
    backdropPixel(src,sw,sh,(int)lastMode,lastBlur,amount,time,w/h,(x+.5)/ow,(y+.5)/oh,(x+.5)*w/ow,(y+.5)*h/oh,pixel);
    if(lastEditorial)editorialBackdropPixel(pixel,materialRoles[Surface],lastTintSeed,materialDark,(y+.5)/oh);
  }
  coverView.image=imageFromBitmap(dst);lastRenderedAt=now;lastRenderedPhase=time;lastRenderedFlow=amount;
}
- (UIView *)frozenView {
  UIView *frozen=[UIView new];frozen.frame=self.frame;frozen.alpha=self.alpha;frozen.userInteractionEnabled=0;
  frozen.accessibilityElementsHidden=1;frozen.clipsToBounds=1;
  UIImageView *picture=[UIImageView new];picture.frame=frozen.bounds;picture.image=coverView.image;picture.contentMode=coverView.contentMode;
  [frozen addSubview:picture];UIView *tint=[UIView new];tint.frame=frozen.bounds;tint.backgroundColor=veil.backgroundColor;[frozen addSubview:tint];return frozen;
}
- (void)dealloc {if(texture)CGContextRelease(texture);}

@end
@interface LunavoCoverFrame : UIView
@property double phase;
@property BOOL moving;
@property int accent;
@end
@implementation LunavoCoverFrame
- (void)drawRect:(CGRect)dirty{
  double side=self.bounds.size.width-6;
  if(side<20)return;
  double radius=lunavoArtworkRadius(side);
  UIBezierPath *border=[UIBezierPath bezierPath];border.lineWidth=1;border.lineJoinStyle=1;
  for(int i=0;i<=320;i++){
    double x,y;coverPerimeterPoint(side,radius,i/320.,&x,&y);
    if(!i)[border moveToPoint:(CGPoint){x+3,y+3}];else [border addLineToPoint:(CGPoint){x+3,y+3}];
  }
  [border closePath];[visualColor(self.accent,.26) setStroke];[border stroke];
  if(!self.moving)return;
  UIBezierPath *arc=[UIBezierPath bezierPath];arc.lineCapStyle=arc.lineJoinStyle=1;
  for(int i=0;i<=48;i++){
    double x,y;coverPerimeterPoint(side,radius,self.phase+i/320.,&x,&y);
    if(!i)[arc moveToPoint:(CGPoint){x+3,y+3}];else [arc addLineToPoint:(CGPoint){x+3,y+3}];
  }
  arc.lineWidth=3.5;[visualColor(self.accent,.15) setStroke];[arc stroke];
  arc.lineWidth=1.75;[visualColor(self.accent,.98) setStroke];[arc stroke];
}
@end
