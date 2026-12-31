import { cn } from "cn";
import type { ComponentProps } from "react";

export function Kbd({ className, ...props }: ComponentProps<"kbd">) {
  return (
    <kbd
      data-slot="kbd"
      className={cn(
        "max-w-[130px] min-w-[34px] shrink-0 rounded-[7px] px-2 py-[3px] text-center font-sans text-xs/[18px] font-medium text-muted-foreground inset-ring inset-ring-input",
        className,
      )}
      {...props}
    />
  );
}
