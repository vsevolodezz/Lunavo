#pragma once
static double limitTime(double x, double low, double high) {
  return x < low ? low : x > high ? high : x;
}
static double sungEnd(double start, double next, unsigned long chars) {
  double end = start + limitTime(chars * 0.085 + 0.4, 1.2, 9);
  if (next > start && next - 0.05 < end)
    end = next - 0.05;
  return end <= start ? start + 0.5 : end;
}
static inline double blendWord(double now, double start, double end) {
  return limitTime((now - start + 0.08) / 0.16, 0, 1) *
         (1 - limitTime((now - end) / 0.18, 0, 1));
}
static inline double lineTravel(double distance) {
  return limitTime((distance < 0 ? -distance : distance) / 1150., 0.18, 0.28);
}
/* At least a 44pt target even for a short inactive line. */
static inline double lyricTapRowHeight(double textHeight){
  return textHeight+12>44?textHeight+12:44;
}
/* First rows stay near the header; subsequent rows scroll toward center. */
static inline double lyricScrollTarget(double y,double lineH,double viewport,double content){
  double max=content-viewport;if(!(max>0))return 0;
  return limitTime(y+(lineH-viewport)*.5,0,max);
}
static inline double lyricFadeFraction(double viewport){
  return viewport>0?limitTime(24./viewport,.02,.22):.22;
}
/* Never fade a complete row. Only the visible portion of a clipped row near
 * the lower boundary receives the edge fade; active-line handling is in UI. */
static inline double lyricPartialFadeLength(double y,double lineH,double bottom,double viewport){
  if(!(y<bottom&&y+lineH>bottom&&viewport>0))return 0;
  double length=lyricFadeFraction(viewport)*viewport;
  return bottom-y<length?bottom-y:length;
}
