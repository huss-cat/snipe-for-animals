import { createFileRoute } from "@tanstack/react-router";
import { Cat } from "../cat";
import { DiscordLink } from "../discord-link";
import { DownloadLink } from "../download-link";

const SLOGAN = "Everybody catches animals manually, except me!";

function Home() {
  return (
    <main>
      <div className="hero">
        <Cat />
        <h1>{SLOGAN}</h1>
        <div className="downloads">
          <DownloadLink installer="huss-setup.exe" manifest="latest.json" label="Download Macro" />
          <DownloadLink
            installer="huss-notifier-setup.exe"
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

export const Route = createFileRoute("/")({
  head: () => ({
    meta: [
      { title: "Huss | Snipe For Animals macro and rare spawn notifier" },
      { name: "description", content: SLOGAN },
      { property: "og:url", content: "https://huss.cat/" },
      { property: "og:title", content: "Snipe For Animals macro and rare spawn notifier" },
      { property: "og:description", content: SLOGAN },
      { property: "og:image", content: "https://huss.cat/og.png" },
      { property: "og:image:type", content: "image/png" },
      { property: "og:image:width", content: "1200" },
      { property: "og:image:height", content: "630" },
      {
        property: "og:image:alt",
        content: `A shouting orange cat, with the words HUSS! and ${SLOGAN}`,
      },
    ],
    links: [
      { rel: "canonical", href: "https://huss.cat/" },
      { rel: "preload", href: "/icon.png", as: "image" },
    ],
  }),
  component: Home,
});
