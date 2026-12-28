import "./index.css";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createRoot } from "react-dom/client";
import type { Snapshot } from "./model";
import { Overlay } from "./overlay";

function fit() {
  void invoke("fit", { scale: devicePixelRatio });
}

function fitOnNextScale() {
  matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener(
    "change",
    () => {
      fit();
      fitOnNextScale();
    },
    { once: true },
  );
}

void document.fonts.load('13px "Cal Sans"');

const container = document.querySelector("#root");
if (!container) throw new Error("index.html has no #root element");
const root = createRoot(container);

if (import.meta.env.DEV && new URLSearchParams(location.search).has("data")) {
  const { Preview } = await import("./preview");
  root.render(<Preview />);
} else {
  addEventListener("resize", fit);
  fitOnNextScale();
  fit();
  const version = await getVersion();
  await listen<boolean>("pointer", (event) => {
    document.documentElement.toggleAttribute("data-pointer-away", !event.payload);
  });
  let received = false;
  await listen<Snapshot>("snapshot", (event) => {
    received = true;
    root.render(<Overlay snapshot={event.payload} version={version} />);
  });
  const initial = await invoke<Snapshot | null>("snapshot");
  if (initial && !received) root.render(<Overlay snapshot={initial} version={version} />);
}
