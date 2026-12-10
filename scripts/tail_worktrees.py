#!/usr/bin/env python3
import json
import math
import os
import re
import shutil
import subprocess
import sys
import time
from collections import deque
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PROJECTS = Path.home() / ".claude" / "projects"
SCRIPTS = {"land.py": "land", "check.sh": "check", "check-summary.sh": "check", "claude": "session"}
INTERPRETER = re.compile(r"(python[\d.]*|bash|sh|zsh|node)", re.I)
MANY = 5
TASK_WIDTH = 20
ENDED = {"checking": "check finished", "landing": "landing finished", "waiting to land": "stopped waiting"}
TAIL_BYTES = 262144
TURN_ENDS = {"turn_duration", "stop_hook_summary"}
ASKING_TOOLS = {"AskUserQuestion", "ExitPlanMode"}
IDLE_TEXT = ("[Request interrupted", "<local-command-stdout>")
COLOURS = {"landing": "1;35", "waiting to land": "34", "checking": "36", "working": "32",
           "needs input": "1;33", "open": None, "no session": "2", "missing": "31"}
STATUS_WIDTH = max(map(len, COLOURS))
COLUMNS = (("To land", 7), ("Uncommitted", 11), ("Last change", 11), ("Time spent", 10))
BOLD, QUIET = "1", "2"
RECENT = 200
ENTER, LEAVE = "\x1b[?1049h\x1b[?25l", "\x1b[?25h\x1b[?1049l"


def git(cwd, *args):
    try:
        result = subprocess.run(["git", "--no-optional-locks", *args], cwd=cwd, capture_output=True, text=True)
    except OSError:
        return None
    return result.stdout if result.returncode == 0 else None


def out(cwd, *args):
    text = git(cwd, *args)
    return None if text is None else text.strip()


def main_checkout(path):
    return Path(out(path, "rev-parse", "--path-format=absolute", "--git-common-dir")).parent


def worktree_paths(main):
    listing = git(main, "worktree", "list", "--porcelain")
    if listing is None:
        return None
    return [Path(line.removeprefix("worktree ")) for line in listing.splitlines() if line.startswith("worktree ")][1:]


def dirty_files(path):
    listing = git(path, "status", "--porcelain", "--untracked-files=all")
    return None if listing is None else {line[3:].split(" -> ")[-1] for line in listing.splitlines()}


def commits(path):
    listing = out(path, "log", "--format=%h %s", "origin/main..HEAD")
    return None if listing is None else [tuple(line.partition(" ")[::2]) for line in listing.splitlines()]


def script(command):
    words = command.split()
    while words and INTERPRETER.fullmatch(Path(words[0]).name):
        words = [word for word in words[1:] if not word.startswith("-")]
    return SCRIPTS.get(Path(words[0]).name) if words else None


def lsof_cwds(pids):
    return subprocess.run(["lsof", "-a", "-d", "cwd", "-Fn", "-p", ",".join(pids)], capture_output=True, text=True).stdout


def match_processes(listing, cwds_of, paths):
    kinds = {}
    for line in listing.splitlines():
        pid, _, command = line.strip().partition(" ")
        kind = script(command)
        if kind:
            kinds[pid] = kind
    if not kinds:
        return {}
    busy, pid = {}, None
    for line in cwds_of(list(kinds)).splitlines():
        if line.startswith("p"):
            pid = line[1:]
        elif line.startswith("n") and pid in kinds:
            cwd = Path(line[1:])
            for path in paths:
                if cwd == path or path in cwd.parents:
                    busy.setdefault(path, set()).add(kinds[pid])
    return busy


def running(paths):
    listing = subprocess.run(["ps", "-axo", "pid=,command="], capture_output=True, text=True).stdout
    return match_processes(listing, lsof_cwds, paths)


def activity(kinds, name, holder):
    if "land" in kinds:
        return "landing" if name == holder else "waiting to land"
    return "checking" if "check" in kinds else None


def session_logs(projects, path):
    stamped = []
    for log in (projects / re.sub(r"[^A-Za-z0-9]", "-", str(path))).glob("*.jsonl"):
        try:
            stamped.append((log.stat().st_mtime, log))
        except OSError:
            pass
    return [log for _, log in sorted(stamped)]


def tail_entries(log):
    try:
        with log.open("rb") as file:
            size = file.seek(0, 2)
            file.seek(max(0, size - TAIL_BYTES))
            lines = file.read().decode(errors="replace").splitlines()
    except (AttributeError, OSError):
        return []
    entries = []
    for line in lines[1:] if size > TAIL_BYTES else lines:
        try:
            entries.append(json.loads(line))
        except ValueError:
            pass
    return [entry for entry in entries if isinstance(entry, dict)]


def turn(entry):
    kind = entry.get("type")
    if kind == "system":
        return "waiting" if entry.get("subtype") in TURN_ENDS else None
    if kind not in ("user", "assistant"):
        return None
    content = (entry.get("message") or {}).get("content")
    parts = [part for part in content if isinstance(part, dict)] if isinstance(content, list) else [{"text": str(content)}]
    asks = any(part.get("type") == "tool_use" and part.get("name") in ASKING_TOOLS for part in parts)
    stopped = any(str(part.get("text", "")).startswith(IDLE_TEXT) for part in parts)
    return "waiting" if asks or stopped else "working"


def transcript(log):
    found = {"title": None, "turn": None}
    for entry in reversed(tail_entries(log)):
        found["title"] = found["title"] or entry.get("customTitle") or entry.get("aiTitle")
        found["turn"] = found["turn"] or turn(entry)
        if all(found.values()):
            break
    return found


def timestamp(entry):
    try:
        return datetime.fromisoformat(str(entry.get("timestamp")).replace("Z", "+00:00")).timestamp()
    except ValueError:
        return None


def tally(raw, milliseconds, started):
    try:
        entry = json.loads(raw)
    except ValueError:
        return milliseconds, started
    if not isinstance(entry, dict):
        return milliseconds, started
    if entry.get("subtype") == "turn_duration" and isinstance(entry.get("durationMs"), (int, float)):
        milliseconds += entry["durationMs"]
    side = turn(entry)
    if side == "waiting":
        return milliseconds, None
    return milliseconds, started or (timestamp(entry) if side == "working" else None)


def complete_lines(file):
    for raw in file:
        if not raw.endswith(b"\n"):
            return
        yield raw


def turn_time(log, known):
    offset, milliseconds, started = known.get(log, (0, 0, None))
    try:
        with log.open("rb") as file:
            if file.seek(0, 2) < offset:
                offset, milliseconds, started = 0, 0, None
            file.seek(offset)
            for raw in complete_lines(file):
                offset += len(raw)
                milliseconds, started = tally(raw, milliseconds, started)
    except OSError:
        pass
    return offset, milliseconds, started


def time_spent(logs, known):
    reads = {log: turn_time(log, known) for log in logs}
    found = list(reads.values())
    return {"reads": reads, "spent": sum(milliseconds for _, milliseconds, _ in found) / 1000,
            "started": found[-1][2] if found else None}


def last_change(path, dirty):
    stamp = out(path, "log", "-1", "--format=%ct", "origin/main..HEAD")
    times = [float(stamp)] if stamp else []
    for name in dirty:
        try:
            times.append((path / name).stat().st_mtime)
        except OSError:
            pass
    return max(times, default=None)


def read_tree(path, busy, holder, projects, known):
    tree = {"branch": out(path, "branch", "--show-current"), "dirty": dirty_files(path), "commits": commits(path)}
    if None in tree.values():
        return None
    kinds = busy.get(path, set())
    logs = session_logs(projects, path)
    return {**tree, **transcript(logs[-1] if logs else None), **time_spent(logs, known),
            "activity": activity(kinds, path.name, holder), "session": "session" in kinds,
            "changed": last_change(path, tree["dirty"])}


def snapshot(main, previous=None, running=running, projects=PROJECTS):
    previous = previous or {"main": None, "trees": {}}
    paths = worktree_paths(main)
    if paths is None:
        return previous
    busy = running(paths)
    lock = main / ".git" / "land.lock"
    holder = lock.read_text().strip() if lock.exists() else ""
    trees = {}
    for path in paths:
        known = previous["trees"].get(path.name, {}).get("reads", {})
        tree = read_tree(path, busy, holder, projects, known)
        if tree is None and path.name in previous["trees"]:
            tree = {**previous["trees"][path.name], "missing": True}
        if tree:
            trees[path.name] = tree
    return {"main": out(main, "rev-parse", "origin/main") or previous["main"], "trees": trees}


def label(name, tree):
    title = " ".join((tree.get("title") or "").split())
    if not title:
        return name
    return title if len(title) <= TASK_WIDTH else title[:TASK_WIDTH].rstrip() + "…"


def edits(name, was, now):
    new = sorted(now - was)
    if len(new) > MANY:
        return [(name, f"editing {len(new)} files: {', '.join(new[:MANY])}, …")]
    return [(name, f"editing {path}") for path in new]


def landed(main, before, after):
    owners = {subject: label(name, tree) for name, tree in before["trees"].items() for _, subject in tree["commits"]}
    found = []
    for line in (out(main, "log", "--reverse", "--format=%h %s", f"{before['main']}..{after['main']}") or "").splitlines():
        sha, _, subject = line.partition(" ")
        owner = f" (from {owners[subject]})" if subject in owners else ""
        found.append(("main", f"landed {sha} {subject}{owner}"))
    return found


def events(main, before, after):
    found = []
    empty = {"dirty": set(), "commits": [], "activity": None}
    for name, tree in after["trees"].items():
        was, who = before["trees"].get(name), label(name, tree)
        if was is None:
            found.append((who, f"new worktree on {tree['branch'] or 'no branch'}"))
            was = empty
        found += edits(who, was["dirty"], tree["dirty"])
        seen = {subject for _, subject in was["commits"]}
        found += [(who, f"committed {sha} {subject}") for sha, subject in tree["commits"] if subject not in seen]
        if tree["activity"] != was["activity"]:
            found.append((who, tree["activity"] or ENDED[was["activity"]]))
    found += [(label(name, tree), "worktree removed") for name, tree in before["trees"].items() if name not in after["trees"]]
    if before["main"] and after["main"] != before["main"]:
        found += landed(main, before, after)
    return found


def status(tree):
    if tree.get("missing"):
        return "missing"
    if tree["activity"]:
        return tree["activity"]
    if not tree["session"]:
        return "no session"
    return {"working": "working", "waiting": "needs input"}.get(tree["turn"], "open")


def ago(now, then):
    if then is None:
        return "–"
    seconds = max(0, int(now - then))
    for size, unit in ((86400, "d"), (3600, "h"), (60, "m")):
        if seconds >= size:
            return f"{seconds // size}{unit} ago"
    return f"{seconds}s ago"


def spent(tree, now, state):
    running = now - tree["started"] if state == "working" and tree["started"] else 0
    seconds = int(tree["spent"] + max(0, running))
    if not seconds:
        return "–"
    if seconds < 60:
        return f"{seconds}s"
    if seconds < 3600:
        return f"{seconds // 60}m {seconds % 60:02d}s"
    return f"{seconds // 3600}h {seconds % 3600 // 60:02d}m {seconds % 60:02d}s"


def pad(text, size):
    return text.ljust(size) + "  "


def paint(text, code, colour):
    return f"\x1b[{code}m{text}\x1b[0m" if colour and code and text else text


def line(cells, cols, colour):
    parts, room = [], cols
    for text, code in cells:
        text = text[:max(room, 0)]
        room -= len(text)
        body = text.rstrip(" ")
        parts.append(paint(body, code, colour) + text[len(body):])
    return "".join(parts).rstrip()


def row(name, tree, now, width):
    state = status(tree)
    texts = (str(len(tree["commits"]) or "–"), str(len(tree["dirty"]) or "–"), ago(now, tree["changed"]),
             spent(tree, now, state))
    cells = "".join(pad(text, size) for text, (_, size) in zip(texts, COLUMNS))
    return [(pad(name, width), None), (pad(state, STATUS_WIDTH), COLOURS[state]), (cells, None)]


def frame(state, log, now, size, colour, interval):
    cols, rows = size
    labels = {name: label(name, tree) for name, tree in state["trees"].items()}
    width = max([len("Task"), *map(len, labels.values()), *(len(name) for _, name, _ in log or [])])
    header = ["Worktrees", f"main {(state['main'] or '?')[:7]}", time.strftime("%H:%M:%S", time.localtime(now))]
    header += [f"every {interval:g}s", "Ctrl-C quits"] if interval else []
    titles = pad("Task", width) + pad("Status", STATUS_WIDTH) + "".join(pad(title, size) for title, size in COLUMNS)
    lines = [line([(" · ".join(header), BOLD)], cols, colour), ""]
    lines += [line([(titles, BOLD)], cols, colour)] if state["trees"] else ["No worktrees yet."]
    lines += [line(row(labels[name], tree, now, width), cols, colour) for name, tree in state["trees"].items()]
    room = rows - len(lines) - 2
    if log is not None and room > 0:
        recent = [[(f"{stamp}  ", QUIET), (pad(name, width), None), (message, None)] for stamp, name, message in log]
        lines += ["", line([("Recent", BOLD)], cols, colour)]
        lines += [line(cells, cols, colour) for cells in recent[-room:] or [[("Nothing yet", QUIET)]]]
    return lines[:rows]


def draw(lines):
    sys.stdout.write("\x1b[H" + "".join(f"{text}\x1b[K\n" for text in lines[:-1]) + lines[-1] + "\x1b[K\x1b[J")
    sys.stdout.flush()


def pause(now, due):
    return max(0, min(due, math.floor(now) + 1) - now)


def watch(main, interval):
    state, log = snapshot(main), deque(maxlen=RECENT)
    colour = "NO_COLOR" not in os.environ
    due = time.time() + interval
    sys.stdout.write(ENTER)
    try:
        while True:
            draw(frame(state, log, time.time(), shutil.get_terminal_size(), colour, interval))
            time.sleep(pause(time.time(), due))
            if time.time() < due:
                continue
            new = snapshot(main, state)
            stamp = time.strftime("%H:%M:%S")
            log.extend((stamp, name, message) for name, message in events(main, state, new))
            state, due = new, time.time() + interval
    finally:
        sys.stdout.write(LEAVE)
        sys.stdout.flush()


def main():
    try:
        interval = float(sys.argv[1]) if len(sys.argv) > 1 else 2
    except ValueError:
        sys.exit(f"usage: {sys.argv[0]} [seconds between polls]")
    main = main_checkout(ROOT)
    if not sys.stdout.isatty():
        print("\n".join(frame(snapshot(main), None, time.time(), (1000, 1000), False, None)))
        return
    try:
        watch(main, interval)
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
