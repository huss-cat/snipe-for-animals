import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { object, string } from "zod/mini";
import { Cat } from "./cat";
import { DiscordLink } from "./discord-link";
import "./index.css";

const Manifest = object({ version: string() });

async function latestVersion(manifest: string) {
  const response = await fetch(`/updates/${manifest}`);
  return response.ok ? Manifest.parse(await response.json()).version : undefined;
}

function DownloadLink({
  href,
  manifest,
  label,
}: {
  href: string;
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
    <a href={href} className="download">
      <span>{label}</span>
      <small>{version && `v${version}`}</small>
    </a>
  );
}

function Page() {
  return (
    <main>
      <div className="hero">
        <Cat />
        <h1>Everybody catches animals manually, except me!</h1>
        <div className="downloads">
          <DownloadLink href="/installer" manifest="latest.json" label="Download Macro" />
          <DownloadLink
            href="/installer/notifier"
            manifest="notifier-latest.json"
            label="Download Notifier"
          />
          <DiscordLink />
        </div>
      </div>
      <footer>Windows 10 and 11</footer>
    </main>
  );
}

const root = document.querySelector("#root");
if (root === null) throw new Error("index.html has no #root");
createRoot(root).render(
  <StrictMode>
    <Page />
  </StrictMode>,
);
