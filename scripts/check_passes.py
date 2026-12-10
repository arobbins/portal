#!/usr/bin/env python3
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

LEVELS = ("lint", "quick", "changed", "full")
FLAGS = {(): "full", ("--changed",): "changed", ("--quick",): "quick", ("--lint",): "lint"}
COMMANDS = {"lint": "scripts/check-summary.sh --lint", "quick": "scripts/check-summary.sh --quick",
            "changed": "scripts/check-summary.sh --changed", "full": "scripts/check-summary.sh"}
KEEP = 30 * 24 * 60 * 60
GENERATED = (".sqlx/",)
SPEC_EDIT = re.compile(r"specs/[^/]+\.md")


def git(root, *args, env=None):
    return subprocess.run(["git", *args], cwd=root, capture_output=True, text=True, check=True,
                          env=env).stdout.strip()


def store(root):
    return Path(git(root, "rev-parse", "--path-format=absolute", "--git-common-dir")) / "check-passes"


def working_tree(root):
    index = Path(git(root, "rev-parse", "--path-format=absolute", "--git-path", "index"))
    with tempfile.TemporaryDirectory() as folder:
        copy = Path(folder) / "index"
        if index.exists():
            shutil.copyfile(index, copy)
        env = {**os.environ, "GIT_INDEX_FILE": str(copy)}
        git(root, "add", "-A", env=env)
        return git(root, "write-tree", env=env)


def level_for(args, environ=os.environ):
    if environ.get("CHANGED_SINCE") not in (None, "", "origin/main"):
        return None
    return FLAGS.get(tuple(args))


def covers(found, needed):
    return found in LEVELS and LEVELS.index(found) >= LEVELS.index(needed)


def passed(root, tree):
    try:
        return json.loads((store(root) / tree).read_text())["level"]
    except (OSError, ValueError, KeyError):
        return None


def ages(folder, now):
    found = []
    for entry in folder.iterdir() if folder.is_dir() else []:
        try:
            found.append((entry, now - entry.stat().st_mtime))
        except FileNotFoundError:
            continue
    return found


def newest_first(folder):
    return [entry for entry, _ in sorted(ages(folder, time.time()), key=lambda item: item[1])]


def spec_edits(root, checked, tree):
    try:
        paths = git(root, "diff-tree", "-r", "--name-only", checked, tree).split()
    except subprocess.CalledProcessError:
        return None
    return paths if all(SPEC_EDIT.fullmatch(path) for path in paths) else None


def covering(root, tree, needed):
    if covers(passed(root, tree), needed):
        return passed(root, tree), []
    folder = store(root)
    for entry in newest_first(folder):
        if covers(passed(root, entry.name), needed):
            edits = spec_edits(root, entry.name, tree)
            if edits is not None:
                return passed(root, entry.name), edits
    return None


def only_generated(root, started, finished):
    changed = git(root, "diff-tree", "-r", "--name-only", started, finished).split()
    return all(path.startswith(GENERATED) for path in changed)


def record(root, level, started, now=time.time):
    finished = working_tree(root)
    if finished != started and not only_generated(root, started, finished):
        return False
    folder = store(root)
    folder.mkdir(exist_ok=True)
    previous = passed(root, finished)
    best = previous if covers(previous, level) else level
    (folder / finished).write_text(json.dumps({"level": best, "at": now()}))
    for old, age in ages(folder, now()):
        if age > KEEP:
            old.unlink(missing_ok=True)
    return True


def main(args):
    root = Path.cwd()
    if args[:1] == ["level"]:
        print(level_for(args[1:]) or "")
    elif args == ["tree"]:
        print(working_tree(root))
    elif len(args) == 3 and args[0] == "record" and args[1] in LEVELS:
        if record(root, args[1], args[2]):
            print(f"Recorded for land.py: `{COMMANDS[args[1]]}` passed on exactly these files.")
        else:
            print("Not recorded for land.py: files changed while the check ran, so run it again before landing.")
    else:
        sys.exit("usage: scripts/check_passes.py level <check-summary args> | tree | record <level> <tree>")


if __name__ == "__main__":
    main(sys.argv[1:])
