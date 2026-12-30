#pragma once

// Keep the most recent 60 canonical rotor IDs, matching Android/desktop's API window.
enum { WaveHistoryLimit=60, WaveIDLimit=50 };
typedef struct {
  char ids[WaveHistoryLimit][WaveIDLimit];
  unsigned count;
} WaveHistory;

static inline unsigned waveTrackKeyLength(const char *id) {
  unsigned n=0;
  if(id)while(id[n]>='0'&&id[n]<='9'&&n<24)n++;
  return n&&(!id[n]||id[n]==':')?n:0;
}
static inline int waveSameTrack(const char *a,const char *b) {
  unsigned n=waveTrackKeyLength(a);
  if(!n||n!=waveTrackKeyLength(b))return 0;
  for(unsigned i=0;i<n;i++)if(a[i]!=b[i])return 0;
  return 1;
}
static inline int waveHistoryContains(const WaveHistory *h,const char *id) {
  for(unsigned i=0;i<h->count;i++)if(waveSameTrack(h->ids[i],id))return 1;
  return 0;
}
static inline int waveHistoryRemember(WaveHistory *h,const char *id) {
  unsigned key=waveTrackKeyLength(id),length=key;
  if(!key)return 0;
  if(id[key]==':'){
    length++;
    unsigned albumStart=length;
    while(length<WaveIDLimit-1&&id[length]>='0'&&id[length]<='9')length++;
    if(length==albumStart||length-albumStart>24||id[length])return 0;
  }
  // Refresh recency for manual previous/repeat without adding a duplicate key.
  unsigned oldest=h->count;
  for(unsigned i=0;i<h->count;i++)if(waveSameTrack(h->ids[i],id)){oldest=i;break;}
  if(oldest==h->count&&h->count==WaveHistoryLimit)oldest=0;
  if(oldest<h->count){
    for(unsigned i=oldest;i+1<h->count;i++)
      for(unsigned j=0;j<WaveIDLimit;j++)h->ids[i][j]=h->ids[i+1][j];
    h->count--;
  }
  for(unsigned i=0;i<=length;i++)h->ids[h->count][i]=id[i];
  h->count++;
  return 1;
}
