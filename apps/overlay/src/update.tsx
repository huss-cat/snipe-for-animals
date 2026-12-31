import { invoke } from "@tauri-apps/api/core";
import { DownloadIcon, RestartIcon, RetryIcon } from "./icons";
import type { UpdateState } from "./model";

const RING = 88;

function Downloading({ percent }: { percent: number | null }) {
  return (
    <span className="fetch">
      <progress
        className="sr-only"
        aria-label="Downloading update"
        max={100}
        value={percent ?? undefined}
      />
      <svg className="progress-ring" viewBox="0 0 30 30" aria-hidden>
        <circle cx="15" cy="15" r="14" />
        {percent !== null && (
          <circle cx="15" cy="15" r="14" strokeDashoffset={RING * (1 - percent / 100)} />
        )}
      </svg>
      <DownloadIcon />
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
    <button
      type="button"
      className="update"
      disabled={locked}
      data-failed={failed || undefined}
      data-clickable={locked ? undefined : true}
      onClick={() => void invoke("install_update")}
    >
      <Icon aria-hidden />
      {label}
    </button>
  );
}

export function UpdateFailure({ update }: { update: UpdateState }) {
  if (update.state !== "failed") return null;
  return (
    <p className="update-failed" role="alert">
      {update.reason}
    </p>
  );
}

export function Installing({ version }: { version: string }) {
  return (
    <output className="installing">
      <svg viewBox="0 0 18 18" aria-hidden>
        <circle cx="9" cy="9" r="7.25" opacity=".22" />
        <path d="M9 1.75A7.25 7.25 0 0 1 16.25 9" />
      </svg>
      <span>
        Updating to {version}
        <small>Huss will reopen by itself</small>
      </span>
    </output>
  );
}
