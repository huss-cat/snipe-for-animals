# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = [
#   "brotli",
#   "fonttools",
#   "numpy",
#   "onnx",
#   "opencv-python-headless",
#   "pillow",
#   "torch",
#   "torchvision",
#   "ultralytics",
# ]
#
# [tool.uv.sources]
# torch = { index = "pytorch" }
# torchvision = { index = "pytorch" }
#
# [[tool.uv.index]]
# name = "pytorch"
# url = "https://download.pytorch.org/whl/cu130"
# explicit = true
# ///
"""Trains the YOLO model that finds and names every animal in the scope.

usage: uv run tools/animals/train.py <training folder> [scenes] [epochs]

Puts cutouts on empty zones, so the box of every animal is known exactly. Reads <training
folder>/cutouts/<animal>/*.png, backgrounds/*.png and things/*.png, like snowflakes and crystals that
get no box, keeps its scenes and runs in <training folder>/work, and writes
crates/huss-bot/model/animals.onnx with the animals' names in it.
"""

import random
import re
import shutil
import sys
from multiprocessing import Pool
from pathlib import Path

import cv2
import numpy as np
import onnx
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from PIL import Image, ImageDraw, ImageFont
from ultralytics import YOLO

ROOT = Path(__file__).resolve().parents[2]
MODEL = ROOT / "crates/huss-bot/model/animals.onnx"
ANIMALS = ROOT / "crates/huss-notifier/src/animals.rs"
FONT = "node_modules/@fontsource-variable/fredoka/files/fredoka-latin-wght-normal.woff2"
# These four have to match crates/huss-bot/src/scope/animals.rs.
WINDOW = 864
TOP = 270
WIDTH = 736
TALL = 384
LEFT = (WINDOW - WIDTH) // 2
SCENES = 22000
EPOCHS = 30
# Windows 10 runs no newer format.
OPSET = 9
HORIZON = 300
# Where an animal stood whose cutout doesn't say it, like one from the Animal Index.
USUAL_FEET = 470
# The word keeps its size in pixels, so it is bigger in a small window and smaller in a large one.
WORD_SIZES = [28, 28, 28, 34, 18]
LEAST_SEEN = 0.35
COLORS = {
    "COMMON": (255, 255, 255),
    "UNCOMMON": (140, 230, 130),
    "RARE": (120, 180, 255),
    "EPIC": (160, 110, 250),
    "LEGENDARY": (255, 170, 40),
    "MYTHIC": (230, 50, 50),
    "SECRET": (130, 130, 140),
    "ANCIENT": (190, 140, 90),
    "DIVINE": (255, 150, 220),
    "ETHEREAL": (210, 170, 255),
    "COSMIC": (150, 90, 255),
    "ETERNAL": (255, 240, 150),
    "ASCENDED": (255, 255, 200),
    "INFINITE": (255, 80, 80),
}

source = {}


def known_animals():
    rows = re.findall(
        r'animal\(\s*"([^"]+)",\s*"([^"]+)",\s*"([^"]+)"', ANIMALS.read_text("utf-8")
    )
    return {name: (zone, rarity) for name, zone, rarity in rows}


def names_in(training):
    return sorted(path.name for path in (training / "cutouts").iterdir() if path.is_dir())


def feet_in(name):
    feet = re.search(r"-y(\d+)$", name)
    return int(feet[1]) if feet else USUAL_FEET


def write_font(path):
    fonts = [ROOT / FONT, *(ROOT / "node_modules/.bun").glob(f"@fontsource-variable+fredoka*/{FONT}")]
    font = TTFont(next(font for font in fonts if font.exists()))
    font.flavor = None
    axes = {axis.axisTag: axis.defaultValue for axis in font["fvar"].axes} | {"wght": 700}
    instancer.instantiateVariableFont(font, axes).save(path)


def load(training):
    cv2.setNumThreads(1)
    source["animals"] = known_animals()
    source["zones"] = list(dict.fromkeys(zone for zone, _ in source["animals"].values()))
    source["names"] = names_in(training)
    source["cutouts"] = {
        name: [
            (cv2.imread(str(path), cv2.IMREAD_UNCHANGED), feet_in(path.stem))
            for path in sorted((training / "cutouts" / name).glob("*.png"))
        ]
        for name in source["names"]
    }
    source["backgrounds"] = [
        (path.stem.rsplit("-", 1)[1], cv2.imread(str(path)))
        for path in sorted((training / "backgrounds").glob("*.png"))
    ]
    source["things"] = [
        cv2.imread(str(path), cv2.IMREAD_UNCHANGED) for path in sorted((training / "things").glob("*.png"))
    ]
    source["font"] = str(training / "work/word.ttf")


def word(rarity, size):
    font = ImageFont.truetype(source["font"], size)
    edge = max(2, size // 8)
    wide = int(font.getlength(rarity)) + 2 * edge + 2
    picture = Image.new("RGBA", (wide, int(size * 1.35) + 2 * edge))
    ImageDraw.Draw(picture).text(
        (edge + 1, edge), rarity, font=font, fill=COLORS[rarity], stroke_width=edge, stroke_fill="black"
    )
    return cv2.cvtColor(np.asarray(picture), cv2.COLOR_RGBA2BGRA)


def paste(picture, cutout, left, top, number=0, owners=None):
    tall, wide = cutout.shape[:2]
    first_y, last_y = max(0, top), min(picture.shape[0], top + tall)
    first_x, last_x = max(0, left), min(picture.shape[1], left + wide)
    if first_x >= last_x or first_y >= last_y:
        return
    part = cutout[first_y - top : last_y - top, first_x - left : last_x - left]
    share = part[:, :, 3:] / 255
    under = picture[first_y:last_y, first_x:last_x]
    picture[first_y:last_y, first_x:last_x] = under * (1 - share) + part[:, :, :3] * share
    if owners is not None:
        owners[first_y:last_y, first_x:last_x][part[:, :, 3] > 110] = number


def distance(feet):
    return max(feet - HORIZON, 12)


def animals_for(zone, chance):
    zones = source["zones"]
    near = [
        name
        for name in source["names"]
        if abs(zones.index(source["animals"][name][0]) - zones.index(zone)) <= 2
    ]
    for _ in range(chance.randint(6, 26)):
        name = chance.choice(near if near and chance.random() < 0.35 else source["names"])
        cutout, stood = chance.choice(source["cutouts"][name])
        feet = chance.uniform(330, 700 if chance.random() < 0.7 else 470)
        scale = distance(feet) / distance(stood) * chance.uniform(0.8, 1.2)
        scale = min(max(scale, 0.25), 2.2)
        if not 9 <= max(cutout.shape[:2]) * scale <= 330:
            continue
        way = cv2.INTER_AREA if scale < 1 else cv2.INTER_LINEAR
        cutout = cv2.resize(cutout, None, fx=scale, fy=scale, interpolation=way)
        yield feet, name, cutout[:, ::-1] if chance.random() < 0.5 else cutout


def things(chance):
    for _ in range(chance.randint(0, 6) if source["things"] else 0):
        thing = chance.choice(source["things"])
        scale = chance.uniform(0.5, 1.8)
        thing = cv2.resize(thing, None, fx=scale, fy=scale, interpolation=cv2.INTER_LINEAR)
        yield chance.uniform(300, 700), None, thing[:, ::-1] if chance.random() < 0.5 else thing


def crosshair(picture):
    middle = WINDOW // 2
    for line in (np.s_[middle - 1 : middle + 1], np.s_[:, middle - 1 : middle + 1]):
        picture[line] = picture[line] * 0.1
    for thick in (np.s_[428:436, 40:230], np.s_[428:436, 634:824], np.s_[630:, 428:436]):
        picture[thick] = 0
    cv2.circle(picture, (middle, middle), 2, (20, 20, 230), -1)


def boxes_of(owners, placed):
    """The part of each animal that shows, for every one that shows enough of itself."""
    seen = owners[TOP : TOP + TALL, LEFT : LEFT + WIDTH]
    for number, (name, size) in enumerate(placed):
        if name is None:
            continue
        down, across = np.nonzero(seen == number)
        if len(down) >= max(LEAST_SEEN * size, 45):
            yield name, across.min(), down.min(), across.max() + 1, down.max() + 1


def compose(job):
    seed, folder = job
    chance = random.Random(seed)
    zone, background = chance.choice(source["backgrounds"])
    picture = cv2.resize(background, (WINDOW, WINDOW)).copy()
    owners = np.full((WINDOW, WINDOW), -1, np.int16)
    placed = []
    # The nearest ones are in front.
    standing = [*animals_for(zone, chance), *things(chance)]
    for feet, name, cutout in sorted(standing, key=lambda one: one[0]):
        tall, wide = cutout.shape[:2]
        left = int(chance.uniform(80, WINDOW - 80) - wide / 2)
        paste(picture, cutout, left, int(feet) - tall, len(placed), owners)
        placed.append((name, max(1, int((cutout[:, :, 3] > 110).sum()))))
    boxes = list(boxes_of(owners, placed))
    if boxes and chance.random() < 0.85:
        name, left, top, right, _ = chance.choice(boxes)
        # Sometimes the wrong word, so that the model learns the animal and not the word.
        rarity = source["animals"][name][1]
        if chance.random() < 0.4:
            rarity = chance.choice(list(COLORS))
        label = word(rarity, chance.choice(WORD_SIZES))
        across = LEFT + (left + right) // 2 - label.shape[1] // 2 + chance.randint(-8, 8)
        paste(picture, label, across, TOP + top - label.shape[0] // 2 + chance.randint(-30, 12))
    crosshair(picture)
    picture = picture[TOP : TOP + TALL, LEFT : LEFT + WIDTH]
    scale = chance.choice([1, 1, 1, 0.72, 0.85])
    if scale < 1:
        small = cv2.resize(picture, None, fx=scale, fy=scale, interpolation=cv2.INTER_AREA)
        picture = cv2.resize(small, (WIDTH, TALL), interpolation=cv2.INTER_LINEAR)
    light = picture.astype(np.float32) * chance.uniform(0.88, 1.1) + chance.uniform(-8, 8)
    picture = np.clip(light, 0, 255).astype(np.uint8)
    lines = [
        f"{source['names'].index(name)} {(left + right) / 2 / WIDTH:.5f} {(top + bottom) / 2 / TALL:.5f}"
        f" {(right - left) / WIDTH:.5f} {(bottom - top) / TALL:.5f}"
        for name, left, top, right, bottom in boxes
    ]
    cv2.imwrite(str(folder / "images" / f"{seed}.jpg"), picture, [cv2.IMWRITE_JPEG_QUALITY, 93])
    (folder / "labels" / f"{seed}.txt").write_text("\n".join(lines))


def make_scenes(training, count):
    work = training / "work"
    shutil.rmtree(work, ignore_errors=True)
    for part in ("train", "val"):
        for kind in ("images", "labels"):
            (work / part / kind).mkdir(parents=True)
    write_font(work / "word.ttf")
    jobs = [(seed, work / ("train" if seed % 25 else "val")) for seed in range(count)]
    with Pool(8, load, (training,)) as pool:
        pool.map(compose, jobs, chunksize=50)
    names = "\n".join(f'  {number}: "{name}"' for number, name in enumerate(names_in(training)))
    data = work / "data.yaml"
    data.write_text(f"path: {work.as_posix()}\ntrain: train/images\nval: val/images\nnames:\n{names}\n")
    return data


def main():
    if len(sys.argv) not in (2, 3, 4):
        sys.exit(__doc__)
    training = Path(sys.argv[1]).resolve()
    scenes, epochs = (int(sys.argv[at]) if len(sys.argv) > at else default for at, default in ((2, SCENES), (3, EPOCHS)))
    names = names_in(training)
    if strangers := [name for name in names if name not in known_animals()]:
        sys.exit(f"Not in animals.rs: {', '.join(strangers)}")
    data = make_scenes(training, scenes)
    print(f"{len(names)} animals in {scenes} scenes", flush=True)
    model = YOLO("yolo11n.pt")
    model.train(
        data=data,
        imgsz=WIDTH,
        rect=True,
        batch=64,
        epochs=epochs,
        patience=0,
        project=str(training / "work"),
        name="run",
        # The game never shows the scope tilted, mixed or in other colors.
        mosaic=0,
        scale=0.15,
        translate=0.05,
        erasing=0,
        hsv_h=0.005,
        hsv_s=0.2,
        hsv_v=0.15,
        plots=False,
    )
    exported = YOLO(training / "work/run/weights/last.pt").export(
        format="onnx", opset=OPSET, imgsz=(TALL, WIDTH), simplify=False
    )
    finished = onnx.load(exported)
    onnx.helper.set_model_props(finished, {"animals": "\n".join(names)})
    onnx.save(finished, MODEL)


if __name__ == "__main__":
    main()
