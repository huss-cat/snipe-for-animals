import { afterAll, expect, test } from "bun:test";
import { FakeDiscord } from "./fake-discord";
import { FakeGitHub } from "./fake-github";
import { LocalServer } from "./local-server";

const CACHED_FOR_MS = 2000;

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
const server = await LocalServer.start(discord.webhookUrl, github.url);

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

test("/installer redirects to the newest Huss installer", async () => {
  const response = await server.request("/installer", { redirect: "manual" });
  expect(response.status).toBe(302);
  expect(response.headers.get("location")).toBe(
    "https://github.com/owner/huss/releases/download/v9.9.9/huss-setup.exe",
  );
});

test("/installer/notifier redirects to the newest notifier installer", async () => {
  const response = await server.request("/installer/notifier", { redirect: "manual" });
  expect(response.status).toBe(302);
  expect(response.headers.get("location")).toBe(
    "https://github.com/owner/huss/releases/download/v1.0.0/huss-notifier-setup.exe",
  );
});

test("/ serves the download page while /spawns and /updates reach the API", async () => {
  const page = await server.request("/");
  expect(page.status).toBe(200);
  expect(page.headers.get("content-type")).toContain("text/html");
  expect(server.responseBodies.at(-1)).toContain("<title>Huss | ");

  const spawn = { rarity: "Ascended", animal: "Blizzard Dragon", zone: "Subzero" };
  expect(await server.report(spawn)).toBe(202);

  const update = await server.request("/updates/latest.json");
  expect(update.status).toBe(200);
  expect(server.responseBodies.at(-1)).toBe(release["latest.json"]);
});

test("GitHub is asked once per cache period, and a new release shows after it", async () => {
  await Bun.sleep(CACHED_FOR_MS);
  const downloads = github.downloadsOf("latest.json");
  await server.request("/updates/latest.json");
  await server.request("/installer", { redirect: "manual" });
  await server.request("/updates/latest.json");
  expect(github.downloadsOf("latest.json")).toBe(downloads + 1);

  github.release({ ...release, "latest.json": manifest("10.0.0", "huss-setup.exe") });
  await server.request("/updates/latest.json");
  expect(server.responseBodies.at(-1)).toBe(release["latest.json"]);

  await Bun.sleep(CACHED_FOR_MS);
  await server.request("/updates/latest.json");
  expect(server.responseBodies.at(-1)).toBe(manifest("10.0.0", "huss-setup.exe"));
});
