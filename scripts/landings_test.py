import json
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import landings
from worktree_fixture import Repos, git, write

SCRIPTS = Path(__file__).resolve().parent


def landing(sha, score=12, ci=None, **fields):
    return {"sha": sha * 7, "score": score, "ci": ci, **fields}


class Ledger(unittest.TestCase):
    def setUp(self):
        self.common = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.common)

    def test_rows_append_and_update_by_sha(self):
        path = landings.ledger(self.common)
        landings.append(path, landing("a"))
        landings.append(path, landing("b"))
        landings.update(self.common, "a" * 7, ci="success")
        self.assertEqual([(row["sha"], row["ci"]) for row in landings.read(path)],
                         [("a" * 7, "success"), ("b" * 7, None)])
        self.assertEqual(landings.find(self.common, "b" * 7)["score"], 12)

    def test_a_broken_line_is_skipped(self):
        path = landings.ledger(self.common)
        path.write_text('{"sha": "aaaaaaa"}\nnot json\n')
        self.assertEqual(landings.read(path), [{"sha": "aaaaaaa"}])

    def test_check_minutes_count_this_worktrees_runs_since_it_started(self):
        runs = landings.check_runs(self.common)
        for worktree, at, seconds in (("task", 100, 60), ("task", 200, 30), ("other", 200, 600), ("task", 50, 600)):
            landings.append(runs, {"worktree": worktree, "at": at, "seconds": seconds})
        self.assertEqual(landings.check_minutes(self.common, "task", 100), 1.5)


class Tripwire(unittest.TestCase):
    def test_two_red_of_the_last_ten_low_scored_landings_pause_lint_only(self):
        rows = [landing("a", ci="failure"), landing("b", ci="success"), landing("c", ci="failure")]
        self.assertEqual(landings.red_low_landings(rows), ["a" * 7, "c" * 7])

    def test_one_red_landing_does_not(self):
        self.assertEqual(landings.red_low_landings([landing("a", ci="failure"), landing("b", ci="success")]), [])

    def test_red_landings_roll_out_after_ten_green_ones(self):
        rows = [landing("a", ci="failure"), landing("b", ci="failure")]
        rows += [landing(str(n % 10), ci="success") for n in range(10)]
        self.assertEqual(landings.red_low_landings(rows), [])

    def test_higher_scores_reverts_and_unknown_results_do_not_count(self):
        rows = [landing("a", score=40, ci="failure"), landing("b", ci="failure", revert=True),
                landing("c", ci="failure"), landing("d", ci=None), landing("e", ci="cancelled")]
        self.assertEqual(landings.red_low_landings(rows), [])


class Summary(unittest.TestCase):
    def test_it_names_bands_waits_ci_and_the_tripwire(self):
        now = 10 * 86400
        rows = [landing("a", score=5, ci="success", at=now, minutes=10, check_minutes=1, lock_wait_s=60),
                landing("b", score=20, ci="failure", at=now, minutes=20, check_minutes=2, reverted_by="f" * 40),
                landing("c", score=75, ci=None, at=now, minutes=50, check_minutes=12, recheck_s=120),
                landing("d", score=5, ci="success", at=now - 8 * 86400, minutes=99)]
        text = landings.summary(rows, now)
        self.assertIn("Landings in the last 7 days: 3", text)
        self.assertIn("- 1-39: 2; median minutes from worktree to landed 15, in checks 1.5", text)
        self.assertIn("- 70+: 1; median minutes from worktree to landed 50, in checks 12", text)
        self.assertIn("other sessions' landings and rechecks: 3.0 min", text)
        self.assertIn("1 green, 1 red (1 reverted), 1 not known", text)
        self.assertIn("scores under 40: on", text)


class CheckRunsAreTimed(unittest.TestCase):
    def test_every_check_summary_run_is_logged_with_its_worktree_and_result(self):
        repos = Repos()
        self.addCleanup(repos.close)
        tree = repos.worktree("task")
        (tree / "scripts").mkdir(exist_ok=True)
        for name in ("check-summary.sh", "check_passes.py", "landings.py", "progress.py"):
            shutil.copy(SCRIPTS / name, tree / "scripts" / name)
        write(tree / "check.sh", "#!/usr/bin/env bash\nnow=$(date +%s)\n"
              "printf 'plan\\t%s\\tlint\\nstep\\t%s\\tFormatting\\n' $now $now >target/check-progress.tsv\n"
              "echo '==> Formatting'\nexit \"${FAIL:-0}\"\n")
        (tree / "check.sh").chmod(0o755)

        passed = subprocess.run(["bash", "scripts/check-summary.sh", "--lint"], cwd=tree, capture_output=True,
                                text=True)
        failed = subprocess.run(["bash", "scripts/check-summary.sh", "--lint"], cwd=tree, capture_output=True,
                                text=True, env={"PATH": "/usr/bin:/bin", "FAIL": "1"})

        self.assertEqual((passed.returncode, failed.returncode), (0, 1), passed.stdout + passed.stderr)
        common = Path(git(repos.main, "rev-parse", "--path-format=absolute", "--git-common-dir"))
        runs = [json.loads(line) for line in landings.check_runs(common).read_text().splitlines()]
        self.assertEqual([(run["worktree"], run["passed"], run["args"]) for run in runs],
                         [("task", True, ["--lint"]), ("task", False, ["--lint"])])
        self.assertEqual([(run["parts"], [name for name, _ in run["steps"]]) for run in runs],
                         [("lint", ["Formatting"]), ("lint", [])])


if __name__ == "__main__":
    unittest.main()
