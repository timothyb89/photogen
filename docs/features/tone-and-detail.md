# Tone and detail

How the image is prepared before planning and judged after: fitting its
tones to what the filaments can print, keeping contrast, and controlling how
much fine detail survives smoothing.

**Status:** plans are made and judged in as-viewed color, which the user
found substantially closer to the first print than measured color. A print
planned that way looks about the same to them as one planned the old way.
The smoothing defaults stand for a 0.4 mm nozzle.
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
  them. With the four charted filaments it is 4.7%. It is never taken as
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
- As viewed, the printable lightness range is 11 to 86; the source runs
  from 22 to 85, so shadows are no longer compressed.
- The first print's plan, judged as viewed, was predicted to differ from
  the source by 6.9 on average. Planned as viewed, the same image is
  predicted at 3.5 (flat) and 4.2 (relief) with the current calibration.
  These are model predictions, not prints.
- Printed (the test sheet, 2026-12-08), the control panel measures 4.8 from
  the source as seen and the same crop of the first print 12.7. **The user
  sees the two as about the same**, the control perhaps a little more
  detailed. Most of the measured gap is between the two photos, which were
  lit differently, not between the prints.
- Less smoothing (`--smoothness 0.25 --min-region 0.32`) printed lighter
  than predicted, was predicted least well (3.1 against 1.6 for the
  control), and largely looks worse to the user, who would keep it for a
  0.2 mm nozzle.

## Known limits

- **Planning in as-viewed color made no difference the user can see** on
  the frog, though it changed the plan's shadows. It is kept because the
  previews are right in it and nothing got worse.
- **"As seen" comparisons magnify the dark tones**, where photos are least
  reliable. Two photos of one stack differed by 8 in lightness that way.
- **Surface sheen is not rendered.** The preview shows a matte print; the
  user notes the difference and finds it minor.
- **White is left alone.** The rendering assumes paper white is still the
  viewer's white. A print viewed on its own may look lighter than drawn.
- **Dark stacks are the least certain.** Taking out the black level makes
  small errors in dark reflectances count for more, and clear filament over
  black is where the two photos so far disagree
  (see [optical model](optical-model.md)).
- **Detail.** Smoothing and segmentation remove organic texture, but at
  0.4 mm less smoothing prints worse, so the defaults stand. How much
  detail is worth keeping depends on the nozzle; 0.2 mm is untried.
- A hue-preserving gamut compression was tried and removed; it made results
  worse.
- **Hard shadows are planned as they are.** The shaded half of a face goes
  to near-black stacks. A trial (2026-12-17, scripts outside the tool)
  found that multiplying the photo by a gain from a model's shading layer
  makes such faces read in the predicted print, while predicted color
  error barely moves (7.1 to 6.9 and 4.9 to 4.4 on two photos); nothing of
  it is in the tool. The user calls it a viable path; 30% to 50% of the
  shading kept reads best to the agent.

## Tasks

- [x] Toe-and-shoulder tone fitting that leaves printable tones alone
- [x] Resolve the black level: the measured value is right, and the washed-out look was the preview's
- [x] Offer a preview with the print's black shown as black
- [x] Have the user judge the as-viewed preview against the print (2026-12-08: substantially closer)
- [x] Plan and judge error in as-viewed color, so shadows are not compressed for a gray that nobody sees
- [x] Measure a print planned in as-viewed color against the source (3.5, against 12.5 for the first print's crop)
- [x] Have the user judge the control panel against the first print (about the same, perhaps a little more detail)
- [x] Try less smoothing on a print at 0.4 mm (looks worse; the defaults stand)
- [ ] One "detail" control from smooth to detailed that sets the smoothing options together, with its range set by the nozzle
- [ ] Try the same crop with a 0.2 mm nozzle, with and without the extra detail
- [ ] Edge-preserving smoothing before planning, as an option
- [x] Try shadow reduction on photos with hard shadows on faces, with and without a model (2026-12-17: a gain from a model's shading evens faces and keeps dark things dark; a lift with no model grays them)
- [ ] Shadow reduction from a shading map with one strength control: the photo multiplied by a gain smoothed along the photo's edges, kept to the subject or off the sky
- [x] Have the user judge the trial's pictures (2026-12-17: a viable path; faces much clearer in the predicted print)
- [x] Try a shadow-removal network against it (2026-12-17: ShadowRefiner recolors more than it removes shadows; dropped)
- [ ] Print a photo planned with reduced shading beside the same photo planned as it is
- [ ] A helper that makes a photo's shading map with a model on this machine, once the user has settled which model may be used
- [ ] A shadow lift with no model, for where there is no shading map
- [ ] Simplify the background from the subject mask (muted, flattened or replaced), to spend fewer colors on it

## Open questions

- What should the detail control trade against: region count, print time,
  or predicted color error? All three are available as statistics.
- Should tone fitting consider chroma as well as lightness?
