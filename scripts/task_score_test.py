import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import changed_specs
import task_score


class Floor(unittest.TestCase):
    def floor(self, *paths, lines=None):
        return task_score.floor(list(paths), lambda path: (lines or {}).get(path, []))[0]

    def test_styles_docs_and_browser_tests_need_nothing_more(self):
        self.assertEqual(self.floor("assets/css/components/card.css", "docs/deploy.md", "e2e/tests/home.spec.ts"), 1)

    def test_rust_code_is_at_least_a_contained_fix(self):
        self.assertEqual(self.floor("src/pages/home.rs"), 10)

    def test_wording_on_a_page_in_a_sensitive_feature_is_a_contained_fix(self):
        lines = {"src/auth/pages/login.rs": ['-            "Sign in"', '+            "Log in"']}
        self.assertEqual(self.floor("src/auth/pages/login.rs", lines=lines), 10)

    def test_logic_on_a_page_in_a_sensitive_feature_always_asks(self):
        for line in ("+#[procedure]", "+    let due = actions::passkey_prompt_due(env).await?;", "+    session.clear();"):
            lines = {"src/auth/pages/login.rs": [line]}
            self.assertEqual(self.floor("src/auth/pages/login.rs", lines=lines), 70, line)

    def test_email_handling_always_asks(self):
        self.assertEqual(self.floor("src/email.rs"), 70)
        self.assertEqual(self.floor("src/mail.rs"), 70)

    def test_layout_and_the_audit_trail_always_ask(self):
        self.assertEqual(self.floor("src/layout/shell.rs"), 70)
        self.assertEqual(self.floor("src/activity/actions.rs"), 70)

    def test_the_core_is_the_one_changed_specs_names(self):
        for prefix in changed_specs.CORE:
            self.assertEqual(self.floor(f"{prefix}.rs"), 70, prefix)
        self.assertEqual(self.floor("src/main.rs"), 70)

    def test_every_script_always_asks(self):
        self.assertEqual(self.floor("scripts/check_conventions.py"), 70)

    def test_logic_in_a_sensitive_feature_always_asks(self):
        self.assertEqual(self.floor("src/auth/actions.rs"), 70)
        self.assertEqual(self.floor("src/api_tokens/queries.rs"), 70)

    def test_migrations_dependencies_and_ci_always_ask(self):
        for path in ("migrations/20261209_add.sql", "Cargo.lock", ".github/workflows/check.yml", "check.sh"):
            self.assertEqual(self.floor(path), 70, path)

    def test_changes_to_how_sessions_work_always_ask(self):
        for path in ("CLAUDE.md", ".claude/skills/task/SKILL.md", ".claude/rules/worktrees.md", "scripts/land.py"):
            self.assertEqual(self.floor(path), 70, path)

    def test_specs_and_scenarios_are_spec_work(self):
        self.assertEqual(self.floor("specs/plans.md"), 40)
        self.assertEqual(self.floor("e2e/scenarios/plans.spec.ts"), 40)

    def test_the_highest_file_wins_and_is_named(self):
        score, reasons = task_score.floor(["src/pages/home.rs", "src/auth/actions.rs"], lambda _: [])
        self.assertEqual(score, 70)
        self.assertIn("src/auth/actions.rs", reasons[0])


class Verdict(unittest.TestCase):
    def test_the_declared_score_stands_when_the_files_agree(self):
        text = task_score.verdict(6, ["assets/css/components/card.css"], lambda _: [])
        self.assertIn("Score 6", text)
        self.assertIn("--lint", text)

    def test_the_files_can_raise_the_score(self):
        text = task_score.verdict(6, ["src/auth/actions.rs"], lambda _: [])
        self.assertIn("Score 70", text)
        self.assertIn("ask", text)

    def test_the_files_never_lower_it(self):
        text = task_score.verdict(45, ["assets/css/components/card.css"], lambda _: [])
        self.assertIn("Score 45", text)
        self.assertIn("new-spec", text)

    def test_a_spec_build_always_asks(self):
        self.assertIn("spec-builder", task_score.verdict(50, [], lambda _: []))

    def test_workflow_files_ask_but_check_only_what_they_can_affect(self):
        text = task_score.verdict(15, ["scripts/tail_worktrees.py", ".claude/rules/worktree-board.md",
                                       "src/pages/home.rs"], lambda _: [])
        self.assertIn("Score 70", text)
        self.assertIn("--changed", text)
        self.assertIn("always ask", text)
        self.assertNotIn("no flag", text)

    def test_files_that_decide_what_the_check_runs_get_the_full_check(self):
        for path in ("scripts/check-summary.sh", "scripts/changed_specs.py", "check.sh"):
            self.assertIn("no flag", task_score.verdict(15, ["scripts/land.py", path], lambda _: []), path)

    def test_workflow_files_beside_other_always_ask_files_get_the_full_check(self):
        for path in ("src/auth/actions.rs", "migrations/20261209_add.sql", ".github/workflows/check.yml"):
            self.assertIn("no flag", task_score.verdict(15, ["scripts/land.py", path], lambda _: []), path)

    def test_a_declared_score_above_70_gets_the_full_check(self):
        self.assertIn("no flag", task_score.verdict(75, ["src/pages/home.rs"], lambda _: []))
        self.assertIn("no flag", task_score.verdict(90, ["scripts/land.py"], lambda _: []))


class CheckFor(unittest.TestCase):
    def check(self, final, *paths):
        return task_score.check_for(final, list(paths), lambda _: [])

    def test_each_band_names_its_check(self):
        self.assertEqual(self.check(6, "assets/css/components/card.css"), "lint")
        self.assertEqual(self.check(18, "src/pages/home.rs"), "lint")
        self.assertEqual(self.check(39, "src/pages/home.rs"), "lint")
        self.assertEqual(self.check(45, "specs/plans.md"), "changed")
        self.assertEqual(self.check(70, "src/auth/actions.rs"), "full")

    def test_workflow_files_alone_need_the_changed_check(self):
        self.assertEqual(self.check(70, "scripts/land.py", ".claude/rules/worktrees.md"), "changed")

    def test_files_that_decide_what_the_check_runs_need_the_full_check(self):
        self.assertEqual(self.check(70, "scripts/land.py", "scripts/changed_specs.py"), "full")

    def test_a_score_above_70_needs_the_full_check(self):
        self.assertEqual(self.check(75, "scripts/land.py"), "full")


if __name__ == "__main__":
    unittest.main()
