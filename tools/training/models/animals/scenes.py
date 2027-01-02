"""Puts cutouts of animals on empty zones, so that the box of every animal is known exactly, and adds
real pictures of the game whose every animal has a box.

Reads <data>/cutouts/<animal>/*.png, backgrounds/*.png, things/*.png, like snowflakes and crystals
that get no box, and real/<recording>/labels.json. `val` holds only real pictures, of recordings that
nothing else uses.
"""

import json
import random
import re
from dataclasses import dataclass
from multiprocessing import Pool
from pathlib import Path

import cv2
import numpy as np
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from PIL import Image, ImageDraw, ImageFont

from suite.model import ROOT

ANIMALS = ROOT / "crates/huss-notifier/src/animals.rs"
FONT = "node_modules/@fontsource-variable/fredoka/files/fredoka-latin-wght-normal.woff2"
# Every other size here is in pixels of a window this high. These four have to match
# crates/huss-bot/src/scope/animals.rs for a model of this input size.
WINDOW = 864
TOP = 270
WIDTH = 736
TALL = 384
HORIZON = 300
# Where an animal stood whose cutout doesn't say it, like one from the Animal Index.
USUAL_FEET = 470
# The word keeps its size in pixels, so it is bigger in a small window and smaller in a large one.
WORD_SIZES = [28, 28, 28, 34, 18]
LEAST_SEEN = 0.35
EMPTY_SHARE = 0.05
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


@dataclass(frozen=True)
class View:
    """The part of the scope that the model sees, in a window as high as its input needs."""

    window: int
    top: int
    wide: int
    tall: int

    @classmethod
    def of(cls, model):
        if model.tall % 32 or model.wide % 32 or model.wide * TALL < WIDTH * model.tall:
            raise SystemExit(f"{model.wide}x{model.tall} is no input that shows the scope like {WIDTH}x{TALL}")
        return cls(round(WINDOW * model.tall / TALL), round(TOP * model.tall / TALL), model.wide, model.tall)

    @property
    def scale(self):
        return self.window / WINDOW

    @property
    def left(self):
        return (self.window - self.wide) // 2


def known_animals():
    rows = re.findall(r'animal\(\s*"([^"]+)",\s*"([^"]+)",\s*"([^"]+)"', ANIMALS.read_text("utf-8"))
    return {name: (zone, rarity) for name, zone, rarity in rows}


def names_in(data):
    names = sorted(path.name for path in (data / "cutouts").iterdir() if path.is_dir())
    if strangers := [name for name in names if name not in known_animals()]:
        raise SystemExit(f"Not in animals.rs: {', '.join(strangers)}")
    return names


def stood_in(name):
    """Where the feet were in a window 864 high, and how high the window was that the cutout was cut from."""
    found = re.search(r"-y(\d+)(?:-h(\d+))?$", name)
    if not found:
        return USUAL_FEET, WINDOW
    return int(found[1]), int(found[2] or WINDOW)


def real_pictures(folder):
    """Each picture of real/<recording>/labels.json, with the name and box of every animal in it."""
    for labels in sorted(folder.rglob("labels.json")):
        recording = labels.parent.relative_to(folder).as_posix().replace("/", "-")
        for picture, animals in json.loads(labels.read_text("utf-8")).items():
            yield labels.parent / picture, f"{recording}-{Path(picture).stem}", animals


def write_font(path):
    fonts = [ROOT / FONT, *(ROOT / "node_modules/.bun").glob(f"@fontsource-variable+fredoka*/{FONT}")]
    font = TTFont(next(font for font in fonts if font.exists()))
    font.flavor = None
    axes = {axis.axisTag: axis.defaultValue for axis in font["fvar"].axes} | {"wght": 700}
    instancer.instantiateVariableFont(font, axes).save(path)


def load(data, font, view):
    cv2.setNumThreads(1)
    source["view"] = view
    source["animals"] = known_animals()
    source["zones"] = list(dict.fromkeys(zone for zone, _ in source["animals"].values()))
    source["names"] = names_in(data)
    cutouts = {
        name: [
            (cv2.imread(str(path), cv2.IMREAD_UNCHANGED), *stood_in(path.stem))
            for path in sorted((data / "cutouts" / name).glob("*.png"))
        ]
        for name in source["names"]
    }
    source["cutouts"] = {name: found for name, found in cutouts.items() if found}
    source["shown"] = list(source["cutouts"])
    source["backgrounds"] = [
        (path.stem.rsplit("-", 1)[1], cv2.imread(str(path)))
        for path in sorted((data / "backgrounds").glob("*.png"))
    ]
    source["things"] = [
        cv2.imread(str(path), cv2.IMREAD_UNCHANGED) for path in sorted((data / "things").glob("*.png"))
    ]
    source["font"] = str(font)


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
    window = source["view"].window
    scale_of_view = source["view"].scale
    near = [
        name for name in source["shown"] if abs(zones.index(source["animals"][name][0]) - zones.index(zone)) <= 2
    ]
    for _ in range(chance.randint(6, 26)):
        name = chance.choice(near if near and chance.random() < 0.35 else source["shown"])
        cutout, stood, height = chance.choice(source["cutouts"][name])
        feet = chance.uniform(330, 700 if chance.random() < 0.7 else 470)
        scale = distance(feet) / distance(stood) * chance.uniform(0.8, 1.2)
        scale = min(max(scale, 0.25), 2.2) * window / height
        if not 9 * scale_of_view <= max(cutout.shape[:2]) * scale <= 330 * scale_of_view:
            continue
        way = cv2.INTER_AREA if scale < 1 else cv2.INTER_LINEAR
        cutout = cv2.resize(cutout, None, fx=scale, fy=scale, interpolation=way)
        yield feet, name, cutout[:, ::-1] if chance.random() < 0.5 else cutout


def things(chance, least):
    for _ in range(chance.randint(least, 6) if source["things"] else 0):
        thing = chance.choice(source["things"])
        scale = chance.uniform(0.5, 1.8) * source["view"].scale
        thing = cv2.resize(thing, None, fx=scale, fy=scale, interpolation=cv2.INTER_LINEAR)
        yield chance.uniform(300, 700), None, thing[:, ::-1] if chance.random() < 0.5 else thing


def crosshair(picture):
    scale = source["view"].scale

    def at(first, last):
        return slice(round(first * scale), round(last * scale))

    middle = WINDOW // 2
    for line in (np.s_[at(middle - 1, middle + 1)], np.s_[:, at(middle - 1, middle + 1)]):
        picture[line] = picture[line] * 0.1
    for thick in ((at(428, 436), at(40, 230)), (at(428, 436), at(634, 824)), (at(630, WINDOW), at(428, 436))):
        picture[thick] = 0
    cv2.circle(picture, (picture.shape[1] // 2,) * 2, round(2 * scale), (20, 20, 230), -1)


def boxes_of(owners, placed):
    """The part of each animal that shows, for every one that shows enough of itself."""
    view = source["view"]
    seen = owners[view.top : view.top + view.tall, view.left : view.left + view.wide]
    for number, (name, size) in enumerate(placed):
        if name is None:
            continue
        down, across = np.nonzero(seen == number)
        if len(down) >= max(LEAST_SEEN * size, 45 * view.scale**2):
            yield name, across.min(), down.min(), across.max() + 1, down.max() + 1


def write(folder, name, picture, boxes):
    view = source["view"]
    lines = [
        f"{source['names'].index(animal)} {(left + right) / 2 / view.wide:.5f} {(top + bottom) / 2 / view.tall:.5f}"
        f" {(right - left) / view.wide:.5f} {(bottom - top) / view.tall:.5f}"
        for animal, left, top, right, bottom in boxes
    ]
    cv2.imwrite(str(folder / "images" / f"{name}.jpg"), picture, [cv2.IMWRITE_JPEG_QUALITY, 93])
    (folder / "labels" / f"{name}.txt").write_text("\n".join(lines))


def compose(job):
    seed, folder = job
    view = source["view"]
    chance = random.Random(seed)
    zone, background = chance.choice(source["backgrounds"])
    picture = cv2.resize(background, (view.window, view.window)).copy()
    owners = np.full((view.window, view.window), -1, np.int16)
    placed = []
    is_empty = chance.random() < EMPTY_SHARE
    # The nearest ones are in front.
    standing = [*([] if is_empty else animals_for(zone, chance)), *things(chance, 2 if is_empty else 0)]
    for feet, name, cutout in sorted(standing, key=lambda one: one[0]):
        tall, wide = cutout.shape[:2]
        left = int(chance.uniform(80, WINDOW - 80) * view.scale - wide / 2)
        paste(picture, cutout, left, int(feet * view.scale) - tall, len(placed), owners)
        placed.append((name, max(1, int((cutout[:, :, 3] > 110).sum()))))
    boxes = list(boxes_of(owners, placed))
    if boxes and chance.random() < 0.85:
        name, left, top, right, _ = chance.choice(boxes)
        # Sometimes the wrong word, so that the model learns the animal and not the word.
        rarity = source["animals"][name][1]
        if chance.random() < 0.4:
            rarity = chance.choice(list(COLORS))
        label = word(rarity, round(chance.choice(WORD_SIZES) * view.scale))
        across = view.left + (left + right) // 2 - label.shape[1] // 2 + round(chance.randint(-8, 8) * view.scale)
        down = view.top + top - label.shape[0] // 2 + round(chance.randint(-30, 12) * view.scale)
        paste(picture, label, across, down)
    crosshair(picture)
    picture = picture[view.top : view.top + view.tall, view.left : view.left + view.wide]
    scale = chance.choice([1, 1, 1, 0.72, 0.85])
    if scale < 1:
        small = cv2.resize(picture, None, fx=scale, fy=scale, interpolation=cv2.INTER_AREA)
        picture = cv2.resize(small, (view.wide, view.tall), interpolation=cv2.INTER_LINEAR)
    light = picture.astype(np.float32) * chance.uniform(0.88, 1.1) + chance.uniform(-8, 8)
    write(folder, str(seed), np.clip(light, 0, 255).astype(np.uint8), boxes)


def real(job):
    """Cuts a square picture of the scope the way Huss does, at any window height."""
    path, name, animals, folder = job
    view = source["view"]
    picture = cv2.imread(str(path))
    side = picture.shape[0]
    scale = side / view.window
    left, top = round(side / 2 - view.wide * scale / 2), round(view.top * scale)
    wide, tall = round(view.wide * scale), round(view.tall * scale)
    padded = cv2.copyMakeBorder(picture, 0, 0, max(0, -left), max(0, -left), cv2.BORDER_CONSTANT)
    part = padded[top : top + tall, left + max(0, -left) : left + max(0, -left) + wide]
    way = cv2.INTER_AREA if scale > 1 else cv2.INTER_LINEAR
    part = cv2.resize(part, (view.wide, view.tall), interpolation=way)
    boxes = []
    for animal, *box in animals:
        first_x, first_y, last_x, last_y = ((at - corner) / scale for at, corner in zip(box, (left, top) * 2))
        inside = [max(0, first_x), max(0, first_y), min(view.wide, last_x), min(view.tall, last_y)]
        shown = max(0, inside[2] - inside[0]) * max(0, inside[3] - inside[1])
        if shown >= LEAST_SEEN * (last_x - first_x) * (last_y - first_y):
            boxes.append((animal, *inside))
    write(folder, name, part, boxes)


def make(model, data, scenes, count, val):
    view = View.of(model)
    font = scenes / "word.ttf"
    write_font(font)
    for part in ("train", "val"):
        for kind in ("images", "labels"):
            (scenes / part / kind).mkdir(parents=True)
    names = set(names_in(data))
    reals = {"train": list(real_pictures(data / "real")), "val": list(real_pictures(val))}
    if strangers := {animal for found in reals.values() for *_, animals in found for animal, *_ in animals} - names:
        raise SystemExit(f"No cutouts of: {', '.join(sorted(strangers))}")
    if not reals["val"]:
        raise SystemExit(f"No real pictures in {val}")
    with Pool(8, load, (data, font, view)) as pool:
        pool.map(compose, [(seed, scenes / "train") for seed in range(count)], chunksize=50)
        for part, found in reals.items():
            pool.map(real, [(*picture, scenes / part) for picture in found], chunksize=10)
    return {"synthetic": count, "real": len(reals["train"]), "val": len(reals["val"])}
