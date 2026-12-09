# /// script
# requires-python = ">=3.11"
# dependencies = ["rawpy", "numpy", "opencv-python-headless"]
# ///
"""Develops a raw photo of a calibration chart for `photogen calibrate`.

Usage: uv run tools/develop_raw.py PHOTO.CR3 OUT.png

A camera's JPEG has a contrast curve baked in, which misreports how much
light each patch reflects (dark patches most of all). This develops the raw
file with no tone curve and no automatic brightness, so pixel values stay
proportional to light. White balance is taken from the paper around the
chart. The result is a 16-bit PNG, shrunk fourfold to average out noise,
with the brightest part of the chart and the paper around it at 85% of the
file's range, so that nothing a patch is compared against is cut off at
white.

If the chart's sides are bowed, as a lens bows straight lines near the edge
of the frame, the photo is straightened first.

It also prints the chart's four corners in the form `--corners` expects,
provided the chart has a dark border on light paper and lies roughly square
to the frame, top edge up.
"""
import sys

import cv2
import numpy as np
import rawpy

raw_path, out_path = sys.argv[1], sys.argv[2]


def develop(raw, wb, color):
    return raw.postprocess(
        user_wb=wb,
        output_color=color,
        gamma=(1, 1),
        no_auto_bright=True,
        output_bps=16,
        highlight_mode=rawpy.HighlightMode.Clip,
        demosaic_algorithm=rawpy.DemosaicAlgorithm.AHD,
        user_flip=0,
    ).astype(np.float64) / 65535.0


def find_chart(lum, exact=True):
    """Corners (TL, TR, BR, BL in the photo) of the dark chart on light paper."""
    # The paper is the brightest large thing in the frame, though a print
    # that fills the frame leaves it well under half the pixels.
    paper = np.percentile(lum, 90)
    mask = (lum < 0.3 * paper).astype(np.uint8)
    # Only the outline matters, so light patches inside the chart are no
    # obstacle as long as its border is dark.
    contours, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    contour = max(contours, key=cv2.contourArea)
    hull = cv2.convexHull(contour)
    quad = cv2.approxPolyDP(hull, 0.02 * cv2.arcLength(hull, True), True).reshape(-1, 2).astype(np.float64)
    assert len(quad) == 4, quad
    # Refine: fit a line to the contour points along each side, away from the
    # corners, and intersect neighbouring lines.
    points = contour.reshape(-1, 2).astype(np.float64)
    lines = []
    for i in range(4):
        a, b = quad[i], quad[(i + 1) % 4]
        d = b - a
        length = np.linalg.norm(d)
        d /= length
        n = np.array([-d[1], d[0]])
        along = (points - a) @ d
        across = (points - a) @ n
        side = points[(along > 0.1 * length) & (along < 0.9 * length) & (np.abs(across) < 0.01 * length)]
        vx, vy, x0, y0 = cv2.fitLine(side.astype(np.float32), cv2.DIST_HUBER, 0, 0.01, 0.01).ravel()
        lines.append((np.array([x0, y0], dtype=np.float64), np.array([vx, vy], dtype=np.float64)))
    corners = []
    for i in range(4):
        (p, u), (q, v) = lines[i - 1], lines[i]
        t = np.linalg.solve(np.column_stack([u, -v]), q - p)
        corners.append(p + t[0] * u)
    corners = np.array(corners)
    # The fitted lines should only sharpen the rough corners. If a side is
    # bowed or part of it was missed, they can land elsewhere: keep the
    # rough corners then.
    side = np.linalg.norm(quad[1] - quad[0])
    nearest = np.array([np.linalg.norm(quad - c, axis=1).min() for c in corners])
    if nearest.max() > 0.01 * side:
        if exact:
            print("note: the chart's sides are not straight in the photo; its corners are placed less exactly")
        corners = quad
    # Order TL, TR, BR, BL by position in the photo.
    centre = corners.mean(axis=0)
    angle = np.arctan2(corners[:, 1] - centre[1], corners[:, 0] - centre[0])
    corners = corners[np.argsort(angle)]  # starts at TL (angle near -3pi/4)
    # Contour points are the outermost dark pixels; the chart's edge is the
    # outer side of those pixels, half a pixel beyond their centres.
    corners = corners + 0.5 + 0.5 * np.array([[-1, -1], [1, -1], [1, 1], [-1, 1]])
    return corners, mask


def outline(lum):
    """The chart's outer boundary as points, and its four rough corners."""
    paper = np.percentile(lum, 90)
    mask = (lum < 0.3 * paper).astype(np.uint8)
    contours, _ = cv2.findContours(mask, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    contour = max(contours, key=cv2.contourArea)
    hull = cv2.convexHull(contour)
    quad = cv2.approxPolyDP(hull, 0.02 * cv2.arcLength(hull, True), True).reshape(-1, 2).astype(np.float64)
    assert len(quad) == 4, quad
    return contour.reshape(-1, 2).astype(np.float64), quad


def bow(sides):
    """How far, in pixels (rms), the points of each side stray from the
    straight line that fits them best."""
    total, count = 0.0, 0
    for points in sides:
        centred = points - points.mean(axis=0)
        total += np.linalg.eigvalsh(centred.T @ centred)[0]
        count += len(points)
    return np.sqrt(total / count)


def straighten(k, points, centre, scale):
    """Where points seen through a lens of radial distortion `k` would be
    without it. The lens moves a point at radius r (in units of `scale`)
    from the centre to r (1 + k r^2)."""
    offset = (points - centre) / scale
    true = offset.copy()
    for _ in range(8):
        true = offset / (1 + k * (true**2).sum(axis=1, keepdims=True))
    return centre + true * scale


def lens_distortion(lum):
    """Radial distortion of the photo, judged by the chart's sides, which
    are straight in life. A lens bows straight lines most near the edge of
    the frame, so a chart that fills the frame shows it clearly; a small
    chart in the middle neither shows it nor suffers from it."""
    points, quad = outline(lum)
    sides = []
    for i in range(4):
        a, b = quad[i], quad[(i + 1) % 4]
        d = (b - a) / np.linalg.norm(b - a)
        along = (points - a) @ d
        across = (points - a) @ np.array([-d[1], d[0]])
        length = np.linalg.norm(b - a)
        sides.append(points[(along > 0.05 * length) & (along < 0.95 * length) & (np.abs(across) < 0.03 * length)])
    centre = np.array([lum.shape[1] / 2, lum.shape[0] / 2])
    scale = np.linalg.norm(centre)
    error = lambda k: bow([straighten(k, side, centre, scale) for side in sides])
    # Golden-section search; lenses rarely exceed a few percent.
    lo, hi = -0.15, 0.15
    ratio = (np.sqrt(5) - 1) / 2
    for _ in range(40):
        a, b = hi - ratio * (hi - lo), lo + ratio * (hi - lo)
        lo, hi = (lo, b) if error(a) < error(b) else (a, hi)
    k = (lo + hi) / 2
    return k, error(0.0), error(k)


def undistort(image, k):
    """The photo as a lens without the radial distortion `k` would show it."""
    height, width = image.shape[:2]
    centre = np.array([width / 2, height / 2])
    scale = np.linalg.norm(centre)
    x, y = np.meshgrid(np.arange(width) + 0.5, np.arange(height) + 0.5)
    ox, oy = (x - centre[0]) / scale, (y - centre[1]) / scale
    factor = 1 + k * (ox**2 + oy**2)
    map_x = (centre[0] + ox * factor * scale - 0.5).astype(np.float32)
    map_y = (centre[1] + oy * factor * scale - 0.5).astype(np.float32)
    return cv2.remap(image.astype(np.float32), map_x, map_y, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE).astype(np.float64)


def paper_mask(shape, corners, near, far):
    """Ring of paper between `near` and `far` pixels outside the chart."""
    quad = corners.astype(np.int32)
    inner = np.zeros(shape, np.uint8)
    cv2.fillConvexPoly(inner, quad, 1)
    grow = lambda r: cv2.dilate(inner, cv2.getStructuringElement(cv2.MORPH_RECT, (2 * r + 1, 2 * r + 1)))
    return (grow(far) == 1) & (grow(near) == 0)


def paper_ring(shape, corners):
    """The paper to judge color and exposure by: a ring around the chart,
    clear of its shadow, pulled in when the photo is cropped close."""
    side = np.linalg.norm(corners[1] - corners[0])
    margin = min(corners[:, 0].min(), corners[:, 1].min(), shape[1] - corners[:, 0].max(), shape[0] - corners[:, 1].max())
    far = int(min(0.25 * side, 0.9 * margin))
    assert far >= 8, "the chart must have white paper visible on all four sides"
    return paper_mask(shape, corners, min(int(0.12 * side), far // 2), far), far


# The photo has far more pixels than the chart needs and is noisy, so
# average blocks of them (in linear light) before anything is measured.
SHRINK = 4


def shrink(image):
    return cv2.resize(image, (image.shape[1] // SHRINK, image.shape[0] // SHRINK), interpolation=cv2.INTER_AREA)


with rawpy.imread(raw_path) as raw:
    cam = develop(raw, [1, 1, 1, 1], rawpy.ColorSpace.raw)
    clipped = float((cam >= 0.999).mean())
    cam = shrink(cam)
    corners, _ = find_chart(cam[:, :, 1], exact=False)  # only to find the paper
    ring, _ = paper_ring(cam.shape[:2], corners)
    paper_cam = np.median(cam[ring], axis=0)
    wb = [paper_cam[1] / paper_cam[0], 1.0, paper_cam[1] / paper_cam[2], 1.0]
    rgb = shrink(develop(raw, wb, rawpy.ColorSpace.sRGB))

# Straighten what the lens bent, if the chart's own sides show it did.
k, bowed, straight = lens_distortion(rgb[:, :, 1])
if bowed - straight > 0.25:
    rgb = undistort(rgb, k)
    print(f"lens distortion corrected: the chart's sides bowed by {bowed:.1f} px, now {straight:.1f} (k = {k:+.4f})")

corners, _ = find_chart(rgb[:, :, 1])
ring, far = paper_ring(rgb.shape[:2], corners)
paper = np.median(rgb[ring], axis=0)
if clipped > 0.001:
    print(f"warning: {clipped:.1%} of the photo is overexposed")
print(f"paper sits at {paper_cam[1]:.1%} of the sensor's range" + (" (underexposed: expect noise)" if paper_cam[1] < 0.15 else ""))
area = np.zeros(rgb.shape[:2], np.uint8)
cv2.fillConvexPoly(area, corners.astype(np.int32), 1)
reach = 2 * far + 1  # the chart and the paper the reader samples around it
area = cv2.dilate(area, cv2.getStructuringElement(cv2.MORPH_RECT, (reach, reach))) == 1
# Brightness: the file's range must hold the brightest patch and paper, or
# they are cut off at white and every other patch reads too bright against
# them. Lighting is rarely even, so the paper's typical level is no guide to
# its brightest. Glints of glare (a tiny share of the area) may be cut off.
HEADROOM, GLINTS = 0.85, 99.9
brightest = np.percentile(rgb[area].max(axis=1), GLINTS)
rgb *= HEADROOM / brightest
cut = float((rgb[area].max(axis=1) >= 1.0).mean())
print(f"brightest area is {brightest / paper[1]:.2f} times the typical paper; {cut:.2%} of the chart and its surroundings is cut off at white")
print("--corners", " ".join(f"{x:.1f},{y:.1f}" for x, y in corners))

encoded = np.where(rgb <= 0.0031308, rgb * 12.92, 1.055 * np.clip(rgb, 0, None) ** (1 / 2.4) - 0.055)
out = np.clip(encoded * 65535 + 0.5, 0, 65535).astype(np.uint16)
cv2.imwrite(out_path, cv2.cvtColor(out, cv2.COLOR_RGB2BGR))
print(f"wrote {out_path} ({out.shape[1]} x {out.shape[0]})")
