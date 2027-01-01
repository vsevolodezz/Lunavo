from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
from dialog_screens import capture, SCENES


class ScreenshotTests(unittest.TestCase):
    def exercise(self, identical=False, sizes=None, error=None, retries=()):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            exe = root / "Lunavo.app/Contents/MacOS/Lunavo"
            exe.parent.mkdir(parents=True)
            exe.touch()
            calls = []
            def fake_run(cmd, *, cwd, env, check, timeout):
                self.assertEqual(cmd[:2], [exe, "--smoke-test"])
                self.assertTrue(check)
                self.assertEqual(env["YAMUSIC_NO_REPORT"], "1")
                self.assertEqual(env["YAMUSIC_AO"], "null")
                self.assertNotIn("YAMUSIC_LIBMPV", env)
                self.assertNotIn("LUNAVO_YM_CLIENT", env)
                self.assertNotIn("DYLD_LIBRARY_PATH", env)
                self.assertTrue(Path(env["HOME"]).is_relative_to(cwd.parent))
                self.assertFalse((cwd / ".tools/preview.png").exists())
                calls.append(cmd[-1])
                # Header-only fake is sufficient for checking the orchestration,
                # not for checking the contents of a real rendered screenshot.
                (cwd / ".tools/preview.png").write_bytes(
                    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + struct.pack(">II", *(sizes[len(calls)-1] if sizes is not None else (700, 500)))
                    + (b"same" if identical else cmd[-1].encode()))
            out = root / "shots"
            with patch.dict("os.environ", {"YAMUSIC_LIBMPV":"custom", "LUNAVO_YM_CLIENT":"fake", "DYLD_LIBRARY_PATH":"old"}), patch("subprocess.run", side_effect=fake_run):
                if error or identical:
                    with self.assertRaisesRegex(ValueError, error or "identical"):
                        capture(root / "Lunavo.app", out)
                    self.assertFalse(list(out.iterdir()))
                else:
                    capture(root / "Lunavo.app", out)
                    self.assertEqual(len(list(out.glob("*.png"))), len(SCENES))
                    with self.assertRaises(FileExistsError):
                        capture(root / "Lunavo.app", out)
            self.assertEqual(calls, [*SCENES, *retries])

    def test_isolated_app_entry_points(self):
        self.exercise(False)

    def test_duplicate_render_is_not_accepted(self):
        self.exercise(True)

    def test_tiny_arm_height_drift_requires_a_matching_recapture(self):
        normal = (960, 635)
        sizes = [(960, 632), *[normal]*5, normal]
        self.exercise(sizes=sizes, retries=[SCENES[0]])
        # A duplicate that only differed because its size was off is rejected.
        self.exercise(identical=True, sizes=sizes, retries=[SCENES[0]])
        self.exercise(sizes=sizes[:-1]+[(960, 632)], error="Unstable", retries=[SCENES[0]])

    def test_differing_width_or_large_height_or_no_majority_is_rejected(self):
        normal = (960, 635)
        for sizes in [[(959,635), *[normal]*5], [(960,631), *[normal]*5],
                      [(960,632)]*3+[normal]*3, [(319,635)]*6, [(960,650)]*6]:
            with self.subTest(sizes=sizes):
                self.exercise(sizes=sizes, error="Unexpected")
