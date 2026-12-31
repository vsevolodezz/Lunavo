#include "LyricTiming.h"
#include "LyricWordTiming.h"
int main(void) {
  if (lineTravel(1) != 0.18 || lineTravel(-900) != 0.28 ||
      lineTravel(230) != 0.2)
    return 1;
  if (sungEnd(10, 30, 500) != 19 || sungEnd(0, 6, 2) != 1.2)
    return 2;
  if (sungEnd(1, 2, 70) != 1.95 || sungEnd(1, 1.02, 4) != 1.5)
    return 3;
  if (blendWord(0, 1, 2) != 0 || blendWord(1, 1, 2) != 0.5 ||
      blendWord(1.5, 1, 2) != 1 || blendWord(3, 1, 2) != 0)
    return 4;
  for (int i = 0; i < 5000; i++) {
    double a = blendWord(i / 1000., 1, 2);
    if (!(a >= 0 && a <= 1))
      return 5;
  }
  if(lyricTapRowHeight(10)!=44||lyricTapRowHeight(32)!=44||lyricTapRowHeight(91)!=103)return 6;
  if(lyricScrollTarget(10,44,560,1200)!=0||
      lyricScrollTarget(300,56,500,1400)!=78||
      lyricScrollTarget(1170,44,500,1200)!=700||
      lyricScrollTarget(100,44,560,380)!=0)return 7;
  if(lyricFadeFraction(480)!=.05||lyricFadeFraction(50)!=.22||lyricFadeFraction(1600)!=.02)return 8;
  if(lyricPartialFadeLength(430,30,480,480)!=0||
      lyricPartialFadeLength(470,32,480,480)!=10||
      lyricPartialFadeLength(440,70,480,480)!=24||
      lyricPartialFadeLength(480,44,480,480)!=0)return 9;
  // Actual enhanced LRC: synthetic words with nonuniform times and explicit final mark.
  const unsigned short fixture[]={'<','0','0',':','0','2','.','0','>','r','a','i','n',' ','<','0','0',':','0','3','.','3','>','s','k','y','<','0','0',':','0','4','.','0','>'};
  unsigned short clean[128];LyricWordMark marks[LyricWordMarksMax];LyricTimedWord words[LyricWordMarksMax];unsigned count=0;
  unsigned n=lyricStripWordMarks(fixture,sizeof(fixture)/sizeof(fixture[0]),clean,marks,&count);
  if(n!=8||count!=3||marks[0].offset!=0||marks[1].offset!=5||marks[2].offset!=8)return 10;
  int actual=0;unsigned wordsN=lyricBuildWords(clean,n,marks,count,2,8,words,&actual);
  if(!actual||wordsN!=2||words[0].from!=0||words[0].length!=4||words[0].start!=2||words[0].end!=3.3||
     words[1].from!=5||words[1].length!=3||words[1].start!=3.3||words[1].end!=4)return 11;
  if(lyricWordPhase(1.9,words[0])!=LyricWordUpcoming||lyricWordPhase(2,words[0])!=LyricWordCurrent||
     lyricWordPhase(3.3,words[0])!=LyricWordCompleted||lyricWordPhase(3.3,words[1])!=LyricWordCurrent||
     lyricWordPhase(4,words[1])!=LyricWordCompleted||lyricWordPhase(2.5,words[1])!=LyricWordUpcoming)return 12;
  // Seek backwards / pause same time remains deterministic; whitespace and UTF16 preserved.
  const unsigned short plain[]={'A',' ',' ',0xd83d,0xde03,'\t','B'};
  wordsN=lyricBuildWords(plain,sizeof(plain)/sizeof(plain[0]),0,0,10,20,words,&actual);
  if(actual||wordsN!=3||words[1].from!=3||words[1].length!=2||words[2].from!=6||
      lyricWordPhase(words[1].start,words[0])!=LyricWordCompleted||lyricWordPhase(words[1].start,words[1])!=LyricWordCurrent||
      lyricWordPhase(words[1].start,words[2])!=LyricWordUpcoming)return 13;
  // Invalid decreasing / outside-line marks fall back to bounded line estimate, not bogus precise timing.
  marks[0]=(LyricWordMark){0,18};marks[1]=(LyricWordMark){5,14};
  wordsN=lyricBuildWords(clean,n,marks,2,10,12,words,&actual);
  if(actual||wordsN!=2||words[0].start!=10||words[1].end>12)return 14;
  // Marked adjacent CJK chunks have explicit boundaries even without spaces.
  const unsigned short adjacent[]={'<','0',':','1','>',0x96e8,'<','0',':','2','>',0x5149,'<','0',':','3','>'};
  n=lyricStripWordMarks(adjacent,sizeof(adjacent)/sizeof(adjacent[0]),clean,marks,&count);
  wordsN=lyricBuildWords(clean,n,marks,count,1,6,words,&actual);
  if(!actual||n!=2||wordsN!=2||words[0].length!=1||words[1].from!=1||words[1].start!=2)return 15;
  return 0;
}
