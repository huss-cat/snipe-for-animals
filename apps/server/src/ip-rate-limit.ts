import { config } from "./huss.config";

const { limit, window } = config.reportsPerIp;

export class IpRateLimit {
  private windowStartedAt = 0;
  private readonly reportsByIp = new Map<string, number>();

  public allows(sender: string, now: number) {
    if (now - this.windowStartedAt >= window) {
      this.reportsByIp.clear();
      this.windowStartedAt = now;
    }
    const reports = (this.reportsByIp.get(sender) ?? 0) + 1;
    this.reportsByIp.set(sender, reports);
    return reports <= limit;
  }
}
