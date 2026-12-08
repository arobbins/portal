#!/usr/bin/env python3
import argparse
import fcntl
import os
import subprocess
import sys
from pathlib import Path

CHECK = ["scripts/check-summary.sh", "--changed"]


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


def take_lock(lock, name, say):
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        lock.seek(0)
        holder = lock.read().strip() or "another session"
        say(f"Waiting for {holder} to finish landing...")
        fcntl.flock(lock, fcntl.LOCK_EX)
    lock.seek(0)
    lock.truncate()
    lock.write(name)
    lock.flush()


def rebase(root, behind, check, say):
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
        raise LandError("The check failed after rebasing onto newly landed work. Nothing landed; "
                        "fix it in this worktree, commit, then land again.")


def update_main_checkout(main_checkout, sha, say):
    branch = git(main_checkout, "symbolic-ref", "--short", "HEAD", check=False).stdout.strip()
    result = git(main_checkout, "merge", "--ff-only", "--quiet", sha, check=False) if branch == "main" else None
    if result is None or result.returncode != 0:
        say(f"The main checkout ({main_checkout}) couldn't fast-forward: it isn't on main or has "
            "uncommitted changes in the same files. Run `git merge --ff-only origin/main` there when it's free.")
    else:
        say("The main checkout is up to date; topcoat dev on :3000 rebuilds with it.")


def land(path, check=CHECK, say=print):
    root, common_dir = worktree_root(Path(path))
    dirty = out(root, "status", "--porcelain")
    if dirty:
        raise LandError(f"Commit or discard these first:\n{dirty}")
    with open(common_dir / "land.lock", "a+") as lock:
        take_lock(lock, root.name, say)
        git(root, "fetch", "--quiet", "origin", "main")
        ahead = int(out(root, "rev-list", "--count", "origin/main..HEAD"))
        if ahead == 0:
            say("Nothing to land: origin/main already has every commit on this branch.")
            return
        behind = int(out(root, "rev-list", "--count", "HEAD..origin/main"))
        if behind:
            rebase(root, behind, check, say)
        subjects = out(root, "log", "--format=  %h %s", "origin/main..HEAD")
        sha = out(root, "rev-parse", "HEAD")
        pushed = git(root, "push", "--quiet", "origin", "HEAD:main", check=False)
        if pushed.returncode != 0:
            raise LandError("origin/main moved during the landing (pushed outside land.py). "
                            f"Nothing landed; run land again.\n{pushed.stderr.strip()}")
        say(f"Landed on main at {sha[:7]}:\n{subjects}")
        update_main_checkout(common_dir.parent, sha, say)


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
