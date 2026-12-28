import { useEffect, useState } from "react";
import { object, string } from "zod/mini";
import { repository } from "../../../package.json";

const Manifest = object({ version: string() });

async function latestVersion(manifest: string) {
  const response = await fetch(`https://api.huss.cat/updates/${manifest}`);
  return response.ok ? Manifest.parse(await response.json()).version : undefined;
}

export function DownloadLink({
  installer,
  manifest,
  label,
}: {
  installer: string;
  manifest: string;
  label: string;
}) {
  const [version, setVersion] = useState<string>();
  useEffect(() => {
    async function showVersion() {
      setVersion(await latestVersion(manifest));
    }
    void showVersion();
  }, [manifest]);

  return (
    <a href={`${repository}/releases/latest/download/${installer}`} className="download">
      <span>{label}</span>
      <small>{version && `v${version}`}</small>
    </a>
  );
}
