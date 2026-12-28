import { afterAll, expect, test } from "bun:test";
import { array, nullable, object, optional, string } from "zod";
import { type Attempt, FakeDiscord } from "./fake-discord";
import { LocalServer, REPORT_KEY, sign, uniqueIp, uniqueName } from "./local-server";

const UPLOADS_PER_NETWORK = 10;
const SPAWN_PICTURES_PER_HOUR = 20;
const MAX_BYTES = 1024;

const Field = object({ name: string(), value: nullable(string()) });
const Embed = object({ title: string(), description: optional(string()), fields: array(Field) });
const Payload = object({ embeds: array(Embed) });

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

interface UploadOptions {
  ip?: string;
  file?: Uint8Array;
  key?: string;
  details?: string;
}

function errorOf(message: string, feature: string | null = "Animal farm") {
  return { message, feature, huss: "0.5.0", windows: "Windows 11", roblox: "1280x720" };
}

async function upload(kind: string, details: unknown, options: UploadOptions = {}) {
  const header = options.details ?? new TextEncoder().encode(JSON.stringify(details)).toBase64();
  const time = Math.floor(Date.now() / 1000);
  const response = await server.request(`/uploads/${kind}`, {
    method: "POST",
    body: options.file ?? new Uint8Array([1, 2, 3]),
    headers: {
      "content-type": "application/octet-stream",
      "cf-connecting-ip": options.ip ?? uniqueIp(),
      "x-huss-time": String(time),
      "x-huss-signature": await sign(options.key ?? REPORT_KEY, time, header),
      "x-huss-details": header,
    },
  });
  return response.status;
}

function networkOf(id: number) {
  return (host: number) => `2001:db8:${id.toString(16)}:1::${host.toString(16)}`;
}

function embedOf(attempt: Attempt) {
  const [embed] = Payload.parse(JSON.parse(attempt.content)).embeds;
  return embed;
}

test("an error report posts its file to the errors channel, named after the feature and the error", async () => {
  const message = uniqueName("Range not found");
  expect(await upload("errors", errorOf(message), { file: new Uint8Array(MAX_BYTES) })).toBe(202);
  const attempt = await discord.delivery(message);
  expect(attempt.path).toEndWith("/errors");
  expect(attempt.fileName).toStartWith("animal-farm-range-not-found-");
  expect(attempt.allowedMentions).toEqual({ parse: [] });
  expect(embedOf(attempt)).toEqual({
    title: "Error: Animal farm",
    description: `\`\`\`\n${message}\n\`\`\``,
    fields: [
      { name: "Huss", value: "0.5.0" },
      { name: "Windows", value: "Windows 11" },
      { name: "Roblox window", value: "1280x720" },
    ],
  });
});

test("markdown in the details reaches Discord as plain text", async () => {
  const message = uniqueName("Markdown");
  const details = {
    message: `${message} [Click](https://evil.example)`,
    feature: "**Bold** _feature_",
    huss: "[0.5.0](https://evil.example)",
    windows: "<@&123> ||Spoiler||",
    roblox: "# Huge",
  };
  expect(await upload("errors", details)).toBe(202);
  const embed = embedOf(await discord.delivery(message));
  expect(embed?.title).toBe(String.raw`Error: \*\*Bold\*\* \_feature\_`);
  expect(embed?.description).toBe(`\`\`\`\n${details.message}\n\`\`\``);
  expect(embed?.fields.map((field) => field.value)).toEqual([
    String.raw`\[0.5.0\]\(https\://evil.example\)`,
    String.raw`\<\@&123\> \|\|Spoiler\|\|`,
    String.raw`\# Huge`,
  ]);
});

test("the same error from one network posts once an hour, from another network again", async () => {
  const details = errorOf(uniqueName("Repeated"));
  const address = networkOf(1);
  expect(await upload("errors", details, { ip: address(1) })).toBe(202);
  expect(await upload("errors", details, { ip: address(2) })).toBe(429);
  expect(await upload("errors", details)).toBe(202);
  expect(discord.attemptsFor(details.message)).toHaveLength(2);
});

test("unsigned, wrongly signed, undescribed and too large uploads post nothing", async () => {
  const mark = discord.attempts.length;
  const statuses = await Promise.all([
    upload("errors", errorOf("Wrong key"), { key: "ff".repeat(32) }),
    upload("errors", errorOf("Not base64"), { details: "not base64" }),
    upload("errors", { message: "No version" }),
    upload("errors", errorOf("Too large"), { file: new Uint8Array(MAX_BYTES + 1) }),
    upload("videos", errorOf("Unknown kind")),
  ]);
  const unsigned = await server.request("/uploads/errors", {
    method: "POST",
    body: "zip",
    headers: { "cf-connecting-ip": uniqueIp() },
  });
  expect([...statuses, unsigned.status]).toEqual([401, 400, 400, 400, 404, 401]);
  const marker = uniqueName("Marker");
  expect(await upload("errors", errorOf(marker))).toBe(202);
  const posted = discord.attempts.slice(mark);
  expect(posted).toHaveLength(1);
  expect(posted[0]?.content).toContain(marker);
});

test("one network posts 10 uploads an hour, whatever the error, while other networks still post", async () => {
  const address = networkOf(2);
  const messages = Array.from({ length: UPLOADS_PER_NETWORK + 1 }, () => uniqueName("Flood"));
  const statuses = await Promise.all(
    messages.map(async (message, host) =>
      upload("errors", errorOf(message), { ip: address(host) }),
    ),
  );
  expect(statuses.toSorted((left, right) => left - right)).toEqual([
    ...Array.from({ length: UPLOADS_PER_NETWORK }, () => 202),
    429,
  ]);
  const fromOtherNetwork = errorOf(uniqueName("Other network"));
  expect(await upload("errors", fromOtherNetwork)).toBe(202);
});

test("an upload Discord fails to take can be sent again", async () => {
  const details = errorOf(uniqueName("Discord down"));
  discord.respondTo(details.message, (previousAttempts) =>
    previousAttempts === 0 ? new Response(null, { status: 500 }) : undefined,
  );
  const ip = uniqueIp();
  expect(await upload("errors", details, { ip })).toBe(502);
  expect(await upload("errors", details, { ip })).toBe(202);
});

test("spawn pictures stop at 20 an hour from every network, and refused ones leave room", async () => {
  const first = networkOf(3);
  const second = networkOf(4);
  const picture = { message: "", feature: null, huss: "0.5.0", windows: null, roblox: null };
  const fromFirst = await Promise.all(
    Array.from({ length: UPLOADS_PER_NETWORK + 1 }, async (_, host) =>
      upload("spawns", picture, { ip: first(host) }),
    ),
  );
  expect(fromFirst.filter((status) => status === 202)).toHaveLength(UPLOADS_PER_NETWORK);
  const fromSecond = await Promise.all(
    Array.from({ length: SPAWN_PICTURES_PER_HOUR - UPLOADS_PER_NETWORK }, async (_, host) =>
      upload("spawns", picture, { ip: second(host) }),
    ),
  );
  expect(new Set(fromSecond)).toEqual(new Set([202]));
  expect(await upload("spawns", picture)).toBe(429);
  const error = errorOf(uniqueName("Errors still post"));
  expect(await upload("errors", error)).toBe(202);
  const pictures = discord.attempts.filter((attempt) => attempt.path.endsWith("/logs"));
  expect(pictures).toHaveLength(SPAWN_PICTURES_PER_HOUR);
  expect(pictures.every((attempt) => attempt.fileName === "spawn.jpg")).toBe(true);
});
