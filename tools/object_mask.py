# /// script
# requires-python = ">=3.11"
# dependencies = ["onnxruntime", "numpy", "pillow", "huggingface-hub"]
# ///
"""Cuts out the object under a click, for giving it a level of its own.

Usage: uv run tools/object_mask.py PHOTO OUT.png --point X,Y [--point X,Y ...]
                                   [--not X,Y ...] [--model mobilesam]

Runs a promptable segmentation model (the Segment Anything family) on this
machine. The model files are fetched from Hugging Face the first time and
kept in its cache; the photo never leaves the machine. See
docs/features/depth-and-texture.md for the choice of model and what is known
of the licences.

Points are shares of the photo's width and height, 0 to 1 from the top left,
so they do not depend on resolution. Each `--point` says "this is the
object"; each `--not` says "this is not". The result is an 8-bit grayscale
PNG the size of the photo: white on the clicked object, black elsewhere, grey
on the edge where the model is unsure. Nothing is thresholded here.

What a click means is the model's guess: one click on a frog's eye may give
the eye, the head or the whole frog. The model gives three or four guesses
at different sizes; the helper lists them (share of the photo, and the
model's own confidence) and keeps the most confident, or with several
clicks the single-answer output where the model has one. `--guess N` keeps
another, and `--candidates PREFIX` writes every guess as PREFIX_0.png,
PREFIX_1.png ... to see them. The order differs between models: the
Hugging Face exports (slimsam, sam-b, sam2-tiny) put the largest guess
first, and for them the most confident is often a small fragment (a spot on
a feather), so `--guess 0` is what to try there. MobileSAM's most confident
guess was what the click meant in ten of twelve test clicks.

The photo is seen once by the heavy half of the model (the encoder); each
click is then answered by the light half (the decoder). Both times are
printed. A front end would keep the encoder's result and rerun only the
decoder per click.
"""
import argparse
import time

import numpy as np
import onnxruntime
from huggingface_hub import hf_hub_download
from PIL import Image, ImageOps

# name: (repository, encoder file, decoder file, flavour). Every flavour
# sees a 1024-pixel square. Code for all of these is Apache-2.0 (MobileSAM's
# Hugging Face card says MIT); the ONNX copies are third parties' exports.
MODELS = {
    # MobileSAM: a small encoder distilled from SAM's, SAM's own decoder.
    "mobilesam": ("Acly/MobileSAM", "mobile_sam_image_encoder.onnx", "sam_mask_decoder_multi.onnx", "mobilesam"),
    # SlimSAM-77: SAM's ViT-B pruned to 77% fewer parameters (Hugging Face export).
    "slimsam": ("Xenova/slimsam-77-uniform", "onnx/vision_encoder.onnx", "onnx/prompt_encoder_mask_decoder.onnx", "hf"),
    # SAM ViT-B, the original (Hugging Face export).
    "sam-b": ("onnx-community/sam-vit-base-ONNX", "onnx/vision_encoder.onnx", "onnx/prompt_encoder_mask_decoder.onnx", "hf"),
    # SAM 2 Hiera tiny.
    "sam2-tiny": ("onnx-community/sam2-hiera-tiny", "onnx/vision_encoder.onnx", "onnx/prompt_encoder_mask_decoder.onnx", "sam2"),
    # EfficientSAM, the tiny one.
    "efficientsam-ti": ("yunyangx/EfficientSAM", "efficientsam_ti_encoder.onnx", "efficientsam_ti_decoder.onnx", "efficientsam"),
}

SAM_MEAN = np.array([123.675, 116.28, 103.53], np.float32)
SAM_STD = np.array([58.395, 57.12, 57.375], np.float32)


def parse_point(text):
    x, y = (float(v) for v in text.split(","))
    if not (0 <= x <= 1 and 0 <= y <= 1):
        raise argparse.ArgumentTypeError(f"{text}: both numbers are shares of the photo, 0 to 1")
    return x, y


parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
parser.add_argument("photo")
parser.add_argument("out")
parser.add_argument("--point", type=parse_point, action="append", default=[], help="X,Y of the object, 0 to 1")
parser.add_argument("--not", dest="away", type=parse_point, action="append", default=[], help="X,Y of something else")
parser.add_argument("--model", choices=MODELS, default="mobilesam")
parser.add_argument("--candidates", metavar="PREFIX", help="also write each guess as PREFIX_N.png")
parser.add_argument("--guess", type=int, help="keep guess N (counted from 0, as listed) instead of the most confident")
args = parser.parse_args()
if not args.point:
    parser.error("give at least one --point")

photo = ImageOps.exif_transpose(Image.open(args.photo)).convert("RGB")
width, height = photo.size
repo, encoder_file, decoder_file, flavour = MODELS[args.model]
onnxruntime.set_default_logger_severity(3)


def session(file):
    return onnxruntime.InferenceSession(hf_hub_download(repo, file), providers=["CPUExecutionProvider"])


encoder, decoder = session(encoder_file), session(decoder_file)

# Clicks in the photo's own pixels, positives first, with 1 for "is" and 0 for "is not".
pixels = np.array([(x * width, y * height) for x, y in args.point + args.away], np.float32)
labels = np.array([1] * len(args.point) + [0] * len(args.away), np.float32)

# Most flavours see the photo scaled so its long side is 1024, then padded.
scale = 1024.0 / max(width, height)
fit = (max(1, round(width * scale)), max(1, round(height * scale)))


def padded_and_normalised():
    small = np.asarray(photo.resize(fit, Image.Resampling.BILINEAR), np.float32)
    canvas = np.zeros((1024, 1024, 3), np.float32)
    canvas[: fit[1], : fit[0]] = (small - SAM_MEAN) / SAM_STD
    return canvas.transpose(2, 0, 1)[None]


started = time.time()
if flavour == "mobilesam":
    # This encoder normalises and pads inside; it wants the scaled photo as 0..255 height x width x 3.
    small = np.asarray(photo.resize(fit, Image.Resampling.BILINEAR), np.float32)
    embedding = encoder.run(None, {"input_image": small})[0]
elif flavour == "hf":
    embedding = encoder.run(None, {"pixel_values": padded_and_normalised()})
elif flavour == "sam2":
    # SAM 2 squeezes the photo into the square rather than padding it.
    square = np.asarray(photo.resize((1024, 1024), Image.Resampling.BILINEAR), np.float32)
    square = (square - SAM_MEAN) / SAM_STD
    embedding = encoder.run(None, {"pixel_values": square.transpose(2, 0, 1)[None]})
else:
    square = np.asarray(photo.resize((1024, 1024), Image.Resampling.BILINEAR), np.float32) / 255.0
    square = (square - SAM_MEAN / 255.0) / (SAM_STD / 255.0)
    embedding = encoder.run(None, {"batched_images": square.transpose(2, 0, 1)[None].astype(np.float32)})[0]
encoder_seconds = time.time() - started

started = time.time()
if flavour == "mobilesam":
    # The decoder expects a padding point (label -1) at the origin when there is no box.
    coords = np.concatenate([pixels * scale, [[0, 0]]]).astype(np.float32)[None]
    point_labels = np.concatenate([labels, [-1]]).astype(np.float32)[None]
    masks, scores, _ = decoder.run(None, {
        "image_embeddings": embedding, "point_coords": coords, "point_labels": point_labels,
        "mask_input": np.zeros((1, 1, 256, 256), np.float32), "has_mask_input": np.zeros(1, np.float32),
        "orig_im_size": np.array([height, width], np.float32)})
    logits = masks[0]  # 4 guesses at the photo's size; the first is the single-answer one
    scores = scores[0]
    single = 0
elif flavour == "hf":
    scores, masks = decoder.run(None, {
        "input_points": (pixels * scale)[None, None], "input_labels": labels.astype(np.int64)[None, None],
        "image_embeddings": embedding[0], "image_positional_embeddings": embedding[1]})
    # 3 guesses on the padded square at a quarter of its size; cut the padding off.
    low = masks[0, 0]
    logits = [np.asarray(Image.fromarray(m[: round(fit[1] / 4), : round(fit[0] / 4)], "F").resize((width, height), Image.Resampling.BICUBIC)) for m in low]
    scores = scores[0, 0]
    single = None
elif flavour == "sam2":
    outputs = decoder.run(None, {
        "image_embeddings": embedding[2], "high_res_feats_0": embedding[0], "high_res_feats_1": embedding[1],
        "input_points": (pixels / [width, height] * 1024).astype(np.float32)[None], "input_labels": labels[None],
        "input_masks": np.zeros((1, 1, 256, 256), np.float32), "has_input_masks": np.zeros(1, np.float32)})
    low = outputs[0].reshape(-1, outputs[0].shape[-2], outputs[0].shape[-1])
    logits = [np.asarray(Image.fromarray(m, "F").resize((width, height), Image.Resampling.BICUBIC)) for m in low]
    scores = outputs[1].reshape(-1)
    single = None
else:
    masks, scores, _ = decoder.run(None, {
        "image_embeddings": embedding, "batched_point_coords": pixels[None, None],
        "batched_point_labels": labels[None, None], "orig_im_size": np.array([height, width], np.int64)})
    logits = masks[0, 0]
    scores = scores[0, 0]
    single = None
decoder_seconds = time.time() - started


def as_image(logit):
    # A sigmoid keeps the edge soft where the model is unsure of it.
    soft = 1.0 / (1.0 + np.exp(-np.clip(logit, -30, 30)))
    return Image.fromarray(np.clip(soft * 255.0 + 0.5, 0, 255).astype(np.uint8))


if args.candidates:
    for n, logit in enumerate(logits):
        as_image(logit).save(f"{args.candidates}_{n}.png")
areas = [float((np.asarray(l) > 0).mean()) for l in logits]
print("guesses (share of photo, confidence): " + ", ".join(f"{a:.3f} {float(c):.2f}" for a, c in zip(areas, scores)))
many = len(args.point) + len(args.away) > 1
if args.guess is not None:
    choice = args.guess
elif many and single is not None:
    choice = single
else:
    choice = int(np.argmax(scores[1:] if single is not None else scores)) + (1 if single is not None else 0)
as_image(logits[choice]).save(args.out)
print(f"Wrote {args.out}: {width} x {height}, white is the object ({args.model}, guess {choice} of {len(logits)}, "
      f"confidence {float(scores[choice]):.2f}, encoder {encoder_seconds:.2f} s, decoder {decoder_seconds:.3f} s)")
