import { afterAll, expect, test } from "bun:test";
import { eventually } from "./eventually";
import { FakeDiscord } from "./fake-discord";
import { LocalServer, REPORT_KEY, sign, uniqueIp } from "./local-server";

const CONNECTIONS_PER_IP = 20;
const EVICTED_AFTER_MS = 18_000;
const PING_EVERY_MS = 500;
const LONG_TEST_TIMEOUT_MS = 70_000;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);
const ipsUsed: string[] = [];

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

interface App {
  socket: WebSocket;
  counts: number[];
  closedWith?: number;
}

async function signedHeaders(ip: string) {
  ipsUsed.push(ip);
  const time = Math.floor(Date.now() / 1000);
  return {
    "cf-connecting-ip": ip,
    "x-huss-time": String(time),
    "x-huss-signature": await sign(REPORT_KEY, time, ""),
  };
}

async function connect(ip = uniqueIp()): Promise<App> {
  const url = new URL("/online", await server.url());
  url.protocol = "ws:";
  const socket = new WebSocket(url, { headers: await signedHeaders(ip) });
  const app: App = { socket, counts: [] };
  socket.addEventListener("message", (event) => {
    if (event.data !== "pong") app.counts.push(Number(event.data));
  });
  socket.addEventListener("close", (event) => {
    app.closedWith = event.code;
  });
  await eventually(() => {
    if (socket.readyState === WebSocket.CLOSED) throw new Error("the upgrade was refused");
    return socket.readyState === WebSocket.OPEN ? true : undefined;
  });
  return app;
}

async function told(app: App, count: number) {
  await eventually(() => (app.counts.at(-1) === count ? true : undefined));
}

async function closeAll(apps: App[]) {
  for (const app of apps) app.socket.close();
  await eventually(() => (apps.every((app) => app.closedWith !== undefined) ? true : undefined));
}

async function upgradeStatus(headers: Record<string, string>) {
  const response = await server.request("/online", {
    headers: {
      connection: "Upgrade",
      upgrade: "websocket",
      "sec-websocket-version": "13",
      "sec-websocket-key": "dGhlIHNhbXBsZSBub25jZQ==",
      ...headers,
    },
  });
  return response.status;
}

test(
  "the count is right after the object is evicted and wakes up",
  async () => {
    const first = await connect();
    const second = await connect();
    await told(first, 2);
    await Bun.sleep(EVICTED_AFTER_MS);
    const third = await connect();
    await told(third, 3);
    await told(first, 3);
    await told(second, 3);
    await closeAll([first, second, third]);
  },
  LONG_TEST_TIMEOUT_MS,
);

test("two connections count as two, and closing one tells the other", async () => {
  const first = await connect();
  await told(first, 1);
  const second = await connect();
  await told(second, 2);
  await told(first, 2);
  second.socket.close();
  await told(first, 1);
  await closeAll([first]);
});

test("someone who joins as another leaves is told the settled count", async () => {
  const first = await connect();
  const second = await connect();
  await eventually(() => (second.counts.length === 2 ? true : undefined));
  const third = await connect();
  first.socket.close();
  await told(second, 2);
  await told(third, 2);
  await closeAll([second, third]);
});

test("unsigned, wrongly signed and stale upgrades get 401, and plain requests get 426", async () => {
  const now = Math.floor(Date.now() / 1000);
  const stale = now - 601;
  const [wrongKey, staleSignature, otherBody] = await Promise.all([
    sign("ff".repeat(32), now, ""),
    sign(REPORT_KEY, stale, ""),
    sign(REPORT_KEY, now, "body"),
  ]);
  const statuses = await Promise.all([
    upgradeStatus({ "cf-connecting-ip": uniqueIp() }),
    upgradeStatus({ "x-huss-time": String(now), "x-huss-signature": wrongKey }),
    upgradeStatus({ "x-huss-time": String(stale), "x-huss-signature": staleSignature }),
    upgradeStatus({ "x-huss-time": String(now), "x-huss-signature": otherBody }),
  ]);
  expect(statuses).toEqual([401, 401, 401, 401]);
  const plain = await server.request("/online", { headers: await signedHeaders(uniqueIp()) });
  expect(plain.status).toBe(426);
});

test("one IP can add 20 connections, and other IPs still get through", async () => {
  const ip = uniqueIp();
  const home = await Promise.all(
    Array.from({ length: CONNECTIONS_PER_IP }, async () => connect(ip)),
  );
  expect(await upgradeStatus(await signedHeaders(ip))).toBe(429);
  const neighbour = await connect();
  await told(neighbour, CONNECTIONS_PER_IP + 1);
  await closeAll([...home, neighbour]);
});

test(
  "a connection that stops pinging drops out without a close message",
  async () => {
    const alive = await connect();
    const pinging = setInterval(() => alive.socket.send("ping"), PING_EVERY_MS);
    const silent = await connect();
    await told(alive, 2);
    await told(alive, 1);
    expect(await eventually(() => silent.closedWith)).toBe(4000);
    clearInterval(pinging);
    await closeAll([alive]);
  },
  LONG_TEST_TIMEOUT_MS,
);

test("an app that sends anything but a ping is dropped", async () => {
  const app = await connect();
  app.socket.send("hello");
  await eventually(() => app.closedWith);
  expect(app.closedWith).toBe(1003);
});

test("IPv6 addresses in one /64 share the cap, however they are written", async () => {
  const network = Array.from({ length: CONNECTIONS_PER_IP }, async (_, index) =>
    connect(`2001:db8:0:${index % 2 === 0 ? "7" : "07"}::${(index + 1).toString(16)}`),
  );
  const home = await Promise.all(network);
  const sameNetwork = await signedHeaders("2001:0db8:0000:0007:ffff:ffff:ffff:ffff");
  expect(await upgradeStatus(sameNetwork)).toBe(429);
  const nextNetwork = await connect("2001:db8:0:8::1");
  await told(nextNetwork, CONNECTIONS_PER_IP + 1);
  await closeAll([...home, nextNetwork]);
});

test("no log contains an IP address", () => {
  for (const ip of ipsUsed) expect(server.logs).not.toContain(ip);
});
