import { invoke } from "@tauri-apps/api/core";
import type { ReactNode } from "react";
import { Button } from "./components/ui/button";
import { Switch } from "./components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "./components/ui/tabs";
import { Fold } from "./fold";
import { DiscordIcon, FeatureIcon, MinusIcon, PlusIcon } from "./icons";
import type { EverySnapshot, FeatureSnapshot, Size, Snapshot } from "./model";

const sizes: readonly (readonly [Size, string])[] = [
  ["small", "Small"],
  ["medium", "Medium"],
  ["large", "Large"],
];

function Group({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section className="pt-5">
      <h2 className="px-3.5 pb-2 text-xs font-medium text-subtle-foreground">{name}</h2>
      <div className="divide-y divide-border rounded-xl bg-card inset-ring inset-ring-border">
        {children}
      </div>
    </section>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex min-h-15 items-center justify-between gap-4 px-3.5 py-2.5">
      <span className="min-w-0">
        <span className="block truncate">{label}</span>
        {hint && <span className="block text-xs text-subtle-foreground">{hint}</span>}
      </span>
      {children}
    </div>
  );
}

function SizePicker({ chosen }: { chosen: Size }) {
  const index = sizes.findIndex(([size]) => size === chosen);
  return (
    <fieldset className="relative grid h-9 min-w-0 shrink-0 grid-cols-3 rounded-[10px] bg-muted p-[3px]">
      <legend className="sr-only">Overlay size</legend>
      <span
        className="absolute inset-y-[3px] left-[3px] w-17 rounded-[7px] bg-input transition-[translate] duration-200 ease-out motion-reduce:transition-none"
        style={{ translate: `${index * 100}%` }}
      />
      {sizes.map(([size, text]) => (
        <label
          key={size}
          className="relative grid w-17 cursor-pointer place-items-center rounded-[7px] text-sm text-muted-foreground transition-[color] duration-150 hover:text-foreground has-checked:text-foreground has-focus-visible:outline-2 has-focus-visible:outline-ring"
        >
          <input
            type="radio"
            name="size"
            className="sr-only"
            checked={size === chosen}
            onChange={() => void invoke("resize", { size })}
          />
          {text}
        </label>
      ))}
    </fieldset>
  );
}

function Stepper({
  label,
  text,
  setting,
  onPick,
}: {
  label: string;
  text: string;
  setting: EverySnapshot;
  onPick: (choice: number) => void;
}) {
  return (
    <div className="flex shrink-0 items-center rounded-[10px] bg-muted">
      <Button
        variant="ghost"
        size="icon"
        className="w-8"
        aria-label={`Decrease ${label.toLowerCase()}`}
        disabled={setting.choice === 0}
        onClick={() => onPick(setting.choice - 1)}
      >
        <MinusIcon className="size-3.5" />
      </Button>
      <output className="w-22 text-center text-sm whitespace-nowrap tabular-nums">{text}</output>
      <Button
        variant="ghost"
        size="icon"
        className="w-8"
        aria-label={`Increase ${label.toLowerCase()}`}
        disabled={setting.choice === setting.choices - 1}
        onClick={() => onPick(setting.choice + 1)}
      >
        <PlusIcon className="size-3.5" />
      </Button>
    </div>
  );
}

function everyText(every: number, one: string, other: string) {
  if (every === 0) return "Off";
  return every === 1 ? `1 ${one}` : `${every} ${other}`;
}

function General({ settings }: { settings: Snapshot["settings"] }) {
  const { rareSpawns, luckyRarities, equip, rejoin, size } = settings;
  return (
    <>
      <Group name="Rare spawns">
        <Row label="Go for rare spawns" hint="For Auto catch">
          <Switch
            aria-label="Go for rare spawns"
            checked={rareSpawns.hunt}
            onCheckedChange={(on) => void invoke("go_for_rare_spawns", { on })}
          />
        </Row>
        <Fold open={rareSpawns.hunt}>
          <div className="divide-y divide-border">
            {luckyRarities.map((rarity) => {
              const label = `Lucky Snipe on ${rarity.charAt(0)}${rarity.slice(1).toLowerCase()}`;
              return (
                <Row key={rarity} label={label}>
                  <Switch
                    aria-label={label}
                    checked={rareSpawns.luckyFor.includes(rarity)}
                    onCheckedChange={(on) => void invoke("use_lucky_snipe", { rarity, on })}
                  />
                </Row>
              );
            })}
          </div>
        </Fold>
      </Group>
      <Group name="While it runs">
        <Row label="Equip best every" hint="For Auto catch and Animal farm">
          <Stepper
            label="Equip best every"
            text={everyText(equip.every, "catch", "catches")}
            setting={equip}
            onPick={(choice) => void invoke("choose_equip", { choice })}
          />
        </Row>
        <Row label="Rejoin every" hint="For Auto catch">
          <Stepper
            label="Rejoin every"
            text={everyText(rejoin.every, "hour", "hours")}
            setting={rejoin}
            onPick={(choice) => void invoke("choose_rejoin", { choice })}
          />
        </Row>
      </Group>
      <Group name="Overlay">
        <Row label="Size">
          <SizePicker chosen={size} />
        </Row>
      </Group>
    </>
  );
}

function HotkeyRow({ feature, binding }: { feature: FeatureSnapshot; binding: boolean }) {
  const taken = feature.hotkeyTaken && !binding;
  return (
    <div className="px-3.5 py-2.5">
      <div className="flex min-h-10 items-center gap-3">
        <FeatureIcon id={feature.id} className="shrink-0 text-muted-foreground" />
        <span className="min-w-0 grow truncate">{feature.name}</span>
        <Button
          className="max-w-52 min-w-13 data-binding:text-warning data-binding:inset-ring data-binding:inset-ring-warning/50 data-taken:text-destructive"
          data-binding={binding || undefined}
          data-taken={taken || undefined}
          title={feature.hotkey}
          onClick={() => void invoke("bind", { id: feature.id })}
        >
          <span className="truncate">{binding ? "Press a shortcut" : feature.hotkey}</span>
        </Button>
      </div>
      {taken && (
        <p className="pt-1 pb-0.5 pl-7.5 text-xs text-destructive">
          Roblox, another app or another feature also uses {feature.hotkey}. Pick a different key.
        </p>
      )}
    </div>
  );
}

function Hotkeys({ snapshot }: { snapshot: Snapshot }) {
  return (
    <>
      {snapshot.areHotkeysReset && (
        <p className="px-3.5 pt-4 text-xs text-warning">
          This update reset your hotkeys, because some old ones clashed with Roblox shortcuts. Click
          a key to change it.
        </p>
      )}
      <Group name="Click a key to change it">
        {snapshot.features.map((feature) => (
          <HotkeyRow
            key={feature.id}
            feature={feature}
            binding={snapshot.settings.binding === feature.id}
          />
        ))}
      </Group>
    </>
  );
}

export function Settings({ snapshot }: { snapshot: Snapshot }) {
  const { settings, areHotkeysReset } = snapshot;
  const showsHotkeysFirst = areHotkeysReset || settings.binding !== null;
  return (
    <Tabs defaultValue={showsHotkeysFirst ? "hotkeys" : "general"}>
      <div className="sticky -top-2.5 z-10 -mt-2.5 bg-background pt-2.5">
        <div className="flex h-11 items-center justify-between pb-2 pl-3.5 font-semibold">
          Settings
          <Button onClick={() => void invoke("show", { menu: null })}>Done</Button>
        </div>
        <TabsList aria-label="Settings">
          <TabsTrigger value="general">General</TabsTrigger>
          <TabsTrigger value="hotkeys">Hotkeys</TabsTrigger>
        </TabsList>
      </div>
      <TabsContent value="general">
        <General settings={settings} />
      </TabsContent>
      <TabsContent value="hotkeys">
        <Hotkeys snapshot={snapshot} />
      </TabsContent>
      <Button variant="ghost" className="mt-3 w-full" onClick={() => void invoke("open_discord")}>
        <DiscordIcon />
        Discord server
      </Button>
    </Tabs>
  );
}
