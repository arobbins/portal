import os
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import changed_specs
from worktree_fixture import Repos, commit, write


class ChangedFiles(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.tree = self.repos.worktree("task")
        write(self.tree / "src" / "committed.rs", "fn a() {}\n")
        commit(self.tree, "Add a")
        write(self.tree / "src" / "edited.rs", "fn b() {}\n")

    def test_lists_uncommitted_files(self):
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop("CHANGED_SINCE", None)
            self.assertEqual(changed_specs.changed_files(self.tree), ["src/edited.rs"])

    def test_adds_the_branchs_commits_since_a_base(self):
        with mock.patch.dict(os.environ, {"CHANGED_SINCE": "origin/main"}):
            self.assertEqual(sorted(changed_specs.changed_files(self.tree)), ["src/committed.rs", "src/edited.rs"])


if __name__ == "__main__":
    unittest.main()
