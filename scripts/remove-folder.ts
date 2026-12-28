import { rm } from "node:fs/promises";

export async function removeFolder(path: string): Promise<string | undefined> {
  // Windows: git worktree remove fails on the long paths and links in node_modules.
  await rm(path, { recursive: true, force: true });
  return undefined;
}
