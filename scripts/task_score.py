#!/usr/bin/env python3
import os
import re
import subprocess
import sys

import changed_specs

SENSITIVE = ("auth", "passkeys", "two_factor", "api_tokens", "oauth", "billing", "stripe", "entitlement", "devices",
             "rate_limit", "api", "mcp", "admin", "user", "permission", "secret", "data_export", "database_role",
             "sql_console", "postmark", "deliverability", "email", "mail", "ids", "activity")
DISPLAY = ("/pages/", "/pages.rs", "/emails.rs", "/emails/")
LOGIC = re.compile(r"procedure|shard|signal|actions::|queries::|authorize!|session|caller|token|password|sqlx|"
                   r"redirect|cookie", re.I)
WORKFLOW = "how every session works or is checked"
ALWAYS_ASK = (
    ("migrations, dependencies, CI or the check itself",
     ("migrations/", "Cargo.toml", "Cargo.lock", "deny.toml", "build.rs", "rust-toolchain.toml", ".cargo/",
      ".github/") + changed_specs.EVERY_STEP),
    (WORKFLOW,
     ("CLAUDE.md", ".claude/skills/", ".claude/rules/", ".claude/agents/", ".claude/hooks/", ".claude/settings.json",
      "scripts/")),
    ("the server, config or authorization core", changed_specs.CORE),
)
SPEC = ("specs/", "e2e/scenarios/")
CODE = ("src/", "assets/js/", "e2e/support/", "e2e/playwright.config.ts")
BANDS = (
    (70, "70-100: full check (`check-summary.sh`, no flag), convention-reviewer, plus the `security-review` skill "
         "when a security-sensitive file changed; always ask before landing."),
    (40, "40-69: `new-spec`. A spec-builder build always asks before landing (`spec-builds.md`: full check, "
         "the user's go-ahead). The small-change path (`check-summary.sh --changed` with its scenarios, "
         "convention-reviewer, `verify`) lands without asking when the evidence passes."),
    (1, "1-39: `check-summary.sh --lint` (format, conventions, clippy) plus the session's own test: the failing "
        "test first for a behaviour change, `verify` for a page; convention-reviewer unless docs only; lands without "
        "asking when the evidence passes. CI runs everything after landing; `scripts/follow_ci.py` reverts a red one."),
)

WORKFLOW_ONLY = ("70-100, workflow files only: `check-summary.sh --changed` (it runs every step these files can "
                 "affect; the full check's other steps can't see them), convention-reviewer; always ask before "
                 "landing.")


def sensitive_logic(path, lines_of):
    if not path.startswith("src/"):
        return False
    module = path.removeprefix("src/").split("/")[0].removesuffix(".rs")
    if module not in SENSITIVE:
        return False
    return not any(part in path for part in DISPLAY) or any(LOGIC.search(line) for line in lines_of(path))


def score(path, lines_of):
    for reason, prefixes in ALWAYS_ASK:
        if path.startswith(prefixes):
            return 70, reason
    if sensitive_logic(path, lines_of):
        return 70, "security-sensitive logic"
    if path.startswith(SPEC):
        return 40, "a spec or its acceptance scenarios"
    if path.startswith(CODE):
        return 10, "code that can change behaviour"
    return 1, "styles, docs or browser tests"


def diff_lines(path, root=None, since=None):
    root = root or changed_specs.ROOT
    if not (root / path).exists():
        return []
    since = since or os.environ.get("CHANGED_SINCE")
    base = ["--merge-base", since] if since else ["HEAD"]
    tracked = subprocess.run(["git", "ls-files", "--error-unmatch", path], cwd=root, capture_output=True).returncode == 0
    if not tracked:
        with open(root / path, errors="replace") as file:
            return ["+" + line for line in file]
    diff = subprocess.run(["git", "diff", *base, "--", path], cwd=root, capture_output=True, text=True).stdout
    return [line for line in diff.splitlines() if line[:1] in "+-" and line[:3] not in ("+++", "---")]


def floor(paths, lines_of=diff_lines):
    scored = sorted(((*score(path, lines_of), path) for path in paths), key=lambda item: -item[0])
    if not scored:
        return 1, []
    top = scored[0][0]
    return top, [f"{path}: {reason}" for value, reason, path in scored if value == top]


def band(value):
    return next(text for low, text in BANDS if value >= low)


def workflow_only(final, paths, lines_of):
    top = {reason for value, reason in (score(path, lines_of) for path in paths) if value == 70}
    return final == 70 and top == {WORKFLOW}


def check_for(final, paths, lines_of=diff_lines):
    if final >= 70:
        return "changed" if workflow_only(final, paths, lines_of) else "full"
    return "changed" if final >= 40 else "lint"


def verdict(declared, paths, lines_of=diff_lines):
    value, reasons = floor(paths, lines_of)
    final = max(declared, value)
    if value > declared:
        why = f"raised from {declared} by " + "; ".join(reasons[:3])
    else:
        why = f"as declared; the files changed allow it ({len(paths)} file(s))"
    text = WORKFLOW_ONLY if final >= 70 and check_for(final, paths, lines_of) == "changed" else band(final)
    return f"Score {final} ({why}).\nBand {text}"


def in_worktree():
    found = [subprocess.run(["git", "rev-parse", "--path-format=absolute", flag], cwd=changed_specs.ROOT,
                            capture_output=True, text=True).stdout.strip()
             for flag in ("--absolute-git-dir", "--git-common-dir")]
    return found[0] != found[1]


def main():
    if len(sys.argv) != 2 or not sys.argv[1].isdigit() or not 1 <= int(sys.argv[1]) <= 100:
        sys.exit("usage: scripts/task_score.py <declared score, 1-100>")
    if "CHANGED_SINCE" not in os.environ and in_worktree():
        os.environ["CHANGED_SINCE"] = "origin/main"
    print(verdict(int(sys.argv[1]), changed_specs.changed_files()))


if __name__ == "__main__":
    main()
