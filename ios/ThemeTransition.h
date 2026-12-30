#pragma once
#include "BackdropMath.h"
extern double atan2(double,double),sqrt(double);
static inline double themeDuration(int kind){return kind==0?.65:kind==1?.90:kind==2?1.:1.2;}
static inline double themeAdvance(double elapsed,double dt,double duration){
  if(!(dt>0))return elapsed;
  // A busy main thread must not jump several animation frames at once.
  return bgLimit(elapsed+bgLimit(dt,0,.05),0,duration);
}
static inline double themeEase(int mode,double t){
  if(t<=0)return 0;
  if(t>=1)return 1;
  if(mode>=2)return (1-cos(t*3.141592653589793))/2;
  // Material emphasized CubicBezierEasing(.2,0,0,1), as on Android.
  double lo=0,hi=1;
  for(int j=0;j<20;j++){
    double q=(lo+hi)*.5,v=1-q,x=.6*v*v*q+q*q*q;
    if(x<t)lo=q;else hi=q;
  }
  double q=(lo+hi)*.5;return 3*(1-q)*q*q+q*q*q;
}
static inline double themeSmooth(double a,double b,double x){
  double t=bgLimit((x-a)/(b-a),0,1);return t*t*(3-2*t);
}
static inline double themeNoise(double x,double y){
  double i=floor(x),j=floor(y),u=x-i,v=y-j;
  u=u*u*u*(u*(u*6-15)+10);v=v*v*v*(v*(v*6-15)+10);
  return (bgHash(i,j)*(1-u)+bgHash(i+1,j)*u)*(1-v)+(bgHash(i,j+1)*(1-u)+bgHash(i+1,j+1)*u)*v;
}
static inline double themeFbm(double x,double y){
  return (themeNoise(x,y)+.5*themeNoise(x*2.03+11.7,y*2.03+11.7)+.25*themeNoise(x*4.01+5.3,y*4.01+5.3))/1.75;
}
/* Android old-scene alpha shader; endpoints forced exact to avoid any final sliver. */
static inline double themeOldAlpha(int mode,double p,int direction,double aspect,double x,double y,double ox,double oy,double seed){
  if(p<=0)return 1;
  if(p>=1)return 0;
  double xx=direction>0?x:1-x;
  if(mode==0){double front=p*1.34-.28;return themeSmooth(front,front+.22,xx+.12*(y-.5));}
  if(mode==1){
    double dx=(x-ox)*aspect,dy=y-oy;
    double rx=(ox>1-ox?ox:1-ox)*aspect,ry=oy>1-oy?oy:1-oy;
    double reach=sqrt(rx*rx+ry*ry),lobes=1+.07*cos(9*atan2(dy,dx)+direction*(seed+p*2.6));
    double front=p*(reach*1.08+.05);return themeSmooth(front-.05,front,sqrt(dx*dx+dy*dy)/lobes);
  }
  if(mode==2)return 1-p;
  double v=.6*themeFbm((x*aspect+seed)*2.4,(y+seed)*2.4)+.4*xx;
  double front=p*1.22-.22;return themeSmooth(front,front+.22,v);
}
static inline double themeBackdropAlpha(double p){return 1-bgLimit(p,0,1);}
