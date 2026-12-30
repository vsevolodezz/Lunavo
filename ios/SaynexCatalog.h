#pragma once
#include "S3Policy.h"
static id get(id obj,NSString *key);
static const char *s3ASCII(NSString *s) {
  if(!s.length||s.length>8192)return 0;
  for(NSUInteger i=0;i<s.length;i++){
    unsigned short c=[s characterAtIndex:i];
    if(c<=32||c>=127)return 0;
  }
  return s.UTF8String;
}
static NSString *saynexRoot(void) { return F(@"%s",SAYNEX_S3_ROOT); }
/* Metadata contains literal host/path strings. Only normalize the verified
 * text directory, never arbitrary hostnames or inferred object names. */
static NSURL *s3TextURL(id raw,BOOL relative){
  if(![raw isKindOfClass:[NSString class]])return nil;
  NSString *path=raw,*url=nil;
  if([path hasPrefix:@"https://"])url=path;
  else if([path hasPrefix:F(@"%s",SAYNEX_TEXT_HOST_PATH)])url=F(@"https://%@",path);
  else if(relative&&[path hasPrefix:@"lyrics/"])url=F(@"%@%@",saynexRoot(),path);
  return s3CatalogTextLocation(s3ASCII(url))?[NSURL URLWithString:url]:nil;
}
static NSURL *s3ObjectURL(id record,BOOL audio) {
  id raw=[record isKindOfClass:[NSString class]] ? record : get(record,@"url");
  if(![raw isKindOfClass:[NSString class]])raw=get(record,@"key");
  if(!audio)return s3TextURL(raw,1);
  NSString *key=[raw isKindOfClass:[NSString class]] ? raw : nil;
  if(!key.length)return nil;
  NSString *url=[key hasPrefix:@"https://"] ? key : F(@"%@%@",saynexRoot(),key);
  return s3MediaLocation(SAYNEX_S3_ROOT,s3ASCII(url))?[NSURL URLWithString:url]:nil;
}
static NSArray *arr(id x);
static BOOL ownerPermission(id record,NSString *name) {
  return get(record,name)==(__bridge id)kCFBooleanTrue;
}
/* Store literal descriptors, not expanded URLs, for the explicitly confirmed
 * file library. Resolve only the selected ID. Explicit denials always win. */
static BOOL catalogDenied(id record,NSString *permission){
  return get(record,permission)&&!ownerPermission(record,permission);
}
static void noteAudioRights(NSMutableSet *denied,NSMutableSet *noDownload,NSString *tid,id record){
  if(catalogDenied(record,@"playbackAllowed")||catalogDenied(get(record,@"__fckCensor"),@"playbackAllowed"))
    [denied addObject:tid];
  if(catalogDenied(record,@"downloadAllowed")||catalogDenied(get(record,@"__fckCensor"),@"downloadAllowed"))
    [noDownload addObject:tid];
}
static NSString *numericCatalogValue(id value){
  if(![value isKindOfClass:[NSNumber class]]||value==(__bridge id)kCFBooleanTrue||
     value==(__bridge id)kCFBooleanFalse)return nil;
  NSString *number=[value description];
  return s3TrackID(s3ASCII(number))?number:nil;
}
static NSURL *directMediaURL(id record,NSString *root){
  id raw=[record isKindOfClass:[NSString class]]?record:get(record,@"url");
  if(![raw isKindOfClass:[NSString class]])raw=get(record,@"key");
  if(![raw isKindOfClass:[NSString class]])return nil;
  NSString *path=raw,*url=[path hasPrefix:@"https://"]?path:F(@"%@%@",root,path);
  return s3MediaLocation(s3ASCII(root),s3ASCII(url))?[NSURL URLWithString:url]:nil;
}
static void addDirectCandidates(NSMutableDictionary *out,NSMutableSet *denied,NSMutableSet *noDownload,
    id records,id sourceTracks,id source,id storage,NSString *root){
  if(![records isKindOfClass:[NSDictionary class]])return;
  NSArray *keys=[records allKeys];
  for(NSUInteger i=0;i<keys.count;i++){
    id tid=keys[i];
    if(![tid isKindOfClass:[NSString class]]||!s3TrackID(s3ASCII(tid)))continue;
    id record=get(records,tid),meta=get(sourceTracks,tid);
    noteAudioRights(denied,noDownload,tid,record);noteAudioRights(denied,noDownload,tid,meta);
    noteAudioRights(denied,noDownload,tid,source);noteAudioRights(denied,noDownload,tid,storage);
    if(get(out,tid)||[denied containsObject:tid])continue;
    NSURL *audio=directMediaURL(record,root);
    if(!audio)continue;
    BOOL download=ownerPermission(record,@"downloadAllowed")||ownerPermission(storage,@"downloadAllowed");
    NSMutableDictionary *entry=[@{@"audio":audio,@"memberID":tid,@"downloadAllowed":@(download)} mutableCopy];
    id lyricMeta=get(meta,@"__fckCensor");
    NSURL *lyrics=s3ObjectURL(get(record,@"lyrics")?:get(lyricMeta,@"lyrics"),0);
    if(lyrics&&ownerPermission(record,@"lyricsAllowed"))entry[@"lyrics"]=lyrics;
    out[tid]=entry;
  }
}
static void addTemplateCandidates(NSMutableDictionary *out,NSMutableSet *denied,NSMutableSet *noDownload,
    id storage,id sourceTracks,id source,NSString *root){
  id raw=get(storage,@"urlTemplate");
  NSString *pattern=[raw isKindOfClass:[NSString class]]?raw:nil;
  BOOL valid=s3TemplateValid(s3ASCII(root),s3ASCII(pattern));
  NSArray *members=arr(get(storage,@"trackIds"));
  for(NSUInteger i=0;i<members.count;i++){
    id member=members[i];
    BOOL object=[member isKindOfClass:[NSDictionary class]];
    NSString *tid=numericCatalogValue(object?get(member,@"id"):member);
    if(!tid)continue;
    id meta=get(sourceTracks,tid);
    noteAudioRights(denied,noDownload,tid,member);noteAudioRights(denied,noDownload,tid,meta);
    noteAudioRights(denied,noDownload,tid,source);noteAudioRights(denied,noDownload,tid,storage);
    if(!valid||get(out,tid)||[denied containsObject:tid])continue;
    id rawVersion=object?get(member,@"v"):nil;
    NSString *version=numericCatalogValue(rawVersion);
    if(rawVersion&&!version)continue;
    BOOL download=ownerPermission(member,@"downloadAllowed")||ownerPermission(storage,@"downloadAllowed");
    NSMutableDictionary *entry=[@{@"template":pattern,@"memberID":tid,@"downloadAllowed":@(download)} mutableCopy];
    if(version)entry[@"version"]=version;
    out[tid]=entry;
  }
}
static NSDictionary *saynexEntriesForRoot(id catalog,NSString *root){
  NSArray *sources=arr(get(catalog,@"sources"));
  id direct=get(catalog,@"tracks");
  BOOL flat=[direct isKindOfClass:[NSDictionary class]];
  if(!s3Root(s3ASCII(root))||(!flat&&(!sources||sources.count>64)))return nil;
  NSMutableDictionary *out=[NSMutableDictionary new];
  NSMutableSet *denied=[NSMutableSet new],*noDownload=[NSMutableSet new];
  NSUInteger budget=100000;
  if(flat){
    if([(NSDictionary *)direct allKeys].count>budget)return nil;
    addDirectCandidates(out,denied,noDownload,direct,nil,catalog,nil,root);
  }
  else for(NSUInteger j=sources.count;j>0;j--){
    id source=sources[j-1],sourceTracks=get(source,@"tracks");
    if([sourceTracks isKindOfClass:[NSDictionary class]]){
      NSArray *keys=[sourceTracks allKeys];
      if(keys.count>budget)return nil;budget-=keys.count;
      for(NSUInteger i=0;i<keys.count;i++){
        id tid=keys[i];
        if([tid isKindOfClass:[NSString class]]&&s3TrackID(s3ASCII(tid))){
          noteAudioRights(denied,noDownload,tid,get(sourceTracks,tid));
          noteAudioRights(denied,noDownload,tid,source);
        }
      }
    }
    NSArray *storages=arr(get(source,@"tracksStorages"));
    if(storages.count>64)return nil;
    for(NSUInteger k=0;k<storages.count;k++){
      id storage=storages[k],tracks=get(storage,@"tracks");
      NSUInteger directCount=[tracks isKindOfClass:[NSDictionary class]]?[(NSDictionary *)tracks allKeys].count:0;
      NSUInteger memberCount=arr(get(storage,@"trackIds")).count;
      if(directCount>budget)return nil;budget-=directCount;
      if(memberCount>budget)return nil;budget-=memberCount;
      addDirectCandidates(out,denied,noDownload,tracks,sourceTracks,source,storage,root);
      addTemplateCandidates(out,denied,noDownload,storage,sourceTracks,source,root);
    }
  }
  if(!denied.count&&!noDownload.count)return out;
  NSMutableDictionary *allowed=[NSMutableDictionary new];
  NSArray *keys=out.allKeys;
  for(NSUInteger i=0;i<keys.count;i++){
    id tid=keys[i];
    if([denied containsObject:tid])continue;
    NSMutableDictionary *entry=[out[tid] mutableCopy];
    if([noDownload containsObject:tid])entry[@"downloadAllowed"]=@((BOOL)0);
    allowed[tid]=entry;
  }
  return allowed;
}
static NSDictionary *saynexEntries(id catalog){return saynexEntriesForRoot(catalog,saynexRoot());}
static NSURL *saynexAudioURLForRoot(id entry,NSString *tid,NSString *root){
  NSString *member=get(entry,@"memberID"),*pattern=get(entry,@"template"),*version=get(entry,@"version");
  if(![member isEqualToString:tid])return nil;
  NSURL *direct=get(entry,@"audio");
  if(direct)return s3MediaLocation(s3ASCII(root),s3ASCII(direct.absoluteString))?direct:nil;
  if(!pattern)return nil;
  char url[8256];
  return s3ExpandTemplate(s3ASCII(root),s3ASCII(pattern),s3ASCII(tid),s3ASCII(version),url,sizeof(url))?
    [NSURL URLWithString:F(@"%s",url)]:nil;
}
static NSURL *saynexAudioURL(id entry,NSString *tid){return saynexAudioURLForRoot(entry,tid,saynexRoot());}

/* Lyrics links are independent of audio links. An explicit owner denial is
 * respected; absent permission requires the user's per-record confirmation. */
static BOOL textDenied(id record) {
  return get(record,@"lyricsAllowed")&&!ownerPermission(record,@"lyricsAllowed");
}
static void addTextEntries(NSMutableDictionary *out,NSMutableSet *denied,id records,BOOL metadata, id sourceTracks){
  if(![records isKindOfClass:[NSDictionary class]])return;
  NSArray *keys=[records allKeys];
  for(NSUInteger i=0;i<keys.count;i++){
    id tid=keys[i];
    if(![tid isKindOfClass:[NSString class]]||!s3TrackID(s3ASCII(tid)))continue;
    id record=get(records,tid),sourceTrack=get(sourceTracks,tid);
    id meta=metadata?get(record,@"__fckCensor"):get(sourceTrack,@"__fckCensor");
    if(textDenied(meta)||textDenied(record)||textDenied(sourceTrack)||textDenied(get(record,@"__fckCensor"))){[denied addObject:tid];continue;}
    if(get(out,tid))continue;
    id raw=metadata?get(meta,@"lyrics"):get(record,@"lyrics");
    NSURL *url=s3TextURL(raw,!metadata);
    if(url)out[tid]=url;
  }
}
static NSDictionary *saynexTextEntries(id catalog){
  NSArray *sources=arr(get(catalog,@"sources"));
  id direct=get(catalog,@"tracks");
  BOOL flat=[direct isKindOfClass:[NSDictionary class]];
  if(!flat&&(!sources||sources.count>64))return nil;
  NSMutableDictionary *out=[NSMutableDictionary new];
  NSMutableSet *denied=[NSMutableSet new];
  if(flat)addTextEntries(out,denied,direct,0,nil);
  else for(NSUInteger j=0;j<sources.count;j++){
    id source=sources[j],tracks=get(source,@"tracks");
    addTextEntries(out,denied,tracks,1,nil);
    NSArray *storages=arr(get(source,@"tracksStorages"));
    if(storages.count>64)continue;
    for(NSUInteger k=0;k<storages.count;k++)
      addTextEntries(out,denied,get(storages[k],@"tracks"),0,tracks);
  }
  if(!denied.count)return out;
  NSMutableDictionary *allowed=[NSMutableDictionary new];
  NSArray *keys=out.allKeys;
  for(NSUInteger i=0;i<keys.count;i++)if(![denied containsObject:keys[i]])allowed[keys[i]]=out[keys[i]];
  return allowed;
}

static NSString *saynexDecodeText(NSData *data) {
  if(!data.length||data.length>1024*1024)return nil;
  NSString *raw=[[NSString alloc] initWithData:data encoding:4];
  if(!raw.length)return nil;
  for(NSUInteger i=0;i<raw.length;i++){
    unsigned short c=[raw characterAtIndex:i];
    if((c<32&&c!='\r'&&c!='\n'&&c!='\t')||(c>=127&&c<=159))return nil;
  }
  return raw;
}
