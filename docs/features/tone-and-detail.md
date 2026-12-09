# Tone and detail

How the image is prepared before planning and judged after: fitting its
tones to what the filaments can print, keeping contrast, and controlling how
much fine detail survives smoothing.

**Status:** plans are made and judged in as-viewed color, which the user
found substantially closer to the first print than measured color. A print
planned that way measures far closer to the source; the user's eye on it is
awaited. Detail control is open.
**Code:** `color.rs` (`as_viewed`), `recipe.rs` (`StackModel`), `plan.rs`
(`fit_lightness`), smoothing options in `plan.rs` and `relief.rs`.

## How it works

- **Two kinds of color.** The stack model gives each stack a reflectance
  (what a calibrated photo measures against white paper) and a color (how
  it looks). Measured, black filament reflects about 6%, most of it off the
  surface; eyes and cameras take the darkest thing in view for black. So
  the color is the reflectance with the black level taken out:
  `(R − black) / (1 − black)` in every channel.
- **Black level.** The least that any stack the filaments can print
  reflects in any channel, since surface reflection is common to all of
  them. With the four charted filaments it is 6.2%. It is never taken as
  more than 12%, so a set with no dark filament does not have its mid-gray
  shown as black.
- **Planning and judging** both use the color, not the reflectance: the
  palette, relief ramps, tone fitting, filament suggestions and every error
  against the source.
- **Tone fitting.** Tones the filaments can print are left alone. Where the
  image's shadows or highlights fall outside the printable lightness range,
  that end alone is compressed into the nearest part of the range, most at
  the extreme (a toe and a shoulder). `--no-fit-lightness` clips instead.
- **Previews.** `compare.png` shows the source beside the print as it
  should look, and `predicted.png` the print alone. `measured.png` is the
  reflectance, for setting beside a calibrated photo. `error.png` maps the
  difference from the source. An export's `preview.png` shows the print as
  it should look, frame included.
- **Detail** is currently governed by separate options: `--smoothness`,
  `--min-region`, `--height-smoothness` and `--dither`.

## Results

From [findings](../findings.md), on the frog with measured filaments:

- Replacing whole-range scaling with the toe and shoulder brought the
  predicted median lightness from 66 to 55 (source 57) and error against the
  source from 8.7 to 5.0 in flat mode (2026-12-07, in measured color).
- On the first print (2026-12-08) the user found contrast and greens much
  better than the measured-color preview, while the photo measured 1.6
  darker and 0.7 less colorful than that preview. The preview's colors were
  right as measurements and wrong as a picture.
- The user judged the as-viewed rendering substantially closer to the print
  in the hand; what remains is surface sheen, which they call minor.
- As viewed, the printable lightness range is 10 to 90 (40 to 83 as
  measured); the source runs from 22 to 85, so shadows are no longer
  compressed.
- The first print's plan, judged as viewed, is predicted to differ from the
  source by 6.9 on average. Planned as viewed, the same image is predicted
  at 4.0 (flat) and 4.8 (relief). These are model predictions, not prints.
- Printed (the test sheet, 2026-12-08), the control panel is 3.5 from the
  source as seen, where the same crop of the first print is 12.5 and 12
  darker in lightness. The two were photographed under different light.
- Less smoothing (`--smoothness 0.25 --min-region 0.32`) printed 2.6
  lighter than the source and was predicted least well (3.0 against 2.0
  for the control).

## Known limits

- **Not yet judged by eye.** By measurement the print planned in as-viewed
  color is much closer to the source, but the measure itself assumes the
  as-viewed rendering, and the user liked the first print's contrast. The
  control panel beside the first print is the check.
- **Surface sheen is not rendered.** The preview shows a matte print; the
  user notes the difference and finds it minor.
- **White is left alone.** The rendering assumes paper white is still the
  viewer's white. A print viewed on its own may look lighter than drawn.
- **Dark stacks are the least certain.** Taking out the black level makes
  small errors in dark reflectances count for more, and clear filament over
  black is where the two photos so far disagree
  (see [optical model](optical-model.md)).
- **Detail.** Smoothing and segmentation remove organic texture. There is no
  single control for it and the defaults were tuned for few regions, not for
  look.
- A hue-preserving gamut compression was tried and removed; it made results
  worse.

## Tasks

- [x] Toe-and-shoulder tone fitting that leaves printable tones alone
- [x] Resolve the black level: the measured value is right, and the washed-out look was the preview's
- [x] Offer a preview with the print's black shown as black
- [x] Have the user judge the as-viewed preview against the print (2026-12-08: substantially closer)
- [x] Plan and judge error in as-viewed color, so shadows are not compressed for a gray that nobody sees
- [x] Measure a print planned in as-viewed color against the source (3.5, against 12.5 for the first print's crop)
- [ ] Have the user judge the control panel against the first print
- [ ] One "detail" control from smooth to detailed that sets the smoothing options together, for the UI slider
- [ ] Light-touch simplification before planning (edge-preserving smoothing, shadow reduction) as an option

## Open questions

- What should the detail control trade against: region count, print time,
  or predicted color error? All three are available as statistics.
- Should tone fitting consider chroma as well as lightness?
