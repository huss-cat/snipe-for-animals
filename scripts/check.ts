import { join } from "node:path";
import { exit, stdout } from "node:process";
import { styleText } from "node:util";
import { $, argv, env, file, Glob } from "bun";
import { Listr } from "listr2";
import { ROOT } from "./apps";

const NEXTEST =
  "cargo nextest run --locked --workspace --exclude huss --exclude huss-notifier-app --cargo-quiet";
const COLORS = stdout.isTTY ? { FORCE_COLOR: "1", CARGO_TERM_COLOR: "always" } : {};

interface Check {
  name: string;
  part: "typescript" | "server" | "web" | "rust";
  waitsFor?: string[];
  run: () => Promise<{ passed: boolean; output: string }>;
}

function command(line: string) {
  return async () => {
    const { exitCode, stdout: output } = await $`${line.split(" ")} 2>&1`
      .cwd(ROOT)
      .env({ ...env, ...COLORS })
      .nothrow()
      .quiet();
    return { passed: exitCode === 0, output: output.toString() };
  };
}

async function noAppTests() {
  const paths = await Array.fromAsync(new Glob("apps/*/src-tauri/src/**/*.rs").scan(ROOT));
  const found = await Promise.all(
    paths.map(async (path) => {
      const text = await file(join(ROOT, path)).text();
      return text.includes("#[test]") ? [path] : [];
    }),
  );
  const tested = found.flat();
  const output = `${tested.join("\n")}\ncargo test skips the app crates because Tauri is slow to build. Put this code and its test in a crate under crates/.`;
  return { passed: tested.length === 0, output };
}

// The server and Rust tests measure time, so they wait until nothing compiles any more.
const CHECKS: Check[] = [
  {
    name: "worker-types",
    part: "typescript",
    run: command("bun run --silent --cwd apps/server types"),
  },
  {
    name: "typecheck",
    part: "typescript",
    waitsFor: ["worker-types"],
    run: command("bun check --no-script"),
  },
  {
    name: "lint",
    part: "typescript",
    waitsFor: ["worker-types"],
    run: command("bun lint --no-script"),
  },
  { name: "format", part: "typescript", run: command("bun fmt --no-script --check") },
  { name: "script-tests", part: "typescript", run: command("bun test --only-failures ./scripts") },
  {
    name: "overlay-tests",
    part: "typescript",
    run: command("bun run --silent --cwd apps/overlay test"),
  },
  { name: "overlay-ui", part: "typescript", run: command("bun apps/overlay/scripts/build-ui.ts") },
  // Both write the built server to apps/server/.cloudflare/output.
  {
    name: "server-dry-run",
    part: "server",
    run: command("bun run --silent --cwd apps/server deploy --dry-run"),
  },
  {
    name: "server-tests",
    part: "server",
    waitsFor: ["server-dry-run", "cargo-test-build"],
    run: command("bun run --silent --cwd apps/server test"),
  },
  {
    name: "web-dry-run",
    part: "web",
    run: command("bun run --silent --cwd apps/web deploy --dry-run"),
  },
  { name: "no-app-tests", part: "rust", run: noAppTests },
  { name: "cargo-fmt", part: "rust", run: command("cargo fmt --check") },
  {
    name: "clippy",
    part: "rust",
    waitsFor: ["overlay-ui"],
    run: command("cargo clippy --locked --workspace --all-targets --quiet -- -D warnings"),
  },
  {
    name: "cargo-test-build",
    part: "rust",
    waitsFor: ["clippy"],
    run: command(`${NEXTEST} --no-run`),
  },
  { name: "cargo-test", part: "rust", waitsFor: ["cargo-test-build"], run: command(NEXTEST) },
];

async function runChecks(chosen: string[]) {
  const names = new Set(CHECKS.flatMap(({ name, part }) => [name, part]));
  const unknown = chosen.filter((name) => !names.has(name));
  if (unknown.length > 0) {
    throw new Error(`No check named ${unknown.join(", ")}. Pick from: ${[...names].join(", ")}`);
  }
  const checks = CHECKS.filter(
    ({ name, part }) => chosen.length === 0 || chosen.includes(name) || chosen.includes(part),
  );
  const finished = new Map(checks.map(({ name }) => [name, Promise.withResolvers<undefined>()]));
  const failures: { name: string; output: string }[] = [];
  const list = new Listr(
    checks.map(({ name, waitsFor = [], run }) => ({
      title: name,
      task: async (_context, task) => {
        await Promise.all(waitsFor.map(async (other) => finished.get(other)?.promise));
        const start = performance.now();
        const { passed, output } = await run();
        finished.get(name)?.resolve(undefined);
        const seconds = ((performance.now() - start) / 1000).toFixed(1);
        task.title = `${name} ${styleText("dim", `${seconds} s`)}`;
        if (passed) return;
        failures.push({ name, output });
        throw new Error(name);
      },
    })),
    { concurrent: true, exitOnError: false, rendererOptions: { showErrorMessage: false } },
  );
  await list.run();
  for (const { name, output } of failures) {
    console.log(`\n${styleText(["bold", "red"], name)}\n${output.trim()}`);
  }
  return failures.length === 0;
}

if (!(await runChecks(argv.slice(2)))) exit(1);
