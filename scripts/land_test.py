import fcntl
import sys
import threading
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_passes
import land
import landings
from worktree_fixture import Repos, commit, git, write

PASS = ["true"]
FAIL = ["false"]
MIGRATE = [sys.executable, "-c", "open('migrated', 'a').write('ran\\n')"]


class LandTest(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.main = self.repos.main
        self.tree = self.repos.worktree("task")
        self.said = []

    def land(self, worktree=None, check=PASS, light=PASS, migrate=MIGRATE, lint=None):
        tree = worktree or self.tree
        self.checked(tree)
        return land.land(tree, check=check, light=light, lint=lint or light, say=self.said.append, migrate=migrate)

    def checked(self, tree, level="full"):
        check_passes.record(tree, level, check_passes.working_tree(tree))

    def land_elsewhere(self, path, text):
        other = self.repos.worktree(f"other-{len(self.said)}-{time.monotonic_ns()}")
        write(other / path, text)
        sha = commit(other, f"Change {path} elsewhere")
        self.checked(other)
        land.land(other, check=PASS, light=PASS, say=lambda _: None, migrate=MIGRATE)
        return sha

    def markers(self):
        full, light = self.repos.root / "full", self.repos.root / "light"
        return full, light, ["touch", str(full)], ["touch", str(light)]


class Migrations(LandTest):
    def test_landing_a_migration_runs_it_in_the_main_checkout(self):
        write(self.tree / "migrations" / "1_add.sql", "SELECT 1;\n")
        commit(self.tree, "Add a migration")

        self.land()

        self.assertEqual((self.main / "migrated").read_text(), "ran\n")
        self.assertIn("Applied the new migrations", "\n".join(self.said))

    def test_landing_without_a_migration_runs_none(self):
        write(self.tree / "feature.txt", "done\n")
        commit(self.tree, "Add the feature")

        self.land()

        self.assertFalse((self.main / "migrated").exists())

    def test_a_failed_migration_still_lands_and_says_how_to_run_it(self):
        write(self.tree / "migrations" / "1_add.sql", "SELECT 1;\n")
        sha = commit(self.tree, "Add a migration")

        self.land(migrate=FAIL)

        self.assertEqual(self.repos.remote_main(), sha)
        self.assertIn("migrate run", "\n".join(self.said))

    def test_no_migration_runs_when_the_main_checkout_cannot_fast_forward(self):
        write(self.main / "migrations" / "1_add.sql", "local edit\n")
        write(self.tree / "migrations" / "1_add.sql", "SELECT 1;\n")
        commit(self.tree, "Add a migration")

        self.land()

        self.assertFalse((self.main / "migrated").exists())


class Landing(LandTest):
    def test_puts_the_branch_on_origin_main_and_the_main_checkout(self):
        write(self.tree / "feature.txt", "done\n")
        sha = commit(self.tree, "Add the feature")

        self.land()

        self.assertEqual(self.repos.remote_main(), sha)
        self.assertEqual(git(self.main, "rev-parse", "HEAD"), sha)
        self.assertEqual((self.main / "feature.txt").read_text(), "done\n")
        self.assertIn("Add the feature", "\n".join(self.said))

    def test_says_so_when_there_is_nothing_to_land(self):
        before = self.repos.remote_main()

        self.land()

        self.assertEqual(self.repos.remote_main(), before)
        self.assertIn("Nothing to land", "\n".join(self.said))

    def test_skips_the_check_when_main_has_not_moved(self):
        write(self.tree / "feature.txt", "done\n")
        sha = commit(self.tree, "Add the feature")

        self.land(check=FAIL)

        self.assertEqual(self.repos.remote_main(), sha)


class Refusing(LandTest):
    def test_refuses_in_the_main_checkout(self):
        with self.assertRaisesRegex(land.LandError, "worktree"):
            self.land(worktree=self.main)

    def test_refuses_with_uncommitted_changes(self):
        before = self.repos.remote_main()
        write(self.tree / "README.md", "half done\n")

        with self.assertRaisesRegex(land.LandError, "README.md"):
            self.land()

        self.assertEqual(self.repos.remote_main(), before)


class Gate(LandTest):
    def land_unchecked(self, skip=False):
        return land.land(self.tree, check=PASS, light=PASS, say=self.said.append, migrate=MIGRATE, skip=skip)

    def test_refuses_without_a_passing_check_of_these_files(self):
        before = self.repos.remote_main()
        write(self.tree / "feature.txt", "done\n")
        commit(self.tree, "Add the feature")

        with self.assertRaisesRegex(land.LandError, "check-summary.sh --lint"):
            self.land_unchecked()

        self.assertEqual(self.repos.remote_main(), before)

    def test_lands_with_a_pass_recorded_before_committing(self):
        write(self.tree / "feature.txt", "done\n")
        self.checked(self.tree, "quick")
        sha = commit(self.tree, "Add the feature")

        self.land_unchecked()

        self.assertEqual(self.repos.remote_main(), sha)
        self.assertIn("passed on exactly these files", "\n".join(self.said))

    def test_refuses_when_the_commit_differs_from_what_passed(self):
        write(self.tree / "feature.txt", "checked\n")
        self.checked(self.tree)
        write(self.tree / "feature.txt", "edited after the check\n")
        commit(self.tree, "Add the feature")

        with self.assertRaisesRegex(land.LandError, "No passing check"):
            self.land_unchecked()

    def test_refuses_a_pass_below_what_the_files_need(self):
        write(self.tree / "scripts" / "tool.py", "changed\n")
        self.checked(self.tree, "quick")
        commit(self.tree, "Change a script")

        with self.assertRaisesRegex(land.LandError, r"--quick.*check-summary.sh --changed"):
            self.land_unchecked()

    def test_the_core_needs_the_full_check(self):
        write(self.tree / "src" / "routes.rs", "changed\n")
        self.checked(self.tree, "changed")
        commit(self.tree, "Change a route")

        with self.assertRaisesRegex(land.LandError, "src/routes.rs"):
            self.land_unchecked()

    def test_a_builders_pass_covers_its_merged_branch(self):
        builder = self.repos.worktree("builder")
        write(builder / "built.txt", "built\n")
        commit(builder, "Build the spec")
        self.checked(builder)
        git(self.tree, "merge", "--no-ff", "-q", "-m", "Merge the spec", "worktree-builder")

        self.land_unchecked()

        self.assertEqual(git(self.main, "log", "-1", "--format=%s"), "Merge the spec")

    def test_a_builders_pass_covers_the_merge_that_edits_its_spec(self):
        builder = self.repos.worktree("builder")
        write(builder / "built.txt", "built\n")
        commit(builder, "Build the spec")
        self.checked(builder)
        git(self.tree, "merge", "--no-ff", "--no-commit", "-q", "worktree-builder")
        write(self.tree / "specs" / "plans.md", "status: approved\n")
        commit(self.tree, "Merge plans")

        self.land_unchecked()

        self.assertEqual(git(self.main, "log", "-1", "--format=%s"), "Merge plans")
        self.assertIn("apart from edits to specs/plans.md", "\n".join(self.said))

    def test_docs_landed_with_skip_check_need_no_pass(self):
        write(self.tree / "docs" / "deploy.md", "changed\n")
        sha = commit(self.tree, "Change the docs")

        self.land_unchecked(skip=True)

        self.assertEqual(self.repos.remote_main(), sha)


class AfterOthersLanded(LandTest):
    def test_rebases_onto_their_work_and_checks_again(self):
        theirs = self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "mine.txt", "mine\n")
        commit(self.tree, "Add mine")
        _, marker, _, light = self.markers()

        self.land(light=light)

        self.assertTrue(marker.exists())
        landed = self.repos.remote_main()
        self.assertEqual(git(self.main, "rev-parse", f"{landed}^"), theirs)
        self.assertEqual((self.main / "theirs.txt").read_text(), "theirs\n")
        self.assertEqual((self.main / "mine.txt").read_text(), "mine\n")

    def test_lands_nothing_when_the_check_fails(self):
        theirs = self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "mine.txt", "mine\n")
        commit(self.tree, "Add mine")

        with self.assertRaisesRegex(land.LandError, "check"):
            self.land(light=FAIL)

        self.assertEqual(self.repos.remote_main(), theirs)

    def test_a_failed_check_leaves_the_branch_as_it_was_so_the_next_landing_checks_again(self):
        self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "mine.txt", "mine\n")
        mine = commit(self.tree, "Add mine")
        with self.assertRaises(land.LandError):
            self.land(light=FAIL)

        self.assertEqual(git(self.tree, "rev-parse", "HEAD"), mine)
        _, marker, _, light = self.markers()
        self.land(light=light)
        self.assertTrue(marker.exists())

    def test_a_conflict_lands_nothing_and_leaves_the_branch_as_it_was(self):
        theirs = self.land_elsewhere("README.md", "theirs\n")
        write(self.tree / "README.md", "mine\n")
        mine = commit(self.tree, "Change the readme")
        self.checked(self.tree)

        with self.assertRaisesRegex(land.LandError, "README.md"):
            self.land()

        self.assertEqual(self.repos.remote_main(), theirs)
        self.assertEqual(git(self.tree, "rev-parse", "HEAD"), mine)
        self.assertEqual(git(self.tree, "status", "--porcelain"), "")

    def test_keeps_a_merge_commit(self):
        builder = self.repos.worktree("builder")
        write(builder / "built.txt", "built\n")
        commit(builder, "Build the spec")
        git(self.tree, "merge", "--no-ff", "-q", "-m", "Merge the spec", "worktree-builder")
        self.land_elsewhere("theirs.txt", "theirs\n")

        self.land()

        landed = self.repos.remote_main()
        self.assertEqual(git(self.main, "log", "-1", "--format=%s", landed), "Merge the spec")
        self.assertEqual(len(git(self.main, "log", "-1", "--format=%P", landed).split()), 2)


class Rechecking(LandTest):
    def test_no_shared_files_needs_only_the_light_recheck(self):
        self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "mine.txt", "mine\n")
        commit(self.tree, "Add mine")
        full, light, full_check, light_check = self.markers()

        self.land(check=full_check, light=light_check)

        self.assertTrue(light.exists())
        self.assertFalse(full.exists())
        self.assertIn("no files in common", "\n".join(self.said))

    def test_a_file_both_changed_needs_the_full_recheck(self):
        write(self.main / "notes.txt", "one\ntwo\nthree\nfour\nfive\n")
        commit(self.main, "Add notes")
        git(self.main, "push", "-q", "origin", "main")
        tree = self.repos.worktree("both")
        self.land_elsewhere("notes.txt", "one\ntwo\nthree\nfour\nfive\ntheirs\n")
        write(tree / "notes.txt", "mine\none\ntwo\nthree\nfour\nfive\n")
        commit(tree, "Change the notes")
        full, light, full_check, light_check = self.markers()

        self.land(worktree=tree, check=full_check, light=light_check)

        self.assertTrue(full.exists())
        self.assertFalse(light.exists())
        self.assertEqual((self.main / "notes.txt").read_text(), "mine\none\ntwo\nthree\nfour\nfive\ntheirs\n")
        self.assertIn("notes.txt", "\n".join(self.said))

    def test_a_change_to_the_build_needs_the_full_recheck(self):
        self.land_elsewhere("Cargo.lock", "bumped\n")
        write(self.tree / "mine.txt", "mine\n")
        commit(self.tree, "Add mine")
        full, light, full_check, light_check = self.markers()

        self.land(check=full_check, light=light_check)

        self.assertTrue(full.exists())
        self.assertFalse(light.exists())
        self.assertIn("Cargo.lock", "\n".join(self.said))

    def test_any_core_file_elsewhere_needs_the_full_recheck(self):
        for core in ("src/config.rs", "src/routes.rs", "src/jobs/runner.rs", "src/layout/shell.rs"):
            self.assertTrue(core.startswith(land.BUILD), core)

    def test_core_rust_elsewhere_needs_the_full_recheck(self):
        self.land_elsewhere("src/web.rs", "changed\n")
        write(self.tree / "src" / "pages" / "home.rs", "mine\n")
        commit(self.tree, "Add mine")
        full, light, full_check, light_check = self.markers()

        self.land(check=full_check, light=light_check)

        self.assertTrue(full.exists())
        self.assertFalse(light.exists())

    def test_the_light_recheck_still_runs_the_rust_tests(self):
        self.assertIn("rust", " ".join(land.LIGHT))

    def test_skipping_the_check_is_refused_for_anything_but_docs(self):
        self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "scripts" / "land.py", "changed\n")
        commit(self.tree, "Change landing")

        self.checked(self.tree)
        with self.assertRaisesRegex(land.LandError, "scripts/land.py"):
            land.land(self.tree, check=PASS, light=PASS, say=self.said.append, skip=True)

    def test_skipping_the_check_is_allowed_for_docs(self):
        self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "docs" / "deploy.md", "changed\n")
        commit(self.tree, "Change the docs")
        full, light, full_check, light_check = self.markers()

        land.land(self.tree, check=full_check, light=light_check, say=self.said.append, skip=True)

        self.assertFalse(full.exists() or light.exists())
        self.assertEqual(git(self.main, "log", "-1", "--format=%s"), "Change the docs")

    def test_names_what_landed_meanwhile_and_that_nothing_was_overwritten(self):
        self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "mine.txt", "mine\n")
        commit(self.tree, "Add mine")

        self.land()

        said = "\n".join(self.said)
        self.assertIn("Change theirs.txt elsewhere", said)
        self.assertIn("nothing on main was overwritten", said)

    def test_says_no_recheck_was_needed_when_main_has_not_moved(self):
        write(self.tree / "mine.txt", "mine\n")
        commit(self.tree, "Add mine")

        self.land()

        self.assertIn("main hadn't moved", "\n".join(self.said))


class LintOnly(LandTest):
    def common(self):
        return Path(git(self.main, "rev-parse", "--path-format=absolute", "--git-common-dir"))

    def red(self, *shas):
        for sha in shas:
            landings.append(landings.ledger(self.common()), {"sha": sha * 40, "score": 12, "ci": "failure"})

    def test_a_low_score_rechecks_with_lint_only_when_nothing_overlaps(self):
        self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "mine.txt", "mine\n")
        commit(self.tree, "Add mine")
        lint_marker, light_marker = self.repos.root / "lint", self.repos.root / "light"

        self.land(light=["touch", str(light_marker)], lint=["touch", str(lint_marker)])

        self.assertTrue(lint_marker.exists())
        self.assertFalse(light_marker.exists())

    def test_two_red_low_landings_pause_lint_only(self):
        self.red("a", "b")
        write(self.tree / "feature.txt", "done\n")
        self.checked(self.tree, "lint")
        commit(self.tree, "Add the feature")

        with self.assertRaisesRegex(land.LandError, r"--changed.*paused.*aaaaaaa, bbbbbbb"):
            land.land(self.tree, check=PASS, light=PASS, say=self.said.append, migrate=MIGRATE)

        self.checked(self.tree, "changed")
        land.land(self.tree, check=PASS, light=PASS, say=self.said.append, migrate=MIGRATE)
        self.assertEqual(git(self.main, "log", "-1", "--format=%s"), "Add the feature")

    def test_a_revert_lands_on_lint_even_while_paused(self):
        self.red("a", "b")
        write(self.tree / "feature.txt", "done\n")
        self.checked(self.tree, "lint")
        commit(self.tree, "Revert Add the feature")

        land.land(self.tree, check=PASS, light=PASS, say=self.said.append, migrate=MIGRATE)

        row = landings.read(landings.ledger(self.common()))[-1]
        self.assertTrue(row["revert"])

    def test_the_nightly_job_lands_nothing_scored_40_or_more(self):
        nightly = self.repos.worktree("nightly-2026-12-10")
        write(nightly / "scripts" / "tool.py", "changed\n")
        self.checked(nightly, "full")
        commit(nightly, "Change a script")

        with self.assertRaisesRegex(land.LandError, "nightly job lands only scores under 40.*scripts/tool.py"):
            land.land(nightly, check=PASS, light=PASS, say=self.said.append, migrate=MIGRATE)

    def test_the_nightly_job_lands_a_small_fix(self):
        nightly = self.repos.worktree("nightly-2026-12-10")
        write(nightly / "feature.txt", "fixed\n")
        self.checked(nightly, "lint")
        sha = commit(nightly, "Fix the feature")

        land.land(nightly, check=PASS, light=PASS, say=self.said.append, migrate=MIGRATE)
        self.assertEqual(self.repos.remote_main(), sha)

    def test_every_landing_is_logged(self):
        write(self.tree / "feature.txt", "done\n")
        sha = commit(self.tree, "Add the feature")
        base = self.repos.remote_main()

        self.land()

        row = landings.read(landings.ledger(self.common()))[-1]
        self.assertEqual({key: row[key] for key in ("sha", "base", "worktree", "subject", "commits", "score",
                                                    "level", "files", "revert", "ci", "recheck")},
                         {"sha": sha, "base": base, "worktree": "task", "subject": "Add the feature", "commits": 1,
                          "score": 1, "level": "lint", "files": 1, "revert": False, "ci": None, "recheck": None})
        self.assertGreaterEqual(row["minutes"], 0)


class TheMainCheckout(LandTest):
    def test_lands_even_when_the_main_checkout_cannot_fast_forward(self):
        write(self.main / "README.md", "edited by hand\n")
        write(self.tree / "README.md", "mine\n")
        sha = commit(self.tree, "Change the readme")

        self.land()

        self.assertEqual(self.repos.remote_main(), sha)
        self.assertEqual((self.main / "README.md").read_text(), "edited by hand\n")
        self.assertIn("git merge --ff-only origin/main", "\n".join(self.said))


class PushFailures(LandTest):
    def test_shows_why_the_push_failed(self):
        hook = self.repos.remote / "hooks" / "pre-receive"
        write(hook, "#!/bin/sh\necho denied by the test >&2\nexit 1\n")
        hook.chmod(0o755)
        write(self.tree / "feature.txt", "done\n")
        commit(self.tree, "Add the feature")

        with self.assertRaisesRegex(land.LandError, "denied by the test"):
            self.land()


class OneAtATime(LandTest):
    def test_gives_up_waiting_for_a_stuck_landing(self):
        write(self.tree / "feature.txt", "done\n")
        commit(self.tree, "Add the feature")
        lock_path = Path(git(self.main, "rev-parse", "--path-format=absolute", "--git-common-dir")) / "land.lock"
        with open(lock_path, "a+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            lock.write("stuck-task")
            lock.flush()
            with self.assertRaisesRegex(land.LandError, "stuck-task"):
                land.land(self.tree, check=PASS, say=self.said.append, wait=0.3)

    def test_waits_while_another_session_is_landing(self):
        write(self.tree / "feature.txt", "done\n")
        sha = commit(self.tree, "Add the feature")
        lock_path = Path(git(self.main, "rev-parse", "--path-format=absolute", "--git-common-dir")) / "land.lock"
        with open(lock_path, "a+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            lock.write("other-task")
            lock.flush()
            worker = threading.Thread(target=self.land)
            worker.start()
            worker.join(timeout=1)
            self.assertTrue(worker.is_alive())
            self.assertNotEqual(self.repos.remote_main(), sha)
        worker.join(timeout=60)

        self.assertEqual(self.repos.remote_main(), sha)
        self.assertIn("other-task", "\n".join(self.said))


if __name__ == "__main__":
    unittest.main()
