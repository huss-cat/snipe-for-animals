"""The model that finds and names every animal in the scope. Adding an animal or a zone changes
crates/huss-notifier/src/animals.rs and the cutouts in the data folder, nothing here."""

from suite.model import ROOT, Model

from . import scenes
from .score import score

MODEL = Model(
    name="animals",
    weights="yolo11n.pt",
    tall=scenes.TALL,
    wide=scenes.WIDTH,
    names=scenes.names_in,
    scenes=scenes.make,
    score=score,
    ship_to=ROOT / "crates/huss-bot/model/animals.onnx",
    scene_count=26000,
    epochs=36,
    # Windows 10 runs no newer format.
    opset=9,
    settings={
        "rect": True,
        "batch": 64,
        "patience": 0,
        # The game never shows the scope tilted, mixed or in other colors.
        "mosaic": 0,
        "scale": 0.15,
        "translate": 0.05,
        "erasing": 0,
        "hsv_h": 0.005,
        "hsv_s": 0.2,
        "hsv_v": 0.15,
        "plots": False,
    },
)
