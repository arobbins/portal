import { defineConfig, devices } from "@playwright/test";
import { e2ePort, localWorkers, requirePinnedNode, testDatabaseUrl } from "./support/environment";
import { MAIL_DIR } from "./support/mail";
import {
  POSTMARK_WEBHOOK_PASSWORD,
  POSTMARK_WEBHOOK_USER,
  postmarkApiBase,
  postmarkStubPort,
} from "./support/postmark";
import { approvedScenarios } from "./support/specs";
import {
  STRIPE_SECRET_KEY,
  STRIPE_WEBHOOK_SECRET,
  stripeApiBase,
  stripeStubPort,
  stripeStubUrl,
} from "./support/stripe";

requirePinnedNode();

const port = e2ePort();
const baseURL = `http://localhost:${port}`;

export default defineConfig({
  testDir: ".",
  testMatch: ["tests/**/*.spec.ts", ...approvedScenarios()],
  fullyParallel: true,
  workers: process.env.CI ? undefined : localWorkers(),
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  failOnFlakyTests: !!process.env.CI,
  reporter: [["list"], ["html", { open: "never" }]],
  use: {
    baseURL,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "firefox", use: { ...devices["Desktop Firefox"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
  webServer: [
    {
      command: "node support/stripe-stub.ts",
      url: `${stripeApiBase()}/_stub/health`,
      reuseExistingServer: false,
      env: {
        ...process.env,
        STRIPE_STUB_PORT: String(stripeStubPort()),
        STRIPE_STUB_PUBLIC_URL: stripeStubUrl(),
        STRIPE_STUB_APP_URL: baseURL,
        STRIPE_SECRET_KEY,
        STRIPE_WEBHOOK_SECRET,
      },
    },
    {
      command: "node support/postmark-stub.ts",
      url: `${postmarkApiBase()}/_stub/health`,
      reuseExistingServer: false,
      env: {
        ...process.env,
        POSTMARK_STUB_PORT: String(postmarkStubPort()),
      },
    },
    {
      command:
        `rm -rf "${MAIL_DIR}" && sqlx database create && sqlx migrate run && topcoat asset bundle && ./target/e2e/debug/webserver seed && exec ./target/e2e/debug/webserver`,
      cwd: "..",
      url: baseURL,
      reuseExistingServer: false,
      timeout: 300_000,
      env: {
        ...process.env,
        DATABASE_URL: testDatabaseUrl(),
        HOST: "127.0.0.1",
        PORT: String(port),
        APP_BASE_URL: baseURL,
        APP_SECRET: "e2e-app-secret-that-signs-emailed-links-0123456789",
        MAIL_TRANSPORT: "file",
        MAIL_DIR,
        RATE_LIMITS: "relaxed",
        RUST_LOG: "warn",
        RUST_MIN_STACK: "8388608",
        CARGO_TARGET_DIR: "target/e2e",
        STRIPE_SECRET_KEY,
        STRIPE_WEBHOOK_SECRET,
        STRIPE_API_BASE: stripeApiBase(),
        POSTMARK_SERVER_TOKEN: "postmark-e2e-server-token",
        POSTMARK_API_BASE: postmarkApiBase(),
        POSTMARK_WEBHOOK_USER,
        POSTMARK_WEBHOOK_PASSWORD,
      },
    },
  ],
});
