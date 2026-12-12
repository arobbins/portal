import os
import shutil
import subprocess
import time
import unittest
from datetime import date
from pathlib import Path

from worktree_fixture import Repos, commit, git, write

ROOT = Path(__file__).resolve().parent.parent
FOLLOW = "import sys\nprint('followed', *sys.argv[1:])\n"
SETUP = '#!/usr/bin/env bash\necho "setup in $(basename "$PWD")"\necho "setup problem" >&2\n'
CHECK = '#!/usr/bin/env bash\necho "check $*"\nexit "${MUTANTS_EXIT:-0}"\n'


def executable(path, text):
    write(path, text)
    path.chmod(0o755)


class Nightly(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.main = self.repos.main
        self.out = self.main / ".git" / "nightly"
        self.day = date.today().isoformat()
        (self.main / "scripts").mkdir(exist_ok=True)
        shutil.copy(ROOT / "scripts" / "nightly.sh", self.main / "scripts" / "nightly.sh")
        write(self.main / "scripts" / "follow_ci.py", FOLLOW)
        executable(self.main / "check.sh", CHECK)
        executable(self.main / "scripts" / "worktree-setup.sh", SETUP)
        write(self.main / "src" / "main.rs", "fn main() {}\n")
        commit(self.main, "Add the app")
        git(self.main, "push", "-q", "origin", "main")
        self.claude_args = self.repos.root / "claude-args"
        executable(self.repos.root / "bin" / "claude", f'#!/usr/bin/env bash\necho "$*" >> "{self.claude_args}"\n')

    def run_nightly(self, **env):
        path = f"{self.repos.root / 'bin'}:{os.environ['PATH']}"
        return subprocess.run(["bash", str(self.main / "scripts" / "nightly.sh")], cwd=self.main, capture_output=True,
                              text=True, timeout=120, env={**os.environ, "PATH": path, **env})

    def log(self):
        return (self.out / f"{self.day}.log").read_text()

    def test_it_follows_ci_runs_the_mutants_then_the_agent(self):
        self.assertEqual(self.run_nightly().returncode, 0)

        log = self.log()
        self.assertIn("followed --all", log)
        self.assertIn("Every mutant was caught.", log)
        self.assertLess(log.index("Mutation testing"), log.index("Cleanup agent"))
        self.assertEqual((self.out / f"{self.day}-mutants.log").read_text(),
                         f"setup in nightly-mutants-{self.day}\nsetup problem\ncheck --part mutants\n")
        self.assertEqual((self.out / "mutants.sha").read_text().strip(), self.repos.remote_main())
        self.assertEqual(self.claude_args.read_text(),
                         f"-p --permission-mode auto --worktree nightly-{self.day} Run the nightly skill for {self.day}.\n")
        self.assertFalse((self.main / ".claude" / "worktrees" / f"nightly-mutants-{self.day}").exists())
        self.assertFalse((self.out / "running").exists())

    def test_mutants_run_again_only_after_src_changes(self):
        self.run_nightly()
        self.run_nightly()
        self.assertIn("Skipped: nothing in src/ changed", self.log())

        write(self.main / "src" / "main.rs", "fn main() { }\n")
        commit(self.main, "Change the app")
        git(self.main, "push", "-q", "origin", "main")
        self.run_nightly()
        self.assertEqual(self.log().count("Every mutant was caught."), 2)

    def test_a_mutants_worktree_left_by_a_killed_run_is_replaced(self):
        leftover = self.main / ".claude" / "worktrees" / f"nightly-mutants-{self.day}"
        git(self.main, "worktree", "add", "-q", "--detach", str(leftover), "origin/main")
        write(leftover / "half-done.txt", "x\n")

        self.run_nightly()

        self.assertIn("Every mutant was caught.", self.log())
        self.assertFalse(leftover.exists())

    def test_missed_mutants_are_reported_and_run_again_next_night(self):
        self.run_nightly(MUTANTS_EXIT="1")
        self.assertIn("Mutants missed or the run failed", self.log())
        self.assertFalse((self.out / "mutants.sha").exists())

    def test_a_second_run_at_once_does_nothing(self):
        (self.out / "running").mkdir(parents=True)
        result = self.run_nightly()
        self.assertIn("already going", result.stdout)
        self.assertFalse(self.claude_args.exists())

    def test_a_run_left_by_a_crash_half_a_day_ago_does_not_block(self):
        (self.out / "running").mkdir(parents=True)
        old = time.time() - 13 * 3600
        os.utime(self.out / "running", (old, old))
        self.run_nightly()
        self.assertTrue(self.claude_args.exists())


class Install(unittest.TestCase):
    def test_it_schedules_the_nightly_script_at_three(self):
        repos = Repos()
        self.addCleanup(repos.close)
        (repos.main / "scripts").mkdir()
        shutil.copy(ROOT / "scripts" / "nightly-install.sh", repos.main / "scripts")
        calls = repos.root / "calls"
        executable(repos.root / "launchctl", f'#!/usr/bin/env bash\necho "$*" >> "{calls}"\n')
        agents = repos.root / "agents"

        result = subprocess.run(["bash", str(repos.main / "scripts" / "nightly-install.sh")], capture_output=True,
                                text=True, env={**os.environ, "NIGHTLY_AGENTS_DIR": str(agents),
                                                "LAUNCHCTL": str(repos.root / "launchctl")})

        self.assertEqual(result.returncode, 0, result.stderr)
        plist = agents / "dev.webserver.nightly.plist"
        text = plist.read_text()
        self.assertIn(f'exec "{repos.main}/scripts/nightly.sh"', text)
        self.assertIn("<key>Hour</key><integer>3</integer><key>Minute</key><integer>0</integer>", text)
        if shutil.which("plutil"):
            self.assertEqual(subprocess.run(["plutil", "-lint", str(plist)], capture_output=True).returncode, 0)
        self.assertEqual(calls.read_text().splitlines()[-1], f"bootstrap gui/{os.getuid()} {plist}")


class SessionStart(unittest.TestCase):
    def test_the_newest_report_is_shown_with_its_summary(self):
        repos = Repos()
        self.addCleanup(repos.close)
        write(repos.main / ".git" / "nightly" / "2026-12-09.md", "Summary: 0 fixed and landed; 1 need you.\n")
        write(repos.main / ".git" / "nightly" / "2026-12-10.md", "Summary: 2 fixed and landed; 1 need you.\n")
        result = subprocess.run(["bash", str(ROOT / ".claude" / "hooks" / "session-context.sh")], capture_output=True,
                                text=True, timeout=60,
                                env={"PATH": "/usr/bin:/bin", "HOME": str(repos.root),
                                     "CLAUDE_PROJECT_DIR": str(repos.main)})
        self.assertIn("- Nightly report (2026-12-10): 2 fixed and landed; 1 need you.", result.stdout)


if __name__ == "__main__":
    unittest.main()
