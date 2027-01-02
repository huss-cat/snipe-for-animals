"""One command line for every model in tools/training/models.

usage:
  suite scenes <model> <data folder> <run folder> --val <real pictures> [--with <variants>] [--count N]
  suite train <model> <run folder> [--seed N] [--epochs N] [--resume]
  suite export <model> <run folder>
  suite score <model> <onnx file> <pictures> [--against <onnx file>]
  suite ship <model> <run folder>

A run folder holds everything one run makes, and run.json says how it was made. The variants, such
as `--with yolo26,input=992x512`, are chosen once with scenes, and train and export take them from
run.json.
"""

import argparse
import importlib
import os
import shutil
from pathlib import Path

from . import record
from .model import Model


def model_named(name) -> Model:
    return importlib.import_module(f"models.{name}").MODEL


def scenes(model, data, run, count, val, variants):
    data, run = data.resolve(), run.resolve()
    if run == data or data.is_relative_to(run):
        raise SystemExit("The run folder must not hold the data folder, because scenes replaces what it made there.")
    folder = run / "scenes"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    made = model.scenes(model, data, folder, count, val.resolve())
    names = model.names(data)
    listed = "\n".join(f'  {number}: "{name}"' for number, name in enumerate(names))
    (run / "data.yaml").write_text(
        f"path: {folder.as_posix()}\ntrain: train/images\nval: val/images\nnames:\n{listed}\n"
    )
    record.write(
        run,
        model=model.name,
        data=str(data),
        data_hash=record.hash_of(data),
        val=str(val.resolve()),
        val_hash=record.hash_of(val.resolve(), ["."]),
        variants=variants,
        names=names,
        scenes=made,
        scenes_made_at=record.commit(),
    )


def train(model, run, seed, epochs, resume):
    from ultralytics import YOLO
    from ultralytics import settings as ultralytics_settings

    ultralytics_settings.update({"sync": False})
    run = run.resolve()
    settings = model.settings | {"epochs": epochs, "seed": seed, "deterministic": True}
    # Ultralytics downloads its starter weights to the current folder.
    os.chdir(run)
    if resume:
        trained = YOLO(run / "train/weights/last.pt")
        trained.train(resume=True)
    else:
        shutil.rmtree(run / "train", ignore_errors=True)
        record.write(run, weights=model.weights, settings=settings, trained_at=record.commit(), versions=record.versions())
        trained = YOLO(model.weights)
        trained.train(data=run / "data.yaml", imgsz=model.wide, project=str(run), name="train", **settings)
    record.write(run, val=record.val_score(trained.trainer.validator.metrics, record.read(run)["names"]))


def export(model, run):
    from . import onnx_file

    run = run.resolve()
    names = record.read(run)["names"]
    exported = onnx_file.export(
        model, run / "train/weights/best.pt", names, run / f"{model.name}.onnx", run / "scenes/val/images"
    )
    record.write(run, exported=exported, exported_at=record.commit())


def score(model, onnx, pictures, against):
    found = model.score(onnx.resolve(), pictures.resolve())
    print(found["summary"])
    if against:
        other = model.score(against.resolve(), pictures.resolve())
        print(f"\n{against}:\n{other['summary']}")
        differ = sorted(
            picture
            for picture in found["guesses"].keys() | other["guesses"].keys()
            if found["guesses"].get(picture) != other["guesses"].get(picture)
        )
        print(f"\n{len(differ)} pictures where the two disagree:")
        for picture in differ:
            here, there = (guesses["guesses"].get(picture, "right") for guesses in (found, other))
            print(f"  {picture}: {here} here, {there} there")
    if (onnx.parent / record.FILE).exists():
        record.write(onnx.parent, scores={str(pictures.resolve()): found["score"]})


def ship(model, run):
    shutil.copyfile(run / f"{model.name}.onnx", model.ship_to)
    print(f"copied to {model.ship_to}")


def main():
    parser = argparse.ArgumentParser(prog="suite", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("scenes", "train", "export", "score", "ship"):
        command = commands.add_parser(name)
        command.add_argument("model")
        if name == "scenes":
            command.add_argument("data", type=Path)
        if name == "score":
            command.add_argument("onnx", type=Path)
            command.add_argument("pictures", type=Path)
            command.add_argument("--against", type=Path)
        else:
            command.add_argument("run", type=Path)
    commands.choices["scenes"].add_argument("--val", type=Path, required=True)
    commands.choices["scenes"].add_argument("--with", dest="variants", default="")
    commands.choices["scenes"].add_argument("--count", type=int)
    commands.choices["train"].add_argument("--seed", type=int, default=0)
    commands.choices["train"].add_argument("--epochs", type=int)
    commands.choices["train"].add_argument("--resume", action="store_true")
    found = parser.parse_args()
    if found.command == "scenes":
        model = model_named(found.model).varied(found.variants)
    elif found.command in ("train", "export"):
        model = model_named(found.model).varied(record.read(found.run.resolve()).get("variants", ""))
    else:
        model = model_named(found.model)
    match found.command:
        case "scenes":
            scenes(model, found.data, found.run, found.count or model.scene_count, found.val, found.variants)
        case "train":
            train(model, found.run, found.seed, found.epochs or model.epochs, found.resume)
        case "export":
            export(model, found.run)
        case "score":
            score(model, found.onnx, found.pictures, found.against)
        case "ship":
            ship(model, found.run)
