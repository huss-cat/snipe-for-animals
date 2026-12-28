import { type MouseEvent, useEffect, useRef, useState } from "react";

const SOUNDS = ["/huss-1.mp3", "/huss-2.mp3", "/huss-3.mp3"];

const spots = ["right", "upper-left", "upper-right", "left"];

function playHuss(sounds: HTMLAudioElement[]) {
  void sounds[Math.floor(Math.random() * sounds.length)]?.play();
}

function hop(event: MouseEvent<HTMLButtonElement>) {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  event.currentTarget
    .querySelector("img")
    ?.animate(
      [
        { transform: "scale(1.03, 0.94)" },
        { transform: "scale(0.98, 1.05)", offset: 0.35 },
        { transform: "none" },
      ],
      { duration: 320, easing: "ease-out" },
    );
}

export function Cat() {
  const [shouts, setShouts] = useState(0);
  const sounds = useRef<HTMLAudioElement[]>([]);
  useEffect(() => {
    sounds.current = SOUNDS.map((source) => new Audio(source));
  }, []);

  return (
    <button
      type="button"
      className="cat"
      aria-label="Huss"
      onClick={(event) => {
        if (sounds.current.some((sound) => !sound.paused)) return;
        playHuss(sounds.current);
        hop(event);
        setShouts(shouts + 1);
      }}
    >
      <img src="/icon.png" alt="" width={104} height={104} draggable={false} />
      {shouts > 0 && (
        <span key={shouts} data-spot={spots[(shouts - 1) % spots.length]} aria-hidden>
          HUSS!
        </span>
      )}
    </button>
  );
}
