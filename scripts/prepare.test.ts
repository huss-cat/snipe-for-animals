import { expect, test } from "bun:test";
import { copyFile, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { $ } from "bun";
import { ROOT } from "./apps";

test("bun install passes outside a git checkout, as in a downloaded ZIP", async () => {
  const folder = await mkdtemp(join(tmpdir(), "huss-prepare-"));
  await copyFile(join(ROOT, "package.json"), join(folder, "package.json"));
  const { exitCode } = await $`bun run prepare`.cwd(folder).nothrow().quiet();
  await rm(folder, { recursive: true });
  expect(exitCode).toBe(0);
});
