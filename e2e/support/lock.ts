import { mkdir, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { e2ePort } from "./environment";

const STALE_MS = 4 * 60_000;
const WAIT_MS = 3 * 60_000;

async function take(dir: string): Promise<boolean> {
  try {
    await mkdir(dir);
    return true;
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "EEXIST") throw error;
  }
  const held = await stat(dir).catch(() => null);
  if (held && Date.now() - held.mtimeMs > STALE_MS) await rm(dir, { recursive: true, force: true });
  return false;
}

export async function exclusively<T>(name: string, work: () => Promise<T>): Promise<T> {
  const dir = join(tmpdir(), `webserver-e2e-${e2ePort()}-${name}.lock`);
  await expect
    .poll(() => take(dir), {
      message: `waiting for the "${name}" lock`,
      timeout: WAIT_MS,
      intervals: [100, 250, 500, 1_000],
    })
    .toBe(true);
  try {
    return await work();
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}
