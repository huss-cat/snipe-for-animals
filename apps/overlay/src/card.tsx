import { invoke } from "@tauri-apps/api/core";
import { Fragment, useState } from "react";
import { Figure } from "./figure";
import {
  BoltIcon,
  BookIcon,
  ChevronDownIcon,
  CrosshairsIcon,
  CrownIcon,
  GearIcon,
  PawIcon,
  PickaxeIcon,
  QuestionIcon,
  TreasureChestIcon,
} from "./icons";
import {
  bottomLine,
  canInstall,
  type FeatureSnapshot,
  formatCount,
  isBusy,
  type Line,
  picksNext,
  rowLine,
  rowState,
  type Snapshot,
  type Stats,
  statCards,
  zoneOf,
} from "./model";
import { useSwap } from "./swap";
import { Installing, UpdateControl } from "./update";
import { Picture, ZoneGrid } from "./zones";

type Icon = typeof BoltIcon;

const appIcon = new URL("../src-tauri/icons/128x128.png", import.meta.url).href;

const icons: Record<string, Icon> = {
  "auto-train": BoltIcon,
  "animal-farm": PawIcon,
  "chest-farm": TreasureChestIcon,
  "mine-farm": PickaxeIcon,
  "auto-catch": CrosshairsIcon,
  "mystery-farm": QuestionIcon,
  "rarity-hunt": CrownIcon,
  "index-hunt": BookIcon,
};

function Shortcut({ keys, isOn, ended }: { keys: string; isOn: boolean; ended: boolean }) {
  const [shown, setShown] = useState({ isOn, presses: 0 });
  // A feature that ends turns itself off, so nobody pressed its key.
  if (shown.isOn !== isOn) setShown({ isOn, presses: shown.presses + (ended ? 0 : 1) });
  return (
    <kbd key={shown.presses} className="hot" data-pressed={shown.presses > 0 || undefined}>
      {keys.split(/(?<=\+)/u).map((part) => (
        <Fragment key={part}>
          {part.replaceAll(" ", "\u00A0")}
          <wbr />
        </Fragment>
      ))}
    </kbd>
  );
}

const isSameLine = (one: Line, other: Line) => one.text === other.text && one.end === other.end;

function Detail({ line }: { line: Line | undefined }) {
  const { value, last, turn, isGone } = useSwap(line, isSameLine);
  return (
    <span className="detail" data-open={!isGone || undefined} aria-live="polite">
      <span className="lines">
        {last && (
          <span key={`last-${turn}`} className="text last" data-end={last.end} aria-hidden>
            {last.text}
          </span>
        )}
        {value && (
          <span
            key={turn}
            className={turn > 0 ? "text next" : "text"}
            data-end={value.end}
            aria-hidden={isGone}
          >
            {value.text}
          </span>
        )}
      </span>
    </span>
  );
}

function Row({ feature, snapshot }: { feature: FeatureSnapshot; snapshot: Snapshot }) {
  const RowIcon = icons[feature.id] ?? BoltIcon;
  const line = rowLine(feature, snapshot);
  const locked = isBusy(snapshot);
  const target = feature.targets[feature.target];
  const menu = picksNext(target) ? "next" : "targets";
  const open = snapshot.settings.open === menu;
  const zone = zoneOf(target);
  const label = (
    <>
      <span className="icon">
        <RowIcon aria-hidden />
      </span>
      <span className="name">
        <span className="title">{feature.name}</span>
        <Detail line={line} />
      </span>
    </>
  );
  return (
    <div className="item" data-state={rowState(feature, snapshot)} data-end={line?.end}>
      {feature.targets.length > 1 || menu === "next" ? (
        <button
          type="button"
          className="aim"
          aria-expanded={open}
          disabled={locked}
          data-clickable={locked ? undefined : true}
          onClick={() => void invoke("show", { menu: open ? null : menu })}
        >
          {label}
          {zone !== undefined && <Picture zone={zone} />}
          <ChevronDownIcon />
        </button>
      ) : (
        label
      )}
      <Shortcut
        keys={feature.hotkey}
        isOn={feature.state !== "off"}
        ended={feature.ending !== null}
      />
    </div>
  );
}

function TargetPicker({ feature, open }: { feature: FeatureSnapshot; open: boolean }) {
  const chosen = feature.targets[feature.target];
  const aim = (target: number) => {
    void invoke("aim", { id: feature.id, target });
    if (feature.targets[target]?.choices.length === 0) void invoke("show", { menu: null });
  };
  return (
    <>
      <div
        className="fold"
        data-open={open || undefined}
        data-clickable={open || undefined}
        inert={!open}
      >
        <div>
          <fieldset className="targets">
            <legend className="sr-only">What to catch</legend>
            {feature.targets.map((target, index) => {
              const TargetIcon = icons[target.id] ?? BoltIcon;
              return (
                <label key={target.id} className="target">
                  <input
                    type="radio"
                    name={feature.id}
                    className="sr-only"
                    checked={index === feature.target}
                    readOnly
                    onClick={() => aim(index)}
                  />
                  <TargetIcon aria-hidden />
                  {target.name}
                </label>
              );
            })}
          </fieldset>
        </div>
      </div>
      {chosen && (
        <ZoneGrid
          name={`card-${chosen.id}`}
          label={chosen.choiceName}
          zones={chosen.choices}
          chosen={chosen.choice}
          open={open && chosen.choices.length > 0}
          onChoose={(choice) => void invoke("choose", { id: chosen.id, choice })}
        />
      )}
    </>
  );
}

function NextPicker({ feature, open }: { feature: FeatureSnapshot; open: boolean }) {
  const target = feature.targets[feature.target];
  return target ? (
    <ZoneGrid
      name={`card-${target.id}`}
      label={target.choiceName}
      zones={target.choices}
      chosen={target.choice}
      open={open}
      onChoose={(choice) => void invoke("choose", { id: target.id, choice })}
    />
  ) : null;
}

function StatList({ stats, statsKey }: { stats: Stats | null; statsKey: string | undefined }) {
  const [shown, setShown] = useState({ stats, statsKey });
  if (stats && stats !== shown.stats) setShown({ stats, statsKey });
  return (
    <div className="fold stats-fold" data-open={stats !== null || undefined} inert={stats === null}>
      <div>
        {shown.stats && (
          <dl key={shown.statsKey} className="stats">
            {statCards(shown.stats).map((card) => (
              <div key={card.label}>
                <dt>{card.label}</dt>
                <Figure card={card} />
                {card.note !== null && <dd className="note">{card.note}</dd>}
              </div>
            ))}
          </dl>
        )}
      </div>
    </div>
  );
}

function Bottom({ snapshot }: { snapshot: Snapshot }) {
  const line = bottomLine(snapshot);
  if (!line) return null;
  return (
    <div className="watch" data-dot={line.dot}>
      <span>{line.text}</span>
      {snapshot.online !== null && (
        <span className="online">{formatCount(snapshot.online)} online</span>
      )}
    </div>
  );
}

export function Card({
  snapshot,
  stats,
  statsKey,
  version,
}: {
  snapshot: Snapshot;
  stats: Stats | null;
  statsKey: string | undefined;
  version: string;
}) {
  const busy = isBusy(snapshot);
  const aimed = snapshot.features.find((feature) => feature.targets.length > 1);
  const ending = snapshot.features.find((feature) => picksNext(feature.targets[feature.target]));
  const { update } = snapshot;
  const installing = update.state === "installing";
  return (
    <>
      <div className="head">
        <span className="brand">
          <img alt="" src={appIcon} draggable={false} />
          Huss
          <small>{version}</small>
        </span>
        {!installing && (
          <span className="tools">
            <UpdateControl update={update} locked={!canInstall(snapshot)} />
            <button
              type="button"
              className="tool"
              aria-label="Settings"
              disabled={busy}
              data-clickable={busy ? undefined : true}
              onClick={() => void invoke("show", { menu: "settings" })}
            >
              <GearIcon />
            </button>
          </span>
        )}
      </div>
      {update.state === "failed" && (
        <p className="update-failed" role="alert">
          {update.reason}
        </p>
      )}
      {installing ? (
        <Installing version={update.version} />
      ) : (
        <>
          <div className="list">
            {snapshot.features.map((feature) => (
              <Row key={feature.id} feature={feature} snapshot={snapshot} />
            ))}
          </div>
          {aimed && <TargetPicker feature={aimed} open={snapshot.settings.open === "targets"} />}
          {ending && <NextPicker feature={ending} open={snapshot.settings.open === "next"} />}
          <StatList stats={stats} statsKey={statsKey} />
          <Bottom snapshot={snapshot} />
        </>
      )}
    </>
  );
}
