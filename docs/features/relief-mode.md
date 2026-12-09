# Relief mode

Plans a print whose height follows the image's tones, as a lithophane or a
HueForge print does, with color added by building different parts of the
image from different filament sequences. `simulate --mode relief`.

This is the "luminance first" mode: it aims to keep the tonal fidelity of a
single-ramp print and add color without degrading it.

**Status:** working, and not the default. One 90 x 60 mm panel printed
(2026-12-08): it matches its prediction, but the user finds it odd-looking
and worse at blending color than flat mode. Its future is with depth and
segmentation (see [depth and texture](depth-and-texture.md)).
**Code:** `relief.rs`, `segment.rs`, CLI `simulate --mode relief`.

## How it works

- **Ramps.** A ramp is a sequence of filament slabs, bottom to top, along
  which the color seen from above gets steadily lighter or darker. A pixel on
  a ramp chooses only its height. Every ramp of up to 4 slabs over 20 layers
  is enumerated (about 28,000 for four filaments).
- **Selection.** The few ramps (`--ramps`, default 3) that together cover
  the image's colors best are chosen, greedily and then by trying swaps.
  With one ramp the result is an automatic HueForge-style print.
- **Regions.** The image is cut into small pieces along its edges
  (superpixels). Ramps are assigned to pieces, then refined pixel by pixel,
  by a graph-cut optimizer that minimizes color error plus a cost per pixel
  of border between ramps (`--smoothness`, default 4; 0 turns it off).
  Borders cost less where the image has an edge. Regions under
  `--min-region` (default 4 mm²) are absorbed.
- **Heights.** Each pixel takes the best height on its ramp, pulled toward
  its neighbors (`--height-smoothness`, default 0.5).
- **Specks.** Bumps and pits under 1 mm² are leveled, and slivers of one
  filament inside another within a layer take the surrounding filament.

Outputs add `height.png`, `ramps.png` and `shaded.png` (the predicted print
lit from the upper left, so the surface shows) to the usual previews.

## Results

From [findings](../findings.md), 2026-12-07, on the frog with measured
filaments:

- Segmentation and speck removal cut regions from 2,938 (1,454 under 1 mm²)
  to 823 (none) for 0.1 more error.
- Relief needs about a third of flat mode's regions (956 against 2,580) at
  slightly higher error against the source (5.6 against 5.3, in measured
  color).
- Planned in as-viewed color (2026-12-08): 768 regions against flat's
  3,003, predicted error 4.8 against 4.0. On a black base no ramp uses
  black filament: shadows are thin yellow or cyan over the base.
- Relief-style mixes on the printed validation chart match their
  predictions to 2.6 on average (95% under 7.7), in-sample; the misses are
  clear filament on top of black.
- The printed relief panel (the frog's head, 2026-12-08) matches its
  prediction to 2.3 smoothed over 1 mm (3.4 as seen) and the source photo to
  3.4 as seen, level with the flat control (2.0, 2.8 and 3.5). A quarter of
  it is far enough from an edge to measure stack by stack, twice the flat
  control's share.
- The user's judgment of that panel: interesting but a bit odd on this
  photo; it degrades the color blending as it is and should not be the
  default. With segmentation and depth, and texture added deliberately
  where it makes sense, it could be consistently interesting.
- With measured optics the ramps are long: for example 10 layers of yellow
  then 3 of white, which is what makes the mode viable. With library values
  filaments went opaque in two or three layers and relief had too few tones.

## Known limits

- **Height that follows tone alone looks odd.** On the printed panel the
  relief does not read as the scene. A full-size relief print of the frog
  was dropped for that reason.
- **Color blends worse than in flat mode**, since each region has one ramp
  of a few filaments.
- **Segmentation removes texture.** The user finds the edges on the strong
  side, with organic detail and skin texture lost. Strength is adjustable
  today (`--smoothness`, `--height-smoothness`, `--min-region`) and needs to
  become one visible control (see [tone and detail](tone-and-detail.md)).
- Regions follow color and edges, not objects or depth.
- On detailed images most regions come from height contours, which
  segmentation does not reduce.
- Filament suggestions do not score sets for relief, and good relief sets
  differ from good flat sets.
- `--cover` does not apply: a relief's columns stop at every height, so any
  layer of a ramp can be on top. Highlights still end in opaque white.
- More than about 20 layers exceeds the ramp enumeration limit.

## Tasks

- [x] Ramp enumeration and selection
- [x] Edge-following regions by superpixels and graph cuts
- [x] Height assignment, smoothing and speck removal
- [x] 3MF export of relief plans
- [x] Print a relief photo and compare it with the prediction (a panel of the test sheet)
- [x] Have the user judge the relief panel against the flat ones (not the default; needs depth and deliberate texture)
- [ ] Retune defaults so texture survives, guided by the user's feedback and a real print
- [ ] Make `suggest` score filament sets for relief
- [ ] Use objects or depth, not only color, to form regions (see [depth and texture](depth-and-texture.md))
- [ ] Evaluate a hybrid: flat-mode color with relief texture on top

## Open questions

- Does relief or the flat-plus-texture hybrid give the better print for the
  same filaments? Needs real prints.
- Should ramp selection know about regions (choose ramps per object) rather
  than about the image's colors as a whole?
