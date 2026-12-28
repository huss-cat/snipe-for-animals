import { defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "huss-web",
    entrypoint: "@tanstack/react-start/server-entry",
    compatibilityDate: "2026-12-01",
    compatibilityFlags: ["nodejs_compat"],
    workersDev: false,
    previewUrls: false,
    domains: ["huss.cat"],
  },
});
