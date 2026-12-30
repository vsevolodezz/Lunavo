#import "Equalizer.h"
#import "Platform.h"
#ifdef WITH_APPLE_SDK
#import <MediaToolbox/MediaToolbox.h>
#else
typedef signed int OSStatus;
typedef long CMItemCount;
typedef unsigned int MTAudioProcessingTapFlags;
typedef struct OpaqueMTAudioProcessingTap *MTAudioProcessingTapRef;
typedef struct {
  double mSampleRate;
  unsigned mFormatID, mFormatFlags, mBytesPerPacket, mFramesPerPacket,
      mBytesPerFrame, mChannelsPerFrame, mBitsPerChannel, mReserved;
} AudioStreamBasicDescription;
typedef struct {
  unsigned mNumberChannels, mDataByteSize;
  void *mData;
} AudioBuffer;
typedef struct {
  unsigned mNumberBuffers;
  AudioBuffer mBuffers[1];
} AudioBufferList;
// MediaToolbox uses four-byte packing even on arm64.
#pragma pack(push, 4)
typedef struct {
  int version;
  void *clientInfo;
  void (*init)(MTAudioProcessingTapRef, void *, void **);
  void (*finalize)(MTAudioProcessingTapRef);
  void (*prepare)(MTAudioProcessingTapRef, CMItemCount,
                  const AudioStreamBasicDescription *);
  void (*unprepare)(MTAudioProcessingTapRef);
  void (*process)(MTAudioProcessingTapRef, CMItemCount,
                  MTAudioProcessingTapFlags, AudioBufferList *, CMItemCount *,
                  MTAudioProcessingTapFlags *);
} MTAudioProcessingTapCallbacks;
#pragma pack(pop)
extern OSStatus
MTAudioProcessingTapCreate(void *, const MTAudioProcessingTapCallbacks *,
                           unsigned, MTAudioProcessingTapRef *);
extern OSStatus MTAudioProcessingTapGetSourceAudio(MTAudioProcessingTapRef,
                                                   CMItemCount,
                                                   AudioBufferList *,
                                                   MTAudioProcessingTapFlags *,
                                                   void *, CMItemCount *);
extern void *MTAudioProcessingTapGetStorage(MTAudioProcessingTapRef);
extern void CFRelease(CFTypeRef);
extern void *calloc(unsigned long, unsigned long);
extern void free(void *);
@interface AVAsset : NSObject
- (void)loadTracksWithMediaType:(NSString *)mediaType
              completionHandler:(void (^)(NSArray *, NSError *))handler;
@end
@interface AVMutableAudioMixInputParameters : NSObject
+ (instancetype)audioMixInputParametersWithTrack:(id)t;
@property MTAudioProcessingTapRef audioTapProcessor;
@end
@interface AVMutableAudioMix : NSObject
+ (instancetype)audioMix;
@property(copy) NSArray *inputParameters;
@end
@interface AVPlayerItem (Mix)
@property(readonly) AVAsset *asset;
@property(copy) AVMutableAudioMix *audioMix;
@end
#endif
_Static_assert(sizeof(MTAudioProcessingTapCallbacks) == 52 &&
               __builtin_offsetof(MTAudioProcessingTapCallbacks, init) == 12 &&
               __builtin_offsetof(MTAudioProcessingTapCallbacks, process) == 44,
               "Unexpected MediaToolbox arm64 tap ABI");
static _Atomic(int) levels[10], eqEnabled, visualMeterGeneration, visualMeterLevel, visualMeterSerial, visualMeterEnabled;
static void initEQ(MTAudioProcessingTapRef tap, void *context, void **state) {
  *state = calloc(1, sizeof(EQTransition));
  if(*state)((EQTransition *)*state)->meterEpoch=(int)(long)context;
}
static void freeEQ(MTAudioProcessingTapRef tap) {
  free(MTAudioProcessingTapGetStorage(tap));
}
static void prepareEQ(MTAudioProcessingTapRef tap, CMItemCount count,
                      const AudioStreamBasicDescription *format) {
  EQTransition *state = MTAudioProcessingTapGetStorage(tap);
  if (!state || !format) return;
  int meterEpoch=state->meterEpoch;*state = (EQTransition){0};state->meterEpoch=meterEpoch;
  if (format->mFormatID == 0x6c70636d && (format->mFormatFlags & 1) &&
      format->mBitsPerChannel == 32 && format->mChannelsPerFrame <= 2)
    state->current.rate = format->mSampleRate;
}
static void processEQ(MTAudioProcessingTapRef tap, CMItemCount frames,
                      MTAudioProcessingTapFlags flags, AudioBufferList *buffers,
                      CMItemCount *produced,
                      MTAudioProcessingTapFlags *outFlags) {
  if (!produced || !outFlags || !buffers || frames <= 0)
    return;
  *produced = 0;
  if (MTAudioProcessingTapGetSourceAudio(tap, frames, buffers, outFlags, 0,
                                         produced) ||
      *produced <= 0 || *produced > frames)
    return;
  EQTransition *state = MTAudioProcessingTapGetStorage(tap);
  if (!state || !(state->current.rate>0) || !buffers->mNumberBuffers || buffers->mNumberBuffers > 2) return;
  unsigned channels=0;
  for(unsigned i=0;i<buffers->mNumberBuffers;i++){
    AudioBuffer *buf=&buffers->mBuffers[i];
    if(!validEQSamples(channels,buf->mNumberChannels,buf->mData,buf->mDataByteSize,*produced))return;
    channels+=buf->mNumberChannels;
  }
  int gains[10],enabled=eqEnabled;
  for(unsigned i=0;i<10;i++) gains[i]=enabled?levels[i]:0;
  if(visualMeterEnabled&&state->meterEpoch==visualMeterGeneration){
    double level=0;
    for(unsigned i=0;i<buffers->mNumberBuffers;i++){
      AudioBuffer *buf=&buffers->mBuffers[i];
      double value=sampledAudioLevel(buf->mData,buf->mDataByteSize,*produced,buf->mNumberChannels);
      if(value>level)level=value;
    }
    visualMeterLevel=(int)(level*1000+.5);visualMeterSerial++;
  }
  prepareEQTransition(state,gains,*produced);
  if(!state->length&&!state->current.active)return;
  unsigned channel = 0;
  for (unsigned i = 0; i < buffers->mNumberBuffers; i++) {
    AudioBuffer *buf = &buffers->mBuffers[i];
    unsigned n = buf->mNumberChannels;
    float *data = buf->mData;
    if (!processEQTransition(state, channel, n, data, buf->mDataByteSize, *produced))
      return;
    channel += n;
  }
  finishEQTransition(state,*produced);
}

// Only called for an unbound item, never for AVPlayer.currentItem.
static BOOL attachEQ(AVPlayerItem *item, id audioTrack) {
  if (!item || !audioTrack)
    return 0;
#ifdef WITH_APPLE_SDK
  MTAudioProcessingTapCallbacks callbacks = {0};
  volatile MTAudioProcessingTapCallbacks *fields = &callbacks;
  fields->clientInfo=(void *)(long)visualMeterGeneration;
  fields->init = initEQ;
  fields->finalize = freeEQ;
  fields->prepare = prepareEQ;
  fields->process = processEQ;
#else
  MTAudioProcessingTapCallbacks callbacks = {
      0, (void *)(long)visualMeterGeneration, initEQ, freeEQ, prepareEQ, 0, processEQ};
#endif
  MTAudioProcessingTapRef tap = 0;
  if (MTAudioProcessingTapCreate(0, &callbacks, 2, &tap) || !tap)
    return 0;
  BOOL attached = 0;
  @try {
    AVMutableAudioMixInputParameters *input = [AVMutableAudioMixInputParameters
        audioMixInputParametersWithTrack:audioTrack];
    AVMutableAudioMix *mix = [AVMutableAudioMix audioMix];
    if (input && mix) {
      input.audioTapProcessor = tap;
      mix.inputParameters = @[ input ];
      item.audioMix = mix;
      attached = item.audioMix != nil;
    }
  } @catch (id error) {
    attached = 0;
  } @finally {
    CFRelease(tap);
  }
  return attached;
}
