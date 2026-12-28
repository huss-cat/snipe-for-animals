import { expect, test } from "bun:test";
import {
  bottomLine,
  type FeatureSnapshot,
  formatRunTime,
  rowLine,
  rowState,
  type Snapshot,
  statCards,
  statsFeature,
} from "./model";

const autoTrain: FeatureSnapshot = {
  id: "auto-train",
  name: "Auto x2",
  hotkey: "F6",
  state: "off",
  stats: null,
  status: "",
  error: null,
  target: 0,
  targets: [],
  hotkeyTaken: false,
};

const mysteryFarm: FeatureSnapshot = {
  ...autoTrain,
  id: "mystery-farm",
  name: "Mystery farm",
  hotkey: "F7",
  stats: {
    label: "Mysteries",
    count: 2,
    tries: { count: 41, unit: { one: "snipe", other: "snipes" } },
    runSeconds: 4320,
  },
};

const snapshot = (features: readonly FeatureSnapshot[], change: Partial<Snapshot> = {}) => ({
  roblox: "focused" as const,
  features,
  settings: {
    open: null,
    binding: null,
    size: "medium" as const,
    equip: { every: 0, choice: 0, choices: 11 },
    rejoin: { every: 0, choice: 0, choices: 6 },
    rareSpawns: { hunt: false, luckyFor: [], leftOn: false },
    luckyRarities: ["ASCENDED", "INFINITE"],
  },
  watch: "watching" as const,
  online: null,
  update: { state: "none" as const },
  areHotkeysReset: false,
  ...change,
});

test("a failed feature says it stopped on its own row while another feature runs", () => {
  const failed = { ...mysteryFarm, error: "Never saw the catch screen after shooting" };
  const shown = snapshot([{ ...autoTrain, state: "running" }, failed]);
  expect(rowLine(failed, shown)).toEqual({
    text: "Stopped. Never saw the catch screen after shooting.",
    failed: true,
  });
  expect(statsFeature(shown, "auto-train")?.id).toBe("mystery-farm");
});

test("an error from deep inside Huss is shortened to plain words", () => {
  const failed = {
    ...mysteryFarm,
    error: "Couldn't read the screen: no OCR language from the user profile is installed",
  };
  expect(rowLine(failed, snapshot([failed]))?.text).toBe(
    "Stopped. Install an English language pack in Windows Settings.",
  );
});

test("a failed feature tells the player what to do about it", () => {
  const failed = {
    ...mysteryFarm,
    error:
      "Couldn't read the screen: Lucky Snipe stayed on after Q. Press Q in the scope to turn it off",
  };
  expect(rowLine(failed, snapshot([failed]))?.text).toContain("Press Q in the scope");
});

test("a running feature shows the bot's own status and the others wait", () => {
  const running = { ...mysteryFarm, state: "running" as const, status: "Sniping in Snow" };
  const waiting = { ...autoTrain, state: "paused" as const };
  const shown = snapshot([waiting, running]);
  expect(rowLine(running, shown)?.text).toBe("Sniping in Snow");
  expect(rowState(waiting, shown)).toBe("waiting");
  expect(rowLine(waiting, shown)?.text).toBe("Waiting");
});

test("a feature waiting for Roblox focus says how to resume", () => {
  const paused = { ...mysteryFarm, state: "paused" as const };
  const shown = snapshot([autoTrain, paused], { roblox: "unfocused" });
  expect(rowState(paused, shown)).toBe("on");
  expect(rowLine(paused, shown)?.text).toBe("Click into Roblox to resume");
});

test("an off feature says what it will catch, also for Mysteries not in the index", () => {
  const target = {
    id: "mystery-farm",
    name: "Mystery",
    goal: "Mystery animals",
    choiceName: "Zone",
    choices: ["Farm", "Snow", "Not in index"],
    choice: 1,
  };
  const off = { ...mysteryFarm, targets: [target] };
  expect(rowLine(off, snapshot([off]))?.text).toBe("Mystery animals in Snow");
  const filling = { ...off, targets: [{ ...target, choice: 2 }] };
  expect(rowLine(filling, snapshot([filling]))?.text).toBe("Mystery animals not in your index");
});

test("stats stay on the last feature after it stops and hide until a feature has run", () => {
  const stopped = snapshot([autoTrain, mysteryFarm]);
  expect(statsFeature(stopped, "mystery-farm")?.stats?.count).toBe(2);
  expect(statsFeature(stopped, undefined)).toBeUndefined();
});

test("stat cards count since Huss opened with correct singulars", () => {
  const [mysteries, runTime] = statCards({
    label: "Mysteries",
    count: 18_342,
    tries: { count: 1, unit: { one: "snipe", other: "snipes" } },
    runSeconds: 445_500,
  });
  expect(mysteries).toEqual({ label: "Mysteries", value: "18,342", note: "1 snipe" });
  expect(runTime).toEqual({ label: "Run time", value: "123h\u00A045m", note: null });
  expect([0, 59, 2280, 4320].map((seconds) => formatRunTime(seconds))).toEqual([
    "0m",
    "0m",
    "38m",
    "1h\u00A012m",
  ]);
});

test("the bottom line never claims to watch in a build that can't report spawns", () => {
  expect(bottomLine(snapshot([autoTrain]))?.text).toBe("Watching for rare spawns");
  expect(bottomLine(snapshot([autoTrain], { watch: null }))).toBeUndefined();
  expect(bottomLine(snapshot([autoTrain], { watch: "cantWatch" }))?.text).toBe(
    "Can't watch for rare spawns",
  );
  expect(bottomLine(snapshot([autoTrain], { roblox: "missing", watch: null }))?.text).toBe(
    "Open Roblox to start",
  );
});
