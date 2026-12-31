#pragma once
#include "LyricTiming.h"

/* Enhanced LRC may carry absolute inline <mm:ss.xxx> marks. Keep bounded
 * UTF-16 offsets so attributed-string ranges never split surrogate pairs.
 * A missing/malformed map uses the original line-timed estimate only. */
enum { LyricWordTextMax=4096, LyricWordMarksMax=512 };
typedef struct {unsigned offset;double at;} LyricWordMark;
typedef struct {unsigned from,length;double start,end;} LyricTimedWord;
typedef enum {LyricWordUpcoming,LyricWordCurrent,LyricWordCompleted} LyricWordPhase;
static inline int lyricWordSpace(unsigned short c){
  return c<=32||c==0x85||c==0xa0||c==0x1680||(c>=0x2000&&c<=0x200a)||c==0x2028||c==0x2029||c==0x202f||c==0x205f||c==0x3000;
}
static inline int lyricInlineTime(const unsigned short *s,unsigned n,unsigned *end,double *value){
  if(!n||s[0]!='<')return 0;
  unsigned i=1,digits=0,min=0,sec=0;
  while(i<n&&s[i]>='0'&&s[i]<='9'){if(++digits>4)return 0;min=min*10+s[i++]-'0';}
  if(!digits||i>=n||s[i++]!=':')return 0;
  digits=0;
  while(i<n&&s[i]>='0'&&s[i]<='9'){if(++digits>2)return 0;sec=sec*10+s[i++]-'0';}
  if(!digits||sec>=60||min>=1440)return 0;
  double fraction=0,base=.1;
  if(i<n&&s[i]=='.'){
    i++;digits=0;
    while(i<n&&s[i]>='0'&&s[i]<='9'){if(++digits>6)return 0;fraction+=(s[i++]-'0')*base;base*=.1;}
    if(!digits)return 0;
  }
  if(i>=n||s[i]!='>')return 0;
  *end=i+1;*value=min*60+sec+fraction;return 1;
}
/* Returns clean text; recognized markup is removed even if its sequence is
 * unreliable. Literal non-time angle brackets are retained as real text. */
static inline unsigned lyricStripWordMarks(const unsigned short *s,unsigned n,unsigned short *clean,LyricWordMark *marks,unsigned *count){
  unsigned out=0,m=0;int valid=1;double last=-1;
  for(unsigned i=0;i<n;){
    unsigned end=0;double stamp;
    if(s[i]=='<'&&lyricInlineTime(s+i,n-i,&end,&stamp)){
      if(m>=LyricWordMarksMax||stamp<last)valid=0;
      else marks[m++]=(LyricWordMark){out,stamp};
      last=stamp;i+=end;
    }else clean[out++]=s[i++];
  }
  unsigned first=0;while(first<out&&lyricWordSpace(clean[first]))first++;
  while(out>first&&lyricWordSpace(clean[out-1]))out--;
  for(unsigned i=first;i<out;i++)clean[i-first]=clean[i];
  for(unsigned i=0;i<m;i++)marks[i].offset=marks[i].offset<=first?0:marks[i].offset>=out?out-first:marks[i].offset-first;
  *count=valid?m:0;return out-first;
}
static inline int lyricAppendWordSegment(const unsigned short *s,unsigned from,unsigned end,double start,double until,LyricTimedWord *out,unsigned *count){
  unsigned words=0;double total=0;
  for(unsigned i=from;i<end;){
    if(lyricWordSpace(s[i])){i++;continue;}
    unsigned a=i;while(i<end&&!lyricWordSpace(s[i]))i++;
    words++;total+=i-a+1.5;
  }
  if(!words)return 1;
  if(!(until>start)||words>LyricWordMarksMax-*count)return 0;
  double at=start,weight=0;
  for(unsigned i=from;i<end;){
    if(lyricWordSpace(s[i])){i++;continue;}
    unsigned a=i;while(i<end&&!lyricWordSpace(s[i]))i++;
    weight+=i-a+1.5;
    double next=start+(until-start)*weight/total;
    out[(*count)++]=(LyricTimedWord){a,i-a,at,next};at=next;
  }
  return 1;
}
/* Words between two real marks share that known interval only. With line-only
 * LRC, preserve the existing weighted timing estimate; plain text never calls
 * this function. A final closing inline mark gives a real end. */
static inline unsigned lyricBuildWords(const unsigned short *s,unsigned n,const LyricWordMark *marks,unsigned m,
                                       double start,double next,LyricTimedWord *out,int *usedActual){
  *usedActual=0;unsigned count=0;int valid=m>0&&m<=LyricWordMarksMax;
  for(unsigned j=0;valid&&j<m;j++){
    if(marks[j].offset>n||!(marks[j].at>=start-.05&&marks[j].at<86400)||
       (next>start&&marks[j].at>next+.05)||
       (j&&(marks[j].offset<marks[j-1].offset||marks[j].at<marks[j-1].at)))valid=0;
  }
  if(valid){
    unsigned from=0;double at=start;
    for(unsigned j=0;j<=m&&valid;j++){
      unsigned end=j<m?marks[j].offset:n;
      double until=j<m?marks[j].at:sungEnd(at,next,end-from);
      if(!lyricAppendWordSegment(s,from,end,at,until,out,&count))valid=0;
      from=end;at=until;
    }
    if(valid&&count){*usedActual=1;return count;}
  }
  count=0;
  if(!lyricAppendWordSegment(s,0,n,start,sungEnd(start,next,n),out,&count))return 0;
  return count;
}
static inline LyricWordPhase lyricWordPhase(double t,LyricTimedWord word){
  if(t<word.start)return LyricWordUpcoming;
  return t<word.end?LyricWordCurrent:LyricWordCompleted;
}
