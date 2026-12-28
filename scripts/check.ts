import { dirname, join } from "node:path";
import { exit } from "node:process";
import { $, argv, file, Glob } from "bun";
import { ROOT } from "./apps";

const CARGO_TEST = "cargo test --locked --workspace --exclude huss --exclude huss-notifier-app";

interface Check {
  name: string;
  part: "typescript" | "server" | "web" | "rust";
  waitsFor?: string[];
  run: () => Promise<{ passed: boolean; output: string }>;
}

async function run(args: string[], cwd = ROOT) {
  const { exitCode, stdout } = await $`${args} 2>&1`.cwd(cwd).nothrow().quiet();
  return { passed: exitCode === 0, output: stdout.toString() };
}

function command(line: string) {
  return async () => run(line.split(" "));
}

function testProgram(line: string) {
  const message: unknown = JSON.parse(line);
  if (typeof message !== "object" || message === null) return [];
  if (!("profile" in message && "executable" in message && "manifest_path" in message)) return [];
  const { profile, executable, manifest_path: manifest } = message;
  const isTest = typeof profile === "object" && profile !== null && "test" in profile;
  if (!isTest || profile.test !== true || typeof executable !== "string") return [];
  return typeof manifest === "string" ? [{ executable, folder: dirname(manifest) }] : [];
}

async function buildTests() {
  const args = [...CARGO_TEST.split(" "), "--no-run", "--message-format=json-render-diagnostics"];
  const { exitCode, stdout, stderr } = await $`${args}`.cwd(ROOT).nothrow().quiet();
  const programs = stdout
    .toString()
    .split("\n")
    .filter(Boolean)
    .flatMap((line) => testProgram(line));
  return { passed: exitCode === 0, output: stderr.toString(), programs };
}

const built: { tests?: ReturnType<typeof buildTests> } = {};

async function testBuild() {
  built.tests ??= buildTests();
  return built.tests;
}

// Cargo runs the test programs one after another.
async function runTests() {
  const { passed, programs } = await testBuild();
  if (!passed) return { passed, output: "The test build failed." };
  const results = await Promise.all([
    ...programs.map(async ({ executable, folder }) => run([executable], folder)),
    run([...CARGO_TEST.split(" "), "--doc"]),
  ]);
  const failed = results.filter((result) => !result.passed);
  return { passed: failed.length === 0, output: failed.map(({ output }) => output).join("\n") };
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

const CHECKS: Check[] = [
  { name: "worker-types", part: "typescript", run: command("bun run --cwd apps/server types") },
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
  { name: "script-tests", part: "typescript", run: command("bun test ./scripts") },
  { name: "overlay-tests", part: "typescript", run: command("bun run --cwd apps/overlay test") },
  { name: "overlay-ui", part: "typescript", run: command("bun apps/overlay/scripts/build-ui.ts") },
  // Both write the built server to apps/server/.cloudflare/output.
  {
    name: "server-dry-run",
    part: "server",
    run: command("bun run --cwd apps/server deploy --dry-run"),
  },
  {
    name: "server-tests",
    part: "server",
    waitsFor: ["server-dry-run"],
    run: command("bun run --cwd apps/server test"),
  },
  { name: "web-dry-run", part: "web", run: command("bun run --cwd apps/web deploy --dry-run") },
  { name: "no-app-tests", part: "rust", run: noAppTests },
  { name: "cargo-fmt", part: "rust", run: command("cargo fmt --check") },
  { name: "cargo-test-build", part: "rust", run: testBuild },
  { name: "cargo-test", part: "rust", waitsFor: ["cargo-test-build"], run: runTests },
  // Clippy waits for the build lock, and the app's build script reads the UI build.
  {
    name: "clippy",
    part: "rust",
    waitsFor: ["cargo-test-build", "overlay-ui"],
    run: command("cargo clippy --locked --workspace --all-targets -- -D warnings"),
  },
];

async function report(one: Check, finished: Map<string, Promise<boolean>>) {
  await Promise.all((one.waitsFor ?? []).map(async (name) => finished.get(name)));
  const start = performance.now();
  const { passed, output } = await one.run();
  const seconds = ((performance.now() - start) / 1000).toFixed(1).padStart(6);
  console.log(`${passed ? "ok  " : "FAIL"}${seconds} s  ${one.name}`);
  if (!passed) console.log(`${output.trimEnd()}\n`);
  return passed;
}

export async function runChecks(chosen: string[]) {
  const names = new Set(CHECKS.flatMap(({ name, part }) => [name, part]));
  const unknown = chosen.filter((name) => !names.has(name));
  if (unknown.length > 0) {
    throw new Error(`No check named ${unknown.join(", ")}. Pick from: ${[...names].join(", ")}`);
  }
  const finished = new Map<string, Promise<boolean>>();
  for (const one of CHECKS) {
    if (chosen.length === 0 || chosen.includes(one.name) || chosen.includes(one.part)) {
      finished.set(one.name, report(one, finished));
    }
  }
  const results = await Promise.all(finished.values());
  return results.every(Boolean);
}

if (import.meta.main && !(await runChecks(argv.slice(2)))) exit(1);
