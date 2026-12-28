import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { stdin, stdout } from "node:process";
import { createInterface } from "node:readline/promises";
import { Writable } from "node:stream";
import { $, argv, env, file, semver, write } from "bun";
import { array, object, string } from "zod";
import { APPS, build, BUNDLE, ROOT } from "./apps";
import { runChecks } from "./check";

const RELEASED = [
  { app: "overlay", manifest: "latest.json" },
  { app: "notifier", manifest: "notifier-latest.json" },
] as const;
const VERSION = /^\d+\.\d+\.\d+$/u;

const Package = object({ repository: string() });
const Repository = object({ nameWithOwner: string(), visibility: string() });
const Releases = array(object({ tagName: string() }));
$.cwd(ROOT);

function next(last: string | undefined, asked = "") {
  if (VERSION.test(asked)) {
    if (last !== undefined && semver.order(asked, last) !== 1) {
      throw new Error(`${asked} isn't higher than the last release, ${last}.`);
    }
    return asked;
  }
  if (last === undefined) {
    throw new Error("There is no release yet. Say its version, for example: bun run release 0.4.5");
  }
  const [major = 0, minor = 0, patch = 0] = last.split(".").map(Number);
  if (asked === "major") return `${major + 1}.0.0`;
  if (asked === "minor") return `${major}.${minor + 1}.0`;
  if (asked === "patch") return `${major}.${minor}.${patch + 1}`;
  throw new Error("Say how much to raise the version, patch, minor or major, or give it: 1.2.3");
}

async function hiddenAnswer(question: string) {
  stdout.write(question);
  const output = new Writable({ write: (_chunk, _encoding, done) => done() });
  const reader = createInterface({ input: stdin, output, terminal: true });
  const answer = await reader.question("");
  reader.close();
  stdout.write("\n");
  return answer;
}

async function checkPassword(password: string) {
  const { TAURI_SIGNING_PRIVATE_KEY: key, ...others } = env;
  const folder = await mkdtemp(join(tmpdir(), "huss-signing-"));
  const sample = join(folder, "sample");
  await write(sample, "sample");
  const { exitCode, stderr } =
    await $`bun run tauri signer sign --private-key-path ${key} --app-version 0.0.0 ${sample}`
      .cwd(join(ROOT, "apps/overlay"))
      .env({ ...others, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password })
      .nothrow()
      .quiet();
  await rm(folder, { recursive: true });
  if (exitCode !== 0) throw new Error(`Can't sign with this key: ${stderr.toString().trim()}`);
}

const { repository } = Package.parse(await file(join(ROOT, "package.json")).json());
const repo = /^https:\/\/github\.com\/(?<repo>[\w.-]+\/[\w.-]+)$/u.exec(repository)?.groups?.repo;
if (repo === undefined)
  throw new Error(`package.json names ${repository}, not https://github.com/owner/name.`);

await $`git fetch --quiet origin main`;
const revisions = await $`git rev-parse HEAD origin/main`.text();
const [commit, main] = revisions.trim().split("\n");
const changes = await $`git status --porcelain`.text();
if (commit !== main || changes !== "") {
  throw new Error("Release from a clean checkout of the newest main.");
}

const missing = ["HUSS_REPORT_KEY", "TAURI_SIGNING_PRIVATE_KEY"].filter((key) => !env[key]);
if (missing.length > 0) throw new Error(`Set ${missing.join(" and ")} in .env.local.`);

const origin = await $`git remote get-url origin`.text();
const { nameWithOwner, visibility } = Repository.parse(
  await $`gh repo view ${origin.trim()} --json nameWithOwner,visibility`.json(),
);
if (nameWithOwner.toLowerCase() !== repo.toLowerCase()) {
  throw new Error(`origin is ${nameWithOwner}, but package.json names ${repo}.`);
}
if (visibility !== "PUBLIC") {
  throw new Error(`${repo} is ${visibility.toLowerCase()}, so players couldn't download from it.`);
}

const [last] = Releases.parse(
  await $`gh release list --repo ${repo} --exclude-drafts --exclude-pre-releases --limit 1 --json tagName`.json(),
);
const version = next(last?.tagName.replace(/^v/u, ""), argv[2]);
const tag = `v${version}`;

const password = await hiddenAnswer("Password of the signing key: ");
await checkPassword(password);

await $`bun install --frozen-lockfile`;
if (!(await runChecks([]))) throw new Error("A check failed, so nothing was released.");
env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = password;
await build("overlay", version);
await build("notifier", version);

await Promise.all(
  RELEASED.map(async ({ app, manifest }) => {
    const { installer } = APPS[app];
    const signature = await file(join(BUNDLE, `${installer}.sig`)).text();
    if (!atob(signature).includes(`\tversion:${version}\n`)) {
      throw new Error(`${installer} isn't version ${version}.`);
    }
    const url = `https://github.com/${repo}/releases/download/${tag}/${installer}`;
    await write(join(BUNDLE, manifest), JSON.stringify({ version, url, signature }));
  }),
);

const assets = RELEASED.flatMap(({ app, manifest }) => [APPS[app].installer, manifest]);
try {
  const paths = assets.map((name) => join(BUNDLE, name));
  await $`gh release create ${tag} ${paths} --repo ${repo} --draft --target ${commit} --generate-notes`;
  await $`gh release edit ${tag} --repo ${repo} --draft=false`;
} catch (error) {
  const isDraft = await $`gh release view ${tag} --repo ${repo} --json isDraft --jq .isDraft`
    .nothrow()
    .quiet();
  if (isDraft.text().trim() === "true") await $`gh release delete ${tag} --repo ${repo} --yes`;
  throw error;
}
