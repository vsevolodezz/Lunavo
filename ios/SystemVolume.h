#pragma once
/* The OS control is the only ongoing user volume setting. Keep an explicitly
 * persisted legacy app gain only until the user acknowledges the migration. */
static inline double systemVolumeLegacyGain(int migrated,int hasPrior,double prior){
  if(migrated||!hasPrior)return 1;
  if(!(prior>=0))return 0;
  return prior>1?1:prior;
}
static inline int systemVolumeNoticeRequired(double legacyGain,int shown){return legacyGain<1&&!shown;}
/* AVPlayer volume now represents only the temporary migration gain and the
 * relative crossfade; system output is applied once by iOS itself. */
static inline double systemVolumeMixGain(double legacyGain,double fade){
  if(!(fade>=0))fade=0;
  if(fade>1)fade=1;
  return legacyGain*fade;
}
typedef struct {double x,width,height;} SystemVolumeLayout;
static inline SystemVolumeLayout systemVolumeLayout(double bodyWidth){
  return (SystemVolumeLayout){32,bodyWidth>32?bodyWidth-32:0,44};
}
