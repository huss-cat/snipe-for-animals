import { afterAll, expect, test } from "bun:test";
import { eventually } from "./eventually";
import { FakeDiscord } from "./fake-discord";
import { LocalServer, REPORT_KEY, uniqueName } from "./local-server";

const WINDOW_MS = 30_000;
const GIVE_UP_MS = 15_000;
const RETRY_INTERVAL_MS = 1000;
const LONG_TEST_TIMEOUT_MS = WINDOW_MS + 10_000;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

function spawnOf(animal: string) {
  return { rarity: "Infinite", animal, zone: "Subzero" };
}

async function sleepUntil(time: number) {
  await Bun.sleep(Math.max(0, time - Date.now()));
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

test.concurrent(
  "the same spawn reported again after the 30 s window posts again",
  async () => {
    const firstReport = Date.now();
    expect(await server.report(spawnOf("Ember Lynx"))).toBe(202);
    await discord.delivery("Ember Lynx");
    await sleepUntil(firstReport + WINDOW_MS - 5000);
    expect(await server.report(spawnOf("Ember Lynx"))).toBe(202);
    await sleepUntil(firstReport + WINDOW_MS + 1000);
    expect(await server.report(spawnOf("Ember Lynx"))).toBe(202);
    await eventually(() =>
      discord.attemptsFor("Ember Lynx").find((attempt) => attempt.at > firstReport + WINDOW_MS),
    );
    expect(statusesFor("Ember Lynx")).toEqual([200, 200]);
  },
  LONG_TEST_TIMEOUT_MS,
);

test.concurrent(
  "a message Discord keeps failing is dropped 15 s after the report",
  async () => {
    discord.respondTo("Cinder Yak", () => new Response(null, { status: 503 }));
    const reportedAt = Date.now();
    expect(await server.report(spawnOf("Cinder Yak"))).toBe(202);
    await sleepUntil(reportedAt + GIVE_UP_MS + 3 * RETRY_INTERVAL_MS);
    const marker = uniqueName("Marker");
    expect(await server.report(spawnOf(marker))).toBe(202);
    await discord.delivery(marker);
    const attempts = discord.attemptsFor("Cinder Yak");
    const latestArrival = reportedAt + GIVE_UP_MS + RETRY_INTERVAL_MS;
    expect(attempts.length).toBeGreaterThan(10);
    expect(attempts.every((attempt) => attempt.status === 503)).toBe(true);
    expect(attempts.every((attempt) => attempt.at < latestArrival)).toBe(true);
    expect(server.logs).toContain("Dropped a message that was not delivered in time");
  },
  LONG_TEST_TIMEOUT_MS,
);

test("no response or log contains the webhook URL or the key", () => {
  for (const secret of [discord.webhookUrl, "fake-webhook-token", REPORT_KEY]) {
    expect(server.logs).not.toContain(secret);
    expect(server.responseBodies.filter((body) => body.includes(secret))).toEqual([]);
  }
});
