# Calibration

Measures a filament's real optics from a photo of a printed chart.

**Status:** working end to end; four filaments measured from two charts and
a printed sheet, all photographed under one light and fitted together.
**Code:** `calibration.rs` (chart and fit), `capture.rs` (photo reading),
`validation.rs` (reading files), `tools/develop_raw.py`, CLI `calibration`,
`calibrate` and `fit`.

## How it works

1. **Chart.** `photogen calibration` writes a flat-topped chart. Each
   filament gets two rows, one over a black backing and one over white, with
   patches of 1, 2, 3, 4, 6, 8, 12 and 16 layers plus bare backing. Patches
   are 8 mm; four filaments make a 76 x 68 x 2.6 mm print of about 90
   minutes.
2. **Photo.** The print is photographed from above on white paper. The raw
   file is developed to linear data with `uv run tools/develop_raw.py`, which
   also prints the chart's corners. It scales the brightest part of the
   chart and the paper around it to 85% of the file's range, so nothing is
   cut off at white. It also straightens lens distortion, which cameras
   leave in raw files, by making the chart's own sides straight.
3. **Reading.** `photogen calibrate` maps the chart onto the photo through
   its four corners, models the lighting, and samples the central half of
   each patch's width. The mean of the middle half of those values, relative
   to the paper, is the patch's reflectance. Patches or paper at the
   photo's maximum brightness are reported, because their readings are
   wrong and skew every other patch.
4. **Lighting.** A smooth surface (a quadratic trend plus a thin-plate
   spline, in log brightness) is fitted to the paper around the chart and to
   patches that are printed identically in several places.
5. **Fit.** Absorption and scattering per channel are fitted to all patches
   at once (Levenberg-Marquardt on their logarithms, held weakly to the
   estimate where the chart cannot decide).
6. **Result.** `calibration.json` holds `k` and `s` per filament, keyed by
   brand and name, and is passed to other commands with `--calibration`.
   HueForge's own files are never modified.
7. **Several charts together.** `calibrate` and `validate` each save what
   they measured as `reading.json` beside their check images.
   `photogen fit READING...` fits one set of optics to any number of them.
   The first reading sets the brightness scale; each later one gets its own
   exposure per channel, because photos differ in scale by a few percent
   even on the same paper. Charts may list their filaments in different
   orders or share only some of them.

Check files (`sampled.png`, `measured-vs-fitted.png`, `measurements.csv`)
show how a photo was read.

## Results

From [findings](../findings.md), 2026-12-08, with both charts photographed
on a tripod under a ring light:

- The step chart alone fits to 1.1% reflectance, against 18% from library
  values. Those optics predict the validation chart's mixes, which they
  have not seen, to 1.9 on average and 95% under 3.8.
- Photographed hand-held with side light (2026-12-07) the same charts gave
  1.9%, then 3.0 and 9.7. The tail was the photos'.
- `calibration.json` holds one fit of the step chart, the validation chart
  and the four-panel sheet, which it matches to 1.4, 1.3 and 1.0 on
  average. It predicts the first print's photo, which it has not seen and
  which was lit the old way, to 4.0 (the old calibration: 4.7).
- Measured filaments: Charcoal Black, Cotton White, Translucent Yellow,
  Translucent Cyan.

## Taking a usable photo

- Use the raw file. A JPEG's contrast curve misreads dark patches by a
  factor of four.
- One light color, ideally daylight (5000 to 5600 K), on both lights.
- Light from far away or bounced; nearby lamps fall off 35 to 40% across the
  chart. The reader corrects for it, but less well far from a white patch.
- Expose so the paper is bright but not clipped at the sensor. Both photos
  so far were underexposed (paper at 10 to 15% of the sensor's range), which
  costs noise, not accuracy. Keep the camera's shadow off the chart.
- Glare matters most on clear filaments over black. Light from the sides at
  a low angle showed 7 to 10% on black patches.
- A tripod with a ring light (from 2026-12-08) is the method to use. It
  lights far more evenly (82 to 93% against 42%), and charts photographed
  that way agree with each other much better. Photograph charts and prints
  the same way.
- Give the paper a third of the sensor's range or a little more; the
  photos at 27% and 35% read cleanly.
- Paper visible on all four sides, at least 12 mm of it.
- Filling the frame is fine now that lens distortion is corrected, but a
  longer focal length from further away distorts less to begin with.

## Known limits

- The chart's base and frame depend on tool order; if tools are loaded
  differently the chart must be read with the roles swapped by hand
  (`--black`, `--white`, `--filaments` in loaded order).
- Corner finding and raw development are in the Python helper, not the main
  tool, and the helper needs a dark border on light paper.
- The absolute scale rests on an assumed paper reflectance (0.85), lowered
  automatically if a patch would otherwise exceed 0.98. Two photos on the
  same paper differed by 5%, so the scale of a calibration is only that
  good; when charts are fitted together the first one sets it.
- **Dark tones read differently from place to place.** Identical dark
  stacks on one sheet differ by about 4 in one photo, and the black outline
  reads from 5.6 to 8.2%. Cause unknown; see
  [validation](validation.md).
- A step chart alone does not pin down how clear filaments look over black
  or in mixes. A second chart of mixes is needed for relief-style stacks.

## Tasks

- [x] Step-wedge chart over black and white backings
- [x] Photo reading through four corners with robust patch sampling
- [x] Lighting model from paper and the chart's own identical patches
- [x] Optics fit and the `calibration.json` overlay
- [x] Linear raw development helper and 16-bit image input
- [x] First real calibration (four filaments, 1.9% fit error)
- [ ] Give the calibration chart the validation chart's frame, spread references and tool strip
- [ ] Find chart corners in the main tool
- [ ] Read raw files in the main tool (an LGPL decoder is accepted, behind an optional feature; see [roadmap](../roadmap.md))
- [ ] Calibrate the remaining owned filaments (17 of 21 unmeasured)
- [x] Fit one set of optics from several charts and photos together (`photogen fit`)
- [x] Keep highlights within range when developing, and report clipped patches when reading
- [x] Straighten lens distortion and find corners reliably when the print fills the frame
- [x] Re-photograph both charts with the tripod and ring light and refit, so charts and prints are read under one light
- [ ] Design one chart that carries both steps and mixes, so a single print calibrates a filament set well

## Open questions

- With both charts and the sheet used for fitting, what tests the optics
  independently? Today only the first print's old photo; the next print
  will.
- Should a later reading get a glare offset as well as an exposure? It fits
  the step chart better and the mixes worse; one photo cannot decide.
