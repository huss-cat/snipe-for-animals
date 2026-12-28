import fredoka from "@fontsource-variable/fredoka/files/fredoka-latin-wght-normal.woff2?url";
import { createRootRoute, HeadContent, Scripts } from "@tanstack/react-router";
import type { ReactNode } from "react";
import styles from "../index.css?url";

const site = {
  "@context": "https://schema.org",
  "@type": "WebSite",
  name: "Huss",
  url: "https://huss.cat/",
};

function Document({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <head>
        <HeadContent />
      </head>
      <body>
        {children}
        <Scripts />
      </body>
    </html>
  );
}

export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1" },
      { name: "color-scheme", content: "dark" },
      { name: "theme-color", content: "#0a0a0a" },
      { name: "application-name", content: "Huss" },
      { property: "og:type", content: "website" },
      { property: "og:site_name", content: "Huss" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
    links: [
      { rel: "stylesheet", href: styles },
      { rel: "preload", href: fredoka, as: "font", type: "font/woff2", crossOrigin: "anonymous" },
      { rel: "icon", href: "/favicon.ico", sizes: "any" },
      { rel: "apple-touch-icon", href: "/icon.png" },
    ],
    scripts: [{ type: "application/ld+json", children: JSON.stringify(site) }],
  }),
  shellComponent: Document,
});
