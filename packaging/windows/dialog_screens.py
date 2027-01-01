"""Capture actual offline desktop dialog fixtures from the reviewed EXE.

The optional authenticated, hash-pinned Qt WGL fallback is QA-only.
Never copy it into the deliverable. No user login or audio is needed.
"""
from pathlib import Path
import hashlib, os, shutil, struct, subprocess, tempfile, urllib.request
def failure_tag(stderr):
    line = stderr.decode("utf-8", "replace").casefold()
    markers = (("gl-config", ("found no glutin configs", "failed to find a matching configuration for creating glutin config")),
               ("gl-context", ("glutin error:", "egui_glow requires opengl")),
               ("window-system", ("winit eventlooperror", "os error at", "failed to create hicon")),
               ("media-engine", ("не удалось запустить плеер", "libmpv")),
               ("panic", ("panicked at",)))
    return next((tag for tag, texts in markers if any(x in line for x in texts)), "unknown" if stderr else "no-stderr")
QT_URL = "https://download.qt.io/development_releases/prebuilt/llvmpipe/windows/opengl32sw-64-mesa_11_2_2-signed_sha256.7z"
QT_ARCHIVE_SHA = "c61f801c1760aa24b02c7a8354323cddf368b86f8f5c34b50b3b224f7d728afd"
QT_DRIVER_SHA = "b04de4541863bc7d8879040a78889c4849c1b1da2784c4630f734c146c2998ce"
QT_SIGNER = "1013009051124CA0EDE0A0363CF650146A272C0F"
def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
def clean_env():
    prefixes=("YAMUSIC_","LUNAVO_","GITHUB_","ACTIONS_","GLUTIN_","MESA_","LIBGL_","GALLIUM_","EGL_")
    return {k:v for k,v in os.environ.items() if not k.upper().startswith(prefixes) and k.upper()!="GH_TOKEN"}
def prepare_software(base, exe, dll):
    archive=base/"qt-driver.7z"
    with urllib.request.urlopen(QT_URL, timeout=30) as resp:
        data=resp.read(6*1024*1024+1)
    if len(data)>6*1024*1024 or hashlib.sha256(data).hexdigest()!=QT_ARCHIVE_SHA:
        raise RuntimeError("Qt WGL archive SHA256 mismatch")
    archive.write_bytes(data)
    stage=base/"app"; stage.mkdir()
    subprocess.run([r"C:\Program Files\7-Zip\7z.exe","e",str(archive),"-o"+str(stage),"-y","opengl32sw.dll"],
                   env=clean_env(),check=True,timeout=60,capture_output=True)
    source=stage/"opengl32sw.dll"
    if sha(source)!=QT_DRIVER_SHA:
        raise RuntimeError("Qt WGL DLL SHA256 mismatch")
    # Require the verified Qt Authenticode identity/timestamp, not just file naming.
    env=clean_env()
    env.update(LUNAVO_QA_DRIVER_PATH=str(source),LUNAVO_QA_SIGNER=QT_SIGNER)
    sig=subprocess.run(["pwsh","-NoLogo","-NoProfile","-NonInteractive","-Command",
                        "$s=Get-AuthenticodeSignature -LiteralPath $env:LUNAVO_QA_DRIVER_PATH; "
                        "if ($s.Status -ne 'Valid' -or !$s.TimeStamperCertificate -or "
                        "$s.SignerCertificate.Thumbprint -ne $env:LUNAVO_QA_SIGNER) "
                        "{ Write-Output $s.Status; exit 1 }; exit 0"],
                       env=env,capture_output=True,timeout=60)
    if sig.returncode:
        raise RuntimeError("Qt WGL Authenticode/timestamp validation failed")
    # glutin 0.32.3 uses static opengl32 imports as well as a dynamic DLL path.
    # Use ordinary app-local loading only in a private copy of the exact EXE.
    driver=stage/"opengl32.dll"
    source.rename(driver)
    app=stage/exe.name; mpv=stage/dll.name
    shutil.copyfile(exe,app); shutil.copyfile(dll,mpv)
    if sha(exe)!=sha(app) or sha(dll)!=sha(mpv):
        raise RuntimeError("QA copies differ from built binaries")
    return app,mpv,driver
class ChildFailure(RuntimeError):
    def __init__(self, scene, cp):
        self.tag=failure_tag(cp.stderr)
        super().__init__(f"{scene}: child exit {cp.returncode} (0x{cp.returncode & 0xffffffff:08x}), diagnostic={self.tag}")
def capture(exe, dll, dst, runner=subprocess.run, driver=None):
    scenes = ("api-rooms","api-create","api-rename","api-leave","api-playlist-create","api-artist-confirm")
    if dst.exists(): raise FileExistsError("Use a new screenshot output directory")
    images, shape, seen = [], None, set()
    with tempfile.TemporaryDirectory(prefix="lunavo-scenes-") as tmp:
        base=Path(tmp)
        env=clean_env()
        env.update(YAMUSIC_NO_REPORT="1",YAMUSIC_AO="null",YAMUSIC_LIBMPV=str(dll))
        if driver is not None:
            env.update(GLUTIN_WGL_OPENGL_DLL=str(driver),GALLIUM_DRIVER="llvmpipe")
        for scene in scenes:
            work=base/scene; (work/".tools").mkdir(parents=True)
            cp=runner([str(exe),"--smoke-test",scene],cwd=work,env=env,capture_output=True,timeout=60)
            if cp.returncode:
                raise ChildFailure(scene,cp)
            pic=work/".tools"/"preview.png"
            if not pic.is_file():
                raise RuntimeError(f"{scene}: child exited 0 but emitted no screenshot")
            data=pic.read_bytes()
            if len(data)<1000 or data[:16]!=b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR":
                raise ValueError(f"{scene}: invalid PNG")
            size=struct.unpack(">II",data[16:24])
            digest=hashlib.sha256(data).digest()
            if size[0]<320 or size[1]<240 or (shape and size!=shape) or digest in seen:
                raise ValueError(f"{scene}: invalid dimensions or duplicate capture")
            shape=size; seen.add(digest); images.append((pic,scene))
        dst.mkdir(parents=True, exist_ok=False)
        for src,scene in images:
            shutil.copyfile(src,dst/f"{scene}.png")
    print(f"{len(images)} distinct offline Windows screenshots, {shape}")
def capture_with_fallback(exe,dll,dst):
    source_hash=sha(exe)
    try:
        capture(exe,dll,dst)
    except ChildFailure as err:
        if err.tag not in ("gl-context","gl-config"):
            raise
        # The default Windows graphics test really failed. Report it even if
        # the same executable subsequently succeeds with a QA-only driver.
        print(f"::warning::Default Windows graphics smoke FAILED: {err}; attempting isolated software WGL QA")
        with tempfile.TemporaryDirectory(prefix="lunavo-software-wgl-") as tmp:
            app,mpv,driver=prepare_software(Path(tmp),exe,dll)
            capture(app,mpv,dst,driver=driver)
        renderer="Default Windows graphics: FAILED ("+str(err)+")\nWindows native QA with temporary Qt llvmpipe WGL driver: PASSED\nQt driver SHA256: "+QT_DRIVER_SHA+"\nNo hardware/default driver success claimed.\n"
    else:
        renderer="Default Windows graphics: PASSED (no custom WGL override)\n"
    if sha(exe)!=source_hash:
        raise RuntimeError("Built EXE changed during QA")
    (dst/"RENDERER.txt").write_text(renderer+"Built EXE SHA256: "+source_hash+"\n",encoding="ascii")
    print(renderer)
if __name__=="__main__":
    release=Path("target/release").resolve()
    dst=Path("target/dialog-shots")
    capture_with_fallback((release/"lunavo.exe").resolve(strict=True),(release/"libmpv-2.dll").resolve(strict=True),dst)
    (dst/"SOURCE.txt").write_text(os.environ["SOURCE_SHA"]+"\n",encoding="ascii")
