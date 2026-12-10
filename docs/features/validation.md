# Validation

Tests whether measured optics predict the color of mixed stacks, which is
what planning depends on and what the calibration chart never shows.

**Status:** chart printed and read (mixes predicted to 1.5 with both charts
fitted together); three photo prints compared with their plans, the last
of them unseen by the calibration and matched to 2.0 where it is level.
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

From [findings](../findings.md). Color difference between predicted and
printed, over the 68 mixes, from the photos taken on a tripod under a ring
light (2026-12-08):

| Optics from | Mean | 95% under | Flat-style | Relief-style |
|---|---|---|---|---|
| Library color and TD | 15.5 | 27.4 | | |
| The step chart alone (not fitted to the mixes) | 1.9 | 3.8 | 1.8 | 2.0 |
| Both charts together (in-sample) | 1.5 | 3.1 | 1.5 | 1.5 |
| Both charts and the sheet, as in `calibration.json` | 1.5 | 3.2 | | |
| Refitted to this chart only (the model's floor) | 1.5 | 2.9 | | |

From the first photos, hand-held with side light (2026-12-07), the same
rows were 14.0, 3.0 (95% under 9.7), 2.3 and 2.3.

- In a simulated print, predictions match to 0.1 and swapped tools are
  detected.
- The printed frog: 24 measurable stacks differ from their predictions by
  5.1 on average (16.3 from library values); the whole image by 4.7 when
  both are smoothed over 1 mm.
- The four-panel sheet (2026-12-08, tripod and ring light): 33 measurable
  stacks differ from their predictions by 1.8 on average (15.2 from library
  values, 1.2 refitted); the panels by 1.6 to 3.1 smoothed over 1 mm, and
  2.2 to 4.1 as seen. The sheet is part of the calibration's data. The most
  detailed panel is predicted least well.
- The first print's photo, which the calibration has not seen: 4.0 smoothed
  over 1 mm.
- The texture sheet (2026-12-09, tripod and ring light), the first print
  under that light the calibration has not seen: 38 measurable stacks
  differ from their predictions by 2.3 on average (15.4 from library
  values, 1.9 refitted); its level panel by 2.0 smoothed over 1 mm, and
  the panels with 0.48 and 0.8 mm of texture by 1.8 and 1.9. Its 1.2 mm
  panel reads 3.3, lighter where it is raised
  ([depth and texture](depth-and-texture.md)).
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
  black. That is a property of the photo, not of the print. Confirmed on
  2026-12-08: under even light the same chart's tail is gone.

## Known limits

- One photo of one print. How much of the remaining error is glare in that
  photo is inferred, not measured; a second photo under different light
  would measure it.
- **Readings depend on how the photo is lit.** One stack common to both
  prints read a third darker in the first print's photo (hand-held, side
  light) than in the sheet's (tripod, ring light), while the user sees the
  prints as about the same. Comparisons across photos taken differently
  are not to be trusted in the dark tones, least of all "as seen".
- **Dark tones vary within a photo too.** Identical dark stacks in
  different panels of the sheet differ by about 4, and its black outline
  reads from 5.6 to 8.2%. That is the limit on judging dark tones from one
  photo, and it is larger than the model's remaining error. Two photos of
  the texture sheet, one turned a quarter round, show it is glare by place
  in the frame: the same dark patch read 0.056 and 0.092.
- No chart tests the calibration independently any more. The texture
  sheet does, for one image and the same four filaments.
- **Dark stacks differ between photos taken the same way.** Four black
  layers under one of yellow read 0.080 to 0.105 in red on the four-panel
  sheet and 0.056 to 0.061 on the texture sheet, both on the tripod under
  the ring light. The texture sheet's black outline reads from 4.8 to
  8.2% around its length.
- The chart has now been used for fitting, so it no longer tests the optics
  independently. The held-out figure above is an estimate from splitting its
  patches.

## Tasks

- [x] Chart generator with mixes, references, frame, tool strip and description file
- [x] `validate` command: reading, anchoring, tool check, three-way comparison, check files
- [x] End-to-end test on a simulated print
- [x] Print and photograph the chart
- [x] Analyze the real results and decide the optical model changes
- [x] Photograph the chart again under different, more even light to measure how much of the remaining error is glare (most of the tail: 95% under 9.7 became 3.8)
- [x] Find why identical dark stacks read differently across a photo (glare by place in the frame: it stays put when the print is turned)
- [ ] Remove glare by place from readings (mapped glare, polarized light or a scanner)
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
