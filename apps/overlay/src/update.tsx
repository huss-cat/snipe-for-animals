import { invoke } from "@tauri-apps/api/core";
import { Button } from "./components/ui/button";
import { DownloadIcon, RestartIcon, RetryIcon } from "./icons";
import type { UpdateState } from "./model";

const RING = 88;

function Downloading({ percent }: { percent: number | null }) {
  return (
    <span className="relative grid size-9 place-items-center text-muted-foreground">
      <progress
        className="sr-only"
        aria-label="Downloading update"
        max={100}
        value={percent ?? undefined}
      />
      <svg
        className="absolute inset-[3px] size-[30px] -rotate-90 fill-none stroke-current stroke-[1.5]"
        strokeLinecap="round"
        viewBox="0 0 30 30"
        aria-hidden
      >
        <circle cx="15" cy="15" r="14" opacity=".22" />
        {percent !== null && (
          <circle
            className="transition-[stroke-dashoffset] duration-300 ease-linear motion-reduce:transition-none"
            cx="15"
            cy="15"
            r="14"
            strokeDasharray={RING}
            strokeDashoffset={RING * (1 - percent / 100)}
          />
        )}
      </svg>
      <DownloadIcon className="size-3.5" />
    </span>
  );
}

export function UpdateControl({ update, locked }: { update: UpdateState; locked: boolean }) {
  if (update.state === "downloading") return <Downloading percent={update.percent} />;
  if (update.state !== "ready" && update.state !== "failed") return null;
  const failed = update.state === "failed";
  const Icon = failed ? RetryIcon : RestartIcon;
  let label = locked ? "Update ready" : "Restart to update";
  if (failed) label = "Retry update";
  return (
    <Button
      size="sm"
      className="disabled:bg-transparent disabled:text-subtle-foreground data-failed:text-warning"
      disabled={locked}
      data-failed={failed || undefined}
      data-clickable={locked ? undefined : true}
      onClick={() => void invoke("install_update")}
    >
      <Icon />
      {label}
    </Button>
  );
}

export function UpdateFailure({ update }: { update: UpdateState }) {
  if (update.state !== "failed") return null;
  return (
    <p className="px-3 pb-2.5 text-xs text-warning" role="alert">
      {update.reason}
    </p>
  );
}

export function Installing({ version }: { version: string }) {
  return (
    <output className="flex items-center gap-3 px-3.5 pt-4 pb-5">
      <svg
        className="size-[22px] shrink-0 animate-turn fill-none stroke-current stroke-[1.5] motion-reduce:[animation-duration:3s]"
        strokeLinecap="round"
        viewBox="0 0 18 18"
        aria-hidden
      >
        <circle cx="9" cy="9" r="7.25" opacity=".22" />
        <path d="M9 1.75A7.25 7.25 0 0 1 16.25 9" />
      </svg>
      <span>
        Updating to {version}
        <small className="mt-px block text-sm text-subtle-foreground">
          Huss will reopen by itself
        </small>
      </span>
    </output>
  );
}
