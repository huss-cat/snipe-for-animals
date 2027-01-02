"""Cuts the animals out of the pictures that `soak zones catches=0 pictures=60` took of each zone.

usage: uv run --project tools/training python tools/training/models/animals/cut.py <soak folder>/zones <data folder>

Writes every cutout to <data folder>/unsorted and each zone without its animals to
<data folder>/backgrounds. Then move the cutouts into <data folder>/cutouts/<animal>.
"""

import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import cv2
import numpy as np

MOVED = 60
SMALLEST = 90
LARGEST = 0.4
MARGIN = 3
# Names of cutouts say how far down the animal stood in a window this high, and how high the window
# was, so that training can make it as big as it is anywhere else.
WINDOW = 864
WARP = cv2.INTER_LINEAR | cv2.WARP_INVERSE_MAP
WARP_MASK = cv2.INTER_NEAREST | cv2.WARP_INVERSE_MAP


def masks(side_y, side_x):
    down, across = np.mgrid[:side_y, :side_x]
    off_x, off_y = np.abs(across - side_x / 2), np.abs(down - side_y / 2)
    radius = np.hypot(off_x, off_y)
    below_card = down > side_y * 0.27
    crosshair = (off_x < side_y * 0.008) | (off_y < side_y * 0.008)
    scope = (radius < side_y * 0.435) & below_card
    return scope.astype(np.uint8), crosshair.astype(np.uint8)


def moves(pictures, scope, crosshair):
    """How far the scope drifted between each picture and the middle one."""
    grays = [cv2.cvtColor(picture, cv2.COLOR_BGR2GRAY) for picture in pictures]
    reference = grays[len(grays) // 2]
    still = scope & (1 - crosshair)

    def move(gray):
        start = np.eye(2, 3, dtype=np.float32)
        criteria = (cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_COUNT, 60, 1e-5)
        try:
            return cv2.findTransformECC(
                reference, gray, start, cv2.MOTION_AFFINE, criteria, still, 5
            )[1]
        except cv2.error:
            return None

    with ThreadPoolExecutor(6) as pool:
        return list(pool.map(move, grays))


def changed(picture, background):
    """Compares with the neighbours too, which forgives half a pixel of drift at sharp edges."""
    picture = picture.astype(np.int16)
    least = np.full(picture.shape[:2], 999, np.int32)
    for down in (-1, 0, 1):
        for across in (-1, 0, 1):
            shifted = np.roll(background, (down, across), (0, 1))
            least = np.minimum(least, np.abs(picture - shifted).sum(2))
    return least > MOVED


def cutouts(picture, background, seen):
    """Each animal as a picture with its shape in the alpha channel, where its feet are, and its box."""
    height = picture.shape[0]
    moved = (changed(picture, background) & (seen > 0)).astype(np.uint8)
    moved = cv2.morphologyEx(moved, cv2.MORPH_OPEN, np.ones((2, 2), np.uint8))
    moved = cv2.morphologyEx(moved, cv2.MORPH_CLOSE, np.ones((7, 7), np.uint8))
    _, labels, boxes, _ = cv2.connectedComponentsWithStats(moved)
    for number, (left, top, wide, tall, area) in enumerate(boxes):
        is_animal = area >= max(SMALLEST, 0.25 * wide * tall)
        if number == 0 or not is_animal or max(wide, tall) > height * LARGEST:
            continue
        box = (left, top, left + wide, top + tall)
        top, left = max(top - MARGIN, 0), max(left - MARGIN, 0)
        part = np.s_[top : top + tall + 2 * MARGIN, left : left + wide + 2 * MARGIN]
        shape = (labels[part] == number).astype(np.uint8)
        edges, _ = cv2.findContours(shape, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
        cv2.drawContours(shape, edges, -1, 1, -1)
        feet = int(box[3] * WINDOW / height)
        yield np.dstack([picture[part], shape * 255]), feet, box


def unaligned(box, drift):
    """The box in the picture as it was taken, before it was moved onto the middle one."""
    left, top, right, bottom = box
    corners = np.array([[left, top, 1], [right, top, 1], [left, bottom, 1], [right, bottom, 1]], np.float64)
    moved = corners @ drift.astype(np.float64).T
    return (*np.floor(moved.min(0)).astype(int), *np.ceil(moved.max(0)).astype(int))


def found_in(folder):
    """The zone without its animals, and for each picture that could be aligned its path and the animals
    that moved in it, with their boxes in the picture as it was taken."""
    paths = sorted(folder.glob("*.png"))
    pictures = [cv2.imread(str(path)) for path in paths]
    size = pictures[0].shape[1::-1]
    scope, crosshair = masks(size[1], size[0])
    drifts = moves(pictures, scope, crosshair)
    aligned = [
        (path, cv2.warpAffine(picture, drift, size, flags=WARP), drift)
        for path, picture, drift in zip(paths, pictures, drifts)
        if drift is not None
    ]
    background = np.median(np.stack([picture for _, picture, _ in aligned]), 0).astype(np.uint8)
    found = []
    for path, picture, drift in aligned:
        seen = cv2.warpAffine(scope & (1 - crosshair), drift, size, flags=WARP_MASK)
        animals = [
            (cutout, feet, unaligned(box, drift))
            for cutout, feet, box in cutouts(picture, background.astype(np.int16), seen)
        ]
        found.append((path, animals))
    return background, found, len(pictures)


def cut(folder, training):
    background, found, taken = found_in(folder)
    name = f"{folder.parent.parent.name}-{folder.name}"
    cv2.imwrite(str(training / "backgrounds" / f"{name}.png"), background)
    height = background.shape[0]
    count = 0
    for _, animals in found:
        for cutout, feet, _ in animals:
            cv2.imwrite(str(training / "unsorted" / f"{name}-{count:04}-y{feet}-h{height}.png"), cutout)
            count += 1
    print(f"{folder.name}: {count} cutouts from {len(found)} of {taken} pictures")


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    zones, training = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
    for name in ("backgrounds", "unsorted"):
        (training / name).mkdir(parents=True, exist_ok=True)
    for folder in sorted(path for path in zones.iterdir() if path.is_dir()):
        cut(folder, training)


if __name__ == "__main__":
    main()
