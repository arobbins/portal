import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "../support/test";

const e2e = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
const cli = path.join(e2e, "node_modules/@modelcontextprotocol/conformance/dist/index.js");
const VERSIONS = ["2025-03-26", "2025-06-18", "2025-11-25", "2026-07-28"];

function conformance(args: string[]): Promise<{ code: number | null; output: string }> {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [cli, ...args], { cwd: e2e });
    let output = "";
    child.stdout.on("data", (chunk) => (output += chunk));
    child.stderr.on("data", (chunk) => (output += chunk));
    child.on("error", reject);
    child.on("close", (code) => resolve({ code, output }));
  });
}

for (const version of VERSIONS) {
  test(`the MCP conformance suite finds nothing new for ${version}`, async ({ baseURL, browserName }, testInfo) => {
    test.skip(browserName !== "chromium", "The suite talks to the server, so one browser is enough");
    test.setTimeout(300_000);

    const { code, output } = await conformance([
      "server",
      "--url",
      `${baseURL}/mcp`,
      "--suite",
      "all",
      "--spec-version",
      version,
      "--expected-failures",
      path.join(e2e, "conformance", `${version}.yaml`),
      "--output-dir",
      testInfo.outputPath("results"),
    ]);

    await testInfo.attach("conformance", { body: output, contentType: "text/plain" });
    expect(code, output).toBe(0);
  });
}
