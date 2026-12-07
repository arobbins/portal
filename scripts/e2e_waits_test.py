import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import e2e_waits

FLOWS = """
export async function logIn(page: Page, email: string) {
  await page.goto("/login");
  await page.getByLabel("Email").fill(email);
}

export async function letTimePass(page: Page, ms: number) {
  await page.waitForTimeout(ms);
}
"""


def problems(spec):
    return e2e_waits.scan({"e2e/support/flows.ts": FLOWS, "e2e/tests/a.spec.ts": spec})


class NavigatingAfterAnAction(unittest.TestCase):
    def test_a_goto_right_after_a_click_is_reported(self):
        found = problems(
            """
test("x", async ({ page }) => {
  await page.getByRole("button", { name: "Sign out" }).click();
  await page.goto("/login");
});
"""
        )
        self.assertEqual(len(found), 1)
        self.assertTrue(found[0].startswith("e2e/tests/a.spec.ts:4: "), found[0])

    def test_a_helper_that_starts_by_navigating_counts_as_navigating(self):
        found = problems(
            """
test("x", async ({ page }) => {
  await page.getByLabel("Password").press("Enter");
  await logIn(page, "a@example.test");
});
"""
        )
        self.assertEqual(len(found), 1)

    def test_checking_the_result_first_is_fine(self):
        found = problems(
            """
test("x", async ({ page }) => {
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page).toHaveURL("/login");
  await page.goto("/login");
});
"""
        )
        self.assertEqual(found, [])

    def test_an_action_that_waits_for_its_own_result_is_fine(self):
        found = problems(
            """
test("x", async ({ page }) => {
  await Promise.all([page.waitForURL("/login"), page.getByRole("button").click()]);
  await page.goto("/");
});
"""
        )
        self.assertEqual(found, [])

    def test_a_block_boundary_separates_statements(self):
        found = problems(
            """
test("x", async ({ page }) => {
  if (open) {
    await page.getByRole("button").click();
  }
  await expect(page).toHaveURL("/");
  await page.goto("/");
});
"""
        )
        self.assertEqual(found, [])

    def test_a_loop_right_after_an_action_still_counts(self):
        found = problems(
            """
test("x", async ({ page }) => {
  await page.getByRole("button", { name: "Sign out" }).click();

  for (let attempt = 1; attempt <= 5; attempt++) {
    await logIn(page, "a@example.test");
  }
});
"""
        )
        self.assertEqual(len(found), 1)

    def test_an_action_at_the_end_of_an_if_block_still_counts(self):
        found = problems(
            """
test("x", async ({ page }) => {
  if (open) {
    await page.getByRole("button").click();
  }
  await page.goto("/");
});
"""
        )
        self.assertEqual(len(found), 1)

    def test_a_function_that_ends_with_an_action_does_not_pair_with_the_next_function(self):
        found = problems(
            """
export async function submit(page: Page) {
  await page.getByLabel("Password").press("Enter");
}

export async function visit(page: Page) {
  await page.goto("/");
}
"""
        )
        self.assertEqual(found, [])

    def test_semicolons_inside_strings_do_not_split_statements(self):
        found = problems(
            """
test("x", async ({ page }) => {
  await page.getByText("a; b").click();
  await page.goto("/");
});
"""
        )
        self.assertEqual(len(found), 1)


class FixedSleeps(unittest.TestCase):
    def test_a_fixed_sleep_in_a_test_is_reported(self):
        found = problems(
            """
test("x", async ({ page }) => {
  await page.waitForTimeout(300);
});
"""
        )
        self.assertEqual(len(found), 1)
        self.assertIn("letTimePass", found[0])

    def test_an_awaited_timer_promise_is_a_fixed_sleep_too(self):
        found = problems(
            """
async function staysPro(page: Page) {
  await new Promise((resolve) => setTimeout(resolve, 1_000));
}
"""
        )
        self.assertEqual(len(found), 1)
        self.assertIn("letTimePass", found[0])

    def test_a_timer_that_caps_another_wait_is_fine(self):
        found = problems(
            """
async function arrival(page: Page) {
  const timeout = new Promise<void>((resolve) => setTimeout(resolve, 15_000));
  await Promise.race([landed(page), timeout]);
}
"""
        )
        self.assertEqual(found, [])

    def test_a_timer_raced_against_other_work_is_fine(self):
        found = problems(
            """
test("x", async ({ page }) => {
  await page.evaluate(async () => {
    await Promise.race([Promise.all(running()), new Promise((resolve) => setTimeout(resolve, 1_000))]);
  });
});
"""
        )
        self.assertEqual(found, [])

    def test_the_named_helper_may_sleep(self):
        self.assertEqual(problems('test("x", async () => {});'), [])


if __name__ == "__main__":
    unittest.main()
