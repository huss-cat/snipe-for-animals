import { eventually } from "./eventually";
import { type LocalServer, REPORT_KEY, sign, uniqueIp } from "./local-server";

export interface App {
  socket: WebSocket;
  counts: number[];
  closedWith?: number;
}

export async function signedHeaders(ip: string) {
  const time = Math.floor(Date.now() / 1000);
  return {
    "cf-connecting-ip": ip,
    "x-huss-time": String(time),
    "x-huss-signature": await sign(REPORT_KEY, time, ""),
  };
}

export async function connect(server: LocalServer, ip = uniqueIp()): Promise<App> {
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

export async function told(app: App, count: number) {
  await eventually(() => (app.counts.at(-1) === count ? true : undefined));
}

export async function closeAll(apps: App[]) {
  for (const app of apps) app.socket.close();
  await eventually(() => (apps.every((app) => app.closedWith !== undefined) ? true : undefined));
}
