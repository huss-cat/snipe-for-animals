import { useState } from "react";
import { fixtures } from "./fixtures";
import type { Size, Snapshot } from "./model";
import { Overlay } from "./overlay";

type FixtureName = keyof typeof fixtures;

const isFixtureName = (value: string | null): value is FixtureName =>
  value !== null && value in fixtures;

const isSize = (value: string | null): value is Size =>
  value === "small" || value === "medium" || value === "large";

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
  const fixture: Snapshot = fixtures[name];
  const snapshot = isSize(size) ? { ...fixture, settings: { ...fixture.settings, size } } : fixture;
  return (
    <>
      <Overlay snapshot={snapshot} version="0.1.0" />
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
