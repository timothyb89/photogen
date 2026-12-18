# Flat mode

Plans a print with a level top, where color comes from mixing filaments
through a few thin layers over a base. The default mode of `simulate`.

**Status:** working and the default mode. One photo and three variants of a
crop have been printed and judged (2026-12-08): the defaults stand.
**Code:** `recipe.rs` (palette), `plan.rs`, CLI `simulate`.

## How it works

- **Palette.** Every way to fill the color layers from the filament set
  (4 filaments in 5 layers is 1,024 stacks) is run through the
  [optical model](optical-model.md). Stacks that give the same color are
  merged, keeping the one with fewest filament changes.
- **Target.** The image is resized to one pixel per nozzle width and its
  tones are fitted to the printable range
  (see [tone and detail](tone-and-detail.md)).
- **Choice.** Each pixel takes the nearest palette color in Oklab.
  Error-diffusion dithering is optional (`--dither`).
- **Smoothing.** Pixels then trade color error for agreement with their
  neighbors, layer by layer (`--smoothness`, default 1), by repeated local
  improvement. The strength is stated for 0.4 mm pixels and scaled by
  pixel size (`Settings::smoothness_per_pixel`), so a border of the same
  length on the print costs the same at any nozzle.
- **Clean-up.** Within each layer, regions of one filament under
  `--min-region` (default 1 mm²) take the bordering filament that costs
  least. A small region beside one just absorbed waits a pass and is
  judged as what it has become part of, so none under the size is left
  ([findings](../findings.md), 2026-12-17).
- **Slab order** (`--order slabs`) restricts stacks to one slab per filament
  in a single best order for the image, for fewer tool changes.
- **Covering** (`--cover`) keeps the named filaments out of the top layer.
  An opaque filament on top shows only its own matte surface; under one
  layer of a translucent filament it keeps the depth of the stacks around
  it, at the price of a tint.

A flat print can be given a surface that follows the scene's depth, with
the base rising under the same stacks (`--depth`; see
[depth and texture](depth-and-texture.md)).

Colors throughout are as viewed, with the print's black taken for black
(see [tone and detail](tone-and-detail.md)).

Defaults: 5 layers of 0.08 mm on a 1 mm base, 0.4 mm pixels, 180 mm wide.

## Results

From [findings](../findings.md), 2026-12-07, on the frog:

- Smoothing and clean-up cut regions from 71,444 to about 4,500 for 0.4
  more error (library values).
- With measured filaments (black, white, yellow, cyan), planned in measured
  color as the first print was: 2,580 regions, 20 under 1 mm², error 5.3
  against the source as measured, 6.9 as viewed.
- The same planned in as-viewed color (2026-12-08): 3,003 regions, 64 under
  1 mm², predicted error 4.0 as viewed. The dark background keeps its tones
  where it had gone to solid black.
- Covering Cotton White on a crop of the frog (2026-12-08): the lightest
  printable tone falls from lightness 90 to 86 and predicted error rises
  from 3.7 to 4.1; highlights take a cyan or yellow tint.
- The three flat panels of the test sheet (2026-12-08) match their
  predictions to 2.0 (control), 2.3 (covered) and 3.0 (more detail)
  smoothed over 1 mm, and the source photo to 3.5, 3.9 and 4.8 as seen. The
  first print's matching crop is 12.5 from the source by the same measure,
  nearly all of it from being darker.
- On the sheet the covered panel's highlights are plainly light blue, and
  the detailed panel printed lighter and less colorful than predicted.
- The user's judgment of the three: the control looks about the same as
  the first print, perhaps with a little more detail; covered highlights
  are a bit less jarring on this image, and the layer over the white also
  filled gaps in it; the more detailed panel largely looks worse and is
  best kept for a 0.2 mm nozzle.
- Flat-style mixes on the printed validation chart match their predictions
  to 2.1 on average (95% under 4.7), in-sample.
- The printed frog (2026-12-08) matches its prediction to 4.7 on average
  over the whole image (smoothed over 1 mm), and 5.1 over the 24 stacks
  large enough to measure. The user finds its greens and contrast good, its
  overall look like an oil painting, and its white highlights jarring.

## Known limits

- **Opaque white on top reads as a different material.** Highlights made
  with Cotton White as the top layer are flat and matte beside the depth of
  the translucent stacks around them, though their color is as predicted.
  The color model has no notion of this. The user's library has no
  translucent white. `--cover` helps a little on the one image tried, at
  the price of a tint, and stays an option.
- **Gaps in a white top layer.** The printed white shows gaps between its
  lines, which the user puts down to the extrusion multiplier. A
  translucent layer over it hides them.
- **Less smoothing does not print better at 0.4 mm.** Regions under about
  1 mm² print lighter and duller than planned and look worse to the user.
- **Single thin top layers show the print lines**, with the layer beneath
  visible between them.
- **Small regions are not what the model predicts.** Four fifths of the
  printed frog is within 0.8 mm of an edge between stacks, where light
  bleeds sideways.
- **Five layers suit opaque filaments, not translucent ones.** Measured,
  Translucent Yellow hides 6% per layer, so five layers barely tint what is
  beneath. Without white in the set, a black base cannot be lightened past
  lightness 58.
- **Smoothing removes texture.** The user finds the result loses organic
  detail; the strength needs to be a visible control
  (see [tone and detail](tone-and-detail.md)).
- Smoothing uses local improvement, which cannot move whole areas; relief
  mode's graph-cut optimizer would do better.
- Palette size grows as filaments to the power of layers, so deeper stacks
  need a different search.

## Tasks

- [x] Palette of all stacks, merged by color
- [x] Nearest-color planning with tone fitting
- [x] Optional dithering
- [x] Smoothing and per-layer small-region clean-up
- [x] Slab-ordered stacks
- [x] Print a flat photo and compare it with the prediction
- [x] An option that keeps chosen filaments out of the top layer (`--cover`)
- [x] Judge covered highlights on a print (a bit less jarring on the frog; stays an option, not the default)
- [ ] Try covering on an image with large neutral highlights before making it automatic
- [x] Smoothing as strong on the print at any pixel size, and a clean-up that leaves no region under the least size
- [ ] Account for light bleeding between neighbouring stacks when predicting small regions
- [ ] Rework stack depth and base choice for translucent filaments, using measured optics
- [ ] Replace local smoothing with the graph-cut optimizer from relief mode

## Open questions

- Is flat color with relief texture on top a better route to the lithophane
  look than relief mode's ramps? See [relief mode](relief-mode.md).
