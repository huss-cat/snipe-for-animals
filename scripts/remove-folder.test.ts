import { expect, test } from "bun:test";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { execPath, platform } from "node:process";
import { file, spawn, write } from "bun";
import { removeFolder } from "./remove-folder";

test.skipIf(platform !== "win32")("a folder that a terminal has open keeps its files", async () => {
  const folder = await mkdtemp(join(tmpdir(), "huss-remove-"));
  const kept = join(folder, "kept.txt");
  await write(kept, "kept");
  const terminal = spawn([execPath, "-e", "console.log('open'); setInterval(() => {}, 1000)"], {
    cwd: folder,
    stdout: "pipe",
  });
  await terminal.stdout.getReader().read();

  try {
    expect(await removeFolder(folder)).toBe(folder);
    expect(await file(kept).text()).toBe("kept");
  } finally {
    terminal.kill();
    await terminal.exited;
    await rm(folder, { recursive: true, force: true });
  }
});
