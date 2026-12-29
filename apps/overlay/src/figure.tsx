import { useState } from "react";
import { formatCount, type StatCard } from "./model";
import { useSwap } from "./swap";

function Digit({ digit }: { digit: string }) {
  const shown = useSwap(digit, Object.is);
  return (
    <span className="digit">
      {shown.last !== undefined && (
        <span key={`last-${shown.turn}`} className="last">
          {shown.last}
        </span>
      )}
      <span key={shown.turn} className={shown.turn > 0 ? "next" : undefined}>
        {shown.value}
      </span>
    </span>
  );
}

export function Figure({ card }: { card: StatCard }) {
  const { amount, value, showsGain } = card;
  const [shown, setShown] = useState({ amount, before: amount });
  if (shown.amount !== amount) setShown({ amount, before: shown.amount });
  const gain = shown.amount - shown.before;
  return (
    <dd className="figure" data-down={gain < 0 || undefined} data-gain={showsGain || undefined}>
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
      {showsGain && gain > 0 && (
        <span key={shown.amount} className="gain" aria-hidden>
          +{formatCount(gain)}
        </span>
      )}
    </dd>
  );
}
