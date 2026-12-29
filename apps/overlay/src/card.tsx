import { invoke } from "@tauri-apps/api/core";
import { Fragment } from "react";
import {
  BoltIcon,
  BookIcon,
  ChevronDownIcon,
  CrosshairsIcon,
  CrownIcon,
  GearIcon,
  PawIcon,
  QuestionIcon,
  TreasureChestIcon,
} from "./icons";
import {
  bottomLine,
  canInstall,
  type FeatureSnapshot,
  formatCount,
  isBusy,
  rowLine,
  rowState,
  type Snapshot,
  type Stats,
  statCards,
  zoneOf,
} from "./model";
import { Installing, UpdateControl } from "./update";
import { Picture, ZoneGrid } from "./zones";

type Icon = typeof BoltIcon;

const appIcon = new URL("../src-tauri/icons/128x128.png", import.meta.url).href;

const icons: Record<string, Icon> = {
  "auto-train": BoltIcon,
  "animal-farm": PawIcon,
  "chest-farm": TreasureChestIcon,
  "auto-catch": CrosshairsIcon,
  "mystery-farm": QuestionIcon,
  "rarity-hunt": CrownIcon,
  "index-hunt": BookIcon,
};

function Shortcut({ keys }: { keys: string }) {
  return (
    <kbd className="hot">
      {keys.split(/(?<=\+)/u).map((part) => (
        <Fragment key={part}>
          {part.replaceAll(" ", "\u00A0")}
          <wbr />
        </Fragment>
      ))}
    </kbd>
  );
}

function Row({ feature, snapshot }: { feature: FeatureSnapshot; snapshot: Snapshot }) {
  const RowIcon = icons[feature.id] ?? BoltIcon;
  const line = rowLine(feature, snapshot);
  const locked = isBusy(snapshot);
  const open = snapshot.settings.open === "targets";
  const zone = zoneOf(feature.targets[feature.target]);
  const label = (
    <>
      <span className="icon">
        <RowIcon aria-hidden />
      </span>
      <span className="name">
        <span className="title">{feature.name}</span>
        <span className="detail" aria-live="polite">
          {line?.text}
        </span>
      </span>
    </>
  );
  return (
    <div className="item" data-state={rowState(feature, snapshot)} data-failed={line?.failed}>
      {feature.targets.length > 1 ? (
        <button
          type="button"
          className="aim"
          aria-expanded={open}
          disabled={locked}
          data-clickable={locked ? undefined : true}
          onClick={() => void invoke("show", { menu: open ? null : "targets" })}
        >
          {label}
          {zone !== undefined && <Picture zone={zone} />}
          <ChevronDownIcon />
        </button>
      ) : (
        label
      )}
      <Shortcut keys={feature.hotkey} />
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

function StatList({ stats }: { stats: Stats | null }) {
  return (
    <div className="fold" data-open={stats !== null || undefined}>
      <div>
        {stats && (
          <dl className="stats">
            {statCards(stats).map((card) => (
              <div key={card.label}>
                <dt>{card.label}</dt>
                <dd className="figure">{card.value}</dd>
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
  version,
}: {
  snapshot: Snapshot;
  stats: Stats | null;
  version: string;
}) {
  const busy = isBusy(snapshot);
  const aimed = snapshot.features.find((feature) => feature.targets.length > 1);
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
          <StatList stats={stats} />
          <Bottom snapshot={snapshot} />
        </>
      )}
    </>
  );
}
