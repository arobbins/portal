import json
import re
import shutil
import socket
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from datetime import date, datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SNAPSHOTS = ROOT / "target" / "status"
NEAR_LIMIT = 0.85
WORKFLOW = "check.yml"
RULE_CAP_BYTES_AS_IN_CHECK_CONVENTIONS = 4096
RULE_WARN_BYTES = RULE_CAP_BYTES_AS_IN_CHECK_CONVENTIONS * 7 // 8
COMMITMENT = re.compile(r"\b(pending|planned|deferred|delayed|not built yet|only when the user says)\b", re.I)
NOT_COMMITMENT = re.compile(r"ToolSearch|deferred tools?", re.I)
TIMEOUT = 60

sys.path.insert(0, str(ROOT / "scripts"))

import feedback_triage
import landings
import work_queue


def run(command, timeout=TIMEOUT, cwd=ROOT):
    result = subprocess.run(command, cwd=cwd, capture_output=True, text=True, timeout=timeout)
    if result.returncode != 0 and not result.stdout.strip():
        raise RuntimeError((result.stderr.strip().splitlines() or [f"exit {result.returncode}"])[-1][:160])
    return result.stdout


def memory_dir():
    common = Path(run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"]).strip()).parent
    return Path.home() / ".claude/projects" / re.sub(r"[^A-Za-z0-9]", "-", str(common)) / "memory"


def fact(value, source):
    return {"value": value, "source": source}


def unavailable(reason, source):
    return {"value": None, "source": source, "unavailable": reason}


def guarded(source, gather):
    try:
        return gather()
    except FileNotFoundError as error:
        return unavailable(f"not installed ({Path(error.filename or '?').name})", source)
    except subprocess.TimeoutExpired:
        return unavailable("timed out", source)
    except Exception as error:
        return unavailable(str(error) or type(error).__name__, source)


def git_count(*args):
    return int(run(["git", "rev-list", "--count", *args]).strip() or 0)


def delivery():
    status = run(["git", "status", "--porcelain"]).splitlines()
    branches = run(["git", "for-each-ref", "--format=%(refname:short)", "refs/heads"]).split()
    worktrees = [line[9:] for line in run(["git", "worktree", "list", "--porcelain"]).splitlines() if line.startswith("worktree ")]
    agent_dirs = sorted(path.name for path in (ROOT / ".claude/worktrees").glob("*") if path.is_dir())
    return {
        "commits_7d": fact(git_count("--since=7.days", "HEAD"), "git rev-list --count --since=7.days HEAD"),
        "commits_30d": fact(git_count("--since=30.days", "HEAD"), "git rev-list --count --since=30.days HEAD"),
        "uncommitted_files": fact(len(status), "git status --porcelain"),
        "uncommitted_paths": fact([line[3:] for line in status][:15], "git status --porcelain"),
        "unpushed_commits": guarded("git rev-list --count origin/main..main (as of last fetch)",
                                    lambda: fact(git_count("origin/main..main"), "git rev-list --count origin/main..main (as of last fetch)")),
        "branches": fact(branches, "git for-each-ref refs/heads"),
        "worktrees": fact(len(worktrees) - 1, "git worktree list (excluding the main checkout)"),
        "agent_worktree_dirs": fact(agent_dirs, ".claude/worktrees/"),
        "head": fact(run(["git", "log", "-1", "--format=%h %cs %s"]).strip(), "git log -1"),
        "landings_7d": guarded("scripts/landings.py summary", lambda: fact(landing_summary(), "scripts/landings.py summary")),
        "work_queue": guarded("scripts/work_queue.py list", lambda: fact(work_queue.listing(
            work_queue.read(landings.common_dir(ROOT))).splitlines(), "scripts/work_queue.py list")),
    }


def landing_summary():
    common = landings.common_dir(ROOT)
    return landings.summary(landings.read(landings.ledger(common)), datetime.now().timestamp()).splitlines()


def age_hours(stamp):
    created = datetime.fromisoformat(stamp.replace("Z", "+00:00"))
    return round((datetime.now(timezone.utc) - created).total_seconds() / 3600, 1)


def flaky_tests(run_id):
    log = run(["gh", "run", "view", str(run_id), "--log"], timeout=45)
    names = set()
    lines = log.splitlines()
    for index, line in enumerate(lines):
        if re.search(r"\b\d+ flaky\b", line):
            for follow in lines[index + 1:index + 12]:
                match = re.search(r"\[(\w+)\] › (.+?)(?:\s+─|$)", follow)
                if match:
                    names.add(f"[{match.group(1)}] {match.group(2).strip()}"[:140])
    return sorted(names)


def ci_series(args):
    source = f"gh run list --workflow {WORKFLOW} {' '.join(args)} --limit 10"
    if not shutil.which("gh"):
        return unavailable("gh not installed", source)
    output = run(["gh", "run", "list", "--workflow", WORKFLOW, *args, "--limit", "10",
                  "--json", "databaseId,status,conclusion,createdAt,headSha,attempt,url"], timeout=20)
    runs = json.loads(output)
    if not runs:
        return unavailable("no runs", source)
    done = [item for item in runs if item["status"] == "completed"]
    passed = sum(1 for item in done if item["conclusion"] == "success")
    latest, last_done = runs[0], (done[0] if done else None)
    flaky = guarded(f"gh run view {last_done['databaseId']} --log", lambda: fact(flaky_tests(last_done["databaseId"]), f"gh run view {last_done['databaseId']} --log")) if last_done else unavailable("no completed run", source)
    return fact({
        "latest": {"status": latest["status"], "conclusion": latest["conclusion"] or None, "sha": latest["headSha"][:7],
                   "age_hours": age_hours(latest["createdAt"]), "url": latest["url"]},
        "latest_completed": {"conclusion": last_done["conclusion"], "sha": last_done["headSha"][:7], "run_id": last_done["databaseId"],
                             "age_hours": age_hours(last_done["createdAt"]), "url": last_done["url"]} if last_done else None,
        "pass_rate": f"{passed}/{len(done)}",
        "passed_on_rerun": sum(1 for item in done if item["conclusion"] == "success" and item.get("attempt", 1) > 1),
        "flaky_in_latest_completed": flaky,
    }, source)


def ci():
    jobs = {"main_push": ["--branch", "main", "--event", "push"], "nightly": ["--event", "schedule"]}
    with ThreadPoolExecutor(2) as pool:
        futures = {key: pool.submit(guarded, f"gh run list --workflow {WORKFLOW} {' '.join(args)}", lambda a=args: ci_series(a)) for key, args in jobs.items()}
        return {key: future.result() for key, future in futures.items()}


def last_commit_date(path):
    stamp = run(["git", "log", "-1", "--format=%cs", "--", path]).strip()
    return stamp or None


def specs():
    import changed_specs

    rows = []
    for path in sorted((ROOT / "specs").glob("*.md")):
        name = path.stem
        relative = f"specs/{name}.md"
        changed = last_commit_date(relative)
        scenario_file = ROOT / "e2e/scenarios" / f"{name}.spec.ts"
        scenarios = len(re.findall(r"""\btest\(\s*['"`]S\d""", scenario_file.read_text())) if scenario_file.exists() else 0
        code_commits = git_count(f"--since={changed}", "HEAD", "--", "src", "migrations", "assets") if changed else None
        age = (date.today() - date.fromisoformat(changed)).days if changed else None
        rows.append({
            "name": name, "status": changed_specs.spec_status(name), "unbuilt": changed_specs.spec_unbuilt(name),
            "last_changed": changed or "uncommitted",
            "age_days": age, "scenarios": scenarios, "code_commits_since_spec_change": code_commits,
        })
    flags = {
        "approved_without_scenarios": [row["name"] for row in rows if row["status"] == "approved" and row["scenarios"] == 0],
        "approved_unbuilt": [f"{row['name']} ({', '.join(row['unbuilt'])})" for row in rows if row["unbuilt"]],
        "approved_without_code_since": [row["name"] for row in rows if row["status"] == "approved" and row["code_commits_since_spec_change"] == 0],
        "drafts_older_than_7d": [row["name"] for row in rows if row["status"] == "draft" and (row["age_days"] or 0) > 7],
    }
    return {"specs": fact(rows, "specs/*.md frontmatter (changed_specs.spec_status), git log, e2e/scenarios/*.spec.ts `test('S…`"),
            "spec_flags": fact(flags, "derived from the specs rows; 'code since' = commits touching src/ migrations/ assets/ after the spec's last commit")}


def module_of(path):
    parts = path.relative_to(ROOT / "src").parts
    return parts[0].removesuffix(".rs")


def size_and_shape():
    import clean_code

    loc, near_files, near_functions = {}, [], []
    for path in sorted((ROOT / "src").rglob("*.rs")):
        lines = clean_code.production_lines(path)
        loc[module_of(path)] = loc.get(module_of(path), 0) + len(lines)
        if len(lines) > clean_code.MAX_FILE_LINES * NEAR_LIMIT:
            near_files.append(f"{clean_code.relative(path)} {len(lines)}/{clean_code.MAX_FILE_LINES}")
        for name, line, length, is_view in clean_code.functions(lines):
            limit = clean_code.MAX_VIEW_LINES if is_view else clean_code.MAX_FUNCTION_LINES
            if length > limit * NEAR_LIMIT:
                near_functions.append(f"{clean_code.relative(path)}:{line} {name} {length}/{limit}")
    code = {path: path.read_text() for path in (ROOT / "src").rglob("*.rs")}
    count = lambda pattern: sum(len(re.findall(pattern, text, re.M)) for text in code.values())
    action_files = [text for path, text in code.items() if "actions" in path.parts or path.name == "actions.rs"]
    return {
        "rust_loc_by_module": fact(dict(sorted(loc.items(), key=lambda item: -item[1])), "scripts/clean_code.production_lines (lines before tests)"),
        "rust_loc_total": fact(sum(loc.values()), "scripts/clean_code.production_lines"),
        "api_actions": fact(count(r"impl ApiAction for"), "grep 'impl ApiAction for' src"),
        "action_functions": fact(sum(len(re.findall(r"^pub(?:\(\w+\))? async fn ", text.split("#[cfg(test)]")[0], re.M)) for text in action_files), "grep '^pub async fn' in */actions.rs and */actions/*.rs"),
        "routes": fact(count(r"#\[route\("), "grep '#[route(' src"),
        "pages": fact(count(r"#\[page\b"), "grep '#[page' src"),
        "procedures": fact(count(r"#\[procedure\b"), "grep '#[procedure' src"),
        "migrations": fact(len(list((ROOT / "migrations").glob("*.sql"))), "migrations/*.sql"),
        "e2e_tests": fact(len(list((ROOT / "e2e/tests").glob("*.spec.ts"))), "e2e/tests/*.spec.ts"),
        "e2e_scenarios": fact(len(list((ROOT / "e2e/scenarios").glob("*.spec.ts"))), "e2e/scenarios/*.spec.ts"),
        "components": fact(sum(1 for path in (ROOT / "src/components").glob("*.rs") if "#[component]" in path.read_text()), "src/components/*.rs with #[component]"),
        "files_over_85pct_of_limit": fact(near_files, f"clean_code.MAX_FILE_LINES ({clean_code.MAX_FILE_LINES}) x {NEAR_LIMIT}"),
        "functions_over_85pct_of_limit": fact(near_functions, f"clean_code.MAX_FUNCTION_LINES/MAX_VIEW_LINES ({clean_code.MAX_FUNCTION_LINES}/{clean_code.MAX_VIEW_LINES}) x {NEAR_LIMIT}"),
    }


def checks():
    graph = run(["python3", "scripts/module_graph.py", "--report"])
    def listed(pattern):
        match = re.search(pattern, graph)
        if not match:
            raise RuntimeError(f"module_graph.py --report format changed (no {pattern})")
        return match.group(1)

    def found(pattern):
        return int(listed(pattern))

    numbers = {"modules": found(r"modules: (\d+)"), "imports": found(r"imports: (\d+)"), "cycles": len(re.findall(r"\d+", listed(r"cycles: \[(.*?)\]"))),
               "modules_in_cycles": found(r"\((\d+) modules in cycles\)"), "upward_imports": found(r"upward imports: (\d+)"),
               "mean_transitive_dependencies": found(r"mean transitive dependencies: (\d+)")}
    clean = subprocess.run(["python3", "scripts/clean_code.py"], cwd=ROOT, capture_output=True, text=True, timeout=TIMEOUT)
    conventions = subprocess.run(["python3", "scripts/check_conventions.py"], cwd=ROOT, capture_output=True, text=True, timeout=TIMEOUT)
    convention_problems = [line.strip() for line in conventions.stdout.splitlines()[1:]] if conventions.returncode else []
    return {
        "clean_code_violations": fact(0 if clean.returncode == 0 else len(clean.stdout.strip().splitlines()), "python3 scripts/clean_code.py"),
        "convention_problems": fact(len(convention_problems), "python3 scripts/check_conventions.py"),
        "convention_problem_lines": fact(convention_problems[:10], "python3 scripts/check_conventions.py"),
        "module_graph": fact(numbers, "python3 scripts/module_graph.py --report"),
        "coverage": guarded("target/coverage.json via scripts/coverage.py", coverage),
    }


def coverage():
    import coverage as gate

    report = gate.REPORT
    files = json.loads(report.read_text())["data"][0]["files"]
    totals = {name: [0, 0] for name in gate.MINIMUM}
    for file in files:
        relative = Path(file["filename"]).relative_to(ROOT).as_posix()
        lines = file["summary"]["lines"]
        for group in ("all Rust code", gate.group_of(relative)):
            if group:
                totals[group][0] += lines["covered"]
                totals[group][1] += lines["count"]
    percent = {name: round(100 * covered / count, 1) if count else None for name, (covered, count) in totals.items()}
    built = datetime.fromtimestamp(report.stat().st_mtime).strftime("%Y-%m-%d %H:%M")
    return fact({"percent": percent, "minimum": gate.MINIMUM}, f"target/coverage.json (last check run, {built}) via scripts/coverage.py groups")


def conventions_debt():
    rules = []
    for path in sorted((ROOT / ".claude/rules").glob("*.md")):
        size = len(path.read_bytes())
        if size > RULE_WARN_BYTES:
            rules.append(f"{path.name} {size}")
    import state_machine_report

    catalog = [row["name"] for row in state_machine_report.catalog_rows()]
    results = state_machine_report.RESULTS
    modeled = {path.stem for path in results.glob("*.json")} | {path.stem for path in (results / "browser").glob("*.json")}
    slug = lambda name: re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")
    built = datetime.fromtimestamp(results.stat().st_mtime).strftime("%Y-%m-%d %H:%M") if results.exists() else "never"
    return {
        "rule_files_over_3_5kb": fact(rules, ".claude/rules/*.md byte size (cap 4096)"),
        "state_machines": fact({"catalog_rows": len(catalog), "modeled": len(modeled),
                                "rows_not_modeled": [name for name in catalog if slug(name) not in modeled],
                                "modeled_without_row": sorted(modeled - {slug(name) for name in catalog})},
                               f".claude/state-machines.md rows vs target/state-machines/{{,browser/}}*.json (last check run, {built})"),
    }


def cargo_audit():
    source = "cargo audit --no-fetch --json (local advisory db)"
    if not shutil.which("cargo-audit"):
        return unavailable("not installed", source)
    report = json.loads(run(["cargo", "audit", "--no-fetch", "--json"], timeout=60))
    vulnerabilities = report.get("vulnerabilities", {}).get("list", [])
    warnings = report.get("warnings", {})
    ignored = set(re.findall(r'id = "(RUSTSEC-[\d-]+)"', (ROOT / "deny.toml").read_text())) if (ROOT / "deny.toml").exists() else set()
    return fact({
        "vulnerabilities": [f"{item['advisory']['id']} {item['package']['name']} {item['package']['version']}" for item in vulnerabilities],
        "not_ignored_in_deny_toml": sorted({f"{item['advisory']['id']} {item['package']['name']}" for item in vulnerabilities if item["advisory"]["id"] not in ignored}),
        "warnings": {kind: [f"{(item.get('advisory') or {}).get('id', kind)} {item['package']['name']} {item['package']['version']}" for item in items] for kind, items in (warnings or {}).items()},
    }, source)


def cargo_outdated():
    source = "cargo outdated --root-deps-only"
    if not shutil.which("cargo-outdated"):
        return unavailable("not installed", source)
    output = run(["cargo", "outdated", "--root-deps-only", "--offline", "--format", "json"], timeout=60)
    deps = json.loads(output.splitlines()[0]).get("dependencies", [])
    return fact([f"{item['name']} {item['project']} -> {item['latest']}" for item in deps], source)


def npm_outdated():
    source = "npm outdated --json (e2e/)"
    if not shutil.which("npm"):
        return unavailable("npm not installed", source)
    result = subprocess.run(["npm", "outdated", "--json"], cwd=ROOT / "e2e", capture_output=True, text=True, timeout=TIMEOUT)
    data = json.loads(result.stdout or "{}")
    if "error" in data:
        raise RuntimeError(data["error"].get("summary", "npm error"))
    behind = [
        f"{name} {info.get('current')} -> {info.get('latest')}"
        for name, info in sorted(data.items())
        if release(info.get("current")) <= release(info.get("latest"))
    ]
    return fact(behind, source)


def release(version):
    base = (version or "").split("-")[0]
    return tuple(int(part) for part in base.split(".") if part.isdigit())


def dependencies():
    jobs = {"cargo_audit": cargo_audit, "cargo_outdated": cargo_outdated, "npm_outdated": npm_outdated}
    with ThreadPoolExecutor(3) as pool:
        futures = {key: pool.submit(guarded, key, job) for key, job in jobs.items()}
        return {key: future.result() for key, future in futures.items()}


def sql(query):
    binary = ROOT / "target/debug/webserver"
    if not binary.exists():
        raise RuntimeError("target/debug/webserver not built (status never compiles)")
    output = run([str(binary), "sql", query], timeout=20)
    return [json.loads(line) for line in output.splitlines() if line.startswith("{")]


def product_signals():
    source = "scripts/sql.sh (its binary, target/debug/webserver sql; read-only)"
    counts = sql(
        "SELECT (SELECT count(*) FROM api_feedback) AS feedback_total,"
        " (SELECT count(*) FROM api_feedback WHERE created_at > now() - interval '7 days') AS feedback_7d,"
        " (SELECT max(created_at)::date FROM api_feedback) AS feedback_latest,"
        " (SELECT count(*) FROM users) AS users,"
        " (SELECT count(*) FROM account_events WHERE created_at > now() - interval '7 days') AS events_7d"
    )[0]
    themes = sql("SELECT category, coalesce(problem_code, '-') AS problem_code, coalesce(endpoint, '-') AS endpoint, count(*) AS n,"
                 " max(created_at)::date AS latest FROM api_feedback GROUP BY 1, 2, 3 ORDER BY n DESC, latest DESC LIMIT 8")
    recent = sql("SELECT public_id, created_at::date AS day, category, left(regexp_replace(message, '\\s+', ' ', 'g'), 140) AS message"
                 " FROM api_feedback ORDER BY created_at DESC LIMIT 5")
    for row in recent:
        row["message"] = feedback_triage.scrub(row["message"])
    try:
        queue = feedback_triage.queue_from_database()
        triage = {**queue["counts"], "pending_spec_changes": len(queue["pending_spec_changes"])}
    except (RuntimeError, ValueError) as error:
        triage = {"unavailable": str(error)[:200]}
    return fact({"counts": counts, "triage": triage, "themes": themes, "recent_untrusted": recent}, source)


def commitments():
    memory = memory_dir()
    if not memory.exists():
        return unavailable("memory directory missing", str(memory))
    found = []
    for path in sorted(memory.glob("*.md")):
        if path.name == "MEMORY.md":
            continue
        text = path.read_text()
        modified = re.search(r"modified:\s*(\S+)", text)
        recorded = modified.group(1)[:10] if modified else datetime.fromtimestamp(path.stat().st_mtime).strftime("%Y-%m-%d")
        body = text.split("---", 2)[-1]
        for sentence in re.split(r"(?<=[.!?])\s+|\n+", body):
            if COMMITMENT.search(sentence) and not NOT_COMMITMENT.search(sentence):
                dated = re.search(r"\b20\d\d-\d\d-\d\d\b", sentence)
                when = dated.group(0) if dated else recorded
                found.append({"file": path.name, "recorded": when, "age_days": (date.today() - date.fromisoformat(when)).days, "text": sentence.strip()[:220]})
    return fact(found, f"{memory}/*.md sentences matching {COMMITMENT.pattern}")


def dev_server():
    with socket.socket() as probe:
        probe.settimeout(0.5)
        listening = probe.connect_ex(("127.0.0.1", 3000)) == 0
    return fact(listening, "TCP connect to 127.0.0.1:3000")


def check_running():
    found = subprocess.run(["pgrep", "-f", "check.sh"], capture_output=True, text=True).stdout.split()
    return fact(bool(found), "pgrep -f check.sh (rows from the last check run are in flux while true)")


def numbers_of(snapshot):
    flat = {}

    def walk(prefix, value):
        if isinstance(value, dict) and "source" in value and "value" in value:
            walk(prefix, value["value"])
        elif isinstance(value, dict):
            for key, inner in value.items():
                walk(f"{prefix}.{key}" if prefix else key, inner)
        elif isinstance(value, list):
            flat[f"{prefix}.count"] = len(value)
        elif isinstance(value, (int, float)) and not isinstance(value, bool):
            flat[prefix] = value
        elif isinstance(value, str) and re.fullmatch(r"\d+/\d+", value):
            passed, total = value.split("/")
            flat[prefix] = round(int(passed) / int(total), 2) if int(total) else None

    walk("", {key: value for key, value in snapshot.items() if key not in ("generated_at", "delta", "numbers")})
    return {key: value for key, value in flat.items() if "age_hours" not in key and "age_days" not in key}


def previous_snapshot(today):
    files = sorted(SNAPSHOTS.glob("*.json"))
    earlier = [path for path in files if path.stem < today]
    pick = earlier[-1] if earlier else (files[-1] if files else None)
    return json.loads(pick.read_text()) if pick else None


def delta(current, previous):
    if not previous:
        return {"since": None}
    before = previous.get("numbers", {})
    changes = {key: {"before": before[key], "now": value, "change": round(value - before[key], 2)} for key, value in current.items()
               if isinstance(before.get(key), (int, float)) and value is not None and value != before[key]}
    return {"since": previous.get("generated_at"), "changed": changes}


def main():
    today = date.today().isoformat()
    tasks = {"delivery": delivery, "ci": ci, "specs": specs, "size": size_and_shape, "checks": checks,
             "conventions_debt": conventions_debt, "dependencies": dependencies,
             "product": product_signals, "commitments": commitments, "dev_server": dev_server, "check_running": check_running}
    with ThreadPoolExecutor(len(tasks)) as pool:
        futures = {key: pool.submit(guarded, key, task) for key, task in tasks.items()}
        snapshot = {key: future.result() for key, future in futures.items()}
    snapshot["generated_at"] = datetime.now().isoformat(timespec="seconds")
    numbers = numbers_of(snapshot)
    snapshot["delta"] = delta(numbers, previous_snapshot(today))
    snapshot["numbers"] = numbers
    SNAPSHOTS.mkdir(parents=True, exist_ok=True)
    (SNAPSHOTS / f"{today}.json").write_text(json.dumps({"generated_at": snapshot["generated_at"], "numbers": numbers}, indent=1) + "\n")
    print(json.dumps(snapshot, indent=1, default=str))


if __name__ == "__main__":
    main()
