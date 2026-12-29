import { useState } from "react";

interface Swap<T> {
  readonly value: T | undefined;
  readonly last: T | undefined;
  readonly turn: number;
  readonly isGone: boolean;
}

// The value stays when nothing new comes, so that its place can close around it.
export function useSwap<T>(value: T | undefined, isSame: (one: T, other: T) => boolean): Swap<T> {
  const [shown, setShown] = useState<Swap<T>>({
    value,
    last: undefined,
    turn: 0,
    isGone: value === undefined,
  });
  if (value === undefined) {
    if (!shown.isGone) setShown({ ...shown, last: undefined, isGone: true });
  } else if (shown.isGone || shown.value === undefined || !isSame(shown.value, value)) {
    const last = shown.isGone ? undefined : shown.value;
    setShown({ value, last, turn: shown.turn + 1, isGone: false });
  }
  return shown;
}
