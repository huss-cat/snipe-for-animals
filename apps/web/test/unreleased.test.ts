import { afterAll, expect, test } from "bun:test";
import { FakeDiscord } from "./fake-discord";
import { FakeGitHub } from "./fake-github";
import { LocalServer } from "./local-server";

const manifest = JSON.stringify({ version: "9.9.9", url: "https://example.com", signature: "sig" });

const discord = new FakeDiscord();
const github = new FakeGitHub();
const server = await LocalServer.start(discord.webhookUrl, github.url);

afterAll(async () => {
  await server.stop();
  await discord.stop();
  await github.stop();
});

test("/installer/notifier says so before the notifier's first release", async () => {
  const response = await server.request("/installer/notifier", { redirect: "manual" });
  expect(response.status).toBe(404);
  expect(server.responseBodies.at(-1)).toBe("Huss Notifier has no release yet.");
});

test("an update address is 404 before the first release and the manifest right after", async () => {
  const before = await server.request("/updates/latest.json");
  expect(before.status).toBe(404);

  github.release({ "latest.json": manifest });
  const after = await server.request("/updates/latest.json");
  expect(after.status).toBe(200);
  expect(server.responseBodies.at(-1)).toBe(manifest);
});

test("while GitHub is down the addresses fail, and work as soon as it is back", async () => {
  github.release({ "latest.json": manifest, "notifier-latest.json": manifest });
  github.down = true;
  const update = await server.request("/updates/notifier-latest.json");
  expect(update.status).toBe(502);
  const installer = await server.request("/installer/notifier", { redirect: "manual" });
  expect(installer.status).toBe(502);

  github.down = false;
  const back = await server.request("/updates/notifier-latest.json");
  expect(back.status).toBe(200);
  expect(server.responseBodies.at(-1)).toBe(manifest);
});

test("an unknown path gets 404", async () => {
  const response = await server.request("/download");
  expect(response.status).toBe(404);
});
