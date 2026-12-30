#pragma once
/* Keep prior intent independent of AVPlayer.rate: iOS can set rate to zero
 * before sending its interruption notification. Epoch pins the same recording. */
typedef struct {int active,resume,retryPending;long epoch,retryEpoch;double foregroundDeadline,retryAt,retryUntil;} AudioInterruption;
static inline int audioInterruptionBegin(AudioInterruption *state,int intended,int hasTrack,long epoch){
  if(state->active)return 0;
  *state=(AudioInterruption){.active=1,.resume=!!intended&&!!hasTrack,.epoch=epoch};return 1;
}
static inline void audioInterruptionCancelResume(AudioInterruption *state){state->resume=0;state->retryPending=0;}
static inline void audioInterruptionClear(AudioInterruption *state){*state=(AudioInterruption){0};}
static inline int audioInterruptionEnd(AudioInterruption *state,int shouldResume,long epoch,int playable){
  int resume=state->active&&state->resume&&shouldResume&&state->epoch==epoch&&playable;
  audioInterruptionClear(state);return resume;
}
/* A valid ShouldResume can race the other audio app releasing its session.
 * Retry only once, shortly afterwards, for the same recording and intent. */
static inline void audioInterruptionScheduleRetry(AudioInterruption *state,long epoch,double now){
  if(state->active)return;
  state->retryPending=1;state->retryEpoch=epoch;state->retryAt=now+.65;state->retryUntil=now+3;
}
static inline int audioInterruptionTakeRetry(AudioInterruption *state,long epoch,int playable,double now){
  if(!state->retryPending)return 0;
  if(state->active||state->retryEpoch!=epoch||!playable||now>state->retryUntil){state->retryPending=0;return 0;}
  if(now<state->retryAt)return 0;
  state->retryPending=0;return 1;
}
/* An end notification isn't guaranteed. Give the OS a short foreground grace
 * period, then allow an explicit Play without granting automatic resume. */
static inline void audioInterruptionForeground(AudioInterruption *state,double now){
  if(state->active)state->foregroundDeadline=now+1.25;
}
static inline void audioInterruptionInactive(AudioInterruption *state){state->foregroundDeadline=0;}
static inline int audioInterruptionRecover(AudioInterruption *state,int foreground,double now){
  if(!state->active||!foreground||state->foregroundDeadline<=0||now<state->foregroundDeadline)return 0;
  audioInterruptionClear(state);return 1;
}
/* A missing begin or a rejected play can leave intent true and AVPlayer paused.
 * Do not turn normal buffering into a pause; wait for stable actual Paused. */
static inline int audioUnexpectedPause(double *since,int intended,int ready,int paused,double now){
  if(!intended||!ready||!paused){*since=0;return 0;}
  if(*since<=0){*since=now;return 0;}
  return now-*since>=1.5;
}
