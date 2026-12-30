#include "PlaybackQuality.h"
#include "AudioInterruption.h"
#include <assert.h>
#include <string.h>
int main(void){
  assert(playbackLosslessPreference(0,0)&&playbackLosslessPreference(0,1));
  assert(!playbackLosslessPreference(1,0)&&playbackLosslessPreference(1,1));
  PlaybackQuality preferred=playbackQuality(playbackLosslessPreference(0,0));
  assert(!strcmp(preferred.quality,"lossless")&&!strcmp(preferred.codecs,"flac,aac-mp4,aac,mp3"));
  PlaybackQuality alternative=playbackQuality(playbackLosslessPreference(1,0));
  assert(!strcmp(alternative.quality,"hq")&&!strcmp(alternative.codecs,"aac-mp4,aac,mp3"));
  assert(playbackRetryHQ(1,0)&&!playbackRetryHQ(1,1)&&!playbackRetryHQ(0,0)&&!playbackRetryHQ(0,1));
  AudioInterruption call={0};
  assert(audioInterruptionBegin(&call,1,1,17)&&call.active&&call.resume);
  assert(!audioInterruptionBegin(&call,0,1,18)&&call.epoch==17&&call.resume); // Duplicate begin.
  assert(audioInterruptionEnd(&call,1,17,1)&&!call.active&&!call.resume);
  assert(!audioInterruptionEnd(&call,1,17,1)); // Duplicate end cannot start playback.
  audioInterruptionBegin(&call,0,1,17);assert(!audioInterruptionEnd(&call,1,17,1));
  audioInterruptionBegin(&call,1,1,17);assert(!audioInterruptionEnd(&call,0,17,1)&&!call.active);
  audioInterruptionBegin(&call,1,1,17);audioInterruptionCancelResume(&call);assert(!audioInterruptionEnd(&call,1,17,1));
  audioInterruptionBegin(&call,1,1,17);assert(!audioInterruptionEnd(&call,1,18,1)); // Skip/logout/revocation.
  audioInterruptionBegin(&call,1,1,17);assert(!audioInterruptionEnd(&call,1,17,0)); // No ready or pending track.
  audioInterruptionBegin(&call,1,0,17);assert(!audioInterruptionEnd(&call,1,17,1));
  audioInterruptionBegin(&call,1,1,17);audioInterruptionForeground(&call,10);
  assert(!audioInterruptionRecover(&call,1,11)&&call.active);
  assert(!audioInterruptionRecover(&call,0,12)&&call.active);
  assert(audioInterruptionRecover(&call,1,12)&&!call.active&&!audioInterruptionEnd(&call,1,17,1));
  audioInterruptionBegin(&call,1,1,17);audioInterruptionForeground(&call,20);audioInterruptionInactive(&call);
  assert(!audioInterruptionRecover(&call,1,25));audioInterruptionClear(&call);assert(!call.active);
  // An eligible end consumes the resume intent even if reactivation fails; explicit Play remains available.
  audioInterruptionBegin(&call,1,1,17);assert(audioInterruptionEnd(&call,1,17,1)&&!call.active&&!call.resume);
  // A transient activation failure after ShouldResume gets exactly one retry.
  audioInterruptionScheduleRetry(&call,17,100);
  assert(!audioInterruptionTakeRetry(&call,17,1,100.5));
  assert(audioInterruptionTakeRetry(&call,17,1,100.7)&&!audioInterruptionTakeRetry(&call,17,1,101));
  audioInterruptionScheduleRetry(&call,17,100);audioInterruptionCancelResume(&call);assert(!audioInterruptionTakeRetry(&call,17,1,101));
  audioInterruptionScheduleRetry(&call,17,100);assert(!audioInterruptionTakeRetry(&call,18,1,101));
  audioInterruptionScheduleRetry(&call,17,100);assert(!audioInterruptionTakeRetry(&call,17,0,101));
  audioInterruptionScheduleRetry(&call,17,100);assert(!audioInterruptionTakeRetry(&call,17,1,104));
  audioInterruptionScheduleRetry(&call,17,100);audioInterruptionBegin(&call,0,1,17);assert(!audioInterruptionTakeRetry(&call,17,1,101));audioInterruptionClear(&call);
  double since=0;assert(!audioUnexpectedPause(&since,1,1,1,100));assert(!audioUnexpectedPause(&since,1,1,1,101));
  assert(audioUnexpectedPause(&since,1,1,1,102));assert(!audioUnexpectedPause(&since,1,1,0,103)&&since==0); // Buffering/playing.
  assert(!audioUnexpectedPause(&since,0,1,1,104)&&!audioUnexpectedPause(&since,1,0,1,104));
  return 0;
}
