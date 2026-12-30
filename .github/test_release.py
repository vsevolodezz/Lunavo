"""Deterministic release gate tests; only synthetic local files are used."""
from pathlib import Path
import hashlib
import plistlib
import tempfile
import unittest
import zipfile

from release import ASSETS, stage


class DraftTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "incoming"
        self.out = self.root / "release"
        self.version = "1.2.3"
        for group, names in ASSETS.items():
            parent = self.source / group
            parent.mkdir(parents=True)
            for name in names:
                file = parent / name
                if name.endswith(".dmg"):
                    file.write_bytes(b"koly" + bytes(508))
                elif name.endswith(".exe"):
                    file.write_bytes(b"MZfixture")
                else:
                    with zipfile.ZipFile(file, "w") as archive:
                        if name.endswith(".ipa"):
                            archive.writestr("Payload/Lunavo.app/Lunavo", b"fixture")
                            archive.writestr("Payload/Lunavo.app/Info.plist", plistlib.dumps({
                                "CFBundleIdentifier": "com.vsevolodezz.lunavo",
                                "CFBundleShortVersionString": self.version}))
                        else:
                            for member in (["AndroidManifest.xml", "classes.dex"] if name.endswith(".apk")
                                           else ["lunavo.exe", "libmpv-2.dll", f"source/Lunavo-Windows-{self.version}.patch"]):
                                archive.writestr(member, b"fixture")

    def test_exact_assets_and_checksums(self):
        stage(self.source, self.out, self.version)
        expected = set().union(*ASSETS.values())
        self.assertEqual({p.name for p in self.out.iterdir()}, expected | {"SHA256SUMS.txt"})
        lines = (self.out / "SHA256SUMS.txt").read_text().splitlines()
        self.assertEqual(lines, [hashlib.sha256((self.out / n).read_bytes()).hexdigest() + "  " + n for n in sorted(expected)])

    def test_partial_or_extra_is_never_staged(self):
        apk = self.source / "lunavo-android-signed" / "Lunavo.apk"
        apk.rename(apk.with_name("debug.apk"))
        with self.assertRaises(ValueError):
            stage(self.source, self.out, self.version)
        self.assertFalse(self.out.exists())

    def test_wrong_version(self):
        with self.assertRaises(ValueError):
            stage(self.source, self.out, "9.9.9")
        self.assertFalse(self.out.exists())

    def test_wrong_arch_file_header(self):
        (self.source / "lunavo-macos-arm64" / "Lunavo-macOS-arm64.dmg").write_bytes(bytes(1024))
        with self.assertRaises(ValueError):
            stage(self.source, self.out, self.version)
        self.assertFalse(self.out.exists())
