import json
import os
import shutil
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HOOK = ROOT / ".claude" / "hooks" / "worktree-removed.sh"
LAUNCHER = ROOT / "scripts" / "drop-scratch-databases-in-background.sh"


def executable(path, body):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("#!/usr/bin/env bash\n" + body)
    path.chmod(0o755)


class Checkout(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)


class WorktreeRemovedHook(Checkout):
    def setUp(self):
        super().setUp()
        self.calls = self.root / "calls"
        executable(self.root / "scripts" / "drop-scratch-databases-in-background.sh",
                   f'echo "$@" >> "{self.calls}"\n')
        self.stops = self.root / "stops"
        (self.root / "scripts" / "worktree_postgres.py").write_text(
            f"import sys\nopen({str(self.stops)!r}, 'a').write(' '.join(sys.argv[1:]) + '\\n')\n")

    def run_hook(self, action, worktree_path, project_dir=None):
        payload = {
            "tool_name": "ExitWorktree",
            "cwd": str(self.root),
            "tool_input": {"action": action},
            "tool_response": {"action": action, "worktreePath": str(worktree_path)},
        }
        environment = dict(os.environ, CLAUDE_PROJECT_DIR=str(project_dir or self.root))
        result = subprocess.run(["bash", str(HOOK)], input=json.dumps(payload), capture_output=True,
                                text=True, env=environment)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout

    def calls_made(self):
        return self.calls.read_text() if self.calls.exists() else ""

    def test_a_removed_worktree_has_its_databases_dropped(self):
        output = self.run_hook("remove", self.root / ".claude" / "worktrees" / "pricing-plan-limit")
        self.assertEqual(self.calls_made(), "pricing-plan-limit\n")
        context = json.loads(output)["hookSpecificOutput"]["additionalContext"]
        self.assertIn("pricing-plan-limit", context)

    def test_a_removed_worktree_has_its_postgres_server_stopped(self):
        gone = self.root / ".claude" / "worktrees" / "pricing-plan-limit"
        self.run_hook("remove", gone)
        self.assertEqual(self.stops.read_text(), f"stop {gone}\n")

    def test_a_kept_worktree_keeps_its_databases(self):
        self.assertEqual(self.run_hook("keep", self.root / "gone"), "")
        self.assertEqual(self.calls_made(), "")
        self.assertFalse(self.stops.exists())

    def test_a_refused_removal_keeps_the_databases(self):
        still_there = self.root / ".claude" / "worktrees" / "busy"
        still_there.mkdir(parents=True)
        self.assertEqual(self.run_hook("remove", still_there), "")
        self.assertEqual(self.calls_made(), "")

    def test_without_the_drop_script_nothing_happens(self):
        elsewhere = self.root / "elsewhere"
        elsewhere.mkdir()
        self.assertEqual(self.run_hook("remove", self.root / "gone", project_dir=elsewhere), "")


class DropInTheBackground(Checkout):
    def test_it_returns_at_once_and_the_drop_runs_detached(self):
        (self.root / "scripts").mkdir()
        shutil.copy(LAUNCHER, self.root / "scripts" / LAUNCHER.name)
        release = self.root / "release"
        executable(self.root / "scripts" / "scratch-databases.sh",
                   f'until [[ -e "{release}" ]]; do sleep 0.05; done\necho "ran with $*"\n')

        started = subprocess.run(["bash", str(self.root / "scripts" / LAUNCHER.name), "some-worktree"],
                                 capture_output=True, text=True, timeout=10)
        self.assertEqual(started.returncode, 0, started.stderr)
        log = self.root / "target" / "scratch-databases.log"
        self.assertEqual(log.read_text() if log.exists() else "", "")

        release.touch()
        deadline = time.monotonic() + 10
        while "ran with" not in (log.read_text() if log.exists() else ""):
            self.assertLess(time.monotonic(), deadline, "the drop never ran")
            time.sleep(0.05)
        self.assertEqual(log.read_text(), "ran with drop some-worktree\n")


class SessionStartSweep(Checkout):
    def setUp(self):
        super().setUp()
        (self.root / "scripts").mkdir()
        shutil.copy(ROOT / "scripts" / "sweep-scratch-databases.sh", self.root / "scripts")
        self.calls = self.root / "calls"
        executable(self.root / "scripts" / "drop-scratch-databases-in-background.sh",
                   f'echo "drop [$*]" >> "{self.calls}"\n')

    def sweep(self, listed):
        executable(self.root / "scripts" / "scratch-databases.sh", f"printf '%s\\n' {listed}\n")
        result = subprocess.run(["bash", str(self.root / "scripts" / "sweep-scratch-databases.sh")],
                                capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout, self.calls.read_text() if self.calls.exists() else ""

    def test_leftovers_of_removed_worktrees_are_all_dropped(self):
        output, calls = self.sweep("rust-websever_gone_build rust-websever_gone_test")
        self.assertEqual(calls, "drop []\n")
        self.assertIn("2, dropping in the background", output)

    def test_nothing_left_over_drops_nothing(self):
        output, calls = self.sweep("'No scratch databases.'")
        self.assertEqual((output, calls), ("", ""))


if __name__ == "__main__":
    unittest.main()
