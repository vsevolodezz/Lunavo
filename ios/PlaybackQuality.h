#pragma once
/* Lossless is preferred for unset preferences. A user-selected HQ stays HQ. */
static inline int playbackLosslessPreference(int hasPreference,int value){return hasPreference?!!value:1;}
typedef struct {const char *quality,*codecs;} PlaybackQuality;
static inline PlaybackQuality playbackQuality(int lossless){
  return lossless?(PlaybackQuality){"lossless","flac,aac-mp4,aac,mp3"}:
                  (PlaybackQuality){"hq","aac-mp4,aac,mp3"};
}
static inline int playbackRetryHQ(int lossless,int hasURL){return lossless&&!hasURL;}
