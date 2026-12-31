import { invoke } from "@tauri-apps/api/core";
import { cn } from "cn";
import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Card } from "./card";
import { type Snapshot, statsFeature, statsKey } from "./model";
import { Settings } from "./settings";

const viewNames = ["card", "settings"] as const;

type View = (typeof viewNames)[number];

interface Views {
  readonly current: View;
  readonly leaving?: View;
  readonly fromHeight?: number;
}

const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;
const easeOut = "cubic-bezier(0.23, 1, 0.32, 1)";
const LEAVE_MS = 110;
const RESIZE_MS = { card: 180, settings: 240 } satisfies Record<View, number>;

function visibleArea(element: HTMLElement, panel: HTMLElement) {
  const frames = [element.closest("[data-view]") ?? panel, panel].map((frame) =>
    frame.getBoundingClientRect(),
  );
  const box = element.getBoundingClientRect();
  const left = Math.max(box.left, ...frames.map((frame) => frame.left));
  const top = Math.max(box.top, ...frames.map((frame) => frame.top));
  const right = Math.min(box.right, ...frames.map((frame) => frame.right));
  const bottom = Math.min(box.bottom, ...frames.map((frame) => frame.bottom));
  return { x: left, y: top, width: right - left, height: bottom - top };
}

export function clickableAreas(panel: HTMLElement) {
  const self = panel.dataset.clickable === undefined ? [] : [panel];
  return [...panel.querySelectorAll<HTMLElement>("[data-clickable]"), ...self]
    .filter((element) => !element.closest("[data-leaving]"))
    .map((element) => visibleArea(element, panel))
    .filter((area) => area.width > 0 && area.height > 0);
}

function useClickableAreas(panel: RefObject<HTMLDivElement | null>) {
  const reported = useRef("");
  useLayoutEffect(() => {
    const root = panel.current;
    if (!root) return;
    const report = () => {
      const areas = clickableAreas(root);
      const key = JSON.stringify(areas);
      if (key === reported.current) return;
      reported.current = key;
      void invoke("clickable", { areas });
    };
    const reportNowAndWhenStill = () => {
      report();
      for (const animation of root.getAnimations({ subtree: true })) {
        animation.addEventListener("finish", report, { once: true });
      }
    };
    reportNowAndWhenStill();
    const observer = new ResizeObserver(report);
    observer.observe(root);
    for (const element of root.querySelectorAll("[data-clickable]")) observer.observe(element);
    root.addEventListener("scroll", report, { capture: true });
    root.addEventListener("transitionend", reportNowAndWhenStill);
    return () => {
      observer.disconnect();
      root.removeEventListener("scroll", report, { capture: true });
      root.removeEventListener("transitionend", reportNowAndWhenStill);
    };
  });
}

function useViews(view: View, panel: RefObject<HTMLDivElement | null>) {
  const [views, setViews] = useState<Views>({ current: view });
  const resize = useRef<Animation>(undefined);
  if (views.current !== view) {
    setViews({ current: view, leaving: views.current, fromHeight: panel.current?.offsetHeight });
  }
  useLayoutEffect(() => {
    const entering = panel.current?.querySelector<HTMLElement>("[data-view]:not([data-leaving])");
    if (views.leaving === undefined || !entering) return;
    resize.current?.cancel();
    if (reducedMotion || views.fromHeight === undefined) return;
    resize.current = panel.current?.animate(
      [{ height: `${views.fromHeight}px` }, { height: `${entering.offsetHeight}px` }],
      { duration: RESIZE_MS[views.current], easing: easeOut },
    );
  }, [views, panel]);
  useEffect(() => {
    if (views.leaving === undefined) return;
    const timer = setTimeout(() => setViews({ current: views.current }), LEAVE_MS);
    return () => clearTimeout(timer);
  }, [views]);
  return views;
}

export function Overlay({ snapshot, version }: { snapshot: Snapshot; version: string }) {
  const lastStats = useRef<string>(undefined);
  const focus = statsFeature(snapshot, lastStats.current);
  if (focus?.stats) lastStats.current = focus.id;
  const view: View = snapshot.settings.open === "settings" ? "settings" : "card";
  const panel = useRef<HTMLDivElement>(null);
  const views = useViews(view, panel);
  useClickableAreas(panel);
  const render = (name: View) =>
    name === "settings" ? (
      <Settings snapshot={snapshot} />
    ) : (
      <Card
        snapshot={snapshot}
        stats={focus?.stats ?? null}
        statsKey={focus && statsKey(focus)}
        version={version}
      />
    );
  return (
    <div
      ref={panel}
      className="relative w-[420px] overflow-hidden rounded-[22px] bg-background text-base font-normal text-foreground antialiased shadow-panel inset-ring inset-ring-border select-none [--zoom:1] [zoom:var(--zoom)] data-[size=large]:[--zoom:1.15] data-[size=small]:[--zoom:0.86]"
      data-size={snapshot.settings.size}
      data-clickable={view === "settings" || undefined}
    >
      {viewNames
        .filter((name) => name === views.current || name === views.leaving)
        .map((name) => {
          const leaving = name !== views.current;
          return (
            <div
              key={name}
              data-view={name}
              data-leaving={leaving || undefined}
              className={cn(
                "max-h-[calc((100vh-40px)/var(--zoom))] overflow-y-auto p-2.5 [scrollbar-color:var(--color-input)_transparent] [scrollbar-width:thin] transition-[opacity,filter] duration-160 ease-out motion-reduce:transition-[opacity] motion-safe:starting:blur-[2px] starting:opacity-0",
                leaving &&
                  "pointer-events-none absolute inset-x-0 top-0 opacity-0 duration-100 motion-safe:blur-[2px]",
              )}
              inert={leaving}
            >
              {render(name)}
            </div>
          );
        })}
    </div>
  );
}
