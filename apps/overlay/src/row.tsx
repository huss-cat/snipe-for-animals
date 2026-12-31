import { invoke } from "@tauri-apps/api/core";
import { cn } from "cn";
import { Fragment, useState } from "react";
import { Kbd } from "./components/ui/kbd";
import { ChevronDownIcon, FeatureIcon } from "./icons";
import {
  type FeatureSnapshot,
  isBusy,
  type Line,
  picksNext,
  rowLine,
  rowState,
  type Snapshot,
  zoneOf,
} from "./model";
import { useSwap } from "./swap";
import { Picture } from "./zones";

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

export function Row({ feature, snapshot }: { feature: FeatureSnapshot; snapshot: Snapshot }) {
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
      className="group/row relative flex h-16 items-center gap-3 rounded-xl px-3.5 transition-[height,background-color] duration-200 ease-out [interpolate-size:allow-keywords] not-first:before:absolute not-first:before:top-0 not-first:before:right-3.5 not-first:before:left-11 not-first:before:h-px not-first:before:bg-border not-first:before:transition-[opacity] not-first:before:duration-200 not-first:data-[state=running]:before:opacity-0 has-aria-expanded:bg-muted has-hovered-button:bg-muted data-[state=running]:bg-muted data-end:h-auto data-end:min-h-16 data-end:py-1 motion-reduce:transition-[background-color] [[data-state=running]+&]:before:opacity-0"
      data-state={rowState(feature, snapshot)}
      data-end={line?.end}
    >
      {feature.targets.length > 1 || menu === "next" ? (
        <button
          type="button"
          className="-ml-3.5 flex min-w-0 flex-1 cursor-pointer items-center gap-3 self-stretch rounded-xl pl-3.5 text-left focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring transition-[background-color] duration-150 active:bg-secondary disabled:cursor-default disabled:bg-transparent"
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
