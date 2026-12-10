import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import safety_checks

CODE = {
    "src/thing/actions.rs": """pub enum ThingProblem {
    Missing,
    Taken,
    Wrapped(OtherProblem),
}

impl ActionProblem for ThingProblem {}
""",
}


def untested(tests):
    return [problem.split("names ")[1].split(";")[0] for problem in safety_checks.untested_problems(CODE, tests)]


class UntestedProblems(unittest.TestCase):
    def test_every_unit_variant_needs_a_test_that_names_it(self):
        self.assertEqual(untested(""), ["ThingProblem::Missing", "ThingProblem::Taken"])

    def test_a_named_variant_counts_with_or_without_a_path_in_front(self):
        tests = "assert_eq!(result, Err(super::ThingProblem::Missing));\nlet _ = crate::thing::ThingProblem::Taken;"
        self.assertEqual(untested(tests), [])

    def test_only_whole_names_count(self):
        tests = "ThingProblem::MissingPart; OtherThingProblem::Taken; ThingProblem::Tak"
        self.assertEqual(untested(tests), ["ThingProblem::Missing", "ThingProblem::Taken"])

    def test_an_enum_that_is_not_a_problem_needs_no_tests(self):
        code = {"src/a.rs": "pub enum Colour {\n    Red,\n}\n"}
        self.assertEqual(safety_checks.untested_problems(code, ""), [])


if __name__ == "__main__":
    unittest.main()
