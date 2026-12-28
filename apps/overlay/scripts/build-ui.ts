import { readdir, stat, utimes } from "node:fs/promises";
import { join } from "node:path";
import { $, file, hash } from "bun";

const OVERLAY = join(import.meta.dir, "..");
const DIST = join(OVERLAY, "dist");

async function snapshot() {
  const names = await readdir(DIST, { recursive: true }).catch(() => []);
  const entries = await Promise.all(
    names.map(async (name) => {
      const path = join(DIST, name);
      const info = await stat(path);
      const content = info.isFile() ? hash(await file(path).bytes()) : "folder";
      return [name, { content, modified: info.mtime }] as const;
    }),
  );
  return new Map(entries);
}

// Cargo rebuilds Huss when a file in dist is newer, and vite writes every file again.
const before = await snapshot();
await $`bun run vite build`.cwd(OVERLAY);
const after = await snapshot();
await Promise.all(
  [...after].map(async ([name, { content }]) => {
    const old = before.get(name);
    if (old?.content === content) await utimes(join(DIST, name), old.modified, old.modified);
  }),
);
