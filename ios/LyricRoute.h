#pragma once
enum LyricMode { Automatic, LRCLibOnly, NetEaseOnly, YandexOnly };
static int allowYandex(int replacement, int mode) {
  return !replacement && (mode == Automatic || mode == YandexOnly);
}
static inline int lyricTimingMatches(int alternateText,int alternateAudio){
  return !!alternateText==!!alternateAudio;
}
static int validStamp(const unsigned short *s, unsigned n, int seconds) {
  if (!n || n > 8)
    return 0;
  int dot = 0;
  for (unsigned i = 0; i < n; i++) {
    if (seconds && s[i] == '.' && i && i + 1 < n && !dot)
      dot = 1;
    else if (s[i] < '0' || s[i] > '9')
      return 0;
  }
  return 1;
}

/* UI reports only the result of the complete automatic lookup, never intermediate misses. */
typedef enum { LyricIdle, LyricSearching, LyricMissing, LyricOffline, LyricFound } LyricViewState;
static inline LyricViewState lyricsViewState(LyricViewState state,int hasLines,int resolving){
  if(hasLines)return LyricFound;
  if(resolving||state==LyricSearching)return LyricSearching;
  return state==LyricFound?LyricMissing:state;
}
static inline int lyricCanRetry(LyricViewState state,int hasPlayer,int offline){
  return state==LyricMissing&&hasPlayer&&!offline;
}

/* Only a same-track, unchanged lyric view retains the scroll and manual-follow delay. */
static inline int sameLyricContent(long renderedEpoch,long currentEpoch,int sameLines,int sameTimes){
  return renderedEpoch==currentEpoch&&sameLines&&sameTimes;
}
static inline double lyricsFollowDeadline(double previous,double now,int dragging){
  return dragging?now+4:previous>now?previous:0;
}
