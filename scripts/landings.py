#!/usr/bin/env python3
import fcntl
import json
import statistics
import subprocess
import sys
import time
from contextlib import contextmanager
from pathlib import Path

import progress

LOW = 40
WINDOW = 10
TRIP = 2
BANDS = ((70, "70+"), (40, "40-69"), (1, "1-39"))
DECIDED = ("success", "failure")


def common_dir(start):
    found = subprocess.run(["git", "-C", str(start), "rev-parse", "--path-format=absolute", "--git-common-dir"],
                           capture_output=True, text=True).stdout.strip()
    return Path(found) if found else None


def ledger(common):
    return Path(common) / "landings.jsonl"


def check_runs(common):
    return Path(common) / "check-runs.jsonl"


@contextmanager
def locked(common):
    with open(Path(common) / "landings.lock", "a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def read(path):
    if not path.exists():
        return []
    found = []
    for line in path.read_text().splitlines():
        try:
            found.append(json.loads(line))
        except ValueError:
            continue
    return found


def append(path, row):
    with locked(path.parent), open(path, "a") as file:
        file.write(json.dumps(row) + "\n")


def update(common, sha, **fields):
    path = ledger(common)
    with locked(common):
        rows = read(path)
        for row in rows:
            if row.get("sha") == sha:
                row.update(fields)
        temporary = path.with_suffix(".tmp")
        temporary.write_text("".join(json.dumps(row) + "\n" for row in rows))
        temporary.replace(path)


def find(common, sha):
    return next((row for row in read(ledger(common)) if row.get("sha") == sha), None)


def red_low_landings(rows):
    low = [row for row in rows if row.get("score", 100) < LOW and not row.get("revert")]
    decided = [row for row in low if row.get("ci") in DECIDED][-WINDOW:]
    red = [row["sha"][:7] for row in decided if row["ci"] == "failure"]
    return red if len(red) >= TRIP else []


def started(root):
    marker = Path(root) / ".git"
    try:
        info = marker.stat()
    except OSError:
        return None
    return getattr(info, "st_birthtime", info.st_ctime)


def check_minutes(common, worktree, since):
    runs = [run for run in read(check_runs(common))
            if run.get("worktree") == worktree and since is not None and run.get("at", 0) >= since]
    return round(sum(run.get("seconds", 0) for run in runs) / 60, 1)


def band(score):
    return next(name for low, name in BANDS if score >= low)


def median(values):
    values = [value for value in values if value is not None]
    return f"{statistics.median(values):g}" if values else "-"


def summary(rows, now, days=7):
    recent = [row for row in rows if row.get("at", 0) >= now - days * 86400]
    lines = [f"Landings in the last {days} days: {len(recent)}"]
    for _, name in reversed(BANDS):
        group = [row for row in recent if band(row.get("score", 100)) == name]
        if group:
            lines.append(f"- {name}: {len(group)}; median minutes from worktree to landed "
                         f"{median([row.get('minutes') for row in group])}, in checks "
                         f"{median([row.get('check_minutes') for row in group])}")
    waited = sum(row.get("lock_wait_s", 0) + row.get("recheck_s", 0) for row in recent)
    lines.append(f"- Waiting for other sessions' landings and rechecks: {round(waited / 60, 1)} min in total")
    red = [row for row in recent if row.get("ci") == "failure"]
    lines.append(f"- CI after landing: {sum(row.get('ci') == 'success' for row in recent)} green, {len(red)} red "
                 f"({sum(bool(row.get('reverted_by')) for row in red)} reverted), "
                 f"{sum(row.get('ci') not in DECIDED for row in recent)} not known")
    tripped = red_low_landings(rows)
    lines.append(f"- Lint-only landing for scores under {LOW}: " + (
        f"paused, {len(tripped)} of the last {WINDOW} such landings turned CI red ({', '.join(tripped)})"
        if tripped else "on"))
    return "\n".join(lines)


def record_check_run(start, seconds, status, args):
    common = common_dir(start)
    root = subprocess.run(["git", "-C", str(start), "rev-parse", "--show-toplevel"], capture_output=True,
                          text=True).stdout.strip()
    if common is None or not root:
        return
    append(check_runs(common), {"worktree": Path(root).name, "at": time.time() - seconds, "seconds": seconds,
                                "passed": status == 0, "args": args,
                                **progress.run_timings(root, status == 0, seconds)})


def main(argv):
    if len(argv) >= 3 and argv[0] == "check-run" and argv[1].isdigit() and argv[2].isdigit():
        record_check_run(Path.cwd(), int(argv[1]), int(argv[2]), argv[3:])
        return 0
    if argv[:1] == ["summary"] and (len(argv) == 1 or argv[1].isdigit()):
        common = common_dir(Path.cwd())
        print(summary(read(ledger(common)), time.time(), int(argv[1]) if len(argv) > 1 else 7))
        return 0
    print("usage: scripts/landings.py summary [days] | check-run <seconds> <status> [args...]", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
