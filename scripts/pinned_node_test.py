import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


class PinnedNode(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "repo" / "scripts").mkdir(parents=True)
        shutil.copy(ROOT / "scripts" / "pinned-node.sh", self.root / "repo" / "scripts")
        (self.root / "repo" / ".node-version").write_text("26\n")

    def install(self, version, runnable=True):
        bin_dir = self.root / "nvm dir" / "versions" / "node" / f"v{version}" / "bin"
        bin_dir.mkdir(parents=True)
        node = bin_dir / "node"
        node.write_text("#!/bin/sh\n")
        node.chmod(0o755 if runnable else 0o644)
        return str(bin_dir)

    def found(self):
        env = {**os.environ, "NVM_DIR": str(self.root / "nvm dir")}
        script = self.root / "repo" / "scripts" / "pinned-node.sh"
        return subprocess.run([str(script)], env=env, capture_output=True, text=True, check=True).stdout.strip()

    def test_the_newest_install_of_the_pinned_major_wins(self):
        self.install("26.9.0")
        newest = self.install("26.13.1")
        self.install("27.0.0")
        self.install("2.6.0")
        self.assertEqual(self.found(), newest)

    def test_an_install_without_a_runnable_node_is_skipped(self):
        runnable = self.install("26.1.0")
        self.install("26.2.0", runnable=False)
        self.assertEqual(self.found(), runnable)

    def test_nothing_is_printed_without_the_pinned_major(self):
        self.install("22.14.0")
        self.assertEqual(self.found(), "")


if __name__ == "__main__":
    unittest.main()
