import json
import os
import re
import shutil
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from statistics import median
from typing import NamedTuple, Optional

ROOT = Path(__file__).resolve().parent.parent
LOG = ROOT / "target" / "check.log"
STATE = ROOT / "target" / "progress"
CI_CACHE = STATE / "ci.json"
CI_LOCK = STATE / "ci.lock"
CHECK_RUN = STATE / "check-run.json"
CHECK_HISTORY = STATE / "check-history.json"
CI_MAX_AGE = 30
CI_STALE = 300
CELLS = 6
CHECK_PROCESS = re.compile(r"^(?:\S*/)?(?:(?:ba|z)?sh\s+)?(?:\S*/)?check\.sh(?:\s|$)")
TEST_LINE = re.compile(r"^\s+\S+\s+(\d+) \[(?:chromium|firefox|webkit)\] ", re.M)
ACTIVE = ("queued", "in_progress", "waiting", "pending", "requested")


class LogState(NamedTuple):
    step: Optional[str]
    tests_done: Optional[int]
    tests_total: Optional[int]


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


def bar(fraction):
    filled = max(0, min(CELLS, int(fraction * CELLS)))
    return "█" * filled + "░" * (CELLS - filled)


def check_label(state, elapsed, playwright_started, typical_total):
    if state.tests_total:
        done, total = state.tests_done or 0, state.tests_total
        label = f"chk {bar(done / total)} {done}/{total}"
        if done and playwright_started is not None:
            rate = (elapsed - playwright_started) / done
            label += f" ~{minutes(rate * (total - done))}m"
        return label
    name = (state.step or "starting").split()[0]
    if typical_total:
        left = max(0, typical_total - elapsed)
        return f"chk {bar(elapsed / typical_total)} {name} ~{minutes(left)}m"
    return f"chk {name} {minutes(elapsed)}m"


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


def check_kind(args):
    if "--changed" in args:
        return "changed"
    part = re.search(r"--part[ =](\w+)", args)
    if part:
        return part.group(1)
    return "part" if "--part" in args else "full"


def process_cwd(pid):
    output = subprocess.run(["lsof", "-a", "-p", pid, "-d", "cwd", "-Fn"], capture_output=True, text=True, timeout=2).stdout
    return next((line[1:] for line in output.splitlines() if line.startswith("n")), None)


def running_check():
    output = subprocess.run(["ps", "-Ao", "pid=,etime=,args="], capture_output=True, text=True, timeout=2, check=True).stdout
    for line in output.splitlines():
        pid, etime, args = (line.strip().split(None, 2) + ["", ""])[:3]
        if CHECK_PROCESS.search(args) and process_cwd(pid) == str(ROOT):
            return {"pid": pid, "elapsed": etime_seconds(etime), "kind": check_kind(args)}
    return None


def typical_check(history, kind):
    runs = history.get(kind)
    return median(runs) if isinstance(runs, list) and runs else None


def log_is_current(log_mtime, now, elapsed):
    return log_mtime >= now - elapsed - 5


def current_log_state(elapsed):
    if not LOG.exists() or not log_is_current(LOG.stat().st_mtime, time.time(), elapsed):
        return LogState(None, None, None)
    return parse_log(LOG.read_text(errors="replace"))


def run_total(run, log_mtime):
    if "started_at" in run and log_mtime and log_mtime > run["started_at"]:
        return max(run["elapsed"], int(log_mtime - run["started_at"]))
    return run["elapsed"]


def check_part():
    process = running_check()
    run = read_json(CHECK_RUN, {})
    history = read_json(CHECK_HISTORY, {})
    if not process:
        if run.get("pid"):
            log_mtime = LOG.stat().st_mtime if LOG.exists() else None
            history[run["kind"]] = (history.get(run["kind"], []) + [run_total(run, log_mtime)])[-5:]
            write_json(CHECK_HISTORY, history)
            write_json(CHECK_RUN, {})
        return None
    if run.get("pid") != process["pid"]:
        run = {"pid": process["pid"], "kind": process["kind"], "started_at": time.time() - process["elapsed"]}
    run["elapsed"] = process["elapsed"]
    state = current_log_state(process["elapsed"])
    if state.tests_total and "playwright_started" not in run:
        run["playwright_started"] = process["elapsed"]
    write_json(CHECK_RUN, run)
    return check_label(state, process["elapsed"], run.get("playwright_started"), typical_check(history, process["kind"]))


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
