#!/usr/bin/env python3
import argparse
import fcntl
import functools
import os
import subprocess
import sys
import time
from pathlib import Path

import changed_specs
import check_passes
import task_score

CHECK = ["scripts/check-summary.sh", "--changed"]
LIGHT = ["scripts/check-summary.sh", "--quick", "--part", "lint,rust"]
SKIP = ["true"]
BUILD = changed_specs.CORE + changed_specs.BUILD + changed_specs.EVERY_STEP + ("deny.toml", ".claude/state-machines.md")
DOCS = ("docs/", "README")
NAMED = 5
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


def changed(root, commits):
    return set(out(root, "diff", "--name-only", commits).split())


def named(paths):
    paths = sorted(paths)
    return ", ".join(paths[:NAMED]) + (f" and {len(paths) - NAMED} more" if len(paths) > NAMED else "")


def recheck(mine, theirs):
    if mine & theirs:
        return "full", f"files both changed: {named(mine & theirs)}"
    build = {path for path in mine | theirs if path.startswith(BUILD)}
    if build:
        return "full", f"the build or test setup changed: {named(build)}"
    return "light", ("no files in common, so format, conventions and clippy on the combined code, plus the Rust "
                      "tests when this branch changed Rust-side files; its browser specs passed before landing and "
                      "CI runs them all")


def rebase(root, behind, checks, say):
    before = out(root, "rev-parse", "HEAD")
    incoming = out(root, "log", "--reverse", "--format=  %h %s", "HEAD..origin/main")
    kind, reason = recheck(changed(root, "origin/main...HEAD"), changed(root, "HEAD...origin/main"))
    say(f"Rebasing onto {behind} commit(s) other sessions landed meanwhile:\n{incoming}")
    result = git(root, "rebase", "--rebase-merges", "origin/main", check=False)
    if result.returncode != 0:
        conflicts = out(root, "diff", "--name-only", "--diff-filter=U")
        git(root, "rebase", "--abort", check=False)
        raise LandError("Rebasing onto origin/main conflicts in:\n"
                        f"{conflicts or result.stderr.strip()}\n"
                        "Nothing landed and the branch is as it was. Run `git rebase origin/main`, "
                        "resolve, commit, then land again.")
    command = checks[kind]
    say(f"Rechecking ({kind}: {reason}): {' '.join(command)}")
    started = time.monotonic()
    if subprocess.run(command, cwd=root, env={**os.environ, "CHANGED_SINCE": "origin/main"}).returncode != 0:
        git(root, "reset", "--quiet", "--keep", before)
        raise LandError("The check failed after rebasing onto newly landed work. Nothing landed and the "
                        "branch is as it was. Run `git rebase origin/main`, fix it, check, commit, "
                        "then land again.")
    say(f"Recheck passed in {round(time.monotonic() - started)} s.")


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


def require_pass(root, say):
    paths = sorted(changed(root, "origin/main...HEAD"))
    lines = functools.partial(task_score.diff_lines, root=root, since="origin/main")
    value, reasons = task_score.floor(paths, lines)
    needed = task_score.check_for(value, paths, lines)
    tree = out(root, "rev-parse", "HEAD^{tree}")
    covered = check_passes.covering(root, tree, needed)
    if covered:
        level, edits = covered
        where = f"apart from edits to {named(edits)}" if edits else "on exactly these files"
        say(f"`{check_passes.COMMANDS[level]}` passed {where}.")
        return
    found = check_passes.passed(root, tree)
    recorded = f"; the pass recorded for them was `{check_passes.COMMANDS[found]}`" if found else ""
    why = f" ({reasons[0]})" if reasons else ""
    raise LandError(f"No passing check covers exactly these files{recorded}. They need "
                    f"`{check_passes.COMMANDS[needed]}`{why}: run it in this worktree, commit exactly what it "
                    "checked, then land again. Nothing landed.")


def refuse_skip(root):
    files = changed(root, "origin/main...HEAD")
    needs = {path for path in files if not path.startswith(DOCS)} | (files if changed_specs.steps(files) else set())
    if needs:
        raise LandError(f"--skip-check is for docs only; these need the recheck: {named(needs)}. "
                        "Land without it (the recheck is light when nothing overlaps).")


def land(path, check=CHECK, light=LIGHT, say=print, wait=WAIT, migrate=MIGRATE, skip=False):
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
        if skip:
            refuse_skip(root)
            check = light = SKIP
        else:
            require_pass(root, say)
        behind = int(out(root, "rev-list", "--count", "HEAD..origin/main"))
        if behind:
            rebase(root, behind, {"full": check, "light": light}, say)
        subjects = out(root, "log", "--format=  %h %s", "origin/main..HEAD")
        migrations = out(root, "diff", "--name-only", "origin/main..HEAD", "--", "migrations")
        sha = out(root, "rev-parse", "HEAD")
        pushed = git(root, "push", "--quiet", "origin", "HEAD:main", check=False)
        if pushed.returncode != 0:
            raise LandError(f"The push failed, so nothing landed:\n{pushed.stderr.strip()}\n"
                            "If origin/main moved (a push outside land.py), run land again.")
        say(f"Landed on main at {sha[:7]}:\n{subjects}")
        moved = (f"It sits on top of the {behind} commit(s) other sessions landed meanwhile"
                 if behind else "main hadn't moved since this branch started, so no rebase or recheck was needed")
        say(f"{moved}; nothing on main was overwritten (the push only fast-forwards).")
        updated = update_main_checkout(common_dir.parent, sha, say)
        if migrations:
            apply_migrations(common_dir.parent, updated, migrate, say)


def main():
    parser = argparse.ArgumentParser(description="Land this worktree's commits on main, one session at a time.")
    parser.add_argument("--skip-check", action="store_true",
                        help="don't recheck after rebasing (docs only; refused otherwise)")
    args = parser.parse_args()
    try:
        land(Path.cwd(), skip=args.skip_check)
    except LandError as error:
        print(error, file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
