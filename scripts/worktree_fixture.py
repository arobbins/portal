import atexit
import functools
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

TEMPLATE_VARIABLE = "WORKTREE_FIXTURE_TEMPLATE"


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


def build_template():
    folder = tempfile.TemporaryDirectory()
    root = Path(folder.name).resolve()
    remote, main = root / "remote.git", root / "project"
    git(root, "init", "-q", "--bare", "-b", "main", str(remote))
    git(root, "clone", "-q", str(remote), str(main))
    configure(main)
    write(main / "README.md", "start\n")
    write(main / ".gitignore", "local.txt\n.claude/worktrees/\n")
    commit(main, "Start")
    git(main, "push", "-q", "-u", "origin", "main")
    return folder, root


@functools.lru_cache(maxsize=None)
def template():
    shared = os.environ.get(TEMPLATE_VARIABLE)
    if shared:
        return None, Path(shared)
    folder, root = build_template()
    atexit.register(folder.cleanup)
    return folder, root


class Repos:
    def __init__(self):
        _, template_root = template()
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name).resolve()
        self.remote = self.root / "remote.git"
        self.main = self.root / "project"
        shutil.copytree(template_root, self.root, symlinks=True, dirs_exist_ok=True)
        config = self.main / ".git" / "config"
        config.write_text(config.read_text().replace(str(template_root), str(self.root)))

    def worktree(self, name):
        path = self.main / ".claude" / "worktrees" / name
        git(self.main, "fetch", "-q", "origin")
        git(self.main, "worktree", "add", "-q", "-b", f"worktree-{name}", str(path), "origin/main")
        return path

    def remote_main(self):
        return git(self.main, "ls-remote", str(self.remote), "refs/heads/main").split()[0]

    def close(self):
        self._tmp.cleanup()
