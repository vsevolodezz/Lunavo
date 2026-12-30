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
