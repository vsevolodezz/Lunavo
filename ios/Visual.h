#pragma once
extern double sin(double),cos(double),pow(double,double);
static double playbackFraction(double elapsed, double duration) {
  if (!(duration>0) || !(elapsed>=0)) return 0;
  double ratio=elapsed/duration;
  return ratio>1 ? 1 : ratio;
}
static double navPillWidth(double width) { return (width-2*16-2*44-3*4)/2; }

static double queueFeedbackInset(double bodyHeight) { return bodyHeight>=104 ? 60 : 0; }

enum { TrackRowHeight=66, TrackRowStride=72 };
typedef struct { double frequencyW,sliderX,sliderW,gainX,gainW; } EQRowLayout;
static inline EQRowLayout eqRowLayout(double w) {
  return (EQRowLayout){56,62,w-136,w-66,66};
}
static inline int queueRowIsCurrent(unsigned long row,long current,int sameID){
  return sameID&&current>=0&&row==(unsigned long)current;
}
/* 1: ready alternate, 2: actually playing. A planned replacement is not a badge. */
static inline int replacementBadge(int replaced,int ready,int playing){
  return replaced&&ready?(playing?2:1):0;
}

typedef struct { double height,satelliteW,satelliteH,radius,core; } WaveLayout;
static WaveLayout waveLayout(double w){
  WaveLayout g={w<340?w:340,w<340?86:104,w<340?64:72,0,0};
  double dx=(w-g.satelliteW)/2-8,dy=(g.height-g.satelliteH)/2-8;
  g.radius=(dx<dy?dx:dy)/.70710678118;
  double core=2*(g.radius-g.satelliteW*.67-8);
  g.core=core<w*.64?core:w*.64;
  if(g.core<72)g.core=72;
  return g;
}
typedef struct { double cover,coverY,titleY,actionsY,volumeY; } NowLayout;
static NowLayout nowLayout(double w,double h){
  // 54pt titles, 46pt action row, 44pt volume, 20pt gaps.
  double room=h-164,side=w-20;
  if(side>room)side=room;
  if(side<40)side=40;
  double y=(h-side-164)/2;if(y<0)y=0;
  return (NowLayout){side,y+3,y+side+9,y+side+67,y+side+117};
}
static double clampScrollOffset(double y,double content,double viewport){
  double limit=content-viewport;
  if(!(y>0)||!(limit>0))return 0;
  return y<limit?y:limit;
}
/* One-shot return position: screen and search context must still match. */
typedef struct { long page,context; unsigned long cursor; double offset; int valid; } PlayerReturnScroll;
static inline int returnScrollMatches(PlayerReturnScroll saved,long page,long context){
  return saved.valid&&saved.page==page&&saved.context==context;
}
static inline unsigned long clampListCursor(unsigned long cursor,unsigned long count){
  unsigned long last=count?((count-1)/60)*60:0;
  return cursor>last?last:(cursor/60)*60;
}

/* Native cover-derived schemes keep the accent readable on dark surfaces. */
static inline double visualClamp(double n,double lo,double hi){return n<lo?lo:n>hi?hi:n;}
/* CMTime must be valid and numeric, including in restored players with no live item. */
static inline double safeMediaSeconds(long long value,int scale,unsigned flags){
  return value>=0&&scale>0&&(flags&1)&&!(flags&28)?(double)value/scale:0;
}
static inline double scrubTime(double current,double duration,double fraction,int tracking){
  return tracking&&duration>0?duration*visualClamp(fraction,0,1):current;
}

/* Lunavo's native desktop/phone signature geometry. */
enum { LunavoDockHeight=72,LunavoDockRadius=36,LunavoMiniCoverRadius=14,
       LunavoCardRadius=24,LunavoPanelRadius=26,LunavoRowRadius=18 };
static inline double lunavoArtworkRadius(double side){return visualClamp(side*.20,8,90);}
static inline double lunavoControlRadius(double height){return height*.46;}
static inline int miniStepAvailable(int step,long index,unsigned long count,int wave){
  if(index<0||!count||(unsigned long)index>=count)return 0;
  return step<0?index>0:step>0?((unsigned long)index+1<count||wave):0;
}

static inline int backdropSampleSide(double blur,int mode){
  blur=visualClamp(blur,0,1);
  double remaining=1-blur;
  int least=mode==1?14:mode==3?12:6;
  if(mode==3)return (int)(12+788*remaining*remaining*remaining+.5);
  return (int)(least*pow(800.0/least,pow(remaining,1.5))+.5);
}
/* Clockwise point on the perimeter of a stationary rounded square. */
static inline void coverPerimeterPoint(double side,double radius,double phase,double *x,double *y){
  const double pi=3.141592653589793;
  radius=visualClamp(radius,1,side*.5);phase-=((long)phase);if(phase<0)phase+=1;
  double straight=side-2*radius,arc=pi*radius*.5,t=phase*4*(straight+arc);
  for(int edge=0;edge<4;edge++){
    if(t<=straight){
      if(edge==0){*x=radius+t;*y=0;}else if(edge==1){*x=side;*y=radius+t;}
      else if(edge==2){*x=side-radius-t;*y=side;}else{*x=0;*y=side-radius-t;}
      return;
    }
    t-=straight;
    if(t<=arc||edge==3){
      double a=-pi*.5+edge*pi*.5+t/radius;
      double cx=edge<2?side-radius:radius,cy=(edge==0||edge==3)?radius:side-radius;
      *x=cx+radius*cos(a);*y=cy+radius*sin(a);return;
    }
    t-=arc;
  }
}

/* Lyrics empty card is centered in its own viewport, above the transport. */
typedef struct { double x,y,w,h; } LyricsCardLayout;
static inline LyricsCardLayout lyricsCardLayout(double width,double height,int actions){
  double w=visualClamp(width-24,148,214),h=actions==2?256:actions?206:158;
  return (LyricsCardLayout){(width-w)/2,visualClamp((height-h)/2,0,height),w,h};
}
/* Continuous rounded morph between two soft shapes. At phase 0 it is a static rounded pentagon. */
static inline void lyricBlobPoint(double angle,double phase,double *x,double *y){
  double t=.5-.5*cos(phase*3.14159265359),a=angle-phase*1.35;
  double radius=16*(1+(.09*(1-t)*cos(5*a)+.11*t*cos(6*a)));
  *x=radius*cos(angle);*y=radius*sin(angle);
}
