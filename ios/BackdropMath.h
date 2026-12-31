#pragma once
/* Android Backdrop.kt shader math, evaluated into a bounded native RGB texture. */
extern double floor(double),sin(double),cos(double);
static inline double bgLimit(double x,double lo,double hi){return x<lo?lo:x>hi?hi:x;}
static inline double bgFract(double a){return a-floor(a);}
static inline double bgHash(double x,double y){
  double a=bgFract(x*.1031),b=bgFract(y*.1031),c=a;
  double d=a*(b+33.33)+b*(c+33.33)+c*(a+33.33);return bgFract((a+d+b+d)*(c+d));
}
static inline void bgLinear(const unsigned char *src,int w,int h,double u,double v,double *out){
  double x=bgLimit(u*w-.5,0,w-1),y=bgLimit(v*h-.5,0,h-1);int i=(int)x,j=(int)y,i1=i+1<w?i+1:i,j1=j+1<h?j+1:j;
  double a=x-i,b=y-j;const unsigned char *p=src+4*(j*w+i),*q=src+4*(j*w+i1),*r=src+4*(j1*w+i),*s=src+4*(j1*w+i1);
  for(int c=0;c<3;c++)out[c]=((p[c]*(1-a)+q[c]*a)*(1-b)+(r[c]*(1-a)+s[c]*a)*b)/255.;
}
static inline void bgSplineAxis(double uv,int n,double *p,double *q,double *weight){
  double st=uv*n-.5,i=floor(st),f=st-i,f2=f*f,f3=f2*f;
  double w0=(1-3*f+3*f2-f3)/6,w1=(4-6*f2+3*f3)/6,w3=f3/6,g0=w0+w1,g1=1-g0;
  *p=(i+w1/g0-.5)/n;*q=(i+w3/g1+1.5)/n;*weight=g0;
}
static inline void bgSample(const unsigned char *src,int w,int h,double u,double v,int cubic,double *c){
  if(!cubic){bgLinear(src,w,h,u,v,c);return;}
  double x0,x1,y0,y1,gx,gy,a[3],b[3],d[3],e[3];
  bgSplineAxis(u,w,&x0,&x1,&gx);bgSplineAxis(v,h,&y0,&y1,&gy);
  bgLinear(src,w,h,x0,y0,a);bgLinear(src,w,h,x1,y0,b);bgLinear(src,w,h,x0,y1,d);bgLinear(src,w,h,x1,y1,e);
  for(int j=0;j<3;j++)c[j]=gy*(gx*a[j]+(1-gx)*b[j])+(1-gy)*(gx*d[j]+(1-gx)*e[j]);
}
static inline void backdropPixel(const unsigned char *src,int sw,int sh,int mode,double blur,double flow,double phase,double aspect,double u,double v,double px,double py,unsigned char *out){
  double strength=mode==2?1:blur,amp=flow>0&&strength>.2?.08*strength:0,inset=amp>0?.06:0,t=phase;
  double x=inset+u*(1-2*inset),y=inset+v*(1-2*inset);
  if(amp){
    x+=amp*(sin(v*4.1+t*.83)+.6*sin(u*6.3-t*.57+1.7)+.35*sin((u+v)*9+t*1.1))/1.95;
    y+=amp*(cos(u*3.7-t*.71)+.6*sin(v*5.9+t*.49+.6)+.35*cos((u-v)*8-t*.9))/1.95;
  }
  if(mode!=2){x=.5+(x-.5)*(aspect<1?aspect:1);y=.5+(y-.5)*(aspect>1?1/aspect:1);}
  double c[3];bgSample(src,sw,sh,x,y,mode!=3,c);
  double l=.2126*c[0]+.7152*c[1]+.0722*c[2],sat=mode==2?1:1.1+.4*(1-strength);
  double n=(bgHash(px,py)+bgHash(px+71.7,py+71.7)-1)*((mode==1?.05:0)+3./255.);
  for(int i=0;i<3;i++)out[i]=(unsigned char)(bgLimit(l+(c[i]-l)*sat+n,0,1)*255+.5);
  out[3]=255;
}

/* Cover hue stays visible near artwork; fade into the user's theme at the
 * transport. A bounded contribution keeps lyrics/control contrast readable. */
static inline void editorialBackdropPixel(unsigned char *pixel,int surface,int seed,int dark,double y){
  double amount=(dark?.24:.18)-(dark?.16:.11)*bgLimit(y,0,1);
  for(int c=0;c<3;c++){
    int shift=16-8*c,base=(surface>>shift)&255;
    double cover=seed?pixel[c]*.55+((seed>>shift)&255)*.45:pixel[c];
    pixel[c]=(unsigned char)(base+(cover-base)*amount+.5);
  }
}
