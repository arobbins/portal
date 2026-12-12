import os
import re
import shutil
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

CARGO = """#!/bin/sh
echo "cargo $* (nice $(ps -o nice= -p $$ | tr -d ' '))" >>"$CALLS"
if [ "$1" = llvm-cov ]; then
  [ -z "$RUST_FAILS" ] || { echo 'test sessions::expire ... FAILED'; exit 101; }
  if [ -n "$WAIT_FOR_PLAYWRIGHT" ]; then
    tries=0
    while [ ! -f "$PLAYWRIGHT_STARTED" ] && [ $tries -lt 600 ]; do sleep 0.1; tries=$((tries + 1)); done
    [ -f "$PLAYWRIGHT_STARTED" ] || { echo 'Playwright never started alongside the Rust tests'; exit 1; }
  fi
fi
exit 0
"""
NPX = """#!/bin/sh
echo "npx $*" >>"$CALLS"
[ ! -e ../target/state-machines/browser/stale.json ] || echo "npx found stale browser results" >>"$CALLS"
touch "$PLAYWRIGHT_STARTED"
[ -z "$E2E_FAILS" ] || { echo '  1) [chromium] › tests/a.spec.ts:3:1 › one'; exit 1; }
echo 'Running 3 tests using 1 worker'
"""
LOGGED = '#!/bin/sh\necho "$(basename "$0") $*" >>"$CALLS"\n'
REPORT = ('import os, sys\n'
          'open(os.environ["CALLS"], "a").write(" ".join(["state machine report", *sys.argv[1:]]) + "\\n")\n')


def project(test):
    root = Path(tempfile.mkdtemp())
    test.addCleanup(shutil.rmtree, root)
    for folder in ("scripts", "src", "e2e", "bin"):
        (root / folder).mkdir()
    shutil.copy(ROOT / "check.sh", root / "check.sh")
    (root / "src" / "main.rs").write_text("fn main() {}\n")
    scripts = {"pinned-node.sh": "#!/bin/sh\n", "sqlx-prepare.sh": LOGGED}
    for name in ("check_conventions.py", "script_tests.py", "coverage.py"):
        (root / "scripts" / name).write_text("")
    (root / "scripts" / "state_machine_report.py").write_text(REPORT)
    tools = {"cargo": CARGO, "npx": NPX, "topcoat": LOGGED}
    for folder, files in (("scripts", scripts), ("bin", tools)):
        for name, text in files.items():
            (root / folder / name).write_text(text)
            (root / folder / name).chmod(0o755)
    return root


def environment(root, **env):
    return {**os.environ, **env, "PATH": f"{root / 'bin'}:{os.environ['PATH']}", "DATABASE_URL": "stub",
            "CALLS": str(root / "calls"), "PLAYWRIGHT_STARTED": str(root / "playwright-started")}


def run(root, *args, **env):
    return subprocess.run(["bash", "check.sh", *args], cwd=root, capture_output=True, text=True,
                          env=environment(root, **env), timeout=120)


def progress(root):
    return [line.split("\t") for line in (root / "target" / "check-progress.tsv").read_text().splitlines()]


def calls(root):
    return (root / "calls").read_text().splitlines()


class FullCheck(unittest.TestCase):
    def test_rust_tests_and_playwright_run_side_by_side_then_the_report(self):
        root = project(self)

        result = run(root, WAIT_FOR_PLAYWRIGHT="1")

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        rows = progress(root)
        self.assertEqual(rows[0][2].split()[-1], "side-by-side")
        self.assertEqual(rows[-1][::2], ["step", "State machine report"])
        sides = {(row[0], row[2], row[3]) for row in rows if len(row) == 4}
        self.assertTrue({("step", "Rust tests", "rust"), ("step", "Behavior tests", "e2e")} <= sides)
        self.assertEqual({row[2] for row in rows if row[0] == "done"}, {"rust", "e2e"})
        self.assertEqual([line for line in calls(root) if line.startswith("state")],
                         ["state machine report --complete"])
        self.assertIn("cargo llvm-cov --json --summary-only --output-path target/coverage.json (nice 10)",
                      calls(root))
        self.assertRegex(result.stdout, r"Step times: .*side by side \d+s \(Rust: .*Rust tests \d+s.* \| "
                                        r"Playwright: .*Behavior tests \d+s\)")
        self.assertIn("==> Rust tests (with coverage)", result.stdout)

    def test_a_failure_on_each_side_names_both_steps_and_still_writes_the_report(self):
        root = project(self)

        result = run(root, RUST_FAILS="1", E2E_FAILS="1")

        self.assertEqual(result.returncode, 1)
        self.assertIn("Failed step: Rust tests (with coverage)", result.stdout)
        self.assertIn("Failed step: Behavior tests (Playwright)", result.stdout)
        self.assertIn("test sessions::expire ... FAILED", result.stdout)
        self.assertEqual([row for row in progress(root) if row[0] == "done"], [])
        self.assertEqual(calls(root)[-1], "state machine report")

    def test_one_side_failing_still_lets_the_other_finish(self):
        for failing, passing, failed_step in (("RUST_FAILS", "e2e", "Rust tests (with coverage)"),
                                              ("E2E_FAILS", "rust", "Behavior tests (Playwright)")):
            with self.subTest(failing=failing):
                root = project(self)

                result = run(root, **{failing: "1"})

                self.assertEqual(result.returncode, 1)
                self.assertEqual(re.findall(r"^Failed step: (.+)$", result.stdout, re.M), [failed_step])
                self.assertEqual([row[2] for row in progress(root) if row[0] == "done"], [passing])

    def test_stopping_the_check_stops_both_sides(self):
        root = project(self)
        marker = f"sleep 59.{os.getpid()}"
        (root / "bin" / "npx").write_text(f'#!/bin/sh\ntouch "$PLAYWRIGHT_STARTED"\nexec {marker}1\n')
        (root / "bin" / "cargo").write_text(f'#!/bin/sh\n[ "$1" = llvm-cov ] && exec {marker}2\nexit 0\n')
        check = subprocess.Popen(["bash", "check.sh"], cwd=root, env=environment(root), stdout=subprocess.DEVNULL)

        def sides():
            return subprocess.run(["pgrep", "-f", marker], capture_output=True, text=True).stdout.split()

        deadline = time.time() + 60
        while len(sides()) < 2 and time.time() < deadline:
            time.sleep(0.1)
        self.assertEqual(len(sides()), 2)
        check.terminate()
        self.assertEqual(check.wait(timeout=60), 143)
        while sides() and time.time() < deadline + 60:
            time.sleep(0.1)
        self.assertEqual(sides(), [])


class StateMachineResults(unittest.TestCase):
    def test_each_side_clears_its_old_results_before_it_runs(self):
        root = project(self)
        results = root / "target" / "state-machines"
        (results / "browser").mkdir(parents=True)
        (results / "stale.json").write_text("{}")
        (results / "browser" / "stale.json").write_text("{}")

        result = run(root)

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("npx found stale browser results", calls(root))
        self.assertEqual(list(results.rglob("*.json")), [])


class OtherFlags(unittest.TestCase):
    def test_a_part_run_keeps_the_rust_tests_before_playwright(self):
        root = project(self)

        result = run(root, "--part", "rust,e2e")

        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        order = [line.split()[0] + (" " + line.split()[1] if line.startswith("cargo") else "")
                 for line in calls(root) if line.startswith(("cargo llvm-cov", "npx", "state"))]
        self.assertEqual(order, ["cargo llvm-cov", "state", "npx", "state"])
        self.assertIn("cargo llvm-cov --json --summary-only --output-path target/coverage.json (nice 0)",
                      calls(root))
        self.assertTrue(all(len(row) == 3 for row in progress(root)))

    def test_only_a_full_run_with_every_test_asks_for_every_model(self):
        for args in (("--part", "rust,e2e"), ("--", "tests/a.spec.ts"), ("--", "")):
            with self.subTest(args=args):
                root = project(self)

                result = run(root, *args)

                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                reports = [line for line in calls(root) if line.startswith("state")]
                self.assertTrue(reports)
                self.assertEqual(set(reports), {"state machine report"})


if __name__ == "__main__":
    unittest.main()
