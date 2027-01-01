#pragma once

typedef enum {
  MenuPlay=1, MenuNext, MenuRemoveQueue, MenuRepeat, MenuQueue,
  MenuSound, MenuSave, MenuCancelSave, MenuRemoveSaved, MenuLike,
  MenuPinWave, MenuTrackWave, MenuPlaylists, MenuTrack, MenuAlbum, MenuArtist,
  MenuBack, MenuNewPlaylist, MenuPlaylistItem, MenuArtistItem, MenuRetryPlaylists, MenuRetryArtists, MenuManagePlaylist, MenuOpenPlaylist, MenuConfirmDeletePlaylist, MenuDeletePlaylist, MenuRoomPlay, MenuRoomManage, MenuRoomCheck, MenuSimilarTracks, MenuSimilarArtists, MenuDislikeArtist
} TrackMenuAction;
typedef enum { RepeatOff, RepeatAll, RepeatOne } TrackRepeatMode;
static inline TrackRepeatMode trackRepeatMode(int storedMode,int legacyRepeat){
  return storedMode<0?(legacyRepeat?RepeatOne:RepeatOff):storedMode<=RepeatOne?(TrackRepeatMode)storedMode:RepeatOff;
}
static inline TrackRepeatMode cycleTrackRepeat(TrackRepeatMode mode){return (TrackRepeatMode)((mode+1)%3);}
static inline TrackRepeatMode effectiveTrackRepeat(TrackRepeatMode mode,int wave){
  return wave&&mode==RepeatAll?RepeatOff:mode;
}
static inline TrackRepeatMode cycleTrackRepeatForContext(TrackRepeatMode mode,int wave){
  return wave?(mode==RepeatOne?RepeatOff:RepeatOne):cycleTrackRepeat(mode);
}
static inline int repeatAtEnd(TrackRepeatMode mode,int wave,unsigned long count){return mode==RepeatAll&&!wave&&count>0;}

typedef struct {
  int current, queued, hasPlayback, saving, saved, canSave, accountTrack;
} TrackMenuContext;
typedef struct { TrackMenuAction action; int group; } TrackMenuEntry;
typedef struct { TrackMenuEntry entries[16]; int count; } TrackMenuPlan;
static inline TrackMenuPlan trackMenuPlan(TrackMenuContext c){
  TrackMenuPlan plan={0};
#define MENU_ENTRY(a,g) plan.entries[plan.count++]=(TrackMenuEntry){a,g}
  if(c.accountTrack){MENU_ENTRY(MenuPinWave,0);MENU_ENTRY(MenuTrackWave,0);}
  if(!c.current){MENU_ENTRY(MenuPlay,1);MENU_ENTRY(c.queued?MenuRemoveQueue:MenuNext,1);}
  if(c.current){MENU_ENTRY(MenuRepeat,2);}
  if(c.hasPlayback){MENU_ENTRY(MenuQueue,2);}
  MENU_ENTRY(MenuSound,2);
  if(c.saving){MENU_ENTRY(MenuCancelSave,3);}
  else if(c.saved){MENU_ENTRY(MenuRemoveSaved,3);}
  else if(c.canSave){MENU_ENTRY(MenuSave,3);}
  if(c.accountTrack){MENU_ENTRY(MenuPlaylists,4);MENU_ENTRY(MenuTrack,4);MENU_ENTRY(MenuAlbum,4);MENU_ENTRY(MenuArtist,4);MENU_ENTRY(MenuSimilarTracks,4);MENU_ENTRY(MenuSimilarArtists,4);MENU_ENTRY(MenuDislikeArtist,4);}
#undef MENU_ENTRY
  return plan;
}
