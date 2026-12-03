import { existsSync, readdirSync, readFileSync } from "node:fs";
import { basename } from "node:path";
import { fileURLToPath } from "node:url";

const SPECS_DIR = fileURLToPath(new URL("../../specs", import.meta.url));
const SCENARIOS_DIR = fileURLToPath(new URL("../scenarios", import.meta.url));

function frontmatter(spec: string, key: string): string | undefined {
  const text = readFileSync(`${SPECS_DIR}/${spec}`, "utf8");
  const front = text.match(/^---\n([\s\S]*?)\n---$/m)?.[1] ?? "";
  return front.match(new RegExp(`^${key}:\\s*(.*?)\\s*$`, "m"))?.[1];
}

function status(spec: string): string | undefined {
  return frontmatter(spec, "status")?.match(/^\w+$/)?.[0];
}

export function isBeingBuilt(scenarioFile: string): boolean {
  const building = (process.env.E2E_BUILDING ?? "").split(",").map((name) => name.trim());
  return building.includes(basename(scenarioFile).replace(/\.spec\.ts$/, ""));
}

export function unbuiltScenarios(scenarioFile: string): string[] {
  const spec = `${basename(scenarioFile).replace(/\.spec\.ts$/, "")}.md`;
  if (!existsSync(`${SPECS_DIR}/${spec}`)) return [];
  return (frontmatter(spec, "unbuilt") ?? "").split(/[\s,]+/).filter(Boolean);
}

export function approvedScenarios(): string[] {
  if (!existsSync(SPECS_DIR)) return [];
  return readdirSync(SPECS_DIR)
    .filter((spec) => spec.endsWith(".md") && status(spec) === "approved")
    .map((spec) => `scenarios/${spec.replace(/\.md$/, ".spec.ts")}`)
    .filter((scenario) => existsSync(`${SCENARIOS_DIR}/../${scenario}`));
}
