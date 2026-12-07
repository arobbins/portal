import { defineConfig } from "@playwright/test";
import base from "./playwright.config";

export default defineConfig({
  ...base,
  workers: process.env.E2E_WORKERS ?? "300%",
  retries: 0,
  failOnFlakyTests: false,
  timeout: 180_000,
  expect: { timeout: 30_000 },
  reporter: [["line"]],
  webServer: [base.webServer ?? []].flat().map((server) => ({ ...server, stdout: "pipe" as const })),
});
