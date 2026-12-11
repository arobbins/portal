import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CHECK = "const m = await import('./e2e/support/environment.ts'); m.requirePinnedNode(); console.log('ok')"


class PinnedNodeCheck(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.root)
        (self.root / "e2e" / "support").mkdir(parents=True)
        shutil.copy(ROOT / "e2e" / "support" / "environment.ts", self.root / "e2e" / "support")
        self.major = subprocess.run(
            ["node", "-p", "process.versions.node.split('.')[0]"], capture_output=True, text=True, check=True
        ).stdout.strip()

    def check(self, pinned):
        (self.root / ".node-version").write_text(f"{pinned}\n")
        return subprocess.run(
            ["node", "--experimental-strip-types", "--input-type=module", "-e", CHECK],
            cwd=self.root, capture_output=True, text=True,
        )

    def test_the_pinned_major_passes(self):
        result = self.check(self.major)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), "ok")

    def test_another_major_stops_with_the_fix(self):
        other = int(self.major) + 1
        result = self.check(other)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(f"Playwright is running on Node v{self.major}.", result.stderr)
        self.assertIn(f"pins Node {other}", result.stderr)
        self.assertIn(f"nvm use {other}", result.stderr)
        self.assertIn("scripts/pinned-node.sh", result.stderr)


if __name__ == "__main__":
    unittest.main()
