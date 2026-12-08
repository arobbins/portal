import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import feedback_triage

FIRST = "fbk_AAAAAAAAAAAAAAAAAAAA"
SECOND = "fbk_BBBBBBBBBBBBBBBBBBBB"
THIRD = "fbk_CCCCCCCCCCCCCCCCCCCC"

LEDGER = f"""# Feedback triage

Intro text that isn't a decision.

## Decisions

- {FIRST} · 2026-12-02 · spec change-email · Change email failed without JavaScript.
- {SECOND} · 2026-12-07 · duplicate {FIRST} · Same report again.
"""


def row(public_id, message="Something broke.", category="unexpected_error", endpoint=None, problem_code=None):
    return {
        "public_id": public_id,
        "day": "2026-12-02",
        "category": category,
        "endpoint": endpoint,
        "problem_code": problem_code,
        "has_request_id": False,
        "message": message,
    }


class ReadingTheLedger(unittest.TestCase):
    def test_decision_lines_are_read_and_other_lines_ignored(self):
        entries, problems = feedback_triage.parse_ledger(LEDGER, specs={"change-email"})

        self.assertEqual(problems, [])
        self.assertEqual(entries[FIRST]["outcome"], "spec")
        self.assertEqual(entries[FIRST]["target"], "change-email")
        self.assertEqual(entries[SECOND]["outcome"], "duplicate")
        self.assertEqual(entries[SECOND]["target"], FIRST)

    def test_a_malformed_decision_line_is_a_problem(self):
        _, problems = feedback_triage.parse_ledger("- fbk_short · 2026-12-07 · fix · Oops.\n", specs=set())

        self.assertEqual(len(problems), 1)
        self.assertIn("line 1", problems[0])

    def test_an_unknown_outcome_is_a_problem(self):
        _, problems = feedback_triage.parse_ledger(f"- {FIRST} · 2026-12-07 · ignored · Meh.\n", specs=set())

        self.assertEqual(len(problems), 1)

    def test_a_spec_that_does_not_exist_is_a_problem(self):
        _, problems = feedback_triage.parse_ledger(f"- {FIRST} · 2026-12-07 · spec nowhere · Gone.\n", specs=set())

        self.assertIn("specs/nowhere.md", problems[0])

    def test_outcomes_that_name_something_need_it_and_the_others_refuse_it(self):
        lines = [
            f"- {FIRST} · 2026-12-07 · duplicate · Of what?",
            f"- {SECOND} · 2026-12-07 · declined because · Extra word.",
            f"- {THIRD} · 2026-12-07 · fix · Wording to fix.",
        ]
        entries, problems = feedback_triage.parse_ledger("\n".join(lines) + "\n", specs=set())

        self.assertEqual(len(problems), 2)
        self.assertIn(THIRD, entries)

    def test_deciding_the_same_row_twice_is_a_problem(self):
        text = LEDGER + f"- {FIRST} · 2026-12-08 · declined · Changed my mind.\n"

        _, problems = feedback_triage.parse_ledger(text, specs={"change-email"})

        self.assertEqual(len(problems), 1)
        self.assertIn("decided twice", problems[0])


class BuildingTheQueue(unittest.TestCase):
    def test_only_undecided_rows_are_queued_and_counts_cover_every_row(self):
        entries, _ = feedback_triage.parse_ledger(LEDGER, specs={"change-email"})
        rows = [row(FIRST), row(THIRD)]

        queue = feedback_triage.build_queue(rows, entries, spec_texts={})

        self.assertEqual(queue["counts"], {"rows": 2, "decided": 1, "undecided": 1, "decided_rows_deleted": 1})
        ids = [item["public_id"] for group in queue["groups"] for item in group["rows"]]
        self.assertEqual(ids, [THIRD])

    def test_rows_group_by_source_category_endpoint_and_problem_code(self):
        rows = [
            row(FIRST, "[explorer: no-javascript] Page A is broken."),
            row(SECOND, "[explorer: no-javascript] Page B is broken."),
            row(THIRD, "The docs for get-profile are unclear.", category="confusing_docs", endpoint="get-profile"),
        ]

        queue = feedback_triage.build_queue(rows, {}, spec_texts={})

        keys = [(group["source"], group["category"], group["endpoint"]) for group in queue["groups"]]
        self.assertEqual(keys, [("explorer: no-javascript", "unexpected_error", None), ("api caller", "confusing_docs", "get-profile")])
        self.assertEqual(len(queue["groups"][0]["rows"]), 2)

    def test_a_spec_decision_its_spec_does_not_cite_yet_is_pending(self):
        entries, _ = feedback_triage.parse_ledger(LEDGER, specs={"change-email"})
        cited = {"specs/change-email.md": f"- 2026-12-02: works without JavaScript ({FIRST})."}

        pending = feedback_triage.build_queue([], entries, spec_texts={})["pending_spec_changes"]
        done = feedback_triage.build_queue([], entries, spec_texts=cited)["pending_spec_changes"]

        self.assertEqual(pending, [{"public_id": FIRST, "spec": "change-email"}])
        self.assertEqual(done, [])

    def test_a_row_a_spec_already_cites_says_where(self):
        spec_texts = {"specs/change-email.md": f"- 2026-12-02: works without JavaScript ({FIRST})."}

        queue = feedback_triage.build_queue([row(FIRST)], {}, spec_texts=spec_texts)

        self.assertEqual(queue["groups"][0]["rows"][0]["cited_in"], ["specs/change-email.md"])

    def test_messages_lose_emails_and_secrets_but_keep_public_ids(self):
        message = f"Saw it as someone@example.test with madeUpSecretLongEnoughToLookLikeAKey, see {FIRST} and tok_1kHiTXXaE5SdfZjxIz59."

        queue = feedback_triage.build_queue([row(SECOND, message)], {}, spec_texts={})

        cleaned = queue["groups"][0]["rows"][0]["message_untrusted"]
        self.assertNotIn("someone@example.test", cleaned)
        self.assertNotIn("madeUpSecretLongEnoughToLookLikeAKey", cleaned)
        self.assertIn(FIRST, cleaned)
        self.assertIn("tok_1kHiTXXaE5SdfZjxIz59", cleaned)


def signal(endpoint="update-profile", code="name_too_long", field="name", first_seen="2026-12-05"):
    return {
        "endpoint": endpoint,
        "code": code,
        "field": field,
        "errors": 3,
        "accounts": 2,
        "first_seen": first_seen,
        "last_seen": "2026-12-08",
    }


class ListingSignals(unittest.TestCase):
    def test_signal_decisions_are_read_with_a_dash_for_an_empty_field(self):
        text = (
            "- sig update-profile name_too_long name · 2026-12-06 · fix · Say the limit in the docs.\n"
            "- sig send-feedback invalid_json - · 2026-12-07 · declined · Callers sending broken JSON.\n"
        )

        decisions, problems = feedback_triage.parse_signal_decisions(text, specs=set())

        self.assertEqual(problems, [])
        self.assertEqual(decisions[("update-profile", "name_too_long", "name")][0]["outcome"], "fix")
        self.assertEqual(decisions[("send-feedback", "invalid_json", "")][0]["outcome"], "declined")

    def test_a_malformed_or_unknown_signal_decision_is_a_problem(self):
        text = (
            "- sig update-profile name_too_long · 2026-12-06 · fix · No field.\n"
            "- sig update-profile name_too_long name · 2026-12-06 · ignored · Meh.\n"
            "- sig update-profile name_too_long name · 2026-12-06 · spec nowhere · Gone.\n"
        )

        _, problems = feedback_triage.parse_signal_decisions(text, specs=set())

        self.assertEqual([problem.split(":")[0] for problem in problems], ["line 1", "line 2", "line 3"])

    def test_fbk_and_signal_lines_never_read_each_other(self):
        text = LEDGER + "- sig update-profile name_too_long name · 2026-12-06 · fix · Docs.\n"

        entries, problems = feedback_triage.parse_ledger(text, specs={"change-email"})
        decisions, signal_problems = feedback_triage.parse_signal_decisions(text, specs={"change-email"})

        self.assertEqual((problems, signal_problems), ([], []))
        self.assertEqual(set(entries), {FIRST, SECOND})
        self.assertEqual(list(decisions), [("update-profile", "name_too_long", "name")])

    def test_every_open_signal_is_listed_and_needs_a_decision_until_one_is_dated_on_or_after_its_first_seen(self):
        text = (
            "- sig update-profile name_too_long name · 2026-12-05 · fix · Say the limit in the docs.\n"
            "- sig send-feedback invalid_json - · 2026-12-01 · declined · Before it came back.\n"
        )
        decisions, _ = feedback_triage.parse_signal_decisions(text, specs=set())
        signals = [
            signal(),
            signal("send-feedback", "invalid_json", "", first_seen="2026-12-02"),
            signal("unknown", "unknown_tool", "", first_seen="2026-12-08"),
        ]

        listed = feedback_triage.open_signals(signals, decisions)

        self.assertEqual(
            [(item["ledger_key"], item["needs_decision"]) for item in listed],
            [
                ("sig update-profile name_too_long name", False),
                ("sig send-feedback invalid_json -", True),
                ("sig unknown unknown_tool -", True),
            ],
        )
        self.assertEqual(listed[1]["latest_decision"]["outcome"], "declined")
        self.assertIsNone(listed[2]["latest_decision"])
        self.assertEqual(listed[0]["errors"], 3)


if __name__ == "__main__":
    unittest.main()
