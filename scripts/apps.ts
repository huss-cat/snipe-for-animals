import { rename } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { $, argv, env, Glob } from "bun";

export const ROOT = join(import.meta.dir, "..");
export const BUNDLE = join(ROOT, "target/release/bundle/nsis");

export const APPS = {
  overlay: { product: "Huss", program: "huss", installer: "huss-setup.exe" },
  notifier: {
    product: "Huss Notifier",
    program: "huss-notifier",
    installer: "huss-notifier-setup.exe",
  },
};

export type App = keyof typeof APPS;

// Only a release is signed. The published update would replace any other copy.
export const WITHOUT_UPDATES = {
  bundle: { createUpdaterArtifacts: false },
  plugins: { updater: { endpoints: [] } },
};

function isApp(name: string): name is App {
  return Object.hasOwn(APPS, name);
}

export function chosenApp() {
  const name = argv[2] ?? "";
  if (!isApp(name)) throw new Error(`Pick one of: ${Object.keys(APPS).join(", ")}`);
  return name;
}

// Without this, the programs contain the Windows username of whoever built them.
const CARGO_ENCODED_RUSTFLAGS = `--remap-path-prefix=${homedir()}=~`;

export async function tauriBuild(app: App, config: object, ...args: string[]) {
  await $`bun run tauri build --config ${JSON.stringify(config)} ${args}`
    .cwd(join(ROOT, "apps", app))
    .env({ ...env, CARGO_ENCODED_RUSTFLAGS });
}

export async function nameInstallers(app: App) {
  const { product, installer } = APPS[app];
  for await (const built of new Glob(`${product}_*-setup.exe*`).scan(BUNDLE)) {
    await rename(join(BUNDLE, built), join(BUNDLE, built.replace(/^.*-setup\.exe/u, installer)));
  }
}

export async function buildSigned(app: App, version: string, password: string) {
  await $`bun run tauri build --config ${JSON.stringify({ version })}`
    .cwd(join(ROOT, "apps", app))
    .env({ ...env, CARGO_ENCODED_RUSTFLAGS, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password })
    .quiet();
  await nameInstallers(app);
}
