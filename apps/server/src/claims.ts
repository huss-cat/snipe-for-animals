export interface Limit {
  key: string;
  limit: number;
}

export class Claims {
  private readonly sql: SqlStorage;
  private readonly window: number;

  public constructor(sql: SqlStorage, window: number) {
    this.sql = sql;
    this.window = window;
    sql.exec("CREATE TABLE IF NOT EXISTS posts (key TEXT NOT NULL, at INTEGER NOT NULL)");
  }

  public claim(limits: Limit[], now: number) {
    const isFull = limits.some(({ key, limit }) => this.count(key, now) >= limit);
    if (isFull) return false;
    for (const { key } of limits) {
      this.sql.exec("INSERT INTO posts (key, at) VALUES (?, ?)", key, now);
    }
    return true;
  }

  public release(keys: string[]) {
    for (const key of keys) {
      this.sql.exec(
        "DELETE FROM posts WHERE rowid = (SELECT MAX(rowid) FROM posts WHERE key = ?)",
        key,
      );
    }
  }

  public forgetExpired(now: number) {
    this.sql.exec("DELETE FROM posts WHERE at <= ?", now - this.window);
  }

  public expiresAt() {
    const { oldest } = this.sql
      .exec<{ oldest: number | null }>("SELECT MIN(at) AS oldest FROM posts")
      .one();
    return oldest === null ? null : oldest + this.window;
  }

  private count(key: string, now: number) {
    return this.sql
      .exec<{ posts: number }>(
        "SELECT COUNT(*) AS posts FROM posts WHERE key = ? AND at > ?",
        key,
        now - this.window,
      )
      .one().posts;
  }
}
