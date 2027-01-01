import errno
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from bundle import dependencies, framework_names, minimum_versions, mpv_entry, system_path
from source_notices import license_file, parse_pins, remove_checkout


class BundleTests(unittest.TestCase):
    def test_dependency_parsing(self):
        text = "/tmp/libmpv.2.dylib:\n\t@rpath/libavutil.61.dylib (compatibility version 61.0.0, current version 61.1.0)\n\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1319.0.0)"
        self.assertEqual(dependencies(text), ["/usr/lib/libSystem.B.dylib", "@rpath/libavutil.61.dylib"])
    def test_minimum_not_linker_version(self):
        self.assertEqual(minimum_versions("  minos 12.0\n  tool LD\n  version 1115.7.3\n"), ["12.0"])
        self.assertEqual(minimum_versions("cmd LC_VERSION_MIN_MACOSX\n cmdsize 16\n version 12.0"), ["12.0"])
    def test_source_pins_and_license_paths(self):
        pins = parse_pins('MPV_VERSION="0.42.0"\nMPV_URL="https://example.org/v${MPV_VERSION}.tar.gz" # comment\n')
        self.assertEqual(pins["MPV_URL"], "https://example.org/v0.42.0.tar.gz")
        self.assertTrue(license_file("mpv-0.42/Copyright"))
        self.assertTrue(license_file("ffmpeg/COPYING.LGPLv3"))
        self.assertFalse(license_file("../LICENSE"))
        self.assertFalse(license_file("/etc/LICENSE"))
        self.assertFalse(license_file("sample.wav"))
    def test_checkout_cleanup_retries_transient_errors(self):
        with tempfile.TemporaryDirectory() as temp:
            checkout = Path(temp) / "repo"
            checkout.mkdir()
            failures = [OSError(errno.ENOTEMPTY, "directory not empty"),
                        OSError(errno.EBUSY, "busy"), None]
            with patch("source_notices.shutil.rmtree", side_effect=failures) as remove, \
                    patch("source_notices.time.sleep") as sleep:
                remove_checkout(checkout)
                self.assertEqual(remove.call_count, 3)
                self.assertEqual([call.args[0] for call in sleep.call_args_list], [0.25, 0.5])

    def test_checkout_cleanup_preserves_persistent_errors(self):
        for code, attempts in [(errno.ENOTEMPTY, 5), (errno.EACCES, 1)]:
            with self.subTest(code=code), patch("source_notices.shutil.rmtree",
                    side_effect=OSError(code, "cleanup failure")) as remove, \
                    patch("source_notices.time.sleep") as sleep:
                with self.assertRaises(OSError) as exc:
                    remove_checkout(Path("temporary-checkout"))
                self.assertEqual(exc.exception.errno, code)
                self.assertEqual(remove.call_count, attempts)
                self.assertEqual(sleep.call_count, attempts - 1)

    def test_framework_symlinks_stay_inside_bundle(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp); frameworks = root / "Frameworks"; frameworks.mkdir()
            actual = frameworks / "libmpv.2.5.0.dylib"; actual.write_bytes(b"fixture")
            alias = frameworks / "libmpv.2.dylib"; alias.symlink_to(actual.name)
            self.assertEqual(framework_names(frameworks), {actual.name, alias.name})
            alias.unlink(); outside = root / "external.dylib"; outside.write_bytes(b"not bundled")
            alias.symlink_to(outside)
            with self.assertRaises(ValueError):
                framework_names(frameworks)

    def test_bundle_names(self):
        self.assertEqual(mpv_entry({"libmpv.2.5.0.dylib"}), "libmpv.2.5.0.dylib")
        self.assertEqual(mpv_entry({"libmpv.2.dylib", "libmpv.2.5.0.dylib"}), "libmpv.2.dylib")
        with self.assertRaises(ValueError):
            mpv_entry({"libother.dylib"})
        self.assertTrue(system_path("/usr/lib/libSystem.B.dylib"))
        self.assertFalse(system_path("/opt/homebrew/lib/libmpv.2.dylib"))
        self.assertFalse(system_path("@rpath/libmpv.2.dylib"))


if __name__ == "__main__":
    unittest.main()
