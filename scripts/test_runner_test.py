import fcntl
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

RUNNER = Path(__file__).resolve().parent / "test_runner.py"
FAKE_BINARY = """#!/usr/bin/env python3
import fcntl, os, sys
fd = os.open(sys.argv[1], os.O_CREAT | os.O_RDWR)
try:
    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    print("lock free", *sys.argv[2:])
except BlockingIOError:
    print("lock held", *sys.argv[2:])
"""


class TestRunnerTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        self.checkout = self.root / "checkout"
        (self.checkout / "scripts").mkdir(parents=True)
        shutil.copy(RUNNER, self.checkout / "scripts" / "test_runner.py")
        self.lock = self.checkout / ".git" / "sqlx-test.lock"

    def make_repo(self):
        subprocess.run(["git", "init", "-q", str(self.checkout)], check=True)

    def binary(self, name):
        path = self.root / name
        path.write_text(FAKE_BINARY)
        path.chmod(0o755)
        return path

    def run_runner(self, binary, *args):
        return subprocess.run(
            [sys.executable, str(self.checkout / "scripts" / "test_runner.py"), str(binary), *args],
            capture_output=True,
            text=True,
            check=True,
        )

    def test_a_test_binary_runs_holding_the_shared_lock(self):
        self.make_repo()
        result = self.run_runner(self.binary("webserver-0123456789abcdef"), str(self.lock), "--exact")
        self.assertEqual(result.stdout, "lock held --exact\n")

    def test_a_test_binary_waits_while_another_checkout_holds_the_lock(self):
        self.make_repo()
        held = os.open(self.lock, os.O_CREAT | os.O_RDWR)
        self.addCleanup(os.close, held)
        fcntl.flock(held, fcntl.LOCK_EX)
        waiting = subprocess.Popen(
            [sys.executable, str(self.checkout / "scripts" / "test_runner.py"),
             str(self.binary("webserver-0123456789abcdef")), str(self.lock)],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        self.addCleanup(waiting.kill)
        self.assertIn("Waiting for another checkout's Rust tests", waiting.stderr.readline())
        self.assertIsNone(waiting.poll())

        fcntl.flock(held, fcntl.LOCK_UN)
        self.assertEqual(waiting.stdout.read(), "lock held\n")
        self.assertEqual(waiting.wait(), 0)

    def test_any_other_binary_runs_without_the_lock(self):
        self.make_repo()
        result = self.run_runner(self.binary("webserver"), str(self.root / "unused.lock"), "serve")
        self.assertEqual(result.stdout, "lock free serve\n")
        self.assertFalse(self.lock.exists())

    def test_outside_a_git_checkout_tests_run_without_a_lock(self):
        result = self.run_runner(self.binary("webserver-0123456789abcdef"), str(self.root / "unused.lock"))
        self.assertEqual(result.stdout, "lock free\n")
        self.assertFalse(self.lock.exists())


if __name__ == "__main__":
    unittest.main()
