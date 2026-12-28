import { DurableObject } from "cloudflare:workers";
import { Claims } from "./claims";
import { config } from "./huss.config";
import { Discord } from "./discord";
import { IpRateLimit } from "./ip-rate-limit";
import { KeyedHash } from "./keyed-hash";
import { network } from "./network";
import { secrets } from "./secrets";
import { type Sighting, Sightings } from "./sightings";
import { isSameSpawn, type Spawn } from "./spawn";

type ReportOutcome = "first" | "accepted" | "rate-limited";

export class Spawns extends DurableObject<Env> {
  private readonly rateLimit = new IpRateLimit();
  private readonly discord = new Discord(secrets.DISCORD_WEBHOOK_URL);
  private readonly sightings = new Sightings(this.ctx.storage.sql);
  private readonly senders = new KeyedHash(this.ctx.storage.kv);
  private readonly postsByNetwork = new Claims(this.ctx.storage.sql, config.posts.window);

  public async report(spawn: Spawn, ip: string): Promise<ReportOutcome> {
    const sender = await this.senders.of(network(ip));
    const now = Date.now();
    if (!this.rateLimit.allows(sender, now)) return "rate-limited";
    this.sightings.forgetBefore(now - config.posts.window);
    if (this.isRepeat(spawn, now)) return "accepted";
    if (this.sightings.since(now - config.posts.window).length >= config.posts.limit) {
      console.log(`Not posting: ${config.posts.limit} posts in the last hour`);
      return "accepted";
    }
    const newPost = { key: sender, limit: config.posts.perNetwork };
    if (!this.postsByNetwork.claim([newPost], now)) return "rate-limited";
    this.sightings.add(spawn, now);
    await this.scheduleAlarm();
    return "first";
  }

  public async alarm() {
    this.postsByNetwork.forgetExpired(Date.now());
    const sighting = this.sightings.nextDue(Date.now());
    if (sighting !== undefined) await this.deliver(sighting);
    await this.scheduleAlarm();
  }

  private isRepeat(spawn: Spawn, now: number) {
    return this.sightings
      .since(now - config.sameSpawn.window)
      .some((seen) => isSameSpawn(seen, spawn));
  }

  private async deliver(sighting: Sighting) {
    if (Date.now() - sighting.reportedAt >= config.delivery.giveUpAfter) {
      console.error("Dropped a message that was not delivered in time");
      this.sightings.finish(sighting.id);
      return;
    }
    const delivery = await this.discord.announce(sighting);
    if (delivery.result === "rate-limited") {
      this.sightings.postponeAll(Date.now() + delivery.retryAfter);
      return;
    }
    if (delivery.result === "failed") {
      this.sightings.retry(sighting.id, Date.now() + delivery.retryAfter);
      return;
    }
    this.sightings.finish(sighting.id);
  }

  private async scheduleAlarm() {
    const times = [this.sightings.nextAttemptAt(), this.postsByNetwork.expiresAt()];
    const due = times.filter((time) => time !== null);
    if (due.length === 0) {
      await this.ctx.storage.deleteAlarm();
      return;
    }
    await this.ctx.storage.setAlarm(Math.min(...due));
  }
}
