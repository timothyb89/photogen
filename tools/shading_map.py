# /// script
# requires-python = ">=3.11,<3.13"
# dependencies = ["torch", "diffusers>=0.33", "transformers", "accelerate", "numpy", "pillow"]
#
# [[tool.uv.index]]
# name = "pytorch-cuda"
# url = "https://download.pytorch.org/whl/cu128"
# explicit = true
#
# [tool.uv.sources]
# torch = [{ index = "pytorch-cuda", marker = "sys_platform == 'win32' or sys_platform == 'linux'" }]
# ///
"""Makes a photo's shading map: a picture of the light falling on the scene.

Usage: uv run tools/shading_map.py PHOTO OUT.png

`photogen simulate PHOTO --shading OUT.png` then lifts the photo's hard
shadows before planning, so that a face half in shade does not print as a
dark patch (docs/features/tone-and-detail.md).

Runs Marigold's intrinsic image model (prs-eth/marigold-iid-lighting-v1-1)
on this machine, which splits a photo into surface color, shading and what
is left over. Only the shading is kept; its surface color is not usable as
a picture. The photo never leaves the machine. The first run fetches
PyTorch (about 3 GB) and the model (about 2 GB) from Hugging Face into
their caches; photogen itself does not ship or fetch the model.

Licences: Marigold's code is Apache-2.0. Its weights are under CreativeML
Open RAIL++-M, which allows commercial use and forbids a list of uses that
travels with any copy of the weights; read it on the model's page before
using this.

The result is an 8-bit PNG no more than 1536 pixels on its longer side:
white where the scene is fully lit, darker in shade, tinted as the light
is, stored with the tone curve a photo has. The model is trained mostly on
rooms, and outdoors it calls the sky dark, so shade is best lifted on the
subject only (`--shade-within MASK`, or a cutout's own mask).

With an NVIDIA card a photo takes 10 to 20 s, nearly all of it starting
up; without one the model runs on the processor, far more slowly.
"""
import argparse
import time

import numpy as np
import torch
from diffusers import MarigoldIntrinsicsPipeline
from PIL import Image, ImageOps

MODEL = "prs-eth/marigold-iid-lighting-v1-1"
LONGEST = 1536

parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
parser.add_argument("photo")
parser.add_argument("out")
parser.add_argument("--seed", type=int, default=0, help="the model starts from noise; one seed gives one answer")
args = parser.parse_args()

# Turned the way the camera says is up, as photogen reads the photo.
photo = ImageOps.exif_transpose(Image.open(args.photo)).convert("RGB")
photo.thumbnail((LONGEST, LONGEST), Image.LANCZOS)

cuda = torch.cuda.is_available()
device = "cuda" if cuda else "cpu"
started = time.time()
if cuda:
    pipe = MarigoldIntrinsicsPipeline.from_pretrained(MODEL, variant="fp16", torch_dtype=torch.float16)
else:
    pipe = MarigoldIntrinsicsPipeline.from_pretrained(MODEL)
pipe = pipe.to(device)
loaded = time.time()

result = pipe(photo, ensemble_size=1, generator=torch.Generator(device).manual_seed(args.seed))
names = pipe.target_properties["target_names"]
# Linear light, known only up to one scale.
shading = np.asarray(result.prediction[names.index("shading")], dtype=np.float64)

# Scaled so that nearly all of it fits below white, keeping its tint.
shading = np.clip(shading / np.percentile(shading.max(axis=2), 99.5), 0.0, 1.0)
encoded = np.where(shading <= 0.0031308, shading * 12.92, 1.055 * shading ** (1 / 2.4) - 0.055)
Image.fromarray((encoded * 255 + 0.5).astype(np.uint8)).save(args.out)
print(
    f"{args.out}: {photo.width} x {photo.height}, on {device}; "
    f"model loaded in {loaded - started:.1f} s, shading made in {time.time() - loaded:.1f} s"
)
