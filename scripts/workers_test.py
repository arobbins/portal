import os
import shutil
import subprocess
import unittest
from pathlib import Path

from worktree_fixture import Repos, git, write

ROOT = Path(__file__).resolve().parent.parent


def executable(path, text):
    write(path, text)
    path.chmod(0o755)


class Workers(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.main = self.repos.main
        (self.main / "scripts").mkdir(exist_ok=True)
        for name in ("workers.sh", "work_queue.py"):
            shutil.copy(ROOT / "scripts" / name, self.main / "scripts" / name)
        self.rex_args = self.repos.root / "rex-args"
        executable(self.repos.root / "bin" / "rex", f'#!/usr/bin/env bash\necho "$*" >> "{self.rex_args}"\n')
        self.running(0)

    def running(self, count, wrappers=0):
        lines = ["claude --permission-mode auto /next"] * count
        lines += ["/bin/zsh -lc claude --permission-mode auto /next"] * wrappers
        lines += ["claude", "vim notes.md"]
        executable(self.repos.root / "bin" / "ps", "#!/usr/bin/env bash\n" + "".join(f"echo '{line}'\n" for line in lines))

    def workers(self, *args, checkout=None):
        checkout = checkout or self.main
        path = f"{self.repos.root / 'bin'}:{os.environ['PATH']}"
        return subprocess.run(["bash", str(checkout / "scripts" / "workers.sh"), *args], cwd=checkout,
                              capture_output=True, text=True, timeout=60, env={**os.environ, "PATH": path})

    def test_each_worker_is_a_rex_tab_running_the_next_skill_in_the_main_checkout(self):
        result = self.workers()
        self.assertEqual(result.returncode, 0, result.stderr)
        main = self.main.resolve()
        expected = [f"run --interactive --focus=false --cwd {main} --label worker {n} -- claude --permission-mode auto /next"
                    for n in (1, 2)]
        self.assertEqual(self.rex_args.read_text().splitlines(), expected)
        self.assertIn("Started 2 workers", result.stdout)

    def test_workers_started_from_a_worktree_still_run_in_the_main_checkout(self):
        tree = self.main / ".claude" / "worktrees" / "task"
        git(self.main, "worktree", "add", "-q", "--detach", str(tree))
        shutil.copytree(self.main / "scripts", tree / "scripts", dirs_exist_ok=True)
        result = self.workers("1", checkout=tree)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"--cwd {self.main.resolve()} ", self.rex_args.read_text())

    def test_workers_already_running_count_toward_the_number(self):
        self.running(1, wrappers=1)
        result = self.workers("2")
        self.assertEqual(len(self.rex_args.read_text().splitlines()), 1)
        self.assertIn("Started 1 worker (1 already running)", result.stdout)

    def test_nothing_starts_when_enough_are_running(self):
        self.running(2)
        result = self.workers("2")
        self.assertFalse(self.rex_args.exists())
        self.assertIn("2 workers already running", result.stdout)

    def test_more_than_three_workers_is_refused(self):
        result = self.workers("4")
        self.assertEqual(result.returncode, 2)
        self.assertIn("1 to 3", result.stderr)
        self.assertFalse(self.rex_args.exists())


if __name__ == "__main__":
    unittest.main()
