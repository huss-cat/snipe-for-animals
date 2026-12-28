import { afterAll, test } from "bun:test";
import { FakeDiscord } from "./fake-discord";
import { LocalServer } from "./local-server";
import { closeAll, connect, told } from "./online-app";

const EVICTED_AFTER_MS = 18_000;
const LONG_TEST_TIMEOUT_MS = 40_000;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

test(
  "the count is right after the object is evicted and wakes up",
  async () => {
    const first = await connect(server);
    const second = await connect(server);
    await told(first, 2);
    await Bun.sleep(EVICTED_AFTER_MS);
    const third = await connect(server);
    await told(third, 3);
    await told(first, 3);
    await told(second, 3);
    await closeAll([first, second, third]);
  },
  LONG_TEST_TIMEOUT_MS,
);
