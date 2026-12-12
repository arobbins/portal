import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent


def project(test, check_script):
    root = Path(tempfile.mkdtemp())
    test.addCleanup(shutil.rmtree, root)
    (root / "scripts").mkdir()
    (root / "e2e").mkdir()
    shutil.copy(SCRIPTS / "check-summary.sh", root / "scripts")
    (root / "check.sh").write_text("#!/usr/bin/env bash\n" + check_script)
    (root / "check.sh").chmod(0o755)
    return root


class FailedStep(unittest.TestCase):
    def test_a_step_named_with_a_path_still_shows_what_failed(self):
        root = project(self, "echo '==> Script tests (every scripts/*_test.py, in parallel)'\n"
                             "echo 'Script tests failed: land_test.OneAtATime.test_waits'\nexit 1\n")

        result = subprocess.run(["bash", "scripts/check-summary.sh"], cwd=root, capture_output=True, text=True)

        self.assertEqual(result.returncode, 1)
        self.assertIn("Script tests failed: land_test.OneAtATime.test_waits", result.stdout)
        self.assertNotIn("sed:", result.stdout + result.stderr)


def stub_npx(root, status):
    (root / "bin").mkdir()
    (root / "bin" / "npx").write_text(f"#!/bin/sh\necho rerun >>../npx-calls\nexit {status}\n")
    (root / "bin" / "npx").chmod(0o755)
    return {**os.environ, "PATH": f"{root / 'bin'}:{os.environ['PATH']}"}


RUST_FAILED = ("echo '==> Rust tests (with coverage)'\necho 'test sessions::expire ... FAILED'\n"
               "echo 'Failed step: Rust tests (with coverage)'\n")
RUST_PASSED = "echo '==> Rust tests (with coverage)'\necho 'test result: ok. 679 passed; 0 failed'\n"
E2E_FAILED = ("echo '==> Behavior tests (Playwright)'\necho '  1) [chromium] › tests/a.spec.ts:3:1 › one ──'\n"
              "echo 'Failed step: Behavior tests (Playwright)'\n")


class SideBySide(unittest.TestCase):
    def test_playwright_failing_alone_is_rerun_even_when_the_rust_log_comes_after_it(self):
        root = project(self, E2E_FAILED + RUST_PASSED + "exit 1\n")

        result = subprocess.run(["bash", "scripts/check-summary.sh"], cwd=root, capture_output=True, text=True,
                                env=stub_npx(root, 0))

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("All checks passed after one rerun", result.stdout)
        self.assertIn("1) [chromium] › tests/a.spec.ts:3:1 › one", result.stdout)

    def test_both_sides_failing_reports_each_and_skips_the_rerun(self):
        root = project(self, E2E_FAILED + RUST_FAILED + "exit 1\n")

        result = subprocess.run(["bash", "scripts/check-summary.sh"], cwd=root, capture_output=True, text=True,
                                env=stub_npx(root, 0))

        self.assertEqual(result.returncode, 1)
        self.assertIn("FAILED at: Behavior tests (Playwright) and Rust tests (with coverage)", result.stdout)
        self.assertIn("1) [chromium] › tests/a.spec.ts:3:1 › one", result.stdout)
        self.assertIn("test sessions::expire ... FAILED", result.stdout)
        self.assertFalse((root / "npx-calls").exists())

    def test_a_failed_steps_errors_stop_at_the_next_step(self):
        root = project(self, "echo '==> Building the e2e server'\necho 'error[E0425]: cannot find value'\n"
                             "echo 'Failed step: Building the e2e server'\n" + RUST_PASSED + "exit 1\n")

        result = subprocess.run(["bash", "scripts/check-summary.sh"], cwd=root, capture_output=True, text=True)

        self.assertEqual(result.returncode, 1)
        self.assertIn("FAILED at: Building the e2e server (full log", result.stdout)
        self.assertIn("error[E0425]: cannot find value", result.stdout)
        self.assertNotIn("0 failed", result.stdout)


class Rerun(unittest.TestCase):
    def test_the_rerun_of_failed_browser_tests_is_marked_as_its_own_step(self):
        root = project(self, "mkdir -p target\nprintf 'plan\\t1000\\te2e\\n' >target/check-progress.tsv\n"
                             "echo '==> Behavior tests (Playwright)'\nexit 1\n")
        (root / "bin").mkdir()
        (root / "bin" / "npx").write_text("#!/bin/sh\nexit 0\n")
        (root / "bin" / "npx").chmod(0o755)

        result = subprocess.run(["bash", "scripts/check-summary.sh"], cwd=root, capture_output=True, text=True,
                                env={**os.environ, "PATH": f"{root / 'bin'}:{os.environ['PATH']}"})

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        lines = (root / "target" / "check-progress.tsv").read_text().splitlines()
        self.assertEqual([line.split("\t")[0::2] for line in lines], [["plan", "e2e"], ["step", "Rerun"]])


if __name__ == "__main__":
    unittest.main()
