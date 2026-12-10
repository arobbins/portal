import shutil
import tempfile
import unittest
from pathlib import Path

import follow_ci
import landings
from worktree_fixture import Repos, commit, git, write

PASS = ["true"]
PUSH = ["git", "push", "-q", "origin", "HEAD:main"]


class FakeGh:
    def __init__(self, runs, after_rerun=None):
        self.list = runs
        self.after_rerun = after_rerun
        self.reruns = []

    def runs(self):
        return self.list

    def view(self, run_id):
        return next(run for run in self.list if run["databaseId"] == run_id)

    def watch(self, run_id):
        pass

    def rerun(self, run_id):
        self.reruns.append(run_id)
        if self.after_rerun:
            self.view(run_id)["conclusion"] = self.after_rerun


def run(run_id, sha, conclusion):
    return {"databaseId": run_id, "headSha": sha, "status": "completed", "conclusion": conclusion,
            "url": f"https://ci/{run_id}"}


class Decision(unittest.TestCase):
    def test_only_a_red_lint_landing_on_a_green_base_is_reverted(self):
        lint = {"level": "lint"}
        self.assertEqual(follow_ci.decision(lint, "success", "success"), "green")
        self.assertEqual(follow_ci.decision(lint, "failure", "success"), "revert")
        self.assertIn("already red", follow_ci.decision(lint, "failure", "failure"))
        self.assertIn("more than lint", follow_ci.decision({"level": "changed"}, "failure", "success"))
        self.assertIn("itself a revert", follow_ci.decision({"level": "lint", "revert": True}, "failure", "success"))
        self.assertIn("already reverted", follow_ci.decision({**lint, "reverted_by": "b" * 40}, "failure", "success"))
        self.assertIn("not landed through", follow_ci.decision(None, "failure", "success"))
        self.assertIn("later run", follow_ci.decision(lint, "cancelled", "success"))


class Follow(unittest.TestCase):
    def setUp(self):
        self.common = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.common)
        self.said = []
        self.reverted = []
        landings.append(landings.ledger(self.common), {"sha": "a" * 40, "base": "b" * 40, "level": "lint", "ci": None})

    def follow(self, gh):
        return follow_ci.follow(self.common, "a" * 40, gh, self.said.append,
                                reverter=lambda common, row, say: self.reverted.append(row["sha"]) or "c" * 40)

    def row(self):
        return landings.find(self.common, "a" * 40)

    def test_a_green_run_is_recorded(self):
        self.assertEqual(self.follow(FakeGh([run(2, "a" * 40, "success")])), "green")
        self.assertEqual((self.row()["ci"], self.row()["ci_url"]), ("success", "https://ci/2"))

    def test_a_red_run_is_rerun_once_and_a_pass_is_flaky_not_reverted(self):
        gh = FakeGh([run(2, "a" * 40, "failure"), run(1, "b" * 40, "success")], after_rerun="success")
        self.follow(gh)
        self.assertEqual((gh.reruns, self.reverted, self.row()["ci_flaky"]), ([2], [], True))
        self.assertIn("flaky", self.said[-1])

    def test_still_red_after_the_rerun_is_reverted(self):
        self.assertEqual(self.follow(FakeGh([run(2, "a" * 40, "failure"), run(1, "b" * 40, "success")])), "revert")
        self.assertEqual(self.reverted, ["a" * 40])
        self.assertEqual((self.row()["ci"], self.row()["reverted_by"]), ("failure", "c" * 40))

    def test_red_on_a_red_main_is_only_reported(self):
        self.follow(FakeGh([run(2, "a" * 40, "failure"), run(1, "b" * 40, "failure")]))
        self.assertEqual(self.reverted, [])
        self.assertIn("already red", self.said[-1])

    def test_no_run_yet_records_nothing(self):
        self.assertIsNone(follow_ci.follow(self.common, "a" * 40, FakeGh([]), self.said.append, wait=False))
        self.assertIsNone(self.row()["ci"])

    def test_pending_rows_are_the_unrecorded_ones_that_had_time_to_run(self):
        ledger = landings.ledger(self.common)
        landings.append(ledger, {"sha": "d" * 40, "at": 1000, "ci": None})
        landings.append(ledger, {"sha": "e" * 40, "at": 1000, "ci": "success"})
        landings.append(ledger, {"sha": "f" * 40, "at": 9000, "ci": None})
        self.assertEqual(follow_ci.pending(self.common, 9500, settle=1000), ["d" * 40])


class Revert(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.common = self.repos.main / ".git"
        self.said = []

    def landed(self, path, text, subject):
        write(self.repos.main / path, text)
        sha = commit(self.repos.main, subject)
        git(self.repos.main, "push", "-q", "origin", "main")
        return sha

    def test_the_revert_lands_through_its_own_worktree_which_is_then_removed(self):
        sha = self.landed("feature.txt", "broken\n", "Add the feature")

        reverted = follow_ci.revert(self.common, {"sha": sha, "subject": "Add the feature"}, self.said.append,
                                    check=PASS, land=PUSH, setup=PASS)

        self.assertEqual(self.repos.remote_main(), reverted)
        self.assertEqual(git(self.repos.main, "log", "-1", "--format=%s%n%b", reverted).strip(),
                         "Revert Add the feature")
        self.assertNotIn("feature.txt", git(self.repos.main, "ls-tree", "--name-only", reverted))
        self.assertFalse((self.repos.main / ".claude" / "worktrees" / f"revert-{sha[:7]}").exists())
        self.assertNotIn(f"revert-{sha[:7]}", git(self.repos.main, "branch", "--list"))

    def test_a_revert_that_conflicts_or_fails_its_check_lands_nothing(self):
        sha = self.landed("feature.txt", "broken\n", "Add the feature")
        self.landed("feature.txt", "changed since\n", "Change the feature")
        before = self.repos.remote_main()
        with self.assertRaisesRegex(follow_ci.FollowError, "conflicts"):
            follow_ci.revert(self.common, {"sha": sha}, self.said.append, check=PASS, land=PUSH, setup=PASS)

        other = self.landed("other.txt", "x\n", "Add other")
        with self.assertRaisesRegex(follow_ci.FollowError, "lint check failed"):
            follow_ci.revert(self.common, {"sha": other}, self.said.append, check=["false"], land=PUSH, setup=PASS)
        self.assertNotEqual(self.repos.remote_main(), before)
        self.assertEqual(git(self.repos.main, "log", "-1", "--format=%s", self.repos.remote_main()), "Add other")


if __name__ == "__main__":
    unittest.main()
