# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy", "opencv-python-headless"]
# ///
"""Cuts the animals out of the pictures that `soak zones catches=0 pictures=60` took of each zone.

usage: uv run tools/animals/cut.py <soak folder>/zones <training folder>

Writes every cutout to <training folder>/unsorted and each zone without its animals to
<training folder>/backgrounds. Then move the cutouts into <training folder>/cutouts/<animal>.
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
# Names of cutouts say how far down the animal stood in a window this high, so that training can
# make it as big as it is anywhere else.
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
    height = picture.shape[0]
    moved = (changed(picture, background) & (seen > 0)).astype(np.uint8)
    moved = cv2.morphologyEx(moved, cv2.MORPH_OPEN, np.ones((2, 2), np.uint8))
    moved = cv2.morphologyEx(moved, cv2.MORPH_CLOSE, np.ones((7, 7), np.uint8))
    _, labels, boxes, _ = cv2.connectedComponentsWithStats(moved)
    for number, (left, top, wide, tall, area) in enumerate(boxes):
        is_animal = area >= max(SMALLEST, 0.25 * wide * tall)
        if number == 0 or not is_animal or max(wide, tall) > height * LARGEST:
            continue
        top, left = max(top - MARGIN, 0), max(left - MARGIN, 0)
        part = np.s_[top : top + tall + 2 * MARGIN, left : left + wide + 2 * MARGIN]
        shape = (labels[part] == number).astype(np.uint8)
        edges, _ = cv2.findContours(shape, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
        cv2.drawContours(shape, edges, -1, 1, -1)
        feet = int((top + tall) * WINDOW / height)
        yield np.dstack([picture[part], shape * 255]), feet


def cut(folder, training):
    pictures = [cv2.imread(str(path)) for path in sorted(folder.glob("*.png"))]
    size = pictures[0].shape[1::-1]
    scope, crosshair = masks(size[1], size[0])
    drifts = moves(pictures, scope, crosshair)
    aligned = [
        (cv2.warpAffine(picture, drift, size, flags=WARP), drift)
        for picture, drift in zip(pictures, drifts)
        if drift is not None
    ]
    background = np.median(np.stack([picture for picture, _ in aligned]), 0).astype(np.uint8)
    cv2.imwrite(
        str(training / "backgrounds" / f"{folder.parent.parent.name}-{folder.name}.png"), background
    )
    count = 0
    for picture, drift in aligned:
        seen = cv2.warpAffine(scope & (1 - crosshair), drift, size, flags=WARP_MASK)
        for cutout, feet in cutouts(picture, background.astype(np.int16), seen):
            name = f"{folder.parent.parent.name}-{folder.name}-{count:04}-y{feet}.png"
            cv2.imwrite(str(training / "unsorted" / name), cutout)
            count += 1
    print(f"{folder.name}: {count} cutouts from {len(aligned)} of {len(pictures)} pictures")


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
