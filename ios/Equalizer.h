#pragma once
extern double sin(double), cos(double), pow(double, double), sqrt(double);
#define LUNAVO_BALANCED_BASS {2, 4, 3, 0, -1, 0, 0, 0, 0, 0}
static inline int migrateLegacyBass(int bands[10], unsigned present, int migrated) {
  const int old[10] = {6, 5, 4, 2, 0, -1, 0, 0, 1, 1};
  const int updated[10] = LUNAVO_BALANCED_BASS;
  if (migrated || present != 0x3ff) return 0;
  for (int i = 0; i < 10; i++) if (bands[i] != old[i]) return 0;
  for (int i = 0; i < 10; i++) bands[i] = updated[i];
  return 1;
}
static const int centers[10] = {31,   63,   125,  250,  500,
                                1000, 2000, 4000, 8000, 16000};
typedef struct {
  double a1, a2, b0, b1, b2, x[2], y[2];
} Band;
typedef struct {
  Band filters[10];
  double rate;
  int gains[10];
  int active;
  double targetGain, blockGainStart, blockGainEnd;
} EQ;
static inline int eqClampGain(int db) { return db < -12 ? -12 : db > 12 ? 12 : db; }
static inline int eqSliderGain(double value) {
  if (value!=value) value=.5;
  if (value<0) value=0;
  if (value>1) value=1;
  return eqClampGain((int)(value*24+.5)-12);
}
static inline double eqSliderPosition(int db) { return (eqClampGain(db)+12)/24.; }
static inline int effectiveEQGain(double rate,unsigned index,int db) {
  return centers[index]>=rate*.49?0:eqClampGain(db);
}
static int configure(EQ *eq, unsigned index, int db) {
  if (index >= 10 || !(eq->rate > 0))
    return 0;
  db=effectiveEQGain(eq->rate,index,db);
  if (eq->gains[index] == db) return 0;
  eq->gains[index] = db;
  Band *b = &eq->filters[index];
  double angle = 6.283185307179586 * centers[index] / eq->rate;
  double alpha = sin(angle) / 2.8, g = pow(10., db / 40.), a0 = 1 + alpha / g;
  *b = (Band){.a1 = -2 * cos(angle) / a0,
              .a2 = (1 - alpha / g) / a0,
              .b0 = (1 + alpha * g) / a0,
              .b1 = -2 * cos(angle) / a0,
              .b2 = (1 - alpha * g) / a0};
  return 1;
}

/* Estimate the cascade, not just the largest slider: neighboring boosts add. */
static inline double responsePower(const EQ *eq, double hz) {
  double angle = 6.283185307179586 * hz / eq->rate;
  double c = cos(angle), s = sin(angle), c2 = 2*c*c-1, s2 = 2*s*c;
  double power = 1;
  for (int i = 0; i < 10; i++) {
    if (!eq->gains[i]) continue;
    const Band *b = &eq->filters[i];
    double nr = b->b0 + b->b1*c + b->b2*c2, ni = b->b1*s + b->b2*s2;
    double dr = 1 + b->a1*c + b->a2*c2, di = b->a1*s + b->a2*s2;
    double denominator = dr*dr+di*di;
    if (!(denominator > 0)) return -1;
    power *= (nr*nr+ni*ni)/denominator;
  }
  return power;
}
static inline void updateHeadroom(EQ *eq) {
  int positive = 0;
  eq->active = 0;
  eq->targetGain = 1;
  for (int i = 0; i < 10; i++) {
    eq->active |= eq->gains[i] != 0;
    if (eq->gains[i] > 0) positive += eq->gains[i];
  }
  if (!positive) return;
  // 256 logarithmic samples plus each active center capture overlapping peaks.
  double high = eq->rate*.5, hz = 15, peak = 1;
  double step = pow(high/hz, 1./255);
  for (int i = 0; i < 266; i++) {
    double f;
    if (i < 256) { f=hz; hz*=step; }
    else { if (!eq->gains[i-256]) continue; f=centers[i-256]; }
    double power = responsePower(eq,f);
    if (!(power >= 0 && power <= 1e14)) { // conservative fallback if coefficients are invalid
      eq->targetGain=pow(10.,-(positive+.3)/20.);
      return;
    }
    if (power > peak) peak = power;
  }
  eq->targetGain = 1./(sqrt(peak)*1.035142166679344); // 0.3 dB margin
}

/* All channels in a tap buffer share the same ramp. Attenuate immediately,
   then release toward a higher target over about 40 ms, never above unity. */
static inline void beginEQBlock(EQ *eq, long frames) {
  if (!eq->active) { eq->blockGainStart=eq->blockGainEnd=1; return; }
  double previous=eq->blockGainEnd;
  if (!(previous>0 && previous<=1)) previous=1;
  double start=previous < eq->targetGain ? previous : eq->targetGain;
  double fade=frames/(eq->rate*.04);
  if (fade>1) fade=1;
  eq->blockGainStart=start;
  eq->blockGainEnd=start+(eq->targetGain-start)*fade;
}
static float equalize(EQ *eq, unsigned ch, float sample, double preamp) {
  if (ch >= 2 || !eq->active)
    return sample;
  if (!__builtin_isfinite(sample)) return 0; // Do not poison recursive filter history.
  double x = sample;
  for (int i = 0; i < 10; i++) {
    if (!eq->gains[i])
      continue;
    Band *b = &eq->filters[i];
    double out = b->b0 * x + b->x[ch];
    b->x[ch] = b->b1 * x - b->a1 * out + b->y[ch];
    b->y[ch] = b->b2 * x - b->a2 * out;
    x = out;
  }
  x *= preamp;
  // Only transient peaks reach the soft knee after cascade compensation.
  double magnitude = x < 0 ? -x : x;
  if (magnitude > .98) {
    double excess = magnitude - .98;
    magnitude = .98 + .02 * (excess / (excess + .02));
    x = x < 0 ? -magnitude : magnitude;
  }
  return (float)x;
}

static inline int validEQSamples(unsigned channel,unsigned channels,const float *data,unsigned bytes,long frames) {
  return data&&frames>0&&channels&&channels<=2&&channel<=2-channels&&
         frames<=bytes/(sizeof(float)*channels);
}
static int processSamples(EQ *eq, unsigned channel, unsigned channels,
                          float *data, unsigned bytes, long frames) {
  if (!eq || !validEQSamples(channel,channels,data,bytes,frames))return 0;
  if (!eq->active) return 1;
  double gain=eq->blockGainStart, step=(eq->blockGainEnd-gain)/frames;
  for (long j = 0; j < frames; j++, gain+=step)
    for (unsigned k = 0; k < channels; k++)
      data[j * channels + k] =
          equalize(eq, channel + k, data[j * channels + k],gain);
  return 1;
}

/* Slider edits used to replace a live biquad's history at each dB step.
   Crossfade whole cascades instead; a new request waits for the current 40ms
   fade to finish, so fast drags do not restart the fade or create clicks. */
typedef struct {
  EQ current, next;
  long length, position;
  int meterEpoch;
} EQTransition;
static inline void prepareEQTransition(EQTransition *state,const int gains[10],long frames) {
  if (!state->length) {
    int changed=0;
    for(unsigned i=0;i<10;i++)changed|=state->current.gains[i]!=effectiveEQGain(state->current.rate,i,gains[i]);
    if (changed) {
      EQ candidate=state->current;
      for(unsigned i=0;i<10;i++)configure(&candidate,i,gains[i]);
      updateHeadroom(&candidate);
      state->next=candidate;
      state->length=(long)(candidate.rate*.04+.5);
      if(state->length<1)state->length=1;
      state->position=0;
    }
  }
  beginEQBlock(&state->current,frames);
  if(state->length)beginEQBlock(&state->next,frames);
}
static inline int processEQTransition(EQTransition *state,unsigned channel,unsigned channels,
                                      float *data,unsigned bytes,long frames) {
  if(!state||!validEQSamples(channel,channels,data,bytes,frames))return 0;
  if(!state->length)return processSamples(&state->current,channel,channels,data,bytes,frames);
  EQ *old=&state->current,*next=&state->next;
  double oldGain=old->blockGainStart,newGain=next->blockGainStart;
  double oldStep=(old->blockGainEnd-oldGain)/frames,newStep=(next->blockGainEnd-newGain)/frames;
  for(long j=0;j<frames;j++,oldGain+=oldStep,newGain+=newStep){
    double p=(double)(state->position+j)/state->length;
    if(p>1)p=1;
    p=p*p*(3-2*p);
    for(unsigned k=0;k<channels;k++){
      float sample=data[j*channels+k];
      float b=equalize(next,channel+k,sample,newGain);
      if(p<1){float a=equalize(old,channel+k,sample,oldGain);b=(float)(a+(b-a)*p);}
      data[j*channels+k]=b;
    }
  }
  return 1;
}
static inline void finishEQTransition(EQTransition *state,long frames) {
  if(!state->length)return;
  state->position+=frames;
  if(state->position>=state->length){state->current=state->next;state->length=state->position=0;}
}

/* Bounded mean absolute PCM level for the optional visual meter only. */
static inline double sampledAudioLevel(const float *data,unsigned bytes,long frames,unsigned channels){
  if(!data||frames<=0||!channels||channels>2||frames>bytes/(sizeof(float)*channels))return 0;
  unsigned long n=(unsigned long)frames*channels,step=n/128+1,count=0;
  double sum=0;
  for(unsigned long i=0;i<n;i+=step){double v=data[i];if(v!=v)continue;if(v<0)v=-v;if(v>1)v=1;sum+=v;count++;}
  return count?sum/count:0;
}
