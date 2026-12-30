import { invoke } from "@tauri-apps/api/core";
import { Fragment, type ReactNode, useState } from "react";
import { MinusIcon, PlusIcon } from "./icons";
import { type FeatureSnapshot, picksNext, type Size, type Snapshot } from "./model";
import { ZoneChip, ZoneGrid } from "./zones";

const sizes: readonly (readonly [Size, string])[] = [
  ["small", "Small"],
  ["medium", "Medium"],
  ["large", "Large"],
];

const switches: readonly (readonly ["off" | "on", string])[] = [
  ["off", "Off"],
  ["on", "On"],
];

const SEGMENT_WIDTH = 74;

function Section({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="section">{name}</h2>
      {children}
    </section>
  );
}

function Segmented<T extends string>({
  label,
  options,
  chosen,
  onPick,
}: {
  label: string;
  options: readonly (readonly [T, string])[];
  chosen: T;
  onPick: (value: T) => void;
}) {
  const index = options.findIndex(([value]) => value === chosen);
  return (
    <fieldset className="seg">
      <legend className="sr-only">{label}</legend>
      <span className="thumb" style={{ transform: `translateX(${index * SEGMENT_WIDTH}px)` }} />
      {options.map(([value, text]) => (
        <label key={value}>
          <input
            type="radio"
            name={label}
            className="sr-only"
            checked={value === chosen}
            onChange={() => onPick(value)}
          />
          {text}
        </label>
      ))}
    </fieldset>
  );
}

function Stepper({
  label,
  value,
  choice,
  choices,
  onPick,
}: {
  label: string;
  value: string | undefined;
  choice: number;
  choices: number;
  onPick: (choice: number) => void;
}) {
  return (
    <div className="line">
      <span className="label-text">{label}</span>
      <div className="step">
        <button
          type="button"
          aria-label={`Decrease ${label.toLowerCase()}`}
          disabled={choice === 0}
          onClick={() => onPick(choice - 1)}
        >
          <MinusIcon />
        </button>
        <output>{value}</output>
        <button
          type="button"
          aria-label={`Increase ${label.toLowerCase()}`}
          disabled={choice === choices - 1}
          onClick={() => onPick(choice + 1)}
        >
          <PlusIcon />
        </button>
      </div>
    </div>
  );
}

const equipText = (every: number) => {
  if (every === 0) return "Off";
  return every === 1 ? "1 catch" : `${every} catches`;
};

const rejoinText = (hours: number) => {
  if (hours === 0) return "Off";
  return hours === 1 ? "1 hour" : `${hours} hours`;
};

function HotkeyLine({ feature, binding }: { feature: FeatureSnapshot; binding: boolean }) {
  const taken = feature.hotkeyTaken && !binding;
  return (
    <>
      <div className="line">
        <span className="label-text">{feature.name}</span>
        <button
          type="button"
          className="value hotkey"
          data-binding={binding || undefined}
          data-taken={taken || undefined}
          title={feature.hotkey}
          onClick={() => void invoke("bind", { id: feature.id })}
        >
          {binding ? "Press a shortcut" : feature.hotkey}
        </button>
      </div>
      {taken && (
        <p className="taken">
          Roblox, another app or another feature also uses {feature.hotkey}. Pick a different key.
        </p>
      )}
    </>
  );
}

export function Settings({ snapshot }: { snapshot: Snapshot }) {
  const { features, settings } = snapshot;
  const [openChoices, setOpenChoices] = useState<string>();
  const choosable = features
    .flatMap((feature) => feature.targets)
    .filter((target) => target.choices.length > 0 && !picksNext(target));
  return (
    <>
      <div className="head">
        <span>Settings</span>
        <button type="button" className="done" onClick={() => void invoke("show", { menu: null })}>
          Done
        </button>
      </div>
      <Section name="Auto catch">
        {choosable.map((target) => (
          <Fragment key={target.id}>
            <div className="line">
              <span>{target.choiceName}</span>
              <ZoneChip
                zone={target.choices[target.choice] ?? ""}
                open={openChoices === target.id}
                onToggle={() => setOpenChoices(openChoices === target.id ? undefined : target.id)}
              />
            </div>
            <ZoneGrid
              name={`settings-${target.id}`}
              label={target.choiceName}
              zones={target.choices}
              chosen={target.choice}
              open={openChoices === target.id}
              onChoose={(choice) => {
                void invoke("choose", { id: target.id, choice });
                setOpenChoices(undefined);
              }}
            />
          </Fragment>
        ))}
        <div className="line">
          <span>Go for rare spawns</span>
          <Segmented
            label="Go for rare spawns"
            options={switches}
            chosen={settings.rareSpawns.hunt ? "on" : "off"}
            onPick={(on) => void invoke("go_for_rare_spawns", { on: on === "on" })}
          />
        </div>
        {settings.rareSpawns.hunt &&
          settings.luckyRarities.map((rarity) => {
            const label = `Lucky Snipe on ${rarity.charAt(0)}${rarity.slice(1).toLowerCase()}`;
            return (
              <div key={rarity} className="line">
                <span>{label}</span>
                <Segmented
                  label={label}
                  options={switches}
                  chosen={settings.rareSpawns.luckyFor.includes(rarity) ? "on" : "off"}
                  onPick={(on) => void invoke("use_lucky_snipe", { rarity, on: on === "on" })}
                />
              </div>
            );
          })}
        <Stepper
          label="Rejoin every"
          value={rejoinText(settings.rejoin.every)}
          choice={settings.rejoin.choice}
          choices={settings.rejoin.choices}
          onPick={(choice) => void invoke("choose_rejoin", { choice })}
        />
      </Section>
      <Section name="Auto catch and Animal farm">
        <Stepper
          label="Equip best every"
          value={equipText(settings.equip.every)}
          choice={settings.equip.choice}
          choices={settings.equip.choices}
          onPick={(choice) => void invoke("choose_equip", { choice })}
        />
      </Section>
      <Section name="Overlay">
        <div className="line">
          <span>Overlay size</span>
          <Segmented
            label="Overlay size"
            options={sizes}
            chosen={settings.size}
            onPick={(size) => void invoke("resize", { size })}
          />
        </div>
      </Section>
      <Section name="Hotkeys">
        {snapshot.areHotkeysReset && (
          <p className="notice">
            This update reset your hotkeys, because some old ones clashed with Roblox shortcuts.
            Click a key to change it.
          </p>
        )}
        {features.map((feature) => (
          <HotkeyLine
            key={feature.id}
            feature={feature}
            binding={settings.binding === feature.id}
          />
        ))}
      </Section>
      <button type="button" className="value discord" onClick={() => void invoke("open_discord")}>
        <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden>
          <path d="M20.317 4.3698a19.7913 19.7913 0 00-4.8851-1.5152.0741.0741 0 00-.0785.0371c-.211.3753-.4447.8648-.6083 1.2495-1.8447-.2762-3.68-.2762-5.4868 0-.1636-.3933-.4058-.8742-.6177-1.2495a.077.077 0 00-.0785-.037 19.7363 19.7363 0 00-4.8852 1.515.0699.0699 0 00-.0321.0277C.5334 9.0458-.319 13.5799.0992 18.0578a.0824.0824 0 00.0312.0561c2.0528 1.5076 4.0413 2.4228 5.9929 3.0294a.0777.0777 0 00.0842-.0276c.4616-.6304.8731-1.2952 1.226-1.9942a.076.076 0 00-.0416-.1057c-.6528-.2476-1.2743-.5495-1.8722-.8923a.077.077 0 01-.0076-.1277c.1258-.0943.2517-.1923.3718-.2914a.0743.0743 0 01.0776-.0105c3.9278 1.7933 8.18 1.7933 12.0614 0a.0739.0739 0 01.0785.0095c.1202.099.246.1981.3728.2924a.077.077 0 01-.0066.1276 12.2986 12.2986 0 01-1.873.8914.0766.0766 0 00-.0407.1067c.3604.698.7719 1.3628 1.225 1.9932a.076.076 0 00.0842.0286c1.961-.6067 3.9495-1.5219 6.0023-3.0294a.077.077 0 00.0313-.0552c.5004-5.177-.8382-9.6739-3.5485-13.6604a.061.061 0 00-.0312-.0286zM8.02 15.3312c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9555-2.4189 2.157-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.9555 2.4189-2.1569 2.4189zm7.9748 0c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9554-2.4189 2.1569-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.946 2.4189-2.1568 2.4189Z" />
        </svg>
        Discord server
      </button>
    </>
  );
}
