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
