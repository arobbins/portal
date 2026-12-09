#!/usr/bin/env python3
import argparse
import fcntl
import os
import subprocess
import sys
import time
from pathlib import Path

CHECK = ["scripts/check-summary.sh", "--changed"]
MIGRATE = ["sqlx", "migrate", "run"]
WAIT = 30 * 60


class LandError(Exception):
    pass


def git(cwd, *args, check=True):
    result = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True)
    if check and result.returncode != 0:
        raise LandError(f"git {' '.join(args)} failed:\n{result.stderr.strip()}")
    return result


def out(cwd, *args):
    return git(cwd, *args).stdout.strip()


def worktree_root(path):
    root = Path(out(path, "rev-parse", "--show-toplevel"))
    git_dir = out(root, "rev-parse", "--absolute-git-dir")
    common_dir = Path(out(root, "rev-parse", "--path-format=absolute", "--git-common-dir"))
    if git_dir == str(common_dir):
        raise LandError("Land from a worktree: the main checkout only receives landed work.")
    return root, common_dir


def holder(lock):
    lock.seek(0)
    return lock.read().strip() or "another session"


def take_lock(lock, name, say, wait):
    deadline = time.monotonic() + wait
    waiting = False
    while True:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            break
        except BlockingIOError:
            if time.monotonic() >= deadline:
                raise LandError(f"Gave up after waiting {wait:g} s for {holder(lock)} to finish landing. "
                                "If that session is stuck, stop it; nothing landed.")
            if not waiting:
                say(f"Waiting for {holder(lock)} to finish landing...")
                waiting = True
            time.sleep(min(1, wait))
    lock.seek(0)
    lock.truncate()
    lock.write(name)
    lock.flush()


def rebase(root, behind, check, say):
    before = out(root, "rev-parse", "HEAD")
    say(f"Rebasing onto {behind} commit(s) landed meanwhile...")
    result = git(root, "rebase", "--rebase-merges", "origin/main", check=False)
    if result.returncode != 0:
        conflicts = out(root, "diff", "--name-only", "--diff-filter=U")
        git(root, "rebase", "--abort", check=False)
        raise LandError("Rebasing onto origin/main conflicts in:\n"
                        f"{conflicts or result.stderr.strip()}\n"
                        "Nothing landed and the branch is as it was. Run `git rebase origin/main`, "
                        "resolve, commit, then land again.")
    say(f"Checking the rebased branch: {' '.join(check)}")
    if subprocess.run(check, cwd=root, env={**os.environ, "CHANGED_SINCE": "origin/main"}).returncode != 0:
        git(root, "reset", "--quiet", "--keep", before)
        raise LandError("The check failed after rebasing onto newly landed work. Nothing landed and the "
                        "branch is as it was. Run `git rebase origin/main`, fix it, check, commit, "
                        "then land again.")


def update_main_checkout(main_checkout, sha, say):
    branch = git(main_checkout, "symbolic-ref", "--short", "HEAD", check=False).stdout.strip()
    result = git(main_checkout, "merge", "--ff-only", "--quiet", sha, check=False) if branch == "main" else None
    if result is None or result.returncode != 0:
        say(f"The main checkout ({main_checkout}) couldn't fast-forward: it isn't on main or has "
            "uncommitted changes in the same files. Run `git merge --ff-only origin/main` there when it's free.")
        return False
    say("The main checkout is up to date; topcoat dev on :3000 rebuilds with it.")
    return True


def apply_migrations(main_checkout, updated, migrate, say):
    command = " ".join(MIGRATE)
    if not updated:
        say(f"This landing adds migrations: once the main checkout has it, run `{command}` there "
            "before topcoat dev builds.")
        return
    if subprocess.run(migrate, cwd=main_checkout).returncode != 0:
        say(f"The new migrations didn't apply to the dev database: run `{command}` in {main_checkout} "
            "before topcoat dev builds (its queries are checked against that database).")
        return
    say("Applied the new migrations to the dev database; restart topcoat dev.")


def land(path, check=CHECK, say=print, wait=WAIT, migrate=MIGRATE):
    root, common_dir = worktree_root(Path(path))
    dirty = out(root, "status", "--porcelain")
    if dirty:
        raise LandError(f"Commit or discard these first:\n{dirty}")
    with open(common_dir / "land.lock", "a+") as lock:
        take_lock(lock, root.name, say, wait)
        git(root, "fetch", "--quiet", "origin", "main")
        ahead = int(out(root, "rev-list", "--count", "origin/main..HEAD"))
        if ahead == 0:
            say("Nothing to land: origin/main already has every commit on this branch.")
            return
        behind = int(out(root, "rev-list", "--count", "HEAD..origin/main"))
        if behind:
            rebase(root, behind, check, say)
        subjects = out(root, "log", "--format=  %h %s", "origin/main..HEAD")
        migrations = out(root, "diff", "--name-only", "origin/main..HEAD", "--", "migrations")
        sha = out(root, "rev-parse", "HEAD")
        pushed = git(root, "push", "--quiet", "origin", "HEAD:main", check=False)
        if pushed.returncode != 0:
            raise LandError(f"The push failed, so nothing landed:\n{pushed.stderr.strip()}\n"
                            "If origin/main moved (a push outside land.py), run land again.")
        say(f"Landed on main at {sha[:7]}:\n{subjects}")
        updated = update_main_checkout(common_dir.parent, sha, say)
        if migrations:
            apply_migrations(common_dir.parent, updated, migrate, say)


def main():
    parser = argparse.ArgumentParser(description="Land this worktree's commits on main, one session at a time.")
    parser.add_argument("--skip-check", action="store_true",
                        help="don't recheck after rebasing (docs or config only)")
    args = parser.parse_args()
    try:
        land(Path.cwd(), check=["true"] if args.skip_check else CHECK)
    except LandError as error:
        print(error, file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
