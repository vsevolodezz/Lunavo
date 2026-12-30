"""Retain version-pinned source locations, hashes, upstream licenses and notices."""
from argparse import ArgumentParser
from hashlib import sha256
from pathlib import Path, PurePosixPath
import errno
import json
import re
import shutil
import subprocess
import tarfile
import tempfile
import time

REV = "481d85063ad9dead4251fc199d3869acec6318c8"
RECIPE = "https://github.com/iina/deps-buildscripts"


def parse_pins(text):
    pins = {}
    for key, raw in re.findall(r'^([A-Z][A-Z0-9_]*)="([^"]*)"\s*(?:#.*)?$', text, re.M):
        pins[key] = re.sub(r"\$\{([A-Z][A-Z0-9_]*)\}", lambda m: pins[m[1]], raw)
    return pins


def license_file(name):
    parts = PurePosixPath(name).parts
    return (len(parts) > 0 and not name.startswith("/") and ".." not in parts
            and re.match(r"^(?:LICENSE|LICENCE|COPYING|COPYRIGHT|NOTICE|PATENTS)(?:$|[._-])",
                         parts[-1], re.I) is not None)


def write_notice(root, name, data):
    if not license_file(name):
        return False
    path = root.joinpath(*PurePosixPath(name).parts)
    if len(data) > 1_000_000:
        raise ValueError(f"Oversized license file {name}")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return True


def from_tar(archive, root):
    count = 0
    with tarfile.open(archive, "r:*") as tar:
        for member in tar:
            if member.isfile() and license_file(member.name):
                count += write_notice(root, member.name, tar.extractfile(member).read(1_000_001))
    if not count:
        raise ValueError(f"No upstream licenses in {archive.name}")


def from_checkout(checkout, root):
    count = 0
    for path in checkout.rglob("*"):
        rel = path.relative_to(checkout).as_posix()
        if path.is_file() and not path.is_symlink() and ".git" not in path.relative_to(checkout).parts and license_file(rel):
            count += write_notice(root, rel, path.read_bytes())
    if not count:
        raise ValueError(f"No licenses in {checkout.name}")


def remove_checkout(checkout):
    # Recursive clones can leave Git maintenance finishing in .git/modules.
    # Retry only temporary checkouts and only transient removal failures.
    for attempt in range(5):
        try:
            shutil.rmtree(checkout)
            return
        except OSError as error:
            if error.errno == errno.ENOENT and not checkout.exists():
                return
            if error.errno not in (errno.ENOTEMPTY, errno.EBUSY, errno.ENOENT) or attempt == 4:
                raise
            time.sleep(0.25 * 2 ** attempt)


def digest(path):
    hash_ = sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hash_.update(chunk)
    return hash_.hexdigest()


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--recipe", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    commit = subprocess.check_output(["git", "-C", str(args.recipe), "rev-parse", "HEAD"], text=True).strip()
    if commit != REV:
        raise ValueError("Dependency recipe revision differs from pinned build")
    pins = parse_pins((args.recipe / "versions.env").read_text())
    sources = []
    with tempfile.TemporaryDirectory(prefix="lunavo-source-licenses-") as temp:
        temp = Path(temp)
        for key in sorted(pins):
            if key.endswith("_URL"):
                pkg = key[:-4]
                url = pins[key]
                expected = pins[pkg + "_SHA256"]
                if not url.startswith("https://") or not re.fullmatch(r"[a-f0-9]{64}", expected):
                    raise ValueError(f"Unverified pin {pkg}")
                archive = temp / (pkg + ".tar")
                subprocess.run(["curl", "--silent", "--show-error", "--fail", "--location",
                                "--retry", "3", "--retry-all-errors", "--retry-max-time", "180",
                                "--max-time", "180", url, "-o", archive], check=True)
                if digest(archive) != expected:
                    raise ValueError(f"Source digest mismatch: {pkg}")
                from_tar(archive, args.out / "licenses" / pkg)
                sources.append({"component": pkg, "version": pins.get(pkg + "_VERSION", pins.get(pkg + "_COMMIT")),
                                "source": url, "sha256": expected})
                archive.unlink()
            if key.endswith("_REPO"):
                pkg = key[:-5]
                url = pins[key]
                tag = "v" + pins[pkg + "_VERSION"]
                if not url.startswith("https://"):
                    raise ValueError(f"Unverified repo {pkg}")
                checkout = temp / pkg
                subprocess.run(["git", "-c", "gc.auto=0", "-c", "maintenance.auto=false",
                                "clone", "--quiet", "--depth", "1",
                                "--recurse-submodules", "--shallow-submodules",
                                "--branch", tag, url, checkout], check=True)
                revision = subprocess.check_output(["git", "-C", checkout, "rev-parse", "HEAD"], text=True).strip()
                modules = subprocess.check_output(["git", "-C", checkout, "submodule", "status", "--recursive"], text=True)
                from_checkout(checkout, args.out / "licenses" / pkg)
                sources.append({"component": pkg, "version": tag, "source": url, "commit": revision,
                                "submodules": modules.splitlines()})
                remove_checkout(checkout)
    if not {"MPV", "FFMPEG", "LIBASS", "LIBPLACEBO", "OPENSSL"}.issubset({s["component"] for s in sources}):
        raise ValueError("Incomplete source inventory")
    (args.out / "SOURCE-MANIFEST.json").write_text(json.dumps({
        "recipe": RECIPE + "/tree/" + REV,
        "recipe_versions": RECIPE + "/blob/" + REV + "/versions.env",
        "patches": RECIPE + "/tree/" + REV + "/patches",
        "components": sources,
    }, ensure_ascii=False, indent=2) + "\n")
    (args.out / "SOURCE-AND-NOTICES.txt").write_text(
        "Lunavo macOS redistributes dynamically loaded libmpv and dependent libraries, "
        "not the IINA application. Some components use GPL/LGPL. Their original "
        "copyright and license notices are under licenses/. The complete corresponding "
        "upstream source locations and SHA-256/version pins are in SOURCE-MANIFEST.json; "
        "the exact public recipe and patches are at the recorded commit. Rebuild using "
        "that recipe's build.sh and fix-install-names.sh. Lunavo's packaging sources "
        "and application are available at https://github.com/vsevolodezz/Lunavo. "
        "Redistribution of this combined bundle must retain these notices and "
        "corresponding source availability. No accounts or media files shipped.\n",
        encoding="utf-8")


if __name__ == "__main__":
    main()
