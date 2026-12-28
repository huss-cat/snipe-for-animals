import { bindings, defineConfig, exports } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };

export default defineConfig({
  worker: {
    name: "huss-server",
    entrypoint,
    compatibilityDate: "2026-12-01",
    workersDev: false,
    previewUrls: false,
    domains: ["api.huss.cat"],
    env: {
      DISCORD_WEBHOOK_URL: bindings.secret(),
      DISCORD_ERRORS_WEBHOOK_URL: bindings.secret(),
      DISCORD_LOGS_WEBHOOK_URL: bindings.secret(),
      REPORT_KEY: bindings.secret(),
    },
    exports: {
      Spawns: exports.durableObject({ storage: "sqlite" }),
      UploadLimits: exports.durableObject({ storage: "sqlite" }),
      Online: exports.durableObject({ storage: "sqlite" }),
    },
  },
});
