import os
import shutil
import subprocess
import unittest
from pathlib import Path

from worktree_fixture import Repos, commit, git, write

ROOT = Path(__file__).resolve().parent.parent
DATABASE = "#!/usr/bin/env bash\nsed -n 's/^DATABASE_URL=//p' .env | grep .\n"
URL = "DATABASE_URL=postgres://app@localhost/app_dev\n"


def executable(path, text):
    write(path, text)
    path.chmod(0o755)


class PlainWorktree(unittest.TestCase):
    def setUp(self):
        self.repos = Repos()
        self.addCleanup(self.repos.close)
        self.main = self.repos.main
        scripts = self.main / "scripts"
        scripts.mkdir()
        shutil.copy(ROOT / "scripts" / "worktree-setup.sh", scripts / "worktree-setup.sh")
        executable(scripts / "worktree-target.sh", "#!/usr/bin/env bash\n")
        executable(scripts / "worktree-database.sh", DATABASE)
        write(self.main / ".worktreeinclude", ".env\ne2e/node_modules/\n")
        write(self.main / ".gitignore", "local.txt\n.claude/worktrees/\n.env\ne2e/node_modules/\ntarget/\n")
        commit(self.main, "Add the setup")
        git(self.main, "push", "-q", "origin", "main")
        write(self.main / ".env", URL)
        write(self.main / "e2e" / "node_modules" / "pkg" / "index.js", "module.exports = 1;\n")
        self.bin = self.repos.root / "bin"
        executable(self.bin / "npm", "#!/usr/bin/env bash\n")
        executable(self.bin / "node", "#!/usr/bin/env bash\n")
        self.tree = self.repos.worktree("plain")

    def setup_worktree(self):
        result = subprocess.run(["bash", str(self.tree / "scripts" / "worktree-setup.sh"), str(self.tree)],
                                capture_output=True, text=True, timeout=60,
                                env={**os.environ, "PATH": f"{self.bin}:{os.environ['PATH']}"})
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout

    def test_a_plain_worktree_gets_the_main_checkouts_included_files(self):
        output = self.setup_worktree()

        self.assertEqual((self.tree / ".env").read_text(), URL)
        self.assertEqual((self.tree / "e2e" / "node_modules" / "pkg" / "index.js").read_text(),
                         "module.exports = 1;\n")
        self.assertIn("compile database app_dev", output)
        self.assertNotIn("Setup problem", output)

    def test_included_files_already_in_the_worktree_are_left_alone(self):
        write(self.tree / ".env", "DATABASE_URL=postgres://app@localhost/app_own\n")
        write(self.tree / "e2e" / "node_modules" / "own.js", "own\n")

        output = self.setup_worktree()

        self.assertEqual((self.tree / ".env").read_text(), "DATABASE_URL=postgres://app@localhost/app_own\n")
        self.assertFalse((self.tree / "e2e" / "node_modules" / "pkg").exists())
        self.assertIn("compile database app_own", output)

    def test_an_entry_the_main_checkout_lacks_is_skipped(self):
        shutil.rmtree(self.main / "e2e")

        output = self.setup_worktree()

        self.assertFalse((self.tree / "e2e").exists())
        self.assertEqual((self.tree / ".env").read_text(), URL)
        self.assertNotIn("Setup problem", output)


if __name__ == "__main__":
    unittest.main()
