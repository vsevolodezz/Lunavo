#!/usr/bin/env python3
"""Build a relocatable macOS app and Finder drag-to-Applications DMG."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import os
import plistlib
import re
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
MIN_OS = "12.0"


def run(*args, capture=False, **kw):
    result = subprocess.run([str(x) for x in args], check=True, text=True,
                            capture_output=capture, **kw)
    return result.stdout if capture else result.returncode


def digest(path):
    hash_ = sha256()
    with Path(path).open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hash_.update(chunk)
    return hash_.hexdigest()


def dependencies(output):
    return sorted(set(re.findall(r"^\s*(.*?)\s+\(compatibility version ", output, re.M)))


def system_path(path):
    return path.startswith(("/usr/lib/", "/System/Library/Frameworks/",
                            "/System/Library/PrivateFrameworks/"))


def relocate(path, names):
    # The upstream collection is libmpv's transitive dylib closure. Require all
    # non-system load commands to resolve within this app, never to Homebrew.
    old = dependencies(run("otool", "-L", path, capture=True))
    old_id = run("otool", "-D", path, capture=True).splitlines()[-1].strip()
    for dep in old:
        if dep == old_id:
            continue
        if system_path(dep):
            continue
        name = Path(dep).name
        if name not in names:
            raise ValueError(f"{path.name}: dependency not bundled: {dep}")
        new = "@loader_path/" + name
        if dep != new:
            run("install_name_tool", "-change", dep, new, path)
    run("install_name_tool", "-id", "@loader_path/" + path.name, path)
    paths = re.findall(r"cmd LC_RPATH\s+cmdsize \d+\s+path (.*?) \(offset \d+\)",
                       run("otool", "-l", path, capture=True), re.S)
    for old_path in sorted(set(paths)):
        run("install_name_tool", "-delete_rpath", old_path, path)
    validate_loads(path, names)


def validate_loads(path, names):
    for dep in dependencies(run("otool", "-L", path, capture=True)):
        if not (system_path(dep) or (dep.startswith("@loader_path/") and
                                     dep.removeprefix("@loader_path/") in names)):
            raise ValueError(f"{path.name}: non-portable dependency: {dep}")


def minimum_versions(build):
    # LC_BUILD_VERSION also prints a *tool* version (e.g. LD 1115.7).
    # Read only minos or the version attached to LC_VERSION_MIN_MACOSX.
    versions = re.findall(r"^\s*minos\s+(\d+(?:\.\d+)*)\s*$", build, re.M)
    return versions or re.findall(
        r"cmd LC_VERSION_MIN_MACOSX\s+cmdsize \d+\s+version (\d+(?:\.\d+)*)", build)


def architecture(path, arch):
    found = set(run("lipo", "-archs", path, capture=True).split())
    if found != {arch}:
        raise ValueError(f"{path.name}: expected {arch}, got {found}")
    build = run("vtool", "-show-build", path, capture=True)
    # New LC_BUILD_VERSION and older LC_VERSION_MIN_MACOSX are both valid.
    targets = minimum_versions(build)
    if not targets or any(tuple(map(int, x.split("."))) > (12, 0, 0) for x in targets):
        raise ValueError(f"{path.name}: minimum macOS exceeds {MIN_OS}: {targets}")


def icon(resources, stage):
    iconset = stage / "Lunavo.iconset"
    iconset.mkdir()
    for size in (16, 32, 128, 256, 512):
        for factor in (1, 2):
            name = f"icon_{size}x{size}" + ("@2x" if factor == 2 else "") + ".png"
            run("sips", "-z", size * factor, size * factor, REPO / "assets/Icon1024.png",
                "--out", iconset / name)
    run("iconutil", "-c", "icns", iconset, "-o", resources / "Lunavo.icns")


def mpv_entry(names):
    for name in ("libmpv.2.dylib", "libmpv.dylib"):
        if name in names:
            return name
    variants = [name for name in names if re.fullmatch(r"libmpv\.2(?:\.\d+)+\.dylib", name)]
    if len(variants) != 1:
        raise ValueError(f"Expected one libmpv entry, found {variants}")
    return variants[0]


def verify_app(app, arch, exe_hash):
    binary = app / "Contents/MacOS/Lunavo"
    if digest(binary) != exe_hash:
        raise ValueError("DMG executable differs from signed app executable")
    architecture(binary, arch)
    frameworks = app / "Contents/Frameworks"
    names = {path.name for path in frameworks.glob("*.dylib")}
    if not names or not (frameworks / "libmpv.2.dylib").is_file():
        raise ValueError("Bundled libmpv missing")
    validate_loads(binary, set())
    for path in frameworks.glob("*.dylib"):
        if not path.is_symlink():
            architecture(path, arch)
            validate_loads(path, names)
    run("codesign", "--verify", "--deep", "--strict", "--verbose=2", app)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--arch", choices=("arm64", "x86_64"), required=True)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--deps", type=Path, required=True)
    parser.add_argument("--notices", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    version = re.search(r'^version\s*=\s*"([^"]+)"',
                        (REPO / "crates/native/Cargo.toml").read_text(), re.M).group(1)
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("Invalid app version")
    args.out.mkdir(parents=True, exist_ok=True)
    out = args.out.resolve()
    name = f"Lunavo-macOS-{version}-{args.arch}.dmg"
    with tempfile.TemporaryDirectory(prefix="lunavo-macos-") as temp:
        stage = Path(temp)
        disk = stage / "disk"
        app = disk / "Lunavo.app"
        macos = app / "Contents/MacOS"
        frameworks = app / "Contents/Frameworks"
        resources = app / "Contents/Resources"
        for directory in (macos, frameworks, resources):
            directory.mkdir(parents=True)
        binary = macos / "Lunavo"
        architecture(args.exe, args.arch)
        shutil.copyfile(args.exe, binary)
        binary.chmod(0o755)
        validate_loads(binary, set())

        # Copy only actual dylibs, not the upstream app or other executables.
        libraries = {}
        for src in args.deps.rglob("*.dylib"):
            if src.is_symlink() or not src.is_file():
                continue
            if src.name in libraries or not re.fullmatch(r"lib[\w.+-]+\.dylib", src.name):
                raise ValueError(f"Invalid or duplicate upstream library: {src.name}")
            libraries[src.name] = src
        names = set(libraries)
        entry = mpv_entry(names)
        for name_, src in sorted(libraries.items()):
            architecture(src, args.arch)
            dst = frameworks / name_
            shutil.copyfile(src, dst)
            dst.chmod(0o755)
        for path in sorted(frameworks.glob("*.dylib")):
            relocate(path, names)
            run("codesign", "--force", "--sign", "-", "--timestamp=none", path)
        if "libmpv.2.dylib" not in names:
            (frameworks / "libmpv.2.dylib").symlink_to(entry)

        icon(resources, stage)
        shutil.copytree(args.notices, resources / "ThirdParty")
        shutil.copyfile(REPO / "assets/style/LICENSE-LunavoSymbols.txt",
                        resources / "ThirdParty/LICENSE-LunavoSymbols.txt")
        info = {
            "CFBundlePackageType": "APPL", "CFBundleName": "Lunavo",
            "CFBundleDisplayName": "Lunavo", "CFBundleExecutable": "Lunavo",
            "CFBundleIdentifier": "app.lunavo.desktop",
            "CFBundleShortVersionString": version, "CFBundleVersion": version,
            "CFBundleIconFile": "Lunavo.icns", "LSMinimumSystemVersion": MIN_OS,
            "NSHighResolutionCapable": True, "NSPrincipalClass": "NSApplication",
        }
        (app / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
        run("plutil", "-lint", app / "Contents/Info.plist")
        (disk / "Applications").symlink_to("/Applications")
        (disk / "README.txt").write_text(
            "Lunavo для macOS\n\nПеретащите Lunavo.app в Applications.\n"
            f"Архитектура: {args.arch}; минимум macOS {MIN_OS}.\n"
            "Приложение подписано ad-hoc, без Developer ID и нотарификации; "
            "Gatekeeper может запросить ручное разрешение открытия.\n"
            "Сторонние лицензии и исходники: Lunavo.app/Contents/Resources/ThirdParty.\n",
            encoding="utf-8")
        run("codesign", "--force", "--sign", "-", "--timestamp=none", app)
        exe_hash = digest(binary)
        verify_app(app, args.arch, exe_hash)
        dmg = out / name
        if dmg.exists():
            raise FileExistsError(dmg)
        run("hdiutil", "create", "-volname", "Lunavo", "-srcfolder", disk,
            "-format", "UDZO", dmg)
        run("hdiutil", "verify", dmg)
        mount = stage / "mount"
        mount.mkdir()
        run("hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, dmg)
        try:
            verify_app(mount / "Lunavo.app", args.arch, exe_hash)
            if os.readlink(mount / "Applications") != "/Applications":
                raise ValueError("Missing drag-to-Applications shortcut")
            # Real runtime loading/initialization and local-only filters, no media.
            run("python3", HERE / "smoke.py", mount / "Lunavo.app")
        finally:
            run("hdiutil", "detach", mount)
        (out / (name + ".sha256")).write_text(f"{digest(dmg)}  {name}\n")
        print(f"Verified {args.arch}: {digest(dmg)}  {dmg}")


if __name__ == "__main__":
    main()
