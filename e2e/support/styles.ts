import type { Page } from "@playwright/test";

export function adoptStyles(css: string) {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(css);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
}

export function addStyles(page: Page, css: string) {
  return page.evaluate(adoptStyles, css);
}
