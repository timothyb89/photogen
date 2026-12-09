# Flat mode

Plans a print with a level top, where color comes from mixing filaments
through a few thin layers over a base. The default mode of `simulate`.

**Status:** working; one photo printed (the frog, 2026-12-08) and judged a
worthwhile first result, then three variants of a crop on the test sheet,
which await the user's judgment.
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
  improvement.
- **Clean-up.** Within each layer, regions of one filament under
  `--min-region` (default 1 mm²) take the bordering filament that costs
  least.
- **Slab order** (`--order slabs`) restricts stacks to one slab per filament
  in a single best order for the image, for fewer tool changes.
- **Covering** (`--cover`) keeps the named filaments out of the top layer.
  An opaque filament on top shows only its own matte surface; under one
  layer of a translucent filament it keeps the depth of the stacks around
  it, at the price of a tint.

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
  translucent white. `--cover` is the candidate remedy; whether covered
  highlights look better is for a print to show.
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
- [ ] Judge covered highlights on a print, and decide whether covering should be automatic
- [ ] Account for light bleeding between neighbouring stacks when predicting small regions
- [ ] Rework stack depth and base choice for translucent filaments, using measured optics
- [ ] Replace local smoothing with the graph-cut optimizer from relief mode

## Open questions

- Is flat color with relief texture on top a better route to the lithophane
  look than relief mode's ramps? See [relief mode](relief-mode.md).
