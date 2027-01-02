"""run.json: how a run was made and how well it did."""

import csv
import hashlib
import json
import platform
import subprocess
from importlib import metadata

from .model import ROOT

FILE = "run.json"
PACKAGES = ["ultralytics", "torch", "torchvision", "onnx", "numpy", "opencv-python-headless", "pillow"]


def read(run):
    path = run / FILE
    return json.loads(path.read_text("utf-8")) if path.exists() else {}


def write(run, **found):
    merged = read(run) | found
    if "scores" in found:
        merged["scores"] = read(run).get("scores", {}) | found["scores"]
    (run / FILE).write_text(json.dumps(merged, indent=2) + "\n", "utf-8")


def commit():
    head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    changed = subprocess.run(["git", "status", "--porcelain"], cwd=ROOT, capture_output=True, text=True).stdout
    return f"{head}{'+changes' if changed.strip() else ''}"


def versions():
    return {"python": platform.python_version()} | {package: metadata.version(package) for package in PACKAGES}


def hash_of(data):
    digest = hashlib.sha256()
    for folder in ("backgrounds", "cutouts", "things"):
        for path in sorted((data / folder).rglob("*.png")):
            digest.update(path.relative_to(data).as_posix().encode())
            digest.update(path.read_bytes())
    return digest.hexdigest()


def synthetic_score(run):
    """The last epoch on synthetic scenes. It only shows whether training works."""
    with open(run / "train/results.csv", newline="") as file:
        last = list(csv.DictReader(file))[-1]
    return {key.strip(): float(value) for key, value in last.items() if key.strip().startswith("metrics/")}
