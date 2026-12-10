import sys
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_passes
from worktree_fixture import Repos, commit, git, write


class InARepo(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.tree = self.repos.worktree("task")

    def record(self, level, started=None):
        return check_passes.record(self.tree, level, started or check_passes.working_tree(self.tree))

    def head_tree(self, root=None):
        return git(root or self.tree, "rev-parse", "HEAD^{tree}")


class Recording(InARepo):
    def test_a_pass_on_uncommitted_files_covers_the_commit_of_exactly_those_files(self):
        write(self.tree / "README.md", "edited\n")
        write(self.tree / "new.txt", "untracked\n")

        self.assertTrue(self.record("changed"))
        commit(self.tree, "Commit what was checked")

        self.assertEqual(check_passes.passed(self.tree, self.head_tree()), "changed")

    def test_a_commit_that_differs_from_what_was_checked_has_no_pass(self):
        write(self.tree / "new.txt", "checked\n")
        self.record("full")
        write(self.tree / "new.txt", "edited after the check\n")
        commit(self.tree, "Commit something else")

        self.assertIsNone(check_passes.passed(self.tree, self.head_tree()))

    def test_ignored_files_do_not_change_what_was_checked(self):
        self.record("quick")
        write(self.tree / "local.txt", "ignored\n")

        self.assertEqual(check_passes.passed(self.tree, check_passes.working_tree(self.tree)), "quick")

    def test_files_changed_while_the_check_ran_are_not_recorded(self):
        started = check_passes.working_tree(self.tree)
        write(self.tree / "new.txt", "edited during the check\n")

        self.assertFalse(self.record("full", started))
        self.assertIsNone(check_passes.passed(self.tree, started))

    def test_query_data_the_check_regenerates_still_counts(self):
        started = check_passes.working_tree(self.tree)
        write(self.tree / ".sqlx" / "query-1.json", "{}\n")

        self.assertTrue(self.record("changed", started))
        commit(self.tree, "Commit the regenerated query data")

        self.assertEqual(check_passes.passed(self.tree, self.head_tree()), "changed")

    def test_a_lower_pass_never_replaces_a_higher_one(self):
        self.record("full")
        self.record("quick")

        self.assertEqual(check_passes.passed(self.tree, self.head_tree()), "full")

    def test_a_pass_in_one_worktree_counts_in_another_with_the_same_files(self):
        other = self.repos.worktree("other")
        self.record("changed")

        self.assertEqual(check_passes.passed(other, self.head_tree(other)), "changed")

    def test_recording_leaves_the_real_index_alone(self):
        write(self.tree / "new.txt", "untracked\n")
        self.record("quick")

        self.assertEqual(git(self.tree, "status", "--porcelain"), "?? new.txt")

    def test_old_passes_are_dropped(self):
        self.record("full")
        write(self.tree / "new.txt", "later\n")
        later = time.time() + check_passes.KEEP + 60
        check_passes.record(self.tree, "quick", check_passes.working_tree(self.tree), now=lambda: later)

        self.assertIsNone(check_passes.passed(self.tree, self.head_tree()))


class SpecEdits(InARepo):
    def test_a_pass_covers_later_edits_to_specs_alone(self):
        self.record("full")
        write(self.tree / "specs" / "plans.md", "status: approved\n")
        commit(self.tree, "Drop the unbuilt line")

        self.assertEqual(check_passes.covering(self.tree, self.head_tree(), "full"), ("full", ["specs/plans.md"]))

    def test_the_exact_files_need_no_spec_allowance(self):
        self.record("changed")

        self.assertEqual(check_passes.covering(self.tree, self.head_tree(), "changed"), ("changed", []))

    def test_edits_beyond_specs_need_their_own_pass(self):
        self.record("full")
        write(self.tree / "specs" / "plans.md", "status: approved\n")
        write(self.tree / "e2e" / "scenarios" / "plans.spec.ts", "changed\n")
        commit(self.tree, "Change a scenario too")

        self.assertIsNone(check_passes.covering(self.tree, self.head_tree(), "full"))

    def test_a_pass_below_what_is_needed_covers_nothing(self):
        self.record("quick")
        write(self.tree / "specs" / "plans.md", "status: approved\n")
        commit(self.tree, "Drop the unbuilt line")

        self.assertIsNone(check_passes.covering(self.tree, self.head_tree(), "changed"))


class Levels(unittest.TestCase):
    def test_the_check_flag_names_the_level(self):
        self.assertEqual(check_passes.level_for([], {}), "full")
        self.assertEqual(check_passes.level_for(["--changed"], {}), "changed")
        self.assertEqual(check_passes.level_for(["--quick"], {}), "quick")
        self.assertEqual(check_passes.level_for(["--lint"], {}), "lint")

    def test_a_partial_or_narrowed_run_is_no_pass(self):
        for args in (["--part", "lint"], ["--quick", "--part", "lint,rust"], ["--changed", "--", "tests/home.spec.ts"]):
            self.assertIsNone(check_passes.level_for(args, {}), args)

    def test_a_check_against_another_base_is_no_pass(self):
        self.assertIsNone(check_passes.level_for(["--changed"], {"CHANGED_SINCE": "HEAD"}))
        self.assertEqual(check_passes.level_for(["--changed"], {"CHANGED_SINCE": "origin/main"}), "changed")

    def test_a_higher_level_covers_a_lower_one(self):
        self.assertTrue(check_passes.covers("full", "changed"))
        self.assertTrue(check_passes.covers("changed", "changed"))
        self.assertFalse(check_passes.covers("quick", "changed"))
        self.assertFalse(check_passes.covers(None, "quick"))
        self.assertTrue(check_passes.covers("quick", "lint"))
        self.assertFalse(check_passes.covers("lint", "quick"))


if __name__ == "__main__":
    unittest.main()
