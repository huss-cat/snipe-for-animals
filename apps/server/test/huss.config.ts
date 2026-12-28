import { env } from "cloudflare:workers";
import { config as released } from "../src/huss.config";
import { SECOND } from "../src/time";

export const config = {
  ...released,
  online: { ...released.online, silentFor: 2 * SECOND, sweepEvery: 30 * SECOND },
  updates: {
    latestRelease: released.updates.latestRelease.replace(
      "https://github.com",
      String(Reflect.get(env, "FAKE_GITHUB")),
    ),
    cacheFor: 2 * SECOND,
  },
  uploads: { ...released.uploads, maxBytes: 1024 },
};
