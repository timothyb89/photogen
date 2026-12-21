# Optical model

Predicts the color of any stack of thin filament layers. Everything else
(planning, previews, chart design) depends on it.

**Status:** working and checked against a printed chart of mixes (1.9 on
average from optics that had not seen them) and two printed photos; its
form is kept as built.
**Code:** `optics.rs`, `recipe.rs` (`StackModel`), `filament.rs`.

## How it works

- Each filament has an absorption `k` and a scattering `s` per mm, for each
  of the three linear sRGB channels (a two-flux Kubelka-Munk model).
- A layer of given thickness has a reflectance `r` and transmittance `t` per
  channel. A layer over a backing of reflectance `Rg` shows
  `r + t² Rg / (1 - r Rg)`. A stack is that rule applied layer by layer from
  the surface the print lies on, through the base, upward.
- **Estimated optics** come from a filament's library color and TD. The color
  is taken as the reflectance of a thick sample, which fixes `k/s`; TD sets
  the scale, by requiring a layer of 0.1 x TD to hide a set share of what is
  beneath it. Both constants (`hiding_fraction` 0.1, `hiding_contrast` 0.2)
  are guesses.
- **Measured optics** from [calibration](calibration.md) replace the estimate
  when a filament has them.
- **Light passed through a stack** (`Passage`, for
  [rear-lit prints](lithophane.md)) follows each channel as two halves,
  which a filament may absorb unevenly: `k (1 + split)` and
  `k (1 - split)`, with their mean shown. A thick stack then passes more
  than one absorption per channel allows, and two filaments that favor
  opposite halves darken each other faster. `split` is none unless
  measured from thick wells lit from behind, and does not enter what a
  stack shows from the front.

## Results

From [findings](../findings.md), 2026-12-07:

- Estimated optics miss a printed chart by 18% reflectance (rms); fitted
  optics by 1.9%.
- The estimate was close for Cyan's hiding (21% guessed, 18% measured) and
  far off for Yellow's (25% guessed, 7% measured).
- On 68 printed mixes the model predicts color to 2.3 on average when its
  optics come from both charts (about 2.5 held out), against 14.0 from
  library values. Fitted to those mixes alone it reaches 2.3, which is its
  floor and about as well as two photos agree.
- Adding a surface-reflection term (one, or one per filament) or an
  internal-reflection term improved the floor by at most 0.1. None was
  adopted.

## Known limits

- **Surface reflection.** Light bouncing off the top surface adds 5 to 10%
  reflectance, depending on the lighting and the position in the photo. The
  model has no term for it, so it is folded into each filament's color.
  Black comes out as dark gray (lightness 40 as measured). A term in the
  model does not help, because the amount belongs to the lighting, not the
  filament. Plans and previews instead take the darkest printable tone for
  black (see [tone and detail](tone-and-detail.md)).
- **Color space.** Channels are linear sRGB. Saturated filaments sit at its
  edge, and mixing by channel in sRGB is a known weak point for combinations
  such as blue over yellow.
- **First layers.** Thin white over black hides less than the fitted curve
  allows.
- **Clear filament on top of black** is the least certain kind of stack.
  On the validation chart it printed lighter and grayer than predicted (by
  up to 8 after the joint fit); on the first photo print one layer of yellow
  over black printed darker than predicted (by 5). The photos disagree,
  which points at glare rather than the filament.
- **Light bleeding sideways** between neighbouring stacks is not modelled.
  It matters for photo prints, where most of the image is within a
  millimetre of an edge between stacks.
- **Fluorescence.** Translucent Yellow reads brighter than the white beneath
  it. Not representable; accepted as an error of 6 to 8% on thin yellow over
  white. Panchroma Yellow does the same in red light, by less (0.90 at two
  to six layers over a white of 0.82, 0.875 at sixteen).
- **Error figures next to black are fragile.** Colors are judged as seen,
  with the darkest tone taken for black, so a near-black area's figure
  swings on very little: a refit that moved Charcoal Black's thick color
  from #3f3f41 to #3d3e40 took a black ground's error from 4.2 to 7.3
  ([findings](../findings.md), 2026-12-18). The same small differences
  choose what is planned under an opaque top layer, where nothing shows.

## Tasks

- [x] Layer and stack model per linear sRGB channel
- [x] Optics estimated from library color and TD
- [x] Measured optics override estimates per filament
- [x] Decide from validation data whether to model surface reflection in the stack model (no: at most 0.1 better)
- [x] Decide from validation data whether to change color space now (no: the floor is at the photos' own repeatability)
- [ ] Account for thin first layers hiding less than the curve predicts
- [ ] Tune the color-and-TD conversion against the charted filaments (all ten are read with the TD1S; the color is the larger error, 8.6 at best with a published color against 4.2 with the chart's, so a better thick-sample color comes first; see [filament library](filament-library.md))
- [ ] Keep differences nobody can see from choosing what lies under an opaque layer, above all where the choice costs a filament change

## Open questions

- How well does taking the black level out of every stack describe what is
  seen? The user finds it substantially closer than measured color, with
  surface sheen the remaining difference. See
  [tone and detail](tone-and-detail.md).
- What should be taken for black when a set holds a saturated filament?
  The black level is the least that any stack reflects in any one
  channel, and a red or orange filament is darker than black in one
  channel: Panchroma Yellow, Red, Orange and Charcoal Black give 1.0%
  where the charted four give 4.7%, black then reads as lightness 34 of
  100, and a picture with shadows plans at 14.3 ([findings](../findings.md),
  2026-12-17). Most of it was that optics estimated from color and TD have
  no surface reflection where measured ones do: with Yellow and Red
  measured the same set gives 3.5%, black at lightness 24, and the picture
  plans at 7.1 (2026-12-18). What is left is the red's own darkness in
  blue. Prints with several filament sets avoid it between sets; one set
  does not.
- Three-channel mixing was good enough for greens from cyan and yellow on
  this chart. Whether it holds for magenta and for more saturated sets is
  untested.
