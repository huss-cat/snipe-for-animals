import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { exit } from "node:process";
import { cancel, isCancel, password as askPassword } from "@clack/prompts";
import { $, argv, env, file, semver, write } from "bun";
import { Listr } from "listr2";
import { array, nullable, object, string } from "zod";
import { APPS, BUNDLE, buildSigned, ROOT } from "./apps";

const RELEASED = [
  { app: "overlay", manifest: "latest.json" },
  { app: "notifier", manifest: "notifier-latest.json" },
] as const;
const CHECKS_ON_GITHUB = ["typescript", "clippy", "tests", "security"];
const LOOK_AGAIN_MS = 10_000;
const VERSION = /^\d+\.\d+\.\d+$/u;

const Package = object({ repository: string() });
const Repository = object({ nameWithOwner: string(), visibility: string() });
const CheckRun = object({ name: string(), conclusion: nullable(string()) });
const Releases = array(object({ tagName: string() }));
$.cwd(ROOT);

function nextVersion(last: string | undefined, asked = "") {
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
  if (exitCode === 0) return;
  const reason = /^\s*Error (?<reason>.+)$/mu.exec(stderr.toString())?.groups?.reason;
  throw new Error(`Can't sign with this key: ${reason ?? stderr.toString()}`);
}

interface Release {
  repo: string;
  commit: string;
  version: string;
  tag: string;
}

async function prepare() {
  const { repository } = Package.parse(await file(join(ROOT, "package.json")).json());
  const repo = /^https:\/\/github\.com\/(?<repo>[\w.-]+\/[\w.-]+)$/u.exec(repository)?.groups?.repo;
  if (repo === undefined)
    throw new Error(`package.json names ${repository}, not https://github.com/owner/name.`);

  await $`git fetch --quiet origin main`;
  const revisions = await $`git rev-parse HEAD origin/main`.text();
  const [commit = "", main] = revisions.trim().split("\n");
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
    throw new Error(
      `${repo} is ${visibility.toLowerCase()}, so players couldn't download from it.`,
    );
  }

  const [last] = Releases.parse(
    await $`gh release list --repo ${repo} --exclude-drafts --exclude-pre-releases --limit 1 --json tagName`.json(),
  );
  const version = nextVersion(last?.tagName.replace(/^v/u, ""), argv[2]);
  const tag = `v${version}`;

  const password = await askPassword({ message: "Password of the signing key" });
  if (isCancel(password)) throw new Error("No password, so nothing was released.");
  await checkPassword(password);

  return { repo, commit, version, tag, password };
}

async function checksPassedOnGitHub({ repo, commit }: Release) {
  const runs = array(CheckRun).parse(
    await $`gh api repos/${repo}/commits/${commit}/check-runs --jq .check_runs`.json(),
  );
  const conclusions = CHECKS_ON_GITHUB.map(
    (check) => runs.find(({ name }) => name === check)?.conclusion ?? undefined,
  );
  if (conclusions.some((conclusion) => conclusion !== undefined && conclusion !== "success")) {
    throw new Error(`The checks failed. See https://github.com/${repo}/commit/${commit}/checks`);
  }
  return conclusions.every((conclusion) => conclusion === "success");
}

async function waitForChecks(release: Release) {
  if (await checksPassedOnGitHub(release)) return;
  await Bun.sleep(LOOK_AGAIN_MS);
  await waitForChecks(release);
}

async function writeManifests({ repo, tag, version }: Release) {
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
}

async function publish(release: Release) {
  const { repo, tag, commit } = release;
  await writeManifests(release);
  const paths = RELEASED.flatMap(({ app, manifest }) => [
    join(BUNDLE, APPS[app].installer),
    join(BUNDLE, manifest),
  ]);
  try {
    await $`gh release create ${tag} ${paths} --repo ${repo} --draft --target ${commit} --generate-notes`.quiet();
    await $`gh release edit ${tag} --repo ${repo} --draft=false`.quiet();
  } catch (error) {
    const isDraft = await $`gh release view ${tag} --repo ${repo} --json isDraft --jq .isDraft`
      .nothrow()
      .quiet();
    if (isDraft.text().trim() === "true") {
      await $`gh release delete ${tag} --repo ${repo} --yes`.quiet();
    }
    throw error;
  }
}

async function run() {
  const { password, ...ready } = await prepare();
  const { repo, version, tag } = ready;
  await new Listr(
    [
      { title: "Wait for the checks on GitHub", task: async () => waitForChecks(ready) },
      {
        title: "Install the packages",
        task: async () => {
          await $`bun install --frozen-lockfile`.quiet();
        },
      },
      {
        title: `Build and sign Huss ${version}`,
        task: async () => buildSigned("overlay", version, password),
      },
      {
        title: `Build and sign Huss Notifier ${version}`,
        task: async () => buildSigned("notifier", version, password),
      },
      { title: `Publish ${tag}`, task: async () => publish(ready) },
    ],
    { rendererOptions: { showErrorMessage: false } },
  ).run();
  console.log(`https://github.com/${repo}/releases/tag/${tag}`);
}

try {
  await run();
} catch (error) {
  if (error instanceof $.ShellError) {
    console.error(error.stdout.toString() + error.stderr.toString());
    cancel("This command failed, so nothing was released.");
  } else {
    cancel(error instanceof Error ? error.message : String(error));
  }
  exit(1);
}
