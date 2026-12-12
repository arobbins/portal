import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

RUST_MODEL = """pub const DOOR: Machine<DoorState, DoorEvent> = Machine {
    name: "Door",
    summary: "A door.",
};
"""

BROWSER_MODEL = """const lamp: Machine<LampState, LampEvent> = {
  name: "Lamp",
  summary: "A lamp.",
};
"""

DOOR_RESULTS = {
    "name": "Door",
    "summary": "A door.",
    "states": [{"id": "closed", "label": "Closed", "terminal": False}],
    "events": [{"id": "knock", "label": "Knock"}],
    "cells": [{"from": "closed", "event": "knock", "expected": "closed", "actual": "closed", "refused": True,
               "unreachable": None, "passed": True, "broken": []}],
    "rules": [],
    "writers": [],
    "stored_in": [],
}


class StateMachineReport(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "scripts").mkdir()
        shutil.copy(ROOT / "scripts" / "state_machine_report.py", self.root / "scripts")
        (self.root / "src" / "state_machines").mkdir(parents=True)
        (self.root / "src" / "state_machines" / "door.rs").write_text(RUST_MODEL)
        (self.root / "e2e" / "tests").mkdir(parents=True)
        (self.root / "e2e" / "tests" / "state-machines.spec.ts").write_text(BROWSER_MODEL)
        results = self.root / "target" / "state-machines"
        results.mkdir(parents=True)
        (results / "door.json").write_text(json.dumps(DOOR_RESULTS))

    def catalog(self, *names):
        rows = "".join(f"| {name} | `{name}State` | anything |\n" for name in names)
        (self.root / ".claude").mkdir(exist_ok=True)
        (self.root / ".claude" / "state-machines.md").write_text(
            "# State machines\n\n| State | Type | Transitions |\n|---|---|---|\n" + rows)

    def report(self, *args):
        return subprocess.run([sys.executable, str(self.root / "scripts" / "state_machine_report.py"), *args],
                              cwd=self.root, capture_output=True, text=True)

    def page(self):
        return (self.root / "target" / "state-machines" / "index.html").read_text()

    def test_a_row_with_no_model_fails_naming_the_row_and_how_to_model_it(self):
        self.catalog("Door", "Lamp", "Fridge")
        result = self.report()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("(2/3 modeled", result.stdout)
        unmodeled = [line for line in result.stdout.splitlines() if "Fridge" in line]
        self.assertEqual(len(unmodeled), 1, result.stdout)
        self.assertIn("src/state_machines/", unmodeled[0])
        self.assertIn("e2e/tests/state-machines.spec.ts", unmodeled[0])
        self.assertNotIn("Lamp", "".join(line for line in result.stdout.splitlines() if "Fridge" not in line))

    def test_a_declared_model_not_run_in_this_check_passes(self):
        self.catalog("Door", "Lamp")
        result = self.report()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("(2/2 modeled, 1 not run in this check, 0 failing)", result.stdout)
        self.assertIn("Not run in this check", self.page())

    def test_a_complete_run_fails_when_a_browser_model_wrote_no_results(self):
        self.catalog("Door", "Lamp")
        result = self.report("--complete")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        missing = [line for line in result.stdout.splitlines() if "Lamp" in line]
        self.assertEqual(len(missing), 1, result.stdout)
        self.assertIn("e2e/tests/state-machines.spec.ts", missing[0])
        self.assertNotIn("Door", "".join(line for line in result.stdout.splitlines() if "Lamp" not in line))

    def test_a_complete_run_fails_when_a_rust_model_wrote_no_results(self):
        (self.root / "e2e" / "tests" / "state-machines.spec.ts").unlink()
        (self.root / "target" / "state-machines" / "door.json").unlink()
        self.catalog("Door")
        result = self.report("--complete")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        missing = [line for line in result.stdout.splitlines() if "Door" in line]
        self.assertEqual(len(missing), 1, result.stdout)
        self.assertIn("src/state_machines/door.rs", missing[0])

    def test_a_complete_run_passes_when_every_model_wrote_results(self):
        (self.root / "e2e" / "tests" / "state-machines.spec.ts").unlink()
        self.catalog("Door")
        result = self.report("--complete")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_a_model_that_was_run_counts_as_tested(self):
        (self.root / "e2e" / "tests" / "state-machines.spec.ts").unlink()
        self.catalog("Door")
        result = self.report()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("(1/1 modeled, 0 failing)", result.stdout)
        self.assertIn("All transitions pass", self.page())


if __name__ == "__main__":
    unittest.main()
