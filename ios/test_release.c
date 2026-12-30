#include "ReleaseVersion.h"
#include <assert.h>
int main(void){
  IOSReleaseVersion a,b={0,1,24};
  const char *name="Lunavo-iOS-0.1.25-unsigned.ipa";
  assert(iosReleaseAssetVersion(name,&a)&&iosReleaseNewer(a,b));
  assert(iosReleaseAssetVersion("Lunavo-iOS-0.1.9-unsigned.ipa",&a)&&!iosReleaseNewer(a,b));
  assert(iosReleaseAssetVersion("Lunavo-iOS-0.1.24-unsigned.ipa",&a)&&!iosReleaseNewer(a,b));
  assert(iosReleaseAssetVersion("Lunavo-iOS-1.0.0-unsigned.ipa",&a)&&iosReleaseNewer(a,b));
  assert(!iosReleaseAssetVersion("Lunavo-Windows-0.2.0-x64-portable.zip",&a));
  assert(!iosReleaseAssetVersion("Lunavo-iOS-0.01.25-unsigned.ipa",&a));
  assert(!iosReleaseAssetVersion("Lunavo-iOS-0.1.10000-unsigned.ipa",&a));
  assert(!iosReleaseAssetVersion("Lunavo-iOS-0.1.25-unsigned.ipa.exe",&a));
  assert(iosReleaseAssetURL("https://github.com/vsevolodezz/Lunavo/releases/download/0.1.5/Lunavo-iOS-0.1.25-unsigned.ipa",name));
  assert(!iosReleaseAssetURL("https://github.com/other/Lunavo/releases/download/0.1.5/Lunavo-iOS-0.1.25-unsigned.ipa",name));
  assert(!iosReleaseAssetURL("https://github.com/vsevolodezz/Lunavo/releases/download/../Lunavo-iOS-0.1.25-unsigned.ipa",name));
  assert(!iosReleaseAssetURL("https://github.com/vsevolodezz/Lunavo/releases/download/0.1.5/Lunavo-iOS-0.1.25-unsigned.ipa?x=1",name));
  assert(!iosReleaseAssetURL("https://github.com/vsevolodezz/Lunavo/releases/download/0.1.5/Lunavo-iOS-0.1.26-unsigned.ipa",name));
  // Actual unified-release asset, not the Windows tag or another platform.
  IOSReleaseVersion best={0,1,25};
  assert(!iosReleaseCandidate("Lunavo-Windows-0.1.5-x64-portable.zip","https://github.com/vsevolodezz/Lunavo/releases/download/0.1.5/Lunavo-Windows-0.1.5-x64-portable.zip",0,&best));
  assert(!iosReleaseCandidate(name,"https://github.com/vsevolodezz/Lunavo/releases/download/0.1.5/Lunavo-iOS-0.1.25-unsigned.ipa",0,&best));
  assert(iosReleaseCandidate("Lunavo-iOS-0.1.26-unsigned.ipa","https://github.com/vsevolodezz/Lunavo/releases/download/0.1.5/Lunavo-iOS-0.1.26-unsigned.ipa",0,&best));
  assert(best.patch==26&&!iosReleaseCandidate(name,"https://github.com/vsevolodezz/Lunavo/releases/download/0.1.5/Lunavo-iOS-0.1.25-unsigned.ipa",0,&best));
  assert(iosReleaseVersionString("0.1.26",&a)&&a.patch==26&&!iosReleaseVersionString("0.1.26-beta",&a));
  assert(iosReleaseStable(1,1,1)&&!iosReleaseStable(0,1,1)&&!iosReleaseStable(1,0,1)&&!iosReleaseStable(1,1,0));
  assert(iosReleaseCheckDue(1,0,100,0,1,0));
  assert(!iosReleaseCheckDue(0,0,11000,100,11000,100)&&!iosReleaseCheckDue(1,1,11000,100,11000,100));
  assert(!iosReleaseCheckDue(1,0,10899,100,50,0)&&iosReleaseCheckDue(1,0,10900,100,50,0));
  assert(!iosReleaseCheckDue(1,0,50,100,200,100)&&iosReleaseCheckDue(1,0,50,100,10900,100));
  assert(iosReleaseCheckDue(1,0,50,100,5,0)); // cold-launch clock reset cannot suppress checks indefinitely
  // Full player/timed lyrics keep their existing layout. Root banner reserves a 44pt button and 20pt caveat.
  assert(iosUpdateBannerHeight(0,1)==68&&iosUpdateBannerHeight(1,1)==0&&iosUpdateBannerHeight(0,0)==0);
  for(int h=568;h<=900;h++){
    int bodyTop=44+8+66+iosUpdateBannerHeight(0,1),miniTop=h-34-6-48-8-76;
    assert(miniTop-bodyTop>=206);
  }
  // Unified release is now the same actual semver across platforms; never use another asset.
  IOSReleaseVersion unified={0,4,0};
  assert(!iosReleaseCandidate("Lunavo-iOS-0.4.0-unsigned.ipa","https://github.com/vsevolodezz/Lunavo/releases/download/0.4.0/Lunavo-iOS-0.4.0-unsigned.ipa",0,&unified));
  assert(!iosReleaseCandidate("Lunavo-Android-0.4.1.apk","https://github.com/vsevolodezz/Lunavo/releases/download/0.4.1/Lunavo-Android-0.4.1.apk",0,&unified));
  assert(iosReleaseCandidate("Lunavo-iOS-0.4.1-unsigned.ipa","https://github.com/vsevolodezz/Lunavo/releases/download/0.4.1/Lunavo-iOS-0.4.1-unsigned.ipa",0,&unified)&&unified.minor==4&&unified.patch==1);
  // Stable asset name must match the exact repository + release tag, not just its prefix.
  IOSReleaseVersion current={0,4,2};
  assert(iosReleaseCandidate("Lunavo.ipa",LUNAVO_RELEASE_DOWNLOAD "v0.4.3/Lunavo.ipa","v0.4.3",&current));
  assert(current.patch==3&&!iosReleaseCandidate("Lunavo.ipa",LUNAVO_RELEASE_DOWNLOAD "v0.4.3/Lunavo.ipa","v0.4.3",&current));
  assert(iosReleaseCandidate("Lunavo.ipa",LUNAVO_RELEASE_DOWNLOAD "0.5.0/Lunavo.ipa","0.5.0",&current));
  assert(!iosReleaseCandidate("Lunavo.ipa",LUNAVO_RELEASE_DOWNLOAD "0.5.10/Lunavo.ipa","0.5.1",&current));
  assert(!iosReleaseCandidate("Lunavo.ipa",LUNAVO_RELEASE_DOWNLOAD "v0.6.0-beta/Lunavo.ipa","v0.6.0-beta",&current));
  assert(!iosReleaseCandidate("Lunavo.ipa",LUNAVO_RELEASE_DOWNLOAD "v0.6.0/Lunavo.ipa",0,&current));
  assert(!iosReleaseCandidate("Lunavo.ipa","https://example.org/v0.6.0/Lunavo.ipa","v0.6.0",&current));
  assert(!iosReleaseCandidate("Lunavo.ipa",LUNAVO_RELEASE_DOWNLOAD "v0.6.0/Lunavo.ipa?x=1","v0.6.0",&current));
  return 0;
}
