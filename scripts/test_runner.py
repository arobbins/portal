#!/usr/bin/env python3
import fcntl
import os
import re
import subprocess
import sys

TEST_BINARY = re.compile(r"-[0-9a-f]{16}$")


def lock_path():
    here = os.path.dirname(os.path.abspath(__file__))
    found = subprocess.run(
        ["git", "-C", here, "rev-parse", "--path-format=absolute", "--git-common-dir"],
        capture_output=True,
        text=True,
    )
    if found.returncode != 0:
        return None
    return os.path.join(found.stdout.strip(), "sqlx-test.lock")


def hold_test_lock():
    path = lock_path()
    if path is None:
        return
    fd = os.open(path, os.O_CREAT | os.O_RDWR, 0o644)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        print(
            "Waiting for another checkout's Rust tests to finish: sqlx names test databases by test, so they can't run at once.",
            file=sys.stderr,
            flush=True,
        )
        fcntl.flock(fd, fcntl.LOCK_EX)
    os.set_inheritable(fd, True)


binary, *args = sys.argv[1:]
if TEST_BINARY.search(os.path.basename(binary)):
    hold_test_lock()
os.execv(binary, [binary, *args])
