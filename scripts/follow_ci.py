#!/usr/bin/env python3
import json
import subprocess
import sys
import time
from pathlib import Path

import landings

WORKFLOW = "check.yml"
APPEAR = 20 * 60
CHECK = ["scripts/check-summary.sh", "--lint"]
LAND = [sys.executable, "scripts/land.py"]
SETUP = ["scripts/worktree-setup.sh"]


class FollowError(Exception):
    pass


class Gh:
    def call(self, *args):
        result = subprocess.run(["gh", *args], capture_output=True, text=True)
        if result.returncode != 0:
            raise FollowError(f"gh {' '.join(args)} failed: {result.stderr.strip()}")
        return result.stdout

    def runs(self):
        return json.loads(self.call("run", "list", "--branch", "main", "--workflow", WORKFLOW, "--event", "push",
                                    "--limit", "60", "--json", "databaseId,headSha,status,conclusion,url"))

    def watch(self, run_id):
        subprocess.run(["gh", "run", "watch", str(run_id), "--exit-status"], capture_output=True)

    def rerun(self, run_id):
        self.call("run", "rerun", str(run_id), "--failed")

    def view(self, run_id):
        return json.loads(self.call("run", "view", str(run_id), "--json", "databaseId,headSha,status,conclusion,url"))


def git(cwd, *args, check=True):
    result = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True)
    if check and result.returncode != 0:
        raise FollowError(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def decision(row, conclusion, base_conclusion):
    if conclusion == "success":
        return "green"
    if conclusion != "failure":
        return f"no result ({conclusion or 'not run'}); a later run covers it"
    if row is None:
        return "red; not landed through land.py, so not reverted"
    if row.get("reverted_by"):
        return "red; already reverted"
    if row.get("revert"):
        return "red; it is itself a revert, so fix forward"
    if row.get("level") != "lint":
        return "red; it landed with more than lint, so fix forward"
    if base_conclusion != "success":
        return "red; main was already red before it, so not reverted"
    return "revert"


def run_for(gh, sha, wait, appear=APPEAR, pause=15):
    deadline = time.monotonic() + (appear if wait else 0)
    while True:
        found = next((run for run in gh.runs() if run["headSha"] == sha), None)
        if found or time.monotonic() >= deadline:
            return found
        time.sleep(pause)


def finished(gh, run, wait):
    if run["status"] != "completed" and wait:
        gh.watch(run["databaseId"])
        run = gh.view(run["databaseId"])
    return run


def revert(common, row, say, check=CHECK, land=LAND, setup=SETUP):
    main = Path(common).parent
    name = f"revert-{row['sha'][:7]}"
    path = main / ".claude" / "worktrees" / name
    git(main, "fetch", "--quiet", "origin", "main")
    git(main, "worktree", "add", "--quiet", "-b", f"worktree-{name}", str(path), "origin/main")
    try:
        if subprocess.run(["git", "revert", "--no-commit", row["sha"]], cwd=path, capture_output=True).returncode:
            git(path, "revert", "--abort", check=False)
            raise FollowError("reverting it conflicts with what landed since; fix forward")
        git(path, "commit", "--quiet", "-m", f"Revert {row.get('subject', row['sha'][:7])}"[:72])
        subprocess.run(setup, cwd=path, capture_output=True)
        for step, command in (("the lint check", check), ("landing", land)):
            result = subprocess.run(command, cwd=path, capture_output=True, text=True)
            if result.returncode:
                raise FollowError(f"{step} failed for the revert: {(result.stdout + result.stderr).strip()[-600:]}")
        sha = git(path, "rev-parse", "HEAD")
        say(f"Reverted {row['sha'][:7]} as {sha[:7]} on main.")
        return sha
    finally:
        git(main, "worktree", "remove", "--force", str(path), check=False)
        git(main, "branch", "-D", f"worktree-{name}", check=False)


def follow(common, sha, gh, say, wait=True, reverter=revert):
    run = run_for(gh, sha, wait)
    if run is None:
        say(f"No CI run for {sha[:7]} yet.")
        return None
    run = finished(gh, run, wait)
    flaky = False
    if run.get("conclusion") == "failure" and wait:
        gh.rerun(run["databaseId"])
        run = finished(gh, {**run, "status": "queued"}, wait)
        flaky = run.get("conclusion") == "success"
    row = landings.find(common, sha)
    base = next((found for found in gh.runs() if row and found["headSha"] == row.get("base")), None)
    outcome = decision(row, run.get("conclusion"), base and base.get("conclusion"))
    if row:
        landings.update(common, sha, ci=run.get("conclusion"), ci_url=run.get("url"), ci_flaky=flaky)
    say(f"CI for {sha[:7]}: {'green after one rerun (flaky)' if flaky else outcome} ({run.get('url')})")
    if outcome == "revert":
        reverted = reverter(common, row, say)
        landings.update(common, sha, reverted_by=reverted)
    return outcome


def pending(common, now, settle=30 * 60):
    return [row["sha"] for row in landings.read(landings.ledger(common))
            if row.get("ci") is None and row.get("at", now) <= now - settle]


def main(argv):
    common = landings.common_dir(Path.cwd())
    if common is None or len(argv) != 1:
        print("usage: scripts/follow_ci.py <landed sha> | --all", file=sys.stderr)
        return 2
    shas = pending(common, time.time()) if argv[0] == "--all" else [git(Path.cwd(), "rev-parse", argv[0])]
    failed = False
    for sha in shas:
        try:
            follow(common, sha, Gh(), print)
        except FollowError as error:
            print(f"{sha[:7]}: {error}")
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
