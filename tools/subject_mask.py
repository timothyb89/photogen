# /// script
# requires-python = ">=3.11"
# dependencies = ["onnxruntime", "numpy", "pillow", "huggingface-hub"]
# ///
"""Finds the subject of a photo, for cutting it out of its background.

Usage: uv run tools/subject_mask.py PHOTO OUT.png [--model birefnet-lite]

`photogen mask PHOTO OUT.png` now runs BiRefNet lite itself
(crates/photogen-models). This script remains as the reference for how the
model is fed and what is made of its answer, to check the tool against, and
to try the other models listed here.

Runs a salient-object model on this machine. The model file is fetched from
Hugging Face the first time and kept in its cache; the photo never leaves the
machine. The default, BiRefNet lite (published as MIT, about 115 MB), gave
the cleanest masks of the models tried; `--model` picks another. See
docs/features/depth-and-texture.md for what is and is not known about the
models' licences before shipping any of them.

The result is an 8-bit grayscale PNG the size of the photo: white where the
subject is, black where the background is, and grey where the model is
unsure, such as hair, feathers and the soft edges of petals. Nothing is
thresholded here, so whatever cuts the subject out chooses where the edge
falls. The model decides what the subject is: with no clear subject (a
landscape) the mask is unreliable.
"""
import argparse
import time

import numpy as np
import onnxruntime
from huggingface_hub import hf_hub_download
from PIL import Image, ImageOps

# name: (repository, file, side of the square the model sees, mean, std, what
# the output is). "logits" are turned into 0..1 by a sigmoid; "probability"
# outputs already are 0..1 and are stretched to the full range afterwards.
IMAGENET = ((0.485, 0.456, 0.406), (0.229, 0.224, 0.225))
MODELS = {
    # Code and weights published as MIT. The lite Swin-T variant of BiRefNet,
    # 16-bit weights, about 115 MB. Trained on DIS5K, whose own terms allow
    # non-commercial research and educational use only.
    "birefnet-lite": ("onnx-community/BiRefNet_lite-ONNX", "onnx/model_fp16.onnx", 1024, *IMAGENET, "logits"),
    # The same weights as 32-bit floats (224 MB): masks differ by at most 2 of 255.
    "birefnet-lite-fp32": ("onnx-community/BiRefNet_lite-ONNX", "onnx/model.onnx", 1024, *IMAGENET, "logits"),
    # IS-Net "general use", about 176 MB. Its code is Apache-2.0; these
    # weights are a third party's copy tagged Apache-2.0, and their authors
    # state no licence for them. Also trained on DIS5K.
    "isnet": ("x-Liola-x/isnet-general-use-onnx", "isnet-general-use.onnx", 1024, (0.5,) * 3, (1.0,) * 3, "probability"),
    # U2-Net, about 176 MB; coarser, sees the photo at 320 pixels. Its code
    # is Apache-2.0; these weights are a third party's copy tagged Apache-2.0,
    # and their authors state no licence for them.
    "u2net": ("jellybox/u2net", "u2net_320.onnx", 320, *IMAGENET, "probability"),
}

parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
parser.add_argument("photo")
parser.add_argument("out")
parser.add_argument("--model", choices=MODELS, default="birefnet-lite")
args = parser.parse_args()
repo, file, side, mean, std, kind = MODELS[args.model]

photo = ImageOps.exif_transpose(Image.open(args.photo)).convert("RGB")
seen = photo.resize((side, side), Image.Resampling.BICUBIC)
pixels = np.asarray(seen, dtype=np.float32) / 255.0
batch = ((pixels - np.array(mean, np.float32)) / np.array(std, np.float32)).transpose(2, 0, 1)[None]

# The 16-bit model makes onnxruntime warn about nodes it cannot pre-compute; harmless.
onnxruntime.set_default_logger_severity(3)
session = onnxruntime.InferenceSession(hf_hub_download(repo, file), providers=["CPUExecutionProvider"])
started = time.time()
# Some models also return side outputs from earlier stages; the first is the mask.
matte = np.squeeze(session.run(None, {session.get_inputs()[0].name: batch})[0]).astype(np.float32)
if kind == "logits":
    matte = 1.0 / (1.0 + np.exp(-matte))
elapsed = time.time() - started
if kind == "probability":
    # These models are trained to be stretched to the full range afterwards.
    matte = (matte - matte.min()) / max(float(matte.max() - matte.min()), 1e-9)

full = Image.fromarray(matte, mode="F").resize(photo.size, Image.Resampling.BICUBIC)
out = np.clip(np.asarray(full) * 255.0 + 0.5, 0, 255).astype(np.uint8)
Image.fromarray(out).save(args.out)
print(f"Wrote {args.out}: {photo.size[0]} x {photo.size[1]}, white is subject ({args.model}, {elapsed:.1f} s)")
