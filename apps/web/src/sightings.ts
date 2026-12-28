import type { Spawn } from "./spawn";

export type Sighting = Spawn & { id: number; reportedAt: number };

export class Sightings {
  private readonly sql: SqlStorage;

  public constructor(sql: SqlStorage) {
    this.sql = sql;
    sql.exec(`CREATE TABLE IF NOT EXISTS sightings (
      id INTEGER PRIMARY KEY,
      rarity TEXT NOT NULL,
      animal TEXT NOT NULL,
      zone TEXT NOT NULL,
      reported_at INTEGER NOT NULL,
      next_attempt_at INTEGER
    )`);
  }

  public add(spawn: Spawn, now: number) {
    this.sql.exec(
      "INSERT INTO sightings (rarity, animal, zone, reported_at, next_attempt_at) VALUES (?, ?, ?, ?, ?)",
      spawn.rarity,
      spawn.animal,
      spawn.zone,
      now,
      now,
    );
  }

  public forgetBefore(time: number) {
    this.sql.exec("DELETE FROM sightings WHERE reported_at <= ?", time);
  }

  public since(time: number) {
    return this.sql
      .exec<Spawn>("SELECT rarity, animal, zone FROM sightings WHERE reported_at > ?", time)
      .toArray();
  }

  public nextDue(now: number) {
    const [sighting] = this.sql
      .exec<Sighting>(
        `SELECT id, rarity, animal, zone, reported_at AS reportedAt FROM sightings
        WHERE next_attempt_at <= ? ORDER BY id LIMIT 1`,
        now,
      )
      .toArray();
    return sighting;
  }

  public nextAttemptAt() {
    return this.sql
      .exec<{ next: number | null }>("SELECT MIN(next_attempt_at) AS next FROM sightings")
      .one().next;
  }

  public finish(id: number) {
    this.sql.exec("UPDATE sightings SET next_attempt_at = NULL WHERE id = ?", id);
  }

  public retry(id: number, at: number) {
    this.sql.exec("UPDATE sightings SET next_attempt_at = ? WHERE id = ?", at, id);
  }

  public postponeAll(until: number) {
    this.sql.exec(
      "UPDATE sightings SET next_attempt_at = MAX(next_attempt_at, ?) WHERE next_attempt_at IS NOT NULL",
      until,
    );
  }
}
