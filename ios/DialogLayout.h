#pragma once
/* Shared logical dimensions, independent of screen scale. */
typedef struct { double width,pad,inner,cardHeight,bodyH,footerY; int stacked,wholeScroll; double contentHeight; } LunavoDialogLayout;
static inline LunavoDialogLayout dialogLayout(double w,double h,double body,int actions,int forceStack){
  double width=w-24;if(width>460)width=460;if(width<1)width=1;
  double pad=w<320||h<260?12:20,inner=width-2*pad;if(inner<1)inner=1;
  int stack=actions>1&&forceStack;
  double footer=48+(stack?(actions-1)*56:0),maxBody=h-24-2*pad-footer-12;
  // A large keyboard may leave less than a single readable line above the
  // footer. Scroll the entire card in that exceptional case; no clipping or
  // unreachable inputs/actions. Otherwise keep the normal fixed action row.
  double available=h-24;if(available<1)available=1;
  int whole=maxBody<44&&body>maxBody;
  if(!whole&&body>maxBody)body=maxBody;
  if(body<0)body=0;
  double content=2*pad+body+12+footer;
  return (LunavoDialogLayout){width,pad,inner,content>available?available:content,body,pad+body+12,stack,whole,content};
}
