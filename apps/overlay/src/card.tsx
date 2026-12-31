import { invoke } from "@tauri-apps/api/core";
import { cn } from "cn";
import { Fragment, useState } from "react";
import { Button } from "./components/ui/button";
import { Kbd } from "./components/ui/kbd";
import { Figure } from "./figure";
import { Fold } from "./fold";
import { ChevronDownIcon, FeatureIcon, GearIcon } from "./icons";
import {
  type BottomLine,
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
import { Installing, UpdateControl, UpdateFailure } from "./update";
import { Picture, ZoneGrid } from "./zones";

const appIcon = new URL("../src-tauri/icons/128x128.png", import.meta.url).href;

function Shortcut({ keys, isOn, ended }: { keys: string; isOn: boolean; ended: boolean }) {
  const [shown, setShown] = useState({ isOn, presses: 0 });
  // A feature that ends turns itself off, so nobody pressed its key.
  if (shown.isOn !== isOn) setShown({ isOn, presses: shown.presses + (ended ? 0 : 1) });
  return (
    <Kbd
      key={shown.presses}
      className="data-pressed:animate-key-press motion-reduce:animate-none!"
      data-pressed={shown.presses > 0 || undefined}
    >
      {keys.split(/(?<=\+)/u).map((part) => (
        <Fragment key={part}>
          {part.replaceAll(" ", "\u00A0")}
          <wbr />
        </Fragment>
      ))}
    </Kbd>
  );
}

const isSameLine = (one: Line, other: Line) => one.text === other.text && one.end === other.end;

const lineText = ({ end }: Line) =>
  cn(
    end ? "block wrap-anywhere text-pretty" : "line-clamp-2",
    end === "failed" && "text-destructive",
  );

function Detail({ line }: { line: Line | undefined }) {
  const { value, last, turn, isGone } = useSwap(line, isSameLine);
  return (
    <span
      className="grid w-0 min-w-full grid-rows-[0fr] text-xs/[17px] text-muted-foreground opacity-0 transition-[grid-template-rows,opacity] duration-200 ease-out data-open:grid-rows-[1fr] data-open:opacity-100 motion-safe:group-data-[end=failed]/row:animate-shake motion-reduce:transition-none"
      data-open={!isGone || undefined}
      aria-live="polite"
    >
      <span className="relative min-h-0 min-w-0 overflow-clip">
        {last && (
          <span
            key={`last-${turn}`}
            className={cn(
              "absolute inset-x-0 top-0 animate-text-out opacity-0 motion-reduce:animate-none",
              lineText(last),
            )}
            aria-hidden
          >
            {last.text}
          </span>
        )}
        {value && (
          <span
            key={turn}
            className={cn(
              lineText(value),
              turn > 0 && (value.end ? "animate-fade-in" : "animate-text-in"),
              "motion-reduce:animate-none",
            )}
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
  const line = rowLine(feature, snapshot);
  const locked = isBusy(snapshot);
  const target = feature.targets[feature.target];
  const menu = picksNext(target) ? "next" : "targets";
  const open = snapshot.settings.open === menu;
  const zone = zoneOf(target);
  const label = (
    <>
      <span className="relative shrink-0 text-muted-foreground transition-[color] duration-200 group-data-[state=on]/row:after:absolute group-data-[state=on]/row:after:-right-[3px] group-data-[state=on]/row:after:-bottom-[3px] group-data-[state=on]/row:after:size-[7px] group-data-[state=on]/row:after:rounded-full group-data-[state=on]/row:after:bg-primary group-data-[state=on]/row:after:ring-2 group-data-[state=on]/row:after:ring-card group-data-[state=running]/row:text-primary">
        <FeatureIcon
          id={feature.id}
          className="motion-safe:group-data-[state=running]/row:animate-icon-start"
        />
      </span>
      <span className="min-w-0 grow">
        <span className="block truncate">{feature.name}</span>
        <Detail line={line} />
      </span>
    </>
  );
  return (
    <div
      className="group/row relative flex h-16 items-center gap-3 rounded-xl px-3.5 transition-[height,background-color] duration-200 ease-out [interpolate-size:allow-keywords] not-first:before:absolute not-first:before:top-0 not-first:before:right-3.5 not-first:before:left-11 not-first:before:h-px not-first:before:bg-border not-first:before:transition-[opacity] not-first:before:duration-200 has-aria-expanded:bg-muted has-hovered-button:bg-muted data-[state=running]:bg-muted data-[state=running]:before:opacity-0 data-end:h-auto data-end:min-h-16 data-end:py-2.5 motion-reduce:transition-none [[data-state=running]+&]:before:opacity-0"
      data-state={rowState(feature, snapshot)}
      data-end={line?.end}
    >
      {feature.targets.length > 1 || menu === "next" ? (
        <button
          type="button"
          className="-ml-3.5 flex min-w-0 flex-1 cursor-pointer items-center gap-3 self-stretch rounded-xl pl-3.5 text-left focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring disabled:cursor-default"
          aria-expanded={open}
          disabled={locked}
          data-clickable={locked ? undefined : true}
          onClick={() => void invoke("show", { menu: open ? null : menu })}
        >
          {label}
          {zone !== undefined && <Picture zone={zone} className="size-7" />}
          <ChevronDownIcon
            className={cn(
              "size-3.5 shrink-0 text-muted-foreground transition-[rotate] duration-200 ease-out motion-reduce:transition-none",
              open && "rotate-180",
              locked && "invisible",
            )}
          />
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
      <Fold open={open} isClickable>
        <fieldset className="grid min-w-0 auto-cols-fr grid-flow-col gap-1.5 pt-2">
          <legend className="sr-only">What to catch</legend>
          {feature.targets.map((target, index) => (
            <label
              key={target.id}
              className="group/target grid cursor-pointer justify-items-center gap-1.5 rounded-xl bg-card px-1 py-3 font-medium transition-[background-color] duration-150 hover:bg-muted has-checked:bg-secondary has-checked:inset-ring has-checked:inset-ring-input has-focus-visible:outline-2 has-focus-visible:-outline-offset-2 has-focus-visible:outline-ring"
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

const dots = {
  on: "before:bg-success",
  off: "before:bg-subtle-foreground",
  warn: "before:bg-warning",
} satisfies Record<BottomLine["dot"], string>;

function Bottom({ snapshot }: { snapshot: Snapshot }) {
  const line = bottomLine(snapshot);
  if (!line) return null;
  return (
    <div
      className={cn(
        "flex h-9 items-center gap-2.5 px-3.5 pt-1.5 text-xs text-muted-foreground before:size-[7px] before:shrink-0 before:rounded-full",
        dots[line.dot],
      )}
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
