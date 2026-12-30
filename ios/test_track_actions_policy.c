#include "TrackActionsPolicy.h"
#include <assert.h>

int main(void) {
  assert(menuNumericID("42")&&menuNumericID("000")&&menuNumericID("123456789012345678901234"));
  assert(!menuNumericID(0)&&!menuNumericID("")&&!menuNumericID("12:77")&&!menuNumericID("1/2"));
  assert(!menuNumericID("1234567890123456789012345")&&!menuNumericID("abc"));
  assert(menuRetryRevision(409,0,0)&&menuRetryRevision(412,0,0)&&menuRetryRevision(400,1,0));
  assert(!menuRetryRevision(400,0,0)&&!menuRetryRevision(409,1,1)&&!menuRetryRevision(401,1,0));
  assert(!menuRetryRevision(500,1,0));
  assert(menuDesiredMutation(0,1)&&menuDesiredMutation(1,0));
  assert(!menuDesiredMutation(0,0)&&!menuDesiredMutation(1,1));
  return 0;
}
