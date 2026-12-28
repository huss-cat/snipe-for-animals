import { join } from "node:path";
import { exit } from "node:process";
import { $, argv } from "bun";
import { APPS, chosenApp, nameInstallers, ROOT, tauriBuild, WITHOUT_UPDATES } from "./apps";

const app = chosenApp();
const action = argv.at(3);
if (action === "build") {
  await tauriBuild(app, WITHOUT_UPDATES);
  await nameInstallers(app);
  exit();
}
const { program } = APPS[app];

const closeRunningCopyGently = `
$running = Get-Process ${program}, ${program}-app -ErrorAction SilentlyContinue
if ($running) {
  "Closing the copy that is already running"
  $running | ForEach-Object { taskkill /pid $_.Id 2>&1 | Out-Null }
  $running | Wait-Process -Timeout 5 -ErrorAction SilentlyContinue
  $running | Where-Object { -not $_.HasExited } | Stop-Process -Force
}
exit 0`;

await $`powershell -NoProfile -Command ${closeRunningCopyGently}`;
const starting = action === "start";
if (starting) await tauriBuild(app, WITHOUT_UPDATES, "--no-bundle");
const run = starting
  ? $`${join(ROOT, `target/release/${program}.exe`)}`
  : $`bun run tauri dev`.cwd(join(ROOT, "apps", app));
const { exitCode } = await run.nothrow();
exit(exitCode);
