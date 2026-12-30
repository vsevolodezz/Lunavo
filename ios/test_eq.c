#include "Equalizer.h"
#include <math.h>
#include <stdio.h>
#include <string.h>

static void block(EQ *eq, long count) {
  updateHeadroom(eq);
  beginEQBlock(eq,count);
}
static double spectrumMaximum(EQ *eq) {
  double maximum=0;
  for(int n=0;n<16384;n++) {
    double hz=15*pow((eq->rate*.5)/15.,n/16383.);
    double power=responsePower(eq,hz);
    if (!(power>=0)) return -1;
    if(power>maximum)maximum=power;
  }
  return sqrt(maximum);
}
static int balancedTest(void) {
  const int old[10]={6,5,4,2,0,-1,0,0,1,1};
  const int balanced[10]=LUNAVO_BALANCED_BASS;
  int stored[10];
  memcpy(stored,old,sizeof(stored));
  if(migrateLegacyBass(stored,0x3fe,0)||memcmp(old,stored,sizeof(stored)))return 10;
  if(migrateLegacyBass(stored,0x3ff,1)||memcmp(old,stored,sizeof(stored)))return 11;
  if(!migrateLegacyBass(stored,0x3ff,0)||memcmp(balanced,stored,sizeof(stored)))return 12;
  memcpy(stored,old,sizeof(stored));stored[3]++;
  if(migrateLegacyBass(stored,0x3ff,0)||stored[3]!=3)return 13;
  // Measured sweep of the implemented cascade on standard PCM sample rates.
  const double rates[]={22050,44100,48000,96000,192000};
  double worst=0;
  for(unsigned k=0;k<sizeof(rates)/sizeof(rates[0]);k++) {
    EQ eq={.rate=rates[k]};
    for(int i=0;i<10;i++)configure(&eq,i,balanced[i]);
    block(&eq,512);
    double peak=spectrumMaximum(&eq), preamp=eq.targetGain;
    if(!(peak>1.6&&peak<2&&preamp>0.5&&preamp<0.7&&peak*preamp<.98))return 14;
    if(k==2)printf("Bass combined peak %+0.2f dB; preamp %+0.2f dB; residual peak %+0.2f dB\n",20*log10(peak),20*log10(preamp),20*log10(peak*preamp));
    if(peak*preamp>worst)worst=peak*preamp;
    // Dense all-band/custom boost sweep, including adjacent boosts.
    for(int i=0;i<10;i++)configure(&eq,i,12);
    block(&eq,512);peak=spectrumMaximum(&eq);
    if(!(peak>1&&eq.targetGain>0&&eq.targetGain<1&&peak*eq.targetGain<.98))return 15;
  }
  printf("Bass worst modeled steady-state peak: %+0.2f dB\n",20*log10(worst));
  // Full-scale isolated numerical tones through the actual PCM processor.
  for(int k=0;k<6;k++) {
    const int hz[]={31,63,90,125,250,1000};
    EQ a={.rate=48000};
    for(int i=0;i<10;i++)configure(&a,i,balanced[i]);
    block(&a,512);
    float samples[1024];double peak=0;
    for(int n=0;n<96;n++) {
      for(int j=0;j<512;j++) samples[2*j]=samples[2*j+1]=(float)sin(6.283185307179586*hz[k]*(n*512+j)/a.rate);
      beginEQBlock(&a,512);
      if(!processSamples(&a,0,2,samples,sizeof(samples),512))return 16;
      for(int j=0;j<512;j++) {
        double v=fabs(samples[2*j]);
        if(samples[2*j]!=samples[2*j+1]||!(v<1))return 17;
        if(n>=48&&v>peak)peak=v;
      }
    }
    double predicted=sqrt(responsePower(&a,hz[k]))*a.targetGain;
    if(fabs(peak-predicted)>.005)return 18;
    if(k==1)printf("Full-scale 63 Hz sample peak %.4f (no hard clipping)\n",peak);
  }
  // Real callback can provide either planar or interleaved stereo. The gain
  // release must be identical for both channels and align across buffers.
  EQ a={.rate=48000};
  configure(&a,1,12);block(&a,256);double prior=a.targetGain;
  configure(&a,1,2);block(&a,256);
  if(a.blockGainStart!=prior||!(a.blockGainEnd>prior&&a.blockGainEnd<a.targetGain))return 19;
  EQ b=a;float left[256],right[256],both[512];
  for(int i=0;i<256;i++) both[2*i]=both[2*i+1]=left[i]=right[i]=(float)sin(i*.1);
  if(!processSamples(&a,0,1,left,sizeof(left),256)||!processSamples(&a,1,1,right,sizeof(right),256)||!processSamples(&b,0,2,both,sizeof(both),256))return 20;
  for(int i=0;i<256;i++)if(left[i]!=right[i]||left[i]!=both[2*i]||right[i]!=both[2*i+1])return 21;
  configure(&a,1,12);block(&a,256);if(a.blockGainStart!=a.targetGain)return 22;
  // No boost means no preamp; fully flat/disabled is exact byte passthrough.
  configure(&a,1,-12);block(&a,256);if(a.targetGain!=1)return 23;
  configure(&a,1,0);block(&a,256);
  float bypass[]={.3f,-0.f,-2.f,2.f,.01234f},same[5];memcpy(same,bypass,sizeof(same));
  if(!processSamples(&a,0,1,bypass,sizeof(bypass),5)||memcmp(bypass,same,sizeof(same))||a.active||a.targetGain!=1)return 24;
  return 0;
}
static int transitionTest(void){
  for(int db=-12;db<=12;db++)if(eqSliderGain(eqSliderPosition(db))!=db)return 25;
  if(eqSliderGain(-1)!=-12||eqSliderGain(2)!=12||eqSliderGain(NAN)!=0||eqClampGain(99)!=12)return 26;
  EQTransition a={.current={.rate=48000}},b=a;
  int target[10]={0};float left[128],right[128],both[256],prev=0;double worst=0,oldWorst=0;
  EQ abrupt={.rate=48000};float oldPrev=0;
  // Repeated slider events every 128 frames stress the same tap logic used by AVPlayer.
  for(int n=0;n<200;n++){
    target[0]=n<160?(n/7)%2?12:-12:0;
    target[1]=n<160?(n/5)%2?8:-8:0;
    int changed=0;for(int k=0;k<10;k++)changed|=configure(&abrupt,k,target[k]);
    if(changed)updateHeadroom(&abrupt);
    beginEQBlock(&abrupt,128);
    prepareEQTransition(&a,target,128);prepareEQTransition(&b,target,128);
    for(int j=0;j<128;j++)both[2*j]=both[2*j+1]=left[j]=right[j]=.3f;
    float old[128];for(int j=0;j<128;j++)old[j]=.3f;
    if(!processSamples(&abrupt,0,1,old,sizeof(old),128))return 27;
    if(!processEQTransition(&a,0,1,left,sizeof(left),128)||!processEQTransition(&a,1,1,right,sizeof(right),128)||
       !processEQTransition(&b,0,2,both,sizeof(both),128))return 28;
    for(int j=0;j<128;j++){
      if(left[j]!=right[j]||left[j]!=both[2*j]||right[j]!=both[2*j+1]||!isfinite(left[j])||fabs(left[j])>1)return 29;
      if(n||j){double d=fabs(left[j]-prev);if(d>worst)worst=d;d=fabs(old[j]-oldPrev);if(d>oldWorst)oldWorst=d;}
      prev=left[j];oldPrev=old[j];
    }
    finishEQTransition(&a,128);finishEQTransition(&b,128);
  }
  printf("EQ rapid edits: direct reconfigure max sample jump %.6f; crossfade %.6f\n",oldWorst,worst);
  if(!(oldWorst>.03&&worst<.01&&worst<oldWorst*.15))return 30;
  if(a.length||a.current.active||b.length||b.current.active)return 31;
  // Once disabled and settled, exact passthrough including sign-zero and overscale.
  float bypass[]={.3f,-0.f,-2.f,2.f,.01234f},same[5];memcpy(same,bypass,sizeof(same));
  prepareEQTransition(&a,target,5);
  if(!processEQTransition(&a,0,1,bypass,sizeof(bypass),5)||memcmp(bypass,same,sizeof(same)))return 32;
  // A new slider target cannot restart an in-flight transition, but is applied next.
  target[1]=8;prepareEQTransition(&a,target,128);finishEQTransition(&a,128);long pos=a.position;
  target[1]=-7;prepareEQTransition(&a,target,128);
  if(a.position!=pos||a.next.gains[1]!=8)return 33;
  float sample[128]={0};
  while(a.length){processEQTransition(&a,0,1,sample,sizeof(sample),128);finishEQTransition(&a,128);if(a.length)prepareEQTransition(&a,target,128);}
  prepareEQTransition(&a,target,128);if(a.next.gains[1]!=-7||a.position!=0)return 34;
  if(validEQSamples(1,2,sample,sizeof(sample),128)||validEQSamples(0,1,sample,1,128)||validEQSamples(0,0,sample,sizeof(sample),128))return 35;
  return 0;
}
int main(void) {
  EQ stereo = {.rate = 44100};
  float data[6] = {0.1f, 0, 0.2f, 0, 42, 99};
  configure(&stereo, 4, 8);
  block(&stereo,2);
  if (processSamples(&stereo, 0, 2, data, 12, 2) ||
      processSamples(&stereo, 1, 2, data, 16, 2) ||
      processSamples(&stereo, 0, 1, 0, 16, 2) ||
      processSamples(&stereo, 0, 0, data, 16, 2) ||
      processSamples(&stereo, 0, 1, data, 16, -1))
    return 3;
  if (!processSamples(&stereo, 0, 2, data, 16, 2) || data[1] != 0 ||
      data[3] != 0 || data[4] != 42 || data[5] != 99 || data[0] == 0.1f)
    return 4;
  for (int n = 0; n < 10000; n++) {
    configure(&stereo, 4, n % 2 ? 12 : 0);
    block(&stereo,2);
    if (!processSamples(&stereo, 0, 1, data, 8, 2) ||
        !processSamples(&stereo, 1, 1, data + 2, 8, 2))
      return 5;
    if (data[4] != 42 || data[5] != 99)
      return 6;
  }
  for (int i = 0; i < 10; i++) {
    EQ eq = {.rate = 48000};
    for (int db = -12; db <= 12; db += 12) {
      configure(&eq, i, db);
      block(&eq,48000);
      double a = 0, b = 0;
      for (int j = 0; j < 48000; j++) {
        float s = 0.1 * sin(6.283185307179586 * j * centers[i] / eq.rate);
        float y = equalize(&eq, 0, s, eq.targetGain);
        if (equalize(&eq, 1, 0, eq.targetGain) != 0)
          return 1;
        if (j > 24000) {
          a += s * s;
          b += y * y;
        }
      }
      double ratio = b / a / (pow(10., db / 10.) * eq.targetGain * eq.targetGain);
      if (!(ratio > 0.98 && ratio < 1.02))
        return 2;
    }
  }
  float meter[]={.5f,-.5f,.25f,-.25f};
  if(sampledAudioLevel(meter,sizeof(meter),2,2)!=.375)return 7;
  if(sampledAudioLevel(meter,1,2,2)!=0)return 8;
  float loud[]={2.f,-2.f},silence[]={0,0};
  if(sampledAudioLevel(loud,sizeof(loud),2,1)!=1||sampledAudioLevel(silence,sizeof(silence),2,1)!=0)return 9;
  // A non-finite frame cannot poison following real PCM; overload is bounded
  // without flattening every peak to the same value.
  EQ guard={.rate=48000};configure(&guard,1,1);block(&guard,64);
  if(equalize(&guard,0,NAN,1)!=0 || !isfinite(equalize(&guard,0,.2f,1)))return 40;
  float hot=equalize(&guard,0,1.2f,1),hotter=equalize(&guard,0,1.5f,1);
  if(!(hot>.98f&&hot<hotter&&hotter<1))return 41;
  int rc=balancedTest();return rc?rc:transitionTest();
}
