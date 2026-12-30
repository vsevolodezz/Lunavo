"""The Windows source patch must work without legacy commit history or removed content."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import package_release


class SourcePatchTests(unittest.TestCase):
    def test_self_contained_snapshot_of_head(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp, "repo")
            repo.mkdir()
            env = dict(os.environ, GIT_AUTHOR_NAME="Fixture", GIT_AUTHOR_EMAIL="fixture@example.invalid",
                       GIT_COMMITTER_NAME="Fixture", GIT_COMMITTER_EMAIL="fixture@example.invalid")
            def git(*args):
                subprocess.run(["git", *args], cwd=repo, check=True, env=env, capture_output=True)
            git("init", "--quiet")
            readme = repo / "README.md"
            readme.write_text("obsolete-fixture\n", encoding="utf-8")
            git("add", "README.md")
            git("commit", "-qm", "test fixture")
            readme.write_text("current-fixture\n", encoding="utf-8")
            git("add", "README.md")
            git("commit", "-qm", "current public source")
            readme.write_text("uncommitted-fixture\n", encoding="utf-8")
            dest = Path(tmp, "source.patch")
            with patch.object(package_release, "REPO", repo):
                package_release.source_patch(dest, None)
            text = dest.read_text()
            self.assertIn("current-fixture", text)
            self.assertNotIn("obsolete-fixture", text)
            self.assertNotIn("uncommitted-fixture", text)
            blank = Path(tmp, "fresh")
            blank.mkdir()
            subprocess.run(["git", "apply", str(dest)], cwd=blank, check=True)
            self.assertEqual((blank / "README.md").read_text(), "current-fixture\n")
