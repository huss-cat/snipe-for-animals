import { join } from "node:path";
import { createTestServer, type TestServer } from "@cloudflare/test-server";
import { bindings } from "cf/config";
import { eventually } from "./eventually";

export const REPORT_KEY = "7e57".repeat(16);

let ipsHandedOut = 0;

export function uniqueIp() {
  ipsHandedOut += 1;
  return `10.0.${Math.floor(ipsHandedOut / 256) % 256}.${ipsHandedOut % 256}`;
}

let namesHandedOut = 0;

export function uniqueName(label: string) {
  namesHandedOut += 1;
  return `${label} ${Bun.hash(`${label}${namesHandedOut}`).toString(36)}`;
}

export async function sign(key: string, time: number, body: string) {
  const hmacKey = await crypto.subtle.importKey(
    "raw",
    Uint8Array.fromHex(key),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const signed = new TextEncoder().encode(`${time}.${body}`);
  return new Uint8Array(await crypto.subtle.sign("HMAC", hmacKey, signed)).toHex();
}

interface ReportOptions {
  ip?: string;
  key?: string;
  time?: number;
  signedBody?: string;
  headers?: Record<string, string>;
}

type DurableObjectName = "Online" | "Spawns" | "UploadLimits";

export class LocalServer {
  public readonly responseBodies: string[] = [];
  private readonly server: TestServer;

  private constructor(server: TestServer) {
    this.server = server;
  }

  public get logs() {
    return this.server
      .getLogs()
      .map(({ message }) => message)
      .join("\n");
  }

  public static async start(webhookUrl: string, { githubUrl = "", sweepEveryMs = 30_000 } = {}) {
    const secrets = {
      DISCORD_WEBHOOK_URL: webhookUrl,
      DISCORD_ERRORS_WEBHOOK_URL: `${webhookUrl}/errors`,
      DISCORD_LOGS_WEBHOOK_URL: `${webhookUrl}/logs`,
      FAKE_GITHUB: githubUrl,
      REPORT_KEY,
      SWEEP_EVERY_MS: String(sweepEveryMs),
    };
    const envOverrides = Object.fromEntries(
      Object.entries(secrets).map(([name, value]) => [name, bindings.text(value)]),
    );
    const server = createTestServer({
      workers: [{ projectDir: join(import.meta.dir, ".."), envOverrides }],
      containers: false,
      remoteBindings: false,
    });
    await server.listen();
    return new LocalServer(server);
  }

  public async waitForLog(text: string) {
    await eventually(() => (this.logs.includes(text) ? true : undefined));
  }

  public async request(path: string, init?: RequestInit) {
    const response = await fetch(new URL(path, await this.url()), init);
    this.responseBodies.push(await response.text());
    return response;
  }

  public async report(payload: unknown, options: ReportOptions = {}) {
    const body = typeof payload === "string" ? payload : JSON.stringify(payload);
    const time = options.time ?? Math.floor(Date.now() / 1000);
    const signature = await sign(options.key ?? REPORT_KEY, time, options.signedBody ?? body);
    const response = await this.request("/spawns", {
      method: "POST",
      body,
      headers: {
        "content-type": "application/json",
        "cf-connecting-ip": options.ip ?? uniqueIp(),
        "x-huss-time": String(time),
        "x-huss-signature": signature,
        ...options.headers,
      },
    });
    return response.status;
  }

  public async storage(object: DurableObjectName, name: string) {
    return this.server.getWorker().getDurableObjectStorage(object, { name });
  }

  public async evict(object: DurableObjectName, name: string) {
    await this.server.getWorker().evictDurableObject(object, { name, webSockets: "hibernate" });
  }

  public async stop() {
    await this.server.close();
  }

  public async url() {
    const { url } = await this.server.listen();
    return url;
  }
}
