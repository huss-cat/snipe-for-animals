"""Turns recordings of one kind of animal into real pictures for training, and into cutouts.

usage: uv run --project tools/training python -m models.animals.real <recordings> <data folder> [animals]

Reads <recordings>/<animal>-<view>/zones/<zone>/*.png: square pictures of the scope, as high as the
game window, with only <animals> animals of one kind in the range, 3 unless given. Whatever moves is
one of them, and the folder names it. Each picture in which all of them moved, none at the
crosshair, goes to <data folder>/real/<animal>-<view> with their boxes in labels.json. Cutouts of
some go to <data folder>/cutouts/<animal>.
"""

import json
import re
import shutil
import statistics
import sys
from pathlib import Path

import cv2
import numpy as np

from models.animals import cut
from models.animals.scenes import known_animals

VIEW = re.compile(r"^(.+)-(near|middle|far)$")
# Anything much smaller than the others of its recording is snow, sparks or a bit of the floor.
LEAST_OF_USUAL = 0.5
CUTOUTS = 10
SHOWN = 6


def cut_by_crosshair(box, side):
    """The crosshair hides what is behind it, so a box that reaches it may have lost a part. The word
    over the animal under the crosshair would be taken for a part of it too."""
    band, middle = side * 0.008 + 2, side / 2
    return box[0] - band <= middle <= box[2] + band or box[1] - band <= middle <= box[3] + band


def pictures_of(folder, animals):
    """The pictures with every animal in them and clear of the crosshair, with their boxes and cutouts."""
    _, found, taken = cut.found_in(folder)
    side = cv2.imread(str(found[0][0])).shape[0]
    heights = [box[3] - box[1] for _, moved in found for _, _, box in moved]
    usual = statistics.median(heights) if heights else 0
    kept = []
    for path, moved in found:
        whole = [(cutout, feet, box) for cutout, feet, box in moved if box[3] - box[1] >= LEAST_OF_USUAL * usual]
        if len(whole) == animals and not any(cut_by_crosshair(box, side) for _, _, box in whole):
            kept.append((path, [box for _, _, box in whole], [(cutout, feet) for cutout, feet, _ in whole]))
    return kept, taken, side


def sheet(kept, into):
    """A few of the pictures with their boxes, to look at before training."""
    tiles = []
    for path, boxes, _ in kept[:: max(1, len(kept) // SHOWN)][:SHOWN]:
        picture = cv2.imread(str(path))
        for left, top, right, bottom in boxes:
            cv2.rectangle(picture, (left, top), (right, bottom), (0, 255, 255), 2)
        tiles.append(cv2.resize(picture, (480, 480), interpolation=cv2.INTER_AREA))
    tiles += [np.zeros((480, 480, 3), np.uint8)] * (-len(tiles) % 3)
    if tiles:
        cv2.imwrite(str(into), np.vstack([np.hstack(tiles[at : at + 3]) for at in range(0, len(tiles), 3)]))


def main():
    if len(sys.argv) not in (3, 4):
        sys.exit(__doc__)
    recordings, data = Path(sys.argv[1]), Path(sys.argv[2])
    animals = int(sys.argv[3]) if len(sys.argv) == 4 else 3
    known = known_animals()
    for recording in sorted(path for path in recordings.iterdir() if path.is_dir()):
        named = VIEW.match(recording.name)
        if not named or named[1] not in known:
            print(f"{recording.name}: skipped, because it is no <animal>-<view> of an animal in animals.rs")
            continue
        animal = named[1]
        for folder in sorted(path for path in (recording / "zones").iterdir() if path.is_dir()):
            kept, taken, side = pictures_of(folder, animals)
            into = data / "real" / recording.name / folder.name
            into.mkdir(parents=True, exist_ok=True)
            labels = {}
            for path, boxes, _ in kept:
                shutil.copyfile(path, into / path.name)
                labels[path.name] = [[animal, *map(int, box)] for box in boxes]
            (into / "labels.json").write_text(json.dumps(labels, indent=1), "utf-8")
            sheet(kept, data / "real" / f"{recording.name}-{folder.name}.jpg")
            whole = [(path, cutout, feet) for path, _, cutouts in kept for cutout, feet in cutouts]
            cutouts = data / "cutouts" / animal
            cutouts.mkdir(parents=True, exist_ok=True)
            for number, (path, cutout, feet) in enumerate(whole[:: max(1, len(whole) // CUTOUTS)][:CUTOUTS]):
                name = f"{recording.name}-{folder.name}-{path.stem}-{number}-y{feet}-h{side}.png"
                cv2.imwrite(str(cutouts / name), cutout)
            print(f"{recording.name} in {folder.name}: {len(kept)} of {taken} pictures, {min(len(whole), CUTOUTS)} cutouts")


if __name__ == "__main__":
    main()
