import sys
import unittest
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import progress

LOG = """==> Formatting
==> Rust tests (with coverage)
test result: ok. 679 passed
==> Behavior tests (Playwright) --project=chromium
Running 347 tests using 12 workers
  ✓    1 [chromium] › tests/a.spec.ts:3:1 › one (1.2s)
  -    2 [chromium] › tests/b.spec.ts:9:1 › two
  ✘    3 [chromium] › tests/c.spec.ts:4:1 › three (3.0s)
"""


class ParseLog(unittest.TestCase):
    def test_reads_the_current_step_and_playwright_progress(self):
        state = progress.parse_log(LOG)
        self.assertEqual(state.step, "Behavior tests (Playwright) --project=chromium")
        self.assertEqual((state.tests_done, state.tests_total), (3, 347))

    def test_before_playwright_there_is_no_test_count(self):
        state = progress.parse_log("==> Formatting\n==> Rust tests (with coverage)\n")
        self.assertEqual(state.step, "Rust tests (with coverage)")
        self.assertIsNone(state.tests_total)


class Rerun(unittest.TestCase):
    def test_counts_only_the_latest_playwright_run(self):
        rerun = LOG + "==> Rerunning failed Playwright tests once\nRunning 1 test using 1 worker\n  ✓    1 [chromium] › tests/c.spec.ts:4:1 › three\n"
        state = progress.parse_log(rerun)
        self.assertEqual((state.tests_done, state.tests_total), (1, 1))


class CurrentLog(unittest.TestCase):
    def test_a_log_older_than_the_running_check_is_not_its_log(self):
        self.assertTrue(progress.log_is_current(log_mtime=1000, now=1100, elapsed=120))
        self.assertFalse(progress.log_is_current(log_mtime=900, now=1100, elapsed=120))


class Kind(unittest.TestCase):
    def test_reads_the_kind_of_check_from_its_arguments(self):
        self.assertEqual(progress.check_kind("bash ./check.sh"), "full")
        self.assertEqual(progress.check_kind("bash ./check.sh --changed"), "changed")
        self.assertEqual(progress.check_kind("bash ./check.sh --part lint"), "lint")
        self.assertEqual(progress.check_kind("bash ./check.sh --part=rust"), "rust")
        self.assertEqual(progress.check_kind("bash ./check.sh --part"), "part")


class Elapsed(unittest.TestCase):
    def test_parses_every_ps_etime_shape(self):
        self.assertEqual(progress.etime_seconds("05:07"), 307)
        self.assertEqual(progress.etime_seconds("01:00:05"), 3605)
        self.assertEqual(progress.etime_seconds("2-00:00:01"), 172801)


class CheckProcess(unittest.TestCase):
    def test_matches_the_check_script_not_shells_that_mention_it(self):
        self.assertTrue(progress.CHECK_PROCESS.search("/bin/bash ./check.sh --changed"))
        self.assertTrue(progress.CHECK_PROCESS.search("bash check.sh"))
        self.assertFalse(progress.CHECK_PROCESS.search("/bin/zsh -c cd repo; bash ./check.sh --changed & wait"))
        self.assertFalse(progress.CHECK_PROCESS.search("/bin/bash scripts/check-summary.sh --changed"))


class Failures(unittest.TestCase):
    def test_one_failing_part_leaves_the_other(self):
        def broken():
            raise ValueError("bad row")
        self.assertEqual(progress.label_from([broken, lambda: "CI 3m"]), "CI 3m")
        self.assertIsNone(progress.label_from([broken]))


class CheckLabel(unittest.TestCase):
    def test_playwright_left_comes_from_the_test_rate(self):
        state = progress.LogState("Behavior tests (Playwright)", 500, 1000)
        label = progress.check_label(state, elapsed=900, playwright_started=400, typical_total=None)
        self.assertEqual(label, "chk ███░░░ 500/1000 ~8m")

    def test_earlier_steps_use_the_last_run_of_the_same_kind(self):
        state = progress.LogState("Rust tests (with coverage)", None, None)
        label = progress.check_label(state, elapsed=300, playwright_started=None, typical_total=1200)
        self.assertEqual(label, "chk █░░░░░ Rust ~15m")

    def test_without_history_it_shows_the_step_and_elapsed_time(self):
        state = progress.LogState("Rust tests (with coverage)", None, None)
        label = progress.check_label(state, elapsed=125, playwright_started=None, typical_total=None)
        self.assertEqual(label, "chk Rust 2m")


class TypicalCheck(unittest.TestCase):
    def test_uses_the_median_of_recent_runs_so_one_early_failure_doesnt_skew_it(self):
        self.assertEqual(progress.typical_check({"full": [1500, 60, 1400]}, "full"), 1400)
        self.assertIsNone(progress.typical_check({}, "full"))


class RunTotal(unittest.TestCase):
    def test_the_finish_is_the_logs_last_write_not_the_last_poll(self):
        run = {"elapsed": 99, "started_at": 1000}
        self.assertEqual(progress.run_total(run, log_mtime=1400), 400)
        self.assertEqual(progress.run_total(run, log_mtime=None), 99)
        self.assertEqual(progress.run_total({"elapsed": 99}, log_mtime=1400), 99)


class CiLabel(unittest.TestCase):
    NOW = datetime(2026, 11, 30, 18, 0, tzinfo=timezone.utc)

    def run_row(self, status, started, event="push", updated=None, conclusion=""):
        return {"status": status, "conclusion": conclusion, "event": event,
                "startedAt": started, "updatedAt": updated or started}

    def test_a_running_push_shows_progress_against_the_typical_run(self):
        runs = [
            self.run_row("in_progress", "2026-11-30T17:55:00Z"),
            self.run_row("completed", "2026-11-30T16:00:00Z", updated="2026-11-30T16:10:00Z", conclusion="success"),
            self.run_row("completed", "2026-11-30T15:00:00Z", updated="2026-11-30T15:10:00Z", conclusion="success"),
        ]
        self.assertEqual(progress.ci_label(runs, self.NOW), "CI ███░░░ ~5m")

    def test_an_overdue_run_says_by_how_much(self):
        runs = [
            self.run_row("in_progress", "2026-11-30T17:40:00Z"),
            self.run_row("completed", "2026-11-30T16:00:00Z", updated="2026-11-30T16:10:00Z", conclusion="success"),
        ]
        self.assertEqual(progress.ci_label(runs, self.NOW), "CI ██████ +10m")

    def test_nothing_running_shows_nothing(self):
        runs = [self.run_row("completed", "2026-11-30T16:00:00Z", updated="2026-11-30T16:10:00Z", conclusion="success")]
        self.assertIsNone(progress.ci_label(runs, self.NOW))

    def test_runs_missing_timestamps_are_skipped(self):
        runs = [
            self.run_row("in_progress", "2026-11-30T17:55:00Z"),
            {"status": "completed", "conclusion": "cancelled", "event": "push", "startedAt": None, "updatedAt": None},
            self.run_row("completed", "2026-11-30T16:00:00Z", updated="2026-11-30T16:10:00Z", conclusion="success"),
        ]
        self.assertEqual(progress.ci_label(runs, self.NOW), "CI ███░░░ ~5m")

    def test_a_stale_cache_shows_nothing(self):
        cache = {"fetched_at": 1000, "runs": [self.run_row("in_progress", "2026-11-30T17:55:00Z")]}
        self.assertEqual(progress.cached_runs(cache, now=1100), cache["runs"])
        self.assertEqual(progress.cached_runs(cache, now=1000 + 301), [])

    def test_several_running_runs_are_counted(self):
        runs = [
            self.run_row("in_progress", "2026-11-30T17:55:00Z"),
            self.run_row("in_progress", "2026-11-30T15:00:00Z", event="schedule"),
        ]
        self.assertEqual(progress.ci_label(runs, self.NOW), "CI×2 5m")


if __name__ == "__main__":
    unittest.main()
