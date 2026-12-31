import { expect, test } from "bun:test";
import { animalFarm, autoCatch } from "./fixture-features";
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
  ending: null,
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
  const failed = {
    ...mysteryFarm,
    ending: { end: "failed" as const, text: "Never saw the catch screen after shooting" },
  };
  const shown = snapshot([{ ...autoTrain, state: "running" }, failed]);
  expect(rowLine(failed, shown)).toEqual({
    text: "Stopped. Never saw the catch screen after shooting.",
    end: "failed",
  });
  expect(statsFeature(shown, "auto-train")?.id).toBe("mystery-farm");
});

test("a failed feature tells the player what to do about it", () => {
  const failed = {
    ...mysteryFarm,
    ending: {
      end: "failed" as const,
      text: "Lucky Snipe stayed on after Q. Press Q in the scope to turn it off",
    },
  };
  expect(rowLine(failed, snapshot([failed]))?.text).toContain("Press Q in the scope");
});

test("a feature with nothing left to do shows its message without an error", () => {
  const done = { ...mysteryFarm, ending: { end: "done" as const, text: "Your index is finished" } };
  expect(rowLine(done, snapshot([done]))).toEqual({ text: "Your index is finished.", end: "done" });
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

test("only the feature with the open list asks to pick what to catch", () => {
  const farm = { ...animalFarm, state: "paused" as const };
  const aimed = { ...autoCatch, state: "paused" as const };
  const shown = snapshot([aimed, farm], { roblox: "unfocused" });
  const open = { ...shown, settings: { ...shown.settings, open: "targets" as const } };
  expect(rowLine(farm, open)?.text).toBe("Click into Roblox to resume");
  expect(rowLine(aimed, open)?.text).toBe("Pick what to catch to resume");
});

test("outside Snipe For Animals the card says to open it", () => {
  const paused = { ...mysteryFarm, state: "paused" as const };
  const shown = snapshot([autoTrain, paused], { roblox: "elsewhere" });
  expect(rowState(paused, shown)).toBe("on");
  expect(bottomLine(shown)?.text).toBe("Open Snipe For Animals to start");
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

test("Mine farm says what starts when it is finished, and asks for it while the list is open", () => {
  const target = {
    id: "mine-farm",
    name: "",
    goal: "Start in the mine",
    choiceName: "When finished",
    choices: ["Nothing", "Animal farm"],
    choice: 0,
  };
  const alone = { ...autoTrain, id: "mine-farm", targets: [target] };
  expect(rowLine(alone, snapshot([alone]))?.text).toBe("Start in the mine");
  const followed = { ...alone, targets: [{ ...target, choice: 1 }] };
  const shown = snapshot([followed]);
  expect(rowLine(followed, shown)?.text).toBe("Start in the mine. Then Animal farm");
  const open = { ...shown, settings: { ...shown.settings, open: "next" as const } };
  expect(rowLine(followed, open)?.text).toBe("Pick what starts when the mine closes");
});

test("stats stay on the last feature after it stops and hide until a feature has run", () => {
  const stopped = snapshot([autoTrain, mysteryFarm]);
  expect(statsFeature(stopped, "mystery-farm")?.stats?.count).toBe(2);
  expect(statsFeature(stopped, undefined)).toBeUndefined();
});

const rate = (count: number, runSeconds: number) =>
  statCards({ label: "Animals", count, tries: null, runSeconds })[1]?.note;

test("stat cards show the count, the tries with correct singulars and the run time to the second", () => {
  const [mysteries, runTime] = statCards({
    label: "Mysteries",
    count: 18_342,
    tries: { count: 1, unit: { one: "snipe", other: "snipes" } },
    runSeconds: 445_500,
  });
  expect(mysteries).toMatchObject({ label: "Mysteries", value: "18,342", note: "1 snipe" });
  expect(runTime).toMatchObject({ value: "123h\u00A045m\u00A000s", note: "148 per hour" });
  expect(rate(1, 11)).toBeNull();
  expect(rate(2, 4320)).toBe("1.7 per hour");
  expect([0, 59, 2280, 4325].map((seconds) => formatRunTime(seconds))).toEqual([
    "0h\u00A000m\u00A000s",
    "0h\u00A000m\u00A059s",
    "0h\u00A038m\u00A000s",
    "1h\u00A012m\u00A005s",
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
