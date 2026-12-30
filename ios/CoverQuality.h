#pragma once
/* Decode in physical display pixels; the ordinary CDN variant remains a fallback. */
enum { CoverStandardPixels=1000, CoverFullShortPixels=1600, CoverTargetPixels=2048,
       CoverMaxBytes=8*1024*1024, CoverSourceSide=4096, CoverSourcePixels=16*1024*1024 };
static inline int coverSourceOK(unsigned long long bytes,unsigned long long w,unsigned long long h){
  return bytes>0&&bytes<=CoverMaxBytes&&w>0&&h>0&&w<=CoverSourceSide&&h<=CoverSourceSide&&w*h<=CoverSourcePixels;
}
static inline unsigned long coverShortSide(unsigned long w,unsigned long h){return w<h?w:h;}
static inline int coverDecodedOK(unsigned long w,unsigned long h){return w&&h&&w<=CoverTargetPixels&&h<=CoverTargetPixels;}
static inline int coverBetter(unsigned long w,unsigned long h,unsigned long oldW,unsigned long oldH){
  return coverDecodedOK(w,h)&&coverShortSide(w,h)>=400&&coverShortSide(w,h)>coverShortSide(oldW,oldH);
}
/* 4% physical-pixel headroom includes the optional 3.5% cover pulse.
 * Bucket the request so minor layout changes don't churn decodes. */
static inline unsigned coverScreenTarget(double points,double scale){
  if(!(scale>=1&&scale<=4))scale=3;
  double need=points*scale*1.04;
  if(!(need>CoverStandardPixels))return CoverStandardPixels;
  if(need>=CoverFullShortPixels)return CoverFullShortPixels;
  unsigned pixels=(unsigned)need;if(pixels<need)++pixels;
  pixels=(pixels+127)/128*128;
  return pixels>CoverFullShortPixels?CoverFullShortPixels:pixels;
}
/* Aspect-fill uses the shorter side of a source; ImageIO takes a long-side
 * limit, so compensate for rectangular covers without exceeding 2048px. */
static inline unsigned coverDecodeLimit(unsigned long w,unsigned long h,unsigned targetShort){
  unsigned long shorter=coverShortSide(w,h),longer=w>h?w:h;
  if(!shorter||longer>CoverSourceSide||!targetShort)return 0;
  if(targetShort>CoverTargetPixels)targetShort=CoverTargetPixels;
  unsigned long desired=(longer*targetShort+shorter-1)/shorter;
  if(desired>longer)desired=longer;
  return desired>CoverTargetPixels?CoverTargetPixels:(unsigned)desired;
}
static inline int coverSizedComponent(const char *s){
  if(!s)return 0;
  if(s[0]=='o'&&s[1]=='r'&&s[2]=='i'&&s[3]=='g'&&!s[4])return 1;
  unsigned a=0,b=0,n=0;
  for(;*s>='0'&&*s<='9';s++){if(++n>4)return 0;a=a*10+(unsigned)(*s-'0');}
  if(!a||*s++!='x')return 0;
  n=0;
  for(;*s>='0'&&*s<='9';s++){if(++n>4)return 0;b=b*10+(unsigned)(*s-'0');}
  return !*s&&a==b;
}
static inline int coverReplyCurrent(long requestedGeneration,long currentGeneration,int sameTrack,int samePath){
  return requestedGeneration==currentGeneration&&sameTrack&&samePath;
}
