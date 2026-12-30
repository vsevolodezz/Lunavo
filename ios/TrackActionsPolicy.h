#pragma once
#include <stddef.h>

static int menuNumericID(const char *s) {
  if(!s||!*s)return 0;
  size_t n=0;
  for(;*s;s++)if(*s<'0'||*s>'9'||++n>24)return 0;
  return 1;
}

// A playlist conflict is retryable exactly once, with a freshly read revision.
static inline int menuRetryRevision(long status,int revisionError,int retried) {
  return !retried&&(status==409||status==412||(status==400&&revisionError));
}

// An explicit UI intent cannot reverse if a fresh server read finds a different state.
static inline int menuDesiredMutation(int current,int desired) { return !!current!=!!desired; }
