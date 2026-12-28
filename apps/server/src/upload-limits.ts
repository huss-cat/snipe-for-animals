import { DurableObject } from "cloudflare:workers";
import { Claims, type Limit } from "./claims";
import { config } from "./huss.config";
import { KeyedHash } from "./keyed-hash";
import { network } from "./network";
import type { UploadDetails, UploadKind } from "./uploads";

const { window, sameErrorPerNetwork, perNetwork, fromEveryone } = config.uploads;

export class UploadLimits extends DurableObject<Env> {
  private readonly claims = new Claims(this.ctx.storage.sql, window);
  private readonly senders = new KeyedHash(this.ctx.storage.kv);

  public async claim(kind: UploadKind, details: UploadDetails, ip: string) {
    const sender = network(ip);
    const limits: Limit[] = [
      { key: kind, limit: fromEveryone[kind] },
      { key: await this.senders.of(sender), limit: perNetwork },
    ];
    if (kind === "errors") {
      const sameError = JSON.stringify([sender, details.feature, details.message]);
      limits.push({ key: await this.senders.of(sameError), limit: sameErrorPerNetwork });
    }
    if (!this.claims.claim(limits, Date.now())) return undefined;
    await this.forgetLater();
    return limits.map(({ key }) => key);
  }

  public release(keys: string[]) {
    this.claims.release(keys);
  }

  public override async alarm() {
    this.claims.forgetExpired(Date.now());
    await this.forgetLater();
  }

  private async forgetLater() {
    const expiresAt = this.claims.expiresAt();
    if (expiresAt !== null) await this.ctx.storage.setAlarm(expiresAt);
  }
}
