import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";

export default defineConfig({
  server: { port: 5174 },
  preview: { port: 4174 },
  plugins: [cloudflare()],
});
