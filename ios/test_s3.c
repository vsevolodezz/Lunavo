#include "S3Policy.h"
#include <assert.h>
int main(void){
  const char*r="https://owned.example/bucket/";
  assert(s3Root(r)); assert(s3Root("https://owned.example/"));
  assert(s3Root("https://localhost:8443/bucket/"));
  assert(!s3Root("http://owned.example/bucket/"));
  assert(!s3Root("https://user:pass@owned.example/bucket/"));
  assert(!s3Root("https://owned.example:0/bucket/"));
  assert(!s3Root("https://owned.example:99999/bucket/"));
  assert(!s3Root("https://owned.example/bucket"));
  assert(!s3Root("https://owned.example/bucket/../"));
  assert(!s3Root("https://owned.example/bucket/%2e%2e/"));
  assert(s3Location(r,"https://owned.example/bucket/list.json"));
  assert(s3Location(r,"https://owned.example/bucket/audio/demo.m4a?X-Amz-Signature=abc%20def"));
  assert(!s3Location(r,"https://owned.example/bucket-other/audio/demo.m4a"));
  assert(!s3Location(r,"https://owned.example.evil/bucket/list.json"));
  assert(!s3Location(r,"https://owned.example/bucket/../other"));
  assert(!s3Location(r,"https://owned.example/bucket/%2e%2e/other"));
  assert(!s3Location(r,"https://owned.example/bucket/audio%2fdemo.m4a"));
  assert(!s3Location(r,"https://owned.example/bucket/list.json#tag"));
  assert(!s3Location(r,"https://owned.example/bucket/list.json?x=%ZZ"));
  assert(!s3Location(r,"https://owned.example/bucket/list.json?"));
  assert(!s3Location(r,"https://owned.example/bucket/"));
  assert(s3MediaLocation(r,"https://owned.example/bucket/audio/demo.m4a"));
  assert(s3MediaLocation(r,"https://owned.example/bucket/audio/opaque-key"));
  assert(s3MediaLocation(r,"https://owned.example/bucket/audio/opaque-key?x=playlist.m3u8"));
  assert(!s3MediaLocation(r,"https://owned.example/bucket/audio/demo.M3U8?sig=demo"));
  assert(!s3MediaLocation(r,"https://owned.example/bucket/audio/demo.m3u"));
  assert(!s3MediaLocation(r,"https://owned.example/bucket/audio/demo.pls"));
  assert(!s3MediaLocation(r,"https://owned.example/bucket/audio/demo.xspf"));
  assert(!s3MediaLocation(r,"https://owned.example/bucket/audio/demo.asx"));
  assert(s3TextLocation(r,"https://owned.example/bucket/demo.TXT"));
  assert(s3TextLocation(r,"https://owned.example/bucket/demo.lrc?sig=mock"));
  assert(!s3TextLocation(r,"https://owned.example/bucket/demo.mp3"));
  assert(!s3TextLocation(r,"https://owned.example/bucket/unknown"));
  assert(!s3TextLocation(r,"https://outside.example/demo.lrc"));
  assert(s3TextMIME("text/plain")&&s3TextMIME("text/lrc")&&s3TextMIME("application/x-lrc"));
  assert(!s3TextMIME("audio/mpeg")&&!s3TextMIME("application/octet-stream"));
  assert(!s3TextMIME("text/plain-malformed")&&!s3TextMIME(0));
  // Fresh/unset current preference defaults on; saved choices and logout-off persist.
  assert(s3EnabledPreference(0,0)&&s3EnabledPreference(0,1));
  assert(!s3EnabledPreference(1,0)&&s3EnabledPreference(1,1));
  assert(s3RefreshDue(s3EnabledPreference(0,0),1,0,60,60));
  assert(!s3RefreshDue(s3EnabledPreference(1,0),1,0,60,60));
  assert(!s3MaySave(s3EnabledPreference(0,0),1,1,0));
  assert(!s3MaySave(s3EnabledPreference(0,0),0,1,1));
  // Explicit permit, timer and download checks; no network.
  assert(s3Root(SAYNEX_S3_ROOT)&&s3Location(SAYNEX_S3_ROOT,SAYNEX_S3_LIST));
  assert(s3RefreshDue(1,1,0,60,60));assert(!s3RefreshDue(1,1,0,59,60));
  assert(!s3RefreshDue(0,1,0,60,60));assert(!s3RefreshDue(1,0,0,60,60));
  assert(!s3RefreshDue(1,1,1,60,60));
  assert(s3MaySave(1,1,1,1));assert(!s3MaySave(0,1,1,1));assert(!s3MaySave(1,0,1,1));
  assert(!s3MaySave(1,1,0,1));assert(!s3MaySave(1,1,1,0));
  assert(s3AudioExtension("audio/mpeg")&&s3AudioExtension("audio/mp4")&&s3AudioExtension("audio/wav"));
  assert(!s3AudioExtension("application/octet-stream")&&!s3AudioExtension("audio/mpegurl")&&!s3AudioExtension("text/plain"));
  assert(!s3AudioExtension("")&&!s3AudioExtension(0));
  // The same offline eligibility gate is used by single and batch saving.
  assert(s3SaveGate(1,1,1,1)==SaveReady);
  assert(s3SaveGate(0,1,1,1)==SaveDisabled);
  assert(s3SaveGate(1,0,1,1)==SaveStale);
  assert(s3SaveGate(1,1,0,1)==SaveAbsent);
  assert(s3SaveGate(1,1,1,0)==SavePlaybackOnly);
  // Automatic text is tied to opened panel, enabled/fresh catalog, matching
  // ready replacement and one non-repeated attempt.
  assert(s3AutoReadText(1,1,1,1,1,1,0,0,0));
  assert(!s3AutoReadText(0,1,1,1,1,1,0,0,0));
  assert(!s3AutoReadText(1,0,1,1,1,1,0,0,0));
  assert(!s3AutoReadText(1,1,0,1,1,1,0,0,0));
  assert(!s3AutoReadText(1,1,1,0,1,1,0,0,0));
  assert(!s3AutoReadText(1,1,1,1,0,1,0,0,0));
  assert(!s3AutoReadText(1,1,1,1,1,0,0,0,0));
  assert(!s3AutoReadText(1,1,1,1,1,1,1,0,0));
  assert(!s3AutoReadText(1,1,1,1,1,1,0,1,0));
  assert(!s3AutoReadText(1,1,1,1,1,1,0,0,1));
  // Literal synthetic file-list templates; never use the live catalog.
  const char *mockRoot="https://owned.example/catalog/";
  char out[256];
  assert(s3TemplateValid(mockRoot,"https://owned.example/catalog/fixture/%%"));
  assert(s3ExpandTemplate(mockRoot,"https://owned.example/catalog/fixture/%%","123","42",out,sizeof(out)));
  const char *want="https://owned.example/catalog/fixture/123?v=42";
  assert(s3Prefix(out,want)&&s3Prefix(want,out));
  assert(!s3ExpandTemplate(mockRoot,"https://owned.example/catalog/fixture/%%","../123",0,out,sizeof(out)));
  assert(!s3ExpandTemplate(mockRoot,"https://owned.example/catalog/fixture/%%","123","1&x=2",out,sizeof(out)));
  assert(!s3ExpandTemplate(mockRoot,"https://owned.example/catalog/fixture/%%","123",0,out,1));
  assert(!s3TemplateValid(mockRoot,"https://owned.example/catalog/fixture/%%.mp3"));
  assert(!s3TemplateValid(mockRoot,"https://owned.example/catalog/fixture/%%/%%"));
  assert(!s3TemplateValid(mockRoot,"https://owned.example/catalog/fixture/%%/file"));
  assert(!s3TemplateValid(mockRoot,"https://owned.example/catalog/../%%"));
  assert(!s3TemplateValid(mockRoot,"https://owned.example/catalog/fixture/%%?v=1"));
  assert(!s3TemplateValid(mockRoot,"https://owned.example/catalog/fixture/%25%25"));
  assert(!s3TemplateValid(mockRoot,"https://outside.example/catalog/fixture/%%"));
  assert(!s3TemplateValid(mockRoot,"https://owned.example/catalog-other/fixture/%%"));
  // Explicit text lookup independent of audio, only after confirmation.
  assert(s3MayReadText(1,1,1,1,0)); assert(!s3MayReadText(1,1,1,0,0));
  assert(!s3MayReadText(0,1,1,1,0));assert(!s3MayReadText(1,0,1,1,0));
  assert(!s3MayReadText(1,1,0,1,0));assert(!s3MayReadText(1,1,1,1,1));
  assert(s3CatalogTextLocation(SAYNEX_TEXT_ROOT "fixture/demo.lrc?v=2026-1"));
  assert(s3CatalogTextLocation(SAYNEX_TEXT_ROOT "fixture/demo.txt"));
  assert(!s3CatalogTextLocation(SAYNEX_TEXT_ROOT "fixture/demo.txt?v="));
  assert(!s3CatalogTextLocation(SAYNEX_TEXT_ROOT "fixture/demo.txt?v=1&v=2"));
  assert(!s3CatalogTextLocation(SAYNEX_TEXT_ROOT "fixture/demo.txt?signature=bad"));
  assert(!s3CatalogTextLocation(SAYNEX_TEXT_ROOT "../demo.txt"));
  assert(!s3CatalogTextLocation(SAYNEX_S3_ROOT "fixture/demo.txt"));
  assert(!s3CatalogTextLocation("https://outside.example/lyrics/demo.txt"));
  // Safe managed file names and synthetic non-musical container headers.
  assert(s3SavedFilename("123","123.m4a")); assert(!s3SavedFilename("12","123.m4a"));
  assert(!s3SavedFilename("123","123/../123.m4a"));assert(!s3SavedFilename("123","123.m3u8"));
  assert(!s3SavedFilename("../123","../123.mp3"));assert(!s3SavedFilename("123","123.m4a/../tmp"));
  unsigned char wav[]={ 'R','I','F','F',0,0,0,0,'W','A','V','E' };
  unsigned char mp4[]={ 0,0,0,16,'f','t','y','p','M','4','A',' ' };
  unsigned char txt[]={ '#','E','X','T','M','3','U','\n',0,0,0,0 };
  assert(s3AudioHeader("wav",wav,sizeof(wav))&&s3AudioHeader("m4a",mp4,sizeof(mp4)));
  assert(!s3AudioHeader("m4a",txt,sizeof(txt))&&!s3AudioHeader("wav",wav,5));
  assert(!s3MediaLocation(SAYNEX_S3_ROOT,"https://other.example/audio/demo.m4a"));
  assert(s3TrackID("123")); assert(!s3TrackID("abc")); assert(!s3TrackID("../123"));
  return 0;
}
