"""run.json: how a run was made and how well it did."""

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


def hash_of(data, folders=("backgrounds", "cutouts", "things", "real")):
    digest = hashlib.sha256()
    found = (path for folder in folders for path in (data / folder).rglob("*") if path.suffix in (".png", ".json"))
    for path in sorted(found):
        digest.update(path.relative_to(data).as_posix().encode())
        digest.update(path.read_bytes())
    return digest.hexdigest()


def val_score(metrics, names):
    """How best.pt, the epoch with the best mAP50-95, did on the real pictures of `val`, for each animal too.
    The confusion matrix is in train/."""
    box = metrics.box
    return {
        "mAP50": round(float(box.map50), 4),
        "mAP50-95": round(float(box.map), 4),
        "precision": round(float(box.mp), 4),
        "recall": round(float(box.mr), 4),
        "animals": {names[number]: round(float(ap), 3) for number, ap in zip(box.ap_class_index, box.ap)},
    }
