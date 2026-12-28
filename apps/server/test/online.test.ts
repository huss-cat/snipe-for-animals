import { afterAll, expect, test } from "bun:test";
import { eventually } from "./eventually";
import { FakeDiscord } from "./fake-discord";
import { LocalServer, REPORT_KEY, sign, uniqueIp } from "./local-server";
import { closeAll, connect, signedHeaders, told } from "./online-app";

const CONNECTIONS_PER_IP = 20;

const discord = new FakeDiscord();
const server = await LocalServer.start(discord.webhookUrl);
const ipsUsed: string[] = [];

afterAll(async () => {
  await server.stop();
  await discord.stop();
});

async function connectAs(ip: string) {
  ipsUsed.push(ip);
  return connect(server, ip);
}

async function signedAs(ip: string) {
  ipsUsed.push(ip);
  return signedHeaders(ip);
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

test("two connections count as two, and closing one tells the other", async () => {
  const first = await connectAs(uniqueIp());
  await told(first, 1);
  const second = await connectAs(uniqueIp());
  await told(second, 2);
  await told(first, 2);
  second.socket.close();
  await told(first, 1);
  await closeAll([first]);
});

test("someone who joins as another leaves is told the settled count", async () => {
  const first = await connectAs(uniqueIp());
  const second = await connectAs(uniqueIp());
  await eventually(() => (second.counts.length === 2 ? true : undefined));
  const third = await connectAs(uniqueIp());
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
  const plain = await server.request("/online", { headers: await signedAs(uniqueIp()) });
  expect(plain.status).toBe(426);
});

test("one IP can add 20 connections, and other IPs still get through", async () => {
  const ip = uniqueIp();
  const home = await Promise.all(
    Array.from({ length: CONNECTIONS_PER_IP }, async () => connectAs(ip)),
  );
  expect(await upgradeStatus(await signedAs(ip))).toBe(429);
  const neighbour = await connectAs(uniqueIp());
  await told(neighbour, CONNECTIONS_PER_IP + 1);
  await closeAll([...home, neighbour]);
});

test("an app that sends anything but a ping is dropped", async () => {
  const app = await connectAs(uniqueIp());
  app.socket.send("hello");
  await eventually(() => app.closedWith);
  expect(app.closedWith).toBe(1003);
});

test("IPv6 addresses in one /64 share the cap, however they are written", async () => {
  const network = Array.from({ length: CONNECTIONS_PER_IP }, async (_, index) =>
    connectAs(`2001:db8:0:${index % 2 === 0 ? "7" : "07"}::${(index + 1).toString(16)}`),
  );
  const home = await Promise.all(network);
  const sameNetwork = await signedAs("2001:0db8:0000:0007:ffff:ffff:ffff:ffff");
  expect(await upgradeStatus(sameNetwork)).toBe(429);
  const nextNetwork = await connectAs("2001:db8:0:8::1");
  await told(nextNetwork, CONNECTIONS_PER_IP + 1);
  await closeAll([...home, nextNetwork]);
});

test("no log contains an IP address", () => {
  for (const ip of ipsUsed) expect(server.logs).not.toContain(ip);
});
