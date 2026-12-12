import json
import os
import re
import shutil
import subprocess
import sys
import time
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
from statistics import median
from typing import NamedTuple, Optional

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "target" / "check.log"
RUN = ROOT / "target" / "check-progress.tsv"
STATE = ROOT / "target" / "progress"
CI_CACHE = STATE / "ci.json"
CI_LOCK = STATE / "ci.lock"
CI_MAX_AGE = 30
CI_STALE = 300
CELLS = 6
CHECK_CELLS = 10
RECENT_RUNS = 10
HISTORY_ROWS = 200
OBSERVED_AFTER = 0.1
PLAYWRIGHT_STEPS = ("Behavior tests", "Rerun")
PART_STEPS = {
    "lint": ("Formatting", "Project conventions", "Clippy"),
    "scripts": ("Script tests",),
    "deps": ("Dependencies",),
    "rust": ("sqlx offline query data", "Rust tests", "State machine report"),
    "coverage": ("Coverage",),
    "e2e": ("Building the e2e server", "Behavior tests", "State machine report"),
    "mutants": ("Mutation testing",),
}
SIDE_BY_SIDE = "side-by-side"
LANE_STEPS = {
    "rust": ("sqlx offline query data", "Rust tests", "Coverage"),
    "e2e": ("Building the e2e server", "Behavior tests"),
}
IN_LANES = ("rust", "coverage", "e2e", SIDE_BY_SIDE)
AFTER_LANES = ("State machine report",)
CHECK_PROCESS = re.compile(r"^(?:\S*/)?(?:(?:ba|z)?sh\s+)?(?:\S*/)?check(?:-summary)?\.sh(?:\s|$)")
TEST_LINE = re.compile(r"^\s+\S+\s+(\d+) \[(?:chromium|firefox|webkit)\] ", re.M)
ACTIVE = ("queued", "in_progress", "waiting", "pending", "requested")


class LogState(NamedTuple):
    step: Optional[str]
    tests_done: Optional[int]
    tests_total: Optional[int]


class Mark(NamedTuple):
    name: Optional[str]
    at: int
    lane: Optional[str] = None


class Run(NamedTuple):
    started: float
    parts: str
    steps: tuple


def parse_run(text):
    started, parts, steps = None, "", []
    for line in text.splitlines():
        fields = line.split("\t")
        if len(fields) not in (3, 4) or not fields[1].isdigit():
            continue
        kind, at, value = fields[0], int(fields[1]), fields[2]
        if kind == "plan":
            started, parts, steps = at, value, []
        elif kind == "step":
            steps.append(Mark(value, at, fields[3] if len(fields) == 4 else None))
        elif kind == "done":
            steps.append(Mark(None, at, value))
    return None if started is None else Run(started, parts, tuple(steps))


def planned_steps(parts):
    return [step for part in parts.split() for step in PART_STEPS.get(part, ())]


def layout(parts):
    if SIDE_BY_SIDE not in parts.split():
        return planned_steps(parts), {}, []
    before = planned_steps(" ".join(part for part in parts.split() if part not in IN_LANES))
    return before, {lane: list(steps) for lane, steps in LANE_STEPS.items()}, list(AFTER_LANES)


def durations(marks, end):
    timed = []
    for index, mark in enumerate(marks):
        later = [other.at for other in marks[index + 1:] if mark.lane is None or other.lane == mark.lane]
        finished = later[0] if later else (end if mark.lane is None else None)
        if mark.name and finished is not None:
            timed.append([mark.name, round(finished - mark.at)])
    return timed


def playwright_tests(log_text):
    found = re.search(r"^==> Behavior tests.*?^Running (\d+) tests?", log_text, re.M | re.S)
    return int(found.group(1)) if found else None


def timings(run_text, log_text, passed, started, end):
    run = parse_run(run_text)
    if run is None or run.started < started - 5:
        return {}
    steps = durations(run.steps, end if passed else None)
    if any(mark.name == "Rerun" for mark in run.steps):
        steps = [step for step in steps if step[0] != "Behavior tests"]
    return {"parts": run.parts, "steps": steps, "tests": playwright_tests(log_text)}


def run_timings(root, passed, seconds):
    def text(path):
        return path.read_text(errors="replace") if path.exists() else ""
    target = Path(root) / "target"
    return timings(text(target / RUN.name), text(target / LOG.name), passed, time.time() - seconds, time.time())


def parse_log(text):
    steps = re.findall(r"^==> (.+?)\s*$", text, re.M)
    step = steps[-1] if steps else None
    total = re.findall(r"^Running (\d+) tests?", text, re.M)
    if not step or "Playwright" not in step or not total:
        return LogState(step, None, None)
    latest = text[list(re.finditer(r"^Running \d+ tests?", text, re.M))[-1].start():]
    done = [int(number) for number in TEST_LINE.findall(latest)]
    return LogState(step, max(done, default=0), int(total[-1]))


def etime_seconds(etime):
    days, _, clock = etime.strip().rpartition("-")
    parts = [int(part) for part in clock.split(":")]
    while len(parts) < 3:
        parts.insert(0, 0)
    hours, minutes, seconds = parts
    return int(days or 0) * 86400 + hours * 3600 + minutes * 60 + seconds


def minutes(seconds):
    return int(seconds / 60 + 0.5)


def bar(fraction, cells=CELLS):
    filled = max(0, min(cells, int(fraction * cells)))
    return "█" * filled + "░" * (cells - filled)


def step_seconds(history, name, parts):
    same = [seconds for row in history if row.get("parts") == parts
            for step, seconds in row.get("steps", []) if step == name]
    every = [seconds for row in history for step, seconds in row.get("steps", []) if step == name]
    found = (same or every)[-RECENT_RUNS:]
    return median(found) if found else None


def seconds_per_test(history):
    rates = [seconds / row["tests"] for row in history if row.get("tests")
             for step, seconds in row.get("steps", []) if step == "Behavior tests"][-RECENT_RUNS:]
    return median(rates) if rates else None


def playwright_left(in_step, done, total, usual):
    own = in_step / done if done else None
    if usual is None:
        return own * (total - done) if own and done >= total * OBSERVED_AFTER else None
    if own is None:
        return max(usual * total - in_step, 0)
    share = done / total
    return max(total * (usual * (1 - share) + own * share) - in_step, 0)


def step_left(name, in_step, state, history, parts):
    if name in PLAYWRIGHT_STEPS and state.tests_total:
        left = playwright_left(in_step, state.tests_done or 0, state.tests_total, seconds_per_test(history))
        if left is not None:
            return left
    expected = step_seconds(history, name, parts)
    return None if expected is None else max(expected - in_step, 0)


def sequence_left(names, marks, state, history, parts, now):
    later = Counter(names) - Counter(mark.name for mark in marks if mark.name)
    estimates = [step_seconds(history, name, parts) for name in later.elements()]
    if marks and marks[-1].name:
        estimates.append(step_left(marks[-1].name, now - marks[-1].at, state, history, parts))
    return None if None in estimates else sum(estimates)


def time_left(run, state, history, now):
    before, lanes, after = layout(run.parts)

    def left(names, marks):
        return sequence_left(names, marks, state, history, run.parts, now)

    last_lane = max((index for index, mark in enumerate(run.steps) if mark.lane), default=None)
    if last_lane is None:
        estimates = [left(before, run.steps)]
    elif run.steps[last_lane + 1:]:
        return left(after, run.steps[last_lane + 1:])
    else:
        estimates = []
    if lanes:
        each = [left(steps, [mark for mark in run.steps if mark.lane == lane]) for lane, steps in lanes.items()]
        estimates += [None if None in each else max(each), left(after, [])]
    return None if None in estimates else sum(estimates)


def running_steps(run):
    if not run.steps:
        return ["Starting"]
    if run.steps[-1].lane is None:
        return [run.steps[-1].name]
    current = {}
    for mark in run.steps:
        if mark.lane:
            current[mark.lane] = mark.name
    return [name for name in current.values() if name] or ["Finishing"]


def with_count(step, state):
    return f"{step} {state.tests_done or 0}/{state.tests_total}" if step in PLAYWRIGHT_STEPS and state.tests_total else step


def check_label(run, state, left, now):
    elapsed = now - run.started
    step = " + ".join(with_count(name, state) for name in running_steps(run))
    if left is None:
        return f"check {step} · {minutes(elapsed)}m so far"
    fraction = elapsed / (elapsed + left) if elapsed + left > 0 else 1
    when = "<1m left" if left < 60 else f"~{minutes(left)}m left"
    return f"check {bar(fraction, CHECK_CELLS)} {int(fraction * 100)}% · {step} · {when}"


def parse_time(stamp):
    return datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def typical_duration(runs, event):
    durations = [
        (parse_time(run["updatedAt"]) - parse_time(run["startedAt"])).total_seconds()
        for run in runs
        if run.get("status") == "completed" and run.get("conclusion") == "success" and run.get("event") == event
        and run.get("startedAt") and run.get("updatedAt")
    ]
    return median(durations) if durations else None


def ci_label(runs, now):
    running = [run for run in runs if run["status"] in ACTIVE and run.get("startedAt")]
    if not running:
        return None
    current = max(running, key=lambda run: run["startedAt"])
    elapsed = (now - parse_time(current["startedAt"])).total_seconds()
    prefix = "CI" if len(running) == 1 else f"CI×{len(running)}"
    typical = typical_duration(runs, current["event"]) if len(running) == 1 else None
    if not typical:
        return f"{prefix} {minutes(elapsed)}m"
    left = typical - elapsed
    timing = f"~{minutes(max(0, left))}m" if minutes(-left) == 0 or left >= 0 else f"+{minutes(-left)}m"
    return f"{prefix} {bar(elapsed / typical)} {timing}"


def read_json(path, default):
    try:
        return json.loads(path.read_text())
    except (OSError, ValueError):
        return default


def write_json(path, value):
    STATE.mkdir(parents=True, exist_ok=True)
    partial = path.with_suffix(".tmp")
    partial.write_text(json.dumps(value))
    os.replace(partial, path)


def process_cwd(pid):
    output = subprocess.run(["lsof", "-a", "-p", pid, "-d", "cwd", "-Fn"], capture_output=True, text=True, timeout=2).stdout
    return next((line[1:] for line in output.splitlines() if line.startswith("n")), None)


def running_check():
    output = subprocess.run(["ps", "-Ao", "pid=,etime=,args="], capture_output=True, text=True, timeout=2, check=True).stdout
    elapsed = []
    for line in output.splitlines():
        pid, etime, args = (line.strip().split(None, 2) + ["", ""])[:3]
        if CHECK_PROCESS.search(args) and process_cwd(pid) == str(ROOT):
            elapsed.append(etime_seconds(etime))
    return max(elapsed, default=None)


def log_is_current(log_mtime, now, elapsed):
    return log_mtime >= now - elapsed - 5


def current_log_state(elapsed):
    if not LOG.exists() or not log_is_current(LOG.stat().st_mtime, time.time(), elapsed):
        return LogState(None, None, None)
    return parse_log(LOG.read_text(errors="replace"))


def recent_rows(ledger, limit=HISTORY_ROWS):
    window = limit * 1024
    try:
        with open(ledger, "rb") as file:
            size = file.seek(0, os.SEEK_END)
            file.seek(max(0, size - window))
            lines = file.read().decode(errors="replace").splitlines()
    except OSError:
        return []
    rows = []
    for line in lines[1:] if size > window else lines:
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if isinstance(row, dict) and row.get("steps"):
            rows.append(row)
    return rows[-limit:]


def check_history():
    try:
        common = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--path-format=absolute", "--git-common-dir"],
                                capture_output=True, text=True, timeout=2).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return []
    return recent_rows(Path(common) / "check-runs.jsonl") if common else []


def check_part():
    elapsed = running_check()
    if elapsed is None:
        return None
    now = time.time()
    state = current_log_state(elapsed)
    run = parse_run(RUN.read_text(errors="replace")) if RUN.exists() else None
    if run is None or run.started < now - elapsed - 5:
        return f"check {(state.step or 'Starting').split(' (')[0]} · {minutes(elapsed)}m so far"
    return check_label(run, state, time_left(run, state, check_history(), now), now)


def refresh_ci():
    cache = read_json(CI_CACHE, {})
    cache["attempted_at"] = time.time()
    try:
        output = subprocess.run(
            ["gh", "run", "list", "--limit", "20", "--json", "status,conclusion,event,startedAt,updatedAt"],
            cwd=ROOT, capture_output=True, text=True, timeout=20,
        )
        if output.returncode == 0:
            cache.update(fetched_at=time.time(), runs=json.loads(output.stdout))
    finally:
        write_json(CI_CACHE, cache)
        CI_LOCK.unlink(missing_ok=True)


def cached_runs(cache, now):
    return cache.get("runs", []) if now - cache.get("fetched_at", 0) <= CI_STALE else []


def take_lock():
    STATE.mkdir(parents=True, exist_ok=True)
    try:
        if time.time() - CI_LOCK.stat().st_mtime > 60:
            CI_LOCK.unlink(missing_ok=True)
    except OSError:
        pass
    try:
        os.close(os.open(CI_LOCK, os.O_CREAT | os.O_EXCL))
        return True
    except FileExistsError:
        return False


def ci_part():
    cache = read_json(CI_CACHE, {})
    last_try = max(cache.get("fetched_at", 0), cache.get("attempted_at", 0))
    if time.time() - last_try > CI_MAX_AGE and shutil.which("gh") and take_lock():
        subprocess.Popen([sys.executable, __file__, "--refresh-ci"], cwd=ROOT, start_new_session=True,
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return ci_label(cached_runs(cache, time.time()), datetime.now(timezone.utc))


def label_from(parts):
    labels = []
    for part in parts:
        try:
            label = part()
        except Exception:
            label = None
        if label:
            labels.append(label)
    return " · ".join(labels) or None


def main():
    if "--refresh-ci" in sys.argv:
        refresh_ci()
        return
    label = label_from([check_part, ci_part])
    if label:
        print(label)


if __name__ == "__main__":
    main()
