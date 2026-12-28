import { type ChildProcessByStdio, spawn } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Readable } from "node:stream";
import { eventually } from "./eventually";

export const REPORT_KEY = "7e57".repeat(16);

const REMOVE_TIMEOUT_MS = 10_000;
const REMOVE_AGAIN_MS = 50;
const READY = /Local:\s+(?<url>http:\/\/\S+)/u;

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

export interface ReportOptions {
  ip?: string;
  key?: string;
  time?: number;
  signedBody?: string;
  headers?: Record<string, string>;
}

const SERVER_ROOT = join(import.meta.dir, "..");

function vitePreview(directory: string, secrets: Record<string, string>) {
  const args = [
    "x",
    "vite",
    "preview",
    "--config=test/vite.config.ts",
    "--host=127.0.0.1",
    "--port=0",
    "--bypass-lock",
  ];
  return spawn("bun", args, {
    cwd: SERVER_ROOT,
    detached: process.platform !== "win32",
    env: { ...Bun.env, ...secrets, HUSS_TEST_DIRECTORY: directory, NO_COLOR: "1" },
    stdio: ["ignore", "pipe", "pipe"],
  });
}

// Windows holds the folder for a moment after the server is killed, and Bun ignores maxRetries.
async function removeOnceFree(directory: string, deadline = Date.now() + REMOVE_TIMEOUT_MS) {
  try {
    await rm(directory, { recursive: true, force: true });
  } catch (error) {
    if (Date.now() > deadline) throw error;
    await Bun.sleep(REMOVE_AGAIN_MS);
    await removeOnceFree(directory, deadline);
  }
}

export class LocalServer {
  public readonly responseBodies: string[] = [];
  private output = "";
  private exited = false;
  private readonly directory: string;
  private readonly vite: ChildProcessByStdio<null, Readable, Readable>;

  private constructor(directory: string, secrets: Record<string, string>) {
    this.directory = directory;
    this.vite = vitePreview(directory, secrets);
    const collect = (chunk: Buffer) => {
      this.output += chunk.toString();
    };
    this.vite.stdout.on("data", collect);
    this.vite.stderr.on("data", collect);
    this.vite.once("exit", () => {
      this.exited = true;
    });
  }

  public get logs() {
    return this.output;
  }

  public static async start(webhookUrl: string, { githubUrl = "", sweepEveryMs = 30_000 } = {}) {
    const directory = await mkdtemp(join(tmpdir(), "huss-server-"));
    const server = new LocalServer(directory, {
      DISCORD_WEBHOOK_URL: webhookUrl,
      DISCORD_ERRORS_WEBHOOK_URL: `${webhookUrl}/errors`,
      DISCORD_LOGS_WEBHOOK_URL: `${webhookUrl}/logs`,
      FAKE_GITHUB: githubUrl,
      REPORT_KEY,
      SWEEP_EVERY_MS: String(sweepEveryMs),
    });
    await server.url();
    return server;
  }

  public async waitForLog(text: string) {
    await eventually(() => (this.output.includes(text) ? true : undefined));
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

  public async stop() {
    const { pid } = this.vite;
    if (pid !== undefined && process.platform === "win32") {
      await Bun.spawn(["taskkill", "/pid", String(pid), "/t", "/f"]).exited;
    } else if (pid !== undefined) {
      process.kill(-pid, "SIGKILL");
    }
    await removeOnceFree(this.directory);
  }

  public async url() {
    return eventually(() => {
      if (this.exited) throw new Error(`vite preview exited:\n${this.output}`);
      return READY.exec(this.output)?.groups?.url;
    });
  }
}
