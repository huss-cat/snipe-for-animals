import { useEffect, useState } from "react";
import { fixtures } from "./fixtures";
import type { Size, Snapshot } from "./model";
import { Overlay } from "./overlay";

type FixtureName = keyof typeof fixtures;

const isFixtureName = (value: string | null): value is FixtureName =>
  value !== null && value in fixtures;

const isSize = (value: string | null): value is Size =>
  value === "small" || value === "medium" || value === "large";

const COUNTED_EVERY = 4;

function useLive(isLive: boolean) {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    if (!isLive) return;
    const timer = setInterval(() => setSeconds((last) => last + 1), 1000);
    return () => clearInterval(timer);
  }, [isLive]);
  return { count: Math.floor(seconds / COUNTED_EVERY) + 7, seconds: seconds + 3590 };
}

function counting(fixture: Snapshot, { count, seconds }: { count: number; seconds: number }) {
  const features = fixture.features.map((feature) =>
    feature.stats
      ? { ...feature, stats: { ...feature.stats, count, runSeconds: seconds } }
      : feature,
  );
  return { ...fixture, features };
}

export function Preview() {
  const query = new URLSearchParams(location.search);
  const initial = query.get("data");
  const size = query.get("size");
  const [name, setName] = useState<FixtureName>(isFixtureName(initial) ? initial : "farm");
  const choose = (next: FixtureName) => {
    query.set("data", next);
    history.replaceState(null, "", `?${query.toString()}`);
    setName(next);
  };
  const isLive = query.has("live");
  const live = useLive(isLive);
  const fixture: Snapshot = isLive ? counting(fixtures[name], live) : fixtures[name];
  const snapshot = isSize(size) ? { ...fixture, settings: { ...fixture.settings, size } } : fixture;
  return (
    <>
      <Overlay snapshot={snapshot} version={name.startsWith("worst") ? "10.12.3" : "0.1.0"} />
      <div
        style={{
          position: "fixed",
          bottom: 16,
          left: 16,
          right: 16,
          display: "flex",
          flexWrap: "wrap",
          gap: 2,
          padding: 2,
          borderRadius: 8,
          background: "#e5e5e5",
          font: "12px system-ui",
        }}
      >
        {Object.keys(fixtures).map((key) => (
          <button
            key={key}
            type="button"
            onClick={() => {
              if (isFixtureName(key)) choose(key);
            }}
            style={{
              border: 0,
              borderRadius: 6,
              padding: "4px 10px",
              color: "#111",
              background: key === name ? "#fff" : "transparent",
              cursor: "pointer",
            }}
          >
            {key}
          </button>
        ))}
      </div>
    </>
  );
}
