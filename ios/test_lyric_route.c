#include "LyricRoute.h"
int main(void) {
  for(int mode=Automatic; mode<=YandexOnly; mode++){
    if(allowYandex(1,mode)) return 1;
    if(allowYandex(0,mode)!=(mode==Automatic || mode==YandexOnly)) return 2;
  }
  unsigned short sec[]={'0','5','.','1','2'};
  unsigned short fake[]={'a','r'};
  unsigned short bad[]={'1','.','.','2'};
  if(!validStamp(sec,5,1) || validStamp(sec,5,0) || validStamp(fake,2,0) ||
     validStamp(bad,4,1) || validStamp(sec,0,1)) return 3;
  if(!lyricTimingMatches(0,0)||!lyricTimingMatches(1,1)||
     lyricTimingMatches(0,1)||lyricTimingMatches(1,0))return 4;
  if(lyricsViewState(LyricMissing,0,1)!=LyricSearching ||
     lyricsViewState(LyricSearching,1,1)!=LyricFound ||
     lyricsViewState(LyricSearching,0,0)!=LyricSearching ||
     lyricsViewState(LyricMissing,0,0)!=LyricMissing ||
     lyricsViewState(LyricOffline,0,0)!=LyricOffline ||
     lyricsViewState(LyricIdle,0,0)!=LyricIdle) return 5;
  if(!lyricCanRetry(LyricMissing,1,0) || lyricCanRetry(LyricSearching,1,0) ||
     lyricCanRetry(LyricFound,1,0) || lyricCanRetry(LyricOffline,1,1) ||
     lyricCanRetry(LyricMissing,0,0) || lyricCanRetry(LyricMissing,1,1)) return 6;
  if(!sameLyricContent(1,1,1,1)||sameLyricContent(1,2,1,1)||sameLyricContent(1,1,0,1)||sameLyricContent(1,1,1,0))return 7;
  if(lyricsFollowDeadline(12,10,0)!=12||lyricsFollowDeadline(8,10,0)!=0||lyricsFollowDeadline(0,10,1)!=14)return 8;
  return 0;
}
