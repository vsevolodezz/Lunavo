"""Validate a Lunavo release before a draft can be created. No network or credentials."""
import argparse
import hashlib
import pathlib
import plistlib
import re
import shutil
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
ASSETS = {
    "lunavo-android-signed": {"Lunavo.apk"},
    "lunavo-windows": {"Lunavo-Setup.exe", "Lunavo-Portable.zip"},
    "lunavo-iphone": {"Lunavo.ipa"},
    "lunavo-macos-arm64": {"Lunavo-macOS-arm64.dmg"},
    "lunavo-macos-x86_64": {"Lunavo-macOS-x64.dmg"},
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def verify_version(version, code):
    require(re.fullmatch(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", version),
            "Expected an X.Y.Z version")
    require(re.fullmatch(r"[1-9][0-9]{0,9}", code) and int(code) <= 2100000000, "Invalid versionCode")
    for filename, pattern, expected in (
        ("crates/native/Cargo.toml", r'^version\s*=\s*"([^"]+)"', version),
        ("android/app/build.gradle.kts", r'^\s*versionName\s*=\s*"([^"]+)"', version),
        ("android/app/build.gradle.kts", r'^\s*versionCode\s*=\s*([0-9]+)', code),
        ("ios/build.py", r'CFBundleShortVersionString\s*=\s*"([^"]+)"', version),
    ):
        match = re.search(pattern, (ROOT / filename).read_text(encoding="utf-8"), flags=re.M)
        require(match and match[1] == expected, f"Version in {filename} does not match dispatch input")


def validate_payload(path, version):
    name = path.name
    if name.endswith((".apk", ".ipa", ".zip")):
        with zipfile.ZipFile(path) as archive:
            require(archive.testzip() is None, f"Bad ZIP integrity: {name}")
            members = set(archive.namelist())
            if name.endswith(".apk"):
                require({"AndroidManifest.xml", "classes.dex"} <= members, "Invalid APK")
            elif name.endswith(".ipa"):
                app = "Payload/Lunavo.app/"
                plist = plistlib.loads(archive.read(app + "Info.plist"))
                require(plist.get("CFBundleIdentifier") == "com.vsevolodezz.lunavo" and
                        plist.get("CFBundleShortVersionString") == version and app + "Lunavo" in members,
                        "IPA bundle identity/version mismatch")
            else:
                require({"lunavo.exe", "libmpv-2.dll", f"source/Lunavo-Windows-{version}.patch"} <= members,
                        "Portable archive missing the expected payload or matching source")
    elif name.endswith(".dmg"):
        with path.open("rb") as stream:
            stream.seek(-512, 2)
            require(stream.read(4) == b"koly", f"Invalid DMG trailer: {name}")
    elif name.endswith(".exe"):
        with path.open("rb") as stream:
            require(stream.read(2) == b"MZ", "Missing Windows executable header")


def stage(source, out, version):
    require(not out.exists(), "Use a fresh staging directory")
    require(set(p.name for p in source.iterdir()) == set(ASSETS), "Missing or unexpected artifact group")
    files = []
    for group, names in ASSETS.items():
        folder = source / group
        require(not folder.is_symlink() and folder.is_dir(), f"Invalid group: {group}")
        require(set(p.name for p in folder.iterdir()) == names, f"Missing or unexpected files in {group}")
        for name in sorted(names):
            p = folder / name
            require(not p.is_symlink() and p.is_file() and p.stat().st_size > 0, f"Invalid file: {name}")
            validate_payload(p, version)
            files.append(p)
    out.mkdir()
    with (out / "SHA256SUMS.txt").open("w", encoding="ascii", newline="\n") as sums:
        for f in sorted(files, key=lambda x: x.name):
            dest = out / f.name
            shutil.copyfile(f, dest)
            with dest.open("rb") as contents:
                h = hashlib.sha256()
                for block in iter(lambda: contents.read(1024 * 1024), b""):
                    h.update(block)
            sums.write(f"{h.hexdigest()}  {dest.name}\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("verify-version")
    check.add_argument("version")
    check.add_argument("code")
    prepare = commands.add_parser("stage")
    prepare.add_argument("source", type=pathlib.Path)
    prepare.add_argument("out", type=pathlib.Path)
    prepare.add_argument("version")
    args = parser.parse_args()
    if args.command == "verify-version":
        verify_version(args.version, args.code)
    else:
        stage(args.source, args.out, args.version)
