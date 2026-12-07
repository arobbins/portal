import { spawn, type ChildProcess } from "node:child_process";
import { registerHooks } from "node:module";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { testDatabaseUrl } from "./environment.ts";
import { letTimePass } from "./time.ts";

registerHooks({
  resolve(specifier, context, nextResolve) {
    try {
      return nextResolve(specifier, context);
    } catch (error) {
      if (!specifier.startsWith(".")) throw error;
      return nextResolve(`${specifier}.ts`, context);
    }
  },
});

const e2eDir = fileURLToPath(new URL("..", import.meta.url));
process.env.E2E_PORT ??= "3099";
process.env.E2E_MAIL_DIR ??= fileURLToPath(new URL("../.explore-mail", import.meta.url));
process.env.TEST_DATABASE_URL ??= testDatabaseUrl().replace(/_test(\?|$)/, "_explore_test$1");
const { default: config } = await import("../playwright.config.ts");
const servers = [config.webServer ?? []].flat();
const children: ChildProcess[] = [];

function stopAll(code: number): never {
  for (const child of children) child.kill("SIGTERM");
  process.exit(code);
}

async function waitFor(url: string, timeout: number) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const up = await fetch(url).then((response) => response.status < 500, () => false);
    if (up) return;
    await letTimePass(500);
  }
  console.error(`${url} didn't come up`);
  stopAll(1);
}

for (const server of servers) {
  const cwd = resolve(e2eDir, server.cwd ?? ".");
  const child = spawn("sh", ["-c", server.command], { cwd, env: server.env, stdio: "inherit" });
  child.on("exit", (code) => {
    console.error(`${server.command.split(" ")[0]} exited with ${code}`);
    stopAll(1);
  });
  children.push(child);
  if (server.url) await waitFor(server.url, server.timeout ?? 60_000);
}

process.on("SIGINT", () => stopAll(0));
process.on("SIGTERM", () => stopAll(0));
console.log(`Ready: ${config.use?.baseURL} (seeded users: verified@example.test and admin@example.test, password correct-horse-battery-staple; emails in ${process.env.E2E_MAIL_DIR}). Ctrl-C stops it.`);
