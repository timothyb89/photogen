# /// script
# requires-python = ">=3.11"
# dependencies = ["rawpy", "numpy", "opencv-python-headless"]
# ///
"""Joins bracketed raw photos of a backlit chart for `photogen backlit-read`.

Usage: uv run tools/develop_backlit.py OUT.png PHOTO.CR3 [PHOTO.CR3 ...]

A chart lit from behind holds far more contrast than one exposure does:
thin clear wells are hundreds of times brighter than thick ones. Take
several photos that differ only in shutter time, with the camera fixed,
and give them all here. Each is developed with no tone curve, so that
pixel values stay proportional to light, with the camera's own white
balance. Every pixel is then taken from the longest exposure that does not
cut it off at white, scaled by how much brighter that exposure measures
than the shortest.

The result is a 16-bit PNG, shrunk fourfold, in which the brightest light
the shortest exposure holds is just under white. A pixel that is cut off
even in the shortest exposure is written as white, which
`photogen backlit-read` takes as unreadable.

One photo alone is developed the same way.
"""
import argparse
import sys

import cv2
import numpy as np
import rawpy

parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
parser.add_argument("out")
parser.add_argument("raw", nargs="+")
args = parser.parse_args()

# A pixel at or above this in a frame is taken as cut off there, and one
# within a few pixels of it too: a cut-off area spills into its surroundings.
CUT = 0.7


def develop(path):
    with rawpy.imread(path) as raw:
        image = raw.postprocess(
            gamma=(1, 1),
            no_auto_bright=True,
            output_bps=16,
            use_camera_wb=True,
            half_size=True,
            output_color=rawpy.ColorSpace.sRGB,
            highlight_mode=rawpy.HighlightMode.Clip,
        )
    return image.astype(np.float32) / 65535


frames = [develop(path) for path in args.raw]
if len({frame.shape for frame in frames}) != 1:
    sys.exit("the photos differ in size: they must be the same view from a fixed camera")
# Shortest exposure first, by how much light each recorded.
order = np.argsort([float(np.mean(frame)) for frame in frames])
frames = [frames[i] for i in order]
names = [args.raw[i] for i in order]
shortest = frames[0]

joined = shortest.copy()
taken = np.zeros(shortest.shape[:2], bool)
for frame, name in list(zip(frames, names))[:0:-1]:
    both = (frame.max(2) < CUT) & (shortest.max(2) < CUT) & (frame.min(2) > 0.01) & (shortest.min(2) > 0.002)
    if both.sum() < 1000:
        sys.exit(f"{name} shares too little unclipped light with the shortest exposure to be scaled to it")
    ratio = float(np.median(frame[both][:, 1] / shortest[both][:, 1]))
    shift, _ = cv2.phaseCorrelate(cv2.GaussianBlur(shortest[..., 1], (0, 0), 2), cv2.GaussianBlur(frame[..., 1] / ratio, (0, 0), 2))
    moved = max(abs(shift[0]), abs(shift[1]))
    print(f"{name}: {ratio:.2f} times the shortest exposure's light, moved {moved:.1f} px against it")
    if moved > 2:
        sys.exit(f"{name} is not the same view as the shortest exposure: the camera or the chart moved")
    usable = (cv2.dilate(frame.max(2), np.ones((5, 5), np.uint8)) < CUT) & ~taken
    joined[usable] = frame[usable] / ratio
    taken |= usable

cut = cv2.dilate((shortest.max(2) >= 0.98).astype(np.uint8), np.ones((3, 3), np.uint8)) > 0
print(f"{names[0]} is the shortest; {100 * cut.mean():.2f}% of the frame is cut off at white even in it")
linear = np.clip(joined * 0.95, 0, 0.97)
linear[cut & ~taken] = 1.0
linear = cv2.resize(linear, None, fx=0.5, fy=0.5, interpolation=cv2.INTER_AREA)
linear[cv2.resize((cut & ~taken).astype(np.float32), None, fx=0.5, fy=0.5, interpolation=cv2.INTER_AREA) > 0] = 1.0
encoded = np.where(linear <= 0.0031308, linear * 12.92, 1.055 * np.power(np.maximum(linear, 1e-9), 1 / 2.4) - 0.055)
out = np.clip(encoded * 65535 + 0.5, 0, 65535).astype(np.uint16)
cv2.imwrite(args.out, cv2.cvtColor(out, cv2.COLOR_RGB2BGR))
print(f"Wrote {args.out} ({out.shape[1]} x {out.shape[0]})")
