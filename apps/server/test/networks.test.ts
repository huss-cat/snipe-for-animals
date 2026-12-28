import { afterAll, expect, test } from "bun:test";
import { FakeDiscord } from "./fake-discord";
import { LocalServer, uniqueName } from "./local-server";

const POSTS_PER_HOUR = 20;
const NEW_POSTS_PER_NETWORK = 5;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

function spawnOf(animal: string) {
  return { rarity: "Ascended", animal, zone: "Subzero" };
}

function addressInOneNetwork(host: number) {
  return `2001:db8:1:2::${host.toString(16)}`;
}

test("one /64 network posts 5 new spawns an hour, and a spawn it was refused posts from the next network", async () => {
  const animals = Array.from({ length: NEW_POSTS_PER_NETWORK + 1 }, () => uniqueName("Invented"));
  const statuses = [];
  for (const [host, animal] of animals.entries()) {
    // eslint-disable-next-line no-await-in-loop -- The last spawn must come after the others.
    statuses.push(await server.report(spawnOf(animal), { ip: addressInOneNetwork(host + 1) }));
  }
  expect(statuses).toEqual([202, 202, 202, 202, 202, 429]);
  const [refused = ""] = animals.slice(NEW_POSTS_PER_NETWORK);
  expect(discord.attemptsFor(refused)).toEqual([]);

  expect(await server.report(spawnOf(refused))).toBe(202);
  await Promise.all(animals.map(async (animal) => discord.delivery(animal)));
});

test("refused reports leave the 20 posts an hour to other networks", async () => {
  const others = Array.from({ length: POSTS_PER_HOUR - NEW_POSTS_PER_NETWORK - 1 }, () =>
    uniqueName("Real"),
  );
  const statuses = await Promise.all(others.map(async (animal) => server.report(spawnOf(animal))));
  expect(new Set(statuses)).toEqual(new Set([202]));
  await Promise.all(others.map(async (animal) => discord.delivery(animal)));
  expect(discord.attempts).toHaveLength(POSTS_PER_HOUR);
});
