// eslint-disable-next-line import/no-relative-parent-imports -- Only the root package.json names the repository.
import { repository } from "../../../package.json";
import { HOUR, MINUTE, SECOND } from "./time";

const github = /^github:(?<name>[^/]+\/[^/]+)$/u.exec(repository)?.groups?.name;
if (github === undefined) throw new Error('package.json needs "repository": "github:owner/name"');

export const config = {
  discordRoles: {
    Ascended: "1585067128103506201",
    Infinite: "1585067149616218122",
  },
  report: {
    maxBytes: 1024,
    maxNameLength: 40,
    maxClockSkew: 10 * MINUTE,
  },
  reportsPerIp: { limit: 10, window: MINUTE },
  posts: { limit: 20, perNetwork: 5, window: HOUR },
  sameSpawn: { window: 30 * SECOND, lettersPerMisread: 6 },
  delivery: {
    timeout: 5 * SECOND,
    retryAfter: SECOND,
    giveUpAfter: 15 * SECOND,
  },
  uploads: {
    maxBytes: 10 * 1024 * 1024,
    maxMessageLength: 1000,
    maxShortTextLength: 100,
    window: HOUR,
    sameErrorPerNetwork: 1,
    perNetwork: 10,
    fromEveryone: { errors: 60, spawns: 20 },
    timeout: 30 * SECOND,
  },
  online: {
    tellAfter: SECOND,
    silentFor: 11 * MINUTE,
    sweepEvery: 5 * MINUTE,
    connectionsPerIp: 20,
  },
  updates: {
    latestRelease: `https://github.com/${github}/releases/latest/download`,
    cacheFor: 5 * MINUTE,
  },
};
