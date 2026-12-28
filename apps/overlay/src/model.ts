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

export interface FeatureSnapshot {
  readonly id: string;
  readonly name: string;
  readonly hotkey: string;
  readonly state: "off" | "on" | "running" | "paused";
  readonly stats: Stats | null;
  readonly status: string;
  readonly error: string | null;
  readonly target: number;
  readonly targets: readonly TargetSnapshot[];
  readonly hotkeyTaken: boolean;
}

export type Menu = "targets" | "settings";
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
      readonly state: "ready" | "installing" | "failed";
      readonly version: string;
    };

export interface Snapshot {
  readonly roblox: "missing" | "reopening" | "unfocused" | "focused";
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
  readonly failed: boolean;
}

export interface BottomLine {
  readonly dot: "on" | "off" | "warn";
  readonly text: string;
}

export interface StatCard {
  readonly label: string;
  readonly value: string;
  readonly note: string | null;
}

const plainErrors: readonly (readonly [string, string])[] = [
  ["no OCR language", "Install an English language pack in Windows Settings"],
  ["no window titled Roblox", "Roblox closed"],
  ["Couldn't read the screen", "Couldn't read the screen"],
  ["Huss hit a bug", "Huss hit a bug"],
];

const numbers = new Intl.NumberFormat("en");
const shortNumbers = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const plural = new Intl.PluralRules("en");

export const formatCount = (count: number) => numbers.format(count);

const counted = (count: number, unit: Unit) =>
  `${(count < 100_000 ? numbers : shortNumbers).format(count)} ${plural.select(count) === "one" ? unit.one : unit.other}`;

export function formatRunTime(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  return hours > 0 ? `${formatCount(hours)}h\u00A0${minutes % 60}m` : `${minutes}m`;
}

export function statCards({ label, count, tries, runSeconds }: Stats): readonly StatCard[] {
  return [
    {
      label,
      value: formatCount(count),
      note: tries ? counted(tries.count, tries.unit) : null,
    },
    { label: "Run time", value: formatRunTime(runSeconds), note: null },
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

function goalLine(feature: FeatureSnapshot): Line | undefined {
  const target = feature.targets[feature.target];
  if (!target?.goal) return;
  const zone = zoneOf(target);
  if (zone === undefined) {
    const rarity = target.choice > 0 ? target.choices[target.choice] : undefined;
    const text = rarity === undefined ? target.goal : `${rarity} ${target.goal.toLowerCase()}`;
    return { text, failed: false };
  }
  const where = zone === notInIndex ? "not in your index" : `in ${zone}`;
  return { text: `${target.goal} ${where}`, failed: false };
}

export function rowLine(feature: FeatureSnapshot, snapshot: Snapshot): Line | undefined {
  const { error } = feature;
  if (error !== null) {
    const plain = plainErrors.find(([match]) => error.includes(match))?.[1] ?? error;
    return { text: `Stopped. ${sentence(plain)}`, failed: true };
  }
  if (feature.state === "running") return { text: feature.status || "Starting", failed: false };
  if (feature.state !== "paused") return goalLine(feature);
  if (isBusy(snapshot)) return { text: "Waiting", failed: false };
  if (snapshot.roblox === "missing" || snapshot.roblox === "reopening") {
    return goalLine(feature);
  }
  if (snapshot.settings.open === "targets") {
    return { text: "Pick what to catch to resume", failed: false };
  }
  if (snapshot.roblox === "unfocused") {
    return { text: "Click into Roblox to resume", failed: false };
  }
  return goalLine(feature);
}

export function bottomLine(snapshot: Snapshot): BottomLine | undefined {
  if (snapshot.roblox === "missing" && !snapshot.areHotkeysReset)
    return { dot: "off", text: "Open Roblox to start" };
  if (snapshot.roblox === "reopening") return { dot: "warn", text: "Reopening Roblox" };
  if (snapshot.areHotkeysReset) return { dot: "warn", text: "New hotkeys. See settings" };
  if (snapshot.watch === "watching") return { dot: "on", text: "Watching for rare spawns" };
  if (snapshot.watch === "cantWatch") return { dot: "warn", text: "Can't watch for rare spawns" };
}

export function statsFeature(snapshot: Snapshot, lastId: string | undefined) {
  const { features } = snapshot;
  return (
    features.find((feature) => feature.error !== null) ??
    features.find((feature) => feature.state === "running") ??
    features.find((feature) => feature.id === lastId)
  );
}
