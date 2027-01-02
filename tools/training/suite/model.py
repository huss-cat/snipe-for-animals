from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


@dataclass(frozen=True)
class Model:
    """Everything the suite needs to know about one model. The suite itself never names a model."""

    name: str
    weights: str
    tall: int
    wide: int
    names: Callable[[Path], list[str]]
    scenes: Callable[[Path, Path, int], None]
    score: Callable[[Path, Path], dict]
    ship_to: Path
    scene_count: int
    epochs: int
    opset: int
    settings: dict = field(default_factory=dict)
