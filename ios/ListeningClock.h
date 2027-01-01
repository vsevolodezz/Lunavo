#pragma once
/* Count advancing media, not wall time, selection, buffering or a seek target. */
typedef struct {
  double total,start,end,lastPosition,lastWall,lastReport;
  int anchored,playing,started;
} ListeningClock;
static inline void listeningDiscontinuity(ListeningClock *c){c->anchored=0;c->playing=0;}
static inline int listeningSample(ListeningClock *c,double position,double wall,double duration,int playing,int finishing){
  if(!(duration>0&&duration<86400&&position>=0&&position<=duration+.5&&wall>=0&&wall<1e12)){listeningDiscontinuity(c);return 0;}
  if(position>duration)position=duration;
  double delta=position-c->lastPosition,elapsed=wall-c->lastWall;
  int added=c->anchored&&c->playing&&(playing||finishing)&&elapsed>0&&elapsed<=30&&delta>0&&delta<=elapsed*1.25+.075;
  if(added){if(!c->started){c->started=1;c->start=c->lastPosition;}c->total+=delta;c->end=position;}
  else if(c->started)c->end=position;
  c->anchored=1;c->playing=playing;c->lastPosition=position;c->lastWall=wall;
  return added;
}
/* The 30 s heartbeat is a client cadence. Also send one honest observation
 * when actual playback, not the seek position, crosses half the duration. */
static inline int listeningProgressDue(const ListeningClock *c,double duration,int flush){
  if(!c->started||!(duration>0&&duration<86400)||!(c->total>c->lastReport))return 0;
  const double half=duration*.5;
  return (c->lastReport<half&&c->total>=half)||c->total-c->lastReport>=(flush?.25:30.);
}

/* Automatic completion (including scheduled crossfade) must never be treated
 * as a user skip by the recommendation service. */
typedef enum { ListeningNatural,ListeningSkip,ListeningBack,ListeningOther } ListeningEnd;
static inline const char *listeningEndReason(ListeningEnd end){return end==ListeningNatural?"finish":end==ListeningSkip?"skip":end==ListeningBack?"back_skip":"other_track";}
static inline const char *listeningRotorEndReason(ListeningEnd end){return end==ListeningNatural?"trackFinished":"skip";}

/* A replacement may inform only local recent-ID exclusion, never a catalogue report. */
typedef enum { ListeningSourceNone,ListeningSourceCatalog,ListeningSourceReplacement } ListeningSource;
static inline ListeningSource listeningSource(int privateRoom,int local,int replacement){
  return privateRoom||local?ListeningSourceNone:replacement?ListeningSourceReplacement:ListeningSourceCatalog;
}
static inline int listeningReadbackState(long baseline,unsigned current){return current?(baseline>=0&&current>(unsigned)baseline?1:2):3;}


// Single-flight read-only history refresh. The next request waits for the
// previous request (including metadata hydration) to finish. ACK revisions
// coalesce; polling never catches up with missed intervals after suspension.
typedef struct {
  double finishedAt;
  unsigned long revision;
  int started,inFlight;
} HistoryRefreshClock;
static inline void historyRefreshReset(HistoryRefreshClock *c){*c=(HistoryRefreshClock){0};}
static inline int historyRefreshDue(const HistoryRefreshClock *c,int active,int busy,double now,unsigned long revision){
  if(!active||busy||c->inFlight||!(now>=0&&now<1e12))return 0;
  if(!c->started)return 1;
  double since=now-c->finishedAt;
  return since>=30.||(revision!=c->revision&&since>=2.);
}
static inline void historyRefreshBegin(HistoryRefreshClock *c,unsigned long revision){
  c->started=1;c->inFlight=1;c->revision=revision;
}
static inline void historyRefreshComplete(HistoryRefreshClock *c,double now){
  if(c->inFlight){c->inFlight=0;c->finishedAt=now;}
}
