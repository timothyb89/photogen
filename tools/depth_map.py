# /// script
# requires-python = ">=3.11"
# dependencies = ["onnxruntime", "numpy", "pillow", "huggingface-hub"]
# ///
"""Estimates a depth map for a photo, for `photogen simulate --depth`.

Usage: uv run tools/depth_map.py PHOTO OUT.png [--size 518]

`photogen depth PHOTO OUT.png` now does this itself (crates/photogen-models).
This script remains as the reference for how the model is fed and what is
made of its answer, and to check the tool against.

Runs Depth Anything V2 Small (Apache-2.0) on this machine. The model file,
about 100 MB, is fetched from Hugging Face the first time and kept in its
cache; the photo never leaves the machine.

The result is a 16-bit grayscale PNG the size of the photo in which lighter
is nearer, stretched to use the whole range. The model sees the photo
shrunk so that its shorter side is `--size` pixels; a larger size keeps
finer shapes and takes longer.
"""
import argparse

import numpy as np
import onnxruntime
from huggingface_hub import hf_hub_download
from PIL import Image, ImageOps

MODEL = ("onnx-community/depth-anything-v2-small", "onnx/model.onnx")
# The model reads the image in patches of this many pixels.
PATCH = 14
MEAN = np.array([0.485, 0.456, 0.406], dtype=np.float32)
STD = np.array([0.229, 0.224, 0.225], dtype=np.float32)

parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
parser.add_argument("photo")
parser.add_argument("out")
parser.add_argument("--size", type=int, default=518, help="shorter side of the image the model sees, in pixels")
args = parser.parse_args()

photo = ImageOps.exif_transpose(Image.open(args.photo)).convert("RGB")
scale = args.size / min(photo.size)
seen = tuple(max(PATCH, round(side * scale / PATCH) * PATCH) for side in photo.size)
pixels = np.asarray(photo.resize(seen, Image.Resampling.BICUBIC), dtype=np.float32) / 255.0
batch = ((pixels - MEAN) / STD).transpose(2, 0, 1)[None]

session = onnxruntime.InferenceSession(hf_hub_download(*MODEL), providers=["CPUExecutionProvider"])
(nearness,) = session.run(None, {session.get_inputs()[0].name: batch})
# The model answers with nearness (larger is nearer) in units of its own.
nearness = np.squeeze(nearness).astype(np.float32)
low, high = float(nearness.min()), float(nearness.max())
nearness = (nearness - low) / max(high - low, 1e-9)

full = Image.fromarray(nearness, mode="F").resize(photo.size, Image.Resampling.BICUBIC)
out = np.clip(np.asarray(full) * 65535.0 + 0.5, 0, 65535).astype(np.uint16)
Image.fromarray(out).save(args.out)
print(f"Wrote {args.out}: {photo.size[0]} x {photo.size[1]}, lighter is nearer (the model saw {seen[0]} x {seen[1]})")
