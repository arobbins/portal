import shutil
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import tail_worktrees
from worktree_fixture import Repos, commit, git, write


def idle(paths):
    return {}


class TailWorktreesTest(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.main = self.repos.main
        self.busy = {}
        self.state = self.snapshot()

    def snapshot(self):
        return tail_worktrees.snapshot(self.main, self.state if hasattr(self, "state") else None,
                                       running=lambda paths: self.busy)

    def changes(self):
        after = self.snapshot()
        found = tail_worktrees.events(self.main, self.state, after)
        self.state = after
        return found

    def test_a_new_worktree_is_announced_with_its_branch(self):
        self.repos.worktree("task")
        self.assertEqual(self.changes(), [("task", "new worktree on worktree-task")])

    def test_each_newly_edited_file_is_reported_once(self):
        tree = self.repos.worktree("task")
        self.changes()
        write(tree / "src" / "a.rs", "a\n")
        self.assertEqual(self.changes(), [("task", "editing src/a.rs")])
        write(tree / "src" / "a.rs", "a again\n")
        write(tree / "README.md", "changed\n")
        self.assertEqual(self.changes(), [("task", "editing README.md")])

    def test_many_files_at_once_are_one_line(self):
        tree = self.repos.worktree("task")
        self.changes()
        for number in range(7):
            write(tree / f"f{number}.txt", "x\n")
        self.assertEqual(self.changes(), [("task", "editing 7 files: f0.txt, f1.txt, f2.txt, f3.txt, f4.txt, …")])

    def test_a_commit_is_reported_and_not_again_after_a_rebase(self):
        tree = self.repos.worktree("task")
        write(tree / "a.txt", "a\n")
        self.changes()
        commit(tree, "Add a")
        sha = git(tree, "rev-parse", "--short", "HEAD")
        self.assertEqual(self.changes(), [("task", f"committed {sha} Add a")])
        other = self.repos.worktree("other")
        commit_and_push(other, "b.txt", "Add b")
        self.changes()
        git(tree, "rebase", "-q", "origin/main")
        self.assertEqual(self.changes(), [])

    def test_landing_names_the_worktree_the_commit_came_from(self):
        tree = self.repos.worktree("task")
        write(tree / "a.txt", "a\n")
        commit(tree, "Add a")
        self.changes()
        git(tree, "push", "-q", "origin", "HEAD:main")
        sha = git(tree, "rev-parse", "--short", "HEAD")
        self.assertEqual(self.changes(), [("main", f"landed {sha} Add a (from task)")])

    def test_a_removed_worktree_is_reported(self):
        tree = self.repos.worktree("task")
        self.changes()
        git(self.main, "worktree", "remove", str(tree))
        self.assertEqual(self.changes(), [("task", "worktree removed")])

    def test_a_worktree_git_cannot_read_keeps_its_last_state(self):
        tree = self.repos.worktree("task")
        write(tree / "a.txt", "a\n")
        commit(tree, "Add a")
        write(tree / "b.txt", "b\n")
        self.changes()
        shutil.rmtree(tree)
        self.assertEqual(self.changes(), [])
        git(self.main, "worktree", "prune")
        self.assertEqual(self.changes(), [("task", "worktree removed")])

    def test_every_git_call_skips_optional_locks(self):
        self.repos.worktree("task")
        calls = []
        real = tail_worktrees.subprocess.run
        def record(command, **options):
            calls.append(command)
            return real(command, **options)
        tail_worktrees.subprocess.run = record
        self.addCleanup(setattr, tail_worktrees.subprocess, "run", real)
        self.changes()
        git_calls = [command for command in calls if command[0] == "git"]
        self.assertTrue(git_calls)
        self.assertEqual([command for command in git_calls if command[1] != "--no-optional-locks"], [])

    def test_checks_and_landings_follow_the_processes_and_the_lock(self):
        first = self.repos.worktree("first")
        second = self.repos.worktree("second")
        self.changes()
        self.busy = {first: {"check"}}
        self.assertEqual(self.changes(), [("first", "checking")])
        (Path(git(self.main, "rev-parse", "--absolute-git-dir")) / "land.lock").write_text("first")
        self.busy = {first: {"land", "check"}, second: {"land"}}
        self.assertEqual(self.changes(), [("first", "landing"), ("second", "waiting to land")])
        self.busy = {}
        self.assertEqual(self.changes(), [("first", "landing finished"), ("second", "stopped waiting")])

    def test_the_summary_counts_what_is_left_to_land(self):
        tree = self.repos.worktree("task")
        write(tree / "a.txt", "a\n")
        commit(tree, "Add a")
        write(tree / "b.txt", "b\n")
        summary = tail_worktrees.summary(self.snapshot()["trees"]["task"])
        self.assertEqual(summary, "on worktree-task, 1 commit to land, 1 uncommitted file")

    def test_processes_are_matched_to_the_worktree_they_run_in(self):
        tree = self.repos.worktree("task")
        listing = ("  101 /Library/Frameworks/Python.framework/Versions/3.12/Resources/Python.app/Contents/MacOS/Python scripts/land.py\n"
                   "  102 /bin/bash scripts/check-summary.sh --changed\n"
                   "  103 python3 scripts/land_test.py\n"
                   "  104 vim scripts/land.py\n"
                   "  105 grep foo check.sh\n"
                   "  106 cat ./check.sh\n")
        cwds = "".join(f"p{pid}\nfcwd\nn{tree}\n" for pid in range(101, 107))
        asked = []
        busy = tail_worktrees.match_processes(listing, lambda pids: asked.extend(pids) or cwds, [tree])
        self.assertEqual(busy, {tree: {"land", "check"}})
        self.assertEqual(asked, ["101", "102"])

    def test_a_script_counts_when_run_directly_or_through_an_interpreter(self):
        self.assertEqual(tail_worktrees.script("./check.sh"), "check")
        self.assertEqual(tail_worktrees.script("python3 -u scripts/land.py --skip-check"), "land")
        self.assertIsNone(tail_worktrees.script("bash -c echo"))
        self.assertIsNone(tail_worktrees.script("less scripts/land.py"))


def commit_and_push(tree, name, subject):
    write(tree / name, "x\n")
    commit(tree, subject)
    git(tree, "push", "-q", "origin", "HEAD:main")


if __name__ == "__main__":
    unittest.main()
