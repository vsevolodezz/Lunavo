"""Capture actual app-rendered screenshots from the mounted macOS build (no sign-in)."""
import argparse
from collections import Counter
import hashlib
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile

SCENES = ("api-rooms", "api-create", "api-rename", "api-leave", "api-playlist-create", "api-artist-confirm")


def dimensions(path):
    with path.open("rb") as stream:
        header = stream.read(24)
    if len(header) != 24 or header[:16] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR":
        raise ValueError(f"{path}: not a PNG screenshot")
    return struct.unpack(">II", header[16:])


def capture(app, out):
    binary = (app / "Contents/MacOS/Lunavo").resolve(strict=True)
    out.mkdir(parents=True, exist_ok=True)
    if any((out / f"{scene}.png").exists() for scene in SCENES):
        raise FileExistsError("Use a new screenshot output directory")
    with tempfile.TemporaryDirectory(prefix="lunavo-dialog-scenes-") as temp:
        stage = Path(temp)
        home = stage / "home"
        home.mkdir()
        # Smoke mode disables credential loading, session persistence, reporting
        # and update checks. No system screenshot/Accessibility permissions needed.
        env = {k: v for k, v in os.environ.items()
               if not k.startswith(("YAMUSIC_", "DYLD_", "LUNAVO_"))}
        env.update(HOME=str(home), CFFIXED_USER_HOME=str(home), YAMUSIC_NO_REPORT="1", YAMUSIC_AO="null")
        def render(scene, retry=False):
            work = stage / (f"{scene}-retry" if retry else scene)
            (work / ".tools").mkdir(parents=True)
            subprocess.run([binary, "--smoke-test", scene], cwd=work, env=env, check=True, timeout=60)
            image = work / ".tools/preview.png"
            return image, dimensions(image)

        captures = [render(scene) for scene in SCENES]
        sizes = [size for _, size in captures]
        width, height = zip(*sizes)
        if min(width) < 320 or min(height) < 240 or max(width) > 960 or max(height) > 640:
            raise ValueError(f"Unexpected screenshot dimensions: {sizes}")
        if len(set(sizes)) > 1:
            # Retry a tiny height discrepancy on the macOS window manager, not
            # a different layout. Never pad/crop/resize evidence or accept a
            # mismatched set merely because the files hash differently.
            expected, count = Counter(sizes).most_common(1)[0]
            if len(set(width)) != 1 or max(height) - min(height) > 3 or count <= len(SCENES) // 2:
                raise ValueError(f"Unexpected screenshot dimensions: {sizes}")
            for i, size in enumerate(sizes):
                if size != expected:
                    captures[i] = render(SCENES[i], retry=True)
            sizes = [size for _, size in captures]
            if any(size != expected for size in sizes):
                raise ValueError(f"Unstable screenshot dimensions after one retry: {sizes}")
        images = [image for image, _ in captures]
        if len({hashlib.sha256(image.read_bytes()).digest() for image in images}) != len(SCENES):
            raise ValueError("Two scenes produced identical screenshots")
        for scene, image in zip(SCENES, images):
            shutil.copyfile(image, out / f"{scene}.png")
        print(f"Captured {len(images)} distinct {sizes[0]} screenshots. Review modal content visually.")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("app", type=Path)
    p.add_argument("output", type=Path)
    args = p.parse_args()
    capture(args.app, args.output)
