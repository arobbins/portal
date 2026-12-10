import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

RUNNER = Path(__file__).resolve().parent / "test_runner.py"
FAKE_BINARY = """#!/usr/bin/env python3
import os, sys
print(os.environ.get("DATABASE_URL", "unset"), *sys.argv[1:])
"""
FAKE_POSTGRES = """def url_for(start):
    {body}
"""


class TestRunnerTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        self.scripts = self.root / "checkout" / "scripts"
        self.scripts.mkdir(parents=True)
        shutil.copy(RUNNER, self.scripts / "test_runner.py")

    def postgres(self, body):
        (self.scripts / "worktree_postgres.py").write_text(FAKE_POSTGRES.format(body=body))

    def binary(self, name):
        path = self.root / name
        path.write_text(FAKE_BINARY)
        path.chmod(0o755)
        return path

    def run_runner(self, binary, *args):
        return subprocess.run(
            [sys.executable, str(self.scripts / "test_runner.py"), str(binary), *args],
            capture_output=True, text=True, env={"PATH": "/usr/bin:/bin", "DATABASE_URL": "postgres://shared/dev"},
        )

    def test_a_test_binary_runs_against_the_worktrees_own_server(self):
        self.postgres('return "postgres://localhost:15500/dev"')
        result = self.run_runner(self.binary("webserver-0123456789abcdef"), "--exact")
        self.assertEqual(result.stdout, "postgres://localhost:15500/dev --exact\n")

    def test_outside_a_worktree_a_test_binary_keeps_the_shared_server(self):
        self.postgres("return None")
        result = self.run_runner(self.binary("webserver-0123456789abcdef"))
        self.assertEqual(result.stdout, "postgres://shared/dev\n")

    def test_any_other_binary_keeps_the_shared_server(self):
        self.postgres('raise AssertionError("asked for a server")')
        result = self.run_runner(self.binary("webserver"), "serve")
        self.assertEqual(result.stdout, "postgres://shared/dev serve\n")

    def test_a_server_that_wont_start_fails_the_tests_instead_of_sharing(self):
        self.postgres('raise RuntimeError("pg_ctl start failed")')
        result = self.run_runner(self.binary("webserver-0123456789abcdef"))
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, "")
        self.assertIn("pg_ctl start failed", result.stderr)


if __name__ == "__main__":
    unittest.main()
