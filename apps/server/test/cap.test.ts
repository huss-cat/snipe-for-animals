import { afterAll, expect, test } from "bun:test";
import { eventually } from "./eventually";
import { FakeDiscord } from "./fake-discord";
import { LocalServer, uniqueName } from "./local-server";

const POSTS_PER_HOUR = 20;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

function spawnOf(animal: string) {
  return { rarity: "Ascended", animal, zone: "Subzero" };
}

test("no more than 20 messages post in an hour", async () => {
  const allowed = Array.from({ length: POSTS_PER_HOUR }, () => uniqueName("Capped"));
  const [retried = ""] = allowed;
  const overCap = uniqueName("Capped");
  discord.respondTo(retried, (previousAttempts) =>
    previousAttempts === 0 ? new Response(null, { status: 500 }) : undefined,
  );
  const statuses = await Promise.all(allowed.map(async (animal) => server.report(spawnOf(animal))));
  expect(new Set(statuses)).toEqual(new Set([202]));
  await eventually(() => discord.attemptsFor(retried).find((attempt) => attempt.status === 500));

  expect(await server.report(spawnOf(overCap))).toBe(202);
  await server.waitForLog(`Not posting: ${POSTS_PER_HOUR} posts in the last hour`);
  await Promise.all(allowed.map(async (animal) => discord.delivery(animal)));
  expect(discord.attemptsFor(overCap)).toEqual([]);
  const delivered = discord.attempts.filter((attempt) => attempt.status === 200);
  expect(delivered).toHaveLength(POSTS_PER_HOUR);
});
