#!/usr/bin/env python3
import fcntl
import json
import os
import subprocess
import sys
import time
from contextlib import contextmanager
from pathlib import Path

READY = "ready"
CLAIMED = "claimed"
NEEDS_YOU = "needs you"
DONE = "done"
DROPPED = "dropped"
SETTLED = (DONE, DROPPED)
SPEC_BUILDS = 2
USAGE = ("usage: scripts/work_queue.py add < item.json | claim | worktree <id> <path> | park <id> < question.json"
         " | answer <id> <answer> | done <id> <sha> | drop <id> <reason> | release <id> | questions | list"
         " | summary | wait [hours]")


class QueueError(Exception):
    pass


def common_dir(start):
    found = subprocess.run(["git", "-C", str(start), "rev-parse", "--path-format=absolute", "--git-common-dir"],
                           capture_output=True, text=True).stdout.strip()
    return Path(found) if found else None


def path(common):
    return Path(common) / "queue.jsonl"


def read(common):
    file = path(common)
    if not file.exists():
        return []
    return [json.loads(line) for line in file.read_text().splitlines() if line.strip()]


@contextmanager
def changing(common):
    with open(Path(common) / "queue.lock", "a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        rows = read(common)
        yield rows
        temporary = path(common).with_suffix(".tmp")
        temporary.write_text("".join(json.dumps(row) + "\n" for row in rows))
        temporary.replace(path(common))


def named(rows, number):
    found = next((row for row in rows if row["id"] == number), None)
    if found is None:
        raise QueueError(f"no item #{number}")
    return found


def expect(row, status):
    if row["status"] != status:
        raise QueueError(f"#{row['id']} is {row['status']}, not {status}")


def validated(fields, rows):
    title = str(fields.get("title", "")).strip()
    brief = str(fields.get("brief", "")).strip()
    score = fields.get("score")
    if not title:
        raise QueueError("an item needs a title")
    if not brief:
        raise QueueError("an item needs a brief: what to build and every decision already made")
    if not isinstance(score, int) or not 1 <= score <= 100:
        raise QueueError("an item needs a score from 1 to 100 (the task skill's table)")
    after = [int(number) for number in fields.get("after", [])]
    known = {row["id"] for row in rows}
    for number in after:
        if number not in known:
            raise QueueError(f"after: no item #{number}")
    return {"title": title, "score": score, "brief": brief, "answers": list(fields.get("answers", [])),
            "spec": fields.get("spec"), "after": after}


def add(common, fields, now):
    with changing(common) as rows:
        number = max((row["id"] for row in rows), default=0) + 1
        rows.append({"id": number, **validated(fields, rows), "status": READY, "added": now})
    return number


def blocked(row, rows):
    settled = {other["id"] for other in rows if other["status"] in SETTLED}
    return any(number not in settled for number in row.get("after", []))


def claimable(rows, alive):
    for row in rows:
        if row["status"] == CLAIMED and not alive(row.get("worker")):
            row["status"] = READY
    building = sum(row["status"] == CLAIMED and bool(row.get("spec")) for row in rows)
    return [row for row in rows if row["status"] == READY and not blocked(row, rows)
            and not (row.get("spec") and building >= SPEC_BUILDS)]


def claim(common, worker, now, alive):
    with changing(common) as rows:
        ready = claimable(rows, alive)
        if not ready:
            return None
        row = ready[0]
        row.update(status=CLAIMED, worker=worker, claimed=now)
        return dict(row)


def wait(common, hours, poll, sleep, alive):
    for _ in range(int(hours * 3600 // poll)):
        sleep(poll)
        if claimable(read(common), alive):
            return True
    return False


def set_worktree(common, number, worktree):
    with changing(common) as rows:
        named(rows, number)["worktree"] = worktree


def park(common, number, question, now):
    if not str(question.get("question", "")).strip() or len(question.get("options", [])) < 2:
        raise QueueError("a parked question needs the question and at least two options")
    with changing(common) as rows:
        row = named(rows, number)
        expect(row, CLAIMED)
        row.update(status=NEEDS_YOU, question=question, parked=now)


def answer(common, number, text, now):
    with changing(common) as rows:
        row = named(rows, number)
        expect(row, NEEDS_YOU)
        asked = row.pop("question")
        row["answers"].append({"question": asked["question"], "answer": text})
        row.update(status=READY, answered=now)


def done(common, number, sha, now):
    with changing(common) as rows:
        row = named(rows, number)
        expect(row, CLAIMED)
        row.update(status=DONE, sha=sha, finished=now)


def drop(common, number, reason, now):
    with changing(common) as rows:
        row = named(rows, number)
        if row["status"] in SETTLED:
            raise QueueError(f"#{number} is already {row['status']}")
        if row["status"] == CLAIMED:
            raise QueueError(f"#{number} is being built; drop it once it is parked, or release it first if its "
                             "worker is gone")
        row.update(status=DROPPED, reason=reason, finished=now)


def release(common, number):
    with changing(common) as rows:
        row = named(rows, number)
        expect(row, CLAIMED)
        row["status"] = READY


def counts(rows):
    def count(status):
        return sum(row["status"] == status for row in rows)
    return f"{count(READY)} ready, {count(CLAIMED)} being built, {count(NEEDS_YOU)} need{'s' if count(NEEDS_YOU) == 1 else ''} you"


def summary(common):
    rows = read(common)
    return counts(rows) if any(row["status"] not in SETTLED for row in rows) else ""


def listing(rows):
    lines = []
    for row in rows:
        if row["status"] in SETTLED:
            continue
        after = f", after {', '.join(f'#{number}' for number in row['after'])}" if row.get("after") else ""
        lines.append(f"#{row['id']} {row['status']}: {row['title']} (score {row['score']}{after})")
    return "\n".join(lines) or "Nothing open."


def process(pid):
    found = subprocess.run(["ps", "-o", "ppid=,lstart=,comm=", "-p", str(pid)], capture_output=True,
                           text=True).stdout.split(None, 6)
    if len(found) < 7 or not found[0].isdigit():
        return None
    return int(found[0]), " ".join(found[1:6]), found[6].strip()


def claude_ancestor(pid, process_of=process):
    seen = set()
    while pid and pid > 1 and pid not in seen:
        seen.add(pid)
        found = process_of(pid)
        if found is None:
            return None
        parent, started, command = found
        if Path(command).name == "claude":
            return f"{pid}@{started}"
        pid = parent
    return None


def is_alive(worker, process_of=process):
    pid, _, started = str(worker or "").partition("@")
    found = process_of(int(pid)) if pid.isdigit() else None
    return found is not None and Path(found[2]).name == "claude" and found[1] == started


def run(argv, common, stdin, worker, alive, now):
    command, rest = argv[0], argv[1:]
    if command == "add" and not rest:
        number = add(common, json.load(stdin), now)
        row = named(read(common), number)
        after = ", ".join(f"#{n}" for n in row["after"]) or "none"
        return f"Queued #{number}: {row['title']} (score {row['score']}, after {after})"
    if command == "claim" and not rest:
        if worker is None:
            raise QueueError("claim runs from a Claude session (the next skill); no claude process found above it")
        row = claim(common, worker, now, alive)
        if row is None:
            raise Idle(f"Nothing ready: {counts(read(common))}")
        return json.dumps(row, indent=2)
    if command == "worktree" and len(rest) == 2:
        set_worktree(common, int(rest[0]), rest[1])
        return f"#{rest[0]} works in {rest[1]}"
    if command == "park" and len(rest) == 1:
        park(common, int(rest[0]), json.load(stdin), now)
        return f"#{rest[0]} parked: it needs you"
    if command == "answer" and len(rest) == 2:
        answer(common, int(rest[0]), rest[1], now)
        return f"#{rest[0]} answered: ready again"
    if command == "done" and len(rest) == 2:
        done(common, int(rest[0]), rest[1], now)
        return f"#{rest[0]} done at {rest[1]}"
    if command == "drop" and len(rest) == 2:
        drop(common, int(rest[0]), rest[1], now)
        return f"#{rest[0]} dropped"
    if command == "release" and len(rest) == 1:
        release(common, int(rest[0]))
        return f"#{rest[0]} is ready again"
    if command == "questions" and not rest:
        return json.dumps([row for row in read(common) if row["status"] == NEEDS_YOU], indent=2)
    if command == "list" and not rest:
        return listing(read(common))
    if command == "summary" and not rest:
        return summary(common)
    if command == "wait" and len(rest) <= 1:
        hours = float(rest[0]) if rest else 12
        if not wait(common, hours, 30, time.sleep, alive):
            raise Idle(f"Still nothing ready after {hours:g} hours; this worker stops. {counts(read(common))}")
        return "Something is ready: claim it."
    raise Usage(USAGE)


class Idle(Exception):
    pass


class Usage(Exception):
    pass


def main(argv, common=None, stdin=sys.stdin, worker=None, alive=is_alive):
    if not argv:
        print(USAGE)
        return 2
    common = common or common_dir(Path.cwd())
    if argv == ["claim"] and worker is None:
        worker = claude_ancestor(os.getpid())
    try:
        text = run(argv, common, stdin, worker, alive, time.time())
    except Idle as idle:
        print(idle)
        return 1
    except (QueueError, Usage, ValueError) as refusal:
        print(f"queue: {refusal}")
        return 2
    if text:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
