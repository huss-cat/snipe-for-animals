from collections.abc import Callable
from dataclasses import dataclass, field, replace
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
# Ultralytics ignores mosaic while rect is on, so its own augmentation needs rect off.
AUGMENTATION = {"rect", "mosaic", "scale", "translate", "erasing", "degrees", "shear", "perspective", "flipud", "fliplr"}


@dataclass(frozen=True)
class Model:
    """Everything the suite needs to know about one model. The suite itself never names a model."""

    name: str
    weights: str
    tall: int
    wide: int
    names: Callable[[Path], list[str]]
    scenes: Callable[["Model", Path, Path, int, Path], dict]
    score: Callable[[Path, Path], dict]
    ship_to: Path
    scene_count: int
    epochs: int
    opset: int
    settings: dict = field(default_factory=dict)

    def varied(self, variants):
        """The model with each of the variants, such as `yolo26,input=992x512`, one change each."""
        model = self
        for variant in filter(None, variants.split(",")):
            name, _, value = variant.partition("=")
            if name not in VARIANTS:
                raise SystemExit(f"No variant {name}. There are: {', '.join(VARIANTS)}")
            model = VARIANTS[name](model, value)
        return model


def input_of(model, size):
    wide, tall = (int(side) for side in size.split("x"))
    return replace(model, wide=wide, tall=tall)


VARIANTS = {
    "yolo26": lambda model, _: replace(model, weights=model.weights.replace("yolo11", "yolo26")),
    "small": lambda model, _: replace(model, weights=model.weights.replace("n.pt", "s.pt")),
    "augment": lambda model, _: replace(
        model, settings={key: value for key, value in model.settings.items() if key not in AUGMENTATION}
    ),
    "input": input_of,
}
