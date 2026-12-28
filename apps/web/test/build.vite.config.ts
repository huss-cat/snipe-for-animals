import { join } from "node:path";
import { cloudflare } from "@cloudflare/vite-plugin";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { bindings } from "cf/config";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    react(),
    tailwindcss(),
    cloudflare({
      config: ({ worker, ...rest }) => ({
        ...rest,
        worker: { ...worker, env: { ...worker.env, FAKE_GITHUB: bindings.secret() } },
      }),
    }),
  ],
  resolve: {
    alias: [
      { find: /^\.\/huss\.config$/u, replacement: join(import.meta.dirname, "huss.config.ts") },
    ],
  },
});
