import { join } from "node:path";
import { env } from "node:process";
import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";

const directory = env.HUSS_TEST_DIRECTORY ?? "";

export default defineConfig({
  envDir: directory,
  plugins: [cloudflare({ persistState: { path: join(directory, "state") }, inspectorPort: false })],
});
