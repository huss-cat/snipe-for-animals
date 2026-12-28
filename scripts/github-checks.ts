import { $ } from "bun";
import { array, nullable, object, string } from "zod";

const CHECKS_ON_GITHUB = ["typescript", "clippy", "tests", "security"];
export const LOOK_AGAIN_MS = 10_000;

const CheckRun = object({ name: string(), conclusion: nullable(string()) });

interface Commit {
  repo: string;
  commit: string;
}

async function checksPassedOnGitHub({ repo, commit }: Commit) {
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

export async function waitForChecks(target: Commit) {
  if (await checksPassedOnGitHub(target)) return;
  await Bun.sleep(LOOK_AGAIN_MS);
  await waitForChecks(target);
}
