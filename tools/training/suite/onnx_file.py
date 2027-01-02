"""Writes the ONNX file that Huss runs and checks that it answers like the PyTorch model."""

import cv2
import numpy as np
import onnx
import torch
from ultralytics import YOLO

# Both run in 32-bit floats on the processor, so only rounding may differ.
LARGEST_SHARE_GAP = 1e-3
LARGEST_BOX_GAP = 0.05


def export(model, weights, names, into, scenes):
    written = YOLO(weights).export(
        format="onnx", opset=model.opset, imgsz=(model.tall, model.wide), simplify=False, device="cpu"
    )
    finished = onnx.load(written)
    onnx.helper.set_model_props(
        finished, {prop.key: prop.value for prop in finished.metadata_props} | {model.name: "\n".join(names)}
    )
    onnx.save(finished, into)
    return {"file": into.name, "opset": model.opset, "gaps": check(weights, into, scenes, len(names))}


def check(weights, exported, scenes, classes):
    pictures = sorted(scenes.glob("*.jpg"))[:16]
    torch_model = YOLO(weights).model.float().eval()
    network = cv2.dnn.readNetFromONNX(str(exported))
    largest_share = largest_box = 0.0
    for path in pictures:
        blob = cv2.dnn.blobFromImage(cv2.imread(str(path)), 1 / 255, swapRB=True)
        network.setInput(blob)
        answer = network.forward()
        with torch.no_grad():
            expected = torch_model(torch.from_numpy(blob))[0].numpy()
        largest_box = max(largest_box, float(np.abs(answer[:, :4] - expected[:, :4]).max()))
        largest_share = max(largest_share, float(np.abs(answer[:, 4 : 4 + classes] - expected[:, 4 : 4 + classes]).max()))
    if largest_share > LARGEST_SHARE_GAP or largest_box > LARGEST_BOX_GAP:
        raise SystemExit(f"ONNX and PyTorch differ: shares by {largest_share}, boxes by {largest_box} pixels")
    print(f"ONNX answers like PyTorch on {len(pictures)} scenes: shares within {largest_share:.2g}, boxes within {largest_box:.2g} pixels")
    return {"pictures": len(pictures), "share": largest_share, "box": largest_box}
