#!/usr/bin/env python3
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS = {"land.py": "land", "check.sh": "check", "check-summary.sh": "check"}
INTERPRETER = re.compile(r"(python[\d.]*|bash|sh|zsh)", re.I)
MANY = 5
ENDED = {"checking": "check finished", "landing": "landing finished", "waiting to land": "stopped waiting"}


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


def read_tree(path, busy, holder):
    tree = {"branch": out(path, "branch", "--show-current"), "dirty": dirty_files(path), "commits": commits(path)}
    if None in tree.values():
        return None
    return {**tree, "activity": activity(busy.get(path, set()), path.name, holder)}


def snapshot(main, previous=None, running=running):
    previous = previous or {"main": None, "trees": {}}
    paths = worktree_paths(main)
    if paths is None:
        return previous
    busy = running(paths)
    lock = main / ".git" / "land.lock"
    holder = lock.read_text().strip() if lock.exists() else ""
    trees = {}
    for path in paths:
        tree = read_tree(path, busy, holder) or previous["trees"].get(path.name)
        if tree:
            trees[path.name] = tree
    return {"main": out(main, "rev-parse", "origin/main") or previous["main"], "trees": trees}


def edits(name, was, now):
    new = sorted(now - was)
    if len(new) > MANY:
        return [(name, f"editing {len(new)} files: {', '.join(new[:MANY])}, …")]
    return [(name, f"editing {path}") for path in new]


def landed(main, before, after):
    owners = {subject: name for name, tree in before["trees"].items() for _, subject in tree["commits"]}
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
        was = before["trees"].get(name)
        if was is None:
            found.append((name, f"new worktree on {tree['branch'] or 'no branch'}"))
            was = empty
        found += edits(name, was["dirty"], tree["dirty"])
        seen = {subject for _, subject in was["commits"]}
        found += [(name, f"committed {sha} {subject}") for sha, subject in tree["commits"] if subject not in seen]
        if tree["activity"] != was["activity"]:
            found.append((name, tree["activity"] or ENDED[was["activity"]]))
    found += [(name, "worktree removed") for name in before["trees"] if name not in after["trees"]]
    if before["main"] and after["main"] != before["main"]:
        found += landed(main, before, after)
    return found


def count(number, word):
    return f"{number} {word}{'' if number == 1 else 's'}"


def summary(tree):
    parts = [f"on {tree['branch'] or 'no branch'}"]
    if tree["commits"]:
        parts.append(f"{count(len(tree['commits']), 'commit')} to land")
    if tree["dirty"]:
        parts.append(f"{count(len(tree['dirty']), 'uncommitted file')}")
    if tree["activity"]:
        parts.append(tree["activity"])
    return ", ".join(parts)


def show(name, message, width):
    print(f"{time.strftime('%H:%M:%S')}  {name:<{width}}  {message}", flush=True)


def follow(main, interval):
    state = snapshot(main)
    print("Following worktrees: edits, commits, checks and landings (Ctrl-C stops)", flush=True)
    width = max([4, *map(len, state["trees"])])
    for name, tree in state["trees"].items():
        show(name, summary(tree), width)
    if not state["trees"]:
        print("No worktrees yet.", flush=True)
    while True:
        time.sleep(interval)
        new = snapshot(main, state)
        width = max([width, *map(len, new["trees"])])
        for name, message in events(main, state, new):
            show(name, message, width)
        state = new


def main():
    try:
        interval = float(sys.argv[1]) if len(sys.argv) > 1 else 2
    except ValueError:
        sys.exit(f"usage: {sys.argv[0]} [seconds between polls]")
    try:
        follow(main_checkout(ROOT), interval)
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
