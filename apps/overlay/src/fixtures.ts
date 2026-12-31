import {
  animalFarm,
  autoCatch,
  autoTrain,
  chestFarm,
  mineFarm,
  targetsIn,
} from "./fixture-features";
import type { FeatureSnapshot, Snapshot } from "./model";

const sniping: FeatureSnapshot = {
  ...autoCatch,
  state: "running",
  status: "Sniping in Snow",
  stats: {
    label: "Mysteries",
    count: 2,
    tries: { count: 41, unit: { one: "snipe", other: "snipes" } },
    runSeconds: 4320,
  },
};

const training: FeatureSnapshot = {
  ...autoTrain,
  state: "running",
  status: "Watching for x2 popups",
  stats: { label: "x2 clicked", count: 12, tries: null, runSeconds: 2280 },
};

const equip = { every: 10, choice: 5, choices: 11 };
const rejoin = { every: 1, choice: 1, choices: 6 };
const rareSpawns = { hunt: true, luckyFor: ["INFINITE"], leftOn: false };
const luckyRarities = ["ASCENDED", "INFINITE"];

const base: Snapshot = {
  roblox: "focused",
  features: [autoTrain, autoCatch, animalFarm, chestFarm, mineFarm],
  settings: {
    open: null,
    binding: null,
    equip,
    rejoin,
    rareSpawns,
    luckyRarities,
    size: "medium",
  },
  watch: "watching",
  online: 128,
  update: { state: "none" },
  areHotkeysReset: false,
};

const farming: Snapshot = {
  ...base,
  features: [{ ...autoTrain, state: "paused" }, sniping, animalFarm],
};

export const fixtures = {
  farm: farming,
  train: { ...base, features: [training, autoCatch, animalFarm] },
  three: {
    ...base,
    features: [
      autoTrain,
      { ...autoCatch, state: "paused" },
      {
        ...animalFarm,
        state: "running",
        status: "Skipping the catch",
        stats: { label: "Animals", count: 1, tries: null, runSeconds: 59 },
      },
    ],
  },
  off: base,
  hunting: {
    ...base,
    features: [
      autoTrain,
      {
        ...autoCatch,
        target: 1,
        state: "running",
        status: "Scanning Subzero. Saw 1 Cosmic, 3 Ethereal",
        stats: { label: "Animals", count: 14, tries: null, runSeconds: 1500 },
      },
      animalFarm,
    ],
  },
  stopped: { ...base, features: [autoTrain, { ...sniping, state: "off", status: "" }, animalFarm] },
  error: {
    ...base,
    features: [
      autoTrain,
      {
        ...sniping,
        state: "off",
        status: "",
        ending: { end: "failed", text: "Never saw the catch screen" },
      },
      animalFarm,
    ],
  },
  done: {
    ...base,
    features: [
      autoTrain,
      {
        ...sniping,
        state: "off",
        status: "",
        ending: {
          end: "done",
          text: "Every Mystery up to Robot City is in your index. Still missing beyond your range: Kingdom, Subzero",
        },
      },
      animalFarm,
    ],
  },
  unfocused: {
    ...base,
    roblox: "unfocused",
    features: [{ ...autoTrain, state: "paused" }, { ...sniping, state: "paused" }, animalFarm],
  },
  reconnecting: {
    ...base,
    features: [autoTrain, { ...sniping, status: "Claiming your offline earnings" }, animalFarm],
  },
  closed: { ...base, roblox: "missing", watch: "robloxClosed" },
  elsewhere: {
    ...base,
    roblox: "elsewhere",
    features: [autoTrain, { ...sniping, state: "paused", status: "" }, animalFarm],
  },
  reopening: { ...base, roblox: "reopening", watch: "robloxClosed" },
  cantWatch: { ...base, watch: "cantWatch" },
  noReports: { ...base, watch: null, online: null },
  targets: {
    ...base,
    settings: { ...base.settings, open: "targets" },
    features: [{ ...autoTrain, state: "paused" }, autoCatch, animalFarm],
  },
  next: { ...base, settings: { ...base.settings, open: "next" } },
  downloading: { ...farming, update: { state: "downloading", percent: 42 } },
  downloadingUnsized: { ...base, update: { state: "downloading", percent: null } },
  readyRunning: { ...farming, update: { state: "ready", version: "0.2.0" } },
  ready: { ...base, update: { state: "ready", version: "0.2.0" } },
  failed: {
    ...base,
    update: {
      state: "failed",
      version: "0.2.0",
      reason: "Windows or your antivirus blocked the update",
    },
  },
  installing: { ...base, update: { state: "installing", version: "0.2.0" } },
  settings: { ...base, settings: { ...base.settings, open: "settings" } },
  reset: { ...base, areHotkeysReset: true },
  resetSettings: {
    ...base,
    areHotkeysReset: true,
    settings: { ...base.settings, open: "settings" },
  },
  rarity: { ...base, features: [autoTrain, { ...autoCatch, target: 1 }, animalFarm] },
  missing: { ...base, features: [autoTrain, { ...autoCatch, target: 2 }, animalFarm] },
  binding: {
    ...base,
    settings: { ...base.settings, open: "settings", binding: "auto-catch" },
  },
  longStatus: {
    ...base,
    online: 1,
    features: [
      { ...autoTrain, state: "paused", hotkey: "Ctrl+Shift+Page Down" },
      {
        ...sniping,
        targets: targetsIn(17),
        hotkey: "Ctrl+Alt+Num Lock",
        status: "Robot City, zooming to Alien Planet",
        stats: {
          label: "Mysteries",
          count: 0,
          tries: { count: 1, unit: { one: "snipe", other: "snipes" } },
          runSeconds: 0,
        },
      },
      animalFarm,
    ],
  },
  retrying: {
    ...base,
    features: [
      autoTrain,
      {
        ...sniping,
        targets: targetsIn(14),
        status: "Never saw the catch screen. Respawning",
      },
      animalFarm,
    ],
  },
  worst: {
    ...base,
    online: 18_342,
    update: { state: "ready", version: "10.12.3" },
    features: [
      {
        ...training,
        hotkey: "Ctrl+Alt+Shift+Num Lock",
        status: "Never saw the range. Respawning",
        stats: { label: "x2 clicked", count: 18_342, tries: null, runSeconds: 445_500 },
      },
      { ...autoCatch, state: "paused", hotkey: "Scroll Lock", targets: targetsIn(17) },
      {
        ...autoTrain,
        id: "egg-hatcher",
        name: "Auto hatch legendary eggs in the Alien Planet zone",
        hotkey: "Win+Ctrl+Page Down",
        ending: {
          end: "failed",
          text: "io: The process cannot access the file because it is being used by another process. (os error 32)",
        },
      },
      {
        ...animalFarm,
        ending: { end: "failed", text: "Install an English language pack in Windows Settings" },
      },
      { ...autoTrain, id: "spare", name: "Spare", hotkey: "Key 255", state: "paused" },
    ],
  },
  worstStatus: {
    ...base,
    update: {
      state: "failed",
      version: "10.12.3",
      reason: "Your disk is full. Free some space, then retry",
    },
    features: [
      { ...training, hotkey: "Ctrl+Alt+Shift+Num Lock", state: "paused" },
      {
        ...sniping,
        targets: targetsIn(19),
        hotkey: "Scroll Lock",
        status: "Your index shows as many animals as before, so nothing changed",
      },
      animalFarm,
    ],
  },
  worstError: {
    ...base,
    features: [
      autoTrain,
      {
        ...sniping,
        state: "off",
        targets: targetsIn(17),
        ending: {
          end: "failed",
          text: "The Welcome Back popup stayed open after clicking CLAIM, and the game never answered any of the clicks after it",
        },
        stats: {
          label: "Mysteries",
          count: 18_342,
          tries: { count: 1_204_388, unit: { one: "snipe", other: "snipes" } },
          runSeconds: 445_500,
        },
      },
      animalFarm,
    ],
  },
  worstGeneral: {
    ...base,
    settings: {
      ...base.settings,
      open: "settings",
      equip: { every: 100, choice: 10, choices: 11 },
      rejoin: { every: 0, choice: 0, choices: 6 },
      size: "large",
    },
  },
  worstSettings: {
    ...base,
    settings: { ...base.settings, open: "settings", binding: "egg-hatcher" },
    features: [
      autoTrain,
      { ...autoCatch, hotkey: "Scroll Lock", targets: targetsIn(17) },
      animalFarm,
      { ...autoTrain, id: "egg-hatcher", name: "Auto hatch legendary eggs", hotkey: "Num Lock" },
      { ...autoTrain, id: "spare", name: "Spare", hotkey: "Win+Ctrl+Page Down" },
      { ...autoTrain, id: "auto-fuse", name: "Auto fuse", hotkey: "F9", hotkeyTaken: true },
      {
        ...autoCatch,
        id: "event-farm",
        name: "Event farm",
        hotkey: "Ctrl+Shift+Print Screen",
        hotkeyTaken: true,
        targets: targetsIn(14),
      },
    ],
  },
} satisfies Record<string, Snapshot>;
