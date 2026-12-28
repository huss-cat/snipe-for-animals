import { rename, rm } from "node:fs/promises";

// Windows refuses to rename a folder that a program has open, before anything in it is deleted.
// It allows it for a folder that a program runs from, and then the delete fails.
export async function removeFolder(path: string): Promise<string | undefined> {
  const doomed = `${path}-removed-${Date.now()}`;
  try {
    await rename(path, doomed);
  } catch {
    return path;
  }
  try {
    // Windows: git worktree remove fails on the long paths and links in node_modules.
    await rm(doomed, { recursive: true, force: true });
  } catch {
    return doomed;
  }
  return undefined;
}
