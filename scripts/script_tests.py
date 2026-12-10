#!/usr/bin/env python3
import json
import os
import re
import subprocess
import sys
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
TIMES = HERE.parent / "target" / "script-test-times.json"
RAN = re.compile(r"^Ran (\d+) tests?", re.M)

sys.path.insert(0, str(HERE))

import worktree_fixture


def test_ids(folder):
    if str(folder) not in sys.path:
        sys.path.insert(0, str(folder))
    loader = unittest.TestLoader()
    found = []
    for path in sorted(folder.glob("*_test.py")):
        module = __import__(path.stem)
        for name, value in sorted(vars(module).items()):
            if (
                isinstance(value, type)
                and issubclass(value, unittest.TestCase)
                and value.__module__ == module.__name__
            ):
                found.extend(f"{path.stem}.{name}.{test}" for test in loader.getTestCaseNames(value))
    return found


def run(name, folder, environment):
    started = time.monotonic()
    result = subprocess.run(
        [sys.executable, "-m", "unittest", "-q", name], cwd=folder, env=environment, capture_output=True, text=True
    )
    ran = RAN.search(result.stderr)
    return name, result.returncode, int(ran.group(1)) if ran else 0, time.monotonic() - started, result.stderr + result.stdout


def previous_times(times_path):
    try:
        return json.loads(times_path.read_text())
    except (OSError, ValueError):
        return {}


def main(folder=HERE, times_path=TIMES):
    started = time.monotonic()
    tests = test_ids(folder)
    times = previous_times(times_path)
    tests.sort(key=lambda name: -times.get(name, float("inf")))
    template, template_root = worktree_fixture.build_template()
    environment = dict(os.environ, **{worktree_fixture.TEMPLATE_VARIABLE: str(template_root)})
    with template, ThreadPoolExecutor(max_workers=max(1, min(len(tests), os.cpu_count() or 4))) as pool:
        results = list(pool.map(lambda name: run(name, folder, environment), tests))
    failed = [result for result in results if result[1] != 0]
    for name, _, _, _, output in failed:
        print(f"==== {name}\n{output}")
    times_path.parent.mkdir(parents=True, exist_ok=True)
    times_path.write_text(json.dumps({name: round(seconds, 2) for name, _, _, seconds, _ in results}, indent=1))
    ran = sum(result[2] for result in results)
    elapsed = time.monotonic() - started
    if failed:
        print(f"Script tests failed: {', '.join(result[0] for result in failed)} ({ran} tests ran in {elapsed:.1f}s)")
        return 1
    print(f"Script tests passed: {ran} tests, each in its own process, in {elapsed:.1f}s")
    return 0


if __name__ == "__main__":
    sys.exit(main())
