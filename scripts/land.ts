import { readdir } from "node:fs/promises";
import { join } from "node:path";
import { $, argv } from "bun";
import { array, object, string } from "zod";
import { LOOK_AGAIN_MS, waitForChecks } from "./github-checks";
import { removeFolder } from "./remove-folder";

const REBUILT =
  /^!! (?:.*\/)?(?:node_modules|dist|gen|\.cloudflare|target)\/$|^!! .*\.tsbuildinfo$/u;
const BUILD_OUTPUT = new Set([
  ".rustc_info.json",
  ".rustdoc_fingerprint.json",
  "CACHEDIR.TAG",
  "debug",
  "nextest",
  "release",
  "tmp",
  "x86_64-pc-windows-msvc",
]);

const Pull = object({ headRefOid: string(), state: string(), mergeable: string() });
const Merged = array(object({ headRefName: string(), headRefOid: string() }));

const lines = (text: string) => text.split("\n").filter((line) => line !== "");

async function whenMergeable(pull: string) {
  const view = Pull.parse(await $`gh pr view ${pull} --json headRefOid,state,mergeable`.json());
  if (view.state !== "OPEN" || view.mergeable !== "UNKNOWN") return view;
  await Bun.sleep(LOOK_AGAIN_MS);
  return whenMergeable(pull);
}

async function land([pull, ...others]: string[]) {
  if (pull === undefined) return;
  const { headRefOid, state } = await whenMergeable(pull);
  if (state === "OPEN") {
    await $`gh pr merge ${pull} --squash --match-head-commit ${headRefOid}`;
  }
  await land(others);
}

async function checkMain() {
  const repo = await $`gh repo view --json nameWithOwner --jq .nameWithOwner`.text();
  const commit = await $`git rev-parse origin/main`.text();
  console.log(`Waiting for the checks of main at ${commit.slice(0, 7)}.`);
  await waitForChecks({ repo: repo.trim(), commit: commit.trim() });
  console.log("The checks of main passed.");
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

const pulls = argv.slice(2);
try {
  await land(pulls);
} finally {
  await tidy();
}
if (pulls.length > 0) await checkMain();
