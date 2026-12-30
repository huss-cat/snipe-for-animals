import { mkdir, mkdtemp, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, extname, join } from "node:path";
import { $, argv, file } from "bun";
import { array, looseObject, nullish, number, object, string, unknown } from "zod";

const TAR = "C:/Windows/System32/tar.exe";
const FRAMES_A_SHEET = 16;
const SHEET = "scale=480:-2,tile=4x4";
const VIDEO_FRAMES_A_SECOND = 4;
const KEYS = new Map([
  [13, "Enter"],
  [16, "Shift"],
  [27, "Esc"],
  [121, "F10"],
  [122, "F11"],
]);

const Sides = array(number());
const Languages = array(string());

const Report = looseObject({
  huss: string(),
  windows: unknown(),
  display_scale: nullish(number()),
  roblox_client: nullish(Sides),
  ocr_languages: nullish(Languages),
  feature: nullish(string()),
  trigger: unknown(),
  settings: unknown(),
});

const Event = looseObject({ before_ms: number(), kind: string() });
const Sent = object({ file: string(), line: number() });
const Key = object({ vk: number(), down: unknown() });

function describe(event: Record<string, unknown>) {
  const { kind, before_ms: _, injected, ...details } = event;
  if (kind === "sent") {
    const sent = Sent.parse(details);
    return `sent by ${basename(sent.file.replaceAll("\\", "/"))}:${sent.line}`;
  }
  const player = injected === false ? "PLAYER " : "";
  if (kind === "move") return `${player}mouse moves`;
  if (kind === "key") {
    const { vk, down } = Key.parse(details);
    const name = KEYS.get(vk) ?? String.fromCodePoint(vk);
    return `${player}key ${name} ${down === true ? "down" : "up"}`;
  }
  return `${player}${String(kind)} ${JSON.stringify(details)}`;
}

function isAiming(what: string) {
  return what.startsWith("sent by") || what.endsWith("mouse moves");
}

async function sortedNames(folder: string) {
  const names = await readdir(folder);
  return names.toSorted((left, right) => left.localeCompare(right));
}

function timeline(text: string) {
  const rows: { from: number; until: number; count: number; what: string }[] = [];
  for (const line of text.split("\n").filter(Boolean)) {
    const event = Event.parse(JSON.parse(line));
    const what = describe(event);
    const same = rows.slice(isAiming(what) ? -3 : -1).find((row) => row.what === what);
    if (same === undefined) {
      rows.push({ from: event.before_ms, until: event.before_ms, count: 1, what });
    } else {
      same.count += 1;
      same.until = event.before_ms;
    }
  }
  return rows.map(({ from, until, count, what }) =>
    count === 1 ? `-${from} ms  ${what}` : `-${from} to -${until} ms  ${what} (${count} times)`,
  );
}

async function sheets(folder: string, frames: string[]) {
  const starts = Array.from(
    { length: Math.ceil(frames.length / FRAMES_A_SHEET) },
    (_, index) => index * FRAMES_A_SHEET,
  );
  await Promise.all(
    starts.map(async (start) => {
      const shown = frames.slice(start, start + FRAMES_A_SHEET);
      const list = join(folder, `sheet-${start}.txt`);
      await Bun.write(list, shown.map((name) => `file 'frames/${name}'\n`).join(""));
      const sheet = join(folder, `sheet-${start}.png`);
      await $`ffmpeg -v error -y -r 1 -f concat -safe 0 -i ${list} -vf ${SHEET} -frames:v 1 ${sheet}`;
      await rm(list);
      console.log(`${sheet}  ${shown[0]} to ${shown.at(-1)}`);
    }),
  );
}

async function unpackReport(path: string, folder: string) {
  await $`${TAR} -xf ${path} -C ${folder}`;
  const report = Report.parse(await file(join(folder, "report.json")).json());
  const { huss, feature, trigger, roblox_client: client, display_scale: scale } = report;
  console.log(`Huss ${huss}, ${feature ?? "no feature"}: ${JSON.stringify(trigger)}`);
  console.log(`Roblox ${client?.join(" x ") ?? "unknown size"}, display scale ${scale}`);
  console.log(`Text recognition ${report.ocr_languages?.join(", ")}`);
  console.log(`Windows ${JSON.stringify(report.windows)}`);
  console.log(`Settings ${JSON.stringify(report.settings)}`);
  const events = file(join(folder, "events.jsonl"));
  if (await events.exists()) {
    const lines = timeline(await events.text());
    await Bun.write(join(folder, "timeline.txt"), lines.join("\n"));
    console.log(`Timeline, ${lines.length} lines: ${join(folder, "timeline.txt")}`);
  }
  const frames = await sortedNames(join(folder, "frames")).catch(() => []);
  await sheets(folder, frames);
}

async function unpackVideo(path: string, folder: string) {
  const filter = `fps=${VIDEO_FRAMES_A_SECOND},${SHEET}`;
  await $`ffmpeg -v error -i ${path} -vf ${filter} ${join(folder, "sheet-%02d.png")}`;
  for (const name of await sortedNames(folder)) console.log(join(folder, name));
}

const paths = argv.slice(2);
if (paths.length === 0) throw new Error("Give the path of a report .zip or a video.");
const root = join(tmpdir(), "huss-reports");
await mkdir(root, { recursive: true });
for (const path of paths) {
  // eslint-disable-next-line no-await-in-loop -- One report after the other keeps the output readable.
  const folder = await mkdtemp(join(root, "report-"));
  console.log(`\n${path}\n${folder}`);
  const unpack = extname(path) === ".zip" ? unpackReport : unpackVideo;
  // eslint-disable-next-line no-await-in-loop -- As above.
  await unpack(path, folder);
}
