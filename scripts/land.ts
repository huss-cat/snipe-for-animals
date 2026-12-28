import { readdir } from "node:fs/promises";
import { join } from "node:path";
import { $, argv } from "bun";
import { array, object, string } from "zod";
import { removeFolder } from "./remove-folder";

const REBUILT =
  /^!! (?:.*\/)?(?:node_modules|dist|gen|\.cloudflare|target)\/$|^!! .*\.tsbuildinfo$/u;
const BUILD_OUTPUT = new Set([
  ".rustc_info.json",
  ".rustdoc_fingerprint.json",
  "CACHEDIR.TAG",
  "debug",
  "release",
  "tmp",
  "x86_64-pc-windows-msvc",
]);

const Open = object({ headRefOid: string(), state: string() });
const Merged = array(object({ headRefName: string(), headRefOid: string() }));

const lines = (text: string) => text.split("\n").filter((line) => line !== "");

async function land(pull: string) {
  const { headRefOid, state } = Open.parse(
    await $`gh pr view ${pull} --json headRefOid,state`.json(),
  );
  if (state !== "OPEN") return;
  await $`git fetch --quiet origin main ${headRefOid}`;
  const behind = await $`git rev-list --count ${headRefOid}..origin/main`.text();
  if (behind.trim() !== "0") {
    throw new Error(
      `Pull request ${pull} lacks ${behind.trim()} commits of main, so what would land was never tested. Run git fetch origin main && git merge origin/main on its branch, push, then land it again.`,
    );
  }
  await $`gh pr merge ${pull} --squash --match-head-commit ${headRefOid}`;
}

async function worktrees() {
  const list = await $`git worktree list --porcelain`.text();
  const blocks = list.trim().split("\n\n");
  return blocks.map((block) => ({
    path: /^worktree (?<path>.+)$/mu.exec(block)?.groups?.path ?? "",
    branch: /^branch refs\/heads\/(?<branch>.+)$/mu.exec(block)?.groups?.branch,
  }));
}

async function leftovers(path: string) {
  const status = await $`git -C ${path} status --porcelain --ignored`.quiet().text();
  const built = status.includes("!! target/\n") ? await readdir(join(path, "target")) : [];
  return [
    ...lines(status).filter((line) => !REBUILT.test(line)),
    ...built.filter((name) => !BUILD_OUTPUT.has(name)).map((name) => `target/${name}`),
  ];
}

async function tidy() {
  await $`git fetch --quiet --prune origin`;
  const pulls = Merged.parse(
    await $`gh pr list --state merged --limit 1000 --json headRefName,headRefOid`.json(),
  );
  const merged = new Set(pulls.map((pull) => `${pull.headRefName} ${pull.headRefOid}`));
  const format = "%(refname:short) %(objectname)";
  const heads = await $`git for-each-ref --format=${format} refs/heads`.text();
  const [main, ...others] = await worktrees();
  if (!main) throw new Error("git lists no checkout");
  const top = await $`git rev-parse --show-toplevel`.text();

  const removals = lines(heads).map(async (head) => {
    const [branch = "", commit = ""] = head.split(" ");
    if (branch === "main") return [];
    const path = others.find((other) => other.branch === branch)?.path;
    if (!merged.has(head)) {
      const own = await $`git rev-list --count origin/main..${commit}`.text();
      const isEmpty = own.trim() === "0";
      if (isEmpty && path === undefined && branch !== main.branch) return [{ branch, path }];
      console.log(
        isEmpty
          ? `Kept ${branch}: it has no commits yet and is checked out in ${path ?? main.path}.`
          : `Kept ${branch}: its last commit was never merged. Ask before deleting it.`,
      );
      return [];
    }
    const left = path === undefined ? [] : await leftovers(path);
    if (left.length === 0) return [{ branch, path }];
    console.log(
      `Kept ${branch}: ${path} holds ${left.length} things git can't bring back, such as ${left.slice(0, 3).join(", ")}. Ask before deleting them.`,
    );
    return [];
  });
  const found = await Promise.all(removals);
  const gone = found.flat();

  if (gone.some(({ branch }) => branch === main.branch)) {
    await $`git -C ${main.path} switch --quiet main`;
  }
  const unlocked = await Promise.all(
    gone.map(async ({ branch, path }) => {
      if (path === undefined) return [branch];
      if (path === top.trim()) {
        await $`git switch --quiet --detach origin/main`;
        return [branch];
      }
      const left = await removeFolder(path);
      if (left === path) {
        console.log(
          `Kept ${branch}: a program still uses ${path}. Close it, then run bun run land.`,
        );
        return [];
      }
      if (left !== undefined) {
        console.log(`A program still runs from ${left}. Close it, then delete that folder.`);
      }
      return [branch];
    }),
  );
  const deleted = unlocked.flat();
  await $`git worktree prune`;
  if (deleted.length > 0) await $`git branch -D ${deleted}`;

  const current = await $`git -C ${main.path} branch --show-current`.text();
  if (current.trim() === "main") await $`git -C ${main.path} merge --ff-only origin/main`;
}

const pull = argv.at(2);
if (pull !== undefined) await land(pull);
await tidy();
