import { afterAll, expect, test } from "bun:test";
import { eventually } from "./eventually";
import { FakeDiscord } from "./fake-discord";
import { LocalServer } from "./local-server";
import { closeAll, connect, told } from "./online-app";

const PING_EVERY_MS = 500;
// The local runtime drops a closed connection only once the object sleeps, 10 idle seconds later.
// Sweeping more often than that would keep it awake for good.
const SWEEP_EVERY_MS = 12_000;
const LONG_TEST_TIMEOUT_MS = 40_000;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl, { sweepEveryMs: SWEEP_EVERY_MS });

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

test(
  "a connection that stops pinging drops out without a close message",
  async () => {
    const alive = await connect(server);
    const pinging = setInterval(() => alive.socket.send("ping"), PING_EVERY_MS);
    const silent = await connect(server);
    await told(alive, 2);
    await told(alive, 1);
    expect(await eventually(() => silent.closedWith)).toBe(4000);
    clearInterval(pinging);
    await closeAll([alive]);
  },
  LONG_TEST_TIMEOUT_MS,
);
