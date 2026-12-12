import json
import re
import shutil
import sys
import tempfile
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
        self.assertTrue(progress.CHECK_PROCESS.search("/bin/bash scripts/check-summary.sh --changed"))


class Failures(unittest.TestCase):
    def test_one_failing_part_leaves_the_other(self):
        def broken():
            raise ValueError("bad row")
        self.assertEqual(progress.label_from([broken, lambda: "CI 3m"]), "CI 3m")
        self.assertIsNone(progress.label_from([broken]))


FULL = "lint scripts deps rust e2e coverage"
FULL_STEPS = [["Formatting", 1], ["Project conventions", 0], ["Script tests", 12], ["Clippy", 33],
              ["Dependencies", 1], ["sqlx offline query data", 0], ["Rust tests", 279], ["Coverage", 1],
              ["State machine report", 3], ["Building the e2e server", 0], ["Behavior tests", 602],
              ["State machine report", 3]]
FULL_RUN = {"parts": FULL, "steps": FULL_STEPS, "tests": 1200}
SIDECAR = ("plan\t1000\t" + FULL + "\n"
           "step\t1000\tFormatting\nstep\t1001\tProject conventions\nstep\t1001\tScript tests\n"
           "step\t1013\tClippy\nstep\t1046\tDependencies\nstep\t1047\tsqlx offline query data\n"
           "step\t1047\tRust tests\n")
BEHAVIOR = SIDECAR + ("step\t1326\tCoverage\nstep\t1327\tState machine report\n"
                      "step\t1330\tBuilding the e2e server\nstep\t1400\tBehavior tests\n")
NO_TESTS = progress.LogState(None, None, None)

SIDE = FULL + " side-by-side"
SIDE_STEPS = [["Formatting", 1], ["Project conventions", 0], ["Script tests", 12], ["Clippy", 33],
              ["Dependencies", 1], ["sqlx offline query data", 1], ["Building the e2e server", 13],
              ["Rust tests", 250], ["Behavior tests", 280], ["Coverage", 1], ["State machine report", 3]]
SIDE_RUN = {"parts": SIDE, "steps": SIDE_STEPS, "tests": 1200}
SIDE_BEFORE = ("plan\t1000\t" + SIDE + "\n"
               "step\t1000\tFormatting\nstep\t1001\tProject conventions\nstep\t1001\tScript tests\n"
               "step\t1013\tClippy\nstep\t1046\tDependencies\n")
SIDE_LANES = SIDE_BEFORE + ("step\t1047\tsqlx offline query data\trust\nstep\t1047\tBuilding the e2e server\te2e\n"
                            "step\t1048\tRust tests\trust\nstep\t1060\tBehavior tests\te2e\n")
SIDE_RUST_DONE = SIDE_LANES + "step\t1300\tCoverage\trust\ndone\t1301\trust\n"
SIDE_JOINED = SIDE_RUST_DONE + "done\t1340\te2e\nstep\t1340\tState machine report\n"


class ParseRun(unittest.TestCase):
    def test_reads_the_plan_and_when_each_step_started(self):
        run = progress.parse_run(SIDECAR)
        self.assertEqual((run.started, run.parts), (1000, FULL))
        self.assertEqual(run.steps[-1], ("Rust tests", 1047, None))
        self.assertEqual(progress.planned_steps(FULL).count("State machine report"), 2)

    def test_reads_which_side_each_step_ran_on_and_when_a_side_finished(self):
        run = progress.parse_run(SIDE_RUST_DONE)
        self.assertEqual(run.steps[-3:], (("Behavior tests", 1060, "e2e"), ("Coverage", 1300, "rust"),
                                          (None, 1301, "rust")))

    def test_no_plan_means_no_run(self):
        self.assertIsNone(progress.parse_run("step\t1000\tFormatting\n"))

    def test_every_step_check_sh_runs_belongs_to_a_part(self):
        script = (Path(progress.ROOT) / "check.sh").read_text()
        names = {name.split(" (")[0] for name in re.findall(r'^\s*step "([^"$]+)', script, re.M)}
        known = {step for steps in progress.PART_STEPS.values() for step in steps}
        self.assertTrue(names)
        self.assertEqual(names - known, set())


class TimeLeft(unittest.TestCase):
    def test_a_full_check_at_rust_tests_adds_the_steps_still_to_come(self):
        run = progress.parse_run(SIDECAR)
        left = progress.time_left(run, NO_TESTS, [FULL_RUN], now=1107)
        self.assertEqual(left, 219 + 1 + 3 + 0 + 602 + 3)

    def test_history_comes_from_runs_with_the_same_plan_first(self):
        changed = {"parts": "lint e2e", "steps": [["Behavior tests", 47]], "tests": 40}
        run = progress.parse_run(SIDECAR)
        self.assertEqual(progress.time_left(run, NO_TESTS, [FULL_RUN, changed], now=1107),
                         progress.time_left(run, NO_TESTS, [FULL_RUN], now=1107))

    def test_a_step_no_run_has_timed_gives_no_estimate(self):
        run = progress.parse_run(SIDECAR)
        self.assertIsNone(progress.time_left(run, NO_TESTS, [], now=1107))

    def test_playwright_starts_from_the_usual_seconds_per_test(self):
        run = progress.parse_run(BEHAVIOR)
        state = progress.LogState("Behavior tests (Playwright)", 0, 1000)
        self.assertAlmostEqual(progress.time_left(run, state, [FULL_RUN], now=1420), 602 / 1200 * 1000 - 20 + 3)

    def test_playwright_moves_to_its_own_rate_as_its_tests_finish(self):
        run = progress.parse_run(BEHAVIOR)
        usual, own = 602 / 1200, 300 / 500
        halfway = progress.LogState("Behavior tests (Playwright)", 500, 1000)
        self.assertAlmostEqual(progress.time_left(run, halfway, [FULL_RUN], now=1700),
                               1000 * (usual + own) / 2 - 300 + 3)
        nearly = progress.LogState("Behavior tests (Playwright)", 990, 1000)
        self.assertAlmostEqual(progress.time_left(run, nearly, [FULL_RUN], now=1700),
                               1000 * (usual * 0.01 + 300 / 990 * 0.99) - 300 + 3)

    def test_a_slow_start_does_not_swing_the_estimate(self):
        run = progress.parse_run(BEHAVIOR)
        slow_start = progress.LogState("Behavior tests (Playwright)", 160, 1200)
        self.assertLess(progress.time_left(run, slow_start, [FULL_RUN], now=1580), 9 * 60 + 30)

    def test_without_a_usual_rate_playwright_waits_for_a_tenth_of_its_tests(self):
        run = progress.parse_run(BEHAVIOR)
        no_rate = [{**FULL_RUN, "tests": None}]
        early = progress.LogState("Behavior tests (Playwright)", 50, 1000)
        later = progress.LogState("Behavior tests (Playwright)", 500, 1000)
        self.assertEqual(progress.time_left(run, early, no_rate, now=1430), 602 - 30 + 3)
        self.assertEqual(progress.time_left(run, later, no_rate, now=1700), 300 + 3)

    def test_the_rerun_of_failed_tests_counts_down_its_own_tests(self):
        run = progress.parse_run(BEHAVIOR + "step\t2000\tRerun\n")
        state = progress.LogState("Rerunning failed Playwright tests once", 3, 12)
        self.assertAlmostEqual(progress.time_left(run, state, [FULL_RUN], now=2030),
                               12 * (602 / 1200 * 0.75 + 10 * 0.25) - 30 + 3)

    def test_a_step_running_long_counts_as_almost_done(self):
        run = progress.parse_run(SIDECAR)
        self.assertEqual(progress.time_left(run, NO_TESTS, [FULL_RUN], now=1047 + 400), 1 + 3 + 0 + 602 + 3)


class TimeLeftSideBySide(unittest.TestCase):
    def test_before_the_sides_start_it_adds_the_longer_side(self):
        run = progress.parse_run(SIDE_BEFORE)
        self.assertEqual(progress.time_left(run, NO_TESTS, [SIDE_RUN], now=1046), 1 + (13 + 280) + 3)

    def test_while_both_sides_run_the_slower_one_decides(self):
        run = progress.parse_run(SIDE_LANES)
        rust, playwright = 250 - 52 + 1, 280 - 40
        self.assertEqual(progress.time_left(run, NO_TESTS, [SIDE_RUN], now=1100), max(rust, playwright) + 3)

    def test_a_finished_side_counts_for_nothing(self):
        run = progress.parse_run(SIDE_RUST_DONE)
        state = progress.LogState("Behavior tests (Playwright)", 600, 1200)
        self.assertAlmostEqual(progress.time_left(run, state, [SIDE_RUN], now=1310),
                               1200 * (280 / 1200 * 0.5 + 250 / 600 * 0.5) - 250 + 3)

    def test_after_both_sides_only_the_last_steps_are_left(self):
        run = progress.parse_run(SIDE_JOINED)
        self.assertEqual(progress.time_left(run, NO_TESTS, [SIDE_RUN], now=1341), 2)


class CheckLabel(unittest.TestCase):
    def test_shows_the_bar_the_step_and_the_minutes_left(self):
        run = progress.parse_run(SIDECAR)
        label = progress.check_label(run, NO_TESTS, left=828, now=1107)
        self.assertEqual(label, "check █░░░░░░░░░ 11% · Rust tests · ~14m left")

    def test_playwright_shows_its_test_count(self):
        run = progress.parse_run(BEHAVIOR)
        state = progress.LogState("Behavior tests (Playwright)", 500, 1000)
        label = progress.check_label(run, state, left=303, now=1700)
        self.assertEqual(label, "check ██████░░░░ 69% · Behavior tests 500/1000 · ~5m left")

    def test_under_a_minute_says_so(self):
        run = progress.parse_run(SIDECAR)
        self.assertTrue(progress.check_label(run, NO_TESTS, left=20, now=1107).endswith("· <1m left"))

    def test_without_an_estimate_it_shows_the_step_and_time_so_far(self):
        run = progress.parse_run(SIDECAR)
        self.assertEqual(progress.check_label(run, NO_TESTS, left=None, now=1167), "check Rust tests · 3m so far")

    def test_side_by_side_shows_the_step_each_side_is_on(self):
        run = progress.parse_run(SIDE_LANES)
        state = progress.LogState("Behavior tests (Playwright)", 500, 1200)
        self.assertEqual(progress.check_label(run, state, left=None, now=1180),
                         "check Rust tests + Behavior tests 500/1200 · 3m so far")
        done = progress.parse_run(SIDE_RUST_DONE)
        self.assertEqual(progress.check_label(done, state, left=None, now=1360),
                         "check Behavior tests 500/1200 · 6m so far")


class Timings(unittest.TestCase):
    LOG = "==> Behavior tests (Playwright)\nRunning 1200 tests using 4 workers\n==> Rerunning\nRunning 3 tests\n"

    def test_a_passing_run_records_every_step_and_the_test_count(self):
        sidecar = SIDECAR + "step\t1326\tCoverage\n"
        timings = progress.timings(sidecar, self.LOG, passed=True, started=999, end=1330)
        self.assertEqual(timings["parts"], FULL)
        self.assertEqual(timings["steps"][-2:], [["Rust tests", 279], ["Coverage", 4]])
        self.assertEqual(timings["tests"], 1200)

    def test_a_failed_run_leaves_out_the_step_that_failed(self):
        timings = progress.timings(SIDECAR, "", passed=False, started=999, end=1100)
        self.assertEqual(timings["steps"][-1], ["sqlx offline query data", 0])
        self.assertIsNone(timings["tests"])

    def test_a_rerun_leaves_out_the_first_playwright_run_that_failed(self):
        sidecar = BEHAVIOR + "step\t1900\tRerun\n"
        passed = progress.timings(sidecar, self.LOG, passed=True, started=999, end=1960)
        failed = progress.timings(sidecar, self.LOG, passed=False, started=999, end=1960)
        self.assertEqual([name for name, _ in passed["steps"]][-2:], ["Building the e2e server", "Rerun"])
        self.assertEqual([name for name, _ in failed["steps"]][-1], "Building the e2e server")

    def test_side_by_side_steps_are_timed_within_their_own_side(self):
        timings = progress.timings(SIDE_JOINED, self.LOG, passed=True, started=999, end=1343)
        self.assertEqual(timings["parts"], SIDE)
        self.assertEqual(timings["steps"][4:], [["Dependencies", 1], ["sqlx offline query data", 1],
                                                ["Building the e2e server", 13], ["Rust tests", 252],
                                                ["Behavior tests", 280], ["Coverage", 1],
                                                ["State machine report", 3]])

    def test_a_side_that_failed_leaves_out_its_failing_step_and_keeps_the_other_side(self):
        timings = progress.timings(SIDE_RUST_DONE, self.LOG, passed=False, started=999, end=1343)
        names = [name for name, _ in timings["steps"]]
        self.assertEqual(names[4:], ["Dependencies", "sqlx offline query data", "Building the e2e server",
                                     "Rust tests", "Coverage"])

    def test_a_check_that_stopped_before_its_first_step_still_records_its_plan(self):
        timings = progress.timings("plan\t1000\tlint\n", "", passed=False, started=999, end=1002)
        self.assertEqual((timings["parts"], timings["steps"]), ("lint", []))

    def test_a_plan_older_than_the_run_is_not_its_plan(self):
        self.assertEqual(progress.timings(SIDECAR, "", passed=True, started=1200, end=1300), {})


class History(unittest.TestCase):
    def test_reads_only_the_ledgers_recent_rows(self):
        folder = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, folder)
        ledger = folder / "check-runs.jsonl"
        old = json.dumps({"parts": "lint", "steps": [["Clippy", 999]]})
        recent = json.dumps({"parts": "lint", "steps": [["Clippy", 30]]})
        ledger.write_text((old + "\n") * 3000 + "not json\n" + (recent + "\n") * 10)
        rows = progress.recent_rows(ledger, limit=5)
        self.assertEqual([row["steps"] for row in rows], [[["Clippy", 30]]] * 5)
        self.assertEqual(progress.recent_rows(folder / "missing.jsonl"), [])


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
