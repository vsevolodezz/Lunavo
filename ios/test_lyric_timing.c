#include "LyricTiming.h"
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
  return 0;
}
