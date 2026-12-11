import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

from file_text import read

ROUTE_PREFIXES = (
    "account", "login", "logout", "register", "reset-password", "verify-email",
    "passkey-setup", "passkeys", "docs", "api", "styleguide", "about", "theme",
)
ROUTE_LITERAL = re.compile(r'"/(?:' + "|".join(map(re.escape, ROUTE_PREFIXES)) + r')(?:[/#?"{])')
LIMIT_LITERAL = re.compile(r'"[^"\n]*\b\d+ ?(?:characters|KB|MB|hours?|minutes?|days?|seconds?)\b[^"\n]*"')
LIMIT_TEST = re.compile(r"fn \w*(?:match(?:es)?_the_limits?|matches_the_lifetime)\w*\(")
PATH_ALLOWED = {"src/auth/token_purpose.rs", "src/api/catalog.rs", "src/routes.rs"}
LIMIT_ALLOWED_PREFIXES = ("src/pages/styleguide",)
SQL = re.compile(r'"\s*(SELECT|INSERT|UPDATE|DELETE|WITH)\b')

problems = []
for path in sorted((ROOT / "src").rglob("*.rs")):
    relative = path.relative_to(ROOT).as_posix()
    if path.name in ("tests.rs", "testing.rs"):
        continue
    text = read(path)
    code = text.split("#[cfg(test)]\nmod tests", 1)[0]
    has_limit_test = bool(LIMIT_TEST.search(text))
    if not (ROUTE_LITERAL.search(code) or LIMIT_LITERAL.search(code)):
        continue
    in_attribute = False
    for number, line in enumerate(code.splitlines(), start=1):
        stripped = line.strip()
        if re.match(r"#\[(page|route|layout)\b", stripped):
            in_attribute = not stripped.endswith(")]")
            continue
        if in_attribute:
            in_attribute = not stripped.endswith(")]")
            continue
        if relative not in PATH_ALLOWED and ROUTE_LITERAL.search(line) and "const PATH:" not in line:
            problems.append(f"{relative}:{number}: hard-coded app path; use href!(handler) or AccountTab/AccountSection")
        if (
            LIMIT_LITERAL.search(line)
            and not SQL.search(line)
            and not relative.startswith(LIMIT_ALLOWED_PREFIXES)
            and not has_limit_test
        ):
            problems.append(f"{relative}:{number}: a limit is written into a message; add a *_matches_the_limit test that checks it against its constant")

COMPONENTS_DOC = ROOT / ".claude/rules/components.md"
STYLEGUIDE = ROOT / "src/pages/styleguide"
APP_CSS = read(ROOT / "assets/css/app.css")
components_doc = read(COMPONENTS_DOC)
styleguide_code = "\n".join(read(path) for path in STYLEGUIDE.rglob("*.rs"))
for path in sorted((ROOT / "src/components").glob("*.rs")):
    if "#[component]" not in read(path):
        continue
    module = path.stem
    css = f"components/{module.replace('_', '-')}.css"
    relative = path.relative_to(ROOT).as_posix()
    if not (ROOT / "assets/css" / css).exists():
        problems.append(f"{relative}: component has no assets/css/{css}")
    elif f'"./{css}"' not in APP_CSS:
        problems.append(f"{relative}: assets/css/{css} isn't imported in assets/css/app.css")
    if f"components::{module}::" not in styleguide_code:
        problems.append(f"{relative}: component has no styleguide demo in src/pages/styleguide/")
    if f"`{module}`" not in components_doc:
        problems.append(f"{relative}: component isn't listed in .claude/rules/components.md")

events_code = "".join(
    read(ROOT / "src/user" / name).split("#[cfg(test)]\nmod tests", 1)[0]
    for name in ("events.rs", "event_groups.rs")
)
plain_kinds = re.findall(r"^    ([A-Z]\w+),$", events_code.split("pub enum AccountEventKind {", 1)[1].split("}", 1)[0], re.M)
event_kinds = {re.sub(r"(?<!^)(?=[A-Z])", "_", kind).lower() for kind in plain_kinds}
event_kinds |= set(re.findall(r'=> "([a-z_]+)"', events_code))


def listed_kinds(table):
    listed = set()
    for path in sorted((ROOT / "migrations").glob("*.sql")):
        for values in re.findall(rf"INSERT INTO {table} \(kind\) VALUES(.*?);", read(path), re.S):
            listed.update(re.findall(r"'([a-z_]+)'", values))
    return listed


stored_event_kinds = listed_kinds("account_event_kinds")
for kind in sorted(event_kinds - stored_event_kinds):
    problems.append(f"src/user/events.rs: event kind `{kind}` isn't in account_event_kinds; add a migration: INSERT INTO account_event_kinds (kind) VALUES ('{kind}');")
for kind in sorted(stored_event_kinds - event_kinds):
    problems.append(f"migrations: account_event_kinds lists `{kind}`, which has no AccountEventKind variant")

job_kinds = set()
for path in (ROOT / "src").rglob("*.rs"):
    job_kinds.update(re.findall(r'const KIND: &\'static str = "([a-z_]+)";', read(path)))
for kind in sorted(job_kinds - listed_kinds("job_kinds")):
    problems.append(f"job kind `{kind}` isn't in job_kinds; add a migration: INSERT INTO job_kinds (kind) VALUES ('{kind}');")

documented = set()
for path in (ROOT / "src").rglob("*.rs"):
    text = read(path)
    for method, api_path in re.findall(r'const METHOD: HttpMethod = HttpMethod::(\w+);\s*const PATH: &\'static str = "([^"]+)"', text):
        documented.add((method.upper(), api_path))
for path in sorted((ROOT / "src/api/v1").rglob("*.rs")):
    for method, api_path in re.findall(r'#\[route\((GET|POST|PATCH|PUT|DELETE) "(/api/v1/[^"]+)"', read(path)):
        if api_path == "/api/v1/openapi.json":
            continue
        if (method, api_path) not in documented:
            problems.append(f"{path.relative_to(ROOT).as_posix()}: {method} {api_path} has no ApiAction listed in src/server/tools.rs, so it's undocumented")

RULE_MAX_BYTES = 4096
RULE_BROAD_GLOBS = {"**", "**/*", "src/**", "src/**/*.rs", "migrations/**", "migrations/*.sql", "e2e/tests/**"}
RULE_REPO_WIDE = {"layout.md", "topcoat.md"}
for path in sorted((ROOT / ".claude/rules").glob("*.md")):
    relative = path.relative_to(ROOT).as_posix()
    text = read(path)
    size = len(text.encode())
    if size > RULE_MAX_BYTES:
        problems.append(f"{relative}: {size} bytes; rule files stay under {RULE_MAX_BYTES} (split it by topic)")
    front = re.match(r"---\n(.*?)\n---\n", text, re.S)
    globs = re.findall(r'^\s*-\s*"([^"]+)"', front.group(1), re.M) if front and "paths:" in front.group(1) else []
    if not globs:
        problems.append(f"{relative}: no `paths` frontmatter, so it loads in every session; name the files it governs")
    if path.name not in RULE_REPO_WIDE:
        for glob in sorted(set(globs) & RULE_BROAD_GLOBS):
            problems.append(f"{relative}: glob `{glob}` loads it for unrelated files; name the files the topic governs")

import changed_specs
import clean_code
import e2e_waits
import module_graph
import safety_checks
import state_machine_walks

problems.extend(clean_code.problems())
problems.extend(e2e_waits.problems())
problems.extend(module_graph.problems())
problems.extend(safety_checks.problems())
problems.extend(state_machine_walks.problems())
for spec in changed_specs.unmapped_specs():
    problems.append(f"e2e/tests/{spec}: add it to an area in scripts/changed_specs.py, or `check-summary.sh --changed` never runs it")

for path in sorted((ROOT / "specs").glob("*.md")):
    status = changed_specs.spec_status(path.name.removesuffix(".md"))
    if status not in ("draft", "approved"):
        problems.append(f"specs/{path.name}: frontmatter needs `status: draft` or `status: approved`")
    name = path.name.removesuffix(".md")
    unbuilt = changed_specs.spec_unbuilt(name)
    scenario_file = ROOT / "e2e/scenarios" / f"{name}.spec.ts"
    written = set(re.findall(r"\b\w*[tT]est\w*\(\s*[\"'`](S\d+)\b", read(scenario_file))) if scenario_file.exists() else set()
    specced = set(re.findall(r"^- (S\d+)\b", read(path), re.M))
    if scenario_file.exists() and specced != written:
        problems.append(f"specs/{path.name}: scenarios {sorted(specced ^ written)} are in the spec or in e2e/scenarios/{name}.spec.ts, not both")
    if unbuilt and status != "approved":
        problems.append(f"specs/{path.name}: `unbuilt:` belongs only on an approved spec (drafts don't run in CI)")
    for item in unbuilt:
        if item not in written:
            problems.append(f"specs/{path.name}: `unbuilt: {item}` names no scenario in e2e/scenarios/{name}.spec.ts")
for path in sorted((ROOT / "e2e/scenarios").glob("*.spec.ts")):
    name = path.name.removesuffix(".spec.ts")
    if not (ROOT / "specs" / f"{name}.md").exists():
        problems.append(f"e2e/scenarios/{path.name}: no specs/{name}.md; scenarios come from a spec (new-spec skill)")
changed = changed_specs.changed_files()
builds_feature = any(path.startswith(("src/", "assets/", "migrations/")) for path in changed)
for path in changed:
    name = changed_specs.scenario_for(path)
    if builds_feature and path.startswith("e2e/scenarios/") and f"specs/{name}.md" not in changed:
        problems.append(f"{path}: changed alongside feature code while specs/{name}.md didn't; the builder never edits scenarios (change the spec first with the new-spec skill, or revert)")

INLINE_STYLE = re.compile(r'(^|[\s<])style\s*=\s*["\'(]', re.M)
for pattern in ("src/**/*.rs", "assets/icons/*.svg", "assets/js/*.js"):
    for path in sorted(ROOT.glob(pattern)):
        text = read(path)
        if not INLINE_STYLE.search(text):
            continue
        for number, line in enumerate(text.splitlines(), 1):
            if INLINE_STYLE.search(line):
                problems.append(f"{path.relative_to(ROOT).as_posix()}:{number}: inline style; put it in a stylesheet and use a class")

PUSH_BLOCKED_KEY = re.compile(r"\b[rs]k_live_[A-Za-z0-9]{10,}")
for pattern in ("src/**/*.rs", "e2e/tests/*.ts", "e2e/scenarios/*.ts", "e2e/support/*.ts", "scripts/*.py", "assets/js/*.js"):
    for path in sorted(ROOT.glob(pattern)):
        text = read(path)
        if not PUSH_BLOCKED_KEY.search(text):
            continue
        for number, line in enumerate(text.splitlines(), 1):
            if PUSH_BLOCKED_KEY.search(line):
                problems.append(f"{path.relative_to(ROOT).as_posix()}:{number}: a Stripe live-key shape, which GitHub push protection refuses; use a made-up value without the prefix")

if problems:
    print("Convention check failed:")
    print("\n".join(f"  {problem}" for problem in problems))
    sys.exit(1)
print("Conventions OK (paths, limits, components, event kinds, job kinds, API registry, clean code, module graph, procedure guards, problem tests, spec areas, feature specs, inline styles, key shapes, rule files, e2e waits)")
