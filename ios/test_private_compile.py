"""Offline regression tests: only synthetic data, no compiler or GitHub credentials."""
import os
from pathlib import Path
import re
import subprocess
import unittest
from unittest.mock import patch

from private_compile import NAMES, compile_private


class PrivateBuildTests(unittest.TestCase):
    def setUp(self):
        self.fixture = {f"LUNAVO_YM_{name}": f'fixture-{name}-"\\9' for name in NAMES}

    def test_require_every_setting(self):
        for key in self.fixture:
            for invalid in ("", "value\n", "   "):
                with self.subTest(key=key), patch.dict(os.environ, self.fixture | {key: invalid}), patch("subprocess.run") as run:
                    with self.assertRaisesRegex(SystemExit, key):
                        compile_private(["clang"])
                    run.assert_not_called()

    def test_private_header_and_cleanup(self):
        for fails in (False, True):
            seen = []
            def fake_compiler(command, **kwargs):
                path = Path(next(arg[2:] for arg in command if arg.startswith("-I"))) / "LunavoPrivateConfig.h"
                seen.append(path)
                if os.name == "posix":
                    self.assertEqual(path.stat().st_mode & 0o777, 0o600)
                lines = path.read_text().splitlines()
                self.assertEqual(len(lines), len(NAMES))
                for line, name in zip(lines, NAMES):
                    match = re.fullmatch(r'#define YM_' + name + r' @"((?:\\[0-7]{3})+)"', line)
                    self.assertIsNotNone(match)
                    value = bytes(int(b, 8) for b in re.findall(r'\\([0-7]{3})', match[1]))
                    self.assertEqual(value.decode("ascii"), self.fixture["LUNAVO_YM_" + name])
                self.assertTrue(all(value not in str(command) for value in self.fixture.values()))
                if fails:
                    raise subprocess.CalledProcessError(1, ["fake-compiler"])
            with patch.dict(os.environ, self.fixture), patch("subprocess.run", side_effect=fake_compiler):
                if fails:
                    with self.assertRaises(subprocess.CalledProcessError):
                        compile_private(["clang"])
                else:
                    compile_private(["clang"])
            self.assertEqual(len(seen), 1)
            self.assertFalse(seen[0].parent.exists())


if __name__ == "__main__":
    unittest.main()
