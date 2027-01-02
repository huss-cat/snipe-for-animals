"""Scores a model the way Huss reads it: the `recognize` example names the animal under the rarity word
in each real catch that `soak samples=<folder>` kept."""

import re
import subprocess
from pathlib import Path

from suite.model import ROOT

WRONG = re.compile(r"^(.+\.png): (.+)$")


def score(onnx, pictures):
    command = ["cargo", "run", "--release", "-q", "-p", "huss-bot", "--example", "recognize"]
    done = subprocess.run(
        [*command, "--", str(pictures), f"model={onnx}"], cwd=ROOT, capture_output=True, text=True, check=True
    )
    guesses = {}
    for line in done.stdout.splitlines():
        if found := WRONG.match(line):
            guesses[Path(found[1]).relative_to(pictures).as_posix()] = found[2]
    animals = {}
    for picture in sorted(pictures.glob("*/*.png")):
        name = picture.parent.name
        right, total = animals.get(name, (0, 0))
        wrong = picture.relative_to(pictures).as_posix() in guesses
        animals[name] = (right + (not wrong), total + 1)
    total = sum(count for _, count in animals.values())
    right = sum(count for count, _ in animals.values())
    missed = {name: f"{found} of {count}" for name, (found, count) in animals.items() if found < count}
    summary = "\n".join(
        [
            done.stdout.split("\n\n", 1)[-1].rstrip(),
            "animals named wrong at least once:",
            *(f"  {name}: {line} right" for name, line in missed.items()),
        ]
    )
    return {"score": {"right": right, "pictures": total, "missed": missed}, "guesses": guesses, "summary": summary}
