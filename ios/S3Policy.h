#pragma once
/* Deliberately narrow URL grammar: ASCII HTTPS bucket root and explicit, unescaped
 * object keys below that root. Short-lived signatures may appear only in the query.
 * Paths using encoded names are not accepted; rename the owned objects instead. */
static int s3Alnum(char c) {
  return (c>='a'&&c<='z')||(c>='A'&&c<='Z')||(c>='0'&&c<='9');
}
static int s3Hex(char c) {
  return (c>='0'&&c<='9')||(c>='a'&&c<='f')||(c>='A'&&c<='F');
}
static int s3Prefix(const char*s,const char*p) {
  if(!s||!p)return 0;
  while(*p){if(*s++!=*p++)return 0;}
  return 1;
}
static int s3KeyChar(char c) { return s3Alnum(c)||c=='.'||c=='_'||c=='-'||c=='~'; }
static int s3Path(const char*s,int trailing,int query) {
  if(!s)return 0;
  const char*start=s;
  while(*s && *s!='?'){
    if(*s=='/'){
      if(s==start||(s-start==1&&*start=='.')||(s-start==2&&start[0]=='.'&&start[1]=='.'))return 0;
      start=++s;continue;
    }
    if(!s3KeyChar(*s++))return 0;
  }
  if(trailing)return !*s&&s==start;
  if(s==start||(s-start==1&&*start=='.')||(s-start==2&&start[0]=='.'&&start[1]=='.'))return 0;
  if(!*s)return 1;
  if(!query||!*++s)return 0;
  while(*s){
    if(*s=='%'){
      if(!s[1]||!s[2]||!s3Hex(s[1])||!s3Hex(s[2]))return 0;
      s+=3;continue;
    }
    if(!s3KeyChar(*s)&&*s!='='&&*s!='&'&&*s!='+'&&*s!='/'&&*s!=':'&&*s!='?'&&*s!='@')return 0;
    s++;
  }
  return 1;
}
static int s3Root(const char*s) {
  if(!s3Prefix(s,"https://"))return 0;
  s+=8;
  const char*h=s;
  while(s3Alnum(*s)||*s=='.'||*s=='-')s++;
  if(s==h||!s3Alnum(*h)||!s3Alnum(s[-1]))return 0;
  if(*s==':'){
    int port=0,digits=0;
    s++;
    while(*s>='0'&&*s<='9'){
      if(++digits>5)return 0;
      port=port*10+(*s++-'0');
    }
    if(!digits||!port||port>65535)return 0;
  }
  return *s=='/'&&s3Path(s+1,1,0);
}
static int s3Location(const char*root,const char*url) {
  if(!s3Root(root)||!s3Prefix(url,root))return 0;
  while(*root){root++;url++;}
  return s3Path(url,0,1);
}
/* AVPlayer can follow redirects and playlist references. The user must choose a
 * trusted origin serving direct audio. Reject obvious playlist file extensions
 * without requiring a filename extension (S3 object keys may be extensionless). */
static char s3Lower(char c) { return c>='A'&&c<='Z' ? c-'A'+'a' : c; }
static int s3ExtEquals(const char*start,const char*end,const char*ext) {
  while(start<end && *ext && s3Lower(*start)==*ext){start++;ext++;}
  return start==end && !*ext;
}
static int s3MediaLocation(const char*root,const char*url) {
  if(!s3Location(root,url))return 0;
  const char*dot=0,*end=url;
  while(*end && *end!='?'){
    if(*end=='/')dot=0;else if(*end=='.')dot=end;
    end++;
  }
  if(!dot)return 1;
  return !s3ExtEquals(dot,end,".m3u8")&&!s3ExtEquals(dot,end,".m3u")&&
         !s3ExtEquals(dot,end,".pls")&&!s3ExtEquals(dot,end,".xspf")&&
         !s3ExtEquals(dot,end,".asx");
}
static int s3TextLocation(const char*root,const char*url) {
  if(!s3Location(root,url))return 0;
  const char*dot=0,*end=url;
  while(*end&&*end!='?'){
    if(*end=='/')dot=0;else if(*end=='.')dot=end;
    end++;
  }
  return dot&&(s3ExtEquals(dot,end,".txt")||s3ExtEquals(dot,end,".lrc"));
}
static int s3TextMIME(const char*s) {
  return s&&((s3Prefix(s,"text/plain")&&s[10]==0) ||
      (s3Prefix(s,"text/lrc")&&s[8]==0) ||
      (s3Prefix(s,"application/x-lrc")&&s[17]==0) ||
      (s3Prefix(s,"application/lrc")&&s[15]==0));
}
static int s3TrackID(const char*s) {
  if(!s||!*s)return 0;
  for(int n=0;*s;s++)if(*s<'0'||*s>'9'||++n>24)return 0;
  return 1;
}


#define SAYNEX_S3_ROOT "https://s3.spb.sprinthost.ru/s3-1030490/"
#define SAYNEX_S3_LIST SAYNEX_S3_ROOT "list_v2.json"
#define SAYNEX_TEXT_ROOT SAYNEX_S3_ROOT "lyrics/"
#define SAYNEX_TEXT_HOST_PATH "s3.spb.sprinthost.ru/s3-1030490/lyrics/"

/* The catalog's text links carry at most a harmless v= cache marker. */
static inline int s3CatalogTextLocation(const char *url){
  if(!s3TextLocation(SAYNEX_TEXT_ROOT,url))return 0;
  while(*url&&*url!='?')url++;
  if(!*url)return 1;
  if(!s3Prefix(url,"?v="))return 0;
  url+=3;int n=0;
  while(*url){if(!s3KeyChar(*url++)||++n>64)return 0;}
  return n>0;
}

/* Literal templates for an explicitly authorized file list: one final %% path
 * segment, no query, fragment, credentials, encoding or expression syntax. */
static inline int s3TemplateValid(const char *root,const char *pattern){
  if(!s3Root(root)||!s3Prefix(pattern,root))return 0;
  while(*root){root++;pattern++;}
  int placeholders=0,length=0;
  while(*pattern){
    const char *segment=pattern;
    while(*pattern&&*pattern!='/'){if(++length>8192)return 0;pattern++;}
    long n=pattern-segment;
    if(n==2&&segment[0]=='%'&&segment[1]=='%'){if(*pattern)return 0;placeholders++;}
    else {
      if(!n||(n==1&&segment[0]=='.')||(n==2&&segment[0]=='.'&&segment[1]=='.'))return 0;
      for(const char *p=segment;p<pattern;p++)if(!s3KeyChar(*p))return 0;
    }
    if(*pattern=='/'&&!*++pattern)return 0;
  }
  return placeholders==1;
}
static inline int s3ExpandTemplate(const char *root,const char *pattern,const char *id,
                                   const char *version,char *out,unsigned long capacity){
  if(!out||!capacity||!s3TemplateValid(root,pattern)||!s3TrackID(id)||
     (version&&!s3TrackID(version)))return 0;
  unsigned long n=0;
  while(*pattern){
    if(*pattern=='%'&&pattern[1]=='%'){
      const char *p=id;
      while(*p){if(n+1>=capacity)return 0;out[n++]=*p++;}
      pattern+=2;
    }else{if(n+1>=capacity)return 0;out[n++]=*pattern++;}
  }
  if(version){
    if(n+3>=capacity)return 0;
    out[n++]='?';out[n++]='v';out[n++]='=';
    while(*version){if(n+1>=capacity)return 0;out[n++]=*version++;}
  }
  out[n]=0;return s3MediaLocation(root,out);
}

/* Only direct audio, with affirmative owner-granted download permission. */
static inline const char *s3AudioExtension(const char *mime) {
  if(!mime)return 0;
  const char *end=mime;while(*end)end++;
  if(s3ExtEquals(mime,end,"audio/mpeg"))return "mp3";
  if(s3ExtEquals(mime,end,"audio/mp4")||s3ExtEquals(mime,end,"audio/x-m4a"))return "m4a";
  if(s3ExtEquals(mime,end,"audio/flac")||s3ExtEquals(mime,end,"audio/x-flac"))return "flac";
  if(s3ExtEquals(mime,end,"audio/aac"))return "aac";
  if(s3ExtEquals(mime,end,"audio/wav")||s3ExtEquals(mime,end,"audio/x-wav"))return "wav";
  if(s3ExtEquals(mime,end,"audio/aiff")||s3ExtEquals(mime,end,"audio/x-aiff"))return "aiff";
  if(s3ExtEquals(mime,end,"audio/x-caf"))return "caf";
  return 0;
}
/* An explicit current-format choice wins over the default. Do not migrate old keys. */
static inline int s3EnabledPreference(int present,int enabled){return present?!!enabled:1;}
static inline int s3RefreshDue(int enabled,int active,int busy,double now,double next){
  return enabled&&active&&!busy&&now>=next;
}
static inline int s3MayReadText(int enabled,int fresh,int explicitLink,int confirmed,int localFile){
  return enabled&&fresh&&explicitLink&&confirmed&&!localFile;
}
/* Opening the lyrics panel selects a permitted alternative only after its
 * matching recording is ready. A failed attempt is not retried on redraw. */
static inline int s3AutoReadText(int enabled,int fresh,int explicitLink,int lyricsPage,
                               int replacement,int ready,int busy,int loaded,int attempted){
  return s3MayReadText(enabled,fresh,explicitLink,1,0)&&lyricsPage&&replacement&&
      ready&&!busy&&!loaded&&!attempted;
}
enum S3SaveGate { SaveReady, SaveDisabled, SaveStale, SaveAbsent, SavePlaybackOnly };
static inline int s3SaveGate(int enabled,int fresh,int playbackAllowed,int downloadAllowed){
  if(!enabled)return SaveDisabled;
  if(!fresh)return SaveStale;
  if(!playbackAllowed)return SaveAbsent;
  if(!downloadAllowed)return SavePlaybackOnly;
  return SaveReady;
}
static inline int s3MaySave(int enabled,int fresh,int playbackAllowed,int downloadAllowed){
  return s3SaveGate(enabled,fresh,playbackAllowed,downloadAllowed)==SaveReady;
}

/* Reject disguised text/playlist responses before saving. AVPlayer validates
 * the complete audio container at playback; this is only a header check. */
static inline int s3AudioHeader(const char *ext,const unsigned char *p,unsigned long n){
  if(!ext||!p||n<12)return 0;
  if(s3Prefix(ext,"mp3")&&!ext[3])
    return (p[0]=='I'&&p[1]=='D'&&p[2]=='3')||(p[0]==255&&(p[1]&224)==224);
  if(s3Prefix(ext,"aac")&&!ext[3])return p[0]==255&&(p[1]&246)==240;
  if(s3Prefix(ext,"m4a")&&!ext[3])return p[4]=='f'&&p[5]=='t'&&p[6]=='y'&&p[7]=='p';
  if(s3Prefix(ext,"flac")&&!ext[4])return p[0]=='f'&&p[1]=='L'&&p[2]=='a'&&p[3]=='C';
  if(s3Prefix(ext,"wav")&&!ext[3])return p[0]=='R'&&p[1]=='I'&&p[2]=='F'&&p[3]=='F'&&p[8]=='W'&&p[9]=='A'&&p[10]=='V'&&p[11]=='E';
  if(s3Prefix(ext,"aiff")&&!ext[4])return p[0]=='F'&&p[1]=='O'&&p[2]=='R'&&p[3]=='M'&&p[8]=='A'&&p[9]=='I'&&p[10]=='F'&&(p[11]=='F'||p[11]=='C');
  if(s3Prefix(ext,"caf")&&!ext[3])return p[0]=='c'&&p[1]=='a'&&p[2]=='f'&&p[3]=='f';
  return 0;
}
static inline int s3SavedFilename(const char *id,const char *name){
  if(!s3TrackID(id)||!s3Prefix(name,id))return 0;
  while(*id){id++;name++;}
  if(*name++!='.')return 0;
  const char *end=name;while(*end)end++;
  return s3ExtEquals(name,end,"mp3")||s3ExtEquals(name,end,"m4a")||
         s3ExtEquals(name,end,"aac")||s3ExtEquals(name,end,"flac")||
         s3ExtEquals(name,end,"wav")||s3ExtEquals(name,end,"aiff")||s3ExtEquals(name,end,"caf");
}
