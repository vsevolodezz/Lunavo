#include "ListeningClock.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
int main(void){
  ListeningClock c={0};
  assert(!listeningSample(&c,0,100,180,0,0)); // selected, not played
  assert(!listeningSample(&c,80,105,180,0,0)); // seek while paused
  assert(!listeningSample(&c,80,106,180,1,0)); // first playing sample
  assert(listeningSample(&c,80.25,106.25,180,1,0)&&c.started&&c.start==80&&c.total==.25);
  assert(!listeningSample(&c,80.25,107,180,1,0)); // buffer
  assert(!listeningSample(&c,80.25,108,180,0,0));
  assert(!listeningSample(&c,80.25,120,180,1,0)); // resumed, same episode
  assert(listeningSample(&c,80.5,120.25,180,1,0));
  listeningDiscontinuity(&c);
  assert(!listeningSample(&c,120,120.5,180,1,0));
  assert(listeningSample(&c,120.25,120.75,180,1,0)&&c.total==.75);
  assert(!listeningSample(&c,150,121,180,1,0)); // unexpected jump not played
  assert(!listeningSample(&c,149,121.25,180,1,0)); // backwards seek
  for(int i=1;i<=120;i++)assert(listeningSample(&c,149+i*.25,121.25+i*.25,180,1,0));
  assert(listeningProgressDue(&c,180,0));c.lastReport=c.total;
  assert(!listeningProgressDue(&c,180,1));
  assert(listeningSample(&c,179.5,151.75,180,1,0));
  assert(listeningProgressDue(&c,180,1));
  assert(listeningSample(&c,180,152.25,180,0,1)&&c.end==180&&c.total<32);
  // Position jumping to the end and selection alone cannot trigger halfway.
  ListeningClock shortSong={.started=1,.total=4.99,.end=9.9};
  assert(!listeningProgressDue(&shortSong,10,0));
  shortSong.total=5;assert(listeningProgressDue(&shortSong,10,0));
  shortSong.lastReport=5;shortSong.total=5.1;assert(!listeningProgressDue(&shortSong,10,0));
  shortSong.total=35;assert(listeningProgressDue(&shortSong,10,0));
  assert(!listeningProgressDue(&shortSong,NAN,0));
  ListeningClock empty={0};assert(!listeningSample(&empty,NAN,0,180,1,0));assert(!empty.started);
  assert(!strcmp(listeningEndReason(ListeningNatural),"finish")&&!strcmp(listeningRotorEndReason(ListeningNatural),"trackFinished"));
  assert(!strcmp(listeningEndReason(ListeningSkip),"skip")&&!strcmp(listeningRotorEndReason(ListeningSkip),"skip"));
  assert(!strcmp(listeningEndReason(ListeningBack),"back_skip")&&!strcmp(listeningRotorEndReason(ListeningBack),"skip"));
  assert(listeningSource(1,0,0)==ListeningSourceNone&&listeningSource(0,1,1)==ListeningSourceNone);
  assert(listeningSource(0,0,1)==ListeningSourceReplacement&&listeningSource(0,0,0)==ListeningSourceCatalog);
  assert(listeningReadbackState(-1,1)==2&&listeningReadbackState(1,1)==2&&listeningReadbackState(1,2)==1&&listeningReadbackState(0,0)==3);
  HistoryRefreshClock refresh={0};
  assert(!historyRefreshDue(&refresh,0,0,100,0)); // off screen/background
  assert(!historyRefreshDue(&refresh,1,1,100,0)); // another load busy
  assert(historyRefreshDue(&refresh,1,0,100,0));historyRefreshBegin(&refresh,0);
  assert(!historyRefreshDue(&refresh,1,0,160,1)); // slow request, ACK during load
  historyRefreshComplete(&refresh,162);
  assert(!historyRefreshDue(&refresh,1,0,163,3)); // coalesce + debounce
  assert(historyRefreshDue(&refresh,1,0,164,3));historyRefreshBegin(&refresh,3);
  historyRefreshComplete(&refresh,166);
  assert(!historyRefreshDue(&refresh,1,0,195.99,3));
  assert(historyRefreshDue(&refresh,1,0,196,3)); // periodic 30 sec
  assert(!historyRefreshDue(&refresh,0,0,200,4));
  historyRefreshReset(&refresh); // navigation or session reset
  assert(!historyRefreshDue(&refresh,0,0,210,10));
  assert(historyRefreshDue(&refresh,1,0,210,10));historyRefreshBegin(&refresh,10);
  historyRefreshComplete(&refresh,211);
  assert(!historyRefreshDue(&refresh,1,0,212,10));
  assert(!historyRefreshDue(&refresh,1,0,NAN,10));
  puts("Listening clock, source, readback and history refresh: PASS");return 0;
}
