import { afterAll, expect, test } from "bun:test";
import { eventually } from "./eventually";
import { FakeDiscord } from "./fake-discord";
import { LocalServer, REPORT_KEY, uniqueName } from "./local-server";

const WINDOW_MS = 6000;
const GIVE_UP_MS = 5000;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

function spawnOf(animal: string) {
  return { rarity: "Infinite", animal, zone: "Subzero" };
}

async function reportedEarlierBy(animal: string, milliseconds: number) {
  const spawns = await server.storage("Spawns", "spawns");
  await spawns.exec(
    "UPDATE sightings SET reported_at = reported_at - ? WHERE animal = ?",
    milliseconds,
    animal,
  );
}

// Messages go out in the order they came in, so every earlier one has had its turn.
async function deliveredAfter() {
  const marker = uniqueName("Marker");
  expect(await server.report(spawnOf(marker))).toBe(202);
  await discord.delivery(marker);
}

function statusesFor(animal: string) {
  return discord.attemptsFor(animal).map((attempt) => attempt.status);
}

test("Discord 429 is honored, then the message posts once", async () => {
  discord.respondTo("Hail Ram", (previousAttempts) =>
    previousAttempts === 0
      ? Response.json({ message: "You are being rate limited.", retry_after: 0.3 }, { status: 429 })
      : undefined,
  );
  expect(await server.report(spawnOf("Hail Ram"))).toBe(202);
  const delivery = await discord.delivery("Hail Ram");
  const [rateLimited] = discord.attemptsFor("Hail Ram");
  expect(statusesFor("Hail Ram")).toEqual([429, 200]);
  expect(delivery.at - (rateLimited?.at ?? 0)).toBeGreaterThanOrEqual(300);
});

test("the same spawn reported again after the window posts again", async () => {
  expect(await server.report(spawnOf("Ember Lynx"))).toBe(202);
  await discord.delivery("Ember Lynx");
  expect(await server.report(spawnOf("Ember Lynx"))).toBe(202);
  await deliveredAfter();
  expect(statusesFor("Ember Lynx")).toEqual([200]);
  await reportedEarlierBy("Ember Lynx", WINDOW_MS);
  expect(await server.report(spawnOf("Ember Lynx"))).toBe(202);
  await eventually(() => discord.attemptsFor("Ember Lynx")[1]);
  expect(statusesFor("Ember Lynx")).toEqual([200, 200]);
});

test("a message Discord keeps failing is tried again, then dropped", async () => {
  discord.respondTo("Cinder Yak", () => new Response(null, { status: 503 }));
  expect(await server.report(spawnOf("Cinder Yak"))).toBe(202);
  await eventually(() => discord.attemptsFor("Cinder Yak")[1]);
  await reportedEarlierBy("Cinder Yak", GIVE_UP_MS);
  await server.waitForLog("Dropped a message that was not delivered in time");
  const tried = statusesFor("Cinder Yak");
  await deliveredAfter();
  expect(statusesFor("Cinder Yak")).toEqual(tried);
  expect(new Set(tried)).toEqual(new Set([503]));
});

test("no response or log contains the webhook URL or the key", () => {
  for (const secret of [discord.webhookUrl, "fake-webhook-token", REPORT_KEY]) {
    expect(server.logs).not.toContain(secret);
    expect(server.responseBodies.filter((body) => body.includes(secret))).toEqual([]);
  }
});
