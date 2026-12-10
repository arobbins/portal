import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPECS = ROOT / "e2e" / "tests"
SCENARIOS = ROOT / "e2e" / "scenarios"
FEATURE_SPECS = ROOT / "specs"

AREAS = {
    "src/auth/": ["auth", "register", "verify-email", "reset-password", "change-password",
                  "change-email", "delete-account", "login-limits", "passkey-setup", "back-button", "autocomplete", "devices", "admin", "no-javascript"],
    "src/passkeys/": ["passkeys", "passkey-setup", "change-email", "delete-account"],
    "src/devices/": ["devices", "auth", "change-password", "change-email", "notifications"],
    "src/activity/": ["devices", "admin"],
    "src/admin/": ["admin", "api-feedback"],
    "src/profile/": ["profile", "change-email", "delete-account", "api-profile"],
    "src/api_tokens/": ["api-tokens", "api-mcp", "api-profile"],
    "src/api/": ["api-docs", "api-mcp", "api-profile", "api-tokens", "api-feedback"],
    "src/mcp": ["api-mcp", "api-feedback", "mcp-conformance"],
    "e2e/conformance/": ["mcp-conformance"],
    "src/feedback": ["api-feedback"],
    "src/data_export": ["profile", "delete-account"],
    "src/account/": ["account-tabs", "security", "change-password", "mobile", "settings"],
    "src/user/": ["profile", "change-email", "delete-account", "register"],
    "src/pages/": ["home", "styleguide", "components", "not-found", "webtransport"],
    "src/components/": ["components", "styleguide", "form-inputs", "toaster", "notice", "state-machines", "pricing", "accessibility", "no-javascript"],
    "src/layout": ["mobile", "theme", "home", "accessibility", "performance"],
    "src/assets": ["performance", "security"],
    "src/theme": ["theme", "state-machines"],
    "src/flash": ["flash", "toaster"],
    "src/rate_limit": ["login-limits"],
    "src/preferences/": ["settings", "notifications", "no-javascript"],
    "src/two_factor/": ["two-factor", "auth", "reset-password"],
    "src/oauth/": ["connected-apps"],
    "src/billing/": ["pricing", "payment-confirmation"],
    "src/time_zone": ["settings", "devices", "admin"],
    "assets/css/": ["styleguide", "components", "mobile", "theme", "state-machines", "accessibility", "performance", "no-javascript"],
    "assets/js/passkeys": ["passkeys", "passkey-setup", "change-email", "delete-account", "connected-apps"],
}
AREA_SCENARIOS = {
    "src/auth/": ["change-email", "reset-password"],
    "src/profile/": ["change-email"],
    "src/two_factor/": ["reset-password"],
    "src/billing/": ["choose-a-plan", "plan-entitlements"],
    "src/stripe": ["choose-a-plan"],
    "src/entitlement": ["plan-entitlements"],
    "src/oauth/": ["connect-an-ai-assistant", "plan-entitlements", "use-from-any-ai-assistant"],
    "src/mcp": ["connect-an-ai-assistant", "use-from-any-ai-assistant"],
    "src/pages/": ["use-from-any-ai-assistant"],
    "src/deliverability/": ["email-deliverability"],
    "src/postmark": ["email-deliverability"],
    "src/data_export": ["export-my-data"],
    "src/preferences/": ["newsletters"],
    "src/activity/": ["recent-activity"],
    "src/terms/": ["terms-and-privacy"],
}
CORE = ("src/web", "src/server", "src/app", "src/env", "src/config", "src/action", "src/routes", "src/jobs",
        "src/layout", "src/main")
BUILD = ("Cargo", "build.rs", "rust-toolchain.toml", ".cargo/config", "migrations/", "e2e/support/", "e2e/playwright",
         "e2e/package", "assets/js/")
EVERYTHING = tuple(prefix for prefix in CORE if prefix not in AREAS) + BUILD
STEP_TRIGGERS = {
    "deps": ("Cargo.toml", "Cargo.lock", "deny.toml", ".cargo/"),
    "scripts": ("scripts/", ".claude/hooks/", ".claude/settings.json"),
}
NOT_RUST = ("e2e/", "specs/", "docs/", ".claude/", ".github/", "README", "CLAUDE.md", "SECURITY.md", "LICENSE",
            "scripts/")
RUST_FILES = ("scripts/sqlx-prepare.sh", "scripts/test_runner.py", "scripts/worktree_postgres.py", "scripts/coverage.py",
              "scripts/state_machine", "scripts/worktree-database.sh", "docs/mcp-clients/", ".claude/state-machines.md")
EVERY_STEP = ("check.sh", "scripts/check-summary.sh", "scripts/changed_specs.py")
IGNORED = (".claude/", "scripts/", "README", ".sqlx/", "e2e/screenshots/", "src/sql_console", "src/seed")


def unmapped_specs():
    mapped = {spec for specs in AREAS.values() for spec in specs}
    return sorted(path.name for path in SPECS.glob("*.spec.ts")
                  if path.name.removesuffix(".spec.ts") not in mapped)


def spec_field(name, key):
    path = FEATURE_SPECS / f"{name}.md"
    if not path.exists():
        return None
    front = re.match(r"---\n(.*?)\n---\n", path.read_text(), re.S)
    value = re.search(rf"^{key}:\s*(.*?)\s*$", front.group(1), re.M) if front else None
    return value.group(1) if value else None


def spec_status(name):
    value = spec_field(name, "status")
    return value if value and re.fullmatch(r"\w+", value) else None


def spec_unbuilt(name):
    return [item for item in re.split(r"[\s,]+", spec_field(name, "unbuilt") or "") if item]


def approved_scenarios():
    return sorted(path.name.removesuffix(".spec.ts") for path in SCENARIOS.glob("*.spec.ts")
                  if spec_status(path.name.removesuffix(".spec.ts")) == "approved")


def scenario_for(path):
    if path.startswith("specs/") and path.endswith(".md"):
        return Path(path).name.removesuffix(".md")
    if path.startswith("e2e/scenarios/") and path.endswith(".spec.ts"):
        return Path(path).name.removesuffix(".spec.ts")
    return None


def git_files(root, *args):
    return subprocess.run(["git", *args], cwd=root, capture_output=True, text=True, check=True).stdout.split()


def changed_files(root=ROOT):
    since = os.environ.get("CHANGED_SINCE")
    committed = git_files(root, "diff", "--name-only", f"{since}...HEAD") if since else []
    tracked = git_files(root, "diff", "--name-only", "HEAD")
    untracked = git_files(root, "ls-files", "--others", "--exclude-standard")
    return list(dict.fromkeys(committed + tracked + untracked))


def is_ignored(path):
    return (path.startswith(IGNORED) or path.endswith(".rs") and "/tests" in path
            or path.endswith(("tests.rs", "testing.rs")))


def scenarios_for(path):
    if is_ignored(path):
        return set()
    return {name for prefix, names in AREA_SCENARIOS.items() if path.startswith(prefix)
            for name in names}


def specs_for(path):
    if scenario_for(path):
        return set()
    if path.startswith("e2e/tests/") and path.endswith(".spec.ts"):
        return {Path(path).name.removesuffix(".spec.ts")}
    if is_ignored(path):
        return set()
    if path.startswith(EVERYTHING):
        return None
    matches = [specs for prefix, specs in AREAS.items() if path.startswith(prefix)]
    if not matches and path.startswith(("src/", "assets/")):
        return None
    return {spec for specs in matches for spec in specs}


def steps(paths):
    if any(path.startswith(EVERY_STEP) for path in paths):
        return set(STEP_TRIGGERS) | {"rust"}
    found = {step for step, prefixes in STEP_TRIGGERS.items() if any(path.startswith(prefixes) for path in paths)}
    if any(not path.startswith(NOT_RUST) or path.startswith(RUST_FILES) for path in paths):
        found.add("rust")
    return found


def main():
    if sys.argv[1:] == ["--steps"]:
        print(" ".join(sorted(steps(changed_files()))))
        return
    wanted = set()
    scenarios = set()
    for path in changed_files():
        scenarios.add(scenario_for(path))
        scenarios |= scenarios_for(path)
        specs = specs_for(path)
        if specs is None:
            print("ALL")
            return
        wanted |= specs
    existing = sorted(spec for spec in wanted if (SPECS / f"{spec}.spec.ts").exists())
    approved = sorted(scenarios & set(approved_scenarios()))
    print(" ".join([f"tests/{spec}.spec.ts" for spec in existing]
                   + [f"scenarios/{name}.spec.ts" for name in approved]))


if __name__ == "__main__":
    sys.exit(main())
