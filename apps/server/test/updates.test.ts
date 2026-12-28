import { afterAll, expect, test } from "bun:test";
import { FakeDiscord } from "./fake-discord";
import { FakeGitHub } from "./fake-github";
import { LocalServer } from "./local-server";

const CACHED_FOR_MS = 2000;
const LONG_TEST_TIMEOUT_MS = 2 * CACHED_FOR_MS + 10_000;

function manifest(version: string, installer: string) {
  return JSON.stringify({
    version,
    url: `https://github.com/owner/huss/releases/download/v${version}/${installer}`,
    signature: "sig",
  });
}

const release = {
  "latest.json": manifest("9.9.9", "huss-setup.exe"),
  "notifier-latest.json": manifest("1.0.0", "huss-notifier-setup.exe"),
};

const discord = new FakeDiscord();
const github = new FakeGitHub();
github.release(release);
const server = await LocalServer.start(discord.webhookUrl, { githubUrl: github.url });

afterAll(async () => {
  await server.stop();
  await discord.stop();
  await github.stop();
});

test("the update addresses answer with the manifests of the newest release", async () => {
  const huss = await server.request("/updates/latest.json");
  expect(huss.status).toBe(200);
  expect(huss.headers.get("content-type")).toBe("application/json");
  expect(huss.headers.get("set-cookie")).toBeNull();
  expect(huss.headers.get("access-control-allow-origin")).toBe("*");
  expect(server.responseBodies.at(-1)).toBe(release["latest.json"]);

  const notifier = await server.request("/updates/notifier-latest.json");
  expect(notifier.status).toBe(200);
  expect(server.responseBodies.at(-1)).toBe(release["notifier-latest.json"]);
});

test("any other file under /updates gets 404 without asking GitHub", async () => {
  const downloads = github.downloads.length;
  const response = await server.request("/updates/huss-setup.exe");
  expect(response.status).toBe(404);
  expect(github.downloads.length).toBe(downloads);
});

test(
  "GitHub is asked once per cache period, and a new release shows after it",
  async () => {
    await Bun.sleep(CACHED_FOR_MS);
    const downloads = github.downloadsOf("latest.json");
    await server.request("/updates/latest.json");
    await server.request("/updates/latest.json");
    expect(github.downloadsOf("latest.json")).toBe(downloads + 1);

    github.release({ ...release, "latest.json": manifest("10.0.0", "huss-setup.exe") });
    await server.request("/updates/latest.json");
    expect(server.responseBodies.at(-1)).toBe(release["latest.json"]);

    await Bun.sleep(CACHED_FOR_MS);
    await server.request("/updates/latest.json");
    expect(server.responseBodies.at(-1)).toBe(manifest("10.0.0", "huss-setup.exe"));
  },
  LONG_TEST_TIMEOUT_MS,
);
