import { expect, type Locator } from "@playwright/test";

export async function isShown(locator: Locator): Promise<boolean> {
  if ((await locator.count()) === 0) return false;
  return locator.first().evaluate((element) => {
    for (let node: Element | null = element; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") {
        return false;
      }
    }
    return true;
  });
}

export async function expectShown(locator: Locator, message = "toast is shown") {
  await expect.poll(() => isShown(locator), { message }).toBe(true);
}

export async function expectNotShown(locator: Locator, message = "toast is not shown") {
  await expect.poll(() => isShown(locator), { message }).toBe(false);
}
