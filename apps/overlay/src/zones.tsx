import { cn } from "cn";
import { Fold } from "./fold";

const pictures = import.meta.glob<string>("./zones/*.webp", {
  eager: true,
  import: "default",
});

function picture(zone: string) {
  return pictures[`./zones/${zone.toLowerCase().replaceAll(" ", "-")}.webp`];
}

export function Picture({ zone, className }: { zone: string; className: string }) {
  const source = picture(zone);
  return source === undefined ? null : (
    <img alt="" src={source} className={cn("max-w-none shrink-0", className)} draggable={false} />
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
  const hasPictures = zones.some((zone) => picture(zone) !== undefined);
  return (
    <Fold open={open} isClickable>
      <fieldset
        className={cn(
          "relative grid min-w-0 gap-1.5 pt-2",
          hasPictures ? "grid-cols-5" : "grid-cols-3",
        )}
      >
        <legend className="sr-only">{label}</legend>
        {zones.map((zone, index) => (
          <label
            key={zone}
            className={cn(
              "flex min-w-0 cursor-pointer flex-col items-center gap-0.5 rounded-[10px] text-xs whitespace-nowrap text-muted-foreground transition-[color,background-color,scale] duration-150 ease-out hover:bg-muted active:scale-[0.97] motion-reduce:active:scale-100 hover:text-foreground has-checked:bg-secondary has-checked:text-foreground has-checked:inset-ring has-checked:inset-ring-input has-focus-visible:outline-2 has-focus-visible:-outline-offset-2 has-focus-visible:outline-ring",
              hasPictures ? "pt-1.5 pb-2 text-[12px]/[18px] tracking-tight" : "py-2.5",
            )}
          >
            <input
              type="radio"
              name={name}
              className="sr-only"
              checked={index === chosen}
              readOnly
              onClick={() => onChoose(index)}
            />
            <Picture zone={zone} className="size-15" />
            {zone}
          </label>
        ))}
      </fieldset>
    </Fold>
  );
}
