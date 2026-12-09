import fcntl
import sys
import threading
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import land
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

    def land(self, worktree=None, check=PASS, migrate=MIGRATE):
        return land.land(worktree or self.tree, check=check, say=self.said.append, migrate=migrate)

    def land_elsewhere(self, path, text):
        other = self.repos.worktree(f"other-{len(self.said)}-{time.monotonic_ns()}")
        write(other / path, text)
        sha = commit(other, f"Change {path} elsewhere")
        land.land(other, check=PASS, say=lambda _: None, migrate=MIGRATE)
        return sha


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


class AfterOthersLanded(LandTest):
    def test_rebases_onto_their_work_and_checks_again(self):
        theirs = self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "mine.txt", "mine\n")
        commit(self.tree, "Add mine")
        marker = self.repos.root / "checked"

        self.land(check=["touch", str(marker)])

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
            self.land(check=FAIL)

        self.assertEqual(self.repos.remote_main(), theirs)

    def test_a_failed_check_leaves_the_branch_as_it_was_so_the_next_landing_checks_again(self):
        self.land_elsewhere("theirs.txt", "theirs\n")
        write(self.tree / "mine.txt", "mine\n")
        mine = commit(self.tree, "Add mine")
        with self.assertRaises(land.LandError):
            self.land(check=FAIL)

        self.assertEqual(git(self.tree, "rev-parse", "HEAD"), mine)
        marker = self.repos.root / "checked"
        self.land(check=["touch", str(marker)])
        self.assertTrue(marker.exists())

    def test_a_conflict_lands_nothing_and_leaves_the_branch_as_it_was(self):
        theirs = self.land_elsewhere("README.md", "theirs\n")
        write(self.tree / "README.md", "mine\n")
        mine = commit(self.tree, "Change the readme")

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
        worker.join(timeout=10)

        self.assertEqual(self.repos.remote_main(), sha)
        self.assertIn("other-task", "\n".join(self.said))


if __name__ == "__main__":
    unittest.main()
