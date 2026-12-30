#include "WaveHistory.h"
#include "TrackMenu.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(void) {
  WaveHistory h={0};
  assert(waveHistoryRemember(&h,"100:42"));
  assert(waveHistoryContains(&h,"100"));
  assert(waveHistoryContains(&h,"100:99"));
  assert(!waveHistoryContains(&h,"1001:42"));
  assert(!waveHistoryRemember(&h,"100:"));
  assert(!waveHistoryRemember(&h,"100:x"));
  assert(!waveHistoryRemember(&h,""));
  assert(!waveHistoryRemember(&h,NULL));
  assert(h.count==1 && !strcmp(h.ids[0],"100:42"));
  assert(waveHistoryRemember(&h,"100:12"));
  assert(h.count==1 && !strcmp(h.ids[0],"100:12"));
  for(unsigned i=0;i<60;i++){
    char id[30];snprintf(id,sizeof id,"%u:42",i+200);
    assert(waveHistoryRemember(&h,id));
  }
  assert(h.count==WaveHistoryLimit && !waveHistoryContains(&h,"100"));
  assert(waveHistoryContains(&h,"200:99"));
  assert(!strcmp(h.ids[0],"200:42")&&!strcmp(h.ids[59],"259:42"));
  assert(waveHistoryRemember(&h,"200:42"));
  assert(h.count==WaveHistoryLimit&&!strcmp(h.ids[0],"201:42")&&!strcmp(h.ids[59],"200:42"));
  // A simulated next batch repeats the prior last song and two album versions.
  const char *batch[]={"200:43","260:10","260:11","261:10","259:42"};
  unsigned accepted=0;
  for(unsigned i=0;i<sizeof batch/sizeof *batch;i++){
    if(waveHistoryContains(&h,batch[i]))continue;
    assert(waveHistoryRemember(&h,batch[i]));accepted++;
  }
  assert(accepted==2 && !strcmp(h.ids[59],"261:10"));
  assert(effectiveTrackRepeat(RepeatAll,1)==RepeatOff);
  assert(effectiveTrackRepeat(RepeatOne,1)==RepeatOne);
  assert(effectiveTrackRepeat(RepeatAll,0)==RepeatAll);
  assert(cycleTrackRepeatForContext(RepeatOff,1)==RepeatOne);
  assert(cycleTrackRepeatForContext(RepeatOne,1)==RepeatOff);
  assert(cycleTrackRepeatForContext(RepeatOff,0)==RepeatAll);
  h=(WaveHistory){0}; // no cross-account exclusions.
  assert(!waveHistoryContains(&h,"261"));
  puts("Wave history: OK");
  return 0;
}
