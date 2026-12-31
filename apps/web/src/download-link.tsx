import { useEffect, useState } from "react";
import { object, string } from "zod/mini";
import { repository } from "../../../package.json";

const Manifest = object({ version: string() });

async function latestVersion() {
  const response = await fetch("https://api.huss.cat/updates/latest.json");
  return response.ok ? Manifest.parse(await response.json()).version : undefined;
}

export const installerUrl = (installer: string) =>
  `${repository}/releases/latest/download/${installer}`;

export function DownloadLink() {
  const [version, setVersion] = useState<string>();
  useEffect(() => {
    async function showVersion() {
      setVersion(await latestVersion());
    }
    void showVersion();
  }, []);

  return (
    <a href={installerUrl("huss-setup.exe")} className="download">
      <span>Download Macro</span>
      <small>{version && `v${version}`}</small>
    </a>
  );
}
