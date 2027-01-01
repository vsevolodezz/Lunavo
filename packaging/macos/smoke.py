"""Exercise the actual mounted libraries offline, using only generated test signals."""
from ctypes import CDLL, c_char_p, c_int, c_void_p
from pathlib import Path
import sys
import os
import platform
import subprocess
import tempfile

app = Path(sys.argv[1])
frameworks = app / "Contents/Frameworks"
mpv = CDLL(str(frameworks / "libmpv.2.dylib"))
mpv.mpv_create.restype = c_void_p
mpv.mpv_set_option_string.argtypes = [c_void_p, c_char_p, c_char_p]
mpv.mpv_initialize.argtypes = [c_void_p]
mpv.mpv_initialize.restype = c_int
mpv.mpv_terminate_destroy.argtypes = [c_void_p]
mpv.mpv_terminate_destroy.restype = None
handle = mpv.mpv_create()
if not handle:
    raise RuntimeError("mpv_create failed")
try:
    for name, value in ((b"ao", b"null"), (b"vid", b"no"), (b"config", b"no"),
                        (b"load-scripts", b"no"), (b"tls-verify", b"yes")):
        if mpv.mpv_set_option_string(handle, name, value) < 0:
            raise RuntimeError(f"libmpv rejected test option: {name!r}")
    if mpv.mpv_initialize(handle) < 0:
        raise RuntimeError("could not initialize libmpv")
finally:
    mpv.mpv_terminate_destroy(handle)

filters = sorted(frameworks.glob("libavfilter*.dylib"))
if len(filters) != 1:
    raise RuntimeError(f"expected exactly one libavfilter, found: {filters}")
avfilter = CDLL(str(filters[0]))
avfilter.avfilter_get_by_name.argtypes = [c_char_p]
avfilter.avfilter_get_by_name.restype = c_void_p
for name in (b"astats", b"equalizer"):
    if not avfilter.avfilter_get_by_name(name):
        raise RuntimeError(f"missing audio filter: {name!r}")
print("Mounted DMG: libmpv initializes, astats and equalizer available.")

# Exercise the packaged application's real library discovery, not a configured
# DYLD path or a library found in the runner's checkout.
env = os.environ.copy()
for key in list(env):
    if key.startswith("DYLD_") or key == "YAMUSIC_LIBMPV":
        env.pop(key)
env["YAMUSIC_NO_REPORT"] = "1"
with tempfile.TemporaryDirectory(prefix="lunavo-runtime-") as directory:
    result = subprocess.run([app / "Contents/MacOS/Lunavo", "--verify-engine"],
                            check=True, capture_output=True, text=True, timeout=30,
                            cwd=directory, env=env)
    if not any(Path(line).resolve().parent == frameworks.resolve()
               for line in result.stdout.splitlines()):
        raise RuntimeError("App did not load the bundled libmpv")
print("Packaged Lunavo executable located and initialized its bundled engine.")

# Run the same player's slider-drag regression against the exact dylib in this
# DMG, not a Homebrew installation. The fixture generates local WAV tones.
target = {"arm64": "aarch64", "x86_64": "x86_64"}[platform.machine()] + "-apple-darwin"
env["YAMUSIC_LIBMPV"] = str((frameworks / "libmpv.2.dylib").resolve(strict=True))
# Cargo recompiles the provider crate for this offline test; never supply production config.
test_env = dict(env,
    LUNAVO_YM_CLIENT_ID="fixture1",
    LUNAVO_YM_CLIENT_SECRET="fixture2",
    LUNAVO_YM_CLIENT="fixture3",
    LUNAVO_YM_SIGN_CLIENT="fixture4",
    LUNAVO_YM_SIGN_KEY="fixture5",
    LUNAVO_YM_LYRICS_SIGN_KEY="fixture6",
)
subprocess.run(
    ["cargo", "+1.101.0", "test", "--offline", "--locked", "--release", "--target", target,
     "-p", "ym-player", "--test", "live_mpv", "--", "--exact", "equalizer_changes_signal_and_bypasses", "--nocapture"],
    cwd=Path(__file__).resolve().parents[2], env=test_env, check=True, timeout=600,
)
print("Mounted DMG: current EQ drag, sample-rate change and flat bypass passed with local tones.")
