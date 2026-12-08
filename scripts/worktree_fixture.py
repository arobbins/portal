import subprocess
import tempfile
from pathlib import Path


def git(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def commit(cwd, subject, *paths):
    git(cwd, "add", *(paths or ["-A"]))
    git(cwd, "commit", "-q", "-m", subject)
    return git(cwd, "rev-parse", "HEAD")


def configure(cwd):
    git(cwd, "config", "user.name", "Test")
    git(cwd, "config", "user.email", "test@example.test")
    git(cwd, "config", "commit.gpgsign", "false")
    git(cwd, "config", "core.hooksPath", "/dev/null")


class Repos:
    def __init__(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name).resolve()
        self.remote = self.root / "remote.git"
        self.main = self.root / "project"
        git(self.root, "init", "-q", "--bare", "-b", "main", str(self.remote))
        git(self.root, "clone", "-q", str(self.remote), str(self.main))
        configure(self.main)
        write(self.main / "README.md", "start\n")
        write(self.main / ".gitignore", "local.txt\n.claude/worktrees/\n")
        commit(self.main, "Start")
        git(self.main, "push", "-q", "-u", "origin", "main")

    def worktree(self, name):
        path = self.main / ".claude" / "worktrees" / name
        git(self.main, "fetch", "-q", "origin")
        git(self.main, "worktree", "add", "-q", "-b", f"worktree-{name}", str(path), "origin/main")
        return path

    def remote_main(self):
        return git(self.main, "ls-remote", str(self.remote), "refs/heads/main").split()[0]

    def close(self):
        self._tmp.cleanup()
