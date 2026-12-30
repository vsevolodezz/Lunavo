#pragma once
/* Deterministic horizontal intent, rubberband and motion curves. */
static inline double miniAbs(double n){return n<0?-n:n;}
static inline double miniClamp(double n,double lo,double hi){return n<lo?lo:n>hi?hi:n;}
static inline int miniHorizontal(double vx,double vy){return miniAbs(vx)>miniAbs(vy)*1.25&&miniAbs(vx)>1;}
static inline int miniPanStep(double dx,double vx,double pillWidth,int canPrev,int canNext){
  int step=dx<0?1:dx>0?-1:0;
  if(!step||(step>0&&!canNext)||(step<0&&!canPrev))return 0;
  double travel=miniAbs(dx),threshold=pillWidth*.20+12;
  int fast=travel>=8&&miniAbs(vx)>200&&((vx<0)==(dx<0));
  return travel>threshold||fast?step:0;
}
static inline double miniPanOffset(double dx,double contentWidth,int canPrev,int canNext){
  if((dx<0&&!canNext)||(dx>0&&!canPrev))dx*=.20;
  return miniClamp(dx,-contentWidth*.94,contentWidth*.94);
}
static inline double miniPanOpacity(double dx,double contentWidth){
  return contentWidth>0?1-.45*miniClamp(miniAbs(dx)/contentWidth,0,1):1;
}
static inline double miniMotionEase(double t){t=miniClamp(t,0,1);double d=1-t;return 1-d*d*d;}
static inline double miniSlideOut(double start,double width,int step,double p){return start+(-step*width-start)*p;}
static inline double miniSlideIn(double start,double width,int step,double p){return (step*width+start)*(1-p);}
static inline double cardMotionY(double height,int opening,double p){return height*(opening?1-p:p);}
