#pragma once
/* Legacy unified releases versioned each IPA filename; new releases use the shared tag. */
#define LUNAVO_RELEASE_DOWNLOAD "https://github.com/vsevolodezz/Lunavo/releases/download/"
typedef struct { int major,minor,patch; } IOSReleaseVersion;
static inline const char *releasePrefix(const char *text,const char *prefix){
  if(!text)return 0;
  while(*prefix&&*text==*prefix){++text;++prefix;}
  return *prefix?0:text;
}
static inline int releaseComponent(const char **at,int *out){
  const char *p=*at;int v=0,n=0;
  if(*p<'0'||*p>'9')return 0;
  if(*p=='0'&&p[1]>='0'&&p[1]<='9')return 0;
  while(*p>='0'&&*p<='9'){if(++n>4)return 0;v=v*10+(*p++-'0');}
  *at=p;*out=v;return 1;
}
static inline int iosReleaseVersionString(const char *text,IOSReleaseVersion *out){
  const char *p=text;IOSReleaseVersion v={0};
  if(!p||!releaseComponent(&p,&v.major)||*p++!='.'||!releaseComponent(&p,&v.minor)||*p++!='.'||!releaseComponent(&p,&v.patch)||*p)return 0;
  *out=v;return 1;
}
static inline int iosReleaseAssetVersion(const char *name,IOSReleaseVersion *out){
  const char *p=releasePrefix(name,"Lunavo-iOS-");IOSReleaseVersion v={0};
  if(!p||!releaseComponent(&p,&v.major)||*p++!='.'||!releaseComponent(&p,&v.minor)||*p++!='.'||
      !releaseComponent(&p,&v.patch))return 0;
  p=releasePrefix(p,"-unsigned.ipa");if(!p||*p)return 0;
  *out=v;return 1;
}
static inline int iosReleaseNewer(IOSReleaseVersion a,IOSReleaseVersion b){
  if(a.major!=b.major)return a.major>b.major;
  if(a.minor!=b.minor)return a.minor>b.minor;
  return a.patch>b.patch;
}
static inline int iosReleaseAssetURL(const char *url,const char *name){
  const char *p=releasePrefix(url,LUNAVO_RELEASE_DOWNLOAD);
  if(!p||!*p||*p=='.'||!name)return 0;
  int count=0;
  while(*p&&*p!='/'){
    char c=*p++;if(++count>96||!((c>='a'&&c<='z')||(c>='A'&&c<='Z')||(c>='0'&&c<='9')||c=='.'||c=='-'||c=='_'))return 0;
  }
  if(!count||*p++!='/')return 0;
  p=releasePrefix(p,name);return p&&!*p;
}

/* Poll only while active. Persist the last completed attempt across launches;
 * elapsed monotonic time also advances the deadline if the wall clock changes. */
enum { IOSReleaseCheckInterval=3*60*60 };
static inline int iosReleaseCheckDue(int active,int busy,long long now,long long last,double elapsed,double lastElapsed){
  if(!active||busy||now<=0)return 0;
  if(last<=0)return 1;
  if(lastElapsed>0&&elapsed>=lastElapsed&&elapsed-lastElapsed>=IOSReleaseCheckInterval)return 1;
  if(now<last)return lastElapsed<=0;
  return now-last>=IOSReleaseCheckInterval;
}
static inline int iosReleaseStable(int draftIsFalse,int prereleaseIsFalse,int assetsValid){
  return draftIsFalse&&prereleaseIsFalse&&assetsValid;
}
static inline int iosReleaseCandidate(const char *name,const char *url,const char *tag,IOSReleaseVersion *best){
  IOSReleaseVersion value;
  if(!iosReleaseAssetURL(url,name))return 0;
  const char *end=releasePrefix(name,"Lunavo.ipa");
  if(end&&!*end){
    if(!tag||!iosReleaseVersionString(*tag=='v'?tag+1:tag,&value))return 0;
    const char *afterTag=releasePrefix(releasePrefix(url,LUNAVO_RELEASE_DOWNLOAD),tag);
    if(!afterTag||*afterTag!='/')return 0;
  }else if(!iosReleaseAssetVersion(name,&value))return 0;
  if(!iosReleaseNewer(value,*best))return 0;
  *best=value;return 1;
}

static inline int iosUpdateBannerHeight(int full,int available){return !full&&available?68:0;}
