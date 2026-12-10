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


class Steps(unittest.TestCase):
    def test_browser_tests_and_docs_need_no_optional_step(self):
        self.assertEqual(changed_specs.steps(["e2e/tests/home.spec.ts", "specs/plans.md", "docs/x.md"]), set())
        self.assertEqual(changed_specs.steps(["CLAUDE.md", "SECURITY.md", "LICENSE", "README.md"]), set())

    def test_rust_code_needs_the_rust_tests(self):
        self.assertEqual(changed_specs.steps(["src/auth/actions.rs"]), {"rust"})

    def test_styles_still_need_the_rust_tests(self):
        self.assertEqual(changed_specs.steps(["assets/css/components/card.css"]), {"rust"})

    def test_dependencies_need_the_dependency_check_and_rust_tests(self):
        self.assertEqual(changed_specs.steps(["Cargo.lock"]), {"deps", "rust"})

    def test_scripts_and_hooks_need_the_script_tests(self):
        self.assertEqual(changed_specs.steps(["scripts/land.py", ".claude/hooks/check-rust.sh"]), {"scripts"})

    def test_scripts_the_rust_step_runs_need_the_rust_tests_too(self):
        self.assertEqual(changed_specs.steps(["scripts/test_runner.py"]), {"scripts", "rust"})

    def test_files_rust_code_reads_need_the_rust_tests(self):
        self.assertEqual(changed_specs.steps(["docs/mcp-clients/claude.json"]), {"rust"})
        self.assertEqual(changed_specs.steps([".claude/state-machines.md"]), {"rust"})

    def test_the_check_itself_needs_every_step(self):
        self.assertEqual(changed_specs.steps(["check.sh"]), {"deps", "scripts", "rust"})


if __name__ == "__main__":
    unittest.main()
