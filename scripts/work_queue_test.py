import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

import work_queue as queue
from worktree_fixture import Repos

ROOT = Path(__file__).resolve().parent.parent


def item(title="Fix the label", score=12, **fields):
    return {"title": title, "score": score, "brief": f"Do it: {title}", **fields}


class Queue(unittest.TestCase):
    def setUp(self):
        self.common = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.common)
        self.live = {100, 200}

    def add(self, **fields):
        return queue.add(self.common, item(**fields), now=1000)

    def claim(self, worker=100, now=2000):
        return queue.claim(self.common, worker, now, alive=lambda pid: pid in self.live)

    def statuses(self):
        return [(row["id"], row["status"]) for row in queue.read(self.common)]

    def test_items_are_numbered_and_claimed_first_in_first_out(self):
        self.assertEqual((self.add(title="One"), self.add(title="Two")), (1, 2))
        first = self.claim()
        self.assertEqual((first["id"], first["status"], first["worker"]), (1, "claimed", 100))
        self.assertEqual(self.claim(worker=200)["id"], 2)
        self.assertIsNone(self.claim())

    def test_an_item_waits_for_the_items_it_comes_after(self):
        self.add(title="Base")
        self.add(title="Builds on it", after=[1])
        self.assertEqual(self.claim()["id"], 1)
        self.assertIsNone(self.claim(worker=200))
        queue.done(self.common, 1, "abc1234", now=3000)
        self.assertEqual(self.claim(worker=200)["id"], 2)

    def test_a_dropped_item_no_longer_holds_back_what_comes_after_it(self):
        self.add(title="Base")
        self.add(title="Builds on it", after=[1])
        queue.drop(self.common, 1, "not needed", now=3000)
        self.assertEqual(self.claim()["id"], 2)

    def test_a_parked_item_waits_for_its_answer_then_keeps_it(self):
        self.add()
        claimed = self.claim()
        queue.set_worktree(self.common, claimed["id"], "/w/q1-label")
        queue.park(self.common, 1, {"question": "Which label?", "options": ["Save", "Save changes"]}, now=2500)
        self.assertEqual(self.statuses(), [(1, "needs you")])
        self.assertIsNone(self.claim(worker=200))

        queue.answer(self.common, 1, "Save changes", now=3000)
        resumed = self.claim(worker=200)
        self.assertEqual(resumed["answers"], [{"question": "Which label?", "answer": "Save changes"}])
        self.assertEqual(resumed["worktree"], "/w/q1-label")
        self.assertNotIn("question", resumed)

    def test_a_dead_workers_claim_goes_back_to_the_queue_with_its_worktree(self):
        self.add()
        self.claim(worker=300)
        queue.set_worktree(self.common, 1, "/w/q1-label")
        resumed = self.claim(worker=200)
        self.assertEqual((resumed["id"], resumed["worker"], resumed["worktree"]), (1, 200, "/w/q1-label"))

    def test_a_live_workers_claim_is_kept(self):
        self.add()
        self.claim(worker=100)
        self.assertIsNone(self.claim(worker=200))

    def test_at_most_two_spec_builds_run_at_once(self):
        for title in ("Spec one", "Spec two", "Spec three"):
            self.add(title=title, score=55, spec=f"specs/{title[-3:]}.md")
        self.add(title="Small fix")
        self.live.add(300)
        self.assertEqual([self.claim(worker=w)["id"] for w in (100, 200, 300)], [1, 2, 4])

    def test_waiting_returns_once_something_can_be_claimed(self):
        polls = []

        def sleep(seconds):
            polls.append(seconds)
            if len(polls) == 2:
                self.add()

        self.assertTrue(queue.wait(self.common, hours=1, poll=30, sleep=sleep, alive=lambda pid: True))
        self.assertEqual(polls, [30, 30])

    def test_waiting_gives_up_after_its_hours(self):
        polls = []
        self.assertFalse(queue.wait(self.common, hours=1, poll=600, sleep=polls.append, alive=lambda pid: True))
        self.assertEqual(len(polls), 6)

    def test_an_item_being_built_cannot_be_dropped(self):
        self.add()
        self.claim()
        with self.assertRaisesRegex(queue.QueueError, "#1 is being built"):
            queue.drop(self.common, 1, "changed my mind", now=3000)
        queue.release(self.common, 1)
        queue.drop(self.common, 1, "changed my mind", now=3000)
        self.assertEqual(self.statuses(), [(1, "dropped")])

    def test_a_refused_change_leaves_the_file_as_it_was(self):
        self.add()
        before = queue.path(self.common).read_bytes()
        with self.assertRaises(queue.QueueError):
            queue.add(self.common, item(score=0), now=1000)
        with self.assertRaises(queue.QueueError):
            queue.done(self.common, 1, "abc1234", now=3000)
        self.assertEqual(queue.path(self.common).read_bytes(), before)

    def test_workers_claiming_at_once_each_get_a_different_item(self):
        for n in range(5):
            self.add(title=f"Item {n}")
        program = ("import sys; from pathlib import Path; import work_queue as q; "
                   "sys.exit(q.main(['claim'], Path(sys.argv[1]), worker=sys.argv[2], alive=lambda w: True))")
        claims = [subprocess.Popen([sys.executable, "-c", program, str(self.common), f"w{n}"],
                                   cwd=Path(queue.__file__).parent, stdout=subprocess.PIPE, text=True)
                  for n in range(8)]
        outputs = [claim.communicate(timeout=60)[0] for claim in claims]
        claimed = [json.loads(out)["id"] for out in outputs if out.startswith("{")]
        self.assertEqual(sorted(claimed), [1, 2, 3, 4, 5])
        self.assertEqual(sum(out.startswith("Nothing ready") for out in outputs), 3)
        self.assertEqual(sorted(row["worker"] for row in queue.read(self.common)),
                         sorted(json.loads(out)["worker"] for out in outputs if out.startswith("{")))

    def test_only_a_claimed_item_can_be_parked_or_finished(self):
        self.add()
        with self.assertRaisesRegex(queue.QueueError, "#1 is ready, not claimed"):
            queue.done(self.common, 1, "abc1234", now=3000)
        with self.assertRaisesRegex(queue.QueueError, "no item #7"):
            queue.answer(self.common, 7, "yes", now=3000)

    def test_an_item_needs_a_title_a_brief_and_a_score_from_1_to_100(self):
        for bad, message in (({"title": ""}, "title"), ({"score": 0}, "score"), ({"brief": " "}, "brief"),
                             ({"after": [9]}, "after: no item #9")):
            with self.assertRaisesRegex(queue.QueueError, message):
                queue.add(self.common, {**item(), **bad}, now=1000)

    def test_summary_counts_what_is_open(self):
        self.assertEqual(queue.summary(self.common), "")
        for title in ("One", "Two", "Three", "Four"):
            self.add(title=title)
        self.claim()
        self.claim(worker=200)
        queue.park(self.common, 2, {"question": "Which?", "options": ["A", "B"]}, now=2500)
        queue.done(self.common, 1, "abc1234", now=3000)
        self.assertEqual(queue.summary(self.common), "2 ready, 0 being built, 1 needs you")

    def test_the_cli_adds_from_json_and_claims_as_json(self):
        out = io.StringIO()
        with redirect_stdout(out):
            code = queue.main(["add"], self.common, stdin=io.StringIO(json.dumps(item(score=55, spec="specs/x.md"))))
        self.assertEqual((code, out.getvalue()), (0, "Queued #1: Fix the label (score 55, after none)\n"))

        out = io.StringIO()
        with redirect_stdout(out):
            code = queue.main(["claim"], self.common, worker=100, alive=lambda pid: True)
        self.assertEqual((code, json.loads(out.getvalue())["spec"]), (0, "specs/x.md"))

        out = io.StringIO()
        with redirect_stdout(out):
            code = queue.main(["claim"], self.common, worker=200, alive=lambda pid: True)
        self.assertEqual((code, out.getvalue()), (1, "Nothing ready: 0 ready, 1 being built, 0 need you\n"))

    def test_the_cli_reports_a_refusal_without_a_traceback(self):
        out = io.StringIO()
        with redirect_stdout(out):
            code = queue.main(["done", "4", "abc1234"], self.common)
        self.assertEqual((code, out.getvalue()), (2, "queue: no item #4\n"))


class Worker(unittest.TestCase):
    STARTED = "Thu Dec 10 12:00:00 2026"

    def table(self, rows):
        return lambda pid: rows.get(pid)

    def test_the_worker_is_the_nearest_claude_process_above_the_script_and_when_it_started(self):
        rows = {50: (40, self.STARTED, "/bin/zsh"), 40: (30, self.STARTED, "claude"), 30: (1, self.STARTED, "login")}
        self.assertEqual(queue.claude_ancestor(50, self.table(rows)), f"40@{self.STARTED}")

    def test_no_claude_above_means_no_worker(self):
        self.assertIsNone(queue.claude_ancestor(50, self.table({50: (1, self.STARTED, "/bin/zsh")})))

    def test_a_worker_is_alive_only_while_that_same_claude_process_runs(self):
        worker = f"40@{self.STARTED}"
        self.assertTrue(queue.is_alive(worker, self.table({40: (30, self.STARTED, "claude")})))
        self.assertFalse(queue.is_alive(worker, self.table({40: (30, "Fri Dec 11 09:00:00 2026", "claude")})))
        self.assertFalse(queue.is_alive(worker, self.table({40: (30, self.STARTED, "/bin/zsh")})))
        self.assertFalse(queue.is_alive(worker, self.table({})))
        self.assertFalse(queue.is_alive(None, self.table({})))

    def test_a_real_process_reads_back_as_itself(self):
        found = queue.process(os.getpid())
        self.assertEqual(found[0], os.getppid())
        self.assertRegex(found[1], r"^\w{3} \w{3} +\d+ \d\d:\d\d:\d\d \d{4}$")


class SessionStart(unittest.TestCase):
    def start(self, repos):
        return subprocess.run(["bash", str(ROOT / ".claude" / "hooks" / "session-context.sh")], capture_output=True,
                              text=True, timeout=60,
                              env={"PATH": "/usr/bin:/bin", "HOME": str(repos.root),
                                   "CLAUDE_PROJECT_DIR": str(repos.main)}).stdout

    def test_an_open_queue_is_shown_with_what_to_do_about_it(self):
        repos = Repos()
        self.addCleanup(repos.close)
        (repos.main / "scripts").mkdir(exist_ok=True)
        shutil.copy(ROOT / "scripts" / "work_queue.py", repos.main / "scripts" / "work_queue.py")
        self.assertNotIn("Work queue", self.start(repos))

        queue.add(repos.main / ".git", item(), now=1000)
        self.assertIn("- Work queue: 1 ready, 0 being built, 0 need you. Answer parked questions with the intake "
                      "skill; scripts/workers.sh starts workers.", self.start(repos))


if __name__ == "__main__":
    unittest.main()
