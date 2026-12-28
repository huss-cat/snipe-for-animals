import { ChevronDownIcon } from "./icons";

const pictures = import.meta.glob<string>("./zones/*.webp", {
  eager: true,
  import: "default",
});

function picture(zone: string) {
  return pictures[`./zones/${zone.toLowerCase().replaceAll(" ", "-")}.webp`];
}

export function Picture({ zone, named = false }: { zone: string; named?: boolean }) {
  const source = picture(zone);
  return source === undefined ? null : (
    <img alt={named ? zone : ""} src={source} draggable={false} />
  );
}

export function ZoneChip({
  zone,
  open,
  onToggle,
}: {
  zone: string;
  open: boolean;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      className="value zone-chip"
      aria-expanded={open}
      data-clickable
      onClick={onToggle}
    >
      <span aria-hidden>{zone}</span>
      <Picture zone={zone} named />
      <ChevronDownIcon />
    </button>
  );
}

export function ZoneGrid({
  name,
  label,
  zones,
  chosen,
  open,
  onChoose,
}: {
  name: string;
  label: string;
  zones: readonly string[];
  chosen: number;
  open: boolean;
  onChoose: (choice: number) => void;
}) {
  return (
    <div
      className="fold"
      data-open={open || undefined}
      data-clickable={open || undefined}
      inert={!open}
    >
      <div>
        <fieldset className="zones" data-plain={!zones.some((zone) => picture(zone)) || undefined}>
          <legend className="sr-only">{label}</legend>
          {zones.map((zone, index) => (
            <label key={zone} className="zone">
              <input
                type="radio"
                name={name}
                className="sr-only"
                checked={index === chosen}
                readOnly
                onClick={() => onChoose(index)}
              />
              <Picture zone={zone} />
              {zone}
            </label>
          ))}
        </fieldset>
      </div>
    </div>
  );
}
