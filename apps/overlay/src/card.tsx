import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { Button } from "./components/ui/button";
import { Figure } from "./figure";
import { Fold } from "./fold";
import { FeatureIcon, GearIcon } from "./icons";
import {
  bottomLine,
  canInstall,
  type FeatureSnapshot,
  formatCount,
  isBusy,
  picksNext,
  type Snapshot,
  type Stats,
  statCards,
} from "./model";
import { Row } from "./row";
import { Installing, UpdateControl, UpdateFailure } from "./update";
import { ZoneGrid } from "./zones";

const appIcon = new URL("../src-tauri/icons/128x128.png", import.meta.url).href;

function TargetPicker({ feature, open }: { feature: FeatureSnapshot; open: boolean }) {
  const chosen = feature.targets[feature.target];
  const aim = (target: number) => {
    void invoke("aim", { id: feature.id, target });
    if (feature.targets[target]?.choices.length === 0) void invoke("show", { menu: null });
  };
  return (
    <>
      <Fold open={open} isClickable>
        <fieldset className="grid min-w-0 auto-cols-fr grid-flow-col gap-1.5 pt-2">
          <legend className="sr-only">What to catch</legend>
          {feature.targets.map((target, index) => (
            <label
              key={target.id}
              className="group/target grid cursor-pointer justify-items-center gap-1.5 rounded-xl bg-card px-1 py-3 font-medium transition-[background-color,scale] duration-150 ease-out hover:bg-muted active:scale-[0.97] motion-reduce:active:scale-100 has-checked:bg-secondary has-checked:inset-ring has-checked:inset-ring-input has-focus-visible:outline-2 has-focus-visible:-outline-offset-2 has-focus-visible:outline-ring"
            >
              <input
                type="radio"
                name={feature.id}
                className="sr-only"
                checked={index === feature.target}
                readOnly
                onClick={() => aim(index)}
              />
              <FeatureIcon
                id={target.id}
                className="text-muted-foreground group-has-checked/target:text-primary"
              />
              {target.name}
            </label>
          ))}
        </fieldset>
      </Fold>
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
    <Fold open={stats !== null}>
      {shown.stats && (
        <dl key={shown.statsKey} className="grid grid-cols-2 gap-2 pt-2">
          {statCards(shown.stats).map((card) => (
            <div
              key={card.label}
              className="grid min-w-0 grid-cols-[auto_minmax(0,1fr)] gap-x-3 rounded-xl bg-card px-3.5 py-3 text-xs text-subtle-foreground"
            >
              <dt className="whitespace-nowrap">{card.label}</dt>
              <Figure card={card} />
              {card.note !== null && (
                <dd className="col-start-2 row-start-1 truncate text-right tabular-nums">
                  {card.note}
                </dd>
              )}
            </div>
          ))}
        </dl>
      )}
    </Fold>
  );
}

function Bottom({ snapshot }: { snapshot: Snapshot }) {
  const line = bottomLine(snapshot);
  if (!line) return null;
  return (
    <div
      className="flex h-9 items-center gap-2.5 px-3.5 pt-1.5 text-xs text-muted-foreground before:size-[7px] before:shrink-0 before:rounded-full before:bg-success data-[dot=off]:before:bg-subtle-foreground data-[dot=warn]:before:bg-warning"
      data-dot={line.dot}
    >
      <span>{line.text}</span>
      {snapshot.online !== null && (
        <span className="ml-auto text-subtle-foreground tabular-nums">
          {formatCount(snapshot.online)} online
        </span>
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
      <div className="flex h-11 items-center justify-between gap-2 pb-2 pl-3.5">
        <span className="flex min-w-0 items-center gap-2.5 font-semibold">
          <img alt="" className="size-6 rounded-md" src={appIcon} draggable={false} />
          Huss
          <small className="text-xs font-normal text-subtle-foreground tabular-nums">
            {version}
          </small>
        </span>
        {!installing && (
          <span className="flex shrink-0 items-center gap-1">
            <UpdateControl update={update} locked={!canInstall(snapshot)} />
            <Button
              variant="ghost"
              size="icon"
              aria-label="Settings"
              disabled={busy}
              data-clickable={busy ? undefined : true}
              onClick={() => void invoke("show", { menu: "settings" })}
            >
              <GearIcon className="size-[18px]" />
            </Button>
          </span>
        )}
      </div>
      <UpdateFailure update={update} />
      {installing ? (
        <Installing version={update.version} />
      ) : (
        <>
          <div className="rounded-xl bg-card inset-ring inset-ring-border">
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
