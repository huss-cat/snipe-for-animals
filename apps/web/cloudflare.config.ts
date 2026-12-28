import { bindings, defineConfig, exports } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };

export default defineConfig({
  worker: {
    name: "huss",
    entrypoint,
    compatibilityDate: "2026-12-01",
    workersDev: false,
    previewUrls: false,
    domains: ["huss.cat", "api.huss.cat"],
    assets: { runWorkerFirst: ["/"] },
    env: {
      ASSETS: bindings.assets(),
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
