import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import script_tests
from worktree_fixture import Repos, commit, git, write

PASSING = """import unittest


class Passing(unittest.TestCase):
    def test_one(self):
        pass

    def test_two(self):
        pass
"""

FAILING = """import unittest


class Base(unittest.TestCase):
    def check(self):
        pass


class Failing(Base):
    def test_passes(self):
        pass

    def test_fails(self):
        self.fail("broken on purpose")
"""


class Runner(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.times = self.folder / "times.json"

    def run_all(self):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            status = script_tests.main(self.folder, self.times)
        return status, output.getvalue()

    def test_runs_every_test_of_every_test_file(self):
        write(self.folder / "first_sample_test.py", PASSING)
        write(self.folder / "second_sample_test.py", PASSING.replace("Passing", "AlsoPassing"))

        status, output = self.run_all()

        self.assertEqual(status, 0)
        self.assertIn("4 tests", output)
        self.assertEqual(
            sorted(script_tests.previous_times(self.times)),
            [
                "first_sample_test.Passing.test_one",
                "first_sample_test.Passing.test_two",
                "second_sample_test.AlsoPassing.test_one",
                "second_sample_test.AlsoPassing.test_two",
            ],
        )

    def test_a_failing_test_fails_the_run_and_is_named_with_its_output(self):
        write(self.folder / "third_sample_test.py", PASSING.replace("Passing", "Fine"))
        write(self.folder / "fourth_sample_test.py", FAILING)

        status, output = self.run_all()

        self.assertEqual(status, 1)
        self.assertIn("Script tests failed: fourth_sample_test.Failing.test_fails (4 tests ran", output)
        self.assertIn("broken on purpose", output)


class TemplateCopies(unittest.TestCase):
    def test_each_copy_has_its_own_remote(self):
        first, second = Repos(), Repos()
        self.addCleanup(first.close)
        self.addCleanup(second.close)
        start = second.remote_main()

        write(first.main / "change.txt", "first\n")
        sha = commit(first.main, "Change the first copy")
        git(first.main, "push", "-q", "origin", "main")

        self.assertEqual(git(first.main, "remote", "get-url", "origin"), str(first.remote))
        self.assertEqual(first.remote_main(), sha)
        self.assertEqual(second.remote_main(), start)
        self.assertEqual(git(second.main, "status", "--porcelain"), "")


if __name__ == "__main__":
    unittest.main()
