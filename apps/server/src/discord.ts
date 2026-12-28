import { coerce, number, object } from "zod";
import { config } from "./huss.config";
import type { Sighting } from "./sightings";
import { SECOND } from "./time";

export type Delivery =
  { result: "posted" | "refused" } | { result: "failed" | "rate-limited"; retryAfter: number };

const RateLimitBody = object({ retry_after: number().positive() });
const RetryAfterHeader = coerce.number().positive();

function messageFor(sighting: Sighting) {
  const role = config.discordRoles[sighting.rarity];
  const reportedAtSeconds = Math.floor(sighting.reportedAt / SECOND);
  return {
    content: `<@&${role}> **${sighting.rarity} ${sighting.animal}** is spawning in **${sighting.zone}**, reported <t:${reportedAtSeconds}:R>`,
    allowed_mentions: { parse: [], roles: [role] },
  };
}

async function rateLimitWait(response: Response) {
  const body = RateLimitBody.safeParse(await response.json().catch(() => undefined));
  if (body.success) return body.data.retry_after * SECOND;
  const header = RetryAfterHeader.safeParse(response.headers.get("retry-after"));
  return header.success ? header.data * SECOND : config.delivery.retryAfter;
}

async function deliveryFrom(response: Response): Promise<Delivery> {
  if (response.ok) return { result: "posted" };
  console.error(`Discord answered ${response.status}`);
  if (response.status === 429) {
    return { result: "rate-limited", retryAfter: await rateLimitWait(response) };
  }
  if (response.status >= 500) return { result: "failed", retryAfter: config.delivery.retryAfter };
  return { result: "refused" };
}

export class Discord {
  private readonly webhookUrl: URL;

  public constructor(webhookUrl: string) {
    this.webhookUrl = new URL(webhookUrl);
    this.webhookUrl.searchParams.set("wait", "true");
  }

  public async announce(sighting: Sighting): Promise<Delivery> {
    const body = JSON.stringify(messageFor(sighting));
    const headers = { "content-type": "application/json" };
    return this.deliver({ body, headers }, config.delivery.timeout);
  }

  public async upload(form: FormData): Promise<Delivery> {
    return this.deliver({ body: form }, config.uploads.timeout);
  }

  private async deliver(message: RequestInit, timeout: number): Promise<Delivery> {
    try {
      const signal = AbortSignal.timeout(timeout);
      return await deliveryFrom(
        await fetch(this.webhookUrl, { ...message, method: "POST", signal }),
      );
    } catch (error) {
      console.error(`Discord request failed: ${error instanceof Error ? error.name : "unknown"}`);
      return { result: "failed", retryAfter: config.delivery.retryAfter };
    }
  }
}
