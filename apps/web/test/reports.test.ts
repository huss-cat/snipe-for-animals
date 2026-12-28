import { afterAll, expect, test } from "bun:test";
import { FakeDiscord } from "./fake-discord";
import { LocalServer, sign, uniqueIp, uniqueName } from "./local-server";

const REPORTED_AT = /, reported <t:\d+:R>$/u;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

function spawnOf(animal: string, zone = "Subzero", rarity = "Ascended") {
  return { rarity, animal, zone };
}

async function settledAttemptsSince(mark: number) {
  const marker = uniqueName("Marker");
  const markerZone = uniqueName("Zone");
  expect(await server.report(spawnOf(marker, markerZone, "Infinite"))).toBe(202);
  await discord.delivery(marker);
  return discord.attempts.slice(mark).filter((attempt) => !attempt.content.includes(marker));
}

async function postedSince(mark: number) {
  const attempts = await settledAttemptsSince(mark);
  const withoutTime = attempts.map((attempt) => attempt.content.replace(REPORTED_AT, ""));
  return withoutTime.toSorted((left, right) => left.localeCompare(right));
}

test("signing matches the fixed test vector", async () => {
  const key = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
  const body = '{"rarity":"Ascended","animal":"Blizzard Dragon","zone":"Subzero"}';
  expect(await sign(key, 1_798_000_000, body)).toBe(
    "a91514d198776f475419c40bd8cf4a97dcea5743cfecc004565a2a323c235afa",
  );
});

test("unsigned, wrongly signed, altered and stale reports get 401 and post nothing", async () => {
  const mark = discord.attempts.length;
  const spawn = spawnOf("Forged Phoenix");
  const otherBody = JSON.stringify(spawnOf("Forged Pigeon"));
  const now = Math.floor(Date.now() / 1000);
  const unsigned = await server.request("/spawns", {
    method: "POST",
    body: JSON.stringify(spawn),
    headers: { "content-type": "application/json", "cf-connecting-ip": uniqueIp() },
  });
  const statuses = await Promise.all([
    server.report(spawn, { key: "ff".repeat(32) }),
    server.report(spawn, { signedBody: otherBody }),
    server.report(spawn, { time: now - 601 }),
    server.report(spawn, { time: now + 660 }),
    server.report(spawn, { headers: { "x-huss-signature": "A".repeat(64) } }),
    server.report(spawn, { headers: { "x-huss-time": "soon" } }),
  ]);
  expect([unsigned.status, ...statuses]).toEqual([401, 401, 401, 401, 401, 401, 401]);
  expect(await settledAttemptsSince(mark)).toEqual([]);
});

test("a valid report posts at once, naming the canonical rarity, animal and zone", async () => {
  const reportedAt = Math.floor(Date.now() / 1000);
  expect(await server.report(spawnOf("Blizzard  Dragon ", " Subzero", "ascended"))).toBe(202);
  const delivery = await discord.delivery("Blizzard Dragon");
  const seconds = Number(/<t:(?<seconds>\d+):R>/u.exec(delivery.content)?.groups?.seconds);
  expect(seconds - reportedAt).toBeLessThanOrEqual(1);
  expect(delivery.content).toBe(
    `<@&1585067128103506201> **Ascended Blizzard Dragon** is spawning in **Subzero**, reported <t:${seconds}:R>`,
  );
  expect(delivery.allowedMentions).toEqual({ parse: [], roles: ["1585067128103506201"] });
});

test("50 parallel identical reports post one message", async () => {
  const mark = discord.attempts.length;
  const reports = Array.from({ length: 50 }, async () => server.report(spawnOf("Aurora Stag")));
  expect(new Set(await Promise.all(reports))).toEqual(new Set([202]));
  expect(await postedSince(mark)).toEqual([
    "<@&1585067128103506201> **Ascended Aurora Stag** is spawning in **Subzero**",
  ]);
});

test("misread duplicates post one message with the first wording", async () => {
  const mark = discord.attempts.length;
  expect(await server.report(spawnOf("Glacier Wyrm", "Frostfall"))).toBe(202);
  const misreads = [
    spawnOf("Glacier Wyrn", "Frostfall"),
    spawnOf("Glaciar Wyrm", "Frostfal"),
    spawnOf("GLACIER WYRM", "frostfall"),
    spawnOf("Glacier. Wyrm", "Frost-fall"),
  ];
  const statuses = await Promise.all(misreads.map(async (misread) => server.report(misread)));
  expect(statuses).toEqual([202, 202, 202, 202]);
  expect(await postedSince(mark)).toEqual([
    "<@&1585067128103506201> **Ascended Glacier Wyrm** is spawning in **Frostfall**",
  ]);
});

test("different spawns at the same time post one message each", async () => {
  const mark = discord.attempts.length;
  const spawns = [
    spawnOf("Frost Moth", "Tundra"),
    spawnOf("Frost Wolf", "Tundra"),
    spawnOf("Frost Moth", "Volcano"),
    spawnOf("Frost Moth", "Tundra", "Infinite"),
  ];
  const statuses = await Promise.all(spawns.map(async (spawn) => server.report(spawn)));
  expect(statuses).toEqual([202, 202, 202, 202]);
  expect(await postedSince(mark)).toEqual([
    "<@&1585067128103506201> **Ascended Frost Moth** is spawning in **Tundra**",
    "<@&1585067128103506201> **Ascended Frost Moth** is spawning in **Volcano**",
    "<@&1585067128103506201> **Ascended Frost Wolf** is spawning in **Tundra**",
    "<@&1585067149616218122> **Infinite Frost Moth** is spawning in **Tundra**",
  ]);
});

test("invalid input, mentions, links and markdown get 400 and post nothing", async () => {
  const mark = discord.attempts.length;
  const bodies = [
    "not json",
    "null",
    "[]",
    "{}",
    JSON.stringify({ rarity: "Ascended", animal: "Ice Bat" }),
    JSON.stringify(spawnOf("Ice Bat", "Subzero", "Legendary")),
    JSON.stringify({ rarity: 1, animal: "Ice Bat", zone: "Subzero" }),
    JSON.stringify(spawnOf("", "Subzero")),
    JSON.stringify(spawnOf("A".repeat(41))),
    JSON.stringify(spawnOf(`Ice Bat${" ".repeat(1100)}`)),
  ];
  const injections = [
    "@everyone",
    "<@123456789>",
    "<@&123456789>",
    "**Bold**",
    "[Click](https://evil.example)",
    "https://evil.example",
    "`Code`",
    "Under_score",
    "||Spoiler||",
    "~~Strike~~",
    "> Quote",
    "-# Small",
    ". Dot first",
    "& Ampersand first",
    "Ice Bat\n# Huge",
  ];
  const statuses = await Promise.all([
    ...bodies.map(async (body) => server.report(body)),
    ...injections.map(async (text) => server.report(spawnOf(text))),
    ...injections.map(async (text) => server.report(spawnOf("Ice Bat", text))),
  ]);
  expect(new Set(statuses)).toEqual(new Set([400]));
  expect(await settledAttemptsSince(mark)).toEqual([]);
});

test("one IP gets 429 after 10 reports a minute while other IPs still get through", async () => {
  const ip = uniqueIp();
  const spawn = spawnOf("Rime Owl");
  const reports = Array.from({ length: 11 }, async () => server.report(spawn, { ip }));
  const statuses = await Promise.all(reports);
  expect(statuses.toSorted((left, right) => left - right)).toEqual([
    ...Array.from({ length: 10 }, () => 202),
    429,
  ]);
  expect(await server.report(spawn)).toBe(202);
});
