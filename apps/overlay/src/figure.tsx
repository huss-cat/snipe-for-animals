import { useState } from "react";
import type { StatCard } from "./model";
import { useSwap } from "./swap";

function Digit({ digit }: { digit: string }) {
  const shown = useSwap(digit, Object.is);
  return (
    <span className="inline-grid h-[30px] overflow-clip align-bottom *:[grid-area:1/1]">
      {shown.last !== undefined && (
        <span
          key={`last-${shown.turn}`}
          className="animate-digit-out opacity-0 motion-reduce:animate-none"
        >
          {shown.last}
        </span>
      )}
      <span
        key={shown.turn}
        className={
          shown.turn > 0
            ? "animate-digit-in group-not-data-down/figure:animate-digit-gain motion-reduce:animate-none!"
            : undefined
        }
      >
        {shown.value}
      </span>
    </span>
  );
}

function Count({ amount, value }: { amount: number; value: string }) {
  const [shown, setShown] = useState({ amount, before: amount });
  if (shown.amount !== amount) setShown({ amount, before: shown.amount });
  return (
    <span
      className="group/figure data-down:[--from:-100%] data-down:[--to:100%]"
      data-down={shown.amount < shown.before || undefined}
    >
      <span className="sr-only">{value}</span>
      <span aria-hidden>
        {Array.from(value, (character, index) => {
          // Places count from the right, so 9 turning into 10 rolls the 9 and adds a digit.
          const place = value.length - index;
          return /\d/u.test(character) ? (
            <Digit key={place} digit={character} />
          ) : (
            <span key={place}>{character}</span>
          );
        })}
      </span>
    </span>
  );
}

export function Figure({ card: { amount, value, showsGain } }: { card: StatCard }) {
  return (
    <dd className="col-span-2 mt-1 truncate text-2xl/[30px] font-semibold text-foreground [word-spacing:0.08em] tabular-nums">
      {showsGain ? <Count amount={amount} value={value} /> : value}
    </dd>
  );
}
