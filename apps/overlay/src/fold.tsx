import type { ReactNode } from "react";

export function Fold({
  open,
  isClickable = false,
  children,
}: {
  open: boolean;
  isClickable?: boolean;
  children: ReactNode;
}) {
  return (
    <div
      className="grid grid-rows-[0fr] opacity-0 transition-[grid-template-rows,opacity] duration-150 ease-out data-open:grid-rows-[1fr] data-open:opacity-100 data-open:duration-200 motion-reduce:transition-none"
      data-open={open || undefined}
      data-clickable={(isClickable && open) || undefined}
      inert={!open}
    >
      <div className="min-h-0 overflow-hidden">{children}</div>
    </div>
  );
}
