import { join } from "node:path";
import { file } from "bun";
import { ROOT } from "./apps";

const SHOWN = 10;
const TEST_CASE =
  /<testcase name="(?<name>[^"]+)" classname="(?<crate>[^"]+)"[^>]*? time="(?<seconds>[\d.]+)"/gu;

const report = await file(join(ROOT, "target/nextest/default/junit.xml")).text();
const tests = [...report.matchAll(TEST_CASE)].map(({ groups }) => ({
  name: `${groups?.crate ?? ""} ${groups?.name ?? ""}`,
  seconds: Number(groups?.seconds),
}));
tests.sort((first, second) => second.seconds - first.seconds);
for (const { name, seconds } of tests.slice(0, SHOWN)) {
  console.log(`${seconds.toFixed(2).padStart(6)} s  ${name}`);
}
