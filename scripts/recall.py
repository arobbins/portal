#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
import os
import re
import sqlite3
import subprocess
import sys
from collections import Counter
from dataclasses import dataclass, field
from datetime import datetime, timedelta, timezone
from pathlib import Path

SCHEMA = """
CREATE TABLE IF NOT EXISTS files (
  path TEXT PRIMARY KEY, session_id TEXT NOT NULL, offset INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS uses (
  ref TEXT PRIMARY KEY, session_id TEXT NOT NULL, ts TEXT, agent TEXT,
  command TEXT NOT NULL, args TEXT, hits INTEGER
);
CREATE TABLE IF NOT EXISTS sessions (
  id TEXT PRIMARY KEY, parent TEXT, agent TEXT, title TEXT, branch TEXT,
  started_at TEXT, ended_at TEXT, prompts INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS entries (
  id INTEGER PRIMARY KEY, session_id TEXT NOT NULL, seq INTEGER NOT NULL, ts TEXT,
  kind TEXT NOT NULL, tool TEXT, agent TEXT, ref TEXT, text TEXT NOT NULL, context TEXT,
  UNIQUE (session_id, seq)
);
CREATE INDEX IF NOT EXISTS entries_ref ON entries (ref);
CREATE INDEX IF NOT EXISTS entries_ts ON entries (ts);
CREATE VIRTUAL TABLE IF NOT EXISTS entries_fts USING fts5 (
  text, context, content='entries', content_rowid='id', tokenize='porter unicode61'
);
CREATE TRIGGER IF NOT EXISTS entries_ai AFTER INSERT ON entries BEGIN
  INSERT INTO entries_fts (rowid, text, context) VALUES (new.id, new.text, new.context);
END;
CREATE TRIGGER IF NOT EXISTS entries_ad AFTER DELETE ON entries BEGIN
  INSERT INTO entries_fts (entries_fts, rowid, text, context) VALUES ('delete', old.id, old.text, old.context);
END;
CREATE TRIGGER IF NOT EXISTS entries_au AFTER UPDATE OF text, context ON entries BEGIN
  INSERT INTO entries_fts (entries_fts, rowid, text, context) VALUES ('delete', old.id, old.text, old.context);
  INSERT INTO entries_fts (rowid, text, context) VALUES (new.id, new.text, new.context);
END;
"""
CONTEXT_LIMIT = 800
TIME_MATCH_WINDOW = timedelta(hours=2)

CONVERSATION = ("prompt", "answer", "reply", "report", "brief", "summary")
KINDS = (*CONVERSATION, "tool", "result")
ASK = "AskUserQuestion"
RECALL = "recall"
SKIPPED_RESULTS = {RECALL, "Read", "Write", "Edit", "MultiEdit", "NotebookEdit", "Skill", "ToolSearch", "TodoWrite", "Glob"}
INJECTED = (
    "<task-notification",
    "<local-command",
    "<command-",
    "<bash-",
    "<system-reminder",
    "Another Claude session sent a message",
    "[Request interrupted",
    "Caveat:",
)
WANTED = re.compile(rb'"type":\s*"(user|assistant|ai-title)"')
RESULT_LIMIT, RESULT_HEAD, RESULT_TAIL = 2000, 1200, 600
SUMMARY_LIMIT = 20000
REDACTION_VERSION = 2
SECRETS = [
    (re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----(?:.*?-----END [A-Z ]*PRIVATE KEY-----|.*)", re.S), "[redacted key]"),
    (re.compile(r"\b(wsk|wsa|wsr|wsc|whsec|ghp|gho|ghs|ghu|github_pat)_[A-Za-z0-9_]{12,}"), r"\1_[redacted]"),
    (re.compile(r"\b(xox[abpr])-[A-Za-z0-9-]{10,}"), r"\1-[redacted]"),
    (re.compile(r"\b(sk|rk)_(live|test)_[A-Za-z0-9]{8,}"), r"\1_\2_[redacted]"),
    (re.compile(r"\bsk-[A-Za-z0-9_-]{20,}"), "sk-[redacted]"),
    (re.compile(r"\bAKIA[0-9A-Z]{16}\b"), "[redacted]"),
    (re.compile(r"\bAIza[0-9A-Za-z_-]{30,}"), "[redacted]"),
    (re.compile(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}"), "[redacted jwt]"),
    (re.compile(r"\b([a-z][a-z0-9+.-]*://[^:/\s@]+:)[^@\s/]+@"), r"\1[redacted]@"),
    (re.compile(r"(?i)\b(bearer\s+)[A-Za-z0-9._~+/=-]{16,}"), r"\1[redacted]"),
    (re.compile(r"(?i)\b(authorization:\s*basic\s+)\S+"), r"\1[redacted]"),
    (re.compile(r"(?i)\b((?:set-)?cookie:\s*)[^\n]+"), r"\1[redacted]"),
    (re.compile(r"\b([A-Z][A-Z0-9_]*(?:SECRET|TOKEN|PASSWORD|PASSWD|KEY)[A-Z0-9_]*\s*(?:=|:(?!:))\s*[\"']?)[^\s\"'&<{(:][^\s\"']{3,}"), r"\1[redacted]"),
    (
        re.compile(
            r"(?i)([\"']?\b(?:password|passwd|secret|client_secret|api_?key|\w*token)[\"']?\s*(?:=|:(?!:))\s*[\"']?)"
            r"[^\s\"',;}&<{(:][^\s\"',;}]{3,}"
        ),
        r"\1[redacted]",
    ),
    (re.compile(r"(?i)(--(?:password|passwd|secret|token|api-key)[\s=]+)\S+"), r"\1[redacted]"),
    (re.compile(r"(?i)([?&](?:code|sig|signature|key|token)=)[^&\s#\"']{4,}"), r"\1[redacted]"),
]
RECALL_COMMAND = re.compile(
    r"(?:^|[;&|(!]\s*|\{\s+|\$\(\s*|\b(?:then|do|else)\s+)(?:\w+=\S*\s+)*(?:(?:time|nice(?:\s+-n\s*-?\d+)?|python3?)\s+)*"
    r"[\w./\"'$~-]*recall\.py\s+(?:--no-sync\s+)?(sync|search|read|sessions|sql|stats|why|usage)\b([^\n]*)",
    re.M,
)
LOOKUPS = ("search", "read", "why", "sessions", "sql")
HEREDOC = re.compile(r"(?<!<)<<-?(?!<)\s*['\"]?(\w+)['\"]?([^\n]*)\n.*?\n\t*\1(?=\s|$)", re.S)
RECALL_LINE = re.compile(r"^(?:\*\*)?Recall:", re.M)
HIT_LINE = re.compile(r"^(?:\d{4}-\d{2}-\d{2} \S+#\d+ |[0-9a-f]{7,12} \d{4}-\d{2}-\d{2} )", re.M)


class RecallError(Exception):
    pass


@dataclass
class Hit:
    session_id: str
    seq: int
    ts: str
    kind: str
    tool: str | None
    agent: str | None
    title: str | None
    snippet: str
    text: str
    context: str | None


@dataclass
class Row:
    session_id: str
    seq: int
    ts: str
    kind: str
    tool: str | None
    agent: str | None
    text: str
    context: str | None = None


@dataclass
class Use:
    ts: str
    session_id: str
    agent: str
    command: str
    args: str
    hits: int | None


@dataclass
class Usage:
    uses: int
    sessions: int
    by_agent: dict
    by_command: dict
    searches: int
    empty: int
    recalled: int
    recent: list


@dataclass
class Trace:
    sha: str
    date: str
    subject: str
    session_id: str | None = None
    title: str | None = None
    matched_by: str | None = None
    prompts: list = field(default_factory=list)


def connect(path: Path) -> sqlite3.Connection:
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    conn = sqlite3.connect(path, timeout=30, isolation_level=None)
    conn.execute("PRAGMA journal_mode = WAL")
    conn.executescript(SCHEMA)
    os.chmod(path, 0o600)
    return conn


def redact(text: str) -> str:
    for pattern, replacement in SECRETS:
        text = pattern.sub(replacement, text)
    return text


def flatten(content) -> str:
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(b.get("text", "") for b in content if isinstance(b, dict) and b.get("type") == "text")
    return ""


def trim(text: str) -> str:
    if len(text) <= RESULT_LIMIT:
        return text
    return f"{text[:RESULT_HEAD]}\n…\n{text[-RESULT_TAIL:]}"


def describe_tool(name: str, data) -> str:
    data = data if isinstance(data, dict) else {}
    if name == "Bash":
        return "\n".join(p for p in (data.get("description"), f"$ {data.get('command', '')}") if p)
    if "file_path" in data:
        return str(data["file_path"])
    if name in ("Agent", "Task"):
        return f"{data.get('subagent_type', 'agent')}: {data.get('description', '')}\n{data.get('prompt', '')}".strip()
    if name == "Skill":
        return " ".join(str(v) for v in (data.get("skill"), data.get("args")) if v)
    if name in ("Grep", "Glob"):
        return " ".join(str(v) for v in (data.get("pattern"), data.get("path")) if v)
    if name == "WebFetch":
        return f"{data.get('url', '')}\n{data.get('prompt', '')}".strip()
    return redact(json.dumps(data, ensure_ascii=False))[:600]


def user_kind(event: dict, text: str, subagent: bool) -> str | None:
    origin = (event.get("origin") or {}).get("kind")
    if origin == "peer":
        return "report"
    if event.get("isMeta") or origin == "task-notification":
        return None
    stripped = text.lstrip()
    if "This session is being continued from a previous conversation" in stripped[:400]:
        return "summary"
    if not stripped or stripped.startswith(INJECTED):
        return None
    if subagent:
        return "brief"
    return "prompt" if origin in (None, "human") else None


def tool_name(conn: sqlite3.Connection, tools: dict, ref: str | None) -> str | None:
    if ref in tools:
        return tools[ref]
    if conn.execute("SELECT 1 FROM uses WHERE ref = ?", (ref,)).fetchone():
        return RECALL
    row = conn.execute("SELECT tool FROM entries WHERE ref = ? AND kind = 'tool'", (ref,)).fetchone()
    return row[0] if row else None


def recall_command(command: str):
    return RECALL_COMMAND.search(HEREDOC.sub(lambda heredoc: heredoc.group(2), command))


def searches_recall(name: str, data) -> bool:
    return name == "Bash" and isinstance(data, dict) and bool(recall_command(str(data.get("command", ""))))


def log_use(conn, ref: str, session_id: str, agent, ts, command: str) -> None:
    match = recall_command(command)
    args = None if match.group(1) not in LOOKUPS or match.group(1) == "sql" else re.split(r"\s*(?:\||;|&&|\d?>)", match.group(2), maxsplit=1)[0].strip()
    conn.execute(
        "INSERT OR IGNORE INTO uses (ref, session_id, ts, agent, command, args) VALUES (?, ?, ?, ?, ?, ?)",
        (ref, session_id, ts, agent, match.group(1), args and redact(args)),
    )


def assistant_entries(conn, event: dict, content, tools: dict, session_id: str, agent):
    for block in content if isinstance(content, list) else []:
        kind = block.get("type")
        if kind == "text" and block.get("text", "").strip():
            yield "reply", None, None, None, block["text"]
        elif kind == "tool_use" and searches_recall(block.get("name"), block.get("input")):
            tools[block.get("id")] = RECALL
            log_use(conn, block.get("id"), session_id, agent, event.get("timestamp"), block["input"]["command"])
        elif kind == "tool_use":
            tools[block.get("id")] = block.get("name")
            yield "tool", block.get("name"), None, block.get("id"), describe_tool(block.get("name"), block.get("input"))


def user_entries(conn, event: dict, content, subagent: bool, tools: dict):
    blocks = content if isinstance(content, list) else [{"type": "text", "text": content or ""}]
    for block in blocks:
        if block.get("type") == "tool_result":
            ref = block.get("tool_use_id")
            name = tool_name(conn, tools, ref)
            text = flatten(block.get("content"))
            if name == RECALL and text.strip() and not block.get("is_error"):
                conn.execute(
                    "UPDATE uses SET hits = ? WHERE ref = ? AND command IN ('search', 'why')",
                    (len(HIT_LINE.findall(text)), ref),
                )
            elif name == ASK and text.strip():
                yield "answer", name, None, ref, text
            elif name not in SKIPPED_RESULTS and text.strip():
                yield "result", name, None, ref, ("[error]\n" if block.get("is_error") else "") + trim(redact(text))
        elif block.get("type") == "text":
            kind = user_kind(event, block.get("text", ""), subagent)
            origin = event.get("origin") or {}
            if kind == "report":
                yield kind, None, origin.get("name"), None, origin.get("handbackReportText") or block["text"]
            elif kind == "summary":
                yield kind, None, None, None, redact(block["text"])[:SUMMARY_LIMIT]
            elif kind:
                yield kind, None, None, None, block["text"]


def event_entries(conn, event: dict, tools: dict, session_id: str, agent, subagent: bool):
    content = (event.get("message") or {}).get("content")
    if event.get("type") == "assistant":
        return assistant_entries(conn, event, content, tools, session_id, agent)
    if event.get("type") == "user":
        return user_entries(conn, event, content, subagent, tools)
    return iter(())


def save_session(conn, session_id: str, parent, agent, title, branch, rows: list) -> None:
    times = [row[2] for row in rows if row[2]]
    prompts = sum(1 for row in rows if row[3] == "prompt")
    conn.execute(
        """INSERT INTO sessions (id, parent, agent, title, branch, started_at, ended_at, prompts)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT (id) DO UPDATE SET
          title = COALESCE(excluded.title, sessions.title),
          branch = COALESCE(excluded.branch, sessions.branch),
          started_at = COALESCE(sessions.started_at, excluded.started_at),
          ended_at = COALESCE(excluded.ended_at, sessions.ended_at),
          prompts = sessions.prompts + excluded.prompts""",
        (session_id, parent, agent, title, branch, min(times, default=None), max(times, default=None), prompts),
    )


def ingest(conn, session_id: str, parent: str | None, meta: dict, lines: list) -> int:
    seq = conn.execute("SELECT COALESCE(MAX(seq), -1) + 1 FROM entries WHERE session_id = ?", (session_id,)).fetchone()[0]
    agent = meta.get("agentType")
    title, branch, rows, tools = redact(meta.get("description") or "") or None, None, [], {}
    reply = conn.execute(
        "SELECT text FROM entries WHERE session_id = ? AND kind = 'reply' ORDER BY seq DESC LIMIT 1", (session_id,)
    ).fetchone()
    reply = reply[0] if reply else None
    for line in lines:
        if not WANTED.search(line):
            continue
        try:
            event = json.loads(line.decode("utf-8", "replace"))
        except ValueError:
            continue
        if event.get("type") == "ai-title":
            title = redact(event.get("aiTitle") or "") or title
            continue
        branch = redact(event.get("gitBranch") or "") or branch
        for kind, tool, row_agent, ref, text in event_entries(conn, event, tools, session_id, agent, parent is not None):
            text = redact(text)
            context = reply[-CONTEXT_LIMIT:] if kind == "prompt" and reply else None
            reply = text if kind == "reply" else reply
            rows.append((session_id, seq, event.get("timestamp"), kind, tool, row_agent or agent, ref, text, context))
            seq += 1
    conn.executemany(
        "INSERT INTO entries (session_id, seq, ts, kind, tool, agent, ref, text, context) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        rows,
    )
    if rows or title:
        save_session(conn, session_id, parent, agent, title, branch, rows)
    return len(rows)


def transcripts(roots: list[Path]):
    for root in roots:
        for path in sorted(root.glob("*.jsonl")):
            yield path, path.stem, None
        for path in sorted(root.glob("*/subagents/agent-*.jsonl")):
            yield path, path.stem[len("agent-"):], path.parent.parent.name


def read_meta(path: Path) -> dict:
    try:
        return json.loads(path.with_suffix(".meta.json").read_text())
    except (OSError, ValueError):
        return {}


def sync_file(conn, path: Path, session_id: str, parent: str | None) -> int:
    size = path.stat().st_size
    row = conn.execute("SELECT offset FROM files WHERE path = ?", (str(path),)).fetchone()
    offset = row[0] if row else 0
    if size <= offset:
        if size < offset:
            conn.execute("UPDATE files SET offset = ? WHERE path = ?", (size, str(path)))
        return 0
    with open(path, "rb") as f:
        f.seek(offset)
        data = f.read(size - offset)
    end = data.rfind(b"\n") + 1
    if end == 0:
        return 0
    meta = read_meta(path) if parent else {}
    added = ingest(conn, session_id, parent, meta, data[:end].splitlines())
    conn.execute(
        "INSERT INTO files (path, session_id, offset) VALUES (?, ?, ?) "
        "ON CONFLICT (path) DO UPDATE SET offset = excluded.offset",
        (str(path), session_id, offset + end),
    )
    return added


def write(conn, work, *args):
    conn.execute("BEGIN IMMEDIATE")
    try:
        result = work(conn, *args)
    except BaseException:
        conn.execute("ROLLBACK")
        raise
    conn.execute("COMMIT")
    return result


def redact_columns(conn, table: str, key: str, columns: tuple) -> None:
    for key_value, *values in conn.execute(f"SELECT {key}, {', '.join(columns)} FROM {table}").fetchall():
        cleaned = [redact(value) if value else value for value in values]
        if cleaned != values:
            assignments = ", ".join(f"{column} = ?" for column in columns)
            conn.execute(f"UPDATE {table} SET {assignments} WHERE {key} = ?", (*cleaned, key_value))


def redact_stored(conn) -> None:
    redact_columns(conn, "entries", "id", ("text", "context"))
    redact_columns(conn, "sessions", "id", ("title", "branch"))
    redact_columns(conn, "uses", "ref", ("args",))
    conn.execute(f"PRAGMA user_version = {REDACTION_VERSION}")


def sync(conn: sqlite3.Connection, roots: list[Path]) -> int:
    if conn.execute("PRAGMA user_version").fetchone()[0] != REDACTION_VERSION:
        write(conn, redact_stored)
    added = 0
    for path, sid, parent in transcripts(roots):
        try:
            added += write(conn, sync_file, path, sid, parent)
        except OSError:
            continue
    return added


def refresh(conn: sqlite3.Connection, roots: list[Path]) -> int | None:
    conn.execute("PRAGMA busy_timeout = 0")
    try:
        return sync(conn, roots)
    except sqlite3.OperationalError as error:
        if "locked" not in str(error) and "busy" not in str(error):
            raise
        return None
    finally:
        conn.execute("PRAGMA busy_timeout = 30000")


def fts_query(query: str, raw: bool, any_word: bool) -> str:
    if raw:
        return query
    joiner = " OR " if any_word else " "
    return joiner.join(f'"{word}"' for word in re.findall(r"\w+", query))


def search(
    conn, query: str, kinds=None, since=None, session=None, limit=20, raw=False, recent=False, any_word=False
) -> list[Hit]:
    match = fts_query(query, raw, any_word)
    if not match:
        return []
    kinds = kinds or CONVERSATION
    where, args = ["entries_fts MATCH ?", f"e.kind IN ({', '.join('?' * len(kinds))})"], [match, *kinds]
    if since:
        where.append("e.ts >= ?")
        args.append(since)
    if session:
        where.append("substr(e.session_id, 1, length(?)) = ?")
        args += [session, session]
    order = "e.ts DESC" if recent else "bm25(entries_fts, 1.0, 0.4)"
    sql = f"""SELECT e.session_id, e.seq, e.ts, e.kind, e.tool, e.agent, s.title,
        snippet(entries_fts, -1, '[', ']', '…', 24), e.text, e.context
        FROM entries_fts JOIN entries e ON e.id = entries_fts.rowid
        LEFT JOIN sessions s ON s.id = e.session_id
        WHERE {' AND '.join(where)} ORDER BY {order} LIMIT ?"""
    try:
        return [Hit(*row) for row in conn.execute(sql, [*args, limit])]
    except sqlite3.OperationalError as error:
        raise RecallError(f"bad search query: {error}") from error


def find(conn, args) -> list[Hit]:
    query = " ".join(args.query)
    kinds = args.kind or (KINDS if args.all else CONVERSATION)
    options = (kinds, args.since, args.session, args.limit, args.raw, args.recent)
    hits = search(conn, query, *options)
    if hits or args.raw:
        return hits
    hits = search(conn, query, *options, any_word=True)
    if hits:
        print("No entry has every word; best matches for any of them:")
    return hits


def parse_target(target: str) -> tuple[str, int | None]:
    prefix, _, seq = target.partition("#")
    if seq and not seq.isdigit():
        raise RecallError(f"expected SESSION#NUMBER, got {target!r}")
    return prefix, int(seq) if seq else None


def resolve(conn, prefix: str) -> str:
    ids = [row[0] for row in conn.execute("SELECT id FROM sessions WHERE substr(id, 1, length(?)) = ?", (prefix, prefix))]
    if len(ids) != 1:
        raise RecallError(f"{len(ids)} sessions start with {prefix!r}")
    return ids[0]


def window(conn, prefix: str, seq: int | None = None, before: int = 3, after: int = 8) -> list[Row]:
    session_id = resolve(conn, prefix)
    low, high = (0, after) if seq is None else (seq - before, seq + after)
    rows = conn.execute(
        "SELECT session_id, seq, ts, kind, tool, agent, text, context FROM entries "
        "WHERE session_id = ? AND seq BETWEEN ? AND ? ORDER BY seq",
        (session_id, low, high),
    )
    return [Row(*row) for row in rows]


def git_out(repo: Path, *args: str) -> str:
    out = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True)
    if out.returncode != 0:
        raise RecallError(out.stderr.strip() or f"git {args[0]} failed")
    return out.stdout


def commits_for(repo: Path, target: str) -> list[str]:
    path, line = (target.rsplit(":", 1) if re.search(r":\d+$", target) else (target, None))
    if line is None:
        return git_out(repo, "log", "-n", "3", "--format=%H", "--", path).split()
    sha = git_out(repo, "blame", "-L", f"{line},{line}", "--porcelain", "--", path).split()[0]
    if set(sha) == {"0"}:
        raise RecallError(f"{target} is not committed yet")
    return [sha]


def utc(date: str) -> str:
    return datetime.fromisoformat(date.replace("Z", "+00:00")).astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S")


def find_session(conn, subject: str, at: str):
    row = conn.execute(
        "SELECT session_id, ts FROM entries WHERE kind = 'tool' AND tool = 'Bash' AND text LIKE '%git commit%' "
        "AND instr(text, ?) > 0 ORDER BY ts DESC LIMIT 1",
        (subject,),
    ).fetchone()
    if row:
        return row[0], row[1], "commit message"
    row = conn.execute(
        "SELECT id FROM sessions WHERE parent IS NULL AND started_at <= ? AND ended_at >= ? ORDER BY started_at DESC LIMIT 1",
        (at, at),
    ).fetchone()
    return (row[0], at, "time") if row else (None, None, None)


def trace(conn, repo: Path, sha: str) -> Trace:
    short_sha, date, subject = git_out(repo, "show", "-s", "--format=%h%x09%cI%x09%s", sha).strip().split("\t", 2)
    found = Trace(short_sha, utc(date), subject)
    session_id, cutoff, found.matched_by = find_session(conn, subject, found.date)
    if not session_id:
        return found
    found.session_id = session_id
    found.title = (conn.execute("SELECT title FROM sessions WHERE id = ?", (session_id,)).fetchone() or [None])[0]
    previous = conn.execute(
        "SELECT MAX(ts) FROM entries WHERE session_id = ? AND kind = 'tool' AND tool = 'Bash' "
        "AND text LIKE '%git commit%' AND ts < ?",
        (session_id, cutoff),
    ).fetchone()[0]
    if found.matched_by == "time":
        earliest = (datetime.fromisoformat(cutoff) - TIME_MATCH_WINDOW).strftime("%Y-%m-%dT%H:%M:%S")
        previous = max(previous or "", earliest)
    rows = conn.execute(
        "SELECT session_id, seq, ts, kind, tool, agent, text, context FROM entries "
        "WHERE session_id = ? AND kind IN ('prompt', 'answer') AND ts <= ? AND ts > ? ORDER BY seq DESC LIMIT 5",
        (session_id, cutoff, previous or ""),
    ).fetchall()
    found.prompts = [Row(*row) for row in reversed(rows)]
    return found


def why(conn, repo: Path, target: str) -> list[Trace]:
    return [trace(conn, repo, sha) for sha in commits_for(repo, target)]


def repo_root() -> Path:
    common = git_out(Path(__file__).resolve().parent, "rev-parse", "--path-format=absolute", "--git-common-dir")
    return Path(common.strip()).parent


def default_roots(root: Path, base: Path | None = None) -> list[Path]:
    key = re.sub(r"[^A-Za-z0-9]", "-", str(root))
    base = base or Path.home() / ".claude" / "projects"
    if not base.is_dir():
        return []
    return sorted(p for p in base.iterdir() if p.is_dir() and (p.name == key or p.name.startswith(key + "--claude-")))


def short(session_id: str) -> str:
    return session_id[:8]


def label(kind: str, tool, agent) -> str:
    return " ".join(part for part in (kind, tool, agent) if part)


def squash(text: str) -> str:
    return " ".join(text.split())


def print_said(text: str, context: str | None, indent: str) -> None:
    said = squash(text)
    print(f"{indent}{said[:300]}{'…' if len(said) > 300 else ''}")
    if context:
        print(f"{indent}  ↳ answering: …{squash(context)[-220:]}")


def print_hits(hits: list[Hit]) -> None:
    for hit in hits:
        print(f"{(hit.ts or '')[:10]} {short(hit.session_id)}#{hit.seq}  {label(hit.kind, hit.tool, hit.agent)} · {hit.title or ''}")
        if hit.kind in ("prompt", "answer"):
            print_said(hit.text, hit.context, "    ")
        else:
            print("    " + squash(hit.snippet))
    if not hits:
        print("No matches.")


def print_rows(conn, rows: list[Row], full: bool) -> None:
    if not rows:
        print("No entries in that range.")
        return
    title = conn.execute("SELECT title, branch FROM sessions WHERE id = ?", (rows[0].session_id,)).fetchone()
    print(f"── {rows[0].session_id} · {title[0] or ''} · {title[1] or ''}")
    for row in rows:
        text = row.text if full or len(row.text) <= 1500 else f"{row.text[:1500]}\n… [+{len(row.text) - 1500} chars, --full]"
        print(f"\n#{row.seq} {(row.ts or '')[:16].replace('T', ' ')} {label(row.kind, row.tool, row.agent)}")
        print(text)


def print_traces(traces: list[Trace]) -> None:
    for found in traces:
        print(f"{found.sha} {found.date[:10]} {found.subject}")
        if not found.session_id:
            print("    No session found: made before the transcripts start, or outside Claude Code.")
            continue
        print(f"    session {short(found.session_id)} · {found.title or ''} · matched by {found.matched_by}")
        for row in found.prompts:
            print(f"    #{row.seq} {row.kind}:")
            print_said(row.text, row.context, "      ")
        last = found.prompts[-1].seq if found.prompts else 0
        print(f"    more: scripts/recall.py read {short(found.session_id)}#{last}")


def usage(conn, since: str, recent: int = 10) -> Usage:
    uses = [
        Use(ts, session_id, agent or "main", command, args, hits)
        for ts, session_id, agent, command, args, hits in conn.execute(
            f"SELECT ts, session_id, agent, command, args, hits FROM uses WHERE ts >= ? "
            f"AND command IN ({', '.join('?' * len(LOOKUPS))}) ORDER BY ts DESC",
            (since, *LOOKUPS),
        )
    ]
    searches = [use for use in uses if use.command == "search"]
    replies = conn.execute("SELECT text FROM entries WHERE kind = 'reply' AND ts >= ? AND text LIKE '%Recall:%'", (since,))
    return Usage(
        uses=len(uses),
        sessions=len({use.session_id for use in uses}),
        by_agent=dict(Counter(use.agent for use in uses)),
        by_command=dict(Counter(use.command for use in uses)),
        searches=len(searches),
        empty=sum(1 for use in searches if use.hits == 0),
        recalled=sum(1 for (text,) in replies if RECALL_LINE.search(text)),
        recent=uses[:recent],
    )


def counts(values: dict) -> str:
    return ", ".join(f"{name} {count}" for name, count in sorted(values.items(), key=lambda item: -item[1])) or "-"


def print_usage(conn, days: int) -> None:
    since = (datetime.now(timezone.utc) - timedelta(days=days)).strftime("%Y-%m-%d")
    summary = usage(conn, since)
    print(f"Since {since}: {summary.uses} uses in {summary.sessions} sessions")
    print(f"  by: {counts(summary.by_agent)}")
    print(f"  commands: {counts(summary.by_command)}")
    print(f"  searches that found nothing: {summary.empty} of {summary.searches}")
    print(f"  replies it shaped (a Recall: line): {summary.recalled}")
    for use in summary.recent:
        found = "" if use.hits is None else f" → {use.hits}"
        args = use.args or ""
        args = args if len(args) <= 70 else args[:69] + "…"
        print(f"  {use.ts[:16].replace('T', ' ')} {short(use.session_id)} {use.agent}: {use.command} {args}{found}")


def print_sessions(conn, limit: int, agents: bool) -> None:
    where = "" if agents else "WHERE parent IS NULL"
    rows = conn.execute(
        f"SELECT id, started_at, prompts, agent, title FROM sessions {where} ORDER BY started_at DESC LIMIT ?", (limit,)
    )
    for sid, started, prompts, agent, title in rows:
        who = f"{agent}: " if agent else f"{prompts:>3} prompts  "
        print(f"{(started or '')[:10]} {short(sid)}  {who}{title or ''}")


def print_stats(conn, path: Path) -> None:
    for kind, count in conn.execute("SELECT kind, COUNT(*) FROM entries GROUP BY kind ORDER BY 2 DESC"):
        print(f"{kind:<8} {count:>8}")
    sessions, oldest, newest = conn.execute(
        "SELECT COUNT(*), MIN(started_at), MAX(ended_at) FROM sessions WHERE parent IS NULL"
    ).fetchone()
    agents = conn.execute("SELECT COUNT(*) FROM sessions WHERE parent IS NOT NULL").fetchone()[0]
    print(f"{sessions} sessions and {agents} subagent runs, {oldest or '-'} to {newest or '-'}")
    print(f"{path} ({path.stat().st_size / 1_000_000:.1f} MB)")


READ_ACTIONS = {sqlite3.SQLITE_SELECT, sqlite3.SQLITE_READ, sqlite3.SQLITE_FUNCTION, sqlite3.SQLITE_RECURSIVE}


def allow_reads(action: int, _name, value, *_) -> int:
    reading = action in READ_ACTIONS or (action == sqlite3.SQLITE_PRAGMA and value is None)
    return sqlite3.SQLITE_OK if reading else sqlite3.SQLITE_DENY


def read_only(path: Path) -> sqlite3.Connection:
    conn = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    conn.set_authorizer(allow_reads)
    return conn


def print_sql(path: Path, query: str) -> None:
    conn = read_only(path)
    try:
        cursor = conn.execute(query)
        print("\t".join(column[0] for column in cursor.description or []))
        for row in cursor.fetchmany(200):
            print("\t".join(str(value)[:300].replace("\n", " ") for value in row))
    finally:
        conn.close()


def parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="recall", description="Search this project's past Claude Code sessions.")
    p.add_argument("--no-sync", action="store_true", help="skip reading new transcript lines first")
    sub = p.add_subparsers(dest="command", required=True)
    y = sub.add_parser("sync", help="copy new transcript lines into the database")
    y.add_argument("--if-free", action="store_true", help="skip instead of waiting when another sync is running")
    s = sub.add_parser(
        "search",
        help="full-text search of what was said (add --all for commands and their output); "
        "words are ANDed, forms match (redirect = redirects)",
    )
    s.add_argument("query", nargs="+")
    s.add_argument("--all", action="store_true", help="include tool calls and results")
    s.add_argument("-k", "--kind", action="append", choices=KINDS)
    s.add_argument("--since", help="YYYY-MM-DD")
    s.add_argument("--session", help="session id prefix")
    s.add_argument("-n", "--limit", type=int, default=15)
    s.add_argument("--raw", action="store_true", help="pass FTS5 syntax through (OR, NEAR, prefix*)")
    s.add_argument("--recent", action="store_true", help="newest first instead of best match")
    r = sub.add_parser("read", help="show entries around SESSION#SEQ (as printed by search)")
    r.add_argument("target")
    r.add_argument("-B", "--before", type=int, default=3)
    r.add_argument("-A", "--after", type=int, default=8)
    r.add_argument("--full", action="store_true")
    ls = sub.add_parser("sessions", help="list sessions, newest first")
    ls.add_argument("-n", "--limit", type=int, default=20)
    ls.add_argument("--agents", action="store_true", help="include subagent runs")
    w = sub.add_parser("why", help="the session and prompts behind FILE:LINE's commit, or FILE's last 3 commits")
    w.add_argument("target")
    u = sub.add_parser("usage", help="how often agents used recall, and which searches found nothing")
    u.add_argument("--days", type=int, default=30)
    q = sub.add_parser("sql", help="read-only SQL (tables: sessions, entries, entries_fts, uses)")
    q.add_argument("query")
    sub.add_parser("stats", help="what the database holds")
    return p


def run(args, conn, path: Path) -> None:
    if args.command == "search":
        print_hits(find(conn, args))
    elif args.command == "read":
        prefix, seq = parse_target(args.target)
        print_rows(conn, window(conn, prefix, seq, args.before, args.after), args.full)
    elif args.command == "why":
        print_traces(why(conn, Path.cwd(), args.target))
    elif args.command == "usage":
        print_usage(conn, args.days)
    elif args.command == "sessions":
        print_sessions(conn, args.limit, args.agents)
    elif args.command == "sql":
        print_sql(path, args.query)
    elif args.command == "stats":
        print_stats(conn, path)


def main(argv: list[str]) -> int:
    args = parser().parse_args(argv)
    os.umask(0o077)
    root = repo_root()
    path = Path(os.environ.get("RECALL_DB") or root / ".recall" / "sessions.sqlite")
    conn = connect(path)
    try:
        if args.command == "sync":
            added = refresh(conn, default_roots(root)) if args.if_free else sync(conn, default_roots(root))
            print("Another sync is running; skipped." if added is None else f"{added} new entries")
        elif not args.no_sync:
            refresh(conn, default_roots(root))
        run(args, conn, path)
    except (RecallError, sqlite3.Error) as error:
        print(f"recall: {error}", file=sys.stderr)
        return 1
    finally:
        conn.close()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
