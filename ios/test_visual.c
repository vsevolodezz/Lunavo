#include "Visual.h"
#include "DialogLayout.h"
#include "SystemVolume.h"
#include "BackdropMath.h"
#include "ThemeTransition.h"
#include "CoverQuality.h"
#include "LunavoStyle.h"
#include "MiniMotion.h"
#include "TrackMenu.h"
#include <assert.h>
#include <math.h>
int main(void){
  // Scrolled bodies must never push a dialog action outside the viewport.
  for(int w=280;w<=900;w+=11)for(int h=100;h<=900;h+=17)for(int a=1;a<=3;a++)for(int stack=0;stack<=1;stack++){
    LunavoDialogLayout g=dialogLayout(w,h,1800,a,stack);
    assert(g.width<=460&&g.width+24<=w&&g.cardHeight+24<=h&&g.inner>0);
    assert(g.bodyH>=0&&g.pad+g.bodyH<g.footerY);
    double bottom=g.footerY+48+(g.stacked?(a-1)*56:0);assert(bottom+g.pad==g.contentHeight);
    if(g.wholeScroll){assert(g.bodyH==1800&&g.cardHeight<g.contentHeight);}
    else assert(g.contentHeight==g.cardHeight&&g.bodyH>=44);
  }
  // The selected row, actual current track, queue and download flags determine
  // the actions. A saved item must never also offer a new download.
  for(int flags=0;flags<128;flags++){
    TrackMenuContext c={flags&1,flags&2,flags&4,flags&8,flags&16,flags&32,flags&64};
    TrackMenuPlan p=trackMenuPlan(c);unsigned long long seen=0;int last=-1;
    assert(p.count>0&&p.count<=16);
    for(int i=0;i<p.count;i++){
      TrackMenuEntry e=p.entries[i];unsigned long long bit=1ULL<<e.action;assert(!(seen&bit)&&e.group>=last);seen|=bit;last=e.group;
    }
    assert(!!(seen&(1ULL<<MenuPlay))==!c.current);
    assert(!!(seen&(1ULL<<MenuRepeat))==!!c.current);
    assert(!!(seen&(1ULL<<MenuRemoveQueue))==(!c.current&&!!c.queued));
    assert(!!(seen&(1ULL<<MenuQueue))==!!c.hasPlayback);
    assert(!!(seen&(1ULL<<MenuSave))==(!c.saving&&!c.saved&&!!c.canSave));
    assert(!!(seen&(1ULL<<MenuRemoveSaved))==(!c.saving&&!!c.saved));
    assert(!!(seen&(1ULL<<MenuCancelSave))==!!c.saving);
    for(int a=MenuPinWave;a<=MenuArtist;a++)assert(!!(seen&(1ULL<<a))==!!c.accountTrack);
    for(int a=MenuSimilarTracks;a<=MenuDislikeArtist;a++)assert(!!(seen&(1ULL<<a))==!!c.accountTrack);
  }
  assert(trackRepeatMode(-1,1)==RepeatOne&&trackRepeatMode(-1,0)==RepeatOff);
  assert(trackRepeatMode(99,1)==RepeatOff&&trackRepeatMode(RepeatAll,0)==RepeatAll);
  assert(cycleTrackRepeat(RepeatOff)==RepeatAll&&cycleTrackRepeat(RepeatAll)==RepeatOne&&cycleTrackRepeat(RepeatOne)==RepeatOff);
  assert(repeatAtEnd(RepeatAll,0,3)&&!repeatAtEnd(RepeatAll,1,3)&&!repeatAtEnd(RepeatAll,0,0)&&!repeatAtEnd(RepeatOff,0,3));
  // Every profile row uses UIKit-measured switch size (both older and newer OS tracks).
  for(int w=284;w<=404;w++)for(int measuredW=44;measuredW<=76;measuredW++)for(int on=0;on<=1;on++){
    int measuredH=on?33:31;
    for(int h=44;h<=62;h+=18){
      ProfileToggleLayout toggle=profileToggleLayout(w,10,h,8,0,measuredW,measuredH);
      assert(toggle.x+toggle.w==w-8&&toggle.y>=10&&toggle.y+toggle.h<=10+h);
      assert(toggle.w==measuredW&&toggle.h==measuredH&&toggle.labelW+12==toggle.x&&toggle.labelW>=180);
      ProfileToggleLayout module=profileToggleLayout(w,6,44,14,14,measuredW,measuredH);
      assert(module.x+module.w==w-14&&module.labelW+26==module.x&&module.y>=6&&module.y+module.h<=50);
    }
  }
  // Active, upcoming, completed lyrics remain high-contrast and distinguishable
  // in both themes even with the most demanding cover/accent combinations.
  const int surfaces[]={0x16111b,0x211c1c,0x16171b,0xfef7ff,0xfffbf5,0xf5fafb};
  const int inks[]={0xe9dfee,0xeee0e0,0xe3e2e8,0x201a24,0x231e14,0x192024};
  const int colors[]={0x9c4dff,0xffcc00,0x0000ff,0xffffff,0x121212,0x00bfa5,0};
  for(int i=0;i<6;i++)for(unsigned j=0;j<sizeof(colors)/sizeof(colors[0]);j++)for(unsigned k=0;k<sizeof(colors)/sizeof(colors[0]);k++){
    int dark=i<3,background=lunavoEditorialBackgroundBound(surfaces[i],colors[j],dark);
    LunavoLyricColors c=lunavoEditorialLyricColors(surfaces[i],inks[i],colors[k],colors[j],dark);
    double p=lunavoTextContrast(c.past,background),u=lunavoTextContrast(c.upcoming,background),a=lunavoTextContrast(c.active,background);
    assert(p>=4.5&&u>=p*1.14&&a>=u*1.13&&a>=7);
    assert(lunavoTextContrast(c.word,background)>=4.5);
    int delta=0,futureDelta=0;for(int shift=16;shift>=0;shift-=8){
      int d=((c.word>>shift)&255)-((c.active>>shift)&255);if(d<0)d=-d;if(d>delta)delta=d;
      int f=((c.word>>shift)&255)-((c.past>>shift)&255);if(f<0)f=-f;if(f>futureDelta)futureDelta=f;
    }
    assert(c.underlineWord||(delta>=48&&lunavoTextContrast(c.word,c.active)>=1.17&&futureDelta>=35&&
        (futureDelta>=48||lunavoTextContrast(c.word,c.past)>=1.17)));
  }
  // Actual neutral light palette: current accent resembles the future ink.
  assert(lunavoEditorialLyricColors(0xfdf8fa,0x1c1b1d,0x635b6a,0xffcc00,0).underlineWord);
  // Saturated accents distinct from both surrounding roles remain unadorned.
  assert(!lunavoEditorialLyricColors(0x16111b,0xe9dfee,0xffcc00,0x9c4dff,1).underlineWord);

  // Native system slider is always visible with a full-width 44pt row.
  for(int w=284;w<=404;w++){
    SystemVolumeLayout l=systemVolumeLayout(w);
    assert(l.x>=24&&l.width>=252&&l.x+l.width==w&&l.height>=44);
  }
  assert(systemVolumeLegacyGain(0,0,.8)==1&&systemVolumeLegacyGain(1,1,.2)==1);
  assert(systemVolumeLegacyGain(0,1,.25)==.25&&systemVolumeLegacyGain(0,1,1)==1);
  assert(systemVolumeLegacyGain(0,1,-1)==0&&systemVolumeLegacyGain(0,1,NAN)==0);
  assert(systemVolumeNoticeRequired(.25,0)&&!systemVolumeNoticeRequired(.25,1)&&!systemVolumeNoticeRequired(1,0));
  for(int n=0;n<=100;n++){
    double f=n/100.;assert(fabs(systemVolumeMixGain(1,f)+systemVolumeMixGain(1,1-f)-1)<1e-8);
    assert(fabs(systemVolumeMixGain(.25,f)+systemVolumeMixGain(.25,1-f)-.25)<1e-8);
  }
  assert(systemVolumeMixGain(1,1)==1&&systemVolumeMixGain(1,0)==0);

  assert(coverSourceOK(512000,1000,1000)&&coverSourceOK(1000000,4000,4000));
  assert(!coverSourceOK(CoverMaxBytes+1,1000,1000)&&!coverSourceOK(10,1000000000,1000000000)&&!coverSourceOK(0,1000,1000));
  assert(coverDecodedOK(2048,1600)&&!coverDecodedOK(2049,1600));
  assert(coverScreenTarget(320,2)==1000&&coverScreenTarget(350,3)>1092&&coverScreenTarget(400,3)>=1248);
  assert(coverScreenTarget(400,3)<=1600&&coverScreenTarget(900,3)==1600);
  assert(coverDecodeLimit(2400,1600,1280)==1920&&coverDecodeLimit(2400,600,1280)==2048&&coverDecodeLimit(400,400,1280)==400);
  assert(coverDecodeLimit(99999,1,1000)==0&&coverDecodeLimit(1200,0,1000)==0);
  assert(coverSizedComponent("100x100")&&coverSizedComponent("orig")&&!coverSizedComponent("broken")&&!coverSizedComponent("100x200")&&!coverSizedComponent("99x99?"));
  assert(coverReplyCurrent(5,5,1,1)&&!coverReplyCurrent(5,6,1,1)&&!coverReplyCurrent(5,5,0,1)&&!coverReplyCurrent(5,5,1,0));
  assert(coverBetter(1280,1280,1000,1000)&&!coverBetter(1000,1000,1280,1280)&&coverBetter(1000,1000,400,400)&&!coverBetter(400,400,400,400)&&!coverBetter(500,200,400,400)&&!coverBetter(100,100,0,0));
  unsigned char topTint[]={255,255,255,255},bottomTint[]={255,255,255,255},lightTint[]={0,0,0,255};
  editorialBackdropPixel(topTint,0x15151c,0xd78f32,1,0);
  editorialBackdropPixel(bottomTint,0x15151c,0xd78f32,1,1);
  editorialBackdropPixel(lightTint,0xfefeff,0x171523,0,0);
  assert(topTint[0]>bottomTint[0]&&topTint[0]>topTint[2]&&topTint[0]<80&&topTint[3]==255);
  assert(lightTint[0]>=208&&lightTint[1]>=208&&lightTint[2]>=208&&lightTint[3]==255);
  assert(playbackFraction(25,100)==.25 && playbackFraction(120,100)==1);
  assert(playbackFraction(-1,100)==0 && playbackFraction(1,0)==0);
  assert(playbackFraction(NAN,100)==0);
  assert(safeMediaSeconds(4500,1000,1)==4.5&&safeMediaSeconds(4500,1000,3)==4.5);
  assert(safeMediaSeconds(4500,1000,0)==0&&safeMediaSeconds(4500,1000,5)==0&&safeMediaSeconds(4500,1000,9)==0&&safeMediaSeconds(4500,1000,17)==0);
  assert(safeMediaSeconds(4500,0,1)==0&&safeMediaSeconds(-1,1000,1)==0);
  assert(scrubTime(12,100,.5,1)==50&&scrubTime(12,100,.5,0)==12&&scrubTime(12,100,2,1)==100);
  assert(lunavoContrastInk(0x000000)==0xffffff&&lunavoContrastInk(0xffffff)==0&&lunavoContrastInk(0x9c4dff)==0);
  assert(lunavoLyricInk(0x121212,0x461e88,1,1)==0x461e88&&lunavoLyricInk(0xefeeee,0xccaaff,1,1)==0xccaaff);
  for(int lit=0;lit<=10;lit++){
    int light=lunavoLyricInk(0x181818,0x472080,lit/10.,.5),dark=lunavoLyricInk(0xece7f0,0xd8b9ff,lit/10.,.5);
    assert(((light>>16)&255)<90&&((dark>>16)&255)>200);
  }

  for(int w=320;w<=440;w++){
    double pill=navPillWidth(w);
    assert(pill>=44 && 16+pill+4+pill+4+44+4+44==w-16);
    for(int h=104;h<=900;h++){
      double inset=queueFeedbackInset(h);
      assert(inset==60 && h-inset>=44 && 4+(inset-8)<inset);
    }
  }
  // EQ labels, native 44pt slider/reset targets, repeated-track highlighting.
  for(int w=284;w<=404;w++){
    EQRowLayout eq=eqRowLayout(w);
    assert(eq.frequencyW+6==eq.sliderX&&eq.sliderW>=148&&eq.sliderX+eq.sliderW+8==eq.gainX);
    assert(eq.gainW>=44&&eq.gainX+eq.gainW==w);
  }
  assert(queueRowIsCurrent(5,5,1)&&!queueRowIsCurrent(6,5,1)&&!queueRowIsCurrent(5,5,0)&&!queueRowIsCurrent(0,-1,1));
  assert(replacementBadge(1,0,1)==0&&replacementBadge(0,1,1)==0&&replacementBadge(1,1,0)==1&&replacementBadge(1,1,1)==2);
  // Native UI geometry: safe wave satellites, hit targets, fixed player footer.
  for(int screen=320;screen<=440;screen++){
    double w=screen-36;
    WaveLayout g=waveLayout(w);
    double d=g.radius*.70710678118;
    assert(g.satelliteW>=44&&g.satelliteH>=44&&g.core*.57>=44);
    assert(d+g.satelliteW/2<=w/2-7.9&&d+g.satelliteH/2<=g.height/2-7.9);
    double cornerX=d-g.satelliteW/2,cornerY=d-g.satelliteH/2;
    assert(cornerX>0&&cornerY>0&&sqrt(cornerX*cornerX+cornerY*cornerY)>g.core/2);
    double c=(screen-32)/2.0;
    assert(c-110>=0&&c+110<=screen-32);
    assert(c-110+48<c-32&&c+32<c+62);
    double fw=screen-32,step=fw*.19;
    assert(46<=fw/2-step-24&&fw/2-step+24<=fw/2-28&&fw/2+step+24<=fw-46);
    for(int safe=500;safe<=950;safe++){
      double extra=nowFooterExtra(safe);
      assert(extra>=0&&extra<=34);
      assert(164+extra*.83+22<=154+extra*.83+44);
      assert(81+extra*.23+28<=110+extra*.56&&110+extra*.56+44<=154+extra*.83);
    }
    for(int h=170;h<=900;h+=3)for(int font=1;font<=4;font++){
      double title=36*font,artist=21*font;
      NowLayout n=nowLayout(w,h,title,artist);
      assert(n.cover>=72&&n.cover<=w-12&&n.coverY+n.cover<n.titleY);
      assert(n.titleY+title+artist+24<=n.contentHeight);
      assert(n.contentHeight<=h+.001||n.cover==72);
    }
  }
  assert(clampScrollOffset(400,2000,550)==400 && clampScrollOffset(1900,2000,550)==1450 && clampScrollOffset(-2,200,300)==0);
  // Deep Preferences -> Now -> Lyrics/Queue -> close: preserve the entry
  // position, and consume it on return. A new search or a different page never inherits it.
  PlayerReturnScroll prefs={4,0,0,1240,1};
  assert(returnScrollMatches(prefs,4,0)&&clampScrollOffset(prefs.offset,2400,480)==1240);
  assert(clampScrollOffset(prefs.offset,800,400)==400&&!returnScrollMatches(prefs,0,0));
  prefs.valid=0;assert(!returnScrollMatches(prefs,4,0));
  PlayerReturnScroll search={1,17,0,610,1};
  assert(returnScrollMatches(search,1,17)&&!returnScrollMatches(search,1,18));
  PlayerReturnScroll list={3,0,120,420,1};
  assert(clampListCursor(list.cursor,400)==120&&clampListCursor(list.cursor,80)==60&&clampListCursor(list.cursor,0)==0);
  assert(clampListCursor(120,120)==60&&clampListCursor(60,60)==0&&clampScrollOffset(1000,900,450)==450);

  assert(TrackRowHeight>=44&&TrackRowStride>TrackRowHeight);
  assert(LunavoDockHeight==2*LunavoDockRadius&&lunavoArtworkRadius(300)==19.5&&lunavoArtworkRadius(500)==26);
  int palette[MaterialRoleCount];for(int j=0;j<MaterialRoleCount;j++)palette[j]=100+j;
  assert(lunavoResolveColor(palette,LunavoAccent)==palette[Primary]);
  assert(lunavoResolveColor(palette,LunavoOnAccent)==palette[OnPrimary]);
  assert(lunavoResolveColor(palette,LunavoCanvas)==palette[Surface]);
  assert(lunavoResolveColor(palette,LunavoPanel)==palette[SurfaceContainer]);
  assert(lunavoResolveColor(palette,LunavoRaisedPanel)==palette[SurfaceContainerHigh]);
  assert(lunavoResolveColor(palette,LunavoMutedPanel)==palette[SurfaceContainerLow]);
  assert(lunavoResolveColor(palette,LunavoInk)==palette[OnSurface]&&lunavoResolveColor(palette,LunavoMutedInk)==palette[OnSurfaceVariant]);
  assert(lunavoResolveColor(palette,LunavoAccentCard)==palette[PrimaryContainer]&&lunavoResolveColor(palette,LunavoOnAccentCard)==palette[OnPrimaryContainer]);
  assert(lunavoResolveColor(palette,LunavoSecondaryPanel)==palette[SecondaryContainer]&&lunavoResolveColor(palette,LunavoOnSecondaryPanel)==palette[OnSecondaryContainer]);
  assert(lunavoResolveColor(palette,LunavoAlternateAccent)==palette[Tertiary]&&lunavoResolveColor(palette,LunavoOnAlternateAccent)==palette[OnTertiary]);
  assert(lunavoResolveColor(palette,LunavoAlternateCard)==palette[TertiaryContainer]&&lunavoResolveColor(palette,LunavoOnAlternateCard)==palette[OnTertiaryContainer]);
  assert(lunavoResolveColor(palette,0xffcc00)==0xffcc00&&lunavoResolveColor(palette,0)==0&&LunavoBrandSeed==0x9c4dff);

  assert(miniStepAvailable(1,0,3,0)&&!miniStepAvailable(-1,0,3,0));
  assert(miniStepAvailable(-1,1,3,0)&&miniStepAvailable(1,1,3,0));
  assert(!miniStepAvailable(1,2,3,0)&&miniStepAvailable(1,2,3,1));
  assert(!miniStepAvailable(0,1,3,1)&&!miniStepAvailable(1,-1,3,1)&&!miniStepAvailable(1,0,0,1));
  assert(miniHorizontal(250,40)&&!miniHorizontal(20,250)&&!miniHorizontal(50,50));
  assert(miniPanStep(-85,-20,320,1,1)==1&&miniPanStep(85,20,320,1,1)==-1);
  assert(!miniPanStep(-40,-20,320,1,1)&&miniPanStep(-20,-260,320,1,1)==1);
  assert(!miniPanStep(20,-260,320,1,1)&&!miniPanStep(4,800,320,1,1)&&!miniPanStep(-100,-500,320,1,0));
  assert(miniPanOffset(-80,200,1,0)==-16&&miniPanOffset(80,200,0,1)==16&&miniPanOffset(-80,200,1,1)==-80);
  assert(miniPanOpacity(0,200)==1&&miniPanOpacity(-160,200)<1);
  assert(miniMotionEase(0)==0&&miniMotionEase(1)==1);
  assert(miniSlideOut(-40,180,1,0)==-40&&miniSlideOut(-40,180,1,1)==-180);
  assert(miniSlideIn(-40,180,1,0)==140&&miniSlideIn(-40,180,1,1)==0);
  assert(miniSlideOut(45,180,-1,1)==180&&miniSlideIn(45,180,-1,0)==-135);
  // Incoming tile stays adjacent to the outgoing tile across the committed slide.
  for(int j=0;j<=100;j++){double p=j/100.;assert(fabs(miniSlideIn(-40,180,1,p)-miniSlideOut(-40,180,1,p)-180)<.00001);assert(fabs(miniSlideOut(45,180,-1,p)-miniSlideIn(45,180,-1,p)-180)<.00001);}
  assert(cardMotionY(800,1,0)==800&&cardMotionY(800,1,1)==0&&cardMotionY(800,0,0)==0&&cardMotionY(800,0,1)==800);

  // Lyrics: 320pt phone with safe-top 44 and safe-bottom 34, fixed 124pt transport.
  for(int w=284;w<=404;w++)for(int h=234;h<=800;h++){
    LyricsCardLayout card=lyricsCardLayout(w,h,1);
    assert(card.x>=0&&card.y>=0&&card.x+card.w<=w&&card.y+card.h<=h);
    assert(card.w>=124+20&&140+44+22<=card.h);
    assert(fabs(2*card.y+card.h-h)<.00001);
    LyricsCardLayout small=lyricsCardLayout(w,h,0);
    assert(small.y>=0&&small.y+small.h<=h&&88+48<=small.h);
  }
  for(int t=0;t<=100;t++)for(int a=0;a<96;a++){
    double x,y;lyricBlobPoint(a*6.28318530718/96,t/10.,&x,&y);
    assert(isfinite(x)&&isfinite(y)&&hypot(x,y)<=18&&hypot(x,y)>=14);
  }
  assert(queueFeedbackInset(103)==0);
  for(int mode=0;mode<4;mode++){
    assert(backdropSampleSide(0,mode)==800);
    assert(backdropSampleSide(0,mode)>backdropSampleSide(.5,mode)&&backdropSampleSide(.5,mode)>backdropSampleSide(1,mode));
  }
  unsigned char solid[4]={83,83,83,255},out[4];
  for(int mode=0;mode<4;mode++)for(int j=0;j<10;j++){
    backdropPixel(solid,1,1,mode,.75,.5,j,0.5,.4,.7,50,100,out);
    assert(out[3]==255&&out[0]==out[1]&&out[1]==out[2]&&out[0]>=68&&out[0]<=98);
  }
  unsigned char duo[8]={255,0,0,255,0,0,255,255};double c[3];
  bgLinear(duo,2,1,.25,.5,c);assert(c[0]==1&&c[2]==0);
  bgLinear(duo,2,1,.5,.5,c);assert(fabs(c[0]-.5)<.001&&fabs(c[2]-.5)<.001);
  // Every chosen transition has feathered alpha, finite bounds and exact endpoints.
  for (int kind=0;kind<4;kind++) for(int dir=-1;dir<=1;dir+=2) {
    double duration=themeDuration(kind),prior=-1;
    for(int j=0;j<=100;j++){
      double p=themeEase(kind,j/100.);assert(p>=prior&&p>=0&&p<=1);prior=p;
      for(int y=0;y<8;y++)for(int x=0;x<8;x++){
        double alpha=themeOldAlpha(kind,p,dir,.5,(x+.5)/8,(y+.5)/8,.1,.9,42);
        assert(alpha>=0&&alpha<=1);
        if(j==0)assert(alpha==1);
        if(j==100)assert(alpha==0);
      }
    }
    // Simulated scheduler stall must not jump to the final target, and all modes finish.
    double elapsed=themeAdvance(0,.016,duration);double stalled=themeAdvance(elapsed,.5,duration);
    assert(stalled-elapsed<=.050001&&stalled<duration);
    while(stalled<duration)stalled=themeAdvance(stalled,.016,duration);
    assert(stalled==duration);
    // A replacement snapshot starts opaque even while previous blend is mid-progress.
    double mid=themeEase(kind,.4),old=themeBackdropAlpha(mid);assert(old>0&&old<1);
    assert(themeOldAlpha(kind,themeEase(kind,0),dir,.5,.5,.5,.1,.9,3)==1);
  }
  assert(themeOldAlpha(0,.5,1,1,.50,.5,.5,.5,1)>0&&themeOldAlpha(0,.5,1,1,.50,.5,.5,.5,1)<1);
  double x,y;
  coverPerimeterPoint(100,20,0,&x,&y);assert(fabs(x-20)<.001&&fabs(y)<.001);
  coverPerimeterPoint(100,20,.25,&x,&y);assert(fabs(x-100)<.001&&fabs(y-20)<.001);
  coverPerimeterPoint(100,20,.5,&x,&y);assert(fabs(x-80)<.001&&fabs(y-100)<.001);
  coverPerimeterPoint(100,20,.75,&x,&y);assert(fabs(x)<.001&&fabs(y-80)<.001);
  for(int i=0;i<640;i++){coverPerimeterPoint(100,20,i/320.,&x,&y);assert(x>=-.001&&x<=100.001&&y>=-.001&&y<=100.001);}
  return 0;
}
