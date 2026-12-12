import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from worktree_fixture import Repos, commit, write

HOOK = Path(__file__).resolve().parent.parent / ".claude" / "hooks" / "worktree-guard.sh"


def edit(path, cwd, tool="Edit"):
    return {"tool_name": tool, "cwd": str(cwd), "tool_input": {"file_path": str(path)}}


def bash(command, cwd):
    return {"tool_name": "Bash", "cwd": str(cwd), "tool_input": {"command": command}}


class GuardTest(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.main = self.repos.main
        self.tree = self.repos.worktree("task")

    def run_hook(self, payload, project_dir=None, **env):
        environment = {key: value for key, value in os.environ.items() if key != "CLAUDE_ALLOW_MAIN_EDITS"}
        environment["CLAUDE_PROJECT_DIR"] = str(project_dir or self.main)
        environment.update(env)
        return subprocess.run(["bash", str(HOOK)], input=json.dumps(payload), capture_output=True,
                              text=True, env=environment)

    def assertBlocked(self, payload, mentioning, **kwargs):
        result = self.run_hook(payload, **kwargs)
        self.assertEqual(result.returncode, 2, f"not blocked: {payload}")
        self.assertIn(mentioning, result.stderr)

    def assertAllowed(self, payload, **kwargs):
        result = self.run_hook(payload, **kwargs)
        self.assertEqual(result.returncode, 0, f"blocked: {payload}\n{result.stderr}")


class EditsInTheMainCheckout(GuardTest):
    def test_editing_a_tracked_file_is_blocked(self):
        self.assertBlocked(edit(self.main / "README.md", self.main), "EnterWorktree")

    def test_creating_a_file_in_a_new_folder_is_blocked(self):
        self.assertBlocked(edit(self.main / "src" / "new" / "thing.rs", self.main, "Write"), "EnterWorktree")

    def test_a_session_started_in_a_worktree_still_cannot_edit_the_main_checkout(self):
        self.assertBlocked(edit(self.main / "README.md", self.tree), "EnterWorktree", project_dir=self.tree)

    def test_ignored_files_are_allowed(self):
        self.assertAllowed(edit(self.main / "local.txt", self.main))

    def test_the_user_can_turn_the_guard_off(self):
        self.assertAllowed(edit(self.main / "README.md", self.main), CLAUDE_ALLOW_MAIN_EDITS="1")


class EditsElsewhere(GuardTest):
    def test_editing_in_a_worktree_is_allowed(self):
        self.assertAllowed(edit(self.tree / "README.md", self.tree))

    def test_files_outside_any_repository_are_allowed(self):
        with tempfile.TemporaryDirectory() as outside:
            self.assertAllowed(edit(Path(outside) / "notes.md", self.main, "Write"))

    def test_another_repositorys_main_checkout_is_allowed(self):
        other = Repos()
        self.addCleanup(other.close)
        self.assertAllowed(edit(other.main / "README.md", self.main))


class CommandsInTheMainCheckout(GuardTest):
    def test_git_commands_that_change_the_checkout_are_blocked(self):
        for command in ["git commit -m x", "git add README.md", "rtk git stash",
                        "git status && git checkout -- README.md", "git merge --ff-only origin/main"]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.main), "EnterWorktree")

    def test_git_with_global_options_or_inside_other_commands_is_blocked(self):
        for command in ["git -c core.editor=true commit -m x", "git --no-pager add README.md",
                        "if true; then git commit -m x; fi", "bash -c 'git commit -m x'"]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.main), "EnterWorktree")

    def test_git_aimed_at_the_main_checkout_from_anywhere_is_blocked(self):
        for cwd in [self.tree, self.repos.root]:
            with self.subTest(cwd=cwd):
                self.assertBlocked(bash(f"git -C {self.main} commit -m x", cwd), "EnterWorktree")
        self.assertBlocked(bash("git -C ../.. add README.md", self.tree), "EnterWorktree")

    def test_reading_git_is_allowed(self):
        for command in ["git status --short", "git log --oneline -5", "git diff --stat", "rtk git show HEAD"]:
            with self.subTest(command=command):
                self.assertAllowed(bash(command, self.main))

    def test_git_aimed_at_a_worktree_is_allowed(self):
        self.assertAllowed(bash(f"git -C {self.tree} commit -m x", self.main))

    def test_commands_that_rewrite_files_are_blocked(self):
        for command in ["topcoat fmt --rustfmt src/main.rs", "cargo fmt", "scripts/sqlx-prepare.sh",
                        "sqlx migrate add create_things"]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.main), "EnterWorktree")

    def test_formatting_another_repository_by_its_manifest_is_allowed(self):
        other = Repos()
        self.addCleanup(other.close)
        for command in [f"cargo fmt --manifest-path {other.main}/Cargo.toml --all",
                        f"cargo fmt --all --manifest-path={other.main}/Cargo.toml"]:
            with self.subTest(command=command):
                self.assertAllowed(bash(command, self.main))

    def test_a_foreign_manifest_cannot_carry_a_format_of_this_checkout(self):
        other = Repos()
        self.addCleanup(other.close)
        elsewhere = f"--manifest-path {other.main}/Cargo.toml"
        for command in [f"cargo fmt --manifest-path {self.main}/Cargo.toml",
                        "cargo fmt --manifest-path Cargo.toml",
                        "cargo fmt --manifest-path $ELSEWHERE/Cargo.toml",
                        f"cargo fmt {elsewhere} && cargo fmt",
                        f"cargo fmt {elsewhere} & cargo fmt",
                        f"cargo fmt {elsewhere} $(cargo fmt)",
                        f"cargo fmt {elsewhere} `cargo fmt`",
                        f"cargo fmt {elsewhere} -- src/main.rs",
                        f"topcoat fmt {elsewhere} src/main.rs",
                        f"cargo fmt {elsewhere} --manifest-path {self.main}/Cargo.toml",
                        f'cargo fmt --manifest-path "{other.main}/a b/../../project/Cargo.toml"',
                        f"cargo fmt --manifest-path {other.main}/../../{self.main.parent.name}/project/Cargo.toml"]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.main), "EnterWorktree")

    def test_checking_formatting_is_allowed(self):
        for command in ["cargo fmt --check", "topcoat fmt --check src/main.rs"]:
            with self.subTest(command=command):
                self.assertAllowed(bash(command, self.main))


class CommandsInAWorktree(GuardTest):
    def test_git_commands_are_allowed(self):
        for command in ["git commit -m x", "git add -A", "git push -u origin worktree-task"]:
            with self.subTest(command=command):
                self.assertAllowed(bash(command, self.tree))

    def test_pushing_to_main_by_hand_is_blocked(self):
        for command in ["git push origin HEAD:main", "git push origin main", "git push origin HEAD:refs/heads/main",
                        "git push origin +HEAD:main", "git -C . push origin main:main"]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.tree), "land.py")

    def test_pushing_a_branch_named_like_main_is_allowed(self):
        self.assertAllowed(bash("git push -u origin worktree-main-fix", self.tree))

    def test_the_dev_server_is_blocked(self):
        self.assertBlocked(bash("topcoat dev", self.tree), "verify")

    def test_migrating_the_shared_dev_database_is_blocked(self):
        self.assertBlocked(bash("sqlx migrate run", self.tree), "worktree-database.sh")

    def test_migrating_a_named_database_is_allowed(self):
        for command in ["DATABASE_URL=postgres://localhost/app_task_build sqlx migrate run",
                        "sqlx migrate run --database-url postgres://localhost/app_task_build"]:
            with self.subTest(command=command):
                self.assertAllowed(bash(command, self.tree))

    def test_mentioning_database_url_elsewhere_does_not_unlock_sqlx(self):
        self.assertBlocked(bash("echo DATABASE_URL=x; sqlx migrate run", self.tree), "worktree-database.sh")

    def test_preparing_query_data_against_the_dev_database_is_blocked(self):
        self.assertBlocked(bash("cargo sqlx prepare", self.tree), "worktree-database.sh")
        self.assertAllowed(bash("scripts/sqlx-prepare.sh", self.tree))


class HeredocText(GuardTest):
    def test_quoted_text_fed_straight_to_a_known_program_is_not_a_command(self):
        for command in ["python3 scripts/work_queue.py add <<'EOF'\n{\"brief\": \"run scripts/sqlx-prepare.sh, then cargo fmt\"}\nEOF",
                        "python3 scripts/work_queue.py add \\\n  <<'EOF'\ncargo fmt\nEOF",
                        "python3 scripts/work_queue.py add <<'EOF' >/dev/null 2>&1\ncargo fmt\nEOF",
                        "gh pr create --body-file - <<'EOF'\nRun scripts/sqlx-prepare.sh first\nEOF"]:
            with self.subTest(command=command):
                self.assertAllowed(bash(command, self.main))
        for command in ["git status --short && python3 scripts/work_queue.py park 25 <<'EOF'\n{\"why\": \"sqlx migrate run\"}\nEOF",
                        'git commit -F - <<-"END"\n\tNever git push origin main by hand\n\tEND',
                        "git -C . commit -F - <<\\EOF 2>&1 && git log -1\ntopcoat dev\nEOF",
                        "git commit -m \"$(cat <<'EOF'\nApply it with sqlx migrate run\nEOF\n)\""]:
            with self.subTest(command=command):
                self.assertAllowed(bash(command, self.tree))

    def test_text_fed_to_any_other_program_is_still_checked(self):
        for command in ["cat <<'EOF'\ncargo fmt\nEOF", "bash <<'EOF'\nscripts/sqlx-prepare.sh\nEOF",
                        "bash<<'EOF'\ncargo fmt\nEOF", "bash \\\n  <<'EOF'\ncargo fmt\nEOF",
                        "python3 - <<'EOF'\nimport os; os.system('cargo fmt')\nEOF",
                        "python3 scripts/../x.py <<'EOF'\ncargo fmt\nEOF", "cat > r.sh <<'EOF'\ncargo fmt\nEOF",
                        "sudo -s <<'EOF'\ncargo fmt\nEOF", "cat <<'EOF' | $SHELL\ncargo fmt\nEOF",
                        "git -c alias.x='!sh' x <<'EOF'\ncargo fmt\nEOF",
                        "gh alias set --shell x - <<'EOF'\ncargo fmt\nEOF",
                        "eval \"$(cat <<'EOF'\ncargo fmt\nEOF\n)\""]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.main), "EnterWorktree")

    def test_text_that_can_run_is_still_checked(self):
        for command in ["python3 scripts/work_queue.py add <<EOF\n$(cargo fmt)\nEOF",
                        "python3 scripts/work_queue.py add <<EOF\n`cargo fmt`\nEOF",
                        "python3 scripts/work_queue.py add <<'EOF' | bash\ncargo fmt\nEOF",
                        "python3 scripts/work_queue.py add <<'EOF' \\\n| bash\ncargo fmt\nEOF",
                        "python3 scripts/work_queue.py add <<'EOF' |\ncargo fmt\nEOF\nbash",
                        "python3 scripts/work_queue.py add <<'A'; bash <<'B'\nx\nA\ncargo fmt\nB",
                        "python3 scripts/work_queue.py add <<'EOF' > >(bash)\ncargo fmt\nEOF",
                        "python3 scripts/work_queue.py add $(case 1 in 1) sh <<'EOF'\ncargo fmt\nEOF\n;; esac)",
                        "python3 scripts/work_queue.py add <<'EOF' > run.sh\ncargo fmt\nEOF\nbash run.sh"]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.main), "EnterWorktree")

    def test_what_only_looks_like_a_heredoc_is_still_checked(self):
        for command in ['echo "<<EOF"\ngit add README.md\nEOF', "echo '<<EOF'\ngit add README.md\nEOF",
                        "echo $((1<<N))\ngit add README.md\nN", "echo $(( 1 << N ))\ngit add README.md\nN",
                        "echo x # <<EOF\ngit add README.md\nEOF",
                        "echo $(true)#'\npython3 scripts/work_queue.py add <<'EOF' #'\ncargo fmt\nEOF",
                        "python3 scripts/work_queue.py add <<'EOF' \"$(\ncargo fmt\nEOF\n)\"",
                        "python3 scripts/work_queue.py add $[ 1 << \"N\" ]\ncargo fmt\nN",
                        "python3 scripts/work_queue.py add ${x:-<<'EOF' }\ncargo fmt\nEOF",
                        "python3 scripts/work_queue.py add <<'EOF'\ncargo fmt",
                        "python3 scripts/work_queue.py add <<'EOF'\nEOF is not alone here\nEOF\ngit add README.md",
                        "python3 scripts/work_queue.py add <<'EOF'\nnothing\nEOF\ncargo fmt",
                        "python3 scripts/work_queue.py add <<< 'text'\ncargo fmt",
                        "scripts/sqlx-prepare.sh <<'EOF'\nnothing\nEOF"]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.main), "EnterWorktree")

    def test_text_given_to_git_any_other_way_is_still_checked(self):
        for command in ["cd x; (git commit -F - <<'EOF'\ntopcoat dev\nEOF\n)",
                        "git commit -m \"$(cat <<'EOF' > r.sh\ntopcoat dev\nEOF\n)\"",
                        "git commit -m \"$(cat <<'EOF' | sh\ntopcoat dev\nEOF\n)\"",
                        "git commit -m \"$(cat <<'EOF'\ntopcoat dev\nEOF\n)\" | bash",
                        "git commit -m $'a\\' <<'X'\n'; topcoat dev\nX",
                        "echo \"x\ngit commit -F - <<'EOF'\n\"; topcoat dev\nEOF"]:
            with self.subTest(command=command):
                self.assertBlocked(bash(command, self.tree), "dev server")


class HookFiles(unittest.TestCase):
    def test_every_hook_in_the_settings_is_executable(self):
        settings = (HOOK.parent.parent / "settings.json").read_text()
        hooks = sorted(set(re.findall(r"\.claude/hooks/([\w.-]+\.sh)", settings)))
        self.assertIn("worktree-ready.sh", hooks)
        for name in hooks:
            with self.subTest(hook=name):
                self.assertTrue(os.access(HOOK.parent / name, os.X_OK))


class FileRulesInAWorktree(GuardTest):
    def test_a_committed_migration_in_a_worktree_is_protected(self):
        files_hook = HOOK.parent / "guard-files.sh"
        write(self.tree / "migrations" / "1_start.sql", "SELECT 1;\n")
        commit(self.tree, "Add a migration")
        payload = edit(self.tree / "migrations" / "1_start.sql", self.tree)

        result = subprocess.run(["bash", str(files_hook)], input=json.dumps(payload), capture_output=True,
                                text=True, env={**os.environ, "CLAUDE_PROJECT_DIR": str(self.main)})

        self.assertEqual(result.returncode, 2)
        self.assertIn("committed migration", result.stderr)


if __name__ == "__main__":
    unittest.main()
