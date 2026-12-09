# Validation

Tests whether measured optics predict the color of mixed stacks, which is
what planning depends on and what the calibration chart never shows.

**Status:** chart printed and read (mixes predicted to 2.3 with both charts
fitted together); the first photo print compared with its plan (4.7 over
the whole image).
**Code:** `validation.rs`, `proof.rs`, CLI `validation`, `validate` and
`compare`.

## How it works

- **Chart.** `photogen validation` writes `validation.3mf`, a preview image,
  and `validation.chart.json`, which records the layout and filaments so the
  photo can be read whatever changes later. Keep the JSON with the print.
- **Mixes.** 68 patches on the default 13 x 7 grid: 41 flat-style (five thin
  layers of mixed filaments) and 27 relief-style (two or three slabs, up to
  16 layers), each over black or white. They are chosen one at a time to be
  as far as possible, in predicted color, from those already chosen.
- **References.** White patches on every third row and column (15) and black
  ones offset between them (8), so every mix is next to a lighting reference
  and surface reflection on black is mapped across the chart.
- **Frame and strip.** A black frame makes the outline findable. A strip
  along the bottom shows each tool's filament beside its number.
- **Reading.** `photogen validate` reads the photo as calibration does,
  scales measurements so the white references match the model (removing
  exposure and white-balance differences between photos), and checks the
  tool strip against the expected filaments.
- **Report.** Predicted against printed color difference for the mixes, by
  kind, three ways: with calibrated optics, with library estimates, and with
  optics refitted to this chart. The refit shows the best this kind of model
  can do, which separates "needs better data" from "needs a better model".
- **Reading file.** `validate` saves the measurements as `reading.json`
  beside its check images, for `photogen fit` to combine with other charts
  (see [calibration](calibration.md)).

- **Photo prints.** `photogen compare` reads a photo of a framed print
  against its `print.json`. It sets the exposure by the frame's light band,
  checks the tool swatches, flattens the photo onto the print's pixels, and
  measures every stack that has enough area at least 0.8 mm from any other
  stack. It reports those stacks against their predictions, the whole image
  pixel by pixel and smoothed over 1 mm, and writes the prediction beside
  the photo both as measured and as viewed, plus a `reading.json`. The
  smoothed comparison is also given as the print is seen, with the black
  level taken out, which is the color plans aim at. For a sheet of several
  prints it gives those figures for each print in turn.

## Results

From [findings](../findings.md), 2026-12-07. Color difference between
predicted and printed, over the 68 mixes:

| Optics from | Mean | 95% under | Flat-style | Relief-style |
|---|---|---|---|---|
| Library color and TD | 14.0 | 24.7 | | |
| The step chart alone | 3.0 | 9.7 | 2.4 | 3.8 |
| Both charts together (in-sample) | 2.3 | 6.2 | 2.1 | 2.6 |
| Both charts, held-out estimate | 2.5 | 6.4 | 2.3 | 2.9 |
| Refitted to this chart only (the model's floor) | 2.3 | 5.2 | | |

- In a simulated print, predictions match to 0.1 and swapped tools are
  detected.
- The printed frog: 24 measurable stacks differ from their predictions by
  5.1 on average (16.3 from library values); the whole image by 4.7 when
  both are smoothed over 1 mm.
- The four-panel sheet (2026-12-08, tripod and ring light): 33 measurable
  stacks differ from their predictions by 1.7 on average (15.2 from library
  values, 1.3 refitted); the panels by 2.0 to 3.0 smoothed over 1 mm, and
  2.8 to 4.2 as seen. The most detailed panel is predicted least well.
- The first real read was wrong (6.1) because the developed photo was
  clipped at white; see [calibration](calibration.md).

## What the results decided

- **The model's form stays.** Its floor on this chart is 2.3, and no
  surface-reflection or internal-reflection term improved on it by more
  than 0.1.
- **Calibration data was the gap.** The step chart alone leaves clear
  filaments over black loosely determined; fitting both charts together
  fixes most of it. `calibration.json` now comes from both.
- **Glare is the rest.** The black references read 6.8 to 10.2% depending
  on position, and the worst remaining mixes are clear filament on top of
  black. That is a property of the photo, not of the print.

## Known limits

- One photo of one print. How much of the remaining error is glare in that
  photo is inferred, not measured; a second photo under different light
  would measure it.
- **Readings depend on how the photo is lit.** The charts and the first
  print were photographed hand-held with light from the side, the sheet on
  a tripod with a ring light. One stack common to both prints read a third
  darker in the first photo, and glossy translucent filament shows more
  glare under the ring light. The two prints were not photographed both
  ways, so print and photo cannot yet be told apart.
- The chart has now been used for fitting, so it no longer tests the optics
  independently. The held-out figure above is an estimate from splitting its
  patches.

## Tasks

- [x] Chart generator with mixes, references, frame, tool strip and description file
- [x] `validate` command: reading, anchoring, tool check, three-way comparison, check files
- [x] End-to-end test on a simulated print
- [x] Print and photograph the chart
- [x] Analyze the real results and decide the optical model changes
- [ ] Photograph the chart again under different, more diffuse light to measure how much of the remaining error is glare
- [ ] Map surface glare across a photo from the black references and remove it when reading
- [x] Compare a photo of a framed print with its plan (`photogen compare`)
- [x] Compare a sheet of prints print by print
- [ ] Photograph the first print with the tripod and ring light, to tell the print's part of its larger error from the photo's

## How the results were to be read

Written before the print, kept for the next chart.

| If | Then |
|---|---|
| Calibrated error is low (mean under about 3) | The model is good enough; move on to real photo prints. |
| Calibrated is high but the refit is low | The model can do it; calibration data is the gap. Fit from both charts. |
| The refit is also high | The model is the gap: surface reflection, color space, or spectral mixing. |
| Black references vary across the chart | Surface reflection depends on lighting; model it separately. |

The threshold of 3 is a proposal, not a measured requirement.
