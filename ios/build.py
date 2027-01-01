"""Build Lunavo for iPhone, using the Apple SDK on macOS and LLVM on Windows."""
from pathlib import Path
import os, plistlib, subprocess, zipfile
from private_compile import compile_private

root = Path(__file__).resolve().parents[1]
os.chdir(root)
out = Path("target/iphone")
out.mkdir(parents=True, exist_ok=True)
llvm = Path(os.environ["LLVM_BIN"]) if "LLVM_BIN" in os.environ else root.parent/".tools/mingw/bin"
def run(tool, *args):
    subprocess.run([str(llvm/tool), *args], check=True)

flags = ["-target","arm64-apple-ios15.0","-fobjc-arc","-fblocks","-Oz","-Wall","-Werror=return-type"]
# Text stubs supply link-time names only. iOS supplies the system frameworks.
def stub(name, symbols, classes=()):
    path = name if name.startswith("/") else f"/System/Library/Frameworks/{name}.framework/{name}"
    file = out/(Path(name).name+".tbd")
    exports = list(symbols.split())
    for cls in classes:
        exports.extend(["_OBJC_CLASS_$_"+cls, "_OBJC_METACLASS_$_"+cls])
    file.write_text("--- !tapi-tbd\ntbd-version: 4\ntargets: [ arm64-ios ]\ninstall-name: "+path+"\nexports:\n  - targets: [ arm64-ios ]\n    symbols: "+repr(exports)+"\n...\n", encoding="ascii")
    return file

libs = [
    stub("/usr/lib/libSystem.B.dylib", "_bzero _memcpy ___exp10 ___sincos_stret _sin _cos _pow _floor _atan2 _calloc _free _sqrt _CCHmac _time _arc4random_uniform __Block_object_assign __Block_object_dispose __NSConcreteStackBlock __NSConcreteGlobalBlock __Unwind_Resume ___stack_chk_fail ___stack_chk_guard dyld_stub_binder"),
    stub("/usr/lib/libobjc.A.dylib", "___objc_personality_v0 _objc_autoreleaseReturnValue _objc_copyWeak _objc_destroyWeak _objc_initWeak _objc_loadWeakRetained _objc_retainBlock _objc_retain _objc_retainAutoreleaseReturnValue __objc_empty_cache _objc_terminate _OBJC_EHTYPE_id _objc_begin_catch _objc_end_catch _objc_exception_rethrow _objc_alloc _objc_alloc_init _objc_autoreleasePoolPop _objc_autoreleasePoolPush _objc_msgSend _objc_msgSendSuper2 _objc_release _objc_retainAutoreleasedReturnValue _objc_storeWeak _objc_storeStrong _objc_setProperty_nonatomic_copy _objc_unsafeClaimAutoreleasedReturnValue", ["NSObject"]),
    stub("CoreFoundation", "_CFRelease ___CFConstantStringClassReference _kCFBooleanTrue _kCFBooleanFalse"),
    stub("Security", "_SecItemCopyMatching _SecItemAdd _SecItemUpdate _SecItemDelete _kSecClass _kSecClassGenericPassword _kSecAttrService _kSecAttrAccount _kSecValueData _kSecReturnData _kSecAttrAccessible _kSecAttrAccessibleWhenUnlockedThisDeviceOnly"),
    stub("Foundation", "_NSRunLoopCommonModes _NSHomeDirectory _NSFileType _NSFileTypeRegular _NSFileSize", "NSNull NSUUID NSISO8601DateFormatter NSBundle NSFileCoordinator NSHTTPURLResponse NSMutableData NSMutableDictionary NSURLSessionConfiguration NSMutableAttributedString NSCache NSMutableSet NSArray NSCharacterSet NSData NSDictionary NSDate NSFileManager NSJSONSerialization NSFileHandle NSMutableArray NSMutableURLRequest NSNotificationCenter NSNumber NSOperationQueue NSRunLoop NSString NSThread NSTimer NSURL NSURLSession NSURLSessionWebSocketMessage NSUserDefaults".split()),
    stub("QuartzCore", "_CACurrentMediaTime", ["CALayer","CAShapeLayer","CATransaction","CAGradientLayer","CATransition","CABasicAnimation"]),
    stub("CoreGraphics", "_CGColorSpaceCreateDeviceRGB _CGColorSpaceRelease _CGBitmapContextCreate _CGContextDrawImage _CGContextRelease _CGImageGetWidth _CGImageGetHeight _CGBitmapContextCreateImage _CGImageRelease _CGBitmapContextGetData _CGBitmapContextGetWidth _CGBitmapContextGetHeight"),
    stub("UIKit", "_NSForegroundColorAttributeName _NSFontAttributeName _NSUnderlineStyleAttributeName _UIApplicationMain _UIImageJPEGRepresentation _UIAccessibilityIsReduceMotionEnabled _UIAccessibilityPostNotification _UIAccessibilityAnnouncementNotification _UIAccessibilityTraitSelected _UIAccessibilityTraitButton", "UIAlertAction UIAlertController UIBezierPath UIApplication UIImageSymbolConfiguration UIPasteboard UIButton UIColor UIFont UIFontMetrics UIImage UIImageView UILabel UIResponder UIScrollView UISlider UISwitch UITextField UIView UIViewController UIWindow UIWindowScene UIPanGestureRecognizer UITapGestureRecognizer UILongPressGestureRecognizer UISheetPresentationControllerDetent UIAccessibilityCustomAction UIDocumentPickerViewController".split()),
    stub("ImageIO","_CGImageSourceCreateWithData _CGImageSourceCopyPropertiesAtIndex _CGImageSourceCreateThumbnailAtIndex _kCGImagePropertyPixelWidth _kCGImagePropertyPixelHeight _kCGImageSourceCreateThumbnailFromImageAlways _kCGImageSourceCreateThumbnailWithTransform _kCGImageSourceShouldCacheImmediately _kCGImageSourceThumbnailMaxPixelSize"),
    stub("JavaScriptCore", "", ["JSContext","JSValue"]),
    stub("AVFoundation", "_AVAudioSessionInterruptionNotification _AVAudioSessionInterruptionTypeKey _AVAudioSessionInterruptionOptionKey _AVAudioSessionRouteChangeNotification _AVAudioSessionRouteChangeReasonKey _AVAudioSessionMediaServicesWereResetNotification", ["AVPlayer","AVPlayerItem","AVAudioSession","AVMutableAudioMix","AVMutableAudioMixInputParameters"]),
    stub("MediaToolbox","_MTAudioProcessingTapCreate _MTAudioProcessingTapGetStorage _MTAudioProcessingTapGetSourceAudio"),
    stub("MediaPlayer", "_MPMediaItemPropertyArtwork _MPMediaItemPropertyTitle _MPMediaItemPropertyArtist _MPMediaItemPropertyPlaybackDuration _MPNowPlayingInfoPropertyElapsedPlaybackTime _MPNowPlayingInfoPropertyPlaybackRate", ["MPMediaItemArtwork","MPRemoteCommandCenter","MPNowPlayingInfoCenter","MPVolumeView"]),
]
if os.sys.platform == 'darwin':
    compile_private(["xcrun","--sdk","iphoneos","clang",*flags,"-DWITH_APPLE_SDK","ios/main.m",
        "-framework","UIKit","-framework","Foundation","-framework","AVFoundation","-framework","QuartzCore","-framework","CoreGraphics","-framework","Security","-framework","CoreFoundation","-framework","MediaPlayer","-framework","MediaToolbox","-framework","JavaScriptCore","-framework","ImageIO",
        "-Wl,-no_adhoc_codesign","-o",out/"Lunavo"])
else:
    if os.name == "nt":
        flags.append("-fno-objc-constant-literals")
    compile_private([str(llvm/"clang"),*flags,"-c","ios/main.m","-o",out/"main.o"])
    run("ld.lld","-flavor","darwin","-arch","arm64","-platform_version","ios","15.0","17.0","-no_adhoc_codesign","-o",out/"Lunavo",out/"main.o",*libs)
info = dict(CFBundleExecutable="Lunavo",CFBundleName="Lunavo",CFBundleDisplayName="Lunavo",
    CFBundleIdentifier="com.vsevolodezz.lunavo",CFBundlePackageType="APPL",
    CFBundleShortVersionString="0.5.1",CFBundleVersion="69",CFBundleInfoDictionaryVersion="6.0",
    UIBackgroundModes=["audio"],UIFileSharingEnabled=True,LSSupportsOpeningDocumentsInPlace=True,
    UIApplicationSceneManifest=dict(UIApplicationSupportsMultipleScenes=False,
        UISceneConfigurations=dict(UIWindowSceneSessionRoleApplication=[
            dict(UISceneConfigurationName="Default",UISceneDelegateClassName="LunavoScene",
                 UISceneClassName="UIWindowScene")])),
    CFBundleDevelopmentRegion="ru",CFBundleSupportedPlatforms=["iPhoneOS"],MinimumOSVersion="15.0",
    UIDeviceFamily=[1],LSRequiresIPhoneOS=True,UILaunchScreen={},
    UISupportedInterfaceOrientations=["UIInterfaceOrientationPortrait"],
    CFBundleIcons={"CFBundlePrimaryIcon":{"CFBundleIconFiles":["AppIcon60x60"]}})
ipa = Path("target/Lunavo-unsigned.ipa")
with zipfile.ZipFile(ipa,"w") as archive:
    def add(name,data,mode=0o644):
        item=zipfile.ZipInfo("Payload/Lunavo.app/"+name)
        item.create_system=3
        item.external_attr=(0o100000|mode)<<16
        archive.writestr(item,data,compress_type=zipfile.ZIP_DEFLATED)
    add("Info.plist",plistlib.dumps(info))
    add("Lunavo",(out/"Lunavo").read_bytes(),0o755)
    add("LunavoMaterial.js",Path("ios/material/theme.js").read_bytes())
    add("Material-LICENSE.txt",Path("ios/material/LICENSE").read_bytes())
    add("Icon180.png",Path("assets/Icon180.png").read_bytes())
    for scale in [2,3]:
        add(f"AppIcon60x60@{scale}x.png",Path(f"assets/Icon{scale*60}.png").read_bytes())
with zipfile.ZipFile(ipa) as archive:
    assert archive.testzip() is None
    assert plistlib.loads(archive.read("Payload/Lunavo.app/Info.plist"))==info
    import struct
    entry=archive.getinfo("Payload/Lunavo.app/Lunavo")
    assert (entry.external_attr >> 16) & 0o111
    binary=archive.read(entry)
    magic,cpu,_,kind,count=struct.unpack_from("<5I",binary)
    assert (magic,cpu,kind)==(0xfeedfacf,0x100000c,2)
    pos=32
    commands=set()
    selectors=set()
    for _ in range(count):
        cmd,size=struct.unpack_from("<II",binary,pos)
        assert size>=8 and pos+size<=len(binary)
        if cmd==0x32:
            assert struct.unpack_from("<I",binary,pos+8)[0]==2
        if cmd==0x19:  # LC_SEGMENT_64, inspect Objective-C selector strings
            sections=struct.unpack_from("<I",binary,pos+64)[0]
            assert 72+80*sections<=size
            for section in range(sections):
                start=pos+72+80*section
                if binary[start:start+16].split(b"\0",1)[0]==b"__objc_methname":
                    _,length,offset=struct.unpack_from("<QQI",binary,start+32)
                    assert offset+length<=len(binary)
                    selectors.update(binary[offset:offset+length].split(b"\0"))
        commands.add(cmd)
        pos+=size
    assert {0x32,0x80000028}<=commands and 0x1d not in commands
    # UIKit's BOOL getters use these selectors, even for dot-property syntax.
    # The 0.1.16 cross-build emitted hidden instead of isHidden and crashed at launch.
    assert {b"isHidden",b"setHidden:",b"isTracking",b"isOn",b"isDragging",b"isDecelerating"}<=selectors
    assert not {b"hidden",b"tracking",b"on",b"dragging",b"decelerating"}&selectors
    assert {b"preferredContentSizeCategory",b"defaultMetrics",b"scaledFontForFont:",b"seekChanged:",b"setIsAccessibilityElement:",b"objectForInfoDictionaryKey:",b"checkForUpdate",b"pauseUpdateCheck",b"setShowsVolumeSlider:",b"setVolumeThumbImage:forState:",b"accessibilityPerformEscape",b"setModalTransitionStyle:"}<=selectors
    assert b"setOutputVolume:" not in selectors and b"volume:" not in selectors
    assert b"DialogProof-" not in binary and b"assertPlaylistFormAndSave:width:height:" not in selectors
    assert b"LunavoPreviewProfile" not in binary and b"LunavoPreviewLyrics" not in binary and b"LunavoPreviewNow" not in binary and b"LunavoPreviewRooms" not in binary and b"LunavoPreviewRoomDetail" not in binary
    # Stable and test distribution binaries must both exclude native QA and
    # misleading old UI; source changes require intentional fixture updates.
    forbidden = (b"LunavoPreviewSilence", b"fixture-room-123", b"fixture:server-returned-room-seed",
                 b"previewLibraryAudit", b"previewRoomProof", b"historyReportSummary",
                 b"showLocalRecent", b"restoreRecent", b"/playlists/collective/join")
    assert not any(term in binary for term in forbidden)
    obsolete = ("Нет активных собеседников", "Пока нет активных участников", "Слушаете с",
                "С кем слушать?", "Совместные плейлисты")
    assert not any(term.encode(enc) in binary for term in obsolete for enc in ("utf-8","utf-16le"))
    required = ("Совместная волна", "Выберите волну", "Ожидает принятия", "Участники")
    assert all(any(term.encode(enc) in binary for enc in ("utf-8","utf-16le")) for term in required)

    assert {b"removeObserver:name:object:",b"timeControlStatus",b"userInfo",b"isMainThread",b"audioInterrupted:",b"audioRouteChanged:",b"audioServicesReset:"}<=selectors
    assert b"removeObserver:" not in selectors
    assert {b"snapshotViewAfterScreenUpdates:",b"invokeMethod:withArguments:",b"toUInt32",b"toArray",b"evaluateScript:",b"setScrollEnabled:",b"setAccessibilityElementsHidden:",b"timerWithTimeInterval:repeats:block:",b"addTimer:forMode:",b"setContents:",b"insertSubview:aboveSubview:",b"initWithTarget:action:",b"setMaximumNumberOfTouches:",b"translationInView:",b"velocityInView:",b"gestureRecognizerShouldBegin:",b"setCancelsTouchesInView:",b"setDelaysTouchesEnded:",b"addGestureRecognizer:",b"initWithName:target:selector:",b"setAccessibilityCustomActions:"}<=selectors
    assert {b"setNumberOfTapsRequired:",b"requireGestureRecognizerToFail:",b"setMinimumPressDuration:",b"primaryTap:",b"menuTap:",b"menuHold:",b"accessibilityActivate",b"menuAccessible:",b"productForm:",b"setModalTransitionStyle:",b"setAccessibilityViewIsModal:",b"dismissViewControllerAnimated:completion:",b"rowTrackMenu:"}<=selectors
    assert {b"showManagedPlaylists",b"openPlaylistSongs:",b"menuLoadOwnPlaylists:",b"menuLoadPlaylistTracks:completion:",b"menuDeleteOwnPlaylist:completion:",b"menuCreatePlaylist:track:completion:",b"menuAddTrack:toPlaylist:completion:",b"trackWavePinned:",b"setTrackWavePin:pinned:",b"dislikeTrack:",b"openMusicDetails:artist:focus:",b"requestWave:station:",b"chooseRow:",b"deleteManagedPlaylist",b"openPinnedWave:"}<=selectors
    assert b"currentTrackMenu" not in selectors
    assert b"ImageIO.framework" in binary and b"JavaScriptCore.framework" in binary and archive.read("Payload/Lunavo.app/LunavoMaterial.js")==Path("ios/material/theme.js").read_bytes()
    assert b"WebKit.framework" not in binary and b"WKWebView" not in binary
    assert all(x in binary for x in (b"UIKit.framework",b"AVFoundation.framework",b"LunavoScene",b"LunavoDelegate"))
    print(ipa,archive.namelist())






