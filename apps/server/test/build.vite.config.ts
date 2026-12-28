import { join } from "node:path";
import { cloudflare } from "@cloudflare/vite-plugin";
import { bindings } from "cf/config";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    cloudflare({
      config: ({ worker, ...rest }) => ({
        ...rest,
        worker: {
          ...worker,
          env: { ...worker.env, FAKE_GITHUB: bindings.secret(), SWEEP_EVERY_MS: bindings.secret() },
        },
      }),
    }),
  ],
  resolve: {
    alias: [
      { find: /^\.\/huss\.config$/u, replacement: join(import.meta.dirname, "huss.config.ts") },
    ],
  },
});
