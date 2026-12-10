import json
import os
import re
import shutil
import sys
import time
import unittest
from collections import deque
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import tail_worktrees
from worktree_fixture import Repos, commit, git, write


def idle(paths):
    return {}


class TailWorktreesTest(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.main = self.repos.main
        self.projects = self.repos.root / "projects"
        self.busy = {}
        self.state = self.snapshot()

    def snapshot(self):
        return tail_worktrees.snapshot(self.main, self.state if hasattr(self, "state") else None,
                                       running=lambda paths: self.busy, projects=self.projects)

    def session_log(self, tree, *entries, name="session.jsonl"):
        folder = self.projects / re.sub(r"[^A-Za-z0-9]", "-", str(tree))
        folder.mkdir(parents=True, exist_ok=True)
        with (folder / name).open("a") as log:
            log.writelines(json.dumps(entry) + "\n" for entry in entries)
        return folder / name

    def changes(self):
        after = self.snapshot()
        found = tail_worktrees.events(self.main, self.state, after)
        self.state = after
        return found

    def test_a_new_worktree_is_announced_with_its_branch(self):
        self.repos.worktree("task")
        self.assertEqual(self.changes(), [("task", "new worktree on worktree-task")])

    def test_each_newly_edited_file_is_reported_once(self):
        tree = self.repos.worktree("task")
        self.changes()
        write(tree / "src" / "a.rs", "a\n")
        self.assertEqual(self.changes(), [("task", "editing src/a.rs")])
        write(tree / "src" / "a.rs", "a again\n")
        write(tree / "README.md", "changed\n")
        self.assertEqual(self.changes(), [("task", "editing README.md")])

    def test_many_files_at_once_are_one_line(self):
        tree = self.repos.worktree("task")
        self.changes()
        for number in range(7):
            write(tree / f"f{number}.txt", "x\n")
        self.assertEqual(self.changes(), [("task", "editing 7 files: f0.txt, f1.txt, f2.txt, f3.txt, f4.txt, …")])

    def test_a_commit_is_reported_and_not_again_after_a_rebase(self):
        tree = self.repos.worktree("task")
        write(tree / "a.txt", "a\n")
        self.changes()
        commit(tree, "Add a")
        sha = git(tree, "rev-parse", "--short", "HEAD")
        self.assertEqual(self.changes(), [("task", f"committed {sha} Add a")])
        other = self.repos.worktree("other")
        commit_and_push(other, "b.txt", "Add b")
        self.changes()
        git(tree, "rebase", "-q", "origin/main")
        self.assertEqual(self.changes(), [])

    def test_events_name_the_worktree_by_its_task_cut_after_20_characters(self):
        tree = self.repos.worktree("task")
        self.session_log(tree, {"type": "ai-title", "aiTitle": "Fix the sign-in bug on mobile"})
        write(tree / "a.txt", "a\n")
        commit(tree, "Add a")
        self.assertEqual(self.changes()[0], ("Fix the sign-in bug…", "new worktree on worktree-task"))
        git(tree, "push", "-q", "origin", "HEAD:main")
        sha = git(tree, "rev-parse", "--short", "HEAD")
        self.assertEqual(self.changes(), [("main", f"landed {sha} Add a (from Fix the sign-in bug…)")])
        self.assertEqual(tail_worktrees.label("task", {"title": "Fix\n\tthe  bug"}), "Fix the bug")
        self.assertEqual(tail_worktrees.label("task", {"title": None}), "task")

    def test_landing_names_the_worktree_the_commit_came_from(self):
        tree = self.repos.worktree("task")
        write(tree / "a.txt", "a\n")
        commit(tree, "Add a")
        self.changes()
        git(tree, "push", "-q", "origin", "HEAD:main")
        sha = git(tree, "rev-parse", "--short", "HEAD")
        self.assertEqual(self.changes(), [("main", f"landed {sha} Add a (from task)")])

    def test_a_removed_worktree_is_reported(self):
        tree = self.repos.worktree("task")
        self.changes()
        git(self.main, "worktree", "remove", str(tree))
        self.assertEqual(self.changes(), [("task", "worktree removed")])

    def test_a_worktree_git_cannot_read_keeps_its_last_state(self):
        tree = self.repos.worktree("task")
        write(tree / "a.txt", "a\n")
        commit(tree, "Add a")
        write(tree / "b.txt", "b\n")
        self.changes()
        shutil.rmtree(tree)
        self.assertEqual(self.changes(), [])
        self.assertEqual(tail_worktrees.status(self.state["trees"]["task"]), "missing")
        git(self.main, "worktree", "prune")
        self.assertEqual(self.changes(), [("task", "worktree removed")])

    def test_every_git_call_skips_optional_locks(self):
        self.repos.worktree("task")
        calls = []
        real = tail_worktrees.subprocess.run
        def record(command, **options):
            calls.append(command)
            return real(command, **options)
        tail_worktrees.subprocess.run = record
        self.addCleanup(setattr, tail_worktrees.subprocess, "run", real)
        self.changes()
        git_calls = [command for command in calls if command[0] == "git"]
        self.assertTrue(git_calls)
        self.assertEqual([command for command in git_calls if command[1] != "--no-optional-locks"], [])

    def test_checks_and_landings_follow_the_processes_and_the_lock(self):
        first = self.repos.worktree("first")
        second = self.repos.worktree("second")
        self.changes()
        self.busy = {first: {"check"}}
        self.assertEqual(self.changes(), [("first", "checking")])
        (Path(git(self.main, "rev-parse", "--absolute-git-dir")) / "land.lock").write_text("first")
        self.busy = {first: {"land", "check"}, second: {"land"}}
        self.assertEqual(self.changes(), [("first", "landing"), ("second", "waiting to land")])
        self.busy = {}
        self.assertEqual(self.changes(), [("first", "landing finished"), ("second", "stopped waiting")])

    def test_a_session_transcript_gives_the_task_and_whose_turn_it_is(self):
        tree = self.repos.worktree("task")
        self.session_log(tree, {"type": "ai-title", "aiTitle": "Fix the sign-in bug"},
                         {"type": "user", "message": {"role": "user", "content": "Fix it"}},
                         {"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Bash"}]}},
                         {"type": "last-prompt", "lastPrompt": "Fix it"})
        self.assertEqual(self.turn_and_title(), ("working", "Fix the sign-in bug"))
        self.session_log(tree, {"type": "system", "subtype": "stop_hook_summary"},
                         {"type": "system", "subtype": "turn_duration"}, {"type": "system", "subtype": "away_summary"})
        self.assertEqual(self.turn_and_title(), ("waiting", "Fix the sign-in bug"))
        self.session_log(tree, {"type": "user", "message": {"content": "Go on"}},
                         {"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "AskUserQuestion"}]}})
        self.assertEqual(self.turn_and_title()[0], "waiting")
        self.session_log(tree, {"type": "user", "message": {"content": [{"type": "tool_result"}]}})
        self.assertEqual(self.turn_and_title()[0], "working")
        self.session_log(tree, {"type": "user", "message": {"content": [{"type": "text", "text": "[Request interrupted by user]"}]}})
        self.assertEqual(self.turn_and_title()[0], "waiting")
        newer = self.session_log(tree, {"type": "ai-title", "aiTitle": "Next task"},
                                 {"type": "user", "message": {"content": "Next"}}, name="newer.jsonl")
        os.utime(newer, (time.time() + 60, time.time() + 60))
        self.assertEqual(self.turn_and_title(), ("working", "Next task"))

    def turn_and_title(self):
        tree = self.snapshot()["trees"]["task"]
        return tree["turn"], tree["title"]

    def test_a_worktree_without_a_transcript_has_no_task(self):
        self.repos.worktree("task")
        self.assertEqual(self.turn_and_title(), (None, None))

    def test_time_spent_adds_every_finished_turn_of_every_session_once(self):
        tree = self.repos.worktree("task")
        self.session_log(tree, *finished_turn(90_000), name="older.jsonl")
        self.session_log(tree, *finished_turn(30_000))
        self.assertEqual(self.time_spent(), (120, None))
        self.session_log(tree, *finished_turn(60_000))
        self.assertEqual(self.time_spent(), (180, None))

    def test_a_running_turn_counts_from_its_first_entry_until_it_waits(self):
        tree = self.repos.worktree("task")
        self.session_log(tree, *finished_turn(60_000), entry("user", "Go on", "01:00:00"), entry("assistant", "Bash", "01:00:05"))
        started = datetime(2026, 12, 10, 1, tzinfo=timezone.utc).timestamp()
        self.assertEqual(self.time_spent(), (60, started))
        self.session_log(tree, entry("assistant", "AskUserQuestion", "01:02:00"))
        self.assertEqual(self.time_spent(), (60, None))

    def time_spent(self):
        self.state = self.snapshot()
        tree = self.state["trees"]["task"]
        return tree["spent"], tree["started"]

    def test_a_transcript_waits_for_a_whole_line_and_restarts_when_it_shrinks(self):
        tree = self.repos.worktree("task")
        log = self.session_log(tree, *finished_turn(30_000))
        with log.open("a") as file:
            file.write(json.dumps(finished_turn(60_000)[1]))
        self.assertEqual(self.time_spent(), (30, None))
        with log.open("a") as file:
            file.write("\n")
        self.assertEqual(self.time_spent(), (90, None))
        log.write_text(json.dumps(finished_turn(5_000)[1]) + "\n")
        self.assertEqual(self.time_spent(), (5, None))

    def test_time_spent_reads_in_seconds_minutes_and_hours(self):
        spent = tail_worktrees.spent
        tree = {"spent": 0, "started": None}
        self.assertEqual(spent(tree, 0, "working"), "–")
        self.assertEqual(spent({**tree, "spent": 45.6}, 0, "open"), "45s")
        self.assertEqual(spent({**tree, "spent": 247}, 0, "open"), "4m 07s")
        self.assertEqual(spent({**tree, "spent": 600}, 0, "open"), "10m 00s")
        self.assertEqual(spent({**tree, "spent": 3600, "started": 100}, 223, "working"), "1h 02m 03s")
        self.assertEqual(spent({**tree, "spent": 3600, "started": 100}, 223, "needs input"), "1h 00m 00s")

    def test_the_board_redraws_each_second_and_polls_on_its_interval(self):
        pause = tail_worktrees.pause
        self.assertAlmostEqual(pause(100.25, 102), 0.75)
        self.assertAlmostEqual(pause(101.5, 101.8), 0.3)
        self.assertEqual(pause(103, 102), 0)

    def test_last_change_is_the_newest_uncommitted_edit(self):
        tree = self.repos.worktree("task")
        write(tree / "a.txt", "a\n")
        write(tree / "b.txt", "b\n")
        os.utime(tree / "a.txt", (1_000_000, 1_000_000))
        os.utime(tree / "b.txt", (2_000_000, 2_000_000))
        self.assertEqual(self.snapshot()["trees"]["task"]["changed"], 2_000_000)

    def test_the_status_puts_checks_and_landings_before_the_session(self):
        status = tail_worktrees.status
        tree = {"activity": None, "session": True, "turn": "working"}
        self.assertEqual(status(tree), "working")
        self.assertEqual(status({**tree, "turn": "waiting"}), "needs input")
        self.assertEqual(status({**tree, "turn": None}), "open")
        self.assertEqual(status({**tree, "session": False}), "no session")
        self.assertEqual(status({**tree, "activity": "checking"}), "checking")
        self.assertEqual(status({**tree, "activity": "waiting to land"}), "waiting to land")
        self.assertEqual(status({**tree, "missing": True, "activity": "landing"}), "missing")

    def test_the_board_has_a_row_per_worktree_and_recent_events(self):
        now = time.time()
        lines = tail_worktrees.frame(board(now), deque([("17:00:00", "main", "landed abc1234 Add a")]),
                                     now, (100, 20), False, 2)
        clock = time.strftime("%H:%M:%S", time.localtime(now))
        self.assertEqual(lines, [
            f"Worktrees · main d8f536c · {clock} · every 2s · Ctrl-C quits",
            "",
            "Task                  Status           To land  Uncommitted  Last change  Time spent",
            "Fix the sign-in bug…  working          1        2            1m ago       1h 02m 00s",
            "other-session         no session       –        –            –            –",
            "",
            "Recent",
            "17:00:00  main                  landed abc1234 Add a",
        ])

    def test_the_board_fits_the_terminal_and_colours_the_status(self):
        now = time.time()
        lines = tail_worktrees.frame(board(now), deque([("17:00:00", "Fix the sign-in bug…", "editing a.txt")] * 50), now, (40, 12), True, 2)
        self.assertEqual(len(lines), 12)
        plain = [re.sub(r"\x1b\[[\d;]*m", "", line) for line in lines]
        self.assertTrue(all(len(line) <= 40 for line in plain))
        self.assertIn("\x1b[32mworking\x1b[0m", lines[3])
        self.assertEqual(plain[-1], "17:00:00  Fix the sign-in bug…  editing")

    def test_the_board_says_when_there_is_nothing_to_show(self):
        lines = tail_worktrees.frame({"main": None, "trees": {}}, None, time.time(), (80, 24), False, None)
        self.assertEqual(lines[2:], ["No worktrees yet."])
        lines = tail_worktrees.frame({"main": None, "trees": {}}, deque(), time.time(), (80, 24), False, 2)
        self.assertEqual(lines[2:], ["No worktrees yet.", "", "Recent", "Nothing yet"])

    def test_processes_are_matched_to_the_worktree_they_run_in(self):
        tree = self.repos.worktree("task")
        listing = ("  101 /Library/Frameworks/Python.framework/Versions/3.12/Resources/Python.app/Contents/MacOS/Python scripts/land.py\n"
                   "  102 /bin/bash scripts/check-summary.sh --changed\n"
                   "  103 python3 scripts/land_test.py\n"
                   "  104 vim scripts/land.py\n"
                   "  105 grep foo check.sh\n"
                   "  106 cat ./check.sh\n"
                   "  107 /Users/someone/.local/bin/claude --resume\n")
        cwds = "".join(f"p{pid}\nfcwd\nn{tree}\n" for pid in range(101, 108))
        asked = []
        busy = tail_worktrees.match_processes(listing, lambda pids: asked.extend(pids) or cwds, [tree])
        self.assertEqual(busy, {tree: {"land", "check", "session"}})
        self.assertEqual(asked, ["101", "102", "107"])

    def test_a_script_counts_when_run_directly_or_through_an_interpreter(self):
        self.assertEqual(tail_worktrees.script("./check.sh"), "check")
        self.assertEqual(tail_worktrees.script("python3 -u scripts/land.py --skip-check"), "land")
        self.assertIsNone(tail_worktrees.script("bash -c echo"))
        self.assertIsNone(tail_worktrees.script("less scripts/land.py"))
        self.assertEqual(tail_worktrees.script("node /opt/homebrew/bin/claude"), "session")


def board(now):
    task = {"branch": "worktree-task", "dirty": {"a.txt", "b.txt"}, "commits": [("abc1234", "Add a")],
            "activity": None, "session": True, "turn": "working", "title": "Fix the sign-in bug on mobile", "changed": now - 75,
            "spent": 3690, "started": now - 30}
    other = {"branch": "worktree-other-session", "dirty": set(), "commits": [], "activity": None,
             "session": False, "turn": None, "title": None, "changed": None, "spent": 0, "started": None}
    return {"main": "d8f536c0a1b2", "trees": {"task": task, "other-session": other}}


def entry(kind, said, clock):
    content = said if kind == "user" else [{"type": "tool_use", "name": said}]
    return {"type": kind, "message": {"content": content}, "timestamp": f"2026-12-10T{clock}.000Z"}


def finished_turn(milliseconds):
    return [entry("user", "Do it", "00:00:00"), {"type": "system", "subtype": "turn_duration", "durationMs": milliseconds}]


def commit_and_push(tree, name, subject):
    write(tree / name, "x\n")
    commit(tree, subject)
    git(tree, "push", "-q", "origin", "HEAD:main")


if __name__ == "__main__":
    unittest.main()
