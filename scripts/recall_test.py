import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import recall

SESSION = "11111111-2222-3333-4444-555555555555"


def entry(kind, content, ts, **extra):
    role = "assistant" if kind == "assistant" else "user"
    return {
        "type": kind,
        "sessionId": SESSION,
        "timestamp": ts,
        "gitBranch": "main",
        "message": {"role": role, "content": content},
        **extra,
    }


def human(text, ts):
    return entry("user", text, ts, origin={"kind": "human"})


def write_lines(path, rows, mode="w"):
    with open(path, mode) as f:
        for row in rows:
            f.write(json.dumps(row) + "\n")


class Fixture(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.project = root / "projects" / "-Users-me-app"
        self.project.mkdir(parents=True)
        self.transcript = self.project / f"{SESSION}.jsonl"
        write_lines(
            self.transcript,
            [
                {"type": "ai-title", "sessionId": SESSION, "aiTitle": "Fix the WebKit flake"},
                human("Why did the nightly fail? Token wsk_AbC123dEf456GhI789jKl", "2026-12-04T10:00:00Z"),
                human("<bash-stdout>postgresql://postgres:hunter2pass@localhost/db</bash-stdout>", "2026-12-04T10:00:00Z"),
                entry(
                    "user",
                    "Base directory for this skill: /skills/commit",
                    "2026-12-04T10:00:01Z",
                    isMeta=True,
                ),
                entry(
                    "assistant",
                    [
                        {"type": "thinking", "thinking": "secret musings"},
                        {"type": "text", "text": "The test redirects to the loopback client. postgres://app:s3cretpass@db.internal/app"},
                        {
                            "type": "tool_use",
                            "id": "t1",
                            "name": "Bash",
                            "input": {"command": "gh run view 42 --log-failed", "description": "Read the failed log"},
                        },
                        {"type": "tool_use", "id": "t2", "name": "Read", "input": {"file_path": "/repo/src/app.rs"}},
                    ],
                    "2026-12-04T10:00:02Z",
                ),
                entry(
                    "user",
                    [
                        {
                            "type": "tool_result",
                            "tool_use_id": "t1",
                            "content": "start\n" + "x" * 5000 + "\nCannot find web frame for the frame id",
                            "is_error": True,
                        },
                        {"type": "tool_result", "tool_use_id": "t2", "content": "fn main() {}"},
                    ],
                    "2026-12-04T10:00:03Z",
                ),
                entry(
                    "user",
                    "Another Claude session sent a message: ...",
                    "2026-12-04T10:00:04Z",
                    isMeta=True,
                    origin={
                        "kind": "peer",
                        "name": "convention-reviewer",
                        "handbackReportText": "No must-fix items. Authorization: Bearer abcdefghijklmnopqrstuvwxyz",
                    },
                ),
                entry(
                    "user",
                    "<task-notification>done</task-notification>",
                    "2026-12-04T10:00:05Z",
                    origin={"kind": "task-notification"},
                ),
            ],
        )
        agents = self.project / SESSION / "subagents"
        agents.mkdir(parents=True)
        write_lines(
            agents / "agent-abc123.jsonl",
            [
                entry("user", "Review the uncommitted change.", "2026-12-04T10:01:00Z", isSidechain=True),
                entry("assistant", [{"type": "text", "text": "Reviewed: nothing to fix."}], "2026-12-04T10:02:00Z"),
            ],
        )
        (agents / "agent-abc123.meta.json").write_text(
            json.dumps({"agentType": "convention-reviewer", "description": "Review e2e flake fix"})
        )
        self.conn = recall.connect(root / "recall.sqlite")
        self.roots = [self.project]

    def tearDown(self):
        self.conn.close()
        self.tmp.cleanup()

    def rows(self, session=SESSION):
        return self.conn.execute(
            "SELECT seq, kind, tool, agent, text FROM entries WHERE session_id = ? ORDER BY seq", (session,)
        ).fetchall()


class Redact(unittest.TestCase):
    def test_secret_shapes_are_redacted(self):
        secrets = [
            "xoxb-1234567890-abcdefghijkl",
            "sk-ant-api03-abcdefghijklmnopqrstuv",
            "sk-proj-abcdefghijklmnopqrstuv",
            "AKIAABCDEFGHIJKLMNOP",
            "AIzaSyA1234567890abcdefghijklmnopqrstu",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJlZm9v",
            "Authorization: Basic dXNlcjpodW50ZXIy",
            "Cookie: id=abcdef123456; theme=dark",
            "SESSION_KEY=abcd1234",
            '"password": "hunter2"',
            "password=hunter2",
            "--password hunter2",
            "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0B",
            "http://localhost:3000/verify?token=abc123def456ghi",
            '"token": "abc123def456ghi"',
            "csrf_token=abc123def456ghi",
            "https://app.test/reset?code=abc123def456ghi&sig=0123456789abc",
        ]
        for secret in secrets:
            with self.subTest(secret=secret):
                redacted = recall.redact(f"before {secret} after")
                self.assertIn("[redacted", redacted)
                for part in ("abc123def4", "0123456789a", "1234567890", "abcdefghij", "ABCDEFGHIJ", "c2lnbmF0", "dXNlcjpo", "abcdef123456", "abcd1234", "hunter2", "MIIEvQ"):
                    self.assertNotIn(part, redacted)

    def test_ordinary_text_is_kept(self):
        for text in (
            "id BIGINT PRIMARY KEY",
            "token_access: TokenAccess",
            "a Bearer token",
            "the password field",
            "use crate::auth::password::{password_matches};",
            "pub const TEST_PASSWORD: &str",
            '{"code": "invalid_input", "field": "email"}',
        ):
            with self.subTest(text=text):
                self.assertEqual(recall.redact(text), text)


class Sync(Fixture):
    def test_keeps_what_was_said_and_done_but_not_thinking_or_injected_text(self):
        recall.sync(self.conn, self.roots)
        kinds = [(kind, tool) for _, kind, tool, _, _ in self.rows()]
        self.assertEqual(
            kinds,
            [("prompt", None), ("reply", None), ("tool", "Bash"), ("tool", "Read"), ("result", "Bash"), ("report", None)],
        )
        stored = " ".join(text for *_, text in self.rows())
        self.assertNotIn("secret musings", stored)
        self.assertNotIn("Base directory for this skill", stored)
        self.assertNotIn("task-notification", stored)
        self.assertNotIn("fn main", stored)

    def test_secrets_are_redacted(self):
        recall.sync(self.conn, self.roots)
        stored = " ".join(text for *_, text in self.rows())
        self.assertIn("wsk_[redacted]", stored)
        self.assertNotIn("AbC123dEf456", stored)
        self.assertIn("Bearer [redacted]", stored)
        self.assertIn("postgres://app:[redacted]@db.internal/app", stored)
        self.assertNotIn("hunter2pass", stored)

    def test_secrets_are_redacted_before_long_text_is_cut(self):
        recall.sync(self.conn, self.roots)
        call = {"type": "tool_use", "id": "t8", "name": "Bash", "input": {"command": "cat key.pem"}}
        key = "B" * 1000 + "-----BEGIN PRIVATE KEY-----\nMIIEvQSECRETBODY\n" + "A" * 2000 + "\n-----END PRIVATE KEY-----\n" + "C" * 2000
        result = {"type": "tool_result", "tool_use_id": "t8", "content": key}
        write_lines(
            self.transcript,
            [entry("assistant", [call], "2026-12-04T11:00:00Z"), entry("user", [result], "2026-12-04T11:00:01Z")],
            mode="a",
        )
        recall.sync(self.conn, self.roots)
        _, kind, _, _, text = self.rows()[-1]
        self.assertEqual(kind, "result")
        self.assertIn("[redacted key]", text)
        self.assertNotIn("SECRETBODY", text)

    def test_titles_are_redacted(self):
        write_lines(self.transcript, [{"type": "ai-title", "sessionId": SESSION, "aiTitle": "Use wsk_AbC123dEf456GhI789jKl"}], mode="a")
        recall.sync(self.conn, self.roots)
        title = self.conn.execute("SELECT title FROM sessions WHERE id = ?", (SESSION,)).fetchone()[0]
        self.assertEqual(title, "Use wsk_[redacted]")

    def test_stored_rows_are_redacted_again_when_the_patterns_change(self):
        recall.sync(self.conn, self.roots)
        self.conn.execute(
            "UPDATE entries SET text = 'leaked AKIAABCDEFGHIJKLMNOP', context = 'AKIAABCDEFGHIJKLMNOP' "
            "WHERE seq = 0 AND session_id = ?",
            (SESSION,),
        )
        self.conn.execute(
            "INSERT INTO uses (ref, session_id, command, args) VALUES ('u', ?, 'search', 'AKIAABCDEFGHIJKLMNOP')", (SESSION,)
        )
        self.conn.execute("PRAGMA user_version = 0")
        recall.sync(self.conn, self.roots)
        self.assertEqual(self.rows()[0][4], "leaked [redacted]")
        self.assertEqual(
            self.conn.execute("SELECT context FROM entries WHERE seq = 0 AND session_id = ?", (SESSION,)).fetchone(),
            ("[redacted]",),
        )
        self.assertEqual(self.conn.execute("SELECT args FROM uses WHERE ref = 'u'").fetchone(), ("[redacted]",))
        self.assertEqual(recall.search(self.conn, "AKIAABCDEFGHIJKLMNOP"), [])

    def test_a_vanished_transcript_is_skipped(self):
        (self.project / "ghost.jsonl").symlink_to(self.project / "missing.jsonl")
        self.assertEqual(recall.sync(self.conn, self.roots), 8)

    def test_a_shrunken_transcript_keeps_its_rows(self):
        recall.sync(self.conn, self.roots)
        with open(self.transcript, "r+") as f:
            f.truncate(100)
        recall.sync(self.conn, self.roots)
        self.assertEqual(len(self.rows()), 6)
        prompts = self.conn.execute("SELECT prompts FROM sessions WHERE id = ?", (SESSION,)).fetchone()[0]
        self.assertEqual(prompts, 1)

    def test_a_locked_database_skips_the_refresh(self):
        other = recall.connect(Path(self.tmp.name) / "recall.sqlite")
        other.execute("BEGIN IMMEDIATE")
        try:
            self.assertIsNone(recall.refresh(self.conn, self.roots))
        finally:
            other.execute("ROLLBACK")
            other.close()

    def test_commands_that_only_mention_this_script_are_stored(self):
        recall.sync(self.conn, self.roots)
        commands = [
            "head -1 scripts/recall.py",
            """echo '{"command":"scripts/recall.py search x"}' | .claude/hooks/agent-boundary.sh spec-builder""",
            "python3 - <<'EOF'\nprint('`scripts/recall.py search <words>`')\nEOF",
            "python3 - <<'EOF'\ncommands = ['cd /repo && scripts/recall.py search x']\nEOF",
        ]
        for n, command in enumerate(commands):
            call = {"type": "tool_use", "id": f"m{n}", "name": "Bash", "input": {"command": command}}
            result = {"type": "tool_result", "tool_use_id": f"m{n}", "content": "output"}
            write_lines(
                self.transcript,
                [entry("assistant", [call], "2026-12-04T11:00:00Z"), entry("user", [result], "2026-12-04T11:00:01Z")],
                mode="a",
            )
            with self.subTest(command=command):
                self.assertEqual(recall.sync(self.conn, self.roots), 2)

    def test_invocations_of_this_script_are_recognised(self):
        for command in (
            "cd /repo && scripts/recall.py search x",
            "python3 scripts/recall.py --no-sync search x | head",
            "time ./scripts/recall.py why card.rs:1",
            "cat <<EOF && scripts/recall.py search x\nbody\nEOF",
            "if true; then scripts/recall.py search x; fi",
            'grep a <<<"$y"; scripts/recall.py search x',
        ):
            with self.subTest(command=command):
                self.assertTrue(recall.searches_recall("Bash", {"command": command}))
        self.assertFalse(recall.searches_recall("Bash", {"command": "cat <<-EOF\n\tscripts/recall.py search x\n\tEOF"}))

    def test_output_of_other_recall_commands_is_not_stored_across_syncs(self):
        recall.sync(self.conn, self.roots)
        call = {"type": "tool_use", "id": "s1", "name": "Bash", "input": {"command": "scripts/recall.py stats"}}
        result = {"type": "tool_result", "tool_use_id": "s1", "content": "prompt 714"}
        write_lines(self.transcript, [entry("assistant", [call], "2026-12-04T11:00:00Z")], mode="a")
        recall.sync(self.conn, self.roots)
        write_lines(self.transcript, [entry("user", [result], "2026-12-04T11:00:01Z")], mode="a")
        self.assertEqual(recall.sync(self.conn, self.roots), 0)

    def test_long_results_keep_their_start_and_end(self):
        recall.sync(self.conn, self.roots)
        result = next(text for _, kind, _, _, text in self.rows() if kind == "result")
        self.assertTrue(result.startswith("[error]\nstart"))
        self.assertTrue(result.endswith("Cannot find web frame for the frame id"))
        self.assertLess(len(result), 2500)

    def test_tool_calls_say_what_was_run(self):
        recall.sync(self.conn, self.roots)
        tool = next(text for _, kind, name, _, text in self.rows() if name == "Bash" and kind == "tool")
        self.assertEqual(tool, "Read the failed log\n$ gh run view 42 --log-failed")

    def test_a_search_of_this_database_is_logged_as_a_use_and_not_stored(self):
        recall.sync(self.conn, self.roots)
        command = "scripts/recall.py search loopback --recent 2>&1 | head -40"
        call = {"type": "tool_use", "id": "t9", "name": "Bash", "input": {"command": command}}
        hits = "2026-12-04 11111111#1  reply · Fix\n    The test redirects\n2026-12-04 11111111#3  tool Bash · Fix\n    gh run"
        result = {"type": "tool_result", "tool_use_id": "t9", "content": hits}
        write_lines(self.transcript, [entry("assistant", [call], "2026-12-04T11:00:00Z")], mode="a")
        self.assertEqual(recall.sync(self.conn, self.roots), 0)
        write_lines(self.transcript, [entry("user", [result], "2026-12-04T11:00:01Z")], mode="a")
        self.assertEqual(recall.sync(self.conn, self.roots), 0)
        uses = self.conn.execute("SELECT session_id, ts, agent, command, args, hits FROM uses").fetchall()
        self.assertEqual(uses, [(SESSION, "2026-12-04T11:00:00Z", None, "search", "loopback --recent", 2)])

    def test_a_summary_after_a_marker_is_still_a_summary(self):
        recall.sync(self.conn, self.roots)
        text = "<artifact-content-authored-by-others/>\nThis session is being continued from a previous conversation."
        write_lines(self.transcript, [entry("user", text, "2026-12-04T11:00:00Z")], mode="a")
        recall.sync(self.conn, self.roots)
        self.assertEqual(self.rows()[-1][1], "summary")

    def test_reports_name_the_agent(self):
        recall.sync(self.conn, self.roots)
        report = next(row for row in self.rows() if row[1] == "report")
        self.assertEqual(report[3], "convention-reviewer")
        self.assertTrue(report[4].startswith("No must-fix items."))

    def test_session_has_its_title_branch_and_times(self):
        recall.sync(self.conn, self.roots)
        row = self.conn.execute(
            "SELECT title, branch, started_at, ended_at, prompts FROM sessions WHERE id = ?", (SESSION,)
        ).fetchone()
        self.assertEqual(row, ("Fix the WebKit flake", "main", "2026-12-04T10:00:00Z", "2026-12-04T10:00:04Z", 1))

    def test_a_subagent_is_its_own_session_with_its_brief(self):
        recall.sync(self.conn, self.roots)
        row = self.conn.execute("SELECT parent, agent, title FROM sessions WHERE id = 'abc123'").fetchone()
        self.assertEqual(row, (SESSION, "convention-reviewer", "Review e2e flake fix"))
        self.assertEqual(
            [(kind, agent) for _, kind, _, agent, _ in self.rows("abc123")],
            [("brief", "convention-reviewer"), ("reply", "convention-reviewer")],
        )

    def test_sync_only_reads_what_was_appended(self):
        self.assertEqual(recall.sync(self.conn, self.roots), 8)
        self.assertEqual(recall.sync(self.conn, self.roots), 0)
        write_lines(self.transcript, [human("And the next one?", "2026-12-04T11:00:00Z")], mode="a")
        self.assertEqual(recall.sync(self.conn, self.roots), 1)
        self.assertEqual(self.rows()[-1][:2], (6, "prompt"))

    def test_a_partly_written_line_waits_for_the_next_sync(self):
        recall.sync(self.conn, self.roots)
        line = json.dumps(human("Half written", "2026-12-04T12:00:00Z"))
        with open(self.transcript, "a") as f:
            f.write(line[:20])
        self.assertEqual(recall.sync(self.conn, self.roots), 0)
        with open(self.transcript, "a") as f:
            f.write(line[20:] + "\n")
        self.assertEqual(recall.sync(self.conn, self.roots), 1)

    def test_rows_survive_the_transcript_being_deleted(self):
        recall.sync(self.conn, self.roots)
        self.transcript.unlink()
        recall.sync(self.conn, self.roots)
        self.assertEqual(len(self.rows()), 6)


class Conversation(Fixture):
    def test_a_prompt_keeps_the_end_of_the_reply_it_answers(self):
        recall.sync(self.conn, self.roots)
        write_lines(self.transcript, [human("Discard it for now", "2026-12-04T11:00:00Z")], mode="a")
        recall.sync(self.conn, self.roots)
        first, last = self.conn.execute(
            "SELECT context FROM entries WHERE kind = 'prompt' AND session_id = ? ORDER BY seq", (SESSION,)
        ).fetchall()
        self.assertIsNone(first[0])
        self.assertEqual(last[0], "The test redirects to the loopback client. postgres://app:[redacted]@db.internal/app")

    def test_a_prompt_is_found_by_what_it_answered(self):
        recall.sync(self.conn, self.roots)
        write_lines(self.transcript, [human("Discard it for now", "2026-12-04T11:00:00Z")], mode="a")
        recall.sync(self.conn, self.roots)
        hits = recall.search(self.conn, "loopback", kinds=["prompt"])
        self.assertEqual([hit.context[:8] for hit in hits], ["The test"])

    def test_answers_to_questions_are_kept_as_answers(self):
        recall.sync(self.conn, self.roots)
        ask = {"type": "tool_use", "id": "q1", "name": "AskUserQuestion", "input": {"questions": []}}
        answer = {"type": "tool_result", "tool_use_id": "q1", "content": 'Your questions have been answered: "Name?"="Plan"'}
        write_lines(
            self.transcript,
            [entry("assistant", [ask], "2026-12-04T11:00:00Z"), entry("user", [answer], "2026-12-04T11:00:01Z")],
            mode="a",
        )
        recall.sync(self.conn, self.roots)
        self.assertEqual(self.rows()[-1][1:3], ("answer", "AskUserQuestion"))

    def test_search_skips_tool_output_unless_asked(self):
        recall.sync(self.conn, self.roots)
        self.assertEqual(recall.search(self.conn, "web frame"), [])
        self.assertEqual([hit.kind for hit in recall.search(self.conn, "web frame", kinds=recall.KINDS)], ["result"])


class Usage(Fixture):
    def use(self, path, ref, command, output, ts):
        call = {"type": "tool_use", "id": ref, "name": "Bash", "input": {"command": command}}
        result = {"type": "tool_result", "tool_use_id": ref, "content": output}
        write_lines(path, [entry("assistant", [call], ts), entry("user", [result], ts)], mode="a")

    def test_sums_up_who_used_it_and_what_found_nothing(self):
        agent = self.project / SESSION / "subagents" / "agent-abc123.jsonl"
        self.use(self.transcript, "u1", "scripts/recall.py search loopback", "2026-12-04 11111111#1  reply · x\n    y", "2026-12-04T11:00:00Z")
        self.use(agent, "u2", "scripts/recall.py search zebra", "No matches.", "2026-12-04T11:05:00Z")
        self.use(agent, "u3", "scripts/recall.py why card.rs:1", "9ccd5ac 2026-12-04 Show Off\n    session 11111111", "2026-12-04T11:06:00Z")
        self.use(self.transcript, "u4", "scripts/recall.py sync", "12 new entries", "2026-12-04T11:07:00Z")
        self.use(self.transcript, "u5", "scripts/recall.py sql 'SELECT secret'", "x", "2026-12-04T10:00:00Z")
        self.use(self.transcript, "u6", "scripts/recall.py search loopback >/dev/null", "", "2026-12-04T09:00:00Z")
        recall.sync(self.conn, self.roots)
        summary = recall.usage(self.conn, since="2026-12-01")
        self.assertEqual((summary.uses, summary.sessions), (5, 2))
        self.assertEqual(summary.by_agent, {"main": 3, "convention-reviewer": 2})
        self.assertEqual(summary.by_command, {"search": 3, "why": 1, "sql": 1})
        self.assertEqual((summary.searches, summary.empty), (3, 1))
        self.assertEqual([use.args for use in summary.recent], ["card.rs:1", "zebra", "loopback", None, "loopback"])

    def test_counts_replies_that_recall_shaped(self):
        replies = [
            "Kept Plan.\nRecall: on Dec 5 you chose Plan as the common term (1aa47fad#150).",
            "Done.\n**Recall:** you deferred this on Nov 24 (479318f8#1468).",
            "The skill adds a `Recall:` line when history shaped an answer.",
        ]
        write_lines(
            self.transcript,
            [entry("assistant", [{"type": "text", "text": text}], "2026-12-04T11:00:00Z") for text in replies],
            mode="a",
        )
        recall.sync(self.conn, self.roots)
        self.assertEqual(recall.usage(self.conn, since="2026-12-01").recalled, 2)

    def test_counts_nothing_before_the_window(self):
        self.use(self.transcript, "u1", "scripts/recall.py search loopback", "No matches.", "2026-12-04T11:00:00Z")
        recall.sync(self.conn, self.roots)
        self.assertEqual(recall.usage(self.conn, since="2026-12-05").uses, 0)


def git(repo, *args, date=None):
    env = {**os.environ, "GIT_AUTHOR_DATE": date or "", "GIT_COMMITTER_DATE": date or ""}
    if not date:
        del env["GIT_AUTHOR_DATE"], env["GIT_COMMITTER_DATE"]
    out = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, check=True, env=env)
    return out.stdout.strip()


class Why(Fixture):
    def setUp(self):
        super().setUp()
        self.repo = Path(self.tmp.name) / "repo"
        self.repo.mkdir()
        git(self.repo, "init", "-q")
        git(self.repo, "config", "user.email", "dev@example.com")
        git(self.repo, "config", "user.name", "Dev")
        (self.repo / "card.rs").write_text("let state = \"Off\";\n")
        git(self.repo, "add", "card.rs")

    def commit(self, subject, date):
        git(self.repo, "commit", "-q", "-m", subject, date=date)

    def test_finds_the_session_that_ran_the_commit_command(self):
        command = "git commit -F - <<'EOF'\nShow Off on the card\nEOF"
        call = {"type": "tool_use", "id": "c1", "name": "Bash", "input": {"command": command}}
        write_lines(self.transcript, [entry("assistant", [call], "2026-12-04T10:30:00Z")], mode="a")
        recall.sync(self.conn, self.roots)
        self.commit("Show Off on the card", "2026-12-20T09:00:00Z")
        traces = recall.why(self.conn, self.repo, "card.rs:1")
        self.assertEqual([(t.subject, t.session_id, t.matched_by) for t in traces], [("Show Off on the card", SESSION, "commit message")])
        self.assertEqual([row.text[:7] for row in traces[0].prompts], ["Why did"])

    def test_shows_only_the_prompts_since_the_previous_commit(self):
        first = {"type": "tool_use", "id": "c1", "name": "Bash", "input": {"command": "git commit -m 'Rename the page'"}}
        second = {"type": "tool_use", "id": "c2", "name": "Bash", "input": {"command": "git commit -m 'Show Off on the card'"}}
        write_lines(
            self.transcript,
            [
                entry("assistant", [first], "2026-12-04T10:30:00Z"),
                human("Make the badge say Off", "2026-12-04T10:40:00Z"),
                entry("assistant", [second], "2026-12-04T10:50:00Z"),
            ],
            mode="a",
        )
        recall.sync(self.conn, self.roots)
        self.commit("Show Off on the card", "2026-12-04T10:50:00Z")
        traces = recall.why(self.conn, self.repo, "card.rs:1")
        self.assertEqual([row.text for row in traces[0].prompts], ["Make the badge say Off"])

    def test_falls_back_to_the_session_running_at_commit_time(self):
        recall.sync(self.conn, self.roots)
        self.commit("Something else", "2026-12-04T10:00:03Z")
        traces = recall.why(self.conn, self.repo, "card.rs")
        self.assertEqual([(t.session_id, t.matched_by) for t in traces], [(SESSION, "time")])

    def test_a_time_match_shows_only_the_prompts_of_the_last_two_hours(self):
        write_lines(
            self.transcript,
            [human("Add the passkeys card", "2026-12-04T13:00:00Z"), human("Thanks", "2026-12-04T15:00:00Z")],
            mode="a",
        )
        recall.sync(self.conn, self.roots)
        self.commit("Something else", "2026-12-04T14:00:00Z")
        traces = recall.why(self.conn, self.repo, "card.rs")
        self.assertEqual([row.text for row in traces[0].prompts], ["Add the passkeys card"])

    def test_a_commit_outside_any_session_says_so(self):
        recall.sync(self.conn, self.roots)
        self.commit("Before transcripts", "2026-10-01T10:00:00Z")
        traces = recall.why(self.conn, self.repo, "card.rs:1")
        self.assertEqual([(t.subject, t.session_id) for t in traces], [("Before transcripts", None)])


class Search(Fixture):
    def setUp(self):
        super().setUp()
        recall.sync(self.conn, self.roots)

    def test_finds_words_in_any_form(self):
        hits = recall.search(self.conn, "redirect loopback")
        self.assertEqual([(hit.session_id, hit.seq, hit.kind) for hit in hits], [(SESSION, 1, "reply")])
        self.assertIn("[redirects]", hits[0].snippet)

    def test_punctuation_in_a_query_is_just_text(self):
        hits = recall.search(self.conn, 'page.goto: "frame id"', kinds=recall.KINDS)
        self.assertEqual([hit.kind for hit in hits], [])
        hits = recall.search(self.conn, '"web frame" (frame-id)', kinds=recall.KINDS)
        self.assertEqual([hit.kind for hit in hits], ["result"])

    def test_any_word_finds_entries_missing_some_words(self):
        self.assertEqual(recall.search(self.conn, "loopback zebra"), [])
        hits = recall.search(self.conn, "loopback zebra", any_word=True)
        self.assertEqual([hit.kind for hit in hits], ["reply"])

    def test_filters_by_kind(self):
        hits = recall.search(self.conn, "review OR nightly OR loopback", kinds=["prompt", "brief"], raw=True)
        self.assertEqual(sorted(hit.kind for hit in hits), ["brief", "prompt"])

    def test_reads_a_window_around_an_entry(self):
        rows = recall.window(self.conn, SESSION[:8], seq=3, before=1, after=1)
        self.assertEqual([(row.seq, row.kind) for row in rows], [(2, "tool"), (3, "tool"), (4, "result")])

    def test_an_unknown_session_prefix_is_an_error(self):
        with self.assertRaises(recall.RecallError):
            recall.window(self.conn, "zzzz")
        with self.assertRaises(recall.RecallError):
            recall.window(self.conn, "%")

    def test_raw_sql_only_reads(self):
        conn = recall.read_only(Path(self.tmp.name) / "recall.sqlite")
        other = str(Path(self.tmp.name) / "other.sqlite")
        try:
            self.assertEqual(conn.execute("SELECT COUNT(*) FROM entries_fts WHERE entries_fts MATCH 'loopback'").fetchone(), (1,))
            for statement in (f"ATTACH DATABASE '{other}' AS other", f"VACUUM INTO '{other}'", "PRAGMA journal_mode = DELETE"):
                with self.subTest(statement=statement), self.assertRaises(sqlite3.DatabaseError):
                    conn.execute(statement)
        finally:
            conn.close()

    def test_a_bad_read_target_is_an_error(self):
        self.assertEqual(recall.parse_target("1aa47fad#12"), ("1aa47fad", 12))
        self.assertEqual(recall.parse_target("1aa47fad"), ("1aa47fad", None))
        with self.assertRaises(recall.RecallError):
            recall.parse_target("1aa47fad#x")


HOOK = Path(__file__).resolve().parent.parent / ".claude" / "hooks" / "agent-boundary.sh"
MAIN = "/Users/me/app"
WORKTREE = "/Users/me/app/.claude/worktrees/build-x"


class Boundary(unittest.TestCase):
    def verdict(self, role, tool, **tool_input):
        payload = json.dumps({"tool_name": tool, "tool_input": tool_input})
        env = {**os.environ, "CLAUDE_PROJECT_DIR": WORKTREE}
        run = subprocess.run([str(HOOK), role], input=payload, capture_output=True, text=True, env=env)
        return "blocked" if run.returncode == 2 else "allowed"

    def test_isolated_agents_cannot_reach_past_sessions(self):
        for role in ("scenario-writer", "spec-builder", "explorer"):
            for tool, tool_input in (
                ("Bash", {"command": "scripts/recall.py search confirmation modal"}),
                ("Bash", {"command": "sqlite3 /Users/me/app/.recall/sessions.sqlite .dump"}),
                ("Bash", {"command": "grep -r modal ~/.claude/projects e2e/"}),
                ("Read", {"file_path": f"{MAIN}/.recall/sessions.sqlite"}),
                ("Read", {"file_path": "/Users/me/.claude/projects/-Users-me-app/1.jsonl"}),
                ("Grep", {"pattern": "modal", "path": f"{MAIN}/.recall"}),
            ):
                with self.subTest(role=role, tool=tool, tool_input=tool_input):
                    self.assertEqual(self.verdict(role, tool, **tool_input), "blocked")

    def test_their_ordinary_work_is_still_allowed(self):
        self.assertEqual(self.verdict("scenario-writer", "Bash", command="cd e2e && npx playwright test scenarios/plan.spec.ts"), "allowed")
        self.assertEqual(self.verdict("scenario-writer", "Read", file_path=f"{WORKTREE}/specs/plan.md"), "allowed")
        self.assertEqual(self.verdict("spec-builder", "Bash", command="cargo test billing"), "allowed")
        self.assertEqual(self.verdict("spec-builder", "Bash", command="python3 scripts/recall_test.py"), "allowed")

    def test_their_existing_limits_still_hold(self):
        self.assertEqual(self.verdict("scenario-writer", "Read", file_path=f"{WORKTREE}/src/main.rs"), "blocked")
        self.assertEqual(self.verdict("spec-builder", "Read", file_path=f"{WORKTREE}/e2e/scenarios/plan.spec.ts"), "blocked")

    def test_other_agents_may_use_it(self):
        self.assertEqual(self.verdict("convention-reviewer", "Bash", command="scripts/recall.py search modal"), "allowed")


class Roots(unittest.TestCase):
    def test_finds_the_project_and_its_worktrees_but_not_similar_names(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            names = ("-Users-me-app", "-Users-me-app--claude-skills", "-Users-me-app--claude-worktrees-x", "-Users-me-app2")
            for name in (*names, "-Users-me-app-admin", "-Users-me"):
                (base / name).mkdir()
            roots = recall.default_roots(Path("/Users/me/app"), base)
            self.assertEqual([root.name for root in roots], [n for n in names if n != "-Users-me-app2"])


if __name__ == "__main__":
    unittest.main()
