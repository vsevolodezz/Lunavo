#pragma once
#include "CoverRoles.h"
enum { LunavoBrandSeed=0x9c4dff };
/* Lunavo owns its surfaces, accents and ink. The Material color utilities
 * supply cover-derived RGB values only; no external app's UI/skin is used. */
enum LunavoColorToken {
  LunavoAccent=-(Primary+1), LunavoOnAccent=-(OnPrimary+1),
  LunavoCanvas=-(Surface+1), LunavoPanel=-(SurfaceContainer+1),
  LunavoRaisedPanel=-(SurfaceContainerHigh+1), LunavoMutedPanel=-(SurfaceContainerLow+1),
  LunavoInk=-(OnSurface+1), LunavoMutedInk=-(OnSurfaceVariant+1),
  LunavoAccentCard=-(PrimaryContainer+1), LunavoOnAccentCard=-(OnPrimaryContainer+1),
  LunavoSecondaryPanel=-(SecondaryContainer+1), LunavoOnSecondaryPanel=-(OnSecondaryContainer+1),
  LunavoAlternateAccent=-(Tertiary+1), LunavoOnAlternateAccent=-(OnTertiary+1),
  LunavoAlternateCard=-(TertiaryContainer+1), LunavoOnAlternateCard=-(OnTertiaryContainer+1)
};
static inline int lunavoResolveColor(const int palette[MaterialRoleCount],int color){
  return color<0&&color>=-MaterialRoleCount?palette[-color-1]:color;
}

/* Use the scheme's readable ink/accent for the singing progress, rather than a fixed light color. */
static inline int lunavoLyricInk(int ink,int accent,double lit,double glow){
  double amount=.10+.78*lit+.12*glow;if(amount<0)amount=0;if(amount>1)amount=1;
  int result=0;
  for(int shift=16;shift>=0;shift-=8){int a=(ink>>shift)&255,b=(accent>>shift)&255;result|=((int)(a+(b-a)*amount+.5))<<shift;}
  return result;
}
extern double pow(double,double);
static inline double lunavoLinearChannel(int channel){double v=channel/255.;return v<=.04045?v/12.92:pow((v+.055)/1.055,2.4);}
static inline int lunavoContrastInk(int rgb){
  double l=.2126*lunavoLinearChannel((rgb>>16)&255)+.7152*lunavoLinearChannel((rgb>>8)&255)+.0722*lunavoLinearChannel(rgb&255);
  return l>=.179128784747792?0:0xffffff;
}

/* Timed text is a reading surface: current line has the strongest ink, the
 * next line stays readable and completed lines recede. Bound the very
 * brightest/darkest possible editorial cover pixel using the backdrop's
 * blend weights so a bright cover cannot erase the hierarchy. */
static inline int lunavoMixRgb(int a,int b,double t){
  if(t<0)t=0;if(t>1)t=1;int color=0;
  for(int shift=16;shift>=0;shift-=8){
    int x=(a>>shift)&255,y=(b>>shift)&255;color|=((int)(x+(y-x)*t+.5))<<shift;
  }
  return color;
}
static inline double lunavoLuminance(int color){
  return .2126*lunavoLinearChannel((color>>16)&255)+.7152*lunavoLinearChannel((color>>8)&255)+.0722*lunavoLinearChannel(color&255);
}
static inline double lunavoTextContrast(int a,int b){
  double x=lunavoLuminance(a),y=lunavoLuminance(b);
  return x>y?(x+.05)/(y+.05):(y+.05)/(x+.05);
}
static inline int lunavoEditorialBackgroundBound(int surface,int seed,int dark){
  int extreme=dark?0xffffff:0;
  int tinted=seed?lunavoMixRgb(extreme,seed,.45):extreme;
  return lunavoMixRgb(surface,tinted,dark?.24:.18);
}
static inline int lunavoReadingTone(int surface,int full,int background,double target){
  if(lunavoTextContrast(full,background)<target)return full;
  double lo=0,hi=1;int color=full;
  for(int j=0;j<12;j++){
    double mid=(lo+hi)*.5;int candidate=lunavoMixRgb(surface,full,mid);
    if(lunavoTextContrast(candidate,background)>=target){hi=mid;color=candidate;}else lo=mid;
  }
  return color;
}
typedef struct {int past,upcoming,active,word,underlineWord;} LunavoLyricColors;
static inline LunavoLyricColors lunavoEditorialLyricColors(int surface,int ink,int accent,int seed,int dark){
  int background=lunavoEditorialBackgroundBound(surface,seed,dark);
  int active=lunavoTextContrast(ink,background)>=7?ink:(dark?0xffffff:0);
  double ratio=lunavoTextContrast(active,background);
  double pastTarget=ratio*.49,upcomingTarget=ratio*.69;
  if(pastTarget<4.52)pastTarget=4.52;
  if(upcomingTarget<5.55)upcomingTarget=5.55;
  int past=lunavoReadingTone(surface,active,background,pastTarget);
  int upcoming=lunavoReadingTone(surface,active,background,upcomingTarget);
  // Current word uses the actual theme accent, not a slight tint of completed ink.
  // If the accent cannot be read, move only as far toward the readable ink as needed.
  int word=lunavoTextContrast(accent,background)>=4.58?accent:lunavoReadingTone(accent,active,background,4.58);
  int delta=0,futureDelta=0;
  for(int shift=16;shift>=0;shift-=8){
    int d=((word>>shift)&255)-((active>>shift)&255);if(d<0)d=-d;if(d>delta)delta=d;
    int f=((word>>shift)&255)-((past>>shift)&255);if(f<0)f=-f;if(f>futureDelta)futureDelta=f;
  }
  // A near-monochrome current word must stand out from BOTH surrounding
  // states. A distinctly coloured accent needs no extra decoration.
  int underline=delta<48||lunavoTextContrast(word,active)<1.17||futureDelta<35||
    (futureDelta<48&&lunavoTextContrast(word,past)<1.17);
  return (LunavoLyricColors){past,upcoming,active,word,underline};
}
