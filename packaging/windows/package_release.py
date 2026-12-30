#!/usr/bin/env python3
"""Stage and package a Lunavo Windows release from built binaries."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path
import re
import os
import shutil
import struct
import subprocess
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
DLL_SHA256 = "0cdea144d82472c0fa7b74e6184d30cbea123d2bcad9f4f8dec9bded4fccb62a"


def release_version():
    match = re.search(r'^version\s*=\s*"([^"]+)"',
                      (REPO / "crates/native/Cargo.toml").read_text(), re.M)
    if not match:
        raise ValueError("Desktop Cargo version is missing")
    version = match.group(1)
    if not re.fullmatch(r'(?:0|[1-9]\d{0,4})\.(?:0|[1-9]\d{0,4})\.(?:0|[1-9]\d{0,4})', version):
        raise ValueError("Windows release requires a stable X.Y.Z version")
    if any(int(part) > 65535 for part in version.split(".")):
        raise ValueError("Windows PE version component exceeds 65535")
    return version


def render_notice(name, destination, version):
    text = (HERE / name).read_text(encoding="utf-8")
    destination.write_text(text.replace("@VERSION@", version), encoding="utf-8")


def require_amd64(path):
    with path.open("rb") as stream:
        if stream.read(2) != b"MZ":
            raise ValueError(f"{path} is not a PE file")
        stream.seek(0x3c)
        offset, = struct.unpack("<I", stream.read(4))
        stream.seek(offset)
        if stream.read(6) != b"PE\0\0\x64\x86":
            raise ValueError(f"{path} is not AMD64")


def digest(path):
    h = sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def source_patch(destination, explicit):
    if explicit:
        shutil.copyfile(explicit, destination)
    else:
        # Use the committed PC source, not unrelated untracked local files.
        # No legacy objects or removed lines from history in the distributed sources.
        base = subprocess.check_output(["git", "hash-object", "-t", "tree", "--stdin"],
                                       cwd=REPO, input=b"").decode("ascii").strip()
        subprocess.run(["git", "diff", "--no-ext-diff", "--binary", f"--output={destination}",
                        base, "HEAD", "--", "Cargo.toml", "Cargo.lock", "README.md",
                        "assets/style", "assets/mark.png", "assets/tray.png", "assets/lunavo.ico",
                        "build_native.ps1", "build_windows.ps1",
                        "crates", "setup.iss", "packaging/windows"], cwd=REPO, check=True)
    if not destination.stat().st_size:
        raise ValueError("Provide the non-empty source patch matching this build")


def portable_zip(payload, stage, output):
    entries = [(p, p.relative_to(payload).as_posix())
               for p in payload.rglob("*") if p.is_file()]
    entries.extend([(stage / "LunavoInstaller.nsi", "source/LunavoInstaller.nsi"),
                    (stage / "lunavo.ico", "source/lunavo.ico"),
                    (stage / "PORTABLE-README.txt", "PORTABLE-README.txt")])
    temp = output.with_suffix(".zip.tmp")
    try:
        with zipfile.ZipFile(temp, "w", compression=zipfile.ZIP_DEFLATED,
                             compresslevel=6) as z:
            for path, name in sorted(entries, key=lambda entry: entry[1]):
                info = zipfile.ZipInfo(name, (2026, 12, 29, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                info.external_attr = 0o100644 << 16
                with path.open("rb") as src, z.open(info, "w") as dst:
                    shutil.copyfileobj(src, dst, 1 << 20)
        with zipfile.ZipFile(temp) as z:
            if z.testzip() is not None:
                raise ValueError("ZIP CRC validation failed")
        temp.replace(output)
    finally:
        if temp.exists():
            temp.unlink()


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--dll", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--source-patch", type=Path)
    parser.add_argument("--setup", action="store_true")
    parser.add_argument("--makensis", default="makensis")
    args = parser.parse_args()
    version = release_version()
    exe, dll, out = args.exe.resolve(), args.dll.resolve(), args.output.resolve()
    require_amd64(exe)
    require_amd64(dll)
    if digest(dll) != DLL_SHA256:
        raise ValueError("libmpv-2.dll differs from the pinned release dependency")
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="lunavo-win-", dir=out) as name:
        stage = Path(name)
        payload = stage / "payload"
        licenses = payload / "licenses"
        source = payload / "source"
        licenses.mkdir(parents=True)
        source.mkdir()
        shutil.copyfile(exe, payload / "lunavo.exe")
        shutil.copyfile(dll, payload / "libmpv-2.dll")
        shutil.copyfile(REPO / "README.md", payload / "README.md")
        shutil.copyfile(REPO / "assets/style/LICENSE-LunavoSymbols.txt",
                        licenses / "LICENSE-LunavoSymbols.txt")
        for path in (HERE / "licenses").glob("*.txt"):
            shutil.copyfile(path, licenses / path.name)
        for notice in ("BUILD-AND-NOTICES.txt", "INSTALLER-NOTICES.txt"):
            render_notice(notice, payload / notice, version)
        render_notice("PORTABLE-README.txt", stage / "PORTABLE-README.txt", version)
        source_patch(source / f"Lunavo-Windows-{version}.patch", args.source_patch)
        shutil.copyfile(REPO / "assets/lunavo.ico", stage / "lunavo.ico")
        shutil.copyfile(HERE / "LunavoInstaller.nsi", stage / "LunavoInstaller.nsi")
        package = out / f"Lunavo-Windows-{version}-x64-portable.zip"
        portable_zip(payload, stage, package)
        print(f"{digest(package)}  {package}")
        if args.setup:
            # NSIS accepts /D on Windows and -D on POSIX. The template and
            # all filenames share the exact validated Cargo release version.
            define = ("/D" if os.name == "nt" else "-D") + f"VERSION={version}"
            subprocess.run([args.makensis, define, "LunavoInstaller.nsi"], cwd=stage, check=True)
            installer = out / f"Lunavo-{version}-x64-setup.exe"
            print(f"{digest(installer)}  {installer}")


if __name__ == "__main__":
    main()
