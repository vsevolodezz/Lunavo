"""Verify the offline Cargo fixture cannot inherit production config."""
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch


class SmokeTests(unittest.TestCase):
    def test_offline_cargo_config(self):
        names = ("CLIENT_ID", "CLIENT_SECRET", "CLIENT", "SIGN_CLIENT", "SIGN_KEY", "LYRICS_SIGN_KEY")
        settings = {f"LUNAVO_YM_{name}": f"fixture{i}" for i, name in enumerate(names, 1)}
        script = Path(__file__).with_name("smoke.py")
        for arch, target in (("arm64", "aarch64"), ("x86_64", "x86_64")):
            with self.subTest(arch=arch), tempfile.TemporaryDirectory() as temp:
                app = Path(temp) / "Lunavo.app"
                frameworks = app / "Contents/Frameworks"
                frameworks.mkdir(parents=True)
                engine = frameworks / "libmpv.2.dylib"
                engine.touch()
                (frameworks / "libavfilter.1.dylib").touch()
                api = Mock()
                api.mpv_create.return_value = 1
                api.mpv_set_option_string.return_value = 0
                api.mpv_initialize.return_value = 0
                api.avfilter_get_by_name.return_value = 1
                # Deliberately use nonsecret sentinel values to test overriding inherited config.
                inherited = dict.fromkeys(settings, "not-the-test-fixture")
                with patch("ctypes.CDLL", return_value=api), \
                        patch("platform.machine", return_value=arch), \
                        patch("sys.argv", [str(script), str(app)]), \
                        patch.dict(os.environ, inherited, clear=True), \
                        patch("subprocess.run", return_value=subprocess.CompletedProcess(
                            [], 0, stdout=str(engine))) as run:
                    runpy.run_path(str(script))
                    self.assertEqual(os.environ, inherited)
                    # These native checks run even when Python optimization is enabled.
                    self.assertEqual(api.mpv_set_option_string.call_count, 5)
                    api.mpv_initialize.assert_called_once_with(1)
                    self.assertEqual([x.args[0] for x in api.avfilter_get_by_name.call_args_list],
                                     [b"astats", b"equalizer"])
                verify, cargo = run.call_args_list
                self.assertEqual(verify.args[0][-1], "--verify-engine")
                self.assertEqual(verify.kwargs["env"]["YAMUSIC_NO_REPORT"], "1")
                self.assertEqual(cargo.args[0][0], "cargo")
                self.assertIn(f"{target}-apple-darwin", cargo.args[0])
                self.assertIn("--offline", cargo.args[0])
                self.assertEqual(cargo.kwargs["env"]["YAMUSIC_LIBMPV"], str(engine.resolve()))
                self.assertEqual(cargo.kwargs["env"]["YAMUSIC_NO_REPORT"], "1")
                self.assertEqual({key: cargo.kwargs["env"][key] for key in settings}, settings)
                self.assertEqual({key: verify.kwargs["env"][key] for key in settings}, inherited)


if __name__ == "__main__":
    unittest.main()
