import { env } from "cloudflare:workers";
import { config as released } from "../src/huss.config";
import { SECOND } from "../src/time";

export const config = {
  ...released,
  sameSpawn: { ...released.sameSpawn, window: 6 * SECOND },
  delivery: { ...released.delivery, retryAfter: 0.3 * SECOND, giveUpAfter: 5 * SECOND },
  online: {
    ...released.online,
    silentFor: 2 * SECOND,
    sweepEvery: Number(Reflect.get(env, "SWEEP_EVERY_MS")),
  },
  updates: {
    latestRelease: released.updates.latestRelease.replace(
      "https://github.com",
      String(Reflect.get(env, "FAKE_GITHUB")),
    ),
    cacheFor: 2 * SECOND,
  },
  uploads: { ...released.uploads, maxBytes: 1024 },
};
