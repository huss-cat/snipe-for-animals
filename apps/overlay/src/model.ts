export interface Unit {
  readonly one: string;
  readonly other: string;
}

export interface Stats {
  readonly label: string;
  readonly count: number;
  readonly tries: { readonly count: number; readonly unit: Unit } | null;
  readonly runSeconds: number;
}

export interface TargetSnapshot {
  readonly id: string;
  readonly name: string;
  readonly goal: string;
  readonly choiceName: string;
  readonly choices: readonly string[];
  readonly choice: number;
}

export interface Ending {
  readonly end: "done" | "failed";
  readonly text: string;
}

export interface FeatureSnapshot {
  readonly id: string;
  readonly name: string;
  readonly hotkey: string;
  readonly state: "off" | "on" | "running" | "paused";
  readonly stats: Stats | null;
  readonly status: string;
  readonly ending: Ending | null;
  readonly target: number;
  readonly targets: readonly TargetSnapshot[];
  readonly hotkeyTaken: boolean;
}

export type Menu = "targets" | "next" | "settings";
export type Size = "small" | "medium" | "large";
export type Watch = "watching" | "robloxClosed" | "cantWatch";

export interface EverySnapshot {
  readonly every: number;
  readonly choice: number;
  readonly choices: number;
}

export interface RareSpawns {
  readonly hunt: boolean;
  readonly luckyFor: readonly string[];
  readonly leftOn: boolean;
}

export interface SettingsSnapshot {
  readonly open: Menu | null;
  readonly binding: string | null;
  readonly size: Size;
  readonly equip: EverySnapshot;
  readonly rejoin: EverySnapshot;
  readonly rareSpawns: RareSpawns;
  readonly luckyRarities: readonly string[];
}

export type UpdateState =
  | { readonly state: "none" }
  | { readonly state: "downloading"; readonly percent: number | null }
  | {
      readonly state: "ready" | "installing";
      readonly version: string;
    }
  | { readonly state: "failed"; readonly version: string; readonly reason: string };

export interface Snapshot {
  readonly roblox: "missing" | "reopening" | "elsewhere" | "unfocused" | "focused";
  readonly features: readonly FeatureSnapshot[];
  readonly settings: SettingsSnapshot;
  readonly watch: Watch | null;
  readonly online: number | null;
  readonly update: UpdateState;
  readonly areHotkeysReset: boolean;
}

export type RowState = "running" | "waiting" | "on" | "off";

export interface Line {
  readonly text: string;
  readonly end?: Ending["end"];
}

export interface BottomLine {
  readonly dot: "on" | "off" | "warn";
  readonly text: string;
}

export interface StatCard {
  readonly label: string;
  readonly value: string;
  readonly amount: number;
  readonly showsGain: boolean;
  readonly note: string | null;
}

const numbers = new Intl.NumberFormat("en");
const shortNumbers = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const plural = new Intl.PluralRules("en");

export const formatCount = (count: number) => numbers.format(count);

const counted = (count: number, unit: Unit) =>
  `${(count < 100_000 ? numbers : shortNumbers).format(count)} ${plural.select(count) === "one" ? unit.one : unit.other}`;

const twoDigits = (count: number) => String(count % 60).padStart(2, "0");

export function formatRunTime(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  return `${formatCount(Math.floor(minutes / 60))}h\u00A0${twoDigits(minutes)}m\u00A0${twoDigits(seconds)}s`;
}

function perHour(count: number, seconds: number) {
  if (seconds < 60) return null;
  const rate = (count * 3600) / seconds;
  return `${formatCount(rate < 10 ? Math.round(rate * 10) / 10 : Math.round(rate))} per hour`;
}

export function statCards({ label, count, tries, runSeconds }: Stats): readonly StatCard[] {
  return [
    {
      label,
      value: formatCount(count),
      amount: count,
      showsGain: true,
      note: tries ? counted(tries.count, tries.unit) : null,
    },
    {
      label: "Run time",
      value: formatRunTime(runSeconds),
      amount: runSeconds,
      showsGain: false,
      note: perHour(count, runSeconds),
    },
  ];
}

function sentence(text: string) {
  const trimmed = text.trim();
  return /[.!?]$/u.test(trimmed) ? trimmed : `${trimmed}.`;
}

export const isBusy = (snapshot: Snapshot) =>
  snapshot.features.some((feature) => feature.state === "running");

export const canInstall = (snapshot: Snapshot) =>
  snapshot.settings.open === null && snapshot.features.every((feature) => feature.state === "off");

export function rowState(feature: FeatureSnapshot, snapshot: Snapshot): RowState {
  if (feature.state === "running" || feature.state === "off") return feature.state;
  return feature.state === "paused" && isBusy(snapshot) ? "waiting" : "on";
}

export const zoneOf = (target: TargetSnapshot | undefined) =>
  target?.choiceName === "Zone" ? target.choices[target.choice] : undefined;

const notInIndex = "Not in index";

export const picksNext = (target: TargetSnapshot | undefined) =>
  target?.choiceName === "When finished";

function goalLine(feature: FeatureSnapshot): Line | undefined {
  const target = feature.targets[feature.target];
  if (!target?.goal) return;
  if (picksNext(target)) {
    const next = target.choice > 0 ? target.choices[target.choice] : undefined;
    return {
      text: next === undefined ? target.goal : `${target.goal}. Then ${next}`,
    };
  }
  const zone = zoneOf(target);
  if (zone === undefined) {
    const rarity = target.choice > 0 ? target.choices[target.choice] : undefined;
    const text = rarity === undefined ? target.goal : `${rarity} ${target.goal.toLowerCase()}`;
    return { text };
  }
  const where = zone === notInIndex ? "not in your index" : `in ${zone}`;
  return { text: `${target.goal} ${where}` };
}

export function rowLine(feature: FeatureSnapshot, snapshot: Snapshot): Line | undefined {
  const { ending } = feature;
  if (ending !== null) {
    const text = sentence(ending.text);
    return { text: ending.end === "failed" ? `Stopped. ${text}` : text, end: ending.end };
  }
  if (feature.state === "running") return { text: feature.status || "Starting" };
  if (snapshot.settings.open === "next" && picksNext(feature.targets[feature.target])) {
    return { text: "Pick what starts when the mine closes" };
  }
  if (feature.state !== "paused") return goalLine(feature);
  if (isBusy(snapshot)) return { text: "Waiting" };
  if (["missing", "reopening", "elsewhere"].includes(snapshot.roblox)) {
    return goalLine(feature);
  }
  if (snapshot.settings.open === "targets" && feature.targets.length > 1) {
    return { text: "Pick what to catch to resume" };
  }
  if (snapshot.roblox === "unfocused") {
    return { text: "Click into Roblox to resume" };
  }
  return goalLine(feature);
}

export function bottomLine(snapshot: Snapshot): BottomLine | undefined {
  if (snapshot.roblox === "missing" && !snapshot.areHotkeysReset)
    return { dot: "off", text: "Open Roblox to start" };
  if (snapshot.roblox === "elsewhere" && !snapshot.areHotkeysReset)
    return { dot: "off", text: "Open Snipe For Animals to start" };
  if (snapshot.roblox === "reopening") return { dot: "warn", text: "Reopening Roblox" };
  if (snapshot.areHotkeysReset) return { dot: "warn", text: "New hotkeys. See settings" };
  if (snapshot.watch === "watching") return { dot: "on", text: "Watching for rare spawns" };
  if (snapshot.watch === "cantWatch") return { dot: "warn", text: "Can't watch for rare spawns" };
}

export const statsKey = ({ id, target }: FeatureSnapshot) => `${id}-${target}`;

export function statsFeature(snapshot: Snapshot, lastId: string | undefined) {
  const { features } = snapshot;
  return (
    features.find((feature) => feature.ending !== null) ??
    features.find((feature) => feature.state === "running") ??
    features.find((feature) => feature.id === lastId)
  );
}
