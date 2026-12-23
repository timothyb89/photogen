# Findings

A dated record of what was measured and what it showed. Feature documents
cite this file for their numbers. Add to it; do not rewrite history. When a
later result supersedes an earlier one, say so in the new entry.

Unless noted, experiments use the tree frog test image at the default print
size (180 mm wide, 450 x 300 pixels at 0.4 mm) and "error" is mean color
difference (100 x Oklab distance) between the predicted print and a
reference.

## 2026-12-07: first planning experiments, library values only

Filaments: Charcoal Black, Translucent Cyan, Translucent Yellow, Army Dark
Green, with optics estimated from library color and TD.

- Choosing each pixel's nearest stack with no smoothing gave 71,444 regions,
  64,307 of them under 1 mm², at error 2.5.
- Flat mode's default smoothing and clean-up brought that to 4,495 regions
  (121 small) at error 2.9.
- Restricting stacks to one slab per filament, with 10 layers, gave 3,769
  regions (51 small) at error 3.0.
- Translucent cyan, magenta and yellow with white, in a 0.4 mm stack, could
  only reach lightness 77 to 92: unusable.
- A hue-preserving gamut compression was tried and removed. It made results
  worse (error 2.9 to 4.8; flower petals turned olive, the frog grayed).
- Relief mode's first version, same filaments, three ramps: error 4.9 against
  flat's 2.9; with Translucent Natural in place of cyan, 3.4.

All of this rested on guessed optics and was overturned in part by the
measurements below.

## 2026-12-07: calibration chart, two photos

Chart: Charcoal Black, Cotton White, Translucent Yellow, Translucent Cyan;
76 x 68 x 2.6 mm; printed with black as the base because the tools were
loaded in a different order from the chart's. Photographed twice with a Canon
EOS M6 Mark II.

| | Photo 1 (`IMG_0808`) | Photo 2 (`IMG_0809`) |
|---|---|---|
| Light | warm, uneven, glare hotspot | 5000 K, uneven, shadow below chart |
| Paper level, share of sensor range | 4.7% | 15% |
| Lighting evenness across chart | 73% | 64% |
| Fit error (rms reflectance) | 1.7% | 1.9% |
| Error from color and TD alone | 18% | 18% |

`calibration.json` is from photo 2.

**Filaments, measured (photo 1 / photo 2):**

| Filament | One 0.08 mm layer hides: guessed | measured | Thick-sample color: library | measured (photo 2) |
|---|---|---|---|---|
| Charcoal Black | 99% | 100% / 99% | #1c1c1c | #454546 |
| Cotton White | 46% | 36% / 36% | #e6dddb | #fefaf1 |
| Translucent Yellow | 25% | 5% / 6% | #f6ff4f | #fcc236 |
| Translucent Cyan | 21% | 20% / 17% | #08abfb | #3b82c7 |

**What the photos showed about measuring:**

- A camera JPEG is unusable. Its contrast curve read black patches at 1.5%
  reflectance where the raw file gives 5.9%, and shifted mid-tones by 30 to
  60%.
- Desk lighting that looks flat is not. Brightness fell 35 to 40% across the
  chart in both photos. A plane fitted to the surrounding paper left the
  twelve identical white patches spread by 1.9%; a quadratic, 1.05%; a spline
  that also uses those patches as references removes the spread, and predicts
  a left-out patch to about 1%.
- White PLA is brighter than the paper it lay on, by about 6 to 10%.
- The two photos disagree by 3% reflectance (rms), mostly on the saturated
  filaments, because of the difference in light color.

**What the photos showed about the model:**

- Black reads 5 to 7% reflectance in both photos, hotspot or not. Most of
  that is light reflected off the top surface, which the model has no term
  for and folds into black's color.
- Thin white over black hides less than the model's curve allows (one layer
  measures 0.30 to 0.34; the fit says 0.37 to 0.38).
- Translucent Yellow reads brighter than the white beneath it at one or two
  layers, which suggests it fluoresces. The model cannot represent that
  (6 to 8% error on those patches).
- The saturated filaments sit at the edge of what sRGB can represent (the
  absorbed channel reads about 0.01).

## 2026-12-07: planning with measured filaments

Filaments: the four calibrated ones, black base.

- Flat mode can print lightness 39 to 90 (it was 23 to 89 from library
  values). The floor of 39 is the measured black.
- The filament set of the first experiments (black, cyan, yellow, dark
  green), with measured optics for the three that have them, can only print
  lightness 39 to 58: translucent filaments are far too clear to lighten a
  black base in five layers. The natural-looking prediction from library
  values (`out/frog/compare.png`) would not have printed as shown.
- With the library's black in place of the measured one, the prediction's
  darkest tones match the source (lightness 25 against 23.5) and error
  against the source is 3.7. The measured black's floor of 39 is therefore
  the main source of low contrast in previews.

## 2026-12-07: relief segmentation

Relief mode, three ramps, measured filaments.

| | Regions | Under 1 mm² | Error vs fitted target |
|---|---|---|---|
| Per-pixel ramp choice (before) | 2,938 | 1,454 | 3.7 |
| Speck removal only | 1,480 | 0 | 3.8 |
| Segmentation and speck removal | 823 | 0 | 3.8 |

On the mountain lake image the same change took regions from 4,023 to 3,285
at unchanged error; most of its regions come from height contours in fine
detail.

Per-pixel smoothing by iterated local improvement had no measurable effect at
any strength, because it cannot move a whole blob. Graph cuts can.

## 2026-12-07: tone fitting

Scaling the image's whole lightness range into the printable range lifted
every mid-tone: the predicted median lightness was 66 against the source's
57. Bending only the out-of-range end (a toe and shoulder) gives a median of
55.

| | Error vs source, before | after |
|---|---|---|
| Flat | 8.7 | 5.0 |
| Relief | 9.0 | 5.4 |

After the change, flat mode on the frog has 2,965 regions (34 small) and
relief 910 (none small). Shadows still stop at lightness 39.

The user's assessment of the result: mid-tones are better but contrast is
still poor, and the earlier library-value render reads more natural, partly
for contrast and partly because smoothing removes organic texture.

## 2026-12-07: validation chart

Chart: 112 x 74 x 2.6 mm; 41 flat-style and 27 relief-style mixes; 15 white
and 8 black reference patches; the slicer's estimate matched the 2.5 hour
guess. In a simulated print, predictions match to 0.1. Real results pending.

## 2026-12-07: validation chart, printed and read

Photo: `IMG_0816`, raw, 5000 K. Paper at 9.5% of the sensor's range;
lighting evenness 53%. The tool strip confirmed the tools were loaded in the
chart's order.

**A reading bug came first.** `tools/develop_raw.py` put the typical paper
at 80% of the file's range. In this photo the brightest area was 1.64 times
the typical paper, so 18% of the developed image, including the white
reference patches, was cut off at white. The whites read too dark and every
mix too bright against them: the first read gave a mean predicted-against-
printed difference of 6.1, which was wrong. The helper now puts the
brightest part of the chart and its surroundings at 85%, and the reader
reports patches at the file's maximum. The two calibration photos had been
clipped as well (2.6% and 3.1% of the image); developed again, photo 2's fit
is still 1.9% and no measured thick color moved by more than 4 in 255.

**Predicted against printed color of the 68 mixes** (measurements from the
photo, predictions from optics fitted to the step chart alone):

| | Mean | Median | 95% under | Worst |
|---|---|---|---|---|
| Flat-style (41) | 2.4 | 1.6 | 5.7 | 10.0 |
| Relief-style (27) | 3.8 | 2.6 | 10.5 | 11.0 |
| All mixes | 3.0 | 2.3 | 9.7 | 11.0 |
| All, from library color and TD alone | 14.0 | 12.5 | 24.7 | 30.8 |
| All, optics refitted to this chart | 2.3 | 1.9 | 5.2 | 7.2 |

- The white references had to be scaled by 1.05 to 1.07 to match the
  calibrated white. Two photos on the same paper differ in scale by about
  5%, so the paper is not a dependable absolute reference.
- The worst mixes are all clear filament on top of black, printed lighter
  and grayer than predicted: for example 15 black, 2 yellow, 3 cyan printed
  #738d86 against a predicted #447472.
- The eight black references read 6.8 to 10.2% reflectance depending on
  position (highest at the left and right edges), against 5.9% calibrated.
  Light reflected off the top surface is real, varies with where the lights
  are, and differs between photos.

**Model variants.** Tried in a scratch port of the model (not in the
repository), each fitted to the step chart and scored on the mixes (mean
difference), then fitted to the mixes themselves:

| Variant | Step chart to mixes | Fitted to mixes |
|---|---|---|
| As built | 2.98 | 2.27 |
| One surface-reflection term | 2.97 | 2.27 |
| A surface term per top filament | 2.85 | 2.18 |
| Internal reflection (Saunderson) | 2.84 | 2.25 |
| Both of the last two | 2.74 | 2.17 |

No variant earns its extra parameters. The model as built is within 0.1 of
the best of them, and its floor of about 2.3 is close to how well two photos
of one chart agree. Matching the black references as well as the white ones
when reading (no model change) takes the mean to 2.75 and relief-style mixes
from 3.85 to 3.19, so part of the remaining error is glare in this photo
rather than the model.

**Fitting both charts together** (`photogen fit`, step chart first, each
later photo given its own exposure):

| Reading | Patches | Fit error (rms reflectance) | Mean difference | 95% under | Exposure (r / g / b) |
|---|---|---|---|---|---|
| Step chart, `IMG_0809` | 72 | 2.4% | 2.0 | 4.8 | 1 |
| Validation chart, `IMG_0816` | 95 | 3.5% | 2.1 | 5.9 | 1.042 / 1.031 / 1.028 |

The step chart alone fitted to 1.9%; sharing optics with the mixes costs it
0.5%. With the joint optics the validation mixes read:

| | Mean | Median | 95% under | Worst |
|---|---|---|---|---|
| Flat-style | 2.1 | 1.8 | 4.7 | 6.8 |
| Relief-style | 2.6 | 1.7 | 7.7 | 7.9 |
| All mixes | 2.3 | 1.8 | 6.2 | 7.9 |

Those mixes were part of the fit, so the table flatters it. A held-out
estimate (scratch analysis: fit the step chart plus half the mixes, score
the other half, twelve splits) gives mean 2.5 against 3.0 for the step chart
alone, 95% under 6.4 against 8.1, relief-style 2.9 against 3.8, flat-style
2.3 against 2.4.

What moved: the clear filaments scatter more than the step chart alone
suggested, so they are lighter over black, and one layer of black hides
completely.

| Filament | One 0.08 mm layer hides | Thick-sample color |
|---|---|---|
| Charcoal Black | 100% | #484649 |
| Cotton White | 37% | #fef8f0 |
| Translucent Yellow | 7% | #fac248 |
| Translucent Cyan | 18% | #4a8bc9 |

`calibration.json` is now this joint fit, superseding the photo-2 values in
the calibration entry above.

Against the bar proposed in the roadmap (mean under 3, 95% under 6):
flat-style mixes pass; relief-style mixes pass on the mean and miss on the
tail; all mixes together are at 2.3 and 6.2 in-sample, about 2.5 and 6.4
held out.

## 2026-12-07: planning with the jointly fitted filaments

Frog, the four measured filaments, black base. These supersede the region
counts and errors in the tone fitting entry.

| | Regions | Under 1 mm² | Error vs source | Error vs fitted target |
|---|---|---|---|---|
| Flat | 2,580 | 20 | 5.3 | 3.7 |
| Relief | 956 | 2 | 5.6 | 3.9 |

Flat mode's printable lightness is 40 to 90. The floor is unchanged: black
has now measured 5 to 10% reflectance in three photos.

## 2026-12-07: choosing the first photo prints

Frog, the four measured filaments (joint calibration), default settings.
Predictions, not measurements.

| Mode | Base | Regions (under 1 mm²) | Error vs source | Note |
|---|---|---|---|---|
| Flat | black | 2,580 (20) | 5.3 | lightness 40 to 90 |
| Flat | white | 2,197 (21) | 5.5 | lightness 40 to 96 |
| Relief | black | 956 (2) | 5.6 | mean height 0.34 mm, tallest 1.44 mm |
| Relief | white | 1,049 (0) | 8.3 | mean height 1.13 mm; 40 tool changes against 27 |

A black base was chosen for both. Relief on white needs three times the
material and is much worse, because this image is mostly dark and mid-toned.
Relief on black builds its tones from clear filament over black, which is
the kind of stack the validation chart predicted least well, so this print
tests it directly.

Exported with `--frame` to `out/first-print/frog-flat.3mf` and
`frog-relief.3mf`: 188 x 138 mm, tools 1 black, 2 white, 3 yellow, 4 cyan.
The slicer reads both as manifold solids of the expected size.

## 2026-12-07: print time of the first photo prints

The slicer estimated a little over 4 hours for the 188 x 138 mm print on a
1 mm base (reported by the user; the guess had been 2.5 to 3). With a
0.2 mm first layer and 0.08 mm layers, a 1 mm base is ten thin solid layers
under five color layers, so two thirds of a flat print's layers are base.

A 0.6 mm base (first layer plus five thin layers) removes five of them. The
base is black, which hides completely in one layer, so the plan and its
predicted error are identical (flat 5.3, relief 5.6). Printed volume falls
from 36.3 to 25.9 cm³ for flat and 35.0 to 24.6 cm³ for relief.

At 150 mm wide (375 x 250 pixels) the predicted error is unchanged and
regions fall with the area: flat 1,903, relief 651; volume 18.6 and 17.7 cm³.

Exported as `frog-{flat,relief}-{180,150}-thin.3mf` in `out/first-print/`.
Slicer times for these are not yet known.

## 2026-12-08: first photo print (flat frog)

Print: `frog-flat-180-thin.3mf`, 188 x 138 x 1.0 mm, black base, the four
measured filaments, default smoothing. Photo: `IMG_0819`, raw; paper at
10.7% of the sensor's range; lighting evenness 42%.

**The user's assessment (of the print in hand):**

- The greens are much truer than the preview suggested, with far better
  contrast and none of its washed-out look.
- The highlights, where opaque white is the top layer, look as predicted,
  but they jar against the rest because the shadows and mid-tones came out
  so much better than expected. Cotton White's low TD may be the wrong
  white for this.
- Apart from the highlights the print has a pleasant oil-painting look. A
  0.2 mm nozzle would probably move it toward a photograph. A worthwhile
  first result.

**Two reading faults found and fixed first.**

- The camera corrects lens distortion in its JPEGs but not in raw files. The
  print nearly fills the frame, and its straight sides bowed by 2.6 pixels
  (rms, in the developed image); the charts, small and central, bowed by 0.6
  and 1.0. `tools/develop_raw.py` now measures the bow of the outline and
  straightens the photo (to 0.3 to 0.4 pixels). Re-reading both charts from
  straightened photos changed their results by 0.1 at most.
- The corner finder took the median of the photo for paper, which fails
  when the print fills the frame, and fitted its lines on full-resolution
  noise. It now works on the shrunk image and falls back to rough corners if
  the sides are not straight.

**Printed against predicted** (`photogen compare`; measurement from the
photo, prediction from the joint calibration):

| | Mean | Median | 95% under |
|---|---|---|---|
| 24 stacks with enough area to measure cleanly (21% of the image) | 5.1 | 4.3 | 16.2 |
| The same from library color and TD | 16.3 | 16.5 | 28.5 |
| Whole image, pixel by pixel | 5.2 | 4.5 | 12.2 |
| Whole image, both smoothed over 1 mm | 4.7 | 4.1 | 9.9 |

- Measured on paper, the print is 1.6 darker and 0.7 less colorful than
  predicted, on average. The preview's colors were about right as
  measurements.
- The largest stack, one layer of yellow over black, printed darker than
  predicted (#4a4e3d against #585b49). On the validation chart, clear
  filament over black had printed lighter than predicted. The two photos
  disagree about these stacks, which supports glare as the cause there.
- White-topped stacks matched to 1 to 2.
- Fitting the print's measurements together with both charts did not
  predict the print better (stacks 4.9, whole image 4.9), so
  `calibration.json` stays a fit of the two charts (re-read from the
  straightened photos).
- Only a fifth of the image is far enough from an edge between stacks to
  measure a stack on its own. The rest is where light bleeds between
  neighbours, which the model does not describe.

**Why the preview looked washed out.** The model and the measurement agree,
and the user and the camera's JPEG agree with each other, so the difference
is in how a measurement is shown. Black filament reflects about 6% measured
against white paper, most of it off the surface. Drawn literally on a
screen, that is a dark gray and every color above it is diluted. A person
holding the print takes its black for black. Subtracting the print's
darkest tone before display (`as-viewed.png`) turns the same prediction
into deep, saturated greens much like the photo. Whether that rendering
matches the print in hand is for the user to judge.

**Seen in the photo, not yet measured:** single thin white layers over dark
show the diagonal print lines, with the dark showing between them.

## 2026-12-08: planning in as-viewed color, and a four-panel test sheet

**The user's judgment.** With the print in hand, the as-viewed rendering is
"substantially closer to the real result" than the measured-color preview.
The main remaining difference is surface sheen, which they call minor.

**What changed.** The stack model now gives every stack a color as viewed:
its reflectance with the black level taken out. Planning, tone fitting and
error against the source all use it. The black level is the least any
printable stack reflects in any channel, 6.2% for Charcoal Black, Cotton
White, Translucent Yellow and Translucent Cyan on a black base (the same
value in both modes). The rendering the user judged subtracted the darkest
stack channel by channel; this subtracts one level from all channels, which
differs by well under 1% reflectance for this black.

**Predictions** (model, not prints), frog at 180 mm, those filaments,
0.6 mm black base, defaults otherwise:

| Plan | Judged as measured | Judged as viewed | Regions |
|---|---|---|---|
| Flat, planned in measured color (the first print) | 5.4 | 6.9 | 2,580 |
| Flat, planned as viewed | | 4.0 | 3,003 (64 under 1 mm²) |
| Relief, planned as viewed | | 4.8 | 768 (2 under 1 mm²) |

- Printable lightness is 10 to 90 as viewed against 40 to 83 as measured;
  the source runs from 22 to 85. Shadows are no longer compressed, and the
  blurred dark background keeps its tones where the first print's went to
  solid black.
- The first row's figures come from re-deriving the first print's colors
  from its saved description and `calibration.json` in a script; the tool
  had reported 5.3 for the same plan.
- Re-running `compare` on the first print's photo after these changes gives
  the same figures as before (stacks 5.1, whole image 5.2, smoothed 4.7).

**The test sheet.** Four prints of one crop of the frog (its head and the
leaf behind it; `--crop 0.18,0.2,0.68,0.7 --width-mm 90`, so the scale is
that of the first print), laid out by `photogen sheet` as
`out/second-print/frog-plate.3mf`, 190 x 140 x 2.2 mm:

| Panel | Differs from the control by | Predicted error as viewed | Regions |
|---|---|---|---|
| control (top left) | flat, defaults | 3.7 | 1,029 (18 under 1 mm²) |
| covered (top right) | `--cover "cotton white"` | 4.1 | 788 (18) |
| detail (bottom left) | `--smoothness 0.25 --min-region 0.32` | 3.4 | 3,792 (2,494) |
| relief (bottom right) | `--mode relief`, up to 1.6 mm | 4.3 | 352 (0) |

- Covering white lowers the lightest printable tone from lightness 90 to
  86, and the leaf's highlights take a cyan tint in the preview.
- The relief panel's ramps use no black filament and end in opaque white.
- **Print time is a guess.** The slicer gave a little over 4 hours for the
  first flat frog on a 1 mm base, which is 4,151 cm² of layer area; the
  0.6 mm version that was printed is 2,854 and the sheet is 2,954, of which
  95 is relief above the flat prints' height. By area that is about 3 hours;
  the relief panel's 15 extra layers and the detail panel's small regions
  will add to it. The slicer's figure is the one to trust.

## 2026-12-08: the four-panel sheet printed and read

Photo `out/IMG_0821.CR3` of the sheet above, taken a new way: camera on a
tripod with a ring light, where earlier photos were hand-held from above
with light from the side. Read with `photogen compare` against
`out/second-print/frog-plate.print.json` and the joint calibration.

**The photo method**, by the reader's own figures (0819 is the first
print's photo, the old way):

| | IMG_0821 (tripod, ring light) | IMG_0819 (hand-held, side light) |
|---|---|---|
| Lighting evenness across the references | 82% | 42% |
| Variation among identical patches, of paper white | 1.7% | 2.7% |
| Scale to match the frame's white band (red / green / blue) | 1.183 / 1.147 / 1.104 | 1.055 / 1.049 / 1.009 |
| Black tool swatch (calibrated black is 6.2 to 6.8%) | 6.2% | 5.5% |
| Blue reflected by yellow-topped stacks (the model says 6.6%) | 8.0 to 12.6% | 5.8 to 9.5% |
| Yellow and cyan tool swatches against prediction | 0.03 to 0.07 lighter in every channel | within 0.03 |
| Paper, of the sensor's range | 17.5% | |
| Print's width in the frame | 42% | 75% |

- The white gutters inside the image read within 1% of the frame's band on
  average once the lighting is flattened, and within 3% everywhere. This is
  the first check that lighting estimated from a print's edge holds in its
  middle.
- The ring light puts a little more glare on glossy translucent filament
  (the blue under yellow, and the two swatches) and none to speak of on the
  matte black and white.
- The stack of one yellow layer over black is in both prints. It read
  0.100 / 0.109 / 0.083 here and 0.068 / 0.076 / 0.047 in the first photo;
  the model says 0.098 / 0.105 / 0.067. The print and the photo method both
  changed between the two, so which one moved it is not known.
- The white band reads 9% darker against the paper than in the first photo,
  and the scale differs by channel. The band, not the paper, sets the
  scale, so the readings do not depend on it.

**Printed against predicted**, in measured color unless marked:

| | Measured stacks | Mean | Pixel by pixel | Smoothed over 1 mm | As seen, smoothed |
|---|---|---|---|---|---|
| Whole sheet | 33 | 1.7 (15.2 from library values) | | | |
| control | 13 | 2.3 | 3.1 | 2.0 | 2.8 |
| covered | 15 | 1.9 | 3.1 | 2.3 | 3.1 |
| detail | 9 | 3.2 | 4.5 | 3.0 | 4.2 |
| relief | 12 | 2.5 | 3.1 | 2.3 | 3.4 |
| First print (IMG_0819), for comparison | 24 | 5.1 | 5.2 | 4.7 | 8.1 |

- "As seen" takes the black level out of both before comparing, which is
  the color plans now aim at. `compare` reports it from this date.
- The detail panel printed 1.4 lighter and 1.0 less colorful than
  predicted; the others 0.5 to 1.0 darker. Its regions are mostly too small
  for the model, which knows nothing of light spreading sideways.
- A quarter of the relief panel is measurable stack by stack, against an
  eighth of the flat control.
- Optics refitted to this print alone reach 1.3, so the calibration is
  close to the best this model can do here.

**Printed against the source photo**, as seen and smoothed over 1 mm
(a script outside the tool; the first print is its matching crop, from the
other photo):

| | Mean | 95% under | Lightness | Colorfulness |
|---|---|---|---|---|
| First print, same crop | 12.5 | 24.1 | -12.3 | 0.0 |
| control | 3.5 | 9.0 | -0.9 | -0.6 |
| covered | 3.9 | 7.5 | -0.5 | -0.2 |
| detail | 4.8 | 13.8 | +2.6 | -1.4 |
| relief | 3.4 | 7.0 | +0.1 | -1.1 |

- The model had predicted 3.7, 4.1, 3.4 and 4.3 for the four panels
  (pixel by pixel, unsmoothed).
- By this measure planning in as-viewed color moved the print far closer
  to the source, nearly all of it in lightness: the first print is much
  darker than the source once its black is taken for black. The measure
  assumes the as-viewed rendering is right, and the user liked the first
  print's contrast, so their eye on the control panel beside the first
  print is the real test.
- In the camera's JPEG the covered panel's highlights are plainly light
  blue, as its preview showed.

## 2026-12-08: both charts re-photographed, a new calibration, and the panels judged

Photos `out/IMG_0824.CR3` (the step chart, upside down in the frame, so its
corners were given in the chart's order) and `out/IMG_0826.CR3` (the
validation chart), both on the tripod with the ring light. Paper sits at
34.5% and 26.7% of the sensor's range; lighting evenness is 93% and 92%;
identical patches vary by 1.2% and 1.5% of paper white.

**The two charts agree far better under one light.** Color difference over
the validation chart's 68 mixes, mean and 95% under:

| Optics from | Old photos (0809, 0816) | New photos (0824, 0826) |
|---|---|---|
| The step chart alone (a true hold-out) | 3.0 / 9.7 | 1.9 / 3.8 |
| ... its flat-style / relief-style mixes, mean | 2.4 / 3.8 | 1.8 / 2.0 |
| Both charts together | 2.3 / 6.2 | 1.5 / 3.1 |
| Refitted to the mixes alone (the model's floor) | 2.3 / 5.2 | 1.5 / 2.9 |

- The step chart fits to 1.1% reflectance (1.9% from the old photo).
- The tail of clear filament over black is gone, so it belonged to the old
  photos, as suspected, and not to the model or the filament.
- The step chart alone now meets the bar proposed for phase 1 (mean under
  3, 95% under 6) on mixes it has not seen.
- The old calibration predicts the new validation photo to 1.9 / 4.1.

**Choosing a calibration.** Three candidates, tested on the sheet's photo
(same light) and on the first print's photo (old light):

| Calibration | Sheet, measured stacks | Sheet panels, smoothed (control / covered / detail / relief) | First print's photo, smoothed |
|---|---|---|---|
| Old: two charts, side light | 1.7 | 2.0 / 2.3 / 3.0 / 2.3 | 4.7 |
| Two charts, ring light | 2.5 | 2.0 / 2.3 / 3.7 / 2.5 | 3.9 |
| Two charts and the sheet, ring light | 1.8 | 1.6 / 2.0 / 3.1 / 2.0 | 4.0 |

- The third is adopted as `calibration.json`. One set of optics fits all
  three photos: step chart 1.4 on average, validation chart 1.3, the
  sheet's frame and stacks 1.0, with exposures within 2.2% of each other.
- Only the first print's photo lies outside its data, and it predicts that
  better than the old calibration did (4.0 against 4.7 smoothed; 6.3
  against 8.1 as seen).
- Adopted values, thick-sample color and how much one layer hides: Charcoal
  Black #3f3d40, 100%; Cotton White #eeebe5, 31%; Translucent Yellow
  #e3b744, 7%; Translucent Cyan #3d84c0, 19%. The whole scale is lower than
  the old calibration's because the paper under the charts differs; paper
  is assumed to reflect 85% in both.
- With it the black level is 4.7% (6.2% before), printable lightness is 11
  to 86 as seen, and the frog is predicted at 3.5 from the source in flat
  mode (3,019 regions) and 4.2 in relief (769).
- The sheet's panels match it to 2.2, 2.6, 4.1 and 2.8 as seen.

**The same stack does not read the same everywhere.** Four black layers
under one of yellow fills the dark background of three panels. In the sheet
photo it reads 0.082 / 0.091 / 0.070 and 0.080 / 0.089 / 0.067 in the two
top panels and 0.105 / 0.114 / 0.093 in the bottom left one. The frame's
black outline reads from 5.6% to 8.2% around its length. That is a color
difference of about 4 between identical dark stacks. Whether it is glare
that varies with position or something in the print is not known. It is
the limit of what one photo says about dark tones, and it is larger than
the differences between the calibrations above.

**The user's judgment of the four panels**, print in hand:

- Control: about the same as the first print, perhaps with a little better
  detail in the smaller print.
- Covered: a bit less jarring, at least on this image. The translucent
  layer also filled gaps in the white (the extrusion multiplier may need
  work), an incidental improvement.
- Detail: largely looks worse, perhaps in part from the extrusion
  multiplier. Best kept for a 0.2 mm nozzle.
- Relief: interesting but a bit odd on this photo. With segmentation and
  depth mapping, and texture added deliberately where it makes sense, it
  could be consistently interesting. As it is, it degrades the color
  blending and should not be the default.

**A correction to the entry above.** It measured the control panel at 3.5
from the source and the first print's matching crop at 12.5, and read that
as planning in as-viewed color bringing the print much closer. The user
sees the two as about the same. With the new calibration the figures are
4.8 and 12.7, with the first print 12.6 darker in lightness. Most of that
gap is between the two photos, not the two prints: the background stack
named above read 0.076 (green) in the first photo and 0.091 to 0.114 in
the second, which alone is about 8 in lightness once the black level is
taken out. Comparisons "as seen" across photos taken differently are not
to be trusted in the dark tones.

## 2026-12-09: would another Polymaker filament help?

A prediction from the model on vendor values, not a print. Polymaker's
sheet of hex colors and TDs (`Hex and TD Info.xlsx`, the user's copy) lists
101 plain PLA colors with a TD once duplicates and effect filaments (silk,
starlight, marble, glow and the like) are left out. The user owns 22 of
them. Each of the other 79 was added to the owned 22 in turn, and
`photogen suggest` (flat mode, five layers, no calibration, so that every
filament is judged from the same sheet) found the best set of four that
includes it, for each of the four test images.

| Image | Best owned set, mean error | Best gain from one more filament |
|---|---|---|
| Amaryllis | 4.2 | 0.3 (2.0 from Neon Yellow, which fluoresces and is outside the model) |
| Francolin | 2.4 | 0.2 |
| Panixersee | 2.5 | 0.3 |
| Frog | 3.9 | 0.5 (Translucent Grey) |

- Neon Yellow aside, no filament gains more than 0.5 on any image, and
  none gains on average across the four. Translucent Grey is the only translucent color Polymaker
  lists that the user does not own.
- Polymaker's sheet offers nothing between its translucent line (TD 7.8 to
  21) and its ordinary colors (TD 4.3 and under), and no white more
  translucent than Cotton White.
- The sheet and the user's HueForge library disagree about the same
  filaments: Cotton White 4.1 against 2.5, Translucent Cyan 8 against 5.3,
  Translucent Yellow 14 against 9.2, Translucent Natural 21 against 35.
- Vendor values predicted the four charted filaments poorly (see the
  entries above), so this ranks candidates loosely at best. What it does
  support is that the library is not short of colors; it is short of
  measurements, with 4 of 22 charted.

## 2026-12-09: the planning job gives the same prints

`simulate` now plans through `job::run` in the core. Run five ways before
and after the change (the frog flat, in relief, and as a framed crop with
slab order and covered white; the Panixersee flat from library values with
dithering, four layers and 0.6 mm pixels, and in relief with two ramps
over twelve layers), it wrote the same 81 files byte for byte: what it
prints, every preview and layer picture, both 3MFs and both print
descriptions.

## 2026-12-09: depth texture under flat color, and a sheet to print

Predictions from the model, not prints. The frog crop of the last sheet
(`--crop 0.18,0.2,0.68,0.7 --width-mm 90 --base-thickness 0.6`, Charcoal
Black, Cotton White, Translucent Yellow, Translucent Cyan, the calibration
of 2026-12-08), planned level and with the base raised under the colors by
a depth map.

**The depth map** is from Depth Anything V2 Small, run on this machine by
`tools/depth_map.py` (the model saw the photo at 784 x 518). Looked at, it
is right way round and plausible: the blurred background farthest, the
leaf between, the frog nearer, and the leaf in front of the frog nearest of
all. Within the frog there is little difference, so in the crop the frog
is two near-level plateaus (head, then body) above the leaf.

**Colors are untouched and the layers fragment.** Raising each stack on
the base's own filament leaves the predicted error against the source at
3.4, as level. But a printed layer now cuts each band of height through
its stacks at a different depth, and where bands meet that leaves slivers:

| Texture | Regions | Under 1 mm² | Error, mean / 95% under | Tool changes |
|---|---|---|---|---|
| none (level) | 1,053 | 30 | 3.4 / 8.1 | 20 |
| 0.48 mm, stacks only raised | 1,740 | 635 | 3.4 / 8.1 | 41 |
| 0.8 mm, stacks only raised | 2,219 | 1,022 | 3.4 / 8.1 | 57 |
| 1.2 mm, stacks only raised | 2,771 | 1,495 | 3.4 / 8.1 | 76 |
| 0.48 mm, slivers absorbed | 1,112 | 32 | 3.5 / 8.8 | 41 |
| 0.8 mm, slivers absorbed | 1,186 | 35 | 3.6 / 9.2 | 57 |
| 1.2 mm, slivers absorbed | 1,280 | 64 | 3.7 / 9.7 | 75 |

- Absorbing regions under 1 mm² into their surroundings within each
  printed layer, as the level planner already does within each stack
  layer, brings small regions back to the level print's count for 0.1 to
  0.3 more error. This is what the tool now does.
- Keeping the height field's steps sharp did not help: with no blur, or
  with a median filter, 0.8 mm still left 2,073 to 2,082 regions and 884 to
  894 small. The slivers come from bands of height crossing regions of
  color, not from soft edges.
- Absorbing only where it costs little color leaves most slivers: 336
  small at a limit of 5 per pixel, 179 at 10. Beside a step, though, a
  sliver's only neighbour can be the black base under the taller column:
  with the sharper height field and no limit, one pixel went wrong by 71.
  The limit is 20, which gives the same plan as no limit in the table's
  0.8 mm run.
- With `--order slabs` the 0.8 mm texture gives 781 regions (73 small) at
  4.2 error; with `--cover "cotton white"`, 979 (91 small) at 4.4.
- Tool changes rise with the layers, since every printed layer can hold
  every filament.

**The sheet.** `out/third-print/frog-texture-plate.3mf`, 190 x 140 x
2.2 mm: the crop level (top left) and with 0.48 mm (top right), 0.8 mm
(bottom left) and 1.2 mm (bottom right) of texture. Snapmaker Orca reads
it as a manifold solid of that size.

| Panel | Layers above the base | Layer area |
|---|---|---|
| level | 5 | 594 cm² |
| 0.48 mm | up to 11 | 769 cm² |
| 0.8 mm | up to 15 | 888 cm² |
| 1.2 mm | up to 20 | 1,035 cm² |
| Whole sheet, frame included | | 3,835 cm² (the last sheet: 2,954) |

- By layer area the sheet is 30% more printing than the last one. Its
  time is the slicer's to say.
- The sheet's description gives all four panels the same colors in its
  preview, so a photo can be compared with it as before.

**A second image would need other filaments.** With the four charted
filaments at 90 mm wide, the model predicts 4.5 from the source for the
francolin (its orange head turns olive), 6.0 for the Panixersee stream and
7.2 for the amaryllis, against 3.5 for the whole frog. The sheet stays
with the frog so that texture is the only thing that varies.

**Prints without texture are unchanged.** The five runs of the entry above
wrote 79 of their 81 files byte for byte as before; the two that differ
are what the relief runs print, which now also name a `shaded.png`.

## 2026-12-09: the texture sheet sent to the printer

The user sliced `frog-texture-plate.3mf` and started it: about 5 hours by
the slicer's estimate, for 3,835 cm² of layer area. With the job sent,
the user finds the depth map "translated well to the print". The finished
print is still to come.

Moving export into the planning job and file handling into `photogen-io`
changed no output: the five `simulate` runs wrote the same 83 files byte
for byte, and `sheet` rebuilt the plate's 3MF, description and preview
byte for byte.

## 2026-12-09: how long planning takes on the desktop

Wall time of one whole `photogen simulate` run on the user's desktop, from
start to the last picture written, reading the 5,221 x 3,480 frog JPEG
each time; one run each, release build, the four charted filaments:

| Print | Time |
|---|---|
| Flat, 180 mm wide | 0.8 s |
| Flat, 90 mm wide | 0.6 s |
| Flat, 180 mm, with 0.8 mm of texture | 1.1 s |
| Relief, 180 mm | 3.6 s |

Reading the photo and writing the pictures are inside these figures, so
planning itself is less. It supersedes the earlier guess of "a few
seconds" for the default print.

## 2026-12-09: subject masks from three models

`tools/subject_mask.py` run on the four test images with each of three
salient-object models, on the CPU; masks judged by eye at about 450 px.

| Model | File | Frog | Francolin | Amaryllis | Stream (no subject) | Time |
|---|---|---|---|---|---|---|
| BiRefNet lite, 16-bit | 115 MB | frog alone, clean | whole, with legs and beak | whole, clean | nothing marked | 3.8 s |
| IS-Net general use | 176 MB | frog, with a speck and a hole | whole, speckled inside | one bud gray | faint texture | 0.3 s |
| U²-Net | 176 MB | frog, fuzzy on top | whole, soft, a trail at the feet | whole, soft | the white water marked | 0.1 s |

- BiRefNet lite is the helper's default. Its 32-bit file (224 MB) gives
  masks within 2 levels of 255 of the 16-bit one.
- None keeps fine parts such as the frog's toes.
- The full BiRefNet (490 MB at 16 bits) was not run.

**Licences, as read on 2026-12-09.** BiRefNet's repository and the lite
model's cards state MIT, for code and weights alike. The model was trained
on DIS5K. That dataset's terms of use, read in full, say it "is available
for non-commercial use in research or educational purpose" and that
"commercial use of this dataset is prohibited even after copying, editing,
processing or any operations of this database". They do not mention
trained models. IS-Net was trained on the same data; its authors and
U²-Net's license their code under Apache-2.0 and state no licence for
their weights, and the copies fetched are third parties' conversions
tagged Apache-2.0. Models found under AGPL, OpenRAIL or non-commercial
licences (BRIA's RMBG among them) were left out.

## 2026-12-09: where a browser page could fetch a model from

Response headers for a download requested as a page on another site would
request it (`curl -I` with an `Origin` header):

- Hugging Face, the 115 MB BiRefNet lite file: the redirect and the file
  itself both carry `Access-Control-Allow-Origin`, and ranges are
  accepted. A browser page can fetch it.
- A GitHub release download (another project's, as a sample): no such
  header on the redirect or the file. A browser page cannot.

## 2026-12-09: the desktop screen against the command line

The egui planning screen, rendered to pictures by its screenshot test with
the frog, the four charted filaments, the calibration and default
settings. Its statistics are `simulate`'s line for line: 180 x 120 mm, 450
x 300 px, 312 printable colors, lightness 11 to 86, black level 4.7%, 224
stacks, error 3.5 mean, 3.1 median, 95% under 7.9, worst 30.4, and 3,019
regions (71 small) with 20 tool changes.

Planning alone, timed inside the screen's planning thread and so without
reading the photo: 0.3 s for the default flat frog, 0.5 to 0.7 s with
0.8 mm of texture, 3.4 to 5.6 s in relief. These were measured by the
subagent that built the screen; the three screenshots checked afterwards
show 0.3 s, 0.5 s and 3.4 s in their status lines.

## 2026-12-09: cutting the frog out

Predictions from the model; nothing printed. The whole frog image at
180 mm wide with the four charted filaments and the calibration, cut to
its subject with `simulate --keep`.

**With the model's mask** (`tools/subject_mask.py`, BiRefNet lite), a
1.5 mm border and a 0.6 mm base:

- The subject is 22.2% of the image, in one piece. Parts under 1.2 mm
  wide are dropped. The border is Cotton White, the lightest neutral
  filament of the four.
- Color error over the subject: mean 3.4, median 2.9, 95% under 8.2,
  worst 30.3. 923 regions, 22 small; 20 tool changes.
- The exported piece is 127 x 62 x 1.0 mm and 5.3 cm³, and Snapmaker Orca
  reads it as a manifold solid.
- Looked at, the outline is smooth and the border even all the way round.

**With a rough mask made from the depth map** (17.7% of the image; the
subagent that built cutouts ran these, on a 1 mm base):

| Cutout | Error, mean / 95% under / worst | Regions (small) | Tool changes |
|---|---|---|---|
| Level, no border | 3.5 / 8.3 / 30.3 | 816 (16) | 20 |
| Level, 1.5 mm border | 3.5 / 8.3 / 30.3 | 786 (16) | 20 |
| 0.8 mm texture, border | 3.7 / 9.5 / 45.2 | 1,109 (91) | 59 |
| Relief, border | 3.5 / 8.0 / 27.6 | 486 (38) | 45 |

- The level cutout is 5.4 cm³ against 30.2 cm³ for the whole rectangle.
- A test mask with extras added showed the cleaning at work: a 0.8 mm
  spur, a 1 mm² speck and a 1 mm² pinhole went, and a 2.4 mm stalk stayed.
- With texture, absorbing slivers before the cut let edge pixels take
  filaments from what was cut away (black specks, one pixel wrong by 70);
  slivers are now absorbed once, after the cut.
- The error counts the subject only, so it is not to be set beside the
  whole image's 3.5.

**Prints that are not cut out are unchanged**: four `simulate` runs wrote
the same 76 files byte for byte before and after.

## 2026-12-09: the desktop screen with texture and cutouts

The screen's statistics against `simulate`'s for the frog, as reported by
the subagent that built it and seen in its screenshots for the first and
third rows:

| Case | Both give |
|---|---|
| Default flat | 224 stacks; error 3.5 / 3.1 / 7.9 / 30.4; 3,019 regions, 71 small; 20 tool changes |
| With the depth map | texture up to 0.80 mm, 0.37 mm on average; 1,075 stacks; error 3.6 / 3.1 / 8.2 / 36.6; 3,381 regions, 76 small; 59 tool changes |
| Cut out, 2 mm border | subject 22.2% of the image, 1 piece; 188 stacks; error 3.4 / 2.9 / 8.2 / 30.3; 923 regions, 22 small; 20 tool changes |

Planning took 0.3 s flat, 0.6 s textured and 0.4 s cut out.

## 2026-12-09: cutouts sized by the subject, and cleaner outlines

Predictions from the model; nothing printed. The frog with the four
charted filaments, the calibration and BiRefNet lite's mask.

**Sized by the subject** (`--keep MASK --fit-subject --border 1.5
--width-mm 100 --base-thickness 0.6`): a piece of 100.0 x 49.2 mm, 250 x
123 px, the subject 59.5% of that rectangle, in one piece. Error over the
subject 3.3 mean, 2.8 median, 95% under 7.1, worst 26.8; 660 regions, 12
small; 20 tool changes. The export is 100 x 49.2 x 1.0 mm and 3.3 cm³, a
manifold solid to Snapmaker Orca. On a 1 mm base, as the subagent that
built it ran it, the same piece is 4.7 cm³, and with 0.8 mm of texture
6.5 cm³ at 3.4 mean error in 787 regions (32 small).

**Outlines.** At 180 mm with a 1.5 mm border, before and after levelling
bumps and pits within the subject alone:

| Cutout | Before: regions (small), worst | After |
|---|---|---|
| Level | 22 small, 30.3 | unchanged |
| 0.8 mm texture | 1,279 (175), 59.0 | 1,136 (56), 30.3 |
| Relief | 571 (57) | 502 (3) |

- Nearly all the small regions sat on the outline. In relief they were
  the tops of columns that the cut had reduced to a few pixels; with
  texture, the height fell away at the frog's silhouette and the cut
  turned its bands into short strips.
- Continuing the subject's colors a few pixels past the outline before
  planning was tried and made relief worse (57 to 222 small regions); it
  was dropped.
- A relief cutout's ramps were reported as 94%, 3% and 4% of the image
  with the cut-away area counted; of the subject alone they are 71%, 12%
  and 17%.

Prints that are not cut out are unchanged: 76 files byte for byte.

## 2026-12-09: three of the user's own photos, and skin tones

Predictions from the model, not prints. The user reported "struggling to
get skin tones rendering well" in the desktop screen, and offered three
photos of their own to try (kept outside the repository; outputs under
`out/personal/`): a full-frame photo of two faces on a brown couch, a
white dog with a green ball as a cutout, and a child under a blue blanket
in a stroller as a harder cutout. All at 0.4 mm, flat, five layers on a
1 mm base, with `calibration.json`.

**Skin tones need a warm filament, and the charted four have none.**
Color difference inside a box on each face (measured from `compare.png`
by a scratch script, with the mean shift on the green-red axis):

| Set (base first) | Whole image | Face 1 | Face 2 | Green-red shift on faces |
|---|---|---|---|---|
| Charcoal Black, Cotton White, Translucent Yellow, Translucent Cyan (the charted four) | 7.5 | 9.9 | 9.8 | -8.2 (toward green) |
| Cotton White, Army Dark Green, Panchroma Purple, Panchroma Orange (`suggest`'s first) | 4.6 | 2.9 | 2.9 | +0.1 |
| Cotton White, Army Dark Green, Army Blue, Panchroma Orange | 4.8 | 3.7 | 3.2 | -1.2 |
| Cotton White, Charcoal Black, Army Dark Green, Panchroma Orange | 5.1 | 3.9 | 3.6 | -1.2 |
| Charcoal Black, Cotton White, Translucent Magenta, Translucent Yellow | 5.0 | 4.0 | 3.7 | -1.0 |
| Cotton White, Charcoal Black, Panchroma Purple, Panchroma Orange | 8.8 | 8.6 | 8.0 | +2.3 |

- With the charted four the faces come out yellow-green, which is what
  the user saw. Any set with orange or magenta in it removes the shift.
- The best sets rest on filaments that are not charted (Army Dark Green,
  Panchroma Purple and Orange, Translucent Magenta), so their numbers are
  from library values, which predicted the charted four poorly.
- `suggest` reports 3.1 for its first set where `simulate` gives 4.6: it
  scores a 32-pixel sample with no smoothing.

**The cutouts, judged by their subject only** (`suggest --keep`, new):

| Photo | Charted four | Best set found | |
|---|---|---|---|
| Dog, 100 mm wide | 4.7 | 2.3 | Cotton White, Army Dark Green, Translucent Magenta, Panchroma Yellow |
| Child and blanket, 80 mm wide | 7.1 | 5.2 | Cotton White, Translucent Cyan, Army Dark Green, Panchroma Purple |

- The dog comes out green-tinted with the charted four and cream with the
  found set, though its eyes and nose are then dark olive, not black. No
  set of four holds the child's green costume, blue blanket and skin at
  once.
- Army Dark Green is in the best set for all three photos, Panchroma
  Orange, Purple or Yellow and Translucent Magenta in most. These are the
  filaments worth charting next, ahead of the earlier suggestion.
- `suggest` often names a translucent or colored filament as the base
  (Translucent Cyan, Translucent Magenta, Panchroma Purple). Whether a
  1 mm base of those prints as the model says is untested.

**The subject model depends on the crop.** BiRefNet lite marked the whole
dog, ball included, in 5.4 s. For the stroller photo it marked the whole
stroller with the child; run on a crop to the child and blanket it marked
those, with a sliver of the stroller's side. A cutout of one thing among
several needs the mask made from the crop, and a way to correct it.

## 2026-12-09: a library of the tool's own

`photogen library import`, pointed at a scratch file rather than the
user's settings, brought all 22 filaments in from the user's HueForge
personal library, and `photogen filaments` with `calibration.json` then
listed the same 22 lines from either file. HueForge's file was only read.
The user's real library has not been made: until `photogen library
import` is run without `--file`, every command still reads HueForge's.

## 2026-12-09: the user's first try of the desktop screen

The user's judgement, after driving the live window, its dialogs and the
basic workflow themselves: "App: seems to work well for the basic
workflow, though it does make the need for additional in-app features
(depth/subject map generation, filament recommendations) more apparent.
It's useful for experimentation." Their points, in their words:

1. "For cutouts, a grey checkerboard pattern (as usual for showing
   transparency) might be a helpful visual cue vs white-on-black"
2. "A 3d view of the generated mesh would be useful, in addition to the
   predicted print"
3. "Would be useful to be able to resize vertical stack panels (filaments
   vs settings)"
4. "Export could potentially live in the top toolbar with statistics in a
   collapsible (collapsed by default) right-side panel"
5. "Various settings should have dedicated tools beyond numeric sliders,
   e.g. cropping"
6. "Not UI specific, but we should probably expose library management and
   brand HueForge as an 'import' option, I wouldn't expect most users to
   have a HueForge license or library prepped"

Points 1, 3, 4 and 5 (for the crop) were built the same day, as the
screen's screenshot test shows: unprinted pixels over a gray checkerboard
of fixed on-screen size, a draggable split between the filaments and the
settings, export in a toolbar with the statistics in a right-hand panel
that starts closed and their headline (size, color error, tool changes) in
the status line, and a crop drawn as a rectangle on the whole image. With
these changes the frog's numbers on screen are unchanged: 180 x 120 mm,
color error 3.5 mean, 95% under 7.9, 20 tool changes.

## 2026-12-09: a smooth printed outline for cutouts

**The user's judgment** of a cutout from the model's mask, in the slicer:
"Cutout extraction seems to work well with the model - what are the
chances we can blur/smooth/antialias/etc the edges slightly? The resulting
model prints only 90 degree pixel-shaped edges."

The kept pixels were already smoothed as a set; the steps were in the
geometry, which built every pixel as an upright box. The corners of the
pixel grid along the cut and along the subject's line with its border are
now moved before the meshes are made, the same for every part and height.

**Choosing the smoothing** (model geometry on test shapes, run by the
subagent that built it). Area kept against the pixels' for discs of
radius 2.5, 4, 8 and 30 pixels, and the worst jag left on staircases of
steps 1, 3 and 7 pixels long, in pixels from the best straight line
(unsmoothed: 0.35, about 0.4 and about 0.45):

| Smoothing | Disc 2.5 / 4 / 8 / 30 | Jag 1:1 / 1:3 / 1:7 |
|---|---|---|
| Half way to the neighbours' middle, 1 pass | -4.8 / -1.9 / -0.5 / 0.0% | 0.00 / 0.16 / 0.36 |
| The same, 10 passes | -28.1 / -14.5 / -4.6 / -0.4% | 0.12 / 0.00 / 0.07 |
| HC (half back, half the neighbours' back), 10 passes | -1.3 / -0.2 / 0.0 / 0.0% | 0.04 / 0.02 / 0.29 |
| HC, 30 passes (chosen) | -3.6 / -0.8 / 0.0 / 0.0% | 0.04 / 0.00 / 0.18 |
| HC, 60 passes | -7.0 / -1.4 / -0.1 / 0.0% | 0.08 / 0.01 / 0.09 |

Plain smoothing straightens long staircases best but eats small pieces,
and would thin toes and stalks below the minimum width; HC keeps their
area.

**The frog** (`simulate --keep out/cutouts/frog-mask.png --fit-subject
--border 1.5 --width-mm 100`, the four charted filaments, the calibration,
a 1 mm base), stepped and smoothed, as Snapmaker Orca reads the export:

| Outline | Size | Volume | Facets | Parts | 3MF |
|---|---|---|---|---|---|
| Stepped | 100.0 x 49.2 x 1.4 mm | 4,651.4 mm³ | 92,424 | 7,702 | 0.69 MB |
| Smoothed | 100.0 x 49.2 x 1.4 mm | 4,651.9 mm³ | 154,824 | 12,902 | 1.16 MB |

Both are manifold. Seen from above at 40 pixels per mm, the smoothed
outline and the subject's line with its border are curves, color
boundaries inside the subject keep their steps, and where the piece meets
the cropped rectangle's edge a small flat remains.

`--stepped-outline` writes the earlier 3MF byte for byte, and prints that
are not cut out are unchanged: 76 files byte for byte.

## 2026-12-09: the 100 mm frog cutout exported again

`out/cutouts/frog-100mm.3mf` (0.6 mm base, 1.5 mm border, the charted
four) was exported again with the smooth outline. Snapmaker Orca reads it
as manifold, 100.0 x 49.2 x 1.0 mm, 3,322.8 mm³ in 154,824 facets; the
file grew from 0.69 to 1.16 MB. Its plan is unchanged: 3.3 mean color
error, 660 regions, 12 small. Not printed.

## 2026-12-09: how fast the 3D view is

Measurements on this desktop, release build, from the ignored test
`crates/photogen-app/tests/screenshots.rs` run three times while other
builds shared the machine; ranges are over the runs. The frog at 180 mm
(450 x 300 columns) with the four charted filaments and the calibration;
texture from its depth map at the screen's default 0.80 mm; relief at the
defaults. Each frame is the solid turned a further 0.1 rad, heights 3
times true, in an 800 x 600 point pane. "egui" is its tessellation of the
mesh; drawing on the graphics card is not included, because the test
draws with a software renderer.

| Print | Faces | Built | Triangles a frame, at most | Projected | egui |
|---|---|---|---|---|---|
| Textured frog | 8,474 | 5.1 to 6.3 ms | 11,170 | 0.06 to 0.16 ms | 0.02 to 0.03 ms |
| Frog in relief | 64,160 | 6.6 to 9.6 ms | 87,232 | 1.9 to 5.8 ms | 0.7 to 2.5 ms |
| Made up: 450 x 350, every column a different height and filament from its neighbours | 1,801,987 | 65 to 238 ms | 1,952,474 | 59 to 201 ms | 20 to 75 ms |

A whole pass of the screen's interface with the solid turning, without
tessellation or drawing, took 0.6 to 0.8 ms textured and 2.4 to 9.3 ms in
relief. The pictures it took, looked at by the agent that built the view
(`out/app/textured-3d*.png`, `cutout-3d.png`, `relief-3d.png`), show no
holes or columns out of order; before each face was drawn half a point
larger, the background showed through in dots where one long top met
several short ones.

## 2026-12-09: filament suggestions in the desktop screen

The frog, whole, with HueForge's personal library (22 owned filaments)
and the calibration, ranked for sets of four (7,315 sets, each tried with
every member as the base) in flat mode at the default five layers.
Release build on this desktop, off the screen's thread, from the ignored
screenshot test: ranked in 0.4 and 0.5 s on two runs, the photo already
read. The eight sets listed and their scores (1.9 to 2.2) are the same
as `photogen suggest` gives for the same image, library and calibration;
the best is Translucent Cyan as the base with Translucent Yellow, Army
Dark Green and Cotton White. The scores come from a 32-pixel sample, so
they run below a plan's color error (3.5 for the charted four on the same
photo).

## 2026-12-09: the depth and subject models run by the tool itself

`photogen depth` and `photogen mask` (the `photogen-models` crate, tract
0.23.11) on the frog photo, 5221 x 3480, against `tools/depth_map.py` and
`tools/subject_mask.py` run the same day; the helpers' outputs were
identical to those made earlier (`out/third-print/depth/frog.png`,
`out/cutouts/frog-mask.png`). Measurements on this desktop (16 threads),
release build, model files already in the cache.

| | Depth Anything V2 Small | BiRefNet lite (16-bit file) |
|---|---|---|
| Mean difference from the helper, 0..1 | 0.00024 | 0.00021 |
| Largest difference | 0.032 | 0.38 |
| Pixels on the other side of 0.5 | | 0.020% (3,701), subject 22.16% against 22.18% |
| Model file to written map, first photo | 1.9 to 3.0 s | 23.6 to 25.3 s |
| Of which preparing the model for the size | 0.3 s | about 10 s |
| Next photo, model kept (a small test picture; the model always sees 1024 x 1024) | | 14.1 s |
| Peak memory of the whole run | 0.76 GB | 4.7 GB |

- The whole command, photo decoding and the model file's checksum
  included, takes about 0.5 s more. Fetching both files took a few seconds
  on this connection; both arrived with the pinned size and SHA-256.
- Resizing as Pillow does but without its rounding to 8-bit levels after
  each pass gave 0.00033 and 0.038 for depth and 0.024% of mask pixels
  across one half; the rounding was kept.
- By eye, at a sixth of full size, the tool's maps and the helpers' cannot
  be told apart.

**Runtimes compared**, same photo and files, outside the project in a
scratch program:

- ONNX Runtime 1.31 through `ort` 2.0.0-rc.15: depth 0.6 s, BiRefNet lite
  8 s (3.3 s loading, 4.1 s running) at 8.3 GB peak. Its build downloads a
  360 MB static library from pyke's server, and that library contains
  Eigen (MPL-2.0, per ONNX Runtime's third-party notices) among others.
  The program ran without the DirectML library the download also brings.
- tract 0.23.11: the depth model as above. BiRefNet's 16-bit file worked
  in 16-bit arithmetic took 246 s with 8 threads and gave different
  logits (largest 85 against ONNX Runtime's 101, mean -5.4 against -4.5).
  Converted to 32 bits on loading, as the tool now does, it agrees with
  the helper as in the table; the 32-bit file gave largest 100.9 and mean
  -4.54.
- tract was chosen: it and all it pulls in are MIT, Apache-2.0 or as
  permissive, it needs nothing beside the program, and the crate compiles
  for the browser. The command-line program grew from 3.9 to 32.1 MB.

## 2026-12-09: the tool's own models on two of the user's photos

Measured on this desktop, model files already in the cache. `photogen
mask` on the 4080 x 3072 dog photo took 23.7 s and differs from the Python
helper's mask by 0.0005 on average, with 0.04% of pixels on the other side
of one half. `photogen depth` on the 4032 x 3024 photo of two faces took
1.8 s and differs from the helper's map by 0.0003 on average, 0.018 at
most. Both agree with what the frog showed.

## 2026-12-09: maps made in the desktop screen

The frog (5221 x 3480), the four charted filaments with the calibration,
flat at the defaults, release build on this desktop, the model files
already in the cache; from the ignored screenshot test and
`crates/photogen-app/tests/models.rs`.

- **Time in the screen**, from the button to the map on screen: depth map
  2.4 s on two runs; subject, whole image, 24.1 and 24.8 s.
- **The same plan as the saved files.** With both maps made in the
  screen, cut out with texture at 0.8 mm (a piece 123.6 x 58.4 mm, the
  subject 22.2% of the image), every statistics line and the print volume
  match the plan made after saving the maps as PNGs and opening them.
- **Keeping the subject model loaded.** In one process: the first mask
  24.8 s (reading and preparing the model included); a second with the
  model kept 14.6 s; a second with the model read again 23.3 s; the masks
  identical. Memory, as the process's working set sampled every 250 ms
  from outside: about 0.37 GB with the photo read and nothing held, 0.66
  GB holding the model, so it holds about 0.3 GB; the highest samples
  during the three runs were 3.6 to 4.7 GB of private memory, kept or not
  (a 250 ms sample can miss the true peak). The screen keeps it: 9 s saved on finding
  the subject again after a new crop, for 0.3 GB.
- The app's program grew from 18.7 MB to 46.5 MB with the models' runtime.

## 2026-12-09: the texture sheet printed and read

Photo `out/IMG_0827.CR3` of `out/third-print/frog-texture-plate.3mf`, on
the tripod with the ring light, raw only. Developed with
`tools/develop_raw.py` (sides bowed by 1.0 pixel, straightened to 0.3;
paper at 27.4% of the sensor's range; nothing cut off at white) and read
with `photogen compare` against the sheet's description and the
calibration of 2026-12-08. Check files are in `out/compare/0827`. The
user's judgment of the print in hand is still to come.

**The photo**, by the reader's figures: lighting evenness 83%; identical
patches vary by 2.3% of paper white; scaled by 1.026 / 1.018 / 1.002 to
match the frame's white band. The frame's black outline reads from 4.8% to
8.2% around its length, as wide a spread as on the last sheet.

**Printed against predicted.** This is the first print the calibration
has not seen. Measurement from the photo, prediction from the model, in
measured color unless marked:

| | Measured stacks | Mean | Pixel by pixel | Smoothed over 1 mm | As seen, smoothed | Lightness, print minus prediction |
|---|---|---|---|---|---|---|
| Whole sheet | 38 | 2.3 (15.4 from library values, 1.9 refitted) | | | | |
| level | 15 | 2.5 | 3.0 | 2.0 | 2.8 | -1.7 |
| 0.48 mm of texture | 16 | 2.4 | 2.9 | 1.8 | 2.6 | -0.8 |
| 0.8 mm | 15 | 2.8 | 3.2 | 1.9 | 2.5 | +0.1 |
| 1.2 mm | 16 | 3.6 | 4.5 | 3.3 | 4.2 | +2.1 |

- The level panel and the two lower textures match their predictions as
  well as the last sheet's panels did (1.6 to 3.1 smoothed), though that
  sheet was part of the calibration's data and this one is not.
- The largest stack, four black layers under one of yellow, printed darker
  than predicted (#444a3d against #515343, 3.7) on over half the measured
  area. In the last sheet's photo the same stack read 0.080 to 0.105 in
  red; here 0.056 to 0.061. Dark tones still differ from photo to photo by
  more than the model's error.
- White-topped stacks match to 1.0.

**Printed against the source photo**, as seen and smoothed over 1 mm (a
script outside the tool, as for the last sheet):

| Panel | Mean | 95% under | Lightness | Colorfulness | Predicted (pixel by pixel) |
|---|---|---|---|---|---|
| level | 3.5 | 9.8 | -2.4 | +0.1 | 3.4 |
| 0.48 mm | 3.2 | 8.3 | -1.3 | -0.1 | 3.5 |
| 0.8 mm | 3.2 | 8.3 | -0.2 | -0.3 | 3.6 |
| 1.2 mm | 4.7 | 11.1 | +2.2 | -1.0 | 3.7 |

**Raised parts read lighter, the more so the higher.** The same parts of
the picture in each panel, banded by how many layers the 1.2 mm panel
raises them; lightness of the print minus its prediction, smoothed, with
the panel's own mean height there in layers:

| Band of the picture | Share | level | 0.48 mm | 0.8 mm | 1.2 mm |
|---|---|---|---|---|---|
| not raised (the background) | 20% | -3.0 | -2.1 | -2.5 | -1.2 |
| 5 to 9 layers | 29% | -0.2 | -0.1 (2.4) | +0.5 (4.1) | +1.6 (6.2) |
| 10 to 13 layers (the frog's body) | 29% | -1.7 | +0.6 (4.9) | +1.2 (8.5) | +5.3 (12.6) |
| 14 to 15 layers (its head) | 18% | -2.0 | -1.6 (5.8) | +1.6 (9.5) | +3.4 (14.4) |

- Where the same five color layers were measured both level and raised
  (15 raised patches of 15 to 50 pixels, 6 stacks), the raised ones reflect more
  in every channel by nearly the same amount, on dark stacks and light
  ones alike: +0.038 / 0.036 / 0.025 (red / green / blue) raised 8 to 10
  layers, +0.086 / 0.079 / 0.063 at 11 to 13, +0.041 / 0.044 / 0.037 at 14
  to 15. An equal, colorless addition is light off the surface, not a
  change in what the stack does to light.
- In the close-up the frog's body in the 1.2 mm panel has a gray haze and
  bright diagonal print lines that the level panel's lacks.
- Whether that is the print (a rougher or shinier top on raised parts,
  wisps of filament) or the photo (glare that depends on place: this panel
  is at the bottom right) is not known. The parts of the 1.2 mm panel that
  are not raised read within 1.8 of the level panel's, so place alone
  explains at most a third of it. The user's eye, or a second photo with
  the sheet turned half round, would settle it.

**Steps.** The height field is smooth enough that no two neighbouring
pixels differ by more than 3 layers. Color difference pixel by pixel, by
the tallest step within 0.8 mm:

| Panel | No step | One layer | 2 to 3 layers |
|---|---|---|---|
| level | 3.0 | | |
| 0.48 mm | 2.8 (81% of it) | 3.2 (19%) | |
| 0.8 mm | 3.0 (74%) | 3.3 (22%) | 5.1 (4%) |
| 1.2 mm | 4.5 (67%) | 4.1 (24%) | 5.0 (9%) |

- Steps of one layer cost 0.3 to 0.4; steps of two or three cost about 2.
- Seen in the full-size photo, not measured: light and dark dashes along
  the leaf's edge and the frog's outline, where the height changes
  fastest; thin lines across the leaf that follow its one-layer contours;
  small dark pits in the green areas of the textured panels.

## 2026-12-09: the planning screen in a browser

The same screen built for `wasm32-unknown-unknown` with eframe's WebGL
renderer, planning on the page's one thread, served from `out/web/` by
Python's static server on this desktop and opened in headless Chrome
(drawing through SwiftShader, a software renderer), with a fresh profile
each time. The frog as `dev/frog.jpg`, HueForge's personal library (22
owned) and `calibration.json` named in the page's address, the four charted
filaments, defaults unless said; times from the page's console
(`performance.now()`), two to three runs each.

| What | Browser | Desktop (earlier entries) |
|---|---|---|
| Reading the 5221 x 3480 photo | 1.6 to 2.7 s | not timed apart |
| Planning, flat | 2.3 to 2.9 s | 0.3 s |
| Planning, texture from its depth map (0.8 mm) | 2.7 to 3.1 s | 0.5 to 0.7 s |
| Planning, relief | 3.5 to 4.1 s | 3.4 to 5.6 s |
| Ranking suggestions (sets of 4 from 22) | 6.0 to 6.9 s | 0.4 to 0.5 s |
| First frame after the page is opened | 0.15 to 0.46 s | |

- The statistics equal the desktop's and the command line's line for line:
  flat 224 stacks, 3.5 mean, 3.1 median, 7.9 95% under, 30.4 worst, 3019
  regions, 71 small, 20 tool changes; texture 1075 stacks, 3.6, 3.1, 8.2,
  36.6, 3381, 76, 59; relief 50 stacks, 4.2, 3.6, 9.1, 29.6, 769 regions,
  2 small, 28 tool changes. The eight suggested sets and scores are the
  desktop's.
- The 3MF downloaded from the page (3,466,395 bytes) is byte for byte the
  one `photogen simulate --export` writes for the same image file name.
  Before the core marked archive entries as made on Unix, the two differed
  only there: four bytes in the zip's central directory, where the zip
  library names the system it runs on (Windows as DOS, the browser as
  Unix).
- Flat planning is about 8 times slower in the browser and relief about
  the same: the desktop spreads the flat planner over its cores (rayon),
  which a browser page without threads cannot, and relief gains little
  from it. Suggestions are about 14 times slower for the same reason.
- The page's program: 7.5 MB raw, 2.6 MB gzipped, and 85 KB of script.
  With tract linked in (photogen-models built with its runtime though
  never called) it was 23.9 MB; link-time optimisation across crates made
  no difference (23.9 MB) and was dropped.
- The user's own library in the browser's storage: importing HueForge's
  file by address kept 3 KB; a later visit read the 22 filaments from
  storage. The screen's own state is saved by eframe every 30 s and when
  the page is closed, so a visit cut short by killing the browser keeps
  the library but not the chosen filaments.
- The desktop app's program is 46.5 MB before and after.

## 2026-12-09: the texture sheet judged, and photographed a second way round

**The user's judgment of the print in hand.**

- They like the depth effect "quite a bit", and from trying their dog photo
  in the desktop screen expect depth with a cutout to give a nice result.
- 1.2 mm is, "if anything", the most interesting of the three heights.
  They want to try larger ones, 3 mm or more, and think the frog only an
  "okay" demonstration of the feature.
- The 1.2 mm panel is "not especially paler": the color mix came out
  "surprisingly accurately given the height variations".
- The lines at the steps do not bother them much. They do see some color
  carried across a step: Cotton White printed higher than the background
  it belongs to. It does not take much from the effect.
- They wonder whether a smoothing setting on the depth map could make the
  transitions less abrupt, and expect it might carry more color across.

**A second photo.** `out/IMG_0828.CR3`, the same sheet turned a quarter
round (its strip at the photo's left), same tripod and ring light; read
with `compare` with the corners given in the sheet's order, check files in
`out/compare/0828`. Lighting evenness 82%, identical patches vary by 2.1%,
scaled by 1.059 / 1.054 / 1.033.

| | IMG_0827 | IMG_0828, turned |
|---|---|---|
| 38 measured stacks, mean | 2.3 | 1.9 |
| level, smoothed over 1 mm | 2.0 | 2.0 |
| 0.48 mm | 1.8 | 2.6 |
| 0.8 mm | 1.9 | 1.9 |
| 1.2 mm | 3.3 | 2.9 |
| Four black layers under one of yellow, red reflectance, by panel (level / 0.48 / 0.8 / 1.2) | 0.056 / 0.056 / 0.060 / 0.061 | 0.070 / 0.092 / 0.054 / 0.063 |
| Frog's body (raised 10 to 13 layers at 1.2 mm), lightness against prediction: level / 0.8 mm / 1.2 mm | -1.7 / +1.2 / +5.3 | -2.4 / -0.7 / +3.9 |
| Frog's head (14 to 15 layers): level / 0.8 mm / 1.2 mm | -2.0 / +1.6 / +3.4 | -1.9 / -0.5 / +1.4 |
| Black outline, least to most | 4.8% to 8.2% | 5.8% to 8.7% |

- **Identical dark stacks differ because of the photo, not the print.**
  The background of the 0.48 mm panel read 0.056 in one photo and 0.092 in
  the other, and the black outline reads highest toward the frame's
  bottom and right in both, whichever part of the sheet lies there. That
  is glare by place in the frame, about 0.03 of reflectance at its worst.
- **The 0.8 mm panel's lighter raised parts were the photo too**: turned,
  they read as predicted.
- **The frog's body in the 1.2 mm panel stays lighter in both photos**
  (3.9 and 5.3 against prediction, about 6 lighter than the same part of
  the level panel), with the same colorless addition (+0.06 in every
  channel raised 11 to 13 layers). That belongs to the print: light off
  that part's surface. The head, which stands higher, is nearer its
  prediction (+1.4), so height alone is not the cause. The user does not
  see it as paler.

## 2026-12-09: what taller texture costs as the planner stands

Predictions from the model, not prints. The sheet's frog crop and
settings (90 mm wide, 0.6 mm base, the four charted filaments, the depth
map of `out/third-print/depth/frog.png`), with `--texture` raised:

| Texture | Layers above the base | Regions | Under 1 mm² | Error, mean / 95% under / worst | Tool changes |
|---|---|---|---|---|---|
| 1.2 mm (printed) | up to 20 | 1,280 | 64 | 3.7 / 9.7 / 42.8 | 75 |
| 2.0 mm | up to 30 | 1,745 | 420 | 3.8 / 10.3 / 72.2 | 111 |
| 3.0 mm | up to 43 | 2,578 | 1,142 | 4.0 / 10.8 / 72.1 | 163 |
| 5.0 mm | up to 68 | 3,574 | 1,956 | 4.2 / 11.4 / 69.8 | 260 |

- Above about 1.2 mm the slivers come back: absorbing them holds at 64
  small regions for 1.2 mm and leaves 1,142 at 3 mm. On a slope each
  printed layer cuts every neighbouring column's five color layers at a
  different depth, and the steeper the slope the narrower the stripes.
- Every printed layer can hold every filament, so tool changes grow with
  the height: about four a layer.

## 2026-12-09: three prints laid out for an idle printer

Offered to the user in `out/next/`; none is printed yet.

- **The whole frog cut out, level and with 1.2 mm of texture**, for the
  four charted filaments already loaded: sized by the subject at 100 mm
  (a piece 100.0 x 49.2 mm), 0.6 mm base, 1.5 mm white border, smooth
  outline, the mask of `out/cutouts/frog-mask.png` and a depth map made
  by `photogen depth`. Predictions: level 3.3 from the source in 660
  regions (12 small), 20 tool changes, 1.0 mm tall; textured 3.6 in 887
  regions (51 small), 70 tool changes, 2.2 mm tall. Cut out, the frog's
  depth has shape of its own: head, body and legs stand at different
  heights, where the sheet's crop gave two plateaus.
- **Two step charts** (76 x 68 x 2.6 mm, about 90 minutes each by the
  first chart's time): Charcoal Black and Cotton White with Army Dark
  Green and Translucent Magenta, and the same two with Panchroma Orange
  and Panchroma Purple. A chart needs the black and the white for its
  backings, so each measures two new filaments.

## 2026-12-09: planning in a web worker beside the page

The browser page of the entry above, with planning, suggestions and
export moved into a web worker (a second program, `photogen-worker`).
Same setup: headless Chrome drawing through SwiftShader, a fresh profile
each run, Python's static server with no special headers, the frog as
`dev/frog.jpg` with HueForge's library, `calibration.json` and the four
charted filaments, defaults unless said. Times from the page's console;
"page" runs are the same build with `?noworker`, taken in the same
session. Another program was loading the machine during part of the
session (up to 100% CPU at one check), so times vary more than before.

| What | Worker | Page (same session) |
|---|---|---|
| Planning, flat | 3.2 to 4.3 s (7 runs) | 2.3 s (2 runs) |
| Planning, texture from its depth map (0.8 mm) | 4.1 to 4.2 s (4) | 2.5 to 2.6 s (2) |
| Planning, relief | 6.1 to 8.2 s (4) | 3.9 to 4.0 s (2) |
| Ranking suggestions (sets of 4 from 22) | 9.5 to 9.7 s (2), 11.5 and 16.5 s under load | 5.9 to 6.0 s (2) |
| Flat planning in the worker, page's spinner taken out | 2.8 to 3.0 s (2) | |

- While the worker plans, the page draws: the stages arrive as messages
  (sizing, colors, stacks or ramps, tidying, texture, measuring), each
  named in the status line beside a Stop button. A screenshot during the
  relief ramps stage shows it (`out/app/web-worker-midplan.png`).
- Stop, clicked 1.3 s into a relief plan, answered at once (the worker
  is ended; under a millisecond on the page), the status line said
  "Stopped. Change a setting to plan again", and nothing more was planned.
  Switching to flat then started a fresh worker, handed it the photo and
  planned in 3.4 s, 0.6 s after the click.
- The statistics are the desktop's line for line: flat 224 stacks, 3.5
  mean, 3.1 median, 7.9 95% under, 30.4 worst, 3019 regions, 71 small, 20
  tool changes; texture 1075 stacks, 3.6, 3.1, 8.2, 36.6, 3381, 76, 59;
  relief 50 stacks, 4.2, 3.6, 9.1, 29.6, 769 regions, 2 small, 28 tool
  changes.
- The 3MF downloaded from the worker's kept plan is byte for byte the
  command line's (`fc /b`), flat (3,466,395 bytes) and with texture
  (3,671,681 bytes), against `photogen simulate --export` of the same
  file name.
- What crossing costs: handing over the 5221 x 3480 photo as linear
  color (218 MB) took 0.02 s on the page and 0.03 s in the worker to take
  in; the frog's depth map 0.14 s in the worker. The plan's summary back
  is 3.6 MB flat, 6.6 MB with texture and 12.6 MB in relief, read in 0.01
  s. From asking to answer took 0.01 to 0.26 s longer than the plan in the
  worker.
- The worker plans 1.6 to 1.8 times slower than the page did. Much of
  that is the page drawing meanwhile: its spinner repaints every frame,
  in software here. Without the spinner, flat planning in the worker took
  2.8 to 3.0 s; relief without it gave 4.7 and 9.2 s, too noisy under the
  machine's load to read. A worker that had already planned once was no
  faster (relief 8.2 s, flat 3.2 s), so it is not the worker's program
  warming up.
- Served without the worker's files, the page found it could not load
  the worker's program, planned on its own thread in 2.75 s, and said so
  in the status line. A page opened as a file does not start at all:
  browsers refuse its module scripts.
- Sizes: the worker's program 0.8 MB (0.3 MB gzipped) with 13 KB of
  script and a 0.5 KB loader; the page's program grew from 7.5 to 7.6 MB
  (2.66 MB gzipped). The desktop program is 46.5 MB, as before.

## 2026-12-09: taller texture without slivers, and steps on the picture's edges

Predictions from the model, not prints. The sheet's frog crop and
settings (`--crop 0.18,0.2,0.68,0.7 --width-mm 90 --base-thickness 0.6`,
the four charted filaments, the calibration, the depth map of
`out/third-print/depth/frog.png`), with `--texture` at 1.2, 3 and 5 mm.
"Layers" counts printed layers above the base; "small" is regions under
1 mm². Steps are neighbouring pixels three layers or more apart; "on" is
the share whose colors in the source differ by 10 or more (6% of all
neighbouring pairs do), "near" the share of the rest within two pixels of
such an edge, "off" the mean distance in pixels of those not on one. The
level print: 5 layers, 1,053 regions, 30 small, 3.4 / 8.1 / 30.4, 20 tool
changes.

**Where the slivers come from** (a script outside the tool, reading the
layer pictures). At 3 mm as slopes, 1,094 of the 1,142 small regions lie
where neighbouring pixels differ by three layers or more, which is 5% of
the print; neighbours one layer apart (20% of it) hold 33. They are the
steep parts at the boundaries between near and far things, which the
depth model gives as soft steps a few pixels wide: cut into layers, a
step of 38 layers over a few pixels is a stack of bands a pixel wide, and
each band carries five color layers. All of them are color regions, most
in the top color layer. The earlier reading, that every slope cuts its
neighbours' color layers at different depths, holds too but costs less:
it shows as a few tenths of mean color error where a subject has gentle
shape of its own (below).

| Approach | Texture | Layers | Regions | Small | Error mean / 95% / worst | Tool changes | Steps | On | Near | Off, px |
|---|---|---|---|---|---|---|---|---|---|---|
| slope (today's) | 1.2 mm | 20 | 1,280 | 64 | 3.7 / 9.7 / 42.8 | 75 | 22 | 55% | 36% | 0.8 |
| terraces of 5 | 1.2 mm | 20 | 1,255 | 34 | 3.5 / 8.5 / 30.4 | 73 | 1,119 | 35% | 44% | 1.7 |
| cliff | 1.2 mm | 20 | 1,261 | 43 | 3.6 / 9.0 / 32.7 | 75 | 410 | 44% | 48% | 0.7 |
| edge | 1.2 mm | 20 | 1,266 | 38 | 3.6 / 8.9 / 32.7 | 75 | 414 | 57% | 34% | 1.0 |
| edge, terraces of 5 | 1.2 mm | 20 | 1,241 | 25 | 3.5 / 8.5 / 30.4 | 73 | 1,067 | 42% | 39% | 1.8 |
| slope (today's) | 3 mm | 43 | 2,578 | 1,142 | 4.0 / 10.8 / 72.1 | 163 | 1,455 | 42% | 50% | 0.6 |
| terraces of 5 | 3 mm | 45 | 1,686 | 328 | 3.6 / 9.0 / 37.0 | 166 | 2,596 | 23% | 52% | 2.2 |
| cliff | 3 mm | 43 | 1,454 | 40 | 3.6 / 9.1 / 31.7 | 151 | 636 | 54% | 41% | 0.6 |
| edge | 3 mm | 43 | 1,439 | 35 | 3.6 / 9.1 / 31.7 | 149 | 648 | 64% | 31% | 0.7 |
| edge, terraces of 5 | 3 mm | 45 | 1,319 | 32 | 3.5 / 8.6 / 30.4 | 155 | 1,438 | 33% | 33% | 3.9 |
| edge, terraces of 10 | 3 mm | 45 | 1,329 | 33 | 3.5 / 8.5 / 30.4 | 113 | 1,242 | 39% | 44% | 1.5 |
| slope (today's) | 5 mm | 68 | 3,574 | 1,956 | 4.2 / 11.4 / 69.8 | 260 | 2,166 | 31% | 61% | 0.6 |
| terraces of 5 | 5 mm | 70 | 2,252 | 723 | 3.7 / 9.6 / 37.0 | 252 | 3,883 | 19% | 58% | 1.7 |
| cliff | 5 mm | 68 | 1,639 | 30 | 3.7 / 9.5 / 31.4 | 220 | 681 | 51% | 43% | 0.6 |
| edge | 5 mm | 68 | 1,643 | 27 | 3.7 / 9.3 / 31.4 | 218 | 702 | 61% | 34% | 0.7 |
| edge, terraces of 5 | 5 mm | 70 | 1,488 | 37 | 3.5 / 8.8 / 30.4 | 211 | 1,973 | 26% | 41% | 3.0 |
| edge, terraces of 10 | 5 mm | 65 | 1,279 | 27 | 3.5 / 8.5 / 30.4 | 145 | 1,110 | 42% | 37% | 3.0 |

- **Cliffs remove the slivers**: 1,142 small regions become 40 at 3 mm,
  1,956 become 30 at 5 mm, and the worst pixel falls from about 70 to 32,
  near the level print's 30. They help at 1.2 mm too (64 to 43).
- **Terraces of five alone do not**: a steep part is still a run of
  terraces a pixel wide (328 small at 3 mm). With cliffs they give the
  best color of all, 3.5 mean and 30.4 worst, as level, because no two
  neighbouring color stacks then share a printed layer.
- **Terraces of ten save tool changes**: every other five printed layers
  hold the base alone, so 3 mm takes 113 changes against 149 and 5 mm 145
  against 218, at the same color. Terraces of ten round 5 mm (63 layers)
  down to 60.
- **Cliffs on edges** put 64% of steps at 3 mm on an edge in the picture,
  against 54% for plain cliffs and 42% for slopes, and 61%, 51% and 31% at
  5 mm. At 1.2 mm a slope has only 22 steps of three layers, so the
  measure says little there. Terraces' contours inside one thing count as
  off an edge though they carry no color across, which is why their
  shares are low.
- With the new settings at their defaults the planner is unchanged: the
  level crop and the crop at 1.2, 3 and 5 mm wrote the same files byte
  for byte as before the change (9, 26, 49 and 74 files).

**Smoothing** (`--texture-smoothing`), as slopes unless marked:

| Smoothing | Texture | Regions | Small | Error mean / 95% / worst | Tool changes | Steps |
|---|---|---|---|---|---|---|
| none | 1.2 mm | 1,435 | 208 | 3.6 / 9.0 / 53.5 | 74 | 580 |
| 0.4 mm (one pixel, today's) | 1.2 mm | 1,280 | 64 | 3.7 / 9.7 / 42.8 | 75 | 22 |
| 0.8 mm | 1.2 mm | 1,276 | 37 | 3.7 / 9.6 / 31.4 | 76 | 0 |
| 1.6 mm | 1.2 mm | 1,295 | 31 | 3.6 / 9.0 / 30.4 | 76 | 0 |
| 3.2 mm | 1.2 mm | 1,319 | 30 | 3.6 / 8.8 / 31.4 | 76 | 0 |
| none | 3 mm | 1,960 | 577 | 3.7 / 9.7 / 60.4 | 164 | 1,144 |
| 0.8 mm | 3 mm | 2,113 | 571 | 4.1 / 11.5 / 74.6 | 161 | 716 |
| 1.6 mm | 3 mm | 1,693 | 113 | 4.3 / 12.7 / 42.8 | 165 | 0 |
| 3.2 mm | 3 mm | 1,710 | 66 | 3.9 / 10.7 / 33.0 | 164 | 0 |
| 1.6 mm, edge | 3 mm | 1,618 | 59 | 3.7 / 9.4 / 31.4 | 165 | 509 |
| 3.2 mm, edge | 3 mm | 1,727 | 62 | 3.9 / 10.3 / 32.1 | 164 | 36 |

- At 1.2 mm, 0.8 mm of smoothing halves the small regions and takes the
  worst pixel from 43 to 31 at the same mean: by these numbers a better
  default than one pixel. Not changed; the user's call.
- At 3 mm a slope needs about 3 mm of smoothing before its layers are
  wide enough to print cleanly, and its color is then worse than cliffs'
  (3.9 mean and 10.7 at 95% against 3.6 and 9.1). Smooth transitions and
  clean layers do not go together at this height.

**Other ways tried to put steps on edges**, at 3 mm, measured against the
source's edges as above:

- A joint bilateral filter of the depth map, guided by the level plan's
  colors (radius 3 or 4 pixels, color widths 3 to 8, one to three
  passes), then slopes: 44% to 55% on an edge, and still 669 to 940 small
  regions. Then cliffs: 60% to 62%, about what cliffs on edges give with
  one mechanism instead of two. Dropped.
- Guiding the cliffs by the source picture instead of the plan's colors:
  about the same share (66% against 62%, before the line was
  straightened), and the plan's colors carry less grain. Not kept.
- Looking for steep parts three pixels around instead of two: no clear
  gain. Without the two median passes, cliffs on edges were toothed along
  the frog's back, following its speckle; with them the line is smooth and
  the numbers are the same.

**The whole frog, cut out** (`photogen depth` and `photogen mask` on the
whole photo, `--keep --border 1.5 --fit-subject --width-mm 100
--base-thickness 0.6`, 3 mm of texture: 38 layers, 2.24 mm above the base
on average over the subject). The frog has shape of its own here: its
head and legs are domes.

| Approach | Layers | Regions | Small | Error mean / 95% / worst | Tool changes | Steps | On | Near | Off, px |
|---|---|---|---|---|---|---|---|---|---|
| level | 5 | 659 | 12 | 3.3 / 7.1 / 26.8 | 20 | | | | |
| slope | 43 | 1,338 | 205 | 4.1 / 11.6 / 55.8 | 148 | 300 | 10% | 34% | 4.7 |
| terraces of 5 | 45 | 1,185 | 83 | 3.4 / 8.0 / 38.3 | 154 | 2,323 | 8% | 39% | 3.3 |
| cliff | 43 | 1,161 | 53 | 3.7 / 9.7 / 32.3 | 142 | 217 | 27% | 52% | 1.1 |
| edge | 43 | 1,142 | 43 | 3.7 / 9.6 / 32.3 | 141 | 227 | 35% | 48% | 1.1 |
| edge, terraces of 5 | 45 | 1,084 | 26 | 3.4 / 7.7 / 27.2 | 146 | 1,838 | 12% | 36% | 3.1 |

- Here the slopes within the frog cost color: cliffs leave its domes as
  slopes and are 0.4 worse than level on the mean, terraces 0.1.
- Few of the cutout's steps lie on edges in the picture: within the frog
  the depth model's steps (leg against body) run through green against
  green.

**Exports checked in the slicer.** `out/export/frog-crop-3mm-edge.3mf` and
`out/export/frog-cutout-3mm-edge.3mf` (cliffs on edges), read with
Snapmaker Orca's `--info`: the crop is a manifold solid 90 x 60 x
4.04 mm, 14,339.6 mm³ in 176,316 facets; the cutout 100.0 x 49.2 x
4.04 mm, 10,583.0 mm³ in 204,168 facets, also manifold.

**Pictures**, in `out/texture-3mm/` of the worktree that made them:
`shaded.png` and `texture.png` of each approach for the crop and the
cutout, zooms of the crop with its steps drawn on the plan's colors, and
the desktop screen's 3D view of the whole frog at 180 mm and 3 mm as
slopes, cliffs and cliffs on edges. What they show, as seen by the agent:

- As slopes, the frog's outline and the leaf's edge carry a fringe of dark
  and light specks a pixel or two wide: slivers, some absorbed into the
  black base. In 3D the walls are speckled with yellow, white and dark
  dots.
- As cliffs, each of those boundaries is one clean wall, its top edge a
  thin band of the color layers, and the surfaces either side are as
  smooth as before; the frog's domes are untouched. Cliffs and cliffs on
  edges look alike at full size; close up, the cliff on edges hugs the
  frog's green rim and jaw more often, and is a little more ragged along
  the speckled back.
- On the frog's head the depth map's step lies inside the green rim, so
  a plain cliff leaves the rim, a strip one or two pixels wide, at the
  leaf's height in places; on edges keeps more of it on the frog, not all.
  This is the color carried across a step that the user saw, and it
  remains in part.
- Terraces give the stacked-paper look: the frog's head becomes one
  plateau, and each terrace's edge draws a contour line across the leaf
  and the legs. Their color is the closest to level of all.
- The desktop screen's 3D view of the whole frog at 3 mm: 3.8 mean, 95%
  under 8.9 and 167 tool changes as slopes; 3.6, 8.4 and 164 as cliffs and
  as cliffs on edges.

## 2026-12-09: the frog cut out at 3 mm, laid out to print

Predictions, with the merged tool; offered to the user in `out/next/`
beside the prints of the entry before last, for the four charted filaments
(the whole frog, sized by the subject at 100 mm, 0.6 mm base, 1.5 mm white
border, smooth outline). Neither file has been opened in the slicer; the
agent's own 3 mm cutout with cliffs on edges read there as a manifold
solid of 100.0 x 49.2 x 4.04 mm.

| File | Height | Error, mean / 95% under / worst | Regions (small) | Tool changes |
|---|---|---|---|---|
| `frog-cutout-3mm-edge-steps1.3mf` (`--texture 3 --texture-steep edge`) | 4.04 mm | 3.7 / 9.2 / 31.8 | 1,160 (37) | 142 |
| `frog-cutout-3mm-edge-steps10.3mf` (the same with `--texture-steps 10`) | 4.20 mm | 3.3 / 7.4 / 29.0 | 940 (19) | 126 |

The pictures of 3 mm as slopes, cliffs, cliffs on edges and terraces are
copied to `out/texture-3mm/` in the main checkout.

## 2026-12-10: three frog cutouts printed and judged

The user printed the whole frog cut out at 100 mm three ways (the files
of the last entry and `frog-cutout-0.3mf`): level, with 3 mm of texture
as smooth surfaces with cliffs on the picture's edges, and the same in
terraces of 10 layers. No photos; a cutout has no frame for `compare`.

**The user's judgment.**

- The smooth 3 mm texture is "quite good": the depth model works well on
  the whole frog, and cliffs on edges are "a good default".
- Terraces are "interesting" but will depend heavily on the subject. On
  the frog they look "a little odd" and are less compelling than the
  smooth one. Their best use would be several distinct objects, or
  distinct parts of one, each on a level of its own, chosen by the user
  (clicking one or more objects to make a level), with the depth model's
  estimate optionally added on top of each level as texture.
- Both textured cutouts have a tall base before any variation in height
  begins; it should be possible to go lower and save layers.
- The white border around a black interior that is never seen costs many
  needless tool changes, the more so with that tall base.
- The smooth one's border has a notch along its top edge, where the
  height dips. Such places could be found and levelled, or the border's
  height made to change gently along its length.
- The highlights along the frog's mouth were all placed high by the depth
  model, which left a stripe of noisy light pixels before a sheer drop.
  True enough to the image, but some way of trimming, flattening or
  otherwise editing pixels or parts of the surface by hand would be
  useful, to override the models. A later feature.
- Another later one: a punched hole, or a loop attached at the edge, would
  make a keychain or tree ornament from any image.

**What the files show** (read from the prints' saved descriptions).

- The lowest column of the smooth 3 mm cutout stands 17 layers above the
  base where 5 would do, and its tallest 43: twelve layers, 0.96 mm, lie
  under everything. In the 1.2 mm cutout it is 9 of 20. The height range
  is taken over the whole cropped picture, and the cut-away background is
  the farthest thing in it.
- The border's columns are the border's filament from the base up, 17 to
  39 layers tall, so every printed layer above the base holds both white
  and black.
- The border is as tall as the subject beside it at each point, so it
  dips where the subject's edge does: the notch is a few pixels of border
  some ten layers lower than their neighbours along the frog's back.

## 2026-12-10: a cutout's texture over its own subject, and the border's notch

Predictions from the model, not prints. The whole frog as printed
(`photogen depth` and `photogen mask` on the whole photo, `--keep
--border 1.5 --fit-subject --width-mm 100 --base-thickness 0.6`, the four
charted filaments, the calibration), steep parts as cliffs on edges, now
the default. "Before" is the tool as merged at f7c7398; "layers" counts
printed layers above the base, "relief" the subject's own rise from its
lowest to its highest column.

**Why the layers under everything.** Not the cut-away background, which
already took the subject's mean depth: the subject's edge, continued four
pixels past the outline to keep the blur clean, multiplied the subject's
outermost pixels, and those carry the background's depth where the mask
reaches past the depth model's edge. Over the whole cropped map the
farthest hundredth came at 0.43 against 0.59 for the subject's own
pixels (on the map's 0 to 1 scale), so the subject's few far rim pixels
took the bottom of the range and were then filled in as pits, leaving
its lowest column 12 layers up.

**What was changed.**

- The range is taken over the subject's pixels alone, still less a
  hundredth at each end, so a few far pixels do not take it.
- The two pixels of the subject next to its outline take the depth of the
  subject just inside them (`cutout::DEPTH_RIM_PX`), which is what the
  border beside them copies.

| Cutout | Texture | Layers | Relief | Regions | Small | Error mean / 95% / worst | Tool changes | Without the border |
|---|---|---|---|---|---|---|---|---|
| before | 1.2 mm | 20 | 13 (2 to 15) | 864 | 29 | 3.5 / 8.4 / 26.8 | 71 | 65 |
| after | 1.2 mm | 20 | 15 | 951 | 25 | 3.6 / 9.2 / 29.0 | 79 | 79 |
| before | 3 mm | 43 | 26 (12 to 38) | 1,142 | 43 | 3.7 / 9.6 / 32.3 | 141 | 126 |
| after | 3 mm | 43 | 38 | 1,420 | 55 | 3.9 / 10.6 / 32.3 | 170 | 171 |
| after, the printed relief | 2.1 mm | 31 | 26 | 1,210 | 29 | 3.9 / 10.1 / 32.3 | 123 | 123 |

- The asked height is now the subject's own relief. At the same asked
  height the piece is as tall and has more relief, which costs tool
  changes (170 against 141 at 3 mm) and some color (3.9 against 3.7). The
  relief that was printed at 3 mm is now 2.1 mm: 31 printed layers
  against 43, 123 tool changes against 141.
- In the slicer (Snapmaker Orca, `--info`): the 3 mm export,
  `out/export/frog-cutout-3mm.3mf`, is a manifold solid 100.0 x 49.2 x
  4.04 mm of 8,395.9 mm³ in 234,408 facets, against 10,583.0 mm³ for the
  same cutout before; the 2.1 mm one, `out/export/frog-cutout-2.1mm.3mf`,
  is manifold, 3.08 mm tall and 6,797.6 mm³.
- **The border's tool changes.** Before, the border added 6 at 1.2 mm and
  15 at 3 mm: the layers under everything held only the base and the
  border's white. Now it adds none (one fewer at 3 mm, by chance of
  absorption), because the subject's color layers put Cotton White in
  nearly every printed layer anyway. A border of the base's filament
  under a white cap would save nothing, so it is not built.
- **The notch** was in the subject's surface, not only the border: along
  the frog's back the outermost one or two rows of the subject stood at
  17 to 19 layers where the subject a pixel or two in stood at 28 to 30,
  and the border copied them. Before, the border's height along its
  outline jumped by 5 layers or more between neighbouring points in 7
  places, the largest by 11; now in 5 places, the largest 17, every one
  where the subject's own cliffs (head against back, the legs against the
  body) meet the outline, at which the border stands level with the
  subject on both sides. Along the back it now changes by a layer or two
  at a time.
- Unchanged byte for byte against the merged tool: the level cutout (its
  folder, 3MF and description) and the level crop. The crop with
  `--texture-steep slope` at 1.2 mm still writes the same files as before
  round one; the crop at 3 mm with the new default writes the same files
  as `--texture-steep edge` did on 2026-12-09.

**Pictures**, in `out/cutout-3mm-r2/` of the worktree that made them:
`border-height-3mm.png` (the border's height along the outline before,
after at 3 mm and after at 2.1 mm, and maps of it), and the cutout's
`texture.png` and `shaded.png` before and after. As seen by the agent:
after, the frog's back rim no longer drops; the frog's head and legs
stand out more against its back, whose edge the depth model puts
furthest away, so at 3 mm the back's border is only 5 to 20 layers
tall; the shaded picture shows more relief and a cliff along the throat.

## 2026-12-10: a border that changes height gently, and its modes

**The user's answers** to the two questions of the last entry. Texture
height should mean the height added by texturing, and "a 'total height'
metric in the UI wouldn't go amiss". On the border: "a gentle curve or
fillet on border steps would be nice in general - the border is something
we're adding, and the edges of the cutout are themselves curved"; it need
not match the print's height 1:1, and modes such as constant against
dynamic height with a multiplier could be offered. "As is, the notch on
the frog print is harsh enough to catch on fabric; if this was used as a
keychain, it could likely damage clothing."

Predictions from the model, not prints. The whole frog cut out as in the
last entry (100 mm, 1.5 mm Cotton White border, 0.6 mm base, cliffs on
edges), "before" being the tool as merged at 06d70ad. "Steepest" is the
largest difference in layers between two neighbouring pixels of the
border (8-neighbours), read from the layer pictures by a script outside
the tool.

| Border | Texture | Border height, layers | Steepest | Regions | Small | Tool changes |
|---|---|---|---|---|---|---|
| before (as tall as its neighbour) | 2.1 mm | 5 to 27 | 11 | 1,210 | 29 | 123 |
| following, rise 1 | 2.1 mm | 5 to 27 | 2 | 1,210 | 28 | 123 |
| following, rise 0.5 | 2.1 mm | 5 to 16 | 2 | 1,212 | 29 | 123 |
| following, rise 0 | 2.1 mm | 5 | 0 | 1,193 | 30 | 123 |
| level, rise 1 | 2.1 mm | 31 | 0 | 1,187 | 28 | 123 |
| level, rise 0.5 | 2.1 mm | 18 | 0 | 1,182 | 28 | 123 |
| no border | 2.1 mm | | | 1,212 | 37 | 123 |
| before | 3 mm | 5 to 37 | 17 | 1,420 | 55 | 170 |
| following, rise 1 | 3 mm | 5 to 37 | 2 | 1,417 | 53 | 170 |
| following, rise 0.5 | 3 mm | 5 to 21 | 2 | 1,407 | 54 | 170 |
| following, rise 0 | 3 mm | 5 | 0 | 1,378 | 55 | 170 |
| level, rise 1 | 3 mm | 43 | 0 | 1,382 | 53 | 171 |
| level, rise 0.5 | 3 mm | 24 | 0 | 1,370 | 53 | 170 |
| no border | 3 mm | | | 1,425 | 51 | 171 |

- The color error is the same in every row of a height (3.9 / 10.1 /
  32.3 at 2.1 mm, 3.9 / 10.6 / 32.3 at 3 mm): the border carries no
  image.
- Each of the former steps of 10 to 17 layers is now a ramp a few mm
  long with rounded ends; elsewhere a following border at rise 1 stands
  as before. The border's mode changes no tool changes, since the
  subject's color layers already put Cotton White in nearly every
  printed layer.
- A relief cutout (`--mode relief` with the same cutout settings, up to
  20 layers): its border's steepest step falls
  from 16 to 2 following at rise 1, with 323 regions against 349 and 45
  tool changes either way; level at rise 0.5 it is 10 layers all round,
  283 regions, 0 small, 39 tool changes.
- Unchanged byte for byte against 06d70ad: the level cutout with its
  border (folder, 3MF, description), the level crop, the crop at 3 mm,
  the 3 mm cutout without a border, and a relief cutout without a border
  and a relief print, each at the default settings.
- **Exports**, checked with Snapmaker Orca's `--info`, both manifold:
  `out/export/frog-cutout-2.1mm.3mf` (following, rise 1) 100.0 x 49.2 x
  3.08 mm, 6,797.6 mm³ in 212,556 facets; `out/export/frog-cutout-2.1mm-
  level-border.3mf` (level, rise 1) the same size, 7,372.1 mm³ in 211,476
  facets. Each is 31 printed layers above the base, 123 tool changes,
  error 3.9 / 10.1 / 32.3; 1,210 and 1,187 regions.
- The total height now shown: `Print: a piece 100.0 x 49.2 x 3.08 mm`,
  as the export's own line gives it (`100 x 49 x 3.08 mm`).

**Pictures**, in `out/cutout-border-r3/` of the worktree that made them:
the border's height along the outline before and after, following at 1
and 0.5 and level, at 2.1 and 3 mm and for the relief cutout; shaded
pictures, whole and of the head; and the desktop screen's 3D view of the
2.1 mm cutout from low at the front, following at 1 and 0.5 and level
(base 1 mm there, so 3.48 mm tall). As seen by the agent:

- The plots: before, the border's height is flat runs joined by vertical
  steps; following at 1 the same runs are joined by S-shaped ramps of a
  few mm; at 0.5 the same shape at about half the height; level a flat
  line.
- In 3D, following at 1, the white wall around the piece rises and falls
  with the frog, with no step in it. At 0.5 it is lower, and above it the
  subject's own raised side shows all round: a band of the color layers
  over a dark line of the black base, as expected. Level at 1 the border
  is a white wall as tall as the frog's head all round, the frog sitting
  in it as in a dish.
- In the shaded pictures a level border stands above the subject beside
  it nearly everywhere, which draws a dark line along its inner edge.

## 2026-12-10: the gentle border seen in the slicer; the TD1S arrives

- **The user's judgment, from the slicer's preview only:** both cutouts
  with the new border (following and level) "look good". Neither is
  printed yet, so whether the border still catches on fabric is open.
- The second step chart is printing. Neither chart has been photographed.
- **The TD1S has arrived.** Nothing is read with it yet. What is known of
  how it talks comes from reading an unofficial MIT-licensed reader
  (`j-mak/biqu-td1s`), not from the device: it appears as a USB serial
  port (vendor 0xE4B2, product 0x0045) at 115200 baud and sends one line
  of comma-separated text per reading, with the TD in the fifth field and
  the color as six hex digits in the sixth
  (`5856212600,,,,3.7,7A2938` is that project's test line). It was not
  plugged into this machine when its ports were listed.
- Serial crates checked with `cargo info`: `serial2` 0.2.40 is
  BSD-2-Clause OR Apache-2.0; `serialport` 4.10.1 is MPL-2.0, which would
  be the user's decision.

## 2026-12-10: choosing a model to click on objects with

The aim: the user clicks an object, or a part of one, and gets its mask, to
put it on a level of its own. `tools/object_mask.py` runs five promptable
segmentation models (a point or more in, a mask out) through ONNX Runtime
on the CPU of this machine (16 logical processors, 8 cores). The four test
images, twelve clicks: the frog, the leaf under it (with and without a "not
here" click on the frog), the frog's eye, the bird, the ground it stands on
(with and without a "not" on the bird), the flower's outer petal, a second
bud, the green sheath (with and without a "not" on the petal) and a rock in
the stream. Overlays are in `out/object-mask/` (`sheet_*.jpg`: each model's
chosen guess; `sheet_*_whole_first.jpg`: the first guess of the four
Hugging Face-style models; `<model>/<case>_overlay.jpg`: one click with
every guess).

**Licences, as read on 2026-12-10** from each repository's LICENSE file and
the model cards of the files fetched:

| Model | Code | Weights, as tagged | Fetched from |
|---|---|---|---|
| MobileSAM | Apache-2.0 | MIT (`Acly/MobileSAM`, the ONNX export; `dhkim2810/MobileSAM`, the original weights) | `Acly/MobileSAM` |
| SlimSAM-77 | Apache-2.0 | Apache-2.0 (`Xenova/slimsam-77-uniform`) | same |
| SAM ViT-B | Apache-2.0 | Apache-2.0 (`facebook/sam-vit-base`, `onnx-community/sam-vit-base-ONNX`) | the latter |
| SAM 2 tiny | Apache-2.0; its README: "model checkpoints ... are licensed under Apache 2.0" | Apache-2.0 (`onnx-community/sam2-hiera-tiny`, `facebook/sam2-hiera-tiny`) | the former |
| EfficientSAM | Apache-2.0 | Apache-2.0 (`yunyangx/EfficientSAM`) | same |

- Ruled out on licence: EdgeSAM, whose LICENSE is "S-Lab License 1.0 ...
  non-commercial purpose", and FastSAM, whose LICENSE is the GNU AGPL v3
  (both read in the files). TinySAM, SAM-HQ, EfficientViT-SAM and RepViT-SAM
  have Apache-2.0 LICENSE files and were not tried: no ONNX export of the
  first, third and fourth turned up in a search of Hugging Face, and SAM-HQ
  was not looked for.
- MobileSAM's repository says Apache-2.0 and its README names no licence for
  the checkpoint; the two Hugging Face cards of the weights say MIT. SAM's
  README says "The model is licensed under the Apache 2.0 license".
- **Training data.** SAM was trained on SA-1B, SlimSAM on it too and
  MobileSAM on 1% of it (100k images, by its README). Meta's dataset page
  says SA-1B "is intended to be used for computer vision research for the
  purposes permitted under our Data License", lists "Research purposes
  only" under use cases and "Limited; see full license language for use" as
  the licence. The Data License's own text was not found, so whether
  commercial use is barred was not read. SAM 2 added SA-V, "released under
  CC BY 4.0" by its README. EfficientSAM's data terms were not read. The
  user has said dataset terms do not worry them (2026-12-09).

**Files, operators and speed** (ONNX Runtime, 32-bit; encoder once per
photo, decoder per click; the decoder times include enlarging the mask to
the photo's size where the model does not, which dominates on the
18-megapixel frog):

| Model | Encoder / decoder files | Opset, notable operators | Encoder | One click |
|---|---|---|---|---|
| MobileSAM | 28 MB / 16 MB | 17; LayerNormalization | 0.21 s | 0.03 to 0.08 s |
| SlimSAM-77 | 23 MB / 17 MB | 13; Einsum, Erf | 1.05 s | 0.05 to 0.24 s |
| SAM ViT-B | 359 MB (180 MB at 16 bits) / 17 MB | 18; Einsum, NonZero, GatherND | 1.9 to 3.9 s | 0.05 to 0.40 s |
| SAM 2 tiny | 134 MB / 21 MB | 17 and 16; the decoder takes three feature maps | 0.6 s | 0.05 to 0.21 s |
| EfficientSAM tiny | 25 MB / 17 MB | 17; the decoder has `If` | 0.6 s | 0.03 to 0.18 s |

All are two files: an encoder that makes a 256 x 64 x 64 embedding and a
decoder that takes the points. MobileSAM's encoder normalises and pads
inside and takes the photo scaled to a 1024 long side; the Hugging Face
exports take a normalised 1024 square; SAM 2 and EfficientSAM squeeze the
photo into a square.

**In tract 0.23.11**, the crate the app uses, run in a scratch program (not
in the repository) with filler inputs of the right shapes, the files loaded
with output shapes and value info ignored as `photogen-models` does, and
tract's multithread executor. It shows that the graphs load and run and how
long they take; outputs were not compared with ONNX Runtime's.

| Model | Loads and runs | Encoder | Decoder |
|---|---|---|---|
| MobileSAM | yes, but the decoder fails unless cut before its last `Resize`, whose size comes from a runtime input ("Neither sizes nor scales makes sense"); selecting the outputs `iou_predictions` and `low_res_masks` works and leaves the 256 x 256 masks to enlarge | 0.63 s (8 threads), 0.82 s (4), 1.16 s (1); 2.2 s at 16 threads, more than the 8 cores | 38 ms (4 threads), 66 ms (1) |
| SlimSAM-77 | yes, whole | 3.2 s (8), 5.7 s (1) | 55 ms |
| SAM 2 tiny | yes, whole | 1.45 s (4 to 8), 3.9 s (1) | 41 ms |
| EfficientSAM tiny | encoder yes; decoder fails on a `Resize` of the same kind | 1.0 s | not run |
| SAM ViT-B | not run | | |

One earlier run of MobileSAM's encoder at 16 threads took 5 s; thread
counts above the core count are slower and noisy, so the app should not use
every logical processor for these.

**What the masks looked like** (by eye at about 640 px; each model's most
confident guess unless stated):

- **MobileSAM**: the whole frog with its legs, not the leaf; the leaf's
  visible upper part without the frog (the lower leaf, cut off by the dark
  stem, was not included); the eye alone for a click on it; the whole bird;
  the outer petal alone, the second bud alone, the whole green sheath, the
  rock alone. It failed on the ground around the bird, giving one leaf (2
  of 12 clicks wrong: with and without the "not" on the bird). Its largest
  guess (0.24 of the photo), or three clicks on the ground with two "not"
  clicks, gave the ground without the bird, apart from the legs.
- **SlimSAM-77, SAM 2 tiny, SAM ViT-B**: the confident guess was usually
  MobileSAM's (frog, eye, petal, rock), but for a click on the bird's
  plumage it was a white spot on one feather (0.0002 of the photo) and for
  the ground a single leaf. The first guess, which is the largest, gave the
  whole bird, but for the eye the whole frog, and for the ground the
  ground and bird together, which a "not" click on the bird did not undo.
  SAM ViT-B's frog took in the surrounding leaf (0.36 of the photo against
  the frog's 0.22). Their confidence does not choose reliably: SAM 2 gave
  0.00 for the correct whole bird.
- **EfficientSAM tiny**: ragged, speckled masks, low confidence (0.4 to
  0.7), the frog and bird mostly not found, the rock and petals
  incomplete. Not usable as exported.
- No model kept fine parts (the frog's toes, the bird's barred tail, thin
  grass).

**Choice: MobileSAM**, with SAM 2 tiny the runner-up. MobileSAM chose best
by its own confidence, is the smallest to fetch (44 MB) and the fastest in
tract. SAM 2 tiny loads whole in tract and its licence for code and
checkpoints is Apache-2.0 throughout, but it is 155 MB and its confidence
did not pick the right guess. Not checked: that tract's outputs equal ONNX
Runtime's; edges at full resolution; a browser; SAM ViT-B in tract; other
MobileSAM exports; SAM-HQ; the Data License text.

## 2026-12-10: reading the TD1S, built and tried without the meter

- **Built:** `photogen td1s`, `photogen library read`, readings kept in
  photogen's library file, and a TD1S row in the desktop screen's library
  window ([filament library](features/filament-library.md),
  [UI](features/ui.md)). The meter was **not** plugged in; nothing below
  was read from it.
- **Serial crate:** `serialport` 4.10.1 (MPL-2.0), accepted by the user in
  place of `serial2`, because its port listing reports USB vendor and
  product ids on Windows, Linux and macOS. Used without its default
  `libudev` feature: on Linux it then reads the ids from sysfs, so no
  system package is needed. Of what it brings, only `unescaper` (Linux
  only) is not plainly MIT, Apache-2.0 or BSD: it is MIT OR GPL-3.0-only.
- **This machine's ports, listed without opening any** (`photogen td1s
  --timeout 1`, 0.35 s): COM3, COM8 and COM10 to COM13 as "unknown" (the
  listing does not call the Bluetooth links Bluetooth on Windows) and COM5
  as USB 28DE:1304. No port is a TD1S (E4B2:0045), which is said, with the
  list. A named port that does not exist (COM250) fails at once: "The
  system cannot find the file specified".
- **Against stand-ins** (the tests; 269 pass): the unofficial reader's
  test line `5856212600,,,,3.7,7A2938` parses to TD 3.7, #7a2938; a reading
  split across reads is heard once, whole; `clearScreen` is a message;
  lines with too few fields, a TD that is not a number, or a color that is
  not six hex digits are reported with why. `photogen library read white
  black --replay FILE` keeps a reading with each and leaves their color
  and TD; `--use` takes them; a library without readings is written byte
  for byte as before.
- **Screenshots** (`library_with_td1s`, `out/app/library-td1s*.png`),
  with made-up readings handed to the screen: the row says "not found: no
  port is a TD1S (USB E4B2:0045)…", a reading for the chosen Cotton White
  (TD 3.9, #ece8dc) is shown beside its library values (TD 2.5, #e6dddb)
  and kept, and "Use as its color and TD" sets them; the add form is
  filled from a reading.

## 2026-12-10: a hole or a loop to hang a cutout by

The user asked for "an ability to add a hole punch (or attach a hole
along the edge)", so a cutout can be a keychain or an ornament without
anything sharp to catch on clothing. Both are built (`--hang hole|loop`,
see [depth and texture](features/depth-and-texture.md)). Predictions from
the model and checks of the exported files, not prints.

The frog cut out as the user will print it next: `simulate` with the four
charted filaments and the calibration, `--width-mm 100 --base-thickness
0.6 --keep out/cutouts/frog-mask.png --border 1.5 --fit-subject --depth
out/next/frog-depth.png --texture 2.1`, defaults otherwise (a 3 mm hole
or opening, a 1.6 mm ring, placed above the subject's centre of area); and
the same with no texture ("level").

| Piece | Size, mm | Printed layers | Regions | Small | Tool changes | Error (mean / 95% / worst) | Slicer: volume, facets |
|---|---|---|---|---|---|---|---|
| 2.1 mm, nothing | 100.0 x 49.2 x 3.08 | 31 | 1,210 | 22 | 123 | 3.9 / 10.2 / 32.3 | 6,804.9 mm³, 212,652 |
| 2.1 mm, loop | 100.0 x 50.0 x 3.08 | 31 | 1,212 | 22 | 123 | 3.9 / 10.2 / 32.3 | 6,840.9 mm³, 214,860 |
| 2.1 mm, hole | 100.0 x 49.2 x 3.08 | 31 | 1,212 | 24 | 123 | 3.9 / 10.2 / 32.3 | 6,794.2 mm³, 213,036 |
| level, nothing | 100.0 x 49.2 x 1.00 | 5 | 660 | 12 | 20 | 3.3 / 7.1 / 26.8 | 3,322.8 mm³, 154,824 |
| level, loop | 100.0 x 50.0 x 1.64 | 13 | 668 | 12 | 28 | 3.3 / 7.1 / 26.8 | 3,356.4 mm³, 157,116 |
| level, hole | 100.0 x 49.2 x 1.00 | 5 | 662 | 16 | 20 | 3.3 / 7.2 / 26.8 | 3,315.7 mm³, 155,280 |

- **Place.** Both sit 49.4 mm from the piece's left, straight above the
  subject's centre of area, on the frog's back. The hole's centre is
  7.8 mm below the piece's top (the head stands higher than the back),
  with 1.2 mm of wall to the outline at its narrowest, so it cuts into
  the border and the subject just inside it. The loop's opening is
  centred 3.0 mm below the new top; it adds 0.8 mm to the piece's height
  (49.2 to 50.0 mm), since the back there is lower than the head.
- **The loop's height.** On the 2.1 mm piece the border beside the loop
  stands 10 to 11 layers above the base; the loop climbs from it to 13
  (1.64 mm with the base) and the steepest step between a loop pixel and
  any printed neighbour is 1 layer. On the level piece it climbs from the
  border's 5 layers to 13, steepest step 2. Counted from the description
  files by a script outside the tool.
- **What the loop costs.** At 2.1 mm, nothing: it stands within the
  texture's 31 layers, in Cotton White, which those layers already hold
  (123 tool changes either way; 2 more regions). On the level piece it
  adds 8 printed layers that hold only the loop; the count of tool
  changes, one per filament in each layer, rises from 20 to 28 for them,
  though the printer keeps one tool through them.
- **What the hole costs.** 2 more regions and 2 to 4 more small ones,
  where it cuts through the subject's layers; the color error is the same.
- **In the slicer** (Snapmaker Orca's `--info`), all six exports are
  manifold solids, of the sizes above (the loop's piece reads 50.09 mm
  deep, its smoothed curve).
- **Round.** In the 2.1 mm exports, every bottom corner of the base part
  within 0.2 mm of the hole's 3 mm circle lies on that circle to 5 µm; so
  do the loop opening's. Along the ring's 6.2 mm outer circle 71 corner
  vertices are on it to 5 µm, the rest within 0.06 mm, except two at
  0.15 mm where the ring meets the border's outline. Printed with
  `--stepped-outline`, no corner of the hole lies on its circle: they are
  0.09 mm inside it to 0.02 mm outside, as pixel steps are. Measured on
  the 3MF by a script outside the tool.
- **Plans with no hole or loop are unchanged**, byte for byte, against
  the tool at 1f73197 built from the same commit: the 2.1 mm cutout
  above, the level cutout, the 3 mm cutout without a border, a relief
  cutout with a border, a crop and a crop at 3 mm (folders, 3MF and
  description; only the reports' own folder names differ). Both builds
  give the 2.1 mm cutout as 6,804.9 mm³ in 212,652 facets, against
  6,797.6 mm³ in 212,556 when it was last read on 2026-12-10, from inputs
  that have changed since.
- **Seen by the agent.** In `shaded.png`, enlarged, the loop is a white
  ring above the back whose lower part merges into the border, and the
  hole a round white gap just inside the border. In the desktop screen's
  3D view (`out/app/cutout-loop-3d-*.png`, `cutout-hole-3d-0.png`; the
  screen's 1 mm base, so 3.48 mm tall, the loop 11 layers there because
  the border beside it is), from behind and low the ring stands out of
  the white border wall with its top running on from the border's top,
  no step to be seen; its side shows the black base under the white, as
  the border's does. From the front it rises just behind the frog's back
  with its opening clear. The 3D view draws pixels, not the smoothed
  outline, so the ring there is stepped. The placing view
  (`cutout-place.png`) shows the whole photo with the clicked point
  ringed.
- Outputs: `out/hang/frog-loop.3mf` and `out/hang/frog-hole.3mf` (and
  `level-*.3mf`) in the worktree that made them, with descriptions,
  previews and each run's pictures in `out/hang/<kind>/`.

## 2026-12-10: MobileSAM run by the tool itself, against the helper

`photogen object PHOTO OUT.png --point X,Y [--not X,Y] [--guess N]
[--candidates PREFIX]` runs MobileSAM (`Acly/MobileSAM` at commit
`0d3b4033`, the files the trial used, whose SHA-256 match Hugging Face's
listing) through tract 0.23.11 in `photogen-models`. The decoder is cut
before its enlarging steps (outputs `iou_predictions` and `low_res_masks`)
and the 256 x 256 masks are enlarged in Rust as the file's own two
`Resize` steps do (linear, half-pixel, 256 to 1024, padding cut off, then
to the photo). This desktop: 8 cores, 16 logical processors.

**Same input, tract against ONNX Runtime.** Each test image shrunk to the
encoder's size by Pillow and saved as PNG, so both runtimes read the same
pixels; the same eight clicks as below; both halves run by each runtime (a
scratch program and script, not kept). Confidences agree to 3e-6 at most;
the 256 x 256 logits, which run from about -100 to 40, to 0.0008 at most,
with one logit of 262,144 on the other side of 0 in one case (frog leaf)
and none in the others. The enlarging here against the file's own on ONNX
Runtime's low masks, to the encoder's size and to a second size per photo
(1305 x 870, 1920 x 1280, 798 x 1296, 1296 x 864): 1.5e-5 at most, no
pixel on the other side of 0.

**From the JPEG, the tool against `tools/object_mask.py`**, at the photos'
full size; the clicks are the trial's, read off its overlays to about a
pixel at 640 wide, so they may differ slightly from the trial's own. Share
of the photo's pixels on the other side of one half in the kept mask, the
largest of any guess, and the guesses' confidences (the tool's; the
helper's differ by 0.01 at most, in three of 32):

| Click | Kept (both) | Kept differs | Worst guess differs | Confidences |
|---|---|---|---|---|
| Frog, on its back (0.594, 0.508) | 2: the frog | 0.009% | 0.13% (guess 3) | 0.94, 0.94, 1.01, 0.75 |
| Leaf (0.105, 0.604) | 2: the leaf | 0.007% | 0.05% | 0.83, 0.95, 0.98, 0.95 |
| Leaf, not the frog | 0: the leaf | 0.22% | 0.22% | 0.80, 0.98, 0.97, 0.94 |
| Frog's eye (0.352, 0.536) | 2: the eye | 0.0003% | 0.02% | 0.80, 0.90, 0.97, 0.63 |
| Bird (0.469, 0.623) | 2: the bird | 0.003% | 0.26% (guess 3) | 0.82, 0.33, 1.01, 0.96 |
| Ground, not the bird (0.675, 0.899; not 0.469, 0.623) | 0: a leaf | 0.0007% | 0.14% | 0.86, 0.60, 0.88, 0.80 |
| Petal (0.647, 0.326) | 1: the outer petal | 0.0002% | 0.016% | 0.66, 0.99, 0.95, 0.89 |
| Rock in the stream (0.425, 0.637) | 3: the rock | 0.0006% | 0.010% | 0.86, 0.97, 0.96, 0.98 |

- Every case keeps the same guess as the helper. In the kept masks no 8-bit
  value differs by more than 11 levels of 255, except in the ground's one
  leaf (0.1% of the photo), by 27; and by 78 in another guess of that
  click, as small.
- The largest difference, the leaf with "not" on the frog, lies on the
  leaf's pale blotches beyond the frog (an overlay shows it), where the
  mask is soft and hovers about one half: the helper's mask takes in more
  of the blotches. Its 8-bit values differ by 6 levels at most there.
- Since the runtimes agree on the same input, the differences come before
  the model: the photo's decoding. Shrinking the bird with the tool from
  Pillow's own decoded pixels gives Pillow's shrunk photo to one level in
  0.34% of values; from the JPEG, the tool's decoder differs from Pillow's
  in 12% of values, by up to 5 levels, and the shrunk photos in 16%, by up
  to 3. The tool also places a click by the photo's rounded size (683 rows
  for the frog), the helper by the exact scale (682.5): under half a pixel
  of the encoder's.
- Overlays (the tool's kept mask in red beside where it and the helper's
  differ): `out/object/compare/<case>_overlay.jpg`. By eye (seven of the
  eight looked at) the masks are those the trial described: the whole frog
  with its legs, the eye, the leaf's upper part without the frog, the bird
  with its legs, one leaf for the ground, the outer petal alone, the rock
  alone.

**Times** (release build; the frog, 5221 x 3480, one click; several runs):

| | 8 threads (the default, half the logical processors) | 1 thread |
|---|---|---|
| Encoder, running | 0.65 to 0.72 s | 1.17 to 1.23 s |
| One click, running | 42 to 48 ms | 69 to 71 ms |

- Before the encoder runs, shrinking the 18-megapixel photo to 1024 x 683
  takes 0.43 to 0.45 s (0.08 s for the 2.5-megapixel bird), and preparing
  the encoder for that shape 0.13 s, which a second photo of the same shape
  is spared. The decoder is prepared once for each number of clicks, about
  0.12 s. Enlarging the kept mask to the frog's size takes 0.04 s. Reading
  both files takes 0.04 s.
- 4 threads gave 0.71 s, 2 threads 0.86 s and 16 threads 0.65 to 0.72 s,
  as 8 do: the trial's 2.2 s at 16 was not seen again.
- A run noted with the machine busy took 6.0 s for the encoder; times vary
  with what else runs.
- **Memory** (a scratch program's working set, sampled from outside, on a
  1024 x 683 photo): reading both files adds about 50 MB; seeing a photo
  brings it to about 95 MB over the idle program, with a peak working set
  of 266 MB while the encoder runs; after one click about 120 MB. A mask at
  the photo's size is 4 bytes a pixel on top (73 MB for the frog).
- The models crate's existing tests that run the real models still pass
  with the runtime shared, at their former times (subject 23.3 s first,
  13.9 s next).

## 2026-12-10: two more step charts read: green, magenta, orange and purple

Measurements from photos. `out/IMG_0832.CR3` (Charcoal Black, Cotton
White, Army Dark Green, Translucent Magenta) and `out/IMG_0831.CR3`
(Charcoal Black, Cotton White, Panchroma Orange, Panchroma Purple), both
on the tripod with the ring light, taken with a different, wider lens than
the earlier photos (the user's 16 mm prime), so the chart fills about 40%
of the frame's width.

**These are the first charts with a white base.** The earlier step chart
was printed with black and white loaded the other way round, which gave it
a black base and edge; these were printed as laid out, so their 2 mm
margin is white on white paper and `tools/develop_raw.py` could not find
them (it stopped with five corners where it wanted four). The helper now
finds everything printed darker than half the paper's level, takes the
dark parts together, fits the block's four sides and, told
`--light-margin 2 --chart-mm 76x68`, works the chart's corners outwards
from the patches. Checked by drawing the patch grid on both photos: grid
lines fall on the patch boundaries to about a pixel. On three earlier
photos (0824, 0826, 0827) its corners are within 1.2 px of the old
helper's. A wrong chart size is refused (76x60: "the patches found are
1.13 times as wide as tall ...").

**The photos read as well as the earlier ones.**

| | 0832 (green, magenta) | 0831 (orange, purple) | 0824 (the earlier step chart) |
|---|---|---|---|
| Paper, share of the sensor's range | 14.9% | 14.4% | 34.5% |
| Lighting evenness | 94% | 94% | 93% |
| Identical patches vary by | 1.0% of paper white | 0.7% | 1.2% |
| Fit alone, rms reflectance | 0.8% (9.3% from library values) | 1.2% (8.3%) | 1.1% |

- The lens is no downgrade for charts: evenness, patch variation and fit
  are as good or better, and black and white read as before (below). The
  paper is darker at the frame's corners by 8% (0.92 of its level near the
  chart), against 16% in 0827 with the prime, measured on the developed
  photos. The lens did not bow the chart's sides enough to be corrected.
- Both photos are underexposed by about a stop (paper at 15% of the
  sensor's range against the third asked for), which the helper reports.
  It cost nothing visible here.
- Not tested: fine detail. The photos look softer than the prime's, which
  matters for `compare` on a print with small regions, not for 8 mm
  patches.

**All five readings fit together** (`photogen fit`: step chart 0824,
validation chart 0826, the four-panel sheet 0821, then 0832 and 0831):

| Reading | Patches | Mean | 95% under | Exposure (R / G / B) |
|---|---|---|---|---|
| 0824 step chart | 72 | 1.4 | 3.6 | 1.000 / 1.000 / 1.000 |
| 0826 validation chart | 95 | 1.3 | 3.3 | 1.010 / 1.002 / 1.006 |
| 0821 sheet | 75 | 1.0 | 4.5 | 1.017 / 1.009 / 1.000 |
| 0832 green, magenta | 72 | 0.7 | 2.4 | 1.039 / 1.024 / 1.033 |
| 0831 orange, purple | 72 | 0.8 | 2.7 | 1.027 / 1.024 / 1.024 |

Adopted as `calibration.json` (the earlier one is kept as
`out/calibrate/calibration-before-0831.json`). Thick-sample color and how
much one 0.08 mm layer hides, library to measured:

| Filament | Library | Measured | Before this fit |
|---|---|---|---|
| Charcoal Black | #1c1c1c, 99% | #3f3f41, 100% | #3f3d40, 100% |
| Cotton White | #e6dddb, 46% | #eeebe4, 31% | #eeebe5, 31% |
| Translucent Yellow | #f6fa4f, 25% | #e3b644, 7% | #e3b744, 7% |
| Translucent Cyan | #19abfa, 21% | #3d84c0, 18% | #3d84c0, 19% |
| Army Dark Green | #515234, 51% | #656b52, 87% | new |
| Translucent Magenta | #d93b90, 15% | #a55672, 42% | new |
| Panchroma Orange | #f67419, 31% | #f78636, 74% | new |
| Panchroma Purple | #6c47b2, 100% | #7864a4, 95% | new |

- The earlier four barely move, and the earlier three readings fit as
  before (1.4, 1.3, 1.0). The frog with the charted four is predicted the
  same under both (mean 3.5, 95% under 7.9; 3,102 regions against 3,019).
- **The three new opaque filaments hide far more than their library TDs
  say:** Army Dark Green 87% a layer where the library implied 51%,
  Panchroma Orange 74% against 31%. Translucent Magenta hides 42% against
  15%. A translucent filament's thick-sample color is the least certain
  number here: 16 layers do not make a thick sample of it.

**What this does to the suggestions for the user's photos** (predictions;
the two-faces photo at 180 mm, flat, five layers on a 1 mm base; base
first):

| Set | Before, from library values | Now |
|---|---|---|
| Cotton White, Army Dark Green, Panchroma Purple, Panchroma Orange (`suggest`'s first on 2026-12-09) | 4.6 | 9.9 |
| Cotton White, Charcoal Black, Army Dark Green, Panchroma Orange | 5.1 | 5.9 |
| Charcoal Black, Cotton White, Translucent Magenta, Translucent Yellow | 5.0 | 4.6 |
| Cotton White, Charcoal Black, Translucent Magenta, Translucent Yellow | not run | 4.5 |
| Charcoal Black, Cotton White, Translucent Yellow, Translucent Cyan (the first four charted) | 7.5 | 7.4 |

- The set suggested first on 2026-12-09 was an artefact of library
  values: filaments that hide in one or two layers cannot blend in five
  thin ones. This is the second time library values have misled (the first
  was the charted four at 15.4 against 2.3 on a print).
- `suggest` now ranks Cotton White (base), Charcoal Black, Translucent
  Magenta, Translucent Yellow first for the two-faces photo (3.6 on its
  small sample) and Charcoal Black (base), Cotton White, Translucent
  Magenta, Translucent Yellow first for the dog cutout judged by its
  subject (2.6). **Every filament in that set is now measured.**
- As seen in the two-faces prediction with that set on black: skin is warm
  tan and pink, not green; the blue clothing turns grey-purple (the set
  has no cyan) and the yellow cushion yellow-green.
- Sets ranked just below still lean on unmeasured filaments (Translucent
  Natural as a base, Panchroma Black, Panchroma Yellow, Army Blue).

**The TD1S against one chart, so far:** the meter's six agreeing readings
of Translucent Cyan give TD 5.3 to 5.4 and about #2b73f6; the library has
TD 5.3 and #19abfa; the chart gives a thick-sample color of #3d84c0. So
the meter reproduces the library's TD and neither color is the chart's.
One filament only.

## 2026-12-10: objects on levels, planned on the frog

`simulate --level MASK:MM` stands each chosen object on a flat sheet of
base at its own height, the same color stack on top, a later mask over an
earlier one, with texture over each level's own depth if asked. All
numbers here are **predictions** from the model and checks of the exports;
nothing is printed.

**Masks**, made by the tool (`photogen object`, MobileSAM) from the frog
photo: the frog at (0.594, 0.508), guess 2, 21.8% of the photo; the leaf
under it at (0.105, 0.60), guess 2, 24.5%; both together with the two
clicks, guess 0, 44.9%. Overlays by eye: the leaf mask covers the upper
leaf without the frog, the two-click mask the frog and the upper leaf.

**Setting:** White-lipped tree frog, whole picture 150 mm wide (375 x 250
px at 0.4 mm), Charcoal Black (base), Cotton White, Translucent Yellow,
Translucent Cyan with `calibration.json`, five color layers of 0.08 mm on
a 1 mm base, depth map `out/next/frog-depth.png`, defaults otherwise.
Outputs in `out/levels/` of the worktree. 1 mm rounds to 13 layers (1.04
mm).

| Plan | Size, mm | Printed layers (with color / base alone) | Regions (small) | Tool changes | Error mean / 95% / worst | Steps of 3+ layers: on an edge / within 2 px | Slicer |
|---|---|---|---|---|---|---|---|
| Level, no levels | 150 x 100 x 1.40 | 5 (5 / 0) | 2,310 (53) | 20 | 3.5 / 7.8 / 29.0 | – | manifold, 20,999 mm³ |
| (a) leaf 1 mm, frog 2 mm, level tops | 150 x 100 x 3.40 | 30 (15 / 15) | 2,475 (54) | 75 | 3.5 / 7.9 / 29.0 | 1,401: 57% / 29% | manifold, 31,470 mm³ |
| (b) as (a) with 1 mm texture on each | 150 x 100 x 4.44 | 43 (43 / 0) | 3,030 (68) | 168 | 3.6 / 8.2 / 30.3 | 1,544: 57% / 30% | manifold, 37,303 mm³ |
| (c) texture 3 mm, no levels | 150 x 100 x 4.44 | 43 (42 / 1) | 3,222 (82) | 164 | 3.6 / 8.3 / 29.5 | 1,103: 57% / 27% | manifold, 42,040 mm³ |
| (d) cutout of frog and leaf, 1.5 mm border, `--fit-subject`, frog 1 mm up | 150.0 x 60.0 x 2.44 | 18 (10 / 8) | 1,546 (24) | 56 | 2.8 / 5.8 / 28.6 | 430: 38% / 28% | manifold, 13,735 mm³ |
| (d) without levels | 150.0 x 60.0 x 1.40 | 5 (5 / 0) | 1,449 (22) | 20 | 2.7 / 5.7 / 28.6 | – | manifold, 10,284 mm³ |

- **Shares.** (a): the ground (background, lower leaf, stem) 53.1%, the
  leaf 24.9%, the frog 21.9%. (d): of the subject (75.1% of the piece's
  rectangle, one piece), the leaf, as ground, 54.0%, the frog 46.0%.
- **What levels cost.** In (a) each level's five color layers lie in
  printed layers of their own (1 to 5, 14 to 18, 26 to 30), each holding
  all four filaments: 60 tool changes against the level print's 20. The 15
  layers between hold the black base alone; the statistics count one for
  each (the 75), though the printer keeps one tool through them. So
  levels further apart than the color stack cost tool changes in
  proportion to their number, besides height. In (d), the 8 layers
  between hold the frog's base and the border's white: 2 each. With 1 mm
  of texture on each level (b), every printed layer holds color, and the
  cost is that of 3 mm of texture alone (168 against 164).
- **Lines between levels on the picture's edges.** With that step turned
  off (a scratch build): (a) 46% of steps on an edge, 40% within 2 px,
  67 small regions, worst 33.8; on: 57%, 29%, 54, 29.0. (d): 28% on an
  edge, off; 38% on. A strip of 3 px either side instead of 2: 55% (a) and
  35% (d), no better; 2 px is kept. Edges are 3% of neighbouring pairs.
- **Texture over each level** in (b): each of the three levels rises up
  to 13 layers (1.04 mm) over its own range of depth; `texture.png` shows
  the frog's head as the frog's nearest point and the upper leaf graded
  on its own, rather than the frog all at the top.
- **Border and loop beside a raised level** (d), read from the layer
  pictures: along its length the border steps by at most one layer.
  Beside the subject, 169 of its 2,609 neighbouring pairs (6.5%) differ
  by more than 2 layers, by 7 at most: where the frog's 13-layer cliff
  meets the outline, the border ramps across it, below the frog on its
  side and above the leaf on the other, as it does at texture's cliffs.
  A loop placed on the frog's edge at the bottom (`--hang loop --hang-at
  0.75,0.95`) stands 18 layers (2.44 mm), the raised piece's height, and
  meets the border with steps of at most one layer; the piece is 150.0 x
  63.6 x 2.44 mm, manifold, 13,788 mm³.
- **Unchanged without levels.** Five plans made by the binary before this
  work and after it (level 150 mm; 3 mm texture; a 2 mm textured cutout
  with a border, sized by the subject, with a loop; a terraced 1.2 mm
  cutout with a hole; a relief crop), each exported: all 164 pictures,
  3MFs and descriptions are identical byte for byte; only the folder
  names in the logs differ.
- **The pictures.** In `shaded.png` of (a) each level is flat, and its
  cliffs show as dark lines where they face down and right (the upper
  leaf's lower edge over the stem, the frog's underside over the lower
  leaf) and faintly light where they face the light (the leaf's top edge
  against the background); the frog's back against the pale leaf hardly
  shows. (b) adds texture's shading within each level: the frog's head
  and legs rounded, the leaves' surfaces graded, and the same cliffs. (c)
  shades the whole scene as one surface, with softer lines round the
  frog. In (d) the line between frog and leaf follows the frog's mask
  closely (`zoom_lines.png`).
- **Time** (the whole `simulate` run, reading the 18-megapixel photo and
  masks included, no export, two runs): level 0.84 to 0.87 s, (a) 1.2 to
  1.4 s, (b) 1.7 s, (c) 1.3 s.

## 2026-12-10: picking the subject by clicking it, in the desktop screen

"Pick…" on the subject mask row of the desktop screen runs MobileSAM as
`photogen object` does, through the desktop's own host: the photo within
the crop seen once, each change to the clicks answered off the screen's
thread, the guess in use drawn as a tint from the model's 256 x 256 mask.
The frog photo (5221 x 3480), whole unless said. Measured on this desktop
(8 cores, 16 logical processors) **while other agents' builds ran on it**:
the processor was 70 to 100% busy in the samples, so these times are
noisy and probably high. Times from the screenshot test `picking` (two
runs; clicks made through the screen's own calls, not the pointer, timed
from the call to the end of the frame that draws the tint) and the app's
test `keeping_the_click_model` (two runs).

- **Shrinking the photo for the encoder** now takes 0.07 s for the frog
  (`photogen object`, two runs), against 0.43 to 0.45 s before (entry
  above): one pass from linear light to 8-bit sRGB and the bilinear
  shrink, rows shared over the processors. A unit test checks that it
  gives exactly the values of the two steps apart, on uneven photos,
  crops, both filters and enlarging. The same runs: encoder 0.64 to 0.65
  s, preparing it 0.12 to 0.13 s, a click 40 to 42 ms, the kept mask guess
  2 at confidence 1.01, as before.
- **Time to the first tint on a new photo**: from opening the view to the
  photo seen, 0.99 and 1.04 s (the model read and prepared, the photo
  shrunk, the encoder run); the first click's tint 0.16 and 0.19 s later,
  so 1.15 and 1.23 s from opening. In the memory runs seeing took 0.97 s
  and, with the machine busiest, 4.9 s.
- **Click to tint**: 0.046 s for the leaf, the decoder already prepared
  for one click (the model 0.042 s), and 0.043 and 0.072 s from an undo to
  its tint. The first click of each new number of clicks waits for the
  decoder to be prepared for it: 0.16 to 0.19 s for the first click on the
  frog, 0.16 and 0.29 s for the "not" on the frog (two clicks). In the
  memory runs, once prepared, 0.044 to 0.055 s for one, two and three
  clicks, and 0.19 to 0.25 s the first time (0.47 to 0.64 s in the busiest
  run).
- **Reopened** on the same photo and crop: ready in 0.004 and 0.005 s,
  nothing seen again. **A new crop** (0.3, 0.2 to 0.9, 0.85) under the
  open view: seen again in 1.08 and 1.35 s with the model kept (0.99 and
  3.7 s in the memory runs), a click there then 0.04 to 0.07 s.
- **Use**: the guess brought to the photo's size and placed back, 0.11 and
  0.17 s. The plan from the picked frog (a piece 123.2 x 58.0 mm, 3.4
  mean, 95% under 8.0, 20 tool changes) matches line for line the plan
  from its PNG saved and opened again.
- **The guesses** (share of the photo by the low mask's cells): a click on
  the frog's back gives 0.218, 0.132, 0.217 and 0.560; guesses 0 and 2 are
  the same whole frog, so the screen counts three sizes; the model's choice
  is the whole frog (22%), "Larger" the frog and most of the leaf (56%).
  The leaf at 0.105, 0.60 gives 0.242, 0.123, 0.244, 0.456, the model's
  choice its upper part without the frog (24%); with a "not" on the frog,
  the single answer, 15%, the leaf's upper left. Within the crop above, a
  click on the back gives the back and head without the legs (28% of the
  crop) as the model's choice; "Larger" there has the whole frog.
- **Memory** (the test process's working set, sampled from outside every
  0.25 to 1.3 s): the photo read, 214 MB; the model loaded and the photo
  seen, 308 MB; after clicks of one, two and three points, 377 MB; the
  photo let go, the model and a crop seen held, 176 MB; the model let go,
  18 MB. So picking holds about 90 MB after seeing and about 160 MB once
  three numbers of clicks are prepared, beyond the photo. The peak while
  the encoder ran was not caught at this sampling. The screen keeps the
  model and the last photo seen until it closes, as it keeps the subject
  model.
- **Seen by the agent** (`out/app/pick-*.png` in the worktree that made
  them): `pick-fetch-ask` asks before fetching, naming both files, their
  addresses and where they are kept, 45 MB together; `pick-frog` tints the
  whole frog blue, legs and eye included, with the leaf clear, and the
  click marked green; `pick-frog-larger` tints the frog and the leaf
  around it; `pick-leaf` tints the leaf's upper part, the frog left
  clear; `pick-leaf-not-frog` shows the red "not" mark on the frog and a
  smaller tint over the leaf's upper left; `pick-cropped` shows the crop
  enlarged with the back and head tinted; `pick-used` the cutout planned
  from the picked mask, the row's "picked here" cut short to "pick…" for
  want of room beside five buttons, with
  "Picked" under it. The tint is soft at
  the frog's edge, a few screen pixels, as the 256 x 256 mask is. Nothing
  was fetched: the model files were already in this machine's cache, so a
  real download's progress in the view was not seen.

## 2026-12-10: the TD1S read for the first time, and readings that must agree

- **The user's first run** (`photogen td1s --raw`, Windows), as they
  reported it: the meter was **found on COM14 by its USB ids** (E4B2:0045)
  and opened with **DTR and RTS raised**, and it sent lines in the
  **expected format**. Each reading came after **two `clearScreen`
  lines**. The user reports "a nonzero read error rate".
- **One spool, Panchroma Translucent Cyan (library TD 5.3, #08abfb), read
  eight times**, in order:

  | Line | TD | Color |
  |---|---|---|
  | `50591149876,,,,11.1,665E96` | 11.1 | #665e96 (purple) **far off** |
  | `51805838229,,,,5.3,2B74F9` | 5.3 | #2b74f9 |
  | `52416587514,,,,5.4,2A73F6` | 5.4 | #2a73f6 |
  | `53085622368,,,,100,5B486D` | 100 | #5b486d (dull purple) **far off**, at the meter's ceiling |
  | `55713881523,,,,5.3,2A71F2` | 5.3 | #2a71f2 |
  | `56714637104,,,,5.3,2B72F4` | 5.3 | #2b72f4 |
  | `57413461233,,,,5.4,2B74F9` | 5.4 | #2b74f9 |
  | `58076283358,,,,5.4,2B72F5` | 5.4 | #2b72f5 |

  Six agree: TD 5.3 to 5.4 (2%), colors at most **1.3** apart (100 times
  Oklab distance, measured in `the_first_spool_read_settles_on_its_six_close_readings`).
  The two outliers are far off in both: the nearer is **15.2** from the
  six in color and 5.7 mm in TD. Why is not known: perhaps a strand not
  fully in, perhaps the meter. The first field rises by about 1e9 a
  second, so it may be the meter's clock in nanoseconds; a guess from the
  spacing, not a fact. The `--raw` output then showed bytes as the port
  handed them over ("c", then "learScreen\n"), which read as a parsing
  bug though the lines were put together correctly.
- **What was built from it:** a filament's readings settle when three
  agree (TD within 0.2 mm or 5%, color within 3), at their median; the rest
  are set aside, kept but never used, and only a settled value can become
  a filament's color and TD ([filament library](features/filament-library.md#td1s)).
  `library read` asks for a spool until it settles. `--raw` now shows whole
  lines; `--bytes` shows the pieces.
- **The eight lines replayed** (each after two `clearScreen`, the first
  letter of each `clearScreen` in a read of its own): settled on six, the
  first and fourth set aside, at **TD 5.3, #2b72f5** (within 1 of #2b73f6).
  Read in order with three to agree, the spool settles at the fifth
  reading, on TD 5.3, #2a73f6. The meter's settled color is 14.5 from the
  library's #08abfb; the meter may read a strand differently from a thick
  sample, so this says nothing yet about either.
- **On this machine with the meter plugged in, no strand pushed:**
  `photogen td1s --raw --timeout 4` listed COM14 as USB E4B2:0045 among
  eight ports, opened it as found by its USB ids, and heard nothing in
  4 s; the desktop screen's host also found and opened it ("listening on
  COM14", `out/app/library-td1s*.png`, where the readings shown are made
  up).
- Tests: 286 pass, 7 ignored (the ignored need model files or the screen).

## 2026-12-10: a tab to hang a cutout by, beside the ring

**The user's judgment, from the slicer's preview** of `frog-hole.3mf`
and `frog-loop.3mf` (the last entry but two): the hole is "reasonable",
and they liked its centring; the ring looks easy to snap off. They asked
for a mode merged into the piece, "roughly G1 continuous bump along the
border". It is built as a tab (`--hang tab`): the outline swells into a
disc 2 mm wider all round than a 3 mm hole, joined to the outline by
fillets of 2.5 mm radius, made by closing the piece and disc together near
the disc; the hole keeps 0.8 mm from the subject. Predictions and checks
of the exported files, not prints; the 2.1 mm frog as before (100 mm,
0.6 mm base, 1.5 mm Cotton White border, sized by the subject).

| Piece | Size, mm | Layers | Regions (small) | Tool changes | Error | Slicer |
|---|---|---|---|---|---|---|
| 2.1 mm, tab | 100.0 x 49.2 x 3.08 | 31 | 1,211 (22) | 123 | 3.9 / 10.2 / 32.3 | manifold, 6,843.3 mm³, 214,356 facets |
| level, tab | 100.0 x 49.2 x 1.64 | 13 | 668 (12) | 28 | 3.3 / 7.1 / 26.8 | manifold, 3,357.4 mm³, 156,612 facets |

- **Place**: 49.4 mm from the left, its hole centred 3.8 mm below the
  piece's top, straight above the subject's centre as the ring and hole
  are. The tab rises no higher than the head, so the piece keeps its
  size.
- **Height**: 13 layers (1.64 mm with the base) at least, the ring's
  least height, climbing from the border's 10 to 12 layers with no step
  over 1 layer between neighbours (from the level piece's 5 layers, 2).
- **Where each meets the piece** (counted on the description files by a
  script outside the tool: printed pixels just outside the former
  outline). The ring covers 3.2 mm of it, at 11 layers (1.48 mm with the
  base), and its far side is 1.6 mm wide and 1.64 mm tall (2.6 mm²); it
  meets the outline in two re-entrant corners. The tab covers 8.4 mm, at
  10 to 12 layers (1.40 to 1.56 mm), its hole taking 4 pixels of the
  former piece; its wall beyond the hole is 2.0 mm wide and 1.64 mm tall
  (3.3 mm²). On the level piece: 3.2 mm at 1.08 to 1.16 mm for the ring,
  8.4 mm at 1.00 to 1.08 mm for the tab.
- **The outline in the exported mesh** (the base part's bottom face drawn
  at 40 px a mm and traced, script outside the tool): the sharpest turn
  between stretches 0.4 mm long, within 8 mm of the join, is 16° with the
  tab, 13° on the same stretch with nothing, and 134° with the ring, at
  its join. Seen drawn: the ring is a circle standing on the outline with
  a sharp notch either side; the tab a smooth bump, concave fillets
  running into a rounded crown. Its crown is a little flat, lying up to
  about 0.2 mm inside its circle. Moving the crown's corners onto the
  circle, as the ring's are, left a kink of about 0.15 mm where the
  crown met the fillet (29° turn), so the crown is left to the outline's
  smoothing.
- On a made-up block in the tests, the outline near a tab turns at most
  29° over two corners, against 83° for a tab with a 0.1 mm fillet and
  23° at the block's own rounded corners.
- **The hole**: every bottom corner within 0.2 mm of its 3 mm circle lies
  on it to 5 µm.
- **Seen enlarged** in `shaded.png` and `cutout.png`: a white bump on the
  back with the round hole low in it, just above the subject, and
  fillets on both sides running into the border.
- **The desktop screen's 3D view** (`out/app/cutout-tab-3d-*.png`; the
  screen's 1 mm base, so the tab stands 12 layers there, 1.96 mm): from
  behind and low, the white border wall swells out into the tab and back
  with no corner and no step in its top, the hole low in the bump; the
  black base shows under the white along the tab's side as it does along
  the border's.
- **Plans without a hole, loop or tab** are unchanged byte for byte
  against the tool at 1f73197 for the six cases of the earlier entry.
- Outputs: `out/hang/frog-tab.3mf` and `level-tab.3mf` with their
  descriptions, pictures in `out/hang/tab/` and `out/hang/level-tab/`,
  enlarged views `out/hang/zoom-tab.png` and the traced outlines
  `out/hang/mesh-compare.png` (nothing, ring, tab), in the worktree that
  made them.

## 2026-12-10: three prints laid out with the new calibration

Predictions, from the merged build with the eight-filament
`calibration.json`. Nothing here is printed.

| File | What | Size, mm | Layers above the base | Tool changes | Mean error | Regions (small) |
|---|---|---|---|---|---|---|
| `out/next/frog-keychain-tab.3mf` | The 2.1 mm frog cutout, gentle border, hung by a tab; the charted first four on a 0.6 mm base | 100.0 x 49.2 x 3.08 | 31 | 123 | 3.8 | 1,182 (28) |
| `out/next/frog-levels-cutout.3mf` | Frog and leaf cut out together at 150 mm, 1.5 mm border, the frog on a level 1 mm (13 layers) above the leaf, level tops; 1 mm base | 150.0 x 60.0 x 2.44 | 18 | 56 | 2.7 | 1,537 (25) |
| `out/personal/dog-cutout-3mm-tab.3mf` | The user's dog photo cut out at 100 mm with 3 mm of texture, 1.5 mm border and a tab; Charcoal Black (base), Cotton White, Translucent Magenta, Translucent Yellow; 0.6 mm base | 100.0 x 157.6 x 4.04 | 43 | 172 | 3.2 | 2,093 (107) |

- Under the calibration before today's the tab frog was 3.9 with 1,211
  regions (22 small); with that calibration the merged build's file is
  byte-identical to the one the tab's builder checked in the slicer. The
  three files above were not opened in the slicer.
- The dog, level and judged by its subject, with three sets that are
  wholly measured: Charcoal Black, Cotton White, Translucent Magenta,
  Translucent Yellow 3.0; the first four charted (yellow and cyan) 4.7;
  Cotton White, Translucent Cyan, Translucent Magenta, Translucent Yellow
  7.1 (95% under 22.2: with no black its darks fail).
- As seen in the dog's prediction: a cream dog with tan shading and dark
  eyes and nose; the ball olive, darker and duller than its bright green,
  since the set has no cyan. The depth map raises the head and ball
  toward the viewer; 107 small regions is more than the frog's cutouts
  had, mostly in the fur.

## 2026-12-10: the tab seen in the slicer, and the desktop screen tried

The user's judgments and reports, none from a print:

- **Tabs "look great in the slicer".** The dog cutout with a tab
  (`out/personal/dog-cutout-3mm-tab.3mf`) is queued to print.
- The 3MF's objects being named by their filament resolved for the user
  which object goes on which tool.
- **In the desktop screen** placing a hole or tab, the border's settings
  and exporting work as expected. Four things found there:
  - With a level border, a tab does not stand at the border's height.
  - A tab's top follows the depth map beyond the subject, so its surface
    varies where it should not.
  - The screen accepts border widths that the nozzle prints badly or not
    at all, without a word.
  - The 3D view is not antialiased and draws holes and borders far more
    jagged than the slicer shows the export. Worth polishing if it does
    not mean forking egui.

## 2026-12-10: the tab's height made plain, and warnings for thin widths

From the user's look at the tab (it "looks great", placement works):
with a level border the tab did not stand at the border's height; "tabs
do seem to follow the depth map past a crop as well, so the tab surface
will vary"; and unprintable border sizes are accepted without a word.
Predictions, not prints; the frog cutout as before (100 mm, 0.6 mm base,
1.5 mm Cotton White border, sized by the subject), with `calibration.json`
of eight filaments.

**The causes.** A tab was built as a ring is: it stood at least 1.6 mm
with the base and climbed from each border column it touched, 1.5 layers
a pixel. Under a level border lower than 1.6 mm (a level piece: 5 layers)
it climbed from 5 to 13 instead of standing flush. Beside a following
border it climbed from columns of different heights, and the following
border carries the subject's heights, which come from the depth map
inside the subject; so the tab's top took on the subject's variation
there. Nothing read the depth map outside the subject: a tab's columns
are emptied at the cut and built afresh, and a test now changes the
depth map everywhere outside the subject and gets the same plan byte for
byte.

**Now** a tab is part of its border with one plain height: under a level
border the border's own; beside a following border half way between the
lowest and highest border columns it touches, or 1.6 mm with the base if
that is taller, the border climbing or falling to it no faster than 1.5
layers a pixel. A first try took the tallest column it touched; at a step
in the subject that raised the low side's border by up to 13 layers,
9 above the subject beside it. A second took the middle column by count,
which at the head's step was the low side's 11, leaving the tab at 13 and
lowering the head's border by up to 10.

Tab heights, counted on the description files by a script outside the
tool (layers above the base; "border" the border columns changed):

| Case | Before | After |
|---|---|---|
| 2.1 mm, following, above the centre | 10 to 13 (5, 12, 33 and 102 columns) | all 152 at 13; 25 border columns raised 1 to 2 |
| 2.1 mm, following, at the head's step (`--hang-at 0.272,0.38`) | 11 to 24, spread across | all 149 at 18; border raised up to 6 on the low side, lowered up to 4 on the high |
| level piece, level border | 5 to 13 | all 152 at 5, flush |
| 2.1 mm, level border | all at 31 | all at 31, flush |
| level piece, following border | 5 to 13 | all at 13; 147 border columns raised 1 to 7 |

The steepest step between a tab column and any printed neighbour is 1
layer above the centre and 2 at the head's step. The ring is unchanged:
it is not part of the border, so under a level border on a level piece it
still climbs from 5 to 13. A hole in a level border leaves it level (a
test). Color error and tool changes are as without the tab (3.8 mean,
123 at 2.1 mm); the tab frog has 1,182 regions (28 small) against 1,181
(28) with nothing.

**Exports**, Snapmaker Orca `--info`, all manifold: `out/hang/frog-tab.3mf`
(2.1 mm, following) 100.0 x 49.2 x 3.08 mm, 6,844.6 mm³ in 214,116
facets; `out/hang/frog-tab-level.3mf` (2.1 mm, level border) 7,452.9 mm³
in 213,060; `out/hang/level-tab-levelborder.3mf` 100.0 x 49.2 x 1.00 mm,
3,346.7 mm³; `out/hang/level-tab.3mf` 1.64 mm, 3,370.0 mm³. In the
desktop screen's 3D view (`out/app/cutout-tab-level-3d.png`) the tab
under a level border is one flat white band with the border, the hole in
it.

**Widths the nozzle prints badly** (`job::width_warnings`). The border,
a ring, a tab's wall and a hole's wall are drawn in whole pixels, so each
is judged at its width rounded to whole pixels of the print. Under one
line of the nozzle it cannot print; one line wide it is a single wall
that can tear or lift; two lines hold. A hole under 2 mm may not pass a
key ring's wire (about 1.5 mm), a printed hole coming out a little small;
under one line it closes up. Warnings, not refusals. At 0.4 mm pixels
and nozzle, a 0.6 mm border warns: `Warning: The border (0.6 mm) is
printed 0.4 mm wide in whole 0.4 mm pixels, and is one line of the 0.4 mm
nozzle: a single wall, fragile, that can tear or lift`; a 0.1 mm border
"rounds to no whole 0.4 mm pixel, so none is printed"; with 0.2 mm pixels
a 0.2 mm border "is narrower than one line of the 0.4 mm nozzle and cannot
print"; a 1.5 mm hole "is under 2 mm: a printed hole comes out a little
small, and a key ring's wire is about 1.5 mm". The hole's wall (1.2 mm)
warns only on a nozzle over 0.6 mm. None appears at the defaults. The
screen shows the few words ("0.4 mm: one line", "too small for a key
ring") on a row under the control, the sentence on hovering
(`out/app/cutout-thin-warnings.png`).

**Unchanged** byte for byte against the tool at 1f73197: the six plans of
the earlier entries (cutouts at 2.1 mm, level, 3 mm without a border, in
relief, and two crops), folders, 3MF and descriptions.

## 2026-12-10: the 3D view's outline as the export has it, and its edges smoothed

The 3D view now moves the corners of a smoothed cutout's pixels by the
export's own `CornerShift` (the plan's `outline`, holes and tabs rounded
into it), each such pixel built on its own as the export builds it; and
the desktop window is drawn with four samples a pixel (eframe's
`multisampling` with its wgpu renderer). The frog, its depth map
(`out/next/frog-depth.png`) and mask (`out/cutouts/frog-mask.png`), cut
out with a 1.5 mm border and a tab, textured, sized by the subject; the
screenshot test `solid_view`, three runs before and three after with the
machine quiet, alternating builds of the same tree.

| | Faces | Built | Projected a frame | Screen frame, turning |
|---|---|---|---|---|
| 100 mm (250 x 123 px), before | 5,106 | 0.9 to 1.0 ms | 0.06 to 0.09 ms | 0.56 to 0.67 ms |
| 100 mm, after | 8,038 | 1.1 to 1.2 ms | 0.13 to 0.18 ms | 0.60 to 0.68 ms |
| 180 mm (449 x 218 px), before | 9,315 | 2.8 ms | 0.13 to 0.14 ms | 0.64 to 0.67 ms |
| 180 mm, after | 14,735 | 3.4 to 3.5 ms | 0.32 to 0.33 ms | 0.87 to 1.01 ms |
| Worst case, 450 x 350, nothing merges, before | 1,801,987 | 55 to 59 ms | 52.3 to 52.4 ms | |
| Worst case, after | 1,801,987 | 59 ms | 51.3 to 51.9 ms | |

- "Projected" leaves out egui's own handling (0.01 to 0.14 ms here) and
  the graphics card; "screen frame" is a whole step of the screen in the
  test harness with the solid turning, drawing to the card left out.
- A first version that tested every face for a turned wall at each frame
  projected the worst case, which has no outline, in 67 to 82 ms in three
  runs just before the "before" runs above gave 52 ms; keeping the turned
  walls' directions apart, looked up only for those walls, gives 51 to
  52 ms. Earlier runs, with other agents' builds on the machine, varied
  by up to three times.
- The cost grows with the outline's length, not the print's area, so it
  is applied at every size.
- A unit test checks that every moved corner of a rounded test disc is
  drawn where the export's meshes put it, and that the solid has no
  corner the export lacks.
- **Seen by the agent**, the 3D pane alone (`out/app/solid-<view>-<tag>.png`
  in the worktree that made them; tags `before`, `after` drawn at one
  sample a pixel, `after-aa` drawn at twice the pixels and averaged four
  to one, standing in for multisampling, which the test renderer cannot
  do): before, the tab's hole is a stepped square-ish pit and the tab's
  and border's edges are staircases of whole pixels (`solid-tab-before`,
  `solid-tab-closer-before`, `solid-nose-before`). After, the hole is a
  round pit, the tab swells from the border in smooth curves, and the
  border along the nose is a smooth band whose wall turns with it;
  the line between the border and the frog's colors is smooth too, as the
  export smooths it. Still stepped: the colors inside the frog and the
  contour lines where texture steps a layer (the yellow lines in
  `solid-nose-*`), which the export keeps on pixels too; the hole's wall
  shows each pixel's facet as a band of its own shade. The one-sample
  pictures show stair-stepped silhouettes a pixel high along the curves;
  the four-sample ones show them blended. A thin line across the tab
  where the border and the tab differ by a layer is there before and
  after.
- **Not seen**: the desktop window with multisampling was started on
  this machine and ran (responding, no error) for 8 s, but no one looked
  at it; its cost on the graphics card is not measured. In a browser
  eframe asks for WebGL with the browser's defaults, whose antialiasing is
  on by default; the page was compiled and checked only, not run.

## 2026-12-10: the smoothed 3D view and the browser page tried by the user

The user's judgments and reports:

- **The 3D view's smoothing and antialiasing "look good"**, seen live.
- **The browser page, tried by hand:** "all implemented features seem to
  work so far and the 3d view works fine with models pulled from disk".
  Its largest gap is the image models; reading the TD1S there (Web
  Serial) "would be a nice parity touch".
- **A tab still stands above the border** on a piece with no depth map
  and no texture, with a following border; with a level border it is
  flat. The cause is known: the tab's least height of 1.6 mm, which a
  1.0 mm piece's border is below.
- **The first run** does not make clear how to proceed with no filament
  library.

**Hosting the page, as looked up on 2026-12-10** (the makers' own pages
unless said otherwise):

| | Cloudflare Pages | GitHub Pages |
|---|---|---|
| Largest file | 25 MiB | not looked up today |
| Files, free plan | 20,000 | |
| Site size | | 1 GB |
| Traffic | "free and unlimited" requests for static files, by a third party's account; not on Cloudflare's limits page | a soft limit of 100 GB a month, past which a site may be throttled |
| Response headers | a `_headers` file, up to 100 rules | not looked up today; from memory, none can be set |

- Cloudflare R2, for files too large for either: 10 GB stored and no
  charge for traffic out on the free tier, then $0.015 a GB a month.
- The page's two programs are 2.6 MB compressed together (2026-12-09),
  far under either limit. The model files (99 and 115 MB, and MobileSAM's
  28 and 16 MB) are over Cloudflare Pages' per-file limit apart from
  MobileSAM's decoder; Hugging Face serves them to a page on another site
  (checked 2026-12-09).
- From memory, not looked up: a GitHub Pages site published by a workflow
  is uploaded as an artifact, not committed, so builds need not grow the
  repository.

## 2026-12-10: a tab no higher than its border, a least height, and a thin-tab warning

The user found a tab standing above a following border on a piece with
no depth map and no texture, and decided that a tab stands no higher
than the border it is part of, in every border mode. The tab's 1.6 mm
floor is gone: beside a border its plain top is half way between the
lowest and highest border columns it touches, and nothing more. A least
height (`--tab-least MM`, "Tab height: at least" in the screen) raises it
when asked, the border climbing to it at 1.5 layers a pixel; it is off
unless asked, and older settings files read as off. The ring keeps its
1.6 mm least.

**Heights**, in layers on the 0.6 mm base, predictions with the
eight-filament calibration, frog cutout at 100 mm sized by the subject,
1.5 mm border, tab above the centre unless said:

| Case | Tab before | Border beside it before | Tab now | Border beside it now |
|---|---|---|---|---|
| level piece, following border (the user's case) | 13 (1.64 mm) | 12 in all 26 columns (5 without a tab) | 5 (1.00 mm) | 5, as without a tab |
| level piece, `--tab-least 1.6` | | | 13 (1.64 mm) | 12, climbing from 5 |
| 2.1 mm, following | 13 (1.64 mm) | 12 in all 26 (10 to 12 without) | 11 (1.48 mm) | 10 to 12, as without |
| 2.1 mm, at the head's step (`--hang-at 0.272,0.38`) | 18 (2.04 mm) | 17 to 20 | 18 | 17 to 20, unchanged |

No tab column is more than 1 layer from a printed neighbour, 2 at the
head's step. With the tab as tall as the border, the level piece's plan
has the regions and tool changes of the plan without a tab (648 regions,
20 tool changes, against 656 and 28 before); so has the 2.1 mm frog
(1,181 regions, 123 tool changes, against 1,182 and 123 before). Error is
unchanged (3.2 mean level, 3.8 at 2.1 mm). Of earlier numbers, these
change: the tab's 13 layers on the 2.1 mm and level frogs, the 25 and 147
border columns raised beside it, and the 1,182 regions; the step case's
18 does not.

**A thin tab** is warned of when its wall beyond the hole, as wide as
asked and as tall as the tab with the base, is less across than the
default ring's, 1.6 x 1.6 mm = 2.56 mm²: the ring's least is the
project's one judgment of what holds a key ring, and a tab backed by the
piece is no weaker than a ring of the same section. A judgment, not a
measured strength. With the default 2 mm wall, tabs of 1.28 mm or more
pass: the 2.1 mm frog's 1.48 mm tab is not warned of, the level frog's
1.00 mm is: `Warning: The tab stands 1.00 mm with the base, as the border
beside it does: its 2.0 mm wall beyond the hole is 2.0 mm² across, less
than the 2.6 mm² of a ring 1.6 mm wide and tall. A least height for the
tab raises it`. On the app's default 1.0 mm base a level tab is 1.40 mm
and passes. The screen shows "1.00 mm tall: thin" under "Tab height"
(`out/app/cutout-tab-flat-thin.png`); raised with "at least" 1.6 mm the
note goes and the border ramps up to the tab
(`out/app/cutout-tab-flat-raised-3d.png`).

**Exports**, Snapmaker Orca `--info`, all manifold: `out/hang/frog-tab.3mf`
(2.1 mm) 100.0 x 49.2 x 3.08 mm, 6,840.2 mm³ in 214,116 facets;
`out/hang/level-tab.3mf` 100.0 x 49.2 x 1.00 mm, 3,346.7 mm³ in 157,644;
`out/hang/level-tab-least.3mf` 1.64 mm, 3,370.0 mm³ in 157,848.

**Unchanged** byte for byte against the tool at 1f73197: the six plans
without a hanging of the earlier entries.

## 2026-12-10: a first run with no library, and a starter set from the measurements

- **The starter set** is the eight filaments in `calibration.json`, each
  given the color of its measured thick sample and the TD its measured
  optics have by the estimate's own definition (ten times the thickness at
  which contrast over white and black falls to 0.2 in every channel).
  Worked out this way, against the user's library entries (which may come
  from a maker's list):

  | Filament | Starter color | Starter TD | Library color | Library TD |
  |---|---|---|---|---|
  | Panchroma Translucent Cyan | #3d84c0 | 19.4 | #08abfb | 5.3 |
  | Panchroma Translucent Yellow | #e3b644 | 52.1 | #f6ff4f | 9.2 |
  | PolyTerra Army Dark Green | #656b52 | 0.7 | #515234 | 1.8 |
  | PolyTerra Charcoal Black | #3f3f41 | 0.2 | #1c1c1c | 0.3 |
  | PolyTerra Cotton White | #eeebe4 | 7.1 | #e6dddb | 2.5 |
  | Polymaker Translucent Magenta | #a55672 | 15.7 | #d93b90 | 7.8 |
  | Panchroma Purple | #7864a4 | 1.0 | #6c47b2 | 0.1 |
  | Panchroma Orange | #f78636 | 10.4 | #f67405 | 3.3 |

  The translucent filaments' TDs come out two to six times their library
  TDs: by the measurements, the estimate's definition of TD does not sit
  on makers' scale. Planning uses the measured optics, so the plans do not
  change; a library or calibration that is there is never written over
  (tests in `photogen-io` and the app).
- **A first run on the desktop**, driven by the screenshot test
  `first_run` with a host that has no library, no HueForge and no
  calibration (the newcomer's library kept in `out/app/first-run/`):
  one click made the library and its calibration (0.06 s to write and read
  back); opening the frog, ranking sets (0.1 s), using the best and
  planning took 2.5 s of the screen's time, clicks not counted. The best
  set was Translucent Yellow, Army Dark Green, Charcoal Black and Cotton
  White (base), score 3.0; the plan: 180 x 120 mm, error 3.5 mean, 95%
  under 7.7, 20 tool changes. A prediction, not a print. Exported to a
  3MF. Pictures: `out/app/first-run-1-nothing.png` to
  `first-run-7-add-by-hand.png`.
- **Looking at them** as a newcomer showed three gaps, fixed: the note
  that the set is useful only to someone who has those filaments vanished
  once the library was made (now shown while the library is the starter
  set); the TDs of 52 and 19 went unexplained (the same note says they
  come from the measurements); and nothing said what to do once a plan
  was on screen (the prediction's caption now names Export 3MF…).
- **In a browser** (headless Chrome, a profile that had never opened the
  page, the page built from this tree): the first visit shows the same
  start, without the TD1S line (`out/web-shots/first-visit.png`). The
  starter button was not clicked there: storing the library and its
  calibration in the browser's storage is untried.

## 2026-12-10: the TD1S over Web Serial in the browser page

- **Built, not tried with the meter.** The page reads the TD1S through
  `navigator.serial` with the same line parsing as the desktop; the user
  chooses the port from the browser's list ("Choose the meter…", filtered
  to E4B2:0045).
- **Checked in headless Chrome** on a scratch page served from this
  machine (`out/web/serial-check.html`, not kept in the repository): the
  page is a secure context; `navigator.serial` is there with `getPorts`
  and `requestPort`; `requestPort` without a click is refused
  ("SecurityError: … Must be handling a user gesture to show a permission
  request"), which is why the page asks only from a button; `getPorts`
  gave no answer within 2 s. The page built from this tree starts as
  before (`out/web-shots/first-visit-2.png`).
- **Not checked:** choosing the port (a person must click in the browser's
  own list, which headless Chrome does not show), opening it, DTR and RTS,
  reading, and whether a click handled by egui on its next frame still
  counts as a user gesture. The meter is plugged into this machine on
  COM14.
- Tests: 321 pass, 11 ignored.

## 2026-12-11: the user's direction for the first run

On hearing that the starter set shows TDs worked out from its measurements
(Translucent Yellow 52.1 where the library has 9.2), the user proposed:
"maybe on first run, if there's no existing user config, we can show a
first-run wizard that prompts the user to import from HueForge or import
Polymaker's definitions, then mark relevant filaments as owned?"

## 2026-12-11: the image models in the browser page

Measured in headless Chrome on this desktop (Windows, 16 logical
processors), the page served from this machine; the frog (5221 x 3480),
with the model files given to the page from this machine's cache, so no
download from Hugging Face was made or timed. The table is from a scratch
page driving the model worker alone (`--disable-gpu`); the page's own
figures follow. Times in seconds; "read" is reading the model from bytes
already checked, "run" the model itself. The desktop column is from
`photogen depth` and `photogen object` run the same day.

| Step | Desktop (8 threads) | Browser, no SIMD | Browser, SIMD | Browser, SIMD and 16 threads |
|---|---|---|---|---|
| Click model read | 0.04 | 1.87 | 1.83 to 1.87 | 1.83 |
| Photo seen (encoder) | 0.73 | 8.1 to 8.4 | 2.4 to 2.9 | 0.72 to 0.92 |
| A click answered | 0.05 | 0.37 to 0.53 | 0.14 to 0.31 | 0.05 to 0.20 |
| A guess brought to the photo's size | 0.04 | 0.40 | 0.25 to 0.28 | 0.22 |
| Depth model read | 2.0 with its run | — | 3.3 to 3.4 | 3.0 |
| Depth map run | (above) | — | 5.7 to 6.7 | 1.3 to 1.4 |
| Subject model read | — | — | 10.7 to 13.3 | — |
| Subject model run | about 24 | — | fails after 18 to 20 | — |

- In the click rows the first click of a new number of clicks is the
  slower end (the decoder is prepared for it). Reading a file kept by the
  page and checking its SHA-256 adds 1.6 to 1.9 s for the depth model and
  about 0.6 s for the click model's two files.
- SIMD (`-C target-feature=+simd128`, tract's WebAssembly kernels) made
  the encoder three times as fast; it is what `just web-models` builds.
- **The subject model cannot run**: it panics asking for 822,083,584 bytes
  in one piece, on the frog and on a 600 x 400 picture alike, with
  Chrome's processes near 4 GB. A 32-bit WebAssembly program has 4 GB at
  most.
- Memory of the model worker's program (it never shrinks): 609 MB after
  the click model saw the frog, 682 MB after a guess was used, 957 MB with
  the depth model alone, 1118 MB with both. All of Chrome's processes
  together peaked at 1.06 GB (picking), 1.46 GB (depth), 1.73 GB (both)
  and 3.97 GB (the subject model, failing).
- Threads: built with nightly Rust 1.100 (`-Z build-std`, `+atomics,
  +bulk-memory`, the linker told to share and import memory and to export
  its thread-local symbols), `wasm-bindgen-rayon` 1.3 (MIT OR Apache-2.0)
  and served with `Cross-Origin-Opener-Policy: same-origin` and
  `Cross-Origin-Embedder-Policy: require-corp`; a pool of 16 threads.
  Its loader imports the program by a path that assumes a bundler, which
  had to be changed by hand. About an hour's work; not kept in the
  repository. Whether the page can still fetch from Hugging Face under
  these headers was not tried.
- Maps against the desktop's for the frog: the browser's depth map
  differs by at most one level of 65535, in 0.53% of pixels (mean 0.005
  levels); the mask picked at (0.594, 0.508) by one level of 255 in
  0.0005% of pixels, the same guess (2 of 4) chosen.
- In the page itself (software drawing, the first plan running in the
  planning worker beside the model worker): "Make" gave the depth map
  11.1 s after it was asked for, with the worker started and the file read
  and checked; picking saw the photo 6.0 s after the view opened, the first
  click's tint followed 0.36 s later, and "Use" took 0.30 s. With a build
  running on this machine the same steps took 19.5 s and 10.3 s. Plans
  from them match the command line's from the desktop's maps line for
  line: with texture, 180 x 120 x 2.20 mm, 3.6 mean, 95% under 8.2, 59
  tool changes; cut to the picked frog, a piece 123.2 x 58.0 mm, 3.3 and
  7.9 with 20 tool changes flat, and 3.5 and 8.7 with 60 textured.
- Storage: in this headless Chrome, Cache Storage could not be opened at
  all ("Unexpected internal error"), in the page or the worker, while the
  origin's private file system worked (quota 10.7 GB); the model files are
  kept there.
- Sizes, gzipped at level 9: the page's program 8.08 MB raw before this
  change and 8.13 MB after (2.81 and 2.83 MB gzipped), its script 89 KB
  (13 KB) with a 0.5 KB snippet added; the planning worker unchanged at
  0.9 MB (0.35 MB). The model worker, fetched only when a model is first
  asked for: 21.3 MB (3.85 MB gzipped), with 16 KB of script and a 10 KB
  loader. The page had grown from 7.6 MB since the last record through
  other work.
- Tests: 327 pass, 12 ignored.

## 2026-12-11: Polymaker's published list, and a set-up guide for the first run

- **Polymaker's list as shipped** (`crates/photogen-io/data/polymaker.json`),
  converted once from Polymaker's sheet `Hex and TD Info.xlsx` (read
  only) by a scratch script run with `uv`, kept out of the repository.
  The sheet: 1,467 rows, 169 blank, 1,298 with data under 114 product names as written.
  The rules, with what each kept and dropped:
  - Product names cleaned of stray characters (`Panchroma� PLA`,
    `PolyDryer� Box`, a non-breaking space in `Fiberon PET-CF17`).
  - Rows with no TD above zero dropped, since nothing plans without one:
    914 rows, in 93 product names (every PolyLite, PolyMax, PolySmooth,
    PolyFlex, PolyMide, Fiberon, ABS, ASA, PETG, PC and HT-PLA line, the
    dual and gradient Panchroma lines, bundles and dryers).
  - Rows giving two colors, or none, dropped: 3 (PolyLite Glow Green and
    Blue, PolyTerra Gradient Matte Summer).
  - One hex value with a stray character (`#�777E71`, Matte Muted Green)
    cleaned to its six digits.
  - Product names filed under the line sold now: PolyTerra PLA as
    Panchroma Matte PLA, PolyTerra PLA+ as Panchroma Satin PLA, PolyTerra
    PLA Marble as Panchroma Marble PLA, PolyLite PLA Starlight, Luminous
    and Galaxy as Panchroma's; the sheet gives them the same color names
    and, but for three, the same values. The mixed lists (Panchroma PLA
    under the regional SKUs, and refills) go by the color name's first
    word: Matte, Silk, Starlight, Marble, else Panchroma PLA.
  - A color listed more than once kept once: 381 rows became 193
    filaments, 121 of them listed more than once. Three disagreed, and the
    row under the line's own name was kept: Matte Pastel Ice (TD 1.8,
    against 0.1 under PolyTerra), Satin Blue (#0162a6 against #0064b9) and
    Satin Black (#302e30 against #030305).
  - Brand "Panchroma" and the sheet's color name ("Matte Charcoal Black");
    the CoPE colors named "CoPE …", since their plain names are Panchroma
    PLA's too, and the one production line's color "Production Matte
    White" under brand Polymaker. No two share a brand and name. Material
    PLA, or CoPE.
  Kept: 193 filaments in 16 product lines (Panchroma Matte 51, PLA 28,
  CoPE 27, Silk 24, Starlight 11, Satin 10, Celestial 7, Neon 6,
  Translucent, Metallic, Galaxy, Luminous and Marble 5 each, Glow 2, UV
  Shift 1, Matte PLA for Production 1).
- **The eight measured filaments** in the list: Panchroma Translucent
  Cyan, Translucent Yellow, Purple and Orange by the names
  `calibration.json` already gives them; PolyTerra Charcoal Black, Cotton
  White, Army Dark Green and Polymaker Translucent Magenta by names written
  into their calibration entries by hand (`also_named`: Panchroma Matte
  Charcoal Black, Matte Cotton White, Matte Army Dark Green, Panchroma
  Translucent Magenta). The user's HueForge library has the same colors and
  TDs as the list for Translucent Magenta, Purple and Orange, which
  supports the pairing; it was not checked against the spools. A test
  finds exactly these eight marked measured and no other, each with its
  own entry's optics, showing the maker's color and TD (Matte Charcoal
  Black #2f2e30, TD 0.1). Four of them plan with different stacks from the
  same four estimated from the maker's figures, and the same stacks once
  written and read back.
- **The set-up guide**, driven by the screenshot test `first_run` on a
  host with no library, no HueForge and no calibration (the newcomer's
  library under `out/app/first-run/`): it opened by itself; Polymaker's
  list came with nothing ticked; six were ticked (the four PolyTerra and
  Translucent measured ones and Translucent Yellow and Cyan); "Make my
  library" wrote 193 filaments, 6 owned, and the calibration beside them
  in 1.1 s. From there, the frog opened, sets ranked, the best used and
  planned in 3.7 s of the screen's time, clicks not counted: Translucent
  Yellow, Matte Army Dark Green, Matte Charcoal Black and Matte Cotton
  White (base), all measured; 180 x 120 mm, error 3.5 mean, 95% under
  7.7, 20 tool changes, as the measured start gave on 2026-12-10. A
  prediction, not a print. Pictures: `out/app/first-run-1-guide.png` to
  `first-run-10-add-by-hand.png`, and `first-run-hueforge-owned.png` (the
  second step on the user's HueForge library, read only: 22 filaments, all
  22 marked owned there, 8 marked measured).
- **Looking at them as a newcomer** showed three things, fixed: the
  window's buttons fell below its bottom (now sized to what it holds);
  the paragraph on the maker's figures was too long to read in passing
  (one sentence now, the numbers on hover); and the note above the
  filament list counted measured filaments among those planned from a
  maker's figures. The window takes a few frames to grow to a new step,
  its buttons missing meanwhile: seen in the harness only.
- **In a browser** (headless Chrome, a profile that had never opened the
  page, built from this tree): the guide opens by itself
  (`out/web-shots/first-visit-guide.png`). Nothing was clicked there.
- Tests: 324 pass, 12 ignored.

## 2026-12-11: the image models on threads in the browser page

Measured in headless Chrome on this desktop (AMD Ryzen 7 9800X3D, 8 cores,
16 logical processors; software drawing), the page built by `just web`
and served from this machine by `tools/serve.py` (with `_headers`, so
cross-origin isolated) or by Python's plain server (not isolated); the
frog, the four charted filaments, model files already kept by the page.
Times in seconds. Supersedes the threaded figures of the entry above,
which came from a hand-made build.

The real page, started by its address (`pick=0.594,0.508` or
`make=depth`, with `threads=N`), two runs of each; "from opening" counts
the worker's start, reading and checking the files and reading the model,
with the first plan running in the planning worker meanwhile:

| In the page | One thread (not isolated) | 2 | 4 | 8 (the rule here) | 16 |
|---|---|---|---|---|---|
| Opening "Pick…" to the photo seen | 4.32 to 4.55 | 3.51 to 3.53 | 2.89 to 3.10 | 2.71 to 3.01 | 2.77 to 2.78 |
| The first click to its tint | 0.25 to 0.27 | 0.21 | 0.18 to 0.20 | 0.17 to 0.20 | 0.18 to 0.20 |
| "Use" | 0.16 to 0.26 | 0.16 | 0.16 to 0.22 | 0.15 to 0.23 | 0.15 to 0.16 |
| "Make" to the depth map | 8.95 to 9.36 | 5.29 to 6.69 | 3.87 to 4.12 | 3.49 to 4.97 | 3.32 to 3.37 |

The model worker alone, in a scratch page under the same headers
(`bench.html`, not kept), the program's own steps:

| Worker alone | 1 | 2 | 4 | 6 | 8 | 12 | 16 |
|---|---|---|---|---|---|---|---|
| Click model read | 1.74 | 1.72 | 1.70 | 1.70 | 1.70 to 1.71 | 1.70 | 1.69 to 1.70 |
| Photo seen (encoder) | 2.27 to 2.41 | 1.54 to 1.55 | 0.91 to 0.93 | 0.77 | 0.86 to 0.99 | 0.77 | 0.69 to 0.79 |
| A later click | 0.12 to 0.13 | 0.07 to 0.08 | 0.05 | 0.04 | 0.04 to 0.05 | 0.04 | 0.04 |
| Depth model read | 2.92 | 1.71 | 1.69 | 1.69 | 1.68 to 1.69 | 1.68 | 1.66 to 1.68 |
| Depth map run | 5.31 to 5.48 | 3.39 | 1.81 to 1.84 | 1.43 | 1.56 to 1.89 | 1.45 to 1.47 | 1.09 to 1.30 |

- The rule: half the logical processors, at most 8 (8 here). Clicks gain
  nothing past 4 threads; the encoder and the depth model gain a little
  more up to 16 (0.1 to 0.2 s and 0.3 to 0.6 s against 8), in the page
  less still, as the planning worker and the drawing share the machine.
  One thread a core leaves the second of each for the rest of the
  machine, at that small cost.
- Maps: the depth map made on 8 threads differs from the desktop's
  exactly as the one-thread program's did (at most one level of 65535, in
  0.53% of pixels). The plans in the page match the command line's from
  the desktop's maps line for line on threads: with texture 3.6 mean, 95%
  under 8.2, 59 tool changes; cut to the picked frog, a piece 123.2 x
  58.0 mm, 3.3 and 7.9, 20 tool changes.
- Memory, with threads: the model worker's program held 603 to 632 MB
  after picking (2 to 16 threads; 599 MB on one) and 962 to 991 MB with
  the depth model (957 MB); all of Chrome's processes peaked at 2.69 to
  2.83 GB picking (2.67 to 2.71 on one) and 3.07 to 3.19 GB making depth
  (2.98 to 2.99), the page and its planning worker included.
- Sizes, gzipped at level 9: the threaded program 20.8 MB (3.81 MB) with
  20 KB of script (4.9 KB) and the 2.9 KB helper `wasm-bindgen-rayon`
  ships; the one-thread program 21.3 MB (3.85 MB); the loader 10.9 KB.
  A visitor downloads one of the two programs, the first time a model is
  asked for. Each of the pool's workers loads the same program from the
  browser's cache.
- Isolation and the rest of the page: under the headers the page is
  isolated (`crossOriginIsolated` true, `SharedArrayBuffer` present); the
  planning worker starts and plans; the browser's storage (local storage,
  where a library brought in by address was kept, and the private file
  system) works; Web Serial is present; a blob address, as downloads use,
  works; and the 3MF exported by address is the same file with and
  without the headers (3,470,609 bytes, FNV-1a 17a385fddcb97e38). Nothing
  had to change for them.
- **A real fetch from Hugging Face under isolation**: the loader, in a
  scratch page under the page's headers and a fresh profile, fetched
  MobileSAM's decoder (16.5 MB, the smallest file) from its pinned
  `huggingface.co/.../resolve/...` address in about 0.5 s, checked its
  SHA-256, kept it, and the photo was seen with it on 8 threads. The
  request is a CORS one, which Hugging Face answers, so `require-corp`
  needed no `credentialless`. The progress shown in the page's own window
  for such a fetch was not watched.
- Not isolated (Python's plain server): the page asked for one thread and
  the loader ran the one-thread program; both builds were exercised by the
  runs above. A browser that is isolated but cannot start the threaded
  program falls back the same way; that case was not produced.
- `wasm-bindgen-rayon`'s helper prints "using deprecated parameters for
  the initialization function" once per pool worker; it is harmless.
- Tests: 331 pass, 13 ignored.

## 2026-12-11: the browser page with threads, tried by the user; printers

- **The user's judgment.** They built and tried the browser page after the
  threaded models were merged: it "works well so far". The one limitation
  they noticed is that "Find" does not run there (the subject model, out
  of memory, as recorded on 2026-12-11). They did not say which of "Make",
  "Pick…" and the fetch from Hugging Face they used, so the tasks for
  those tried by hand stay open.
- **Where the repository is.** A remote on GitHub now exists and `master`
  in the main checkout holds everything up to the threaded models. The
  remote's `master` is at the merge of hanging a cutout, which is before
  the workflows were written, so neither workflow has run.
- **What the planner takes a printer to be** (read from the code, not a
  measurement): `Printer` holds a name, the number of filaments available
  without a manual swap, the bed and the nozzle, and the Snapmaker U1 is
  the only one. The number limits a set of filaments and the size
  suggestions search, the bed limits a print's size, and the nozzle is the
  pixel size and the line width the thin-width warnings use. Tool changes
  are counted as one per filament present in each color layer and are
  only reported. Nothing distinguishes a toolchanger from one nozzle fed
  by a filament changer.
- **The user's guess, untried:** these prints should be realistic on a
  Bambu X1C with an AMS, since about 100 changes "is not all that much,
  even without a true toolchanger". They have one and have not tried it.

## 2026-12-11: the dog cutout printed

- **The print.** One of the user's photos, a dog, cut out at 100 mm wide
  with 3 mm of texture, a following border and a tab, in Charcoal Black,
  Cotton White, Translucent Magenta and Translucent Yellow at 0.4 mm
  (100.0 x 157.6 x 4.04 mm, 172 tool changes, predicted 3.2 from the
  source). It is the first print of Translucent Magenta, of a photo with
  fur, and of tall texture on a subject other than the frog. Its tab was
  laid out before the tab's top was made plain, so its top may vary.
- **The user's judgment:** it "came out very well"; they are "very happy
  with the result". It was not photographed for `compare`, which cannot
  read a cutout. They said nothing of the border catching or of the tab's
  strength, so those two questions stay open.
- **Their plan for it:** a good candidate to print again with 0.2 mm
  nozzles once all four are swapped over.

## 2026-12-11: the dog cutout's border and tab, judged

- **Border.** The user, with the printed dog cutout in hand (a following
  border, ramped gently where the subject steps): "border smoothing
  worked well".
- **Tab.** "Robust enough as is", at the defaults (2 mm wall, 2.5 mm
  fillets) on a 4 mm piece; they note the controls to strengthen it are
  at hand in the screen. This tab was laid out before its top was made
  plain, and it stands on a tall piece, so a tab on a thin level piece is
  still unprinted.

## 2026-12-11: printers the user can choose, and their templates

- **Templates, each from its maker's own published specification**, read
  on 2026-12-11 (library values, not measurements):

  | Template | Filaments | Bed (mm) | Nozzle | Source |
  |---|---|---|---|---|
  | Snapmaker U1 | 4 toolheads ("Toolheads Included: 4") | 270 x 270 ("270mm × 270mm × 270mm") | 0.4 mm | <https://www.snapmaker.com/snapmaker-u1/specs>, read directly |
  | Bambu Lab X1C with one AMS | 4, one nozzle (an AMS has 4 slots; the X1 takes up to 4 AMS, 16 colors) | 256 x 256 ("256 x 256 x 256 mm³") | 0.4 mm included; 0.2, 0.6, 0.8 optional | <https://public-cdn.bambulab.com/store/bambulab-X1-carbon-tech-specs.pdf>, <https://us.store.bambulab.com/products/ams-multicolor-printing> |
  | Bambu Lab P1S with one AMS | 4, one nozzle (as the X1C) | 256 x 256 | 0.4 mm included; 0.2, 0.6, 0.8 optional | <https://us.store.bambulab.com/products/p1s>, the AMS page above |
  | Bambu Lab A1 with AMS lite | 4, one nozzle (one AMS lite, at most 4 colors) | 256 x 256 | 0.4 mm; 0.2, 0.6, 0.8 optional | <https://bambulab.com/en/a1/tech-specs>, <https://us.store.bambulab.com/products/ams-lite> |
  | Prusa XL with five toolheads | 5 toolheads ("Up to 5 independent toolheads") | 360 x 360 ("360 × 360 × 360 mm") | 0.4 mm ("Installed nozzle diameter: 0.4 mm") | <https://www.prusa3d.com/product/original-prusa-xl-semi-assembled-5-toolhead-3d-printer/>, read directly; the handbook <https://www.prusa3d.com/downloads/manual/prusa3d_manual_xl_1_06_en.pdf> (v1.06, 22 January 2026), page 9 |

  bambulab.com, its store, wiki and CDN all refused automated reading
  (403 or 402), so the four Bambu rows are the excerpts a web search
  returned from those pages, quoted as Bambu's, not pages read whole.
  Bambu's wiki also says the P1 series' full volume is reachable only
  without the AMS; the templates take the whole bed. Left out: the Bambu
  Lab H2D (two nozzles with an AMS), the A1 mini and the two-toolhead XL.
- **Byte-identical with the default printer.** The frog, `simulate
  --filaments "charcoal black,cotton white,translucent yellow,translucent
  cyan" --calibration calibration.json --export`, before the change and
  after it: every file written (the 3MF, its description and preview, and
  the ten pictures) is the same byte for byte; the 3MF's SHA-256 is
  a18e51b4…7414 both times, the description's 1e2b0ac5…0a06. With
  `--printer u1` named, and with `--printer x1c`, the 3MF is the same
  again: the kind changes only what is said, and the X1C's numbers that
  matter to this plan (0.4 mm nozzle, a bed over 180 x 120 mm) are the
  U1's. With the X1C the CLI adds after "Total: 3127 regions, 57 small; 20
  tool changes": "The Bambu Lab X1C with one AMS feeds one nozzle, so each
  change of filament also purges filament and takes time, more than a
  toolchanger's; nothing has been printed on such a printer yet".
- **What visibly changes at 0.2 mm** (`--nozzle 0.2 --frame`, the same
  frog, the model's prediction only, nothing printed): 900 x 600 px; error
  3.9 mean from the source, 95% under 9.3 (3.5 and 7.9 at 0.4); 4679
  regions, 1168 of them under 1 mm² (3127 and 57 at 0.4); the same 20
  tool changes; a 10.0 MB 3MF (3.5 MB). The frame, sized in pixels, comes
  out 184 x 129 mm against 188 x 138 at 0.4. The run took 3.9 s.
- **Old files.** A settings file or remembered state without a printer
  opens as the U1 (tests `settings_carry_their_printer_and_older_ones_mean_the_u1`,
  `the_printer_chosen_is_planned_for_remembered_and_kept_by_defaults`,
  `a_settings_file_brings_its_printer_and_says_so`); an older remembered
  layout keeps its column width and starts the panels' heights afresh
  (`the_statistics_start_closed_and_the_layout_is_remembered`).

## 2026-12-11: objects on levels made in the screen

Built: the screen makes levels by clicking objects, names them, sets their
heights, lays them in order and keeps them in a levels file; the command
line reads the same file (`simulate --levels`). Measured on this desktop
with the screenshot test `levels`, driving the screen through its own
calls (no mouse), on the whole frog at 180 mm with Charcoal Black, Cotton
White, Translucent Yellow and Translucent Cyan and `calibration.json`;
all numbers are predictions from the model; nothing was printed.

- **Picking.** "Leaf": a click at 0.105, 0.60 (the model's choice, 24.4%
  of the photo), then "Add a part…" with a click at 0.5, 0.92 (19.2%);
  "frog": a click at 0.594, 0.508 (21.7%). From opening the view to the
  click answered: 1.1 to 2.5 s on a new photo over three runs (the model
  read first), 0.25 to 0.26 s and
  0.10 to 0.11 s for the two later pickings, the photo already seen.
- **The plan**, leaf at 1 mm (13 layers, 1.04 mm) and frog at 2 mm (25):
  the ground 33.5%, leaf 44.5%, frog 22.0% of the picture; 180 x 120 x
  3.40 mm; mean error 3.5, 95% under 8.0 (without levels 3.5 and 7.9);
  3,346 regions (57 small) against 3,127 (57); 75 tool changes against
  20. The sentence beside the heights said "Colors lie in 15 printed
  layers instead of 5, so expect about 3.0 times the tool changes"; the
  statistics count 15 more, one in each layer between the bands that
  holds the base alone. With 1 mm of texture over each level: 4.44 mm,
  mean 3.6, 3,993 regions, 167 tool changes. Cut out with the mask of
  frog and leaf (`frog-object-both.png`), 1.5 mm border, textured: a
  piece 180.0 x 71.6 x 4.44 mm, leaf 53.8% and frog 46.2% of the subject,
  mean 2.9, 146 tool changes.
- **Against the command line.** The masks saved from the screen
  (`leaf.png` 0.7 MB, `frog.png` 0.3 MB) given to `simulate --level
  leaf.png:1 --level frog.png:2`, and the levels file saved from the
  screen (1.3 MB) given to `simulate --levels`: every line of the screen's
  statistics is in the command line's output, in order, flat (45 lines),
  textured (58) and cut out (59), once the command line's column padding
  of the filament lines is set aside (it pads, the screen does not, as
  before levels); the command line also prints the steps-against-edges
  line, which the screen does not. The 3MFs are the same byte for byte:
  the screen's and the command line's flat and cut out, and `--level`'s
  and `--levels`'s. The levels file opened again in the screen plans the
  same statistics line for line.
- **Without levels nothing changed**: the flat frog and the frog cut out
  with 1.5 mm border, a tab and texture export byte for byte as the build
  before this work (e8fd654) exported them, with the same output.
- `--level` now names a level after its mask's file without the
  extension ("leaf", not "leaf.png").
- Tests: 342 pass, 14 ignored.

## 2026-12-11: levels and the printer together in the screen

- Merged, the two pieces of work disagreed in one place: the Image panel
  started at 17% of the column (161 points at 1600 x 1000), which showed
  the "Levels:" row and the first line of the first level and hid the
  rest of the list and the sentence on its cost. The Image panel now
  takes the height of what it holds when that changes (see
  [UI](features/ui.md)).
- Checked with the `levels` screenshot test on the frog (two levels,
  leaf and frog): both levels, their second lines and the cost sentence
  are in view at 1600 x 1000, with ten filaments showing below; with no
  levels at 1024 x 700 the Image panel ends under its "Levels:" row and
  the Filaments panel shows three filaments before it scrolls.
- In the screen's own test, two levels made the panel 145 points taller
  (141 to 286) and the Filaments panel gave exactly that; removing them
  gave it back but for the one line saying a level was removed.
- Tests: 354 pass, 15 ignored.

## 2026-12-11: the first publish to Cloudflare Pages, and its environments

- The user ran the publishing workflow: it built the page on Linux and
  uploaded it, and the upload landed in the project's preview environment,
  at an address made from the upload's id, not at the configured domain.
  They found no way to promote it. (Their report; the run's log was not
  read here.)
- Why, from Cloudflare's documentation read that day. A project has a
  production and a preview environment. An upload by `wrangler pages
  deploy` carries a branch name, taken from the checkout when `--branch`
  is not given; "To deploy assets to a preview environment, run: `npx
  wrangler pages deploy <OUTPUT_DIRECTORY> --branch=<BRANCH_NAME>`", and a
  production one is made with `--branch <PRODUCTION BRANCH>`. The upload
  was labelled `master`, so the project's production branch is some other
  name. Which name was not looked up; `main` is a guess.
- A project made by direct upload has no setting for its production branch
  in the dashboard; it is changed with a PATCH of `production_branch` to
  `/accounts/{account_id}/pages/projects/{project_name}`, and read with a
  GET of the same address (`result.production_branch`, by that page's
  example).
- A custom domain can show a preview branch: add it to the project, then
  point its CNAME at `<branch>.<project>.pages.dev`. "This setup is only
  supported when using a proxied Cloudflare DNS record"; with another DNS
  provider or an unproxied record the domain "will be sent to the
  production branch". Nothing was found that puts each upload's own
  address under a custom domain.
- The workflow now labels a master push `preview` and a `v*` tag with the
  production branch it reads from Cloudflare. Not run on GitHub. Its
  name-choosing step was run here against made-up answers, with stand-ins
  for `curl` and `jq` (this machine has no `jq`, so the filter itself was
  not run): preview and production each chose the right name for a
  production branch of `main` and of `master`, and the step stopped for a
  production branch called `preview`, for an answer with no project, and
  for a failed request.
- Sources: developers.cloudflare.com/pages/get-started/direct-upload,
  /pages/configuration/branch-build-controls,
  /pages/how-to/custom-branch-aliases,
  /pages/functions/wrangler-configuration, and the API's "get project".

## 2026-12-11: the published page tried, and the checks workflow's first run

The user's report, after the workflow was changed to two environments:

- **Publishing worked**: a push to master landed in the preview
  environment, and with DNS set up a domain of their own shows it. A tag
  to production was not mentioned.
- **Threads work as served by Cloudflare Pages**: the hover named 8
  threads, and a depth map was made about as fast as in the desktop app
  (their judgment, not timed).
- **A phone**: Safari on a phone ran the models on 2 threads. The screen
  is "not really usable" at that size.
- **The checks workflow failed** in clippy, on `needless_range_loop` in a
  test in `frame.rs`, reported by Rust 1.100. This machine was on 1.98,
  whose clippy does not report it there, so `just check` had passed here.
- Run here on 1.100.1, clippy reported that one place and no other. With
  it fixed and the release pinned in `rust-toolchain.toml`, `just check`
  passes on 1.100.1: 354 tests pass, 15 ignored. The workflows now install the pinned release
  with `rustup toolchain install`, which was tried here (rustup 1.29.3) in
  an empty folder holding only the file; it has not run on GitHub.
- Cargo 1.100 also warns, without failing anything, of a dependency unused
  in one build: `photogen-io` in the model worker's test build and
  `anyhow` in `photogen-models` built for the browser without its default
  features. Each is used in the crate's other builds; left as they are.

## 2026-12-17: reducing shadows before planning, tried three ways

A trial with throwaway scripts, on two of the user's photos with hard
shadows on faces (a selfie under overhead sun with a cap's brim, "pumpkin";
a baby held up under a tree's dappled shade, "toss") and the frog, each at
1536 pixels. Plans: `simulate` defaults at 0.4 mm with Charcoal Black,
Cotton White, Translucent Magenta and Translucent Yellow, all measured.
Looks are the agent's reading of the pictures, not yet the user's.

- **A lift with no model** (log luminance smoothed by a guided filter,
  what lies below its 60th percentile raised by a strength of 0.5 or 0.8):
  lightens the faces' shadows somewhat, but cannot tell a dark thing from
  a shaded one, so a black shirt and a dark hoodie turn gray, the picture
  takes a hazy look at 0.8, and dark JPEG areas show color fringes.
- **Marigold's intrinsic model** (`prs-eth/marigold-iid-lighting-v1-1`
  through diffusers, about 0.4 s a photo on an RTX 5080 once loaded, a
  Stable Diffusion 2 sized model): its **albedo is not usable as a
  picture** (flat as a cartoon, a baby's face left without features, and
  outdoors the sky and distant trees turn dark brown). Its **shading layer
  is good**: it shows the brim's shadow, the dappled shade and the form of
  the frog, while the black shirt stays lit. Its residual holds 12% to 36%
  of the light outdoors, the sky among it, so it is not only glare.
- **The photo multiplied by a gain from that shading** (shading relative
  to its 75th percentile, raised to the power of strength − 1 where below
  it, per channel): the photo keeps its own detail and only its light
  changes. At 50% the selfie's faces are evened and the shirt stays black;
  the dappled shade on the baby's face is weaker but its edge still shows,
  less so at 25%. At 0% faces go flat with marks along the jaw. Faults:
  sunglass lenses are lightened as if shaded, lifted skin is a little
  redder, and **the sky of the "toss" photo is bleached**, since the model
  calls the sky dark. The gain needs keeping to the subject, or off the
  sky.
- **In the predicted print the gain shows most**: planned from the source,
  the shaded half of a face and the baby's whole face go to near-black
  stacks; from the 50% picture both read as faces.
- **The numbers barely move** (model predictions, each against its own
  picture's fitted target): pumpkin 7.1 from the source, 7.0 lifted at
  0.5, 6.9 and 6.8 with Marigold's shading at 50% and 25%; toss 4.9, 4.3
  and 4.4. The selfie's error is mostly its blue sky, which this set
  cannot print. Shadow reduction is for how the print reads, not for
  color error.
- **Glare on the frog**: taking Marigold's residual from the photo dulls
  the sheen on its back, and also leaves dark specks on the leg and a
  blue-black patch in the blurred background. Not usable as it stands.
- **Not tried**: ShadowRefiner (MIT code, weights on Google Drive), whose
  run this session's permission check refused.
- Marigold's weights are under CreativeML Open RAIL++-M (read from the
  appearance model's card; the lighting model's card not read directly),
  its code Apache-2.0. Careaga and Aksoy's decomposition is academic use
  only by its README.
- Pictures: `out/deshadow/sheets/`; plans: `out/deshadow/<photo>-<variant>/`.

## 2026-12-17: shadow reduction judged, finer strengths, and ShadowRefiner

Following the trial above, same photos, filaments and settings.

- **The user's judgment** of the first pictures: keeping 50% of the
  shading "definitely reduces shadowing without eliminating it" and does
  not degrade the picture much; 0% mostly removes it but looks sharpened,
  a downgrade as a picture, which the predicted print largely hides. The
  faces in the predicted prints are "much more clear" than from the
  source. They call it a viable path for this use.
- **The sharpened look comes from the gain's own fine detail.** Smoothing
  the log gain along the photo's edges (a guided filter on log luminance,
  radius 12 pixels of 1536, eps 0.05) takes most of the gritty skin away
  at 0% to 20%; a little more of the shadow's edge on the baby's forehead
  is left (the agent's reading).
- **Strengths from 70% to 10%, with the smoothed gain** (model
  predictions against each picture's own fitted target; regions in all
  five layers):

  | Shading kept | Pumpkin error | Regions | Toss error | Regions |
  |---|---|---|---|---|
  | source | 7.1 | 2882 | 4.9 | 7046 |
  | 70% | 6.9 | 2958 | 4.6 | 7056 |
  | 50% | 6.8 | 3090 | 4.4 | 6996 |
  | 30% | 6.8 | 3198 | 4.2 | 6572 |
  | 10% | 6.7 | 3307 | 4.1 | 6054 |

  In the predicted prints 30% to 50% reads best to the agent: at 70% the
  brim's shadow is still a dark band across the face, at 10% faces are
  pale and lose their form. The user has not judged these.
- **ShadowRefiner** (the NTIRE 2024 release, 407 million parameters,
  1.6 GB of weights, run whole at 1536 pixels by a subagent): **worse
  than the gain from Marigold's shading on all three photos.** It
  recolors more than it removes shadows: the selfie's sky turns deeper
  blue with a dark halo round the heads and the brim's shadow stays; the
  baby's face under the tree is bleached in patches with the shadow's
  edge still there, and the leaves turn orange; the frog is barely
  changed, its glare kept. It took 210 to 281 s a photo, needing 24 to
  27 GB where the card has 16. Dropped.
- Marigold's lighting model's card names its license `openrail++`, read
  directly this time.
- Pictures: `out/deshadow/sheets/*-strengths.jpg`, `*-faces-raw*.jpg`
  against `*-faces-s12*.jpg`, and `out/deshadow/shadowrefiner/`.

## 2026-12-17: shadow reduction in the tool

The user chose Marigold for the shading map, from a separate helper, after
ShadowRefiner did no better on either photo. Built: `shade::reduce` in the
core, `simulate --shading` and `tools/shading_map.py`. Run on the two
original photos (1600 x 1200 and 5712 x 4284), `simulate` defaults at
0.4 mm, Charcoal Black, Cotton White, Translucent Magenta and Translucent
Yellow, masks from `photogen mask`. Errors are model predictions against
each run's own fitted target; the looks are the agent's reading.

| Run | Pumpkin error | Regions | Toss error | Regions |
|---|---|---|---|---|
| as it is | 7.2 | 2806 | 4.9 | 7248 |
| 40% of the shading kept, on the subject | 6.9 | 2980 | 4.8 | 7235 |
| 25% kept, on the subject | | | 4.8 | 7253 |
| 40% kept, over the whole picture | 6.8 | 3106 | 4.4 | 6611 |

- Kept to the subject, the faces read in the predicted print as they did
  in the trial and the sky keeps its blue; over the whole picture the
  "toss" sky is bleached, as in the trial.
- The gain is made at the print's size (450 pixels here), where the trial
  made it at 1536 and then shrank the picture; the faces look alike.
- The helper took 9 to 18 s a photo on the RTX 5080 with the model already
  fetched, nearly all of it starting up; a mask took 22 s.
- A print cropped to a part wholly in shade was first left unlifted, since
  shade was measured against the crop's own light; it is now measured
  against the whole photo's (a test holds it).
- `just check`'s commands pass: 364 tests, 15 ignored; clippy clean; the
  four browser-target checks build.
- Pictures: `out/deshadow/sheets/tool-pumpkin.jpg`, `tool-toss.jpg`.

## 2026-12-17: shadow reduction in the planning screen

- The screen's Image panel has "Shading map" rows between the depth map
  and the subject mask: Open…, Clear, and with a map open a slider for
  the share of the shading kept (5% steps, starting at 40%) and "Lift
  shade on the subject only", which needs a subject mask.
- Seen in a picture the test harness takes of the real screen
  (`out/app/shading-lifted.png`, the pumpkin photo, its shading map and
  mask, the cutout unticked): the rows fit the panel, "Source" shows the
  faces lifted and the plan follows. The rows were first put under the
  cutout's controls, which pushed them out of the panel; they stand above
  the subject mask now. Nobody has used them by hand, and nothing was run
  in a browser beyond the build check.
- The screen keeps a shading map at no more than 768 pixels on its longer
  side, since the maps cross to the browser's worker whole: 5 MB instead
  of 21 MB for a 1536 pixel map.
- `just check`'s commands pass: 366 tests, 16 ignored; clippy clean; the
  four browser-target checks build.

## 2026-12-17: pauses for filament changes, in a 3MF and in sliced G-code

What a file not written by the slicer can do to make a print pause at a
layer, found by slicing test files from the command line (Snapmaker Orca
2.4.2, Bambu Studio 1.9.5.51, OrcaSlicer 2.4.0-alpha, each with a data
folder of its own and presets flattened from the installed profiles) and
reading the G-code. Statements about the slicers' windows are read from
the source of a fork based on Snapmaker Orca 2.3.6, for facts only, and
were not tried.

- **The file.** `Metadata/custom_gcode_per_layer.xml`, root
  `custom_gcodes_per_layer`, one `<layer top_z=".." type="1" extruder="1"
  color="" extra=".."/>` for each pause (`type` 1 is a pause; `top_z`,
  `type`, `extruder`, `color` and `extra` must all be there, or the whole
  file fails to load). A `<plate>` around them is optional.
- **Which layer.** The pause comes at the start of the layer whose top is
  `top_z`, after the layer-change G-code and before any move of that
  layer: before that layer is printed. For filaments to change above a
  height, `top_z` is that height plus one layer. The value snaps to the
  nearest layer top (at 0.08 mm layers 1.441 to 1.52 all pause before the
  layer topped at 1.48; 1.44 goes to 1.40).
- **Snapmaker Orca honours it from a file that claims nothing**: with no
  `Application` metadata, with another tool's name, and with no project
  settings. Its log says "found 3mf from other vendor" and the pause is in
  the G-code (`;PAUSE_PRINT`, `M600`), with the per-part extruders kept.
  A file that claims to be the slicer's without full project settings
  crashed the command line. In the window, by the source, the pause is
  read when the file is opened as a project (File > Open Project, or
  dropped on an empty plate) and dropped when it is imported as geometry;
  with no project settings in the file the user's printer, process and
  filament presets are left alone.
- **Bambu Studio ignores it** in a file it did not write ("skipped" in its
  log), and takes it only from a file that names Bambu Studio as its
  writer and carries project settings, which would replace the user's
  presets. OrcaSlicer took the pause from a file that claims nothing.
- **Two parts on one extruder** slice as one tool: the slicer does not
  know the filament changed, so the changed tool gets the same prime as
  any other change of tool (18 mm³ on the tower with the U1's profile).
- **At the U1**, by its firmware's published configuration (u1-klipper):
  `M600` is its pause; every nozzle is set to 40 °C, the bed stays hot,
  the head parks, and the pause does not time out; resuming heats the
  nozzles again and purges only the tool last used. A user reports
  unloading and loading tools from the screen while paused, and another
  that "Auto Mapping Filament" can remap tools after a spool is changed.
  Nothing was tried at a printer.
- **At a Bambu printer**, by users' reports, loading and unloading are not
  offered while paused, and the purge into a slot is worked out for the
  filament the project gave it. Nothing was tried.
- Five of the slicer runs made while finding this crashed (files that
  claimed to be the slicer's, and one export), and Snapmaker Orca ships a
  crash reporter: whether it sent reports, which could hold this
  machine's paths, is not known.

## 2026-12-17: levels with filaments of their own, and one pause

Built: a level (`Level::filaments`) planned with its own filament set on
a slab of its own base, the print's set over the rest; a schedule of
what each tool holds from which layer, read from the finished print
(`swaps::Schedule`); the 3MF with a part for each stretch a filament is in
one tool, and the pauses; a sheet saying what to load and change
(`swaps::Sheet`, `NAME.swaps.txt`). From the command line
(`simulate --level-filaments`) and levels files.

All numbers are the model's predictions; nothing is printed. `simulate`
defaults at 0.4 mm on the U1, the subject's mask from `photogen mask`,
the subject on a level 0.8 mm up, mean color error against the source.

- **The amaryllis** (80 x 130 mm; the print's set Translucent Cyan as
  base, Translucent Yellow, Charcoal Black, Cotton White, the best for the
  whole picture by `suggest`):

  | The flower's filaments | Ground | Flower | Whole | Pause |
  |---|---|---|---|---|
  | the print's own | 4.1 | 8.4 | 5.2 | none |
  | Panchroma Yellow (slab), Red, Orange, Charcoal Black | 4.2 | 3.3 | 4.0 | at 1.40 mm, 3 tools |
  | Panchroma Orange (slab), Translucent Magenta, Translucent Yellow, Cotton White | 4.2 | 6.1 | 4.7 | at 1.40 mm, 2 tools |
  | Cotton White (slab), Translucent Magenta, Panchroma Orange, Charcoal Black | 4.2 | 8.5 | 5.2 | at 1.80 mm, 2 tools |

  The second row's Yellow and Red are library values, not measured
  optics; the third and fourth rows' filaments are all measured. Where
  the slab's filament is one the print has too, the slab starts at the
  base and the pause comes just under the flower's colors.
- **The frog** is no case for it: `suggest` on the frog's own mask puts
  the print's four first (2.2), and with Army Dark Green in place of cyan
  on the frog (100 mm wide, the frog 0.96 mm up) the frog goes from 3.1 to
  3.6 and the whole print from 3.5 to 3.6.
- **A level too low is refused with the height that works**: 0.24 mm up,
  "The layer 1.24 mm up needs 7 filaments at once ... amaryllis-mask would
  stand clear at 0.40 mm" (five color layers).
- **Sliced**: `out/swaps/amaryllis-own.3mf` (second row) through Snapmaker
  Orca 2.4.2's command line with the U1's 0.4 mm profile: `;PAUSE_PRINT`
  and `M600` at the start of the layer topped at 1.48 mm, before any of
  its moves, as the sheet says ("before layer 17 (the layer whose top is
  at 1.48 mm)"); the layers above change among T0 to T3 only.
- **One black for all the sets, and whose.** The planner takes out of
  every color the least that any stack reflects in any one channel. A
  saturated filament is darker than black in one channel: the red set
  alone on the amaryllis gives 1.0% where the print's own gives 4.7%, its
  black then reads as lightness 34 of 100, and the whole picture planned
  with it comes out at 14.3. Taking the least over both sets did the same
  to the ground here (4.1 to 16.6 with the red set, and to 6.8 with
  measured filaments, whose least is 3.8%). The sets now share the black
  of whichever prints the darkest plain tone, the print's own unless a
  level's is clearly darker, which leaves the ground as it is planned
  alone. For one set this is as it was: a single set holding a saturated
  filament still loses its blacks this way, which is a question for the
  optical model.

## 2026-12-17: a level's own filaments in the planning screen

- The levels list gives each level a "Filaments:" line and a window to
  choose filaments of its own, with "Suggest…" judging the level's own
  part of the picture; "Subject as a level" adds the subject mask as a
  level; a level too low gets "Raise to <height> mm"; the statistics
  carry the set, the error by level and each pause; the export window
  shows the sheet with "Copy", and the browser page downloads it as a
  second file. Seen in pictures the test harness takes of the real
  screen (`out/app/own-too-low.png`, `own-levels.png`, `own-export.png`);
  nobody has used it by hand, and nothing was run in a browser beyond
  the build check.
- From the frog's subject mask as a level with Cotton White (slab),
  Translucent Yellow and Army Dark Green, the screen's 3MF and sheet are
  the same, byte for byte, as `simulate --levels` writes from the levels
  file the screen saved (3,347,320 bytes). At 0.24 mm the level is
  refused and 0.40 mm offered; there the plan pauses once, at 1.40 mm,
  tool 1 from Charcoal Black to Army Dark Green, with 35 tool changes in
  color layers against 20 without the level, and the subject at 5.9
  against the ground's 3.5: this set does not suit the frog, as above.
- The planning worker's messages are read by position, and settings
  fields left out when empty (a level's name was one already) broke
  them; settings now cross to the worker as a settings file's text.
- `just check`'s commands pass: 384 tests, 17 ignored; clippy clean; the
  browser-target checks build.

## 2026-12-17: the first print with a pause is sent, and numbers are the slicer's

- The user's report: `out/swaps/amaryllis-own.3mf` opened in the slicer,
  its objects and their names agreeing with the written sheet for after
  the change; the print queued on the U1 with the slicer's filaments
  matched to other toolheads than those of their numbers, set when
  queuing. Whether the pause showed in the slicer's preview was not
  said, and the print's result is awaited.
- Their point, and the agent's reasoning, untested until that print is
  back: the slicer's extruder number is a slot, and both parts on one
  number print from whichever toolhead it was matched to, so the plan
  holds for any match as long as the printer keeps it through the pause.
- The sheet, the part names ("Panchroma Red (filament 2, from the pause
  at 1.40 mm)"), the pause's message and the plan's pause lines now say
  "filament N", the slicer's number, where they said "tool N", and the
  sheet says that any toolhead will do for any number, to note the match
  and to make each change at the toolhead its number was given. The file
  the user sent was written before this and says "tool N" for the same
  numbers.

## 2026-12-17: a 0.2 mm nozzle plans a print of the same size, and what could be bought

All numbers are the model's predictions; nothing here was printed.

**The user's judgments and facts.** A finer nozzle should add detail to a
print of about the same size. Their slicer's first layer for a 0.2 mm
nozzle is 0.1 mm, with 0.08 mm layers after. On buying advice: "nothing
helps much" is as valuable an answer as any, and a broad suggestion ("a
high-TD red", "medium-TD brown") would let them search other brands.

**The frog at 0.2 mm** (`simulate --nozzle 0.2 --frame --export`, Charcoal
Black, Cotton White, Translucent Yellow, Translucent Cyan, `calibration.json`,
180 mm wide):

| | 0.4 mm | 0.2 mm before | 0.2 mm now |
|---|---|---|---|
| Regions (under 1 mm²) | 3116 (0); 3127 (57) before | 4679 (1168) | 3711 (0) |
| Mean error, 95% under | 3.5, 7.9 | 3.9, 9.3 | 3.9, 9.2 |
| Framed print | 188 x 138 x 1.40 mm | 184 x 129 mm | 188 x 138 x 1.38 mm |
| First layer, base | 0.2, 1.0 mm | 0.2, 1.0 mm | 0.1, 0.98 mm |
| 3MF | 3.5 MB | 10.0 MB | 9.2 MB |

- **The print was never smaller; its frame was.** The frame was sized in
  pixels (5, 5 and 20), so at 0.2 mm its outline and band were 1 mm each
  and its swatches 4 mm. It is now sized in millimetres.
- **The first layer and base follow the nozzle**: half the nozzle, and
  the base nearest 1 mm that ends on a layer. A 1 mm base over a 0.1 mm
  first layer is 11.25 layers of 0.08 mm, which the export refuses. With
  `--first-layer 0.2` at 0.2 mm `simulate` warns: "The first layer (0.2
  mm) is taller than a 0.2 mm nozzle lays well (about 0.16 mm at most)".
  The 0.8 share is the agent's reading of slicer profiles from memory,
  not checked in the U1's profile.
- **Small regions survived the clean-up because neighbours traded
  places.** Two small regions side by side each took the other's filament
  in the same pass and both stayed small, pass after pass; raising the
  pass limit from 12 to 200 changed nothing. A region beside one absorbed
  in the same pass now waits for the next. With that alone the frog has
  0 regions under 1 mm² at both nozzles (3116 at 0.4 mm, 3793 at 0.2 mm),
  at the same mean error. The default plan's file is therefore no longer
  byte for byte the one of 2026-12-11.
- **Smoothing is stated for 0.4 mm pixels** and scaled by pixel size, so
  at 0.2 mm each border pixel costs twice as much: 3711 regions against
  3793 without the scaling.
- **The detailed setting for the trial**, the same pixel counts as 0.4 mm
  (`--smoothness 0.5 --min-region 0.25`): 10932 regions, 6990 of them
  under 1 mm², mean error 3.6, 95% under 8.4.
- Both runs took 2 to 4 s.

**What could be bought** (`suggest --buy`, the user's library of 23 owned
filaments with `calibration.json`, sets of four, flat, five layers; scores
are mean error on the 32-pixel sample). Polymaker's list offers 72 plain
PLA colors the library does not have.

| Photo | Best owned set | Best of Polymaker's (gain) | Best kinds from any maker (gain) |
|---|---|---|---|
| Frog | 2.4 | Dark Olive Drab (0.0) | medium-TD black, #161616 at TD 4 (0.6); medium-TD dark green, #4f5d14 at TD 4 (0.6); medium-TD grey (0.5) |
| Pumpkin patch | 4.6 | Matte Sky Blue (0.4), Aqua Blue (0.3) | medium-TD black (0.5); low-TD light teal, #56e3fa (0.4) |
| Tree shadows | 3.0 | Production Matte White (0.2) | medium-TD black (0.8); low-TD dark teal, #3e5b60 (0.5); medium-TD dark purple, #6b1eb8 (0.5) |

- **No Polymaker filament gains 0.5 on any of the three**, as on
  2026-12-09.
- **A black of middling TD leads on all three.** Polymaker lists no dark
  filament over TD 0.4: its nearest are Satin Black (TD 0.1) and Matte
  Army Purple (0.2). Whether such a filament is sold by anyone was not
  looked up.
- **Before kinds the user has were left out, "a low-TD black" led** (gains
  of 1.6 and 1.2 on the two family photos) although the user has two. The
  imagined black is judged from its hex and TD and theirs from measured
  optics, so that gap is the model's two ways of knowing a filament, not
  a filament to buy. The same doubt hangs over every gain here.
- **Nearest filaments by color first.** Weighing a doubled TD like a
  clearly different shade named Matte Electric Magenta (TD 2.5) as the
  nearest to a dark green of TD 4, because Polymaker's greens are at TD
  0.1 to 0.6; a tenfold TD now counts as much as a clearly different
  shade.
- **Time.** 3 s for the command on the frog, the image read included; 0.9
  s in the desktop screen for the pumpkin photo (screenshot test
  `buying`, `out/app/buying.png`), against 0.4 to 0.5 s for a plain
  ranking. Not timed in a browser.
- `just check`'s commands pass: 393 tests, 18 ignored; clippy clean; the
  browser-target checks build.

## 2026-12-17: the first print with a pause, its colors, and smooth edges for levels

**The user's report of the print** (`out/swaps/amaryllis-own.3mf` on the
U1, 80 x 130 mm, the flower on a level 0.8 mm up with Panchroma Yellow,
Red, Orange and Charcoal Black, the slicer's filaments matched to other
toolheads than those of their numbers):

- It printed. "The pause worked as expected, the printer allowed a manual
  unload/load cycle, and there were no mapping issues following the swap."
  Whether the pause came with the file or was added in the slicer, and
  what the pause left on the print, were not said.
- "Colors were a bit off"; several of these filaments were new to them
  and are not measured (of the flower's four, Panchroma Yellow and Red are
  library values).
- "The edges on raised sections are fairly harsh", which they take to be
  true of levels as they were before this print, and asked whether they
  could be smoothed.

**The photo against the plan** (`out/IMG_0833.CR3`, developed with
`tools/develop_raw.py`; paper at 17.0% of the sensor's range, nothing cut
off at white). A measurement, and a rough one: the print has no frame, so
`compare` cannot read it. A scratch script laid the photo over the plan
by the print's four corners, took each kind of stack's mean color over
pixels with only their own kind beside them, and set the photo's light
and dark ends by two things assumed, not measured: the paper as 0.85, and
the ground's commonest stack as the plan predicts it (the photo reads it
as 0.23 of the file's range, the level its darkest reads in earlier
photos too). Differences are in CIELAB; "predicted" is the export's
preview.

| Top five layers on the flower | Pixels | Predicted L, chroma | Photographed L, chroma | Difference |
|---|---|---|---|---|
| Black x4, Orange x1 | 111 | 50, 43 | 53, 47 | 7 |
| Yellow x4, Orange x1 | 1049 | 81, 79 | 76, 69 | 11 |
| Yellow x3, Orange x2 | 100 | 74, 73 | 73, 73 | 10 |
| Black x4, Red x1 | 30 | 42, 70 | 38, 69 | 15 |
| Yellow x5 | 390 | 89, 86 | 79, 71 | 18 |
| Black x3, Yellow x1, Orange x1 | 623 | 70, 67 | 66, 45 | 22 |
| Black x1, Yellow x4 | 220 | 83, 82 | 74, 56 | 27 |
| Black x4, Yellow x1 | 686 | 65, 58 | 56, 29 | 31 |
| Black x3, Yellow x2 | 284 | 75, 71 | 67, 41 | 32 |
| Yellow x4, Red x1 | 270 | 85, 83 | 75, 54 | 32 |
| Black x2, Yellow x3 | 104 | 80, 78 | 72, 44 | 35 |

- Pixel by pixel the flower differs from its prediction by 23.9 on
  average and the ground by 7.4 (the ground's own stack is one of the two
  things the photo was set by, so its number says little).
- **Where Charcoal Black lies with the measured Orange the plan holds
  (7); with the unmeasured Yellow it does not (22 to 35).** Those stacks
  printed darker and about half as colorful as predicted: the flower's
  sheath, planned yellow-green, printed gray-green. Yellow by itself is
  duller and darker than its library color too (18), and a layer of Red
  among Yellow shows more than predicted. So the library's values for
  Panchroma Yellow (TD 4.3) hide black far better in the model than the
  filament does, and Red's are off by less; the measured filaments agree
  with the plan about as well as charted prints have. This fits the
  user's reading that the new filaments need calibrating.
- Side by side: `out/swaps/amaryllis-photo-vs-plan.png` (the preview, and
  the photo set as above).
- Not shown by this: the size of Yellow's error in numbers a plan could
  use. That takes a calibration chart of Yellow and Red; a TD1S reading
  of each would say whether the meter would have caught it.

**Smooth edges for levels.** The cliff round a level printed as a wall
with a step at every pixel, as a cutout's outline did before it was
smoothed. The corners of the pixel grid along every line between levels
of different heights now move as a cutout's outline does
(`cutout::smooth_edges`), by at most 0.45 of a pixel, at every height, so
the cliff is a curve; where a cliff meets a cutout's outline, the outline
moves as it did. On by default with levels (`Settings::smooth_outline`),
off with `--stepped-outline` or the screen's "Smooth the levels' edges";
a framed export carries it too.

- The amaryllis as above, planned today (the plan differs from the one
  printed: it uses six filaments and pauses at 1.80 mm to change two,
  since the clean-up of small regions changed): the 3MF is 1.2 MB
  smoothed against 0.7 MB stepped, the plan and its description the same
  file. Both slice in Snapmaker Orca 2.4.2's command line with the U1's
  profile, exit 0, each with one `;PAUSE_PRINT` and `M600`; the layer
  topped at 1.72 mm, which is the flower's slab alone, has 1,370
  extruding moves in an 18 mm square round the upper bud smoothed against
  1,682 stepped, and its wall is drawn in straight stretches a few mm
  long that turn gently, where the stepped one turns a corner every
  0.4 mm (`out/smooth/edge-paths.png`, stepped left).
- Not printed. The cliff is still a vertical wall 0.8 mm tall: only its
  course across the print is smoothed, not its drop.

## 2026-12-17: fourteen filaments read with the TD1S, against the library and the charts

The user read most of their opened spools with the TD1S through the
screen. In their library: 14 filaments with readings, 44 readings in
all, every filament settled (three agree), two readings set aside (one
each of PolyTerra Sunrise Orange and Panchroma Red). Seven of the eight
charted filaments are among them; Army Dark Green is not.

Measurements by the meter (the median of the agreeing readings), beside
the library's values and, for charted filaments, two numbers worked out
from their measured optics by a scratch program: the color of a thick
sample, and the TD at which the estimate's own rule (a fifth of the
contrast between white and black left at a tenth of the TD, the mean of
the channels) holds for them.

| Filament | Library TD, color | Meter TD, color | From the chart: TD, thick color |
|---|---|---|---|
| Panchroma Translucent Cyan | 5.3 #08abfb | 5.3 #317eff | 8.3 #3d84c0 |
| Panchroma Translucent Yellow | 9.2 #f6ff4f | 9.8 #b1b271 | 20.9 #e3b644 |
| PolyTerra Charcoal Black | 0.3 #1c1c1c | 0.1 #141c26 | 0.1 #3f3f41 |
| PolyTerra Cotton White | 2.5 #e6dddb | 3.6 #ffffff | 5.4 #eeebe4 |
| Polymaker Translucent Magenta | 7.8 #d93b90 | 5.7 #6e3c8f | 6.8 #a55672 |
| Panchroma Purple | 0.1 #6c47b2 | 0.2 #555eff | 0.7 #7864a4 |
| Panchroma Orange | 3.3 #f67405 | 3.3 #ff775d | 2.1 #f78636 |
| Panchroma Yellow | 4.3 #ffe800 | 4.3 #ffed95 | not charted |
| Panchroma Red | 1.9 #e72f1d | 1.8 #a82334 | not charted |
| PolyTerra Sunrise Orange | 2.0 #f78e0e | 2.9 #ffb7a9 | not charted |
| PolyTerra Forest Green | 0.5 #519f61 | 0.3 #88eddf | not charted |
| PolyTerra Pastel Ice | 1.5 #95c5d3 | 1.8 #f1ffff | not charted |
| Panchroma Matte Fossil Grey | 0.4 #8a8c94 | 0.1 #80a2f2 | not charted |
| Polysonic PLA Pro Red | 1.0 #e62216 | 1.8 #a3202f | not charted |

How well each way of estimating a charted filament's optics from a color
and a TD gives what its chart measured: the mean color difference
(Oklab x 100, as plans are scored) over 1, 2, 3, 4, 6, 8, 12 and 16
layers of 0.08 mm on the charted black and on the charted white.

| Filament | Library color and TD | Library color, meter TD | Meter color and TD | Chart's thick color, library TD | Chart's thick color, meter TD | Chart's thick color and TD |
|---|---|---|---|---|---|---|
| Translucent Cyan | 11.3 | 11.3 | 10.1 | 5.2 | 5.2 | 6.4 |
| Translucent Yellow | 17.5 | 17.3 | 8.8 | 10.6 | 10.4 | 8.7 |
| Charcoal Black | 13.7 | 14.0 | 13.9 | 0.3 | 0.2 | 0.2 |
| Cotton White | 3.3 | 2.4 | 4.8 | 2.9 | 1.9 | 0.7 |
| Translucent Magenta | 11.7 | 11.2 | 10.5 | 7.5 | 6.8 | 7.1 |
| Purple | 8.7 | 8.7 | 14.6 | 0.7 | 0.7 | 0.7 |
| Orange | 7.0 | 7.0 | 9.0 | 6.3 | 6.3 | 5.5 |
| Mean | 10.4 | 10.3 | 10.2 | 4.8 | 4.5 | 4.2 |

- **The meter's TD and the charts agree as far as one number can.** With
  the color right, the meter's TD gives the charted stacks to 4.5, the
  library's to 4.8, and the best single TD to 4.2. Where the meter
  differs from the library (white, magenta, black) it moves toward the
  chart each time. For four of the seven it reads the library's TD or
  within a step of it.
- **The color is what an estimate lacks, not the TD.** With the library's
  color, no TD does better than 10.3; with the chart's thick color, any
  of the three does better than 5. Some of that is not the filaments':
  the charts' black reflects about 5% (#3f3f41, the photos' surface
  light), and an estimate from a library color knows nothing of it, which
  is all of Charcoal Black's 13.7.
- **The meter's color is not a thick sample's color.** White reads
  #ffffff, a grey reads blue (#80a2f2), a mid green reads pale cyan
  (#88eddf), and estimating from it does no better than from the
  library's color (10.2 against 10.4; purple and orange worse, the
  translucent yellow better). This reads as the color of light through
  the strand, which answers what the library plan left open, by
  inference: nothing published was found on it. "Use the settled value"
  takes this color with the TD.
- **The meter would not have caught the amaryllis's miss.** It reads
  Panchroma Yellow at 4.3, the library's TD, and Red at 1.8 for 1.9. The
  printed amaryllis predicted again with the meter's color and TD for the
  two (same photo, same rough reading as above): the flower differs by
  15.1 on average against 23.9, but not by being right: black with
  yellow comes nearer (31 to 15, 32 to 11, 35 to 9) because the meter's
  paler yellow lowers every yellow's chroma, and yellow by itself goes
  from 18 to 32 (chroma 43 predicted, 72 photographed), black with red
  from 15 to 33. One layer of this yellow over black is still predicted
  lighter than it printed (66 against 56): the estimate gives a bright
  color's hiding to scattering, and this yellow hides less by scattering
  than that.
- Not done: Army Dark Green read; any of this checked against the
  charts' photos patch by patch (the comparison is with the optics fitted
  from them); the estimate's two constants tuned, which the color would
  swamp.

## 2026-12-17: Polymaker's published values against the meter and the charts; taking a reading's TD alone

The user read more spools: 20 filaments now have settled TD1S readings,
all eight charted filaments among them (Army Dark Green reads TD 0.1,
#455856). This entry's tables take the place of the one above for the
charted filaments, now eight.

**The user's judgments.** The meter's colors being so far off is
disappointing, and a reading is still better than nothing for a filament
with no published color: the button should be split, color and TD, or TD
alone. They asked how the project's measurements compare with Polymaker's
published values, and whether they are more reliable.

**Three sources of a color and a TD, and the charts.** "Library" is the
user's own, brought in from HueForge's; "Polymaker" is the maker's
published list as the tool ships it (PolyTerra colors under their
Panchroma Matte names); "meter" is the TD1S's settled value; "chart" is
worked out from measured optics as in the entry above (a thick sample's
color, and the TD at which the estimate's rule holds).

| Filament | Library | Polymaker | Meter | Chart |
|---|---|---|---|---|
| Translucent Cyan | 5.3 #08abfb | 8.0 #08abfb | 5.3 #317eff | 8.3 #3d84c0 |
| Translucent Yellow | 9.2 #f6ff4f | 14.0 #f9ed3d | 9.8 #b1b271 | 20.9 #e3b644 |
| Translucent Magenta | 7.8 #d93b90 | 7.8 #d93b90 | 5.7 #6e3c8f | 6.8 #a55672 |
| Army Dark Green | 1.8 #515234 | 0.1 #5f6244 | 0.1 #455856 | 0.6 #656b52 |
| Charcoal Black | 0.3 #1c1c1c | 0.1 #2f2e30 | 0.1 #141c26 | 0.1 #3f3f41 |
| Cotton White | 2.5 #e6dddb | 4.1 #f4efeb | 3.6 #ffffff | 5.4 #eeebe4 |
| Purple | 0.1 #6c47b2 | 0.1 #6c47b2 | 0.2 #555eff | 0.7 #7864a4 |
| Orange | 3.3 #f67405 | 3.3 #f67405 | 3.3 #ff775d | 2.1 #f78636 |
| Army Red | 0.3 #ac1a17 | 0.3 #bf312e | 0.2 #812d45 | |
| Forest Green | 0.5 #519f61 | 0.3 #60ad70 | 0.3 #88eddf | |
| Muted Green | 0.3 #656d60 | 0.5 #777e71 | 0.2 #6d8baf | |
| Pastel Ice | 1.5 #95c5d3 | 1.8 #a4d0df | 1.8 #f1ffff | |
| Sapphire Blue | 0.3 #005aa2 | 0.5 #0163a6 | 0.1 #3d81ff | |
| Sunrise Orange | 2.0 #f78e0e | 2.9 #f88b17 | 2.9 #ffb7a9 | |
| Yellow | 4.3 #ffe800 | 4.3 #ffe800 | 4.3 #ffed95 | |
| Red | 1.9 #e72f1d | 1.9 #e72f1d | 1.8 #a82334 | |
| Matte Fossil Grey | 0.4 #8a8c94 | 0.4 #8a8c94 | 0.1 #80a2f2 | |
| Polysonic PLA Pro Red | 1.0 #e62216 | not found | 1.8 #a3202f | |
| Polysonic PLA Pro Grey | 1.0 #73767d | not found | 1.0 #7da0eb | |

How well an estimate from each source gives what the eight charts
measured (mean color difference over 1 to 16 layers on the charted black
and white, as above), then the same with the chart's own thick color and
each source's TD, then how far each source's color is from the chart's
thick color:

| | Library | Polymaker | Meter | Chart's own TD |
|---|---|---|---|---|
| Its color and TD | 10.2 | 8.3 | 10.0 | |
| The chart's thick color, its TD | 4.6 | 4.1 | 4.0 | 3.7 |
| Its color from the chart's thick color | 10.2 | 7.7 | 10.3 | |

- **The charts are the measure here, and nothing published comes near
  them.** Charted optics have predicted prints to 1.6 to 3.1 and a level
  panel they had not seen to 2.0 (see validation). An estimate from
  Polymaker's color and TD is 8.3 from the charted behaviour on average,
  from the user's library values 10.2. So for the eight charted
  filaments the project's measurements are the more reliable by a wide
  margin, and for the rest Polymaker's values are the best there is.
- **Polymaker's values are better than the user's library values where
  they differ**, which is on the PolyTerra colors and two translucents
  (the Panchroma PLA colors, Fossil Grey and Translucent Magenta are the
  same in both): Army Dark Green 8.7 to 3.7, Charcoal Black 13.7 to 6.4,
  Translucent Yellow 17.5 to 14.6, Cotton White 3.3 to 2.5; Translucent
  Cyan 11.3 to 11.6. Part of the gain is that Polymaker's darks are
  lighter (#2f2e30 for black), nearer what the photos' surface light
  makes of them.
- **The meter and Polymaker agree on TD more than either does with the
  library**: over the 17 filaments with both, Polymaker's TD is a factor
  of 1.45 from the meter's on average and the library's 1.78. They read
  the same for Army Dark Green (0.1, the library 1.8), Charcoal Black,
  Forest Green, Pastel Ice, Sunrise Orange, Yellow and Orange. They part
  on the translucents (cyan 8.0 against 5.3, yellow 14.0 against 9.8,
  magenta 7.8 against 5.7), where the charts side with Polymaker for
  cyan and yellow and fall between for magenta, and on three very opaque
  colors where the meter reads 0.1 or 0.2 for 0.4 or 0.5, at the bottom
  of its scale.
- **As TDs, the meter's and Polymaker's are as good as each other**
  against the charts (4.0 and 4.1 with the color right, the best single
  TD 3.7). The meter adds a TD where nothing is published (the two
  Polysonic filaments) and a check on a suspect one.
- **For color, Polymaker's is the best of the three** (7.7 from the
  charts' thick color, against 10.2 and 10.3), and none is close.

**Built.** A settled reading can be taken as a filament's TD alone, its
color left as it is, or as its color and TD: "Use its TD" and "Use its
color and TD" in the library window's TD1S row and in a filament's open
form, `--use-td` and `--use` for `photogen library read`
(`filament::Taken`). The second says in its hover text and help that the
meter's color is of light through the strand. A new filament's form is
still filled with both, there being nothing else to fill it with, and
says to type a published color if there is one.

## 2026-12-17: which source to trust for a color and a TD, and a library brought up to it

**The user's decision**, from the two entries above: for color, a chart,
then Polymaker's values, then HueForge's, then the TD1S's; for TD the
order may differ; and a way to bring a library up to the better values
"where it is actually an improvement".

**The order for TD, the agent's choice from those entries:** a chart,
then the maker's published TD, then the meter's settled TD, then a
library's. The meter and the maker tie against the charts (4.0 and 4.1);
the maker's goes first because the charts side with it on two of the
three translucents where the two part, and the meter reads very opaque
colors at the bottom of its scale. The meter's is ahead of a library's
(4.0 against 4.6) and is all there is for a filament no list has.

**Built:** `Published::better_values` and `photogen library update
[NAMES] [--apply]`. Run without `--apply` on a copy of the user's library
(26 filaments, 20 with readings), it offers 15 changes: Polymaker's
values for 14 (the ten PolyTerra colors under their Panchroma Matte
names, among them Army Dark Green from TD 1.8 to 0.1 and Cotton White
from 2.5 to 4.1; Translucent Cyan 5.3 to 8, Translucent Yellow 9.2 to
14, Translucent Natural 35 to 21 and Translucent Grey 10 to 11.5), five
of them charted and marked as changing no plan, and the meter's TD for
Polysonic PLA Pro Red (1 to 1.8), which Polymaker does not list.
Polysonic PLA Pro Grey is not offered: its reading is the library's TD.
The user's own library was not changed.

Not measured: whether plans made from the updated values print nearer
their predictions. The evidence is the eight charted filaments, for which
planning does not use these values at all.

## 2026-12-18: Panchroma Yellow and Red charted, and the amaryllis predicted again

Measurements from a photo. `out/IMG_0834.CR3` of
`out/calibrate-new/yellow-red-chart.3mf` (Charcoal Black, Cotton White,
Panchroma Yellow, Panchroma Red), on the tripod with the ring light,
developed with `tools/develop_raw.py --light-margin 2 --chart-mm 76x68`:
paper at 16.8% of the sensor's range, nothing cut off at white. Check
files and the reading are in `out/calibrate/0834`.

**The photo read as the others did:** 72 patches, lighting evenness 95%,
identical patches vary by 0.9% of paper white; fitted alone, 1.5% rms
reflectance (12.5% from library values).

**All six readings fit together** (`photogen fit`, the five of
2026-12-10 and this one):

| Reading | Patches | Mean | 95% under | Exposure (R / G / B) |
|---|---|---|---|---|
| 0824 step chart | 72 | 1.4 | 3.6 | 1.000 / 1.000 / 1.000 |
| 0826 validation chart | 95 | 1.3 | 3.3 | 1.001 / 1.000 / 1.006 |
| 0821 sheet | 75 | 1.1 | 4.6 | 1.007 / 1.008 / 1.001 |
| 0832 green, magenta | 72 | 0.7 | 2.5 | 1.028 / 1.022 / 1.032 |
| 0831 orange, purple | 72 | 0.9 | 3.5 | 1.017 / 1.022 / 1.023 |
| 0834 yellow, red | 72 | 0.9 | 1.8 | 1.010 / 1.030 / 1.035 |

Adopted as `calibration.json`, ten filaments (the earlier one is kept as
`out/calibrate/calibration-before-0834.json`). Thick-sample color and how
much one 0.08 mm layer hides, judged in green light:

| Filament | From library values | Measured |
|---|---|---|
| Panchroma Yellow | #fae819, 35% | #fdbb40, 27% |
| Panchroma Red | #e72f1d, 49% | #c64435, 99% |

- **Yellow is a golden yellow in the print, not the lemon its published
  color says**, and a little clearer: 16 layers over black reflect 0.77 /
  0.50 / 0.05 (red / green / blue, of paper at 0.85), over white 0.88 /
  0.52 / 0.04. Its TD by the chart is 5.0, against 4.3 published and 4.3
  from the meter.
- **Red is darker and duller than published, and far more opaque:** one
  layer hides green and blue outright, and in red light one layer over
  black already reflects 0.28 of the 0.57 that sixteen do. Its TD by the
  chart is 0.8, against 1.9 published and 1.8 from the meter.
- The model fits yellow least well where it is thin: one and two layers
  over black are off by 3.5 and 2.7, everything else on the chart by 2.3
  or less. Over white, yellow reads brighter in red at two to six layers
  (0.90) than at sixteen (0.875) or than the white itself (0.82), which
  the model cannot follow.
- **The earlier eight barely move** in thick-sample color: Charcoal Black
  #3f3f41 to #3d3e40, Cotton White #eeebe4 to #edebe4, Translucent Yellow
  #e3b644 to #e4b744, Panchroma Orange #f78636 to #f58636, Panchroma
  Purple #7864a4 to #7a64a4, the other three the same; each hides as
  before. Red light is where they moved: Charcoal Black's absorption and
  scattering in red by 5% and 10%, and Purple's and Orange's, which a
  chart of an opaque color pins down poorly.
- **A print neither fit has seen is predicted as well as before:** the
  texture sheet's photo (0827, `photogen compare`) is at 2.4 on average
  and 95% under 5.2 with both calibrations, 3.1 by area against 3.2.

**The sources again, now over ten charted filaments** (replacing the
figures over eight in the entries of 2026-12-17; mean difference from
the charted optics over 1 to 16 layers on black and on white):

| Estimating from | Color and TD | TD, with the chart's thick color | Color apart from the chart's thick color |
|---|---|---|---|
| HueForge library | 10.1 | 4.7 | 9.9 |
| Polymaker's published | 8.6 | 4.2 | 7.9 |
| TD1S | 10.2 | 4.2 | 10.4 |
| The chart's own TD | | 3.8 | |

The order of sources stands. For Yellow and Red the library and
Polymaker hold the same values (11.6 and 8.2 from the chart); the meter's
are 13.3 and 9.2.

**The printed amaryllis predicted again** (rough measurement, CIELAB;
the photo `out/IMG_0833.CR3` of 2026-12-17, the stacks as printed, each
predicted lying on paper; the photo's light and dark ends set by the
paper and the ground's commonest stack as before):

| | Yellow and Red from library values | Measured |
|---|---|---|
| Flower, pixel by pixel | 22.5 | 10.4 |
| Ground | 5.5 | 5.6 |
| Black with one yellow in the top five (686 px) | 29.2 | 9.0 |
| Black with two yellows (284 px) | 30.1 | 9.5 |
| Five yellows (390 px) | 15.6 | 8.3 |
| Four yellows and a red (270 px) | 28.6 | 10.1 |
| Four yellows and an orange (1,049 px) | 10.4 | 12.1 |
| Three yellows and two oranges (100 px) | 10.1 | 18.7 |
| Four blacks and a red (30 px) | 20.5 | 28.2 |

- **The unmeasured yellow and red were most of the miss:** the flower is
  now predicted to 10.4, not 22.5. (The 23.9 and 7.4 of 2026-12-17 were
  taken from the export's preview, which has the print's black taken out;
  these are from reflectances, old and new alike.)
- What is left: the yellow stacks print lighter than predicted by 4 to 8
  of lightness, the stacks with orange over yellow got a little worse,
  and the few red-topped pixels are no better. Those are areas of a few
  dozen to a few hundred pixels beside other colors, read from a photo
  with no frame, so they say little. Pictures:
  `out/calibrate-new/amaryllis-photo-vs-measured-plan.png` and
  `amaryllis-photo-vs-library-plan.png` (prediction left, photo right).

**The amaryllis planned again from the measurements** (predictions; the
flower on its level 0.8 mm up, mean color error by level):

| Flower's filaments | Ground | Flower | Whole | Pause |
|---|---|---|---|---|
| The print's own four everywhere | 7.2 | 8.5 | 7.5 | none |
| Yellow, Red, Orange, Charcoal Black; Yellow and Red from library values (calibration of 2026-12-10) | 4.2 | 3.3 | 4.0 | |
| The same, measured | 7.3 | 6.6 | 7.1 | at 1.40 mm, 3 changed |
| The same, measured, Cotton White left off the ground | 7.4 | 6.0 | 7.1 | at 1.80 mm, 2 changed |

- **The flower's promised 3.3 was the library values'.** Measured, the
  set reaches 6.0 to 6.6: the level makes 152 colors, not 210, tops out
  at lightness 78, not 90, and the bud's greens come out mustard. That is
  no better than the measured set tried on 2026-12-17 (Orange, Translucent
  Magenta, Translucent Yellow, Cotton White: 6.1). It is the third time
  library values have misled.
- **The ground's figure moved from 4.2 to 7.3 without the ground
  changing.** It is topped with Charcoal Black as before and should
  photograph the same (#3d3e40 against #3f3f41). The figure is judged as
  the print is seen, with its darkest tone taken for black, and next to
  black about 0.3% of reflectance is three units: with the earlier eight
  measurements held and only Yellow and Red added, the ground stays at
  4.2 and the flower is 6.6. Error figures for near-black areas are not
  to be read to better than that.
- **The same hair's breadth chose a filament.** Under the ground's black
  the plan now puts Cotton White and Translucent Yellow where it put
  Translucent Cyan, a difference nobody can see, and with all four of
  the ground's filaments in use the pause changes three toolheads, not
  two. Leaving Cotton White off the ground's list gives the printed
  plan's shape back (`out/calibrate-new/amaryllis-measured.3mf`, six
  filaments, one pause at 1.80 mm, two changed). Not printed.

**A refit keeps the names written in by hand.** `photogen fit` and
`calibrate` used to write a calibration file without the other names
its entries listed (`also_named`), so this refit would have lost the
four Panchroma Matte names. They are now carried over from the file
being replaced (`filament::calibration_json_keeping`).

## 2026-12-18: what the measured filaments would pass, lit from behind

Model predictions only, and extrapolated ones: the two-flux model run in
transmission on the ten filaments' optics in `calibration.json`, which
were fitted from front-lit photos. Nothing was photographed from behind.
Layers of 0.08 mm; luminance is 0.2126 R + 0.7152 G + 0.0722 B of linear
light. Run with a scratch script, not the tool, which has no transmission
term. The plan this led to is [rear-lit prints](features/lithophane.md).

| Stack | Light passed |
|---|---|
| Charcoal Black base, 1 mm | 0% |
| Cotton White base, 1 mm | 14% |
| Cotton White alone, 0.1, 0.2, 0.4, 0.8, 1.6, 3.2 mm | 66%, 49%, 32%, 17%, 7%, 1.6% |
| 0.4 mm Cotton White + one layer of Charcoal Black | 0.3% |
| 0.4 mm Cotton White + five layers of Translucent Yellow | 26% |
| 0.4 mm Cotton White + five layers of Translucent Cyan | 17% |
| Sixteen layers alone: Translucent Yellow, Translucent Cyan, Translucent Magenta, Cotton White | 45%, 14%, 11%, 10% |
| One layer alone: Army Dark Green, Red, Purple | 33%, 23%, 18% |

- **A black base passes nothing, and black cannot make tones**: one
  layer takes the light down a hundredfold. White's thickness can, over a
  range of 40 to 1 between 0.1 and 3.2 mm.
- **White turns warm as it thickens.** Cotton White passes red to blue as
  1.4 to 1 at 0.4 mm and 9 to 1 at 3.2 mm.
- **The order of layers does not change what passes** (0.4 mm of cyan on
  0.4 mm of white, either way up: 17%), and does change what the front
  reflects over black (33% with cyan on top, 66% with white).
- **A panel that returns light favors stacks that reflect.** Over a panel
  returning 80% of what comes back to it, 0.4 mm of Cotton White shows 2.1
  times what it would over a black one, 0.4 mm of Translucent Cyan 1.1
  times.
- **The printed step charts would pass little.** A white-backed row is
  2.6 mm thick: bare white 4.5%, 2.5% and 0.8% in red, green and blue, and
  across the filaments' steps 0 to 11% per channel. Black-backed rows
  pass nothing.

**What a stack passes is not only a matter of how much of each filament
it holds.** Two slabs pass the same either way up; three do not. On the
backlit chart, 0.36 mm of white, then 0.64 mm of cyan, then 0.16 mm of
yellow is predicted to pass 3.5%, 13.1% and 5.3% of red, green and blue,
and with the yellow under the cyan 3.7%, 13.4% and 4.5%.

From the user, 2026-12-18: their light panels are 48 x 144 mm and
stackable, need about 5 mm of distance to blend their LEDs behind a base
of the usual thickness, and are a fairly cool white, not measured. The
printed charts do not cover a panel's LEDs. A sheet of paper over the
LEDs did not blend them to any useful degree; only distance did.

## 2026-12-18: the backlit chart, first photo in the jig

The chart of Charcoal Black, Cotton White, Translucent Cyan and
Translucent Yellow (`out/backlit/cyan-yellow.3mf`) printed, fits the jig
and matches its description, patch for patch. Three raw photos from the
main checkout's `out/`: `IMG_0835` (the LED boards in the jig, off, under
the ring light), `IMG_0838` (the chart in the jig under the ring light)
and `IMG_0839` (panels on, room dark, one exposure), the chart about 5 mm
off the LEDs with nothing between. Read with a scratch script, not the
tool: wells placed from the lit area's four corners, the middle half of
each well, the level far from the chart taken off, the 38 reference wells
fitted with a smooth surface. These are measurements from one photo; the
predictions are the model's from `calibration.json`.

- **The light is too uneven at 5 mm to measure with.** The reference
  wells, all the same white, differ by 4 to 1 from brightest to dimmest,
  and by 26% (one standard deviation) from a smooth surface through them.
  Within single wells brightness varies by 10 to 40%. The LEDs are 12 mm
  apart each way and the wells 9.6 mm, so each well stands differently to
  its nearest LED.
- **Thin clear patches show the LEDs themselves.** Ten wells, the thin
  cyan and yellow ones, hold pixels at the photo's limit.
- **Within that noise the model is not contradicted.** Of 166 readings
  predicted to pass over 1%, the middle one is off by a factor of 1.3,
  about what the light alone would do. Mixes of cyan and yellow on white
  are off by a factor of 1.3 (rms), colors on white by 1.5.
- **A panel that returns light fits a little better**: a return of 0.81
  takes the average miss of single-filament wells from 0.66 times
  predicted to 0.96, with the scatter unchanged. The board, switched off,
  reads 49%, 60% and 78% of the wall beside the jig in red, green and
  blue; there was no paper of known reflectance in that photo.
- **One layer of black is not light-tight**: on thin white it passed
  0.75% of green where 0.23% was predicted, in specks between printed
  lines. Two layers passed 0.05%.
- **One exposure is not enough.** The level far from the chart is 0.3%
  of a reference well's and its noise as much again, so wells passing
  under 1% cannot be read.

## 2026-12-19: the backlit chart 17 mm off the LEDs, five exposures

The same chart (`out/backlit/cyan-yellow.3mf`) in a reprinted jig that
adds 12 mm to the gap, about 17 mm in all, nothing between LEDs and
chart, room dark. Raw files `IMG_0844`, `0840`, `0841`, `0842`, `0843` at
1/500, 1/250, 1/125, 1/60 and 1/30 s. Read with a scratch script, not the
tool: each pixel from the longest frame in which it is clear of the
limit, frames scaled by the light they measure in common; wells placed
from the lit area's corners; the mean of each well's middle half; the
black-alone well taken off as zero; a smooth surface through the 38
reference wells. A well's pass is its reading over that surface times
what the model says a reference well (0.52 mm of Cotton White) passes, so
these measure ratios to that white, not absolute light. Predictions are
the model's from `calibration.json`.

- **The frames agree.** Against 1/125 s the others hold 0.276, 0.493,
  1.976 and 3.931 times the green light, where the shutter times say
  0.25, 0.5, 2.08 and 4.17; the camera did not move (under 1.6 px of
  half-size pixels).
- **The light is even enough.** Reference wells differ 1.6 to 1 from
  brightest to dimmest, smoothly: each is predicted from the others
  within 3.2% (one standard deviation, worst 6%), against 26% at 5 mm.
  Inside a reference well brightness varies 3.8% (the middle one). The
  light through them is cool: red 0.90 and blue 1.47 of green under the
  camera's white balance.
- **Stacks up to 0.92 mm agree with the model.** In 24 wells with under
  15% spread, the 63 readings predicted over 5% have a middle ratio of
  1.01 to the model, a middle miss of a factor of 1.06, 1.10 rms, worst
  1.4. That covers white alone, and cyan and yellow on white, under
  white and mixed.
- **Thicker stacks read low, and the wells are part of why.** Over
  0.92 mm the middle ratio is 0.94. White alone passes 7.9% of green at
  1.48 mm where 8.5% is predicted, 2.8% at 2.12 mm against 4.4%, and
  1.0% at 2.76 mm against 2.3%; in blue 0.09% against 0.66%. But these
  wells are brightest in the middle: a quarter to half way out the
  2.76 mm well is at 69% of its middle and the 1.48 mm one at 81%, where
  wells up to 0.52 mm are within 3%. Light spreads sideways and the
  black walls take it, so how much of the shortfall is the filament is
  not known. *Superseded the same day (next entry but one): the wells
  were placed from the lit area's corners, and the dark corner wells put
  them off; the thick-white figures here are wrong.*
- **Thin clear wells still show the LEDs.** Cyan alone to 0.36 mm and
  yellow alone to 0.52 mm vary 20 to 170% inside the well; one is at the
  photo's limit even at 1/500 s.
- **Blue through yellow is under the model**: 0.7% for four layers of
  yellow on thin white where 1.7% is predicted, and 5.7% against 7.3%
  for two.
- **One layer of black leaks, as before**: 0.97% of green on thin white
  against 0.28% predicted, uneven; two layers 0.013%.
- **The zero is 0.43% of a reference well**, about 0.12% of the light,
  so readings under about 0.2% mean nothing. Several read slightly below
  zero.
- **The panel's return cannot be told from these.** Fitted, it comes to
  0.12 and changes the misses by under a hundredth; at 5 mm the same fit
  gave 0.81 in far noisier light.

## 2026-12-19: what the library could show lit from behind

Model predictions from a scratch script, not the tool: every stack of
Cotton White (0.52 mm or more) carrying up to 16 layers each of
Translucent Cyan, Magenta and Yellow, within 2.84 mm, judged against 125
sRGB colors (five steps a channel) with 0.52 mm of white taken as white
and the light as neutral. Errors are CIE76 distances. Magenta's
transmission is not checked by any photo, and thick white read under the
model on the chart, so these rank filaments loosely.

- **White with the three translucents reaches photo colors**: skin 4.2,
  sky 5.0, leaf 1.9, a middling red 4.6, a dark red 2.1, and neutral
  greys within 5.3 down to sRGB 32. Over the whole grid the mean is 19.3,
  from saturated colors: blue 75.6, magenta 66.3, green 52.4, a middling
  blue 20.4, a dark blue 23.9.
- **Opaque filaments add almost nothing.** Adding measured Red gives
  19.1, Purple 18.6; Sapphire Blue from library values 19.2. White alone
  is 67.0 and white with Red, Yellow and Purple 32.9.
- **Blues and violets are the gap.** An imagined translucent magenta that
  takes green nearly three times as strongly (k 0.2, 8, 1 per mm) gives
  12.2, with blue 43.6 and dark blue 2.0; an imagined deep translucent
  blue (k 6, 2.5, 0.15) gives 14.8.
- **Dark tones cost thickness.** With these four the darkest neutral
  needs the whole 2.84 mm; within 1.72 mm (20 layers) contrast is 44 to
  1 and sRGB 32 misses by 23. Charcoal Black adds only near-black (one
  layer passes about 1%). An imagined neutral grey (k 4 per mm) reaches
  sRGB 32 within 0.2 at 1.48 mm. Translucent Grey by its library values
  (TD 10) is far weaker (k about 0.45 per mm) and changes little; it is
  not measured.
- **Translucent Natural in place of white**, by library values, passes
  72% at 0.52 mm against 25% and gives 22.2 over the grid: brighter, no
  better in color, and it would hide the LEDs less.

## 2026-12-19: magenta and grey backlit, two step cards, and the first chart read again

A jig with a slot for a sheet of paper part-way up the 17 mm gap. Raw
files: `IMG_0845` the paper alone in the front slot; `IMG_0846` to `0850`
a second backlit chart (`out/backlit/magenta-grey.3mf` in the main
checkout: Charcoal Black, Cotton White, Translucent Magenta, Translucent
Grey) at 1/500 to 1/30 s; `IMG_0851` to `0853` the orange and purple step
card and `IMG_0854` to `0856` the yellow and red one, each in its window
insert. Read with scratch scripts as before, except that a chart is now
placed from the middles of all its visible wells. Translucent Grey has
no measured optics; its predictions are from library values (#9199a4,
TD 10). Measurements, against the model's predictions.

- **The first chart read again, placed properly.** The cyan and yellow
  photos of the entry before last, with wells placed from all their
  middles: stacks up to 0.92 mm are unchanged (middle miss a factor of
  1.07, worst 1.4), and stacks over 0.92 mm agree nearly as well (middle
  ratio 0.97, middle miss 1.08, worst 1.5). White alone passes 8.9% of
  green at 1.48 mm against 7.8% predicted, 4.1% at 2.12 mm against 4.1%
  and 1.9% at 2.76 mm against 2.1%; in blue 3.4, 0.8 and 0.2% against
  4.3, 1.6 and 0.6%. A quarter to half way out, the 2.76 mm well is at
  89% of its middle and the 1.48 mm one at 97%; wells of clear filament
  stay level to the wall.
- **The paper hides the LEDs and adds its own mottle.** Thin wells of
  magenta and grey alone vary 11 to 27% inside (20 to 170% for cyan and
  yellow without paper). Reference wells vary 16% inside against 4%,
  differ 2.3 to 1 across the chart against 1.6, and are predicted from
  each other within 5.9% against 3.2%. Through the paper alone the light
  falls to between 41 and 67% of its peak at the insert's edges, mottled
  5% at half a millimetre; its color is red 0.82 and blue 2.24 of green
  under the camera's white balance.
- **Magenta on thin white is close.** Up to 0.92 mm, 26 wells, 78
  readings: middle ratio 0.95, middle miss 1.09, worst 1.4. It takes a
  little more green than predicted: 3.0% for eight layers on thin white
  against 3.9%, 0.26% for sixteen against 0.38%.
- **Translucent Grey is neutral and weak, but stronger than its library
  values.** On 0.36 mm of white, 1, 2, 4, 8 and 16 layers pass 36.5,
  34.9, 28.5, 20.4 and 10.2% of green (predicted 36.4 to 14.1) and 31.9
  down to 6.7% of blue (predicted 31.4 to 12.3): sixteen layers, 1.28 mm,
  darken by 3.6 times.
- **Over 0.92 mm this chart reads 0.77 of the model** (middle miss 1.3),
  where the cyan and yellow chart reads 0.97; white alone agrees on both
  (2.2% of green at 2.76 mm against 2.5%).
- **Black leaks more on this chart**: one layer on thin white passes
  3.7% of green and two 0.5%, against 1.0% and 0.02% on the first chart
  and 0.3% and 0.002% predicted.
- **Wells of clear filament alone read over the model when thin**: one
  layer of magenta passes 108% of red and of grey 95% of green where 88
  and 83% are predicted, taking a reference well as passing what the
  model says. Light through paper is not fully diffuse and a clear layer
  does not scatter it; unexplained beyond that.
- **Opaque colors on 2.6 mm of white, from the step cards.** Each color
  row against the bare white row beside it, the black-backed row as
  zero, one exposure (nothing clipped but a stray point); readings under
  about 2% of bare white mean nothing. As % of bare white, measured then
  predicted:

  | Layers | Orange, green | Purple, red | Purple, blue | Yellow, green | Red, red |
  |---|---|---|---|---|---|
  | 1 | 54 / 59 | 32 / 0.3 | 62 / 63 | 96 / 98 | 62 / 90 |
  | 4 | 24 / 8.8 | 1.2 / 0 | 9.9 / 10.8 | 82 / 86 | 38 / 55 |
  | 16 | 9.1 / 0 | 0 / 0 | 1.8 / 0 | 65 / 37 | 18 / 5.2 |

  Orange passes 87 to 107% of white's red where 101 to 137% is
  predicted. One layer of black on 2.5 mm of white passes 0.7 and 1.0%
  of green on the two cards against 0.85% predicted. Bare white's light
  is 1.5 times brighter mid-row than at the row's ends.

## 2026-12-19: the first rear-lit plan

Model predictions. `photogen rearlit` on the tree frog test image with
Cotton White, Translucent Cyan, Translucent Magenta and Translucent
Yellow (all measured front-lit, `calibration.json`), defaults: an insert
144 x 96 x 2.76 mm, a 6 mm frame, 0.4 mm pixels, a 0.52 mm base, written
to `out/rearlit/frog.3mf`. Not printed.

- The bare base passes 30, 25 and 20% of the light in red, green and
  blue; the darkest column, which is the frame, 0.13% of green: 186 to 1.
- Mean color error against the picture fitted to that range is 1.0, and
  95% of pixels are within 2.5.
- The picture stands 1.40 mm on average: under a pixel 7.7 layers of
  white, 3.5 of cyan, 1.8 of magenta and 2.5 of yellow. Planning took
  1.8 s.
- Counting a layer of height as 0.1 of color difference, against 0.004,
  changes neither error figure, takes two layers of white from the
  average, and leaves the heights visibly smoother in the height
  picture (my reading of it).
- The user's slicer estimates 7.5 hours for it. Counted afterwards: its
  33 layers call for a filament 100 times and hold 46,410 separate
  regions, 38,633 of them under 1 mm² (six pixels). At `--smoothness 4`
  that is 24,840 and 18,243, with mean error 1.2. The flat frog at
  0.4 mm holds about 3,100 regions in all.
- With small regions removed (model predictions, same plan otherwise):

  | Least region | Regions | Under it | Filament calls | Mean error | 95% within |
  |---|---|---|---|---|---|
  | none | 46,410 | 38,633 under 1 mm² | 100 | 1.0 | 2.5 |
  | 1 mm² | 6,525 | 0 | 94 | 1.7 | 4.5 |
  | 2 mm² | 3,615 | 0 | 96 | 1.9 | 5.4 |

  A first version that changed one layer at a time reached the same
  counts at a mean error of 2.3 (95% within 7.6) and left blue and
  purple specks on the pale leaf in the lit picture; giving a small
  region's pixels a neighbour's whole column removed them (my reading
  of the pictures). `out/rearlit/frog.3mf` is the 1 mm² plan.

## 2026-12-20: the first rear-lit print, photographed lit

The frog planned by `photogen rearlit` (Cotton White, Translucent Cyan,
Magenta and Yellow, defaults, 144 x 96 x 2.76 mm), printed by the user on
the U1 and photographed lit in the jig 17 mm off the LEDs: `IMG_0857` to
`IMG_0860`, 1/250 to 1/15 s. Which plan was printed, the first or the one
with small regions removed, was not said; the photo fits both equally
(fine detail correlates 0.65 and 0.66 with each prediction). Figures
below are against the cleaned plan.

**The user's judgment:** "The result looks quite good in person - colors
come through quite a bit brighter than front-lit prints."

Read by a scratch script: exposures joined, the picture lined up with the
plan's lit prediction to about a pixel of the plan (0.4 mm), one gain per
channel taken from the lightest fifth of the picture, an 8 pixel margin
left out. These are measurements from one photo against the model's
predictions.

- **The light is far from even behind a print this size.** A smooth
  surface through measured over predicted green, from the thinner half
  of the picture, falls to 0.53 to 0.59 of the middle at the middle of
  each edge and to about 0.3 in the corners (the corner figure is the
  surface carried to the very corner and is too low; see the next entry
  but one). The surface is fitted to the
  print itself, so it also takes up any broad error of the model.
- **With the light evened out, the print matches its prediction about as
  well as the plan matches the picture.** Averaged over about 1 mm, the
  color difference is 2.3 in the mean (median 2.0, 95% within 4.7);
  pixel by pixel 4.5, which includes the line-up and the print's own
  texture. Without evening the light it is 4.4 and 5.9.
- **The frog's color is as predicted.** Over the most colorful fifth of
  the picture, chroma measured 0.124 against 0.125, hue 125 against 122
  degrees, lightness 0.65 against 0.66 (Oklab).
- **Tall columns pass more than predicted.** By height, lowest to
  highest seventh, measured over predicted:

  | Height (share of the tallest) | Red | Green | Blue |
  |---|---|---|---|
  | 15 to 24% | 1.01 | 1.00 | 1.00 |
  | 24 to 33% | 0.98 | 1.03 | 1.00 |
  | 33 to 42% | 0.94 | 1.04 | 0.96 |
  | 42 to 51% | 0.90 | 1.02 | 1.00 |
  | 51 to 64% | 0.90 | 1.07 | 1.22 |
  | 64 to 73% | 0.94 | 1.14 | 1.43 |
  | 73 to 100% | 1.05 | 1.26 | 1.82 |

  In the tallest seventh that is 1.4% of white more green and 0.4% more
  blue than predicted. Stray light of that size would explain it: the
  black jig far from the print reads 0.35% of white, and the print's
  dark frame rises from 0.4% to 2% of white toward the picture. Whether
  it is the camera's lens, light spreading sideways in the print, or the
  model, this photo does not say. The charts read thick stacks at or
  under the model, which points away from the model.
- **The smallest dark details are lifted most:** the pupil and the
  shadow line under the frog read two to four times their prediction.
- **Seen in the photo, not predicted (my reading):** the blurred
  background shows its height steps as contour lines and holds dark
  specks a millimetre or two across, and it reads grey-blue where the
  picture is brown. Edges between dark and light carry a thin blue
  fringe, the picture's outer edge most; that may be the lens.
- The frame cannot be checked against its predicted 186 to 1: stray
  light is of the same size.

## 2026-12-20: the first rear-lit print, as the user sees it

The user's judgments of the printed frog, after the comparison above:

- The plan printed was the one with small regions removed (1 mm²). It
  took about 5 hours 15 minutes; the slicer had put the plan without the
  clean-up at 7.5 hours.
- "The background looks good, and to my eye at least it captured the
  bokeh better, which the front-lit prints still struggle with
  somewhat."
- The photo overstates the blues: in person, in room lighting, the
  background appears more brown. So the grey-blue background is the
  photo's (a fixed camera white balance under a cool panel, and stray
  light), not the print's.
- The contour lines "seem fine and add an interesting depth effect".
- Unlit it "looks a bit odd (a bit hard to tell what the photo is if you
  don't already know) but that's expected for lithophanes."
- The picture's corners are square in the print; their shape in the
  photo is the lens.

Not settled: whether the light looks even in person. The fall-off
measured above (0.55 at the edges, 0.3 in the corners) includes whatever
the lens itself darkens toward the frame's corners, which was not
measured, so it overstates the panel's.

## 2026-12-20: the first rear-lit print's fall-off, read directly

The user pointed out that the lined-up photo
(`out/rearlit/print1/aligned.jpg`) takes in some of the opaque frame at
its edges, and judged the fall-off exaggerated: "There is definitely some
brightness dropoff at the edges ... but I think it might be
exaggerated?" Checked on the same photo, without the fitted surface:

- The frame shows in the outermost one or two plan pixels (0.4 to
  0.8 mm) of the lined-up photo. The earlier figures left out 8 pixels,
  so the frame was not in them.
- Measured over predicted green in the thinner half of the picture, by
  distance from the nearest edge, the middle taken as 1:

  | From the edge | Measured over predicted |
  |---|---|
  | 0 to 1.2 mm | 0.28 (frame in view) |
  | 1.2 to 2.4 mm | 0.46 |
  | 2.4 to 4 mm | 0.51 |
  | 4 to 6 mm | 0.56 |
  | 6 to 8 mm | 0.60 |
  | 8 to 12 mm | 0.65 |
  | 12 to 18 mm | 0.75 |
  | 18 to 24 mm | 0.84 |
  | 24 to 32 mm | 0.92 |

- By place, in a 7 by 5 grid with the outer 4 mm left out: the cells
  along the left, right and top edges read 0.70 to 0.81, the bottom row
  0.65 to 0.75, and the corner cells 0.48 to 0.57.
- So the fall-off is broad and not from the crop, but the earlier
  "0.3 in the corners" was the fitted surface carried to the very
  corner, and overstated it: about 0.5 over the corner cells. The lens's
  own darkening toward the frame's corners is still in every figure.

## 2026-12-20: the backlit charts read by the tool, and fitted with the front-lit readings

`tools/develop_backlit.py` joined each chart's five exposures
(`IMG_0844`, `0840` to `0843` for cyan and yellow, 17 mm off the LEDs
with no paper; `IMG_0846` to `0850` for magenta and grey, with paper),
and `photogen backlit-read` read them. These are measurements.

| | Cyan and yellow | Magenta and grey |
|---|---|---|
| Wells placed, middle distance from the fit | 45, 1.2 px | 44, 1.1 px |
| Reference wells, brightest to dimmest | 1.65 to 1 | 2.32 to 1 |
| Each reference predicted from the others within | 3.2% | 5.9% |
| Reference color against green (red, blue) | 0.90, 1.48 | 0.85, 1.65 |
| Stray light, of a reference well (green) | 0.42% | 0.38% |
| Wells left out: cut off at white, too uneven | 1, 7 | 0, 8 |

The reference figures agree with the scratch script's of 2026-12-19
(3.2% and 5.9%, 1.6 and 2.3 to 1). Fewer than half the wells are found
as lit squares of one size, which is enough to place all 104.

**Fitted together** (`photogen fit` with the six front-lit readings
behind `calibration.json`, in their order, and `--backlit` both
readings; the panel taken to return nothing). Against each chart, for
wells predicted to pass over 1%, measured over predicted in the middle
and the typical miss:

| Chart, stacks | Front-lit readings alone | With the backlit readings |
|---|---|---|
| Cyan and yellow, up to 1.00 mm | 0.97, 1.09x | 1.01, 1.07x |
| Cyan and yellow, thicker | 0.95, 1.11x | 0.99, 1.08x |
| Magenta and grey, up to 1.00 mm | 1.00, 1.07x | 0.99, 1.07x |
| Magenta and grey, thicker | 0.89, 1.17x | 0.95, 1.11x |

- The front-lit readings are fitted as well as before: mean color
  difference 1.4, 1.3, 1.0, 0.8, 0.9 and 0.9 against 1.4, 1.3, 1.1, 0.7,
  0.9 and 0.9; root-mean-square reflectance up to 0.002 higher on two.
- Thick white's blue is closer and still not right: 33 layers pass
  0.16% measured, 0.60% by the front-lit optics and 0.36% by the joint
  ones; its red 2.9% against 4.0% and 3.9%. One absorption and one
  scattering per channel do not fit thick white both from the front and
  from behind.
- Translucent Grey now has optics from its wells: 17 layers alone pass
  23%, 19% and 14% measured against 21%, 17% and 13% fitted, where the
  library values gave 17%, 17% and 16%. No front-lit chart shows it, so
  the color it shows from the front (#719789 as a thick sample, by the
  fit) is held near the library's and is not a measurement.
- Over all usable wells, the black-on-white ones included, the fit
  leaves a root-mean-square miss of 1.27x on the cyan and yellow chart
  and 1.13x on the magenta and grey one.
- The joint optics are in `out/backlit/read/joint.json`.
  `calibration.json` is not changed. Whether they predict the printed
  frog better than the present optics was not checked.

## 2026-12-20: the jointly fitted optics against the printed frog

The frog replanned as printed (`photogen rearlit`, defaults,
`calibration.json`; its lit picture and heights are byte for byte those
of the printed plan) with `--seen-with out/backlit/read/joint.json`,
which writes the same plan's lit picture by the joint optics. Each
prediction against the photo of the print, read as on 2026-12-20 above
(light evened by a surface fitted to the print, one gain per channel
from the lightest fifth; a scratch script). Measurements against two
predictions:

| | Present optics | Joint optics |
|---|---|---|
| Color difference over about 1 mm, mean (95% within) | 2.3 (4.7) | 2.8 (5.7) |
| Pixel by pixel, mean | 4.5 | 4.8 |
| The frog's chroma, measured against predicted | 0.124 / 0.125 | 0.125 / 0.137 |
| Blue, measured over predicted, heights 33 to 51% | 0.96 to 1.00 | 1.32 to 1.58 |
| Blue, tallest seventh | 1.82 | 4.70 |
| Green, tallest seventh | 1.26 | 1.36 |

- **The joint optics predict the print worse.** They take from the
  charts that blue passes thick white and yellow less than the front-lit
  optics say; the print passes more blue than either says.
- So the charts and the print disagree about blue in thick stacks, in
  opposite directions from the present optics. What differs between
  them: a chart's well is 8 mm of one stack between black walls, which
  take light that spreads sideways; a print's column stands among lit
  neighbours, which give such light back. The charts' thick wells were
  already seen to fall off toward their walls.
- By the joint optics the plan's own error against the picture is 2.5
  in the mean (95% within 5.2), against 1.7 (4.5) by the optics it was
  planned with.

## 2026-12-20: Translucent Grey's wells by channel, and a calibration that adds only it

The magenta and grey chart's reading (`out/backlit/read/magenta-grey/reading.json`,
from `IMG_0846` to `0850`), grey alone, as shares of a reference well
(0.52 mm of Cotton White) in the same place. Measurements; the ratios are
red over green and blue over green.

| Grey alone | Red | Green | Blue | R/G | B/G |
|---|---|---|---|---|---|
| 1 layer, 0.20 mm | 3.15 | 3.25 | 4.49 | 0.97 | 1.38 |
| 5 layers, 0.52 mm | 1.90 | 1.91 | 2.40 | 0.99 | 1.25 |
| 11 layers, 1.00 mm | 1.30 | 1.28 | 1.42 | 1.02 | 1.11 |
| 17 layers, 1.48 mm | 0.78 | 0.75 | 0.73 | 1.04 | 0.98 |
| 33 layers, 2.76 mm | 0.21 | 0.18 | 0.13 | 1.14 | 0.72 |

- **It is not bluer than expected.** It is near neutral and turns
  slightly warm as it thickens: blue falls fastest. The jointly fitted
  optics say the same (absorption 0.75, 0.59 and 0.81 per mm in red,
  green and blue). A thin layer reads blue-rich only because the white it
  is compared with passes less blue than green.
- **It is weak.** From one layer to the plate's full 2.76 mm it dims green
  18 times; 1.48 mm of it passes about three quarters of what 0.52 mm of
  white does.
- **What is uncertain is where its numbers live, not its color.** Its
  optics come only from wells lit from behind, so how its dimming divides
  between absorbing and scattering, and with it how it looks unlit, rests
  on its library values (`UNSEEN_BALANCE`). And they are in the jointly
  fitted file, whose white predicts the printed frog worse.
- **A calibration that adds only Grey** (`out/backlit/read/with-grey.json`:
  `calibration.json` with Grey's jointly fitted optics added, made by a
  scratch script) predicts the magenta and grey chart as well in thin
  stacks and better in thick ones than Grey's library values do. Typical
  miss, by `backlit-read`:

| Calibration | Stacks up to 1.00 mm | Thicker |
|---|---|---|
| `calibration.json` (Grey from library values) | 1.07x | 1.17x |
| `joint.json` | 1.07x | 1.11x |
| `with-grey.json` | 1.07x | 1.13x |

## 2026-12-20: a chart of thick stacks in wide wells

`photogen backlit --thick` writes a second chart for the jig: the same
black plate (144.4 x 96.4 x 2.76 mm), with 28 wells 16 mm wide, 7 by 4,
between the same 1.6 mm walls, 11 of them the reference (0.52 mm of
white). The others hold only stacks of 1 mm and more: white alone at
1.00, 1.48, 2.12 and 2.76 mm; each color to 0.64, 1.28 and 2.24 mm on the
0.52 mm base a rear-lit print stands on, and 0.64 mm of it on 1.48 and
2.12 mm of white; both colors together; and a well of the plate itself
for the stray light. Written for Charcoal Black, Cotton White,
Translucent Cyan and Translucent Yellow at
`out/backlit/thick-cyan-yellow.3mf`; not sliced, printed or photographed.

The reason for the width: the 8 mm wells' middle half lies 2 mm from a
wall, and thick wells there were seen to dim toward the walls. A 16 mm
well's middle is 8 mm from any wall. `backlit-read --core SHARE` reads a
narrower or wider middle, so two readings of one photo show whether a
thick well is level there. The walls are still black: this measures a
thick stack far from them, not beside lit neighbours.

Predictions from `calibration.json` (red, green, blue), which the photo
would test: white alone 16.9%, 13.0%, 8.9% at 1.00 mm and 4.0%, 2.1%,
0.6% at 2.76 mm; 2.24 mm of cyan on the base 0.0%, 1.1%, 8.8%; 2.24 mm of
yellow on the base 21.1%, 9.5%, 0.0%. Yellow is predicted to pass no
measurable blue at any of its thicknesses here.

## 2026-12-20: rear-lit prints planned through one run, in the screen

`rearlit_job::run` in the core now plans a rear-lit print for both front
ends. The frog planned by `photogen rearlit` after the change has the lit
picture and heights of the printed plan, byte for byte
(`out/rearlit/check/` against `out/rearlit/print1/again/`). The frog
planned in the screen (the screenshot harness's `rear_lit`, Cotton White,
Translucent Cyan, Magenta and Yellow, defaults) has the same heights,
byte for byte, and the same figures: mean predicted error 1.7, 95% under
4.5, 6,525 regions with none small, 94 tool changes; planned in 0.4 s.
Pictures of the screen: `out/app/rear-lit.png` and
`out/app/rear-lit-unlit-heights.png`. Seen only through the harness;
nobody has used it by hand, and it was not run in a real browser beyond
the build check and the worker's tests.

## 2026-12-20: the desktop app packaged for Windows and Linux

Version 0.1.0, packaged with `just package` (cargo-packager 0.11.8) on this
Windows 11 machine and in a copy of the repository under Ubuntu 24.04 (WSL).

| Package | Size |
|---|---|
| Windows installer | 12.3 MB |
| `.deb` | 20.5 MB |
| AppImage | 21.4 MB |

- The ordinary Windows build needs `VCRUNTIME140.dll`; the packaged one
  needs no C runtime libraries (`dumpbin /dependents`). The installer was
  opened as an archive and holds the program, the notices and the
  uninstaller. The program taken from it runs. The installer itself was not
  run.
- On Linux the program needs glibc 2.39 at the newest. The AppImage's
  program opened its window on a virtual X11 screen, drawn through OpenGL in
  software; the libraries it opened are among those the `.deb` asks for. The
  `.deb` was unpacked, not installed, and nothing was tried under Wayland.
- cargo-packager 0.11.8 alone makes no AppImage today: appimagetool (build
  of 2026-11-06) refuses its launcher's mode, 0744. With the launcher put in
  place at 0755 first it works, from an empty cache.
- The notices list MPL-2.0 for `serialport` alone, and no crate under a
  licence the project does not accept.
- By the user's report the same day, the Windows installer works on this
  machine and the app launches from the Start menu as expected.

## 2026-12-20: the pumpkin-patch photo rear-lit against flat, by one measure

The user tried the screen's rear-lit mode on `pumpkin-patch.jpg` and
judged the preview's colours, face tones and contrast substantially
better than the flat plans of this photo, which they had struggled with.
The screen's mode was otherwise untried by hand until then.

To compare like with like, each plan's predicted picture was held
against the photo itself (not each plan's own fitted target), as mean
CIEDE2000 in a scratch script, whole and over hand-drawn boxes. All
figures are model predictions from `calibration.json`; no shading map,
defaults otherwise. The rear-lit picture is the middle 3:2 of the photo,
shown with its bare base as white.

| Plan | Whole | 95% under | Lightness, 1 to 99% | Mean chroma (photo 22) |
|---|---|---|---|---|
| Flat: white base, black, cyan, magenta (best owned set by `suggest`) | 10.5 | 24.9 | 1 to 92 | 19.0 |
| Flat: black base, white, magenta, yellow | 13.0 | 25.1 | 1 to 81 | 11.2 |
| Flat: white base, cyan, magenta, yellow | 16.3 | 38.8 | 52 to 90 | 19.0 |
| Rear-lit: white, cyan, magenta, yellow | 8.3 | 14.6 | 8 to 98 | 19.2 |

Mean Lab (L, a, b) of each box, photo then prediction:

| Box | Photo | Flat, best owned | Flat, black base W M Y | Rear-lit |
|---|---|---|---|---|
| Man's face | 33, 12, 1 | 35, 11, -9 | 35, 9, -2 | 42, 11, 3 |
| Baby's face | 58, 17, 12 | 59, 18, -9 | 58, 9, 9 | 66, 14, 14 |
| Woman's face | 47, 16, 12 | 48, 17, -7 | 47, 9, 5 | 55, 15, 13 |
| Sky | 60, 2, -43 | 59, -4, -32 | 60, -1, -5 | 67, -5, -34 |
| Green suit | 52, -14, 4 | 54, -6, -11 | 51, -1, 10 | 61, -12, 8 |
| Field | 51, 1, 18 | 53, 6, -8 | 51, 3, 22 | 61, 1, 17 |

Each flat set of four gives up a hue: without yellow, skin and the field
turn pink-violet; without cyan, the sky is grey. Five colour layers hold
cyan, magenta and yellow only with no black, which leaves lightness 52
to 90. The rear-lit plan has all three colours and takes its darks from
height, so every box keeps its hue; nearly all of its remaining error is
one even lift in lightness of 8 to 10, from showing the base as white.
The plans' own figures (against each one's fitted target, so not
comparable with one another): rear-lit 2.7 mean, flat 5.6, 7.0 and 3.6
in the table's order.

Only the frog has been printed rear-lit. There the model held for the
subject's colour, the dark parts passed more light than predicted, and
magenta in thick stacks had read about 0.77 of the model on the chart.
This photo leans on magenta and on thick stacks more than the frog did
(the black shirt, the shaded faces).

## 2026-12-20: the thick chart read: narrow wells lose light to their walls, and thick stacks pass more green than the model

The chart of thick stacks (`out/backlit/thick-cyan-yellow.3mf`, Charcoal
Black, Cotton White, Translucent Cyan and Yellow) printed and
photographed 17 mm off the LEDs with no paper, `IMG_0861` to `0866` at
1/500 to 1/15 s. `tools/develop_backlit.py` joined `0862` to `0866`; the
1/500 frame lies 1.9 px from the next (half-size pixels) and was left
out, and nothing is cut off without it. The chart was photographed
turned half round, so the joined picture was turned back before
`photogen backlit-read`. These are measurements against predictions from
`calibration.json`.

Two faults in the reader showed on this chart and are fixed: light
spreading from wide lit wells lifted the walls between them above the
lit level, so the wells joined into one area (higher levels are now
tried too); and with eleven reference wells, holding each against a
surface through the other ten swung wildly (43%), so few references are
now held against the surface through them all.

- **The reference wells are noisy here.** Eleven of them, brightest to
  dimmest 1.69 to 1, each within 19.7% of the surface through them. Red
  and green differ from well to well by up to 17%, blue by up to 8%:
  LEDs show through 0.52 mm of white in red and green more than in
  blue. Paper in the jig's slot would have evened this; saying none was
  needed was a mistake. Single readings below carry about that much
  doubt. Stray light 0.11% of a reference well.
- **A wide well's middle is level.** Read over a quarter, a half and
  three quarters of its width, 2.76 mm of white passes 2.87%, 2.83% and
  2.64% of green; 2.00 mm passes 5.18%, 5.13% and 4.89%.
- **Narrow wells lose light to their black walls.** The same stacks of
  white alone in the first chart's 8 mm wells and this one's 16 mm
  wells (red, green, blue, as light passed):

| White alone | 8 mm wells | 16 mm wells | Predicted |
|---|---|---|---|
| 1.48 mm | 10.9%, 8.7%, 3.3% | 10.9%, 8.4%, 3.7% | 10.9%, 7.6%, 4.2% |
| 2.00 mm | 5.6%, 4.0%, 0.81% | 7.5%, 5.1%, 1.07% | 6.5%, 3.9%, 1.58% |
| 2.76 mm | 2.9%, 1.9%, 0.18% | 4.6%, 2.8%, 0.38% | 4.0%, 2.1%, 0.60% |

- **Thick stacks pass more green than predicted, and thick white less
  blue.** Measured over predicted: white at 2.76 mm 1.14, 1.35 and 0.63
  (red, green, blue); 2.24 mm of cyan on the base 1.8 in green and 0.84
  in blue (1.28 mm: 1.47 and 0.89); 2.24 mm of yellow on the base 1.03
  and 1.35 in red and green. Over all 32 readings of stacks over 1 mm
  predicted to pass over 1%, the middle is 1.02 and the typical miss
  1.14x. The green excess agrees with the printed frog, whose tallest
  seventh passed 1.26 times the predicted green. The frog photo's blue
  excess there (1.82) is the opposite of the chart's and is taken for
  stray light in that photo, as the user's eye judged its blue.
- **White at 1.00 mm reads 0.74, 0.80, 0.96 of the prediction**, against
  0.97, 1.05, 0.86 in the narrow chart. It is a corner well, beyond the
  reference wells, and is not trusted.
- **A fit does not take it up.** `photogen fit` with the six front-lit
  readings, the two narrow charts with their wells over 1.00 mm left
  out, and this reading (`out/backlit/read/joint-wide.json`) leaves
  thick white's green at 2.19% against 2.86% measured, and predicts the
  printed frog worse than `calibration.json` (color difference over
  about 1 mm: mean 2.7 against 2.3; with a veil of stray light allowed,
  2.2 against 2.0). One absorption and one scattering per channel
  cannot be thin stacks seen from the front and thick stacks lit from
  behind at once. `calibration.json` is not changed.

## 2026-12-20: a term for channels absorbed unevenly, fitted to the thick chart

A channel is a band of colors that a filament seldom absorbs alike, so
light through a thick stack is mostly of the colors absorbed least. The
model now follows each channel as two halves through a stack lit from
behind, absorbing `k (1 + split)` and `k (1 - split)`, and shows their
mean (`Optics::split`, `Passage`). The sign says which half absorbs
more; the reference wells' filament is taken to favor the first. What a
stack shows from the front is computed as before.

`photogen fit --held calibration.json --backlit
out/backlit/read/thick-0.5/reading.json` fits the splits with
absorption and scattering held, and wrote `out/backlit/read/split.json`.
`calibration.json` is not changed. Fitted (red, green, blue): Cotton
White +0.55, +0.68, 0.00; Translucent Cyan -0.01, -0.52, 0.00;
Translucent Yellow -0.49, +0.94, 0.00; Charcoal Black none. White and
yellow favor one half of green and cyan the other, as their colors
would suggest.

Against the thick chart, which the splits were fitted to (measured, then
predicted without and with them, green):

| Well | Measured | Without | With |
|---|---|---|---|
| White 2.00 mm | 5.14% | 3.95% | 4.51% |
| White 2.76 mm | 2.84% | 2.09% | 2.74% |
| Cyan 1.28 mm on the base | 6.46% | 4.39% | 5.45% |
| Cyan 2.24 mm on the base | 1.97% | 1.09% | 1.99% |
| Yellow 2.24 mm on the base | 12.83% | 9.49% | 11.88% |
| Cyan and yellow, 1.12 mm each, on the base | 2.58% | 2.92% | 3.23% |

- Stacks over 1 mm predicted to pass over 1%: typical miss 1.14x
  without, 1.09x with; the middle 1.02 and 0.99. This is the chart the
  term was fitted to, with twelve numbers free, so it is not a test.
- The narrow cyan and yellow chart's thin wells are predicted as before
  (typical miss 1.09x both ways).
- Thick white's blue is untouched: 0.38% measured at 2.76 mm against
  0.60%. A split can only raise what passes.
- The printed frog is predicted the same (mean color difference 2.3
  both ways; green in its tallest seventh 1.26 times the prediction
  without, 1.22 with). Its dark parts are thin white under cyan, magenta
  and yellow, where the halves largely cancel and magenta has no split
  measured. Its green excess is about 0.012 of white at every height
  above the lightest, which reads as stray light in the photo and not as
  the print.
- A scratch trial that also let each absorption move fitted the chart
  better (root-mean-square 1.18x against 1.23x) by changing white's
  blue and red absorption about twofold, which the front-lit charts
  would not allow; it was not built.
- The pumpkin-patch photo planned with the splits: contrast 211 to 1
  against 186 to 1, predicted error 2.8 against 2.7 (model
  predictions).

The first fit given the narrow charts' thin wells too found large
splits for Translucent Grey and Charcoal Black from wells that say
almost nothing about them; only the thick chart is given.

## 2026-12-21: the pumpkin-patch photo printed rear-lit and compared with its prediction

The user printed `pumpkin-patch.jpg` rear-lit from the screen with
Cotton White, Translucent Cyan, Magenta and Yellow and default settings
(0.4 mm nozzle, 144 x 96 x 2.76 mm), and photographed it lit in the jig
in five exposures, 1/250 s to 1/15 s (`IMG_0868` to `IMG_0872`). A
replan from the command line with the same settings has the heights of
`out/rearlit/pumpkin/rear.3mf` byte for byte, so that plan is taken as
the one printed. Read by scratch scripts, as the frog was: exposures
joined (they lie within 0.4 px), the photo laid on the plan (agreement
0.956), a smooth surface for the light's fall-off fitted from the
thinner half and taken out, each channel scaled by the lightest fifth.
Files are in `out/rearlit/print2/`.

**The user's judgment:** the preview keeps detail that the print does
not, "almost like it planned with a smaller nozzle size"; faces are
much less legible in the print than in the preview, and small isolated
darker segments have an outsized effect on the look.

Measured against the prediction (`calibration.json`):

| | Pumpkin patch | Frog (2026-12-19) |
|---|---|---|
| Color difference over about 1 mm, mean (95% within) | 4.3 (8.1) | 2.3 (4.7) |
| Fine contrast kept, detail under 2 / 4 / 8 px | 0.47 / 0.60 / 0.69 | 0.45 / 0.63 / 0.76 |
| Tallest seventh, measured over predicted green | 1.9 | 1.26 |

- **The whole picture's color holds.** Median saturation is 0.047
  measured and 0.047 predicted, and the lightest seventh of the picture
  reads 1.01, 1.01 and 0.95 of its prediction.
- **Dark parts are lighter than predicted by about 1.3% of white**, as
  on the frog (1.2%): stray light in the photo, by the frog's reading.
- **Fine detail is softer than predicted, by as much as on the frog.**
  The figures are the slope of the print's fine contrast on the
  predicted; they hold the camera's blur and the alignment's too, so
  the print keeps at least this much.
- **Shaded skin is speckled, and the prediction is smooth there.** 1.3%
  of pixels read under 0.6 of their surroundings where the prediction
  is within 0.85 of them. Those pixels hold 4.9 more layers of white
  than the columns around them and about one layer less of each color
  (16 layers of white at the middle, against 6 elsewhere). The planner
  takes a thick white column and a thin white column under more color
  for the same tone and sets them side by side; printed, the thick
  white one is the darker. Seen as a narrow thick column among colored
  ones it loses light sideways, as the narrow wells of the charts did
  (2026-12-20). The heights map is smooth across the same skin, so the
  specks are not steps.
- **Shaded skin is greyer than predicted:** on the man's cheek red
  reads 0.81 of its prediction and blue 1.20. Its columns hold five to
  eight layers of Translucent Magenta, which thick wells showed
  passing about 0.77 of the model.
- **The sky is bluer than predicted against the skin** (blue 1.2 to
  1.5 of the prediction once channels are scaled by the lightest
  fifth, which is skin under yellow). Translucent Yellow blocks more
  blue than the model has it (2026-12-19).
- **The split term does not change the comparison:** the same plan
  predicted by `out/backlit/read/split.json` is 4.3 (8.0) from the
  photo, against 4.3 (8.1). This print does not decide whether the
  splits belong in the calibration.

A face is 18 to 24 mm wide on this print, 45 to 60 pixels, and an eye
about three pixels; a region of the least size (1 mm²) is six.

Seams between regions of different filaments do not explain the
specks: within a band of heights, columns with 6 to 14 seams read as
those with none (1.12 against 1.05 at 13 to 17 layers, 1.34 against
1.28 at 21 to 26).

## 2026-12-21: columns side by side held to alike white

A rear-lit plan now has each pixel choose its column drawn toward the
white that the columns within 2 mm of it hold: the middle value of
their layers of the carrier, each layer more or fewer counted as 1 of
color difference (`--even-carrier`, "Even white" in the screen; 0 is
the plan as it was). Not printed. Model predictions and counts from the
plans, with Cotton White, Translucent Cyan, Magenta and Yellow,
`calibration.json` and default settings otherwise:

| Pumpkin patch, even white at | Columns 4 or more layers of white above their surroundings | Mean step in white between pixels side by side | Predicted mean error (95% within) | Regions | Calls for a filament |
|---|---|---|---|---|---|
| 0 (as printed) | 7.0% | 0.69 layers | 2.7 (7.4) | 7,710 | 98 |
| 0.5 | 0.50% | 0.27 | 2.8 (7.4) | 5,451 | 88 |
| 1 (default) | 0.14% | 0.16 | 2.9 (7.4) | 4,795 | 85 |
| 2 | 0.09% | 0.12 | 2.9 (7.4) | 4,484 | 84 |

Surroundings there are the middle value within 5 pixels each way. A
picture of the white each column holds, before and after, is
`out/rearlit/even/white-0-vs-1.png`: before, it is speckled over the
faces and the field, where the print was; after, it is smooth. The
predicted pictures side by side are `out/rearlit/even/lit-0-vs-1.png`,
and the plan to print is `out/rearlit/pumpkin/rear-even.3mf`.

The frog with the default: predicted mean error 1.8 (95% within 4.7),
3,675 regions and 79 calls for a filament, against 1.7 (4.5), 6,525
and 94 with the setting at 0.

Whether the specks are gone from a print is not known until one is
made.

## 2026-12-21: shade lifted in a rear-lit plan

A rear-lit plan now lifts shade from a shading map as flat and relief
plans do (`rearlit --shading`, `--shading-kept`, `--shade-within`; in
the screen the Image panel's shading map and subject mask, in the mode
"Rear-lit"). Not printed. The pumpkin-patch photo with the map and
mask made for the flat trials of shadow reduction (`out/deshadow/tool/pumpkin-shading.png` and
`pumpkin-mask.png`), Cotton White, Translucent Cyan, Magenta and
Yellow, `calibration.json`, white held even, defaults otherwise; model
predictions and heights from the plans:

| Shading kept, on the subject | Man's face, mean height | Of it over 2 mm | Baby's face, mean height | Predicted mean error (95% within) | Regions |
|---|---|---|---|---|---|
| All (the photo as it is) | 1.66 mm | 27% | 0.98 mm | 2.9 (7.4) | 4,795 |
| 40% (default) | 1.31 mm | 5% | 0.93 mm | 3.0 (7.9) | 5,118 |
| 25% | 1.24 mm | 5% | 0.88 mm | 3.0 (7.8) | 5,150 |

Each error is against that run's own relit picture. The faces are
boxes taken by eye on the plan. The three predictions side by side are
`out/rearlit/shade/lit-plain-40-25.png`; the plan at 40% is
`out/rearlit/pumpkin/rear-even-shade40.3mf`. In the predictions the
shade of the cap on the man's face and the shaded side of the baby's
are lighter and the sky keeps its blue (my reading of the pictures).

## 2026-12-22: the pumpkin-patch photo printed again at 0.2 mm, white held even and shade lifted

The user planned `pumpkin-patch.jpg` again in the screen's rear-lit mode
and printed it through 0.2 mm nozzles: Cotton White, Translucent
Magenta, Yellow and Cyan (in that order above the white), a shading map
kept at 40% on the subject only, a frame of 3 mm in place of 6, and
`calibration.json`. The file printed is `pumpkin-patch v2.3mf` in the
user's pictures folder, with its lit preview beside it.

**The user's judgment:** the result is substantially better than the
first print of this photo, by more than they would expect from the
finer nozzle alone.

The comparison is by scratch scripts, from five exposures
(`IMG_0873` to `IMG_0877`) joined, aligned to the exported preview and
evened for the light's fall-off as before. A replan from the command
line did not give the exported preview (the mask and the order of the
colours differ), so each pixel's column was read out of the printed
file's mesh and the exported preview taken as the prediction.
Measurements from this one set of photos:

| | First print (0.4 mm, 2026-12-21) | This print (0.2 mm) |
|---|---|---|
| Colour difference over about 1 mm, mean (95% within) | 4.3 (8.1) | 2.8 (5.0) |
| Dark specks, share of the picture | 1.3% | 0.2% |
| Fine contrast kept under 0.8, 1.6, 3.2 mm | 0.47, 0.60, 0.69 | 0.45, 0.58, 0.68 |
| Tallest seventh, green measured over predicted | 1.9 | 1.6 |

- The specks are all but gone. No column of this plan holds four layers
  of white more than the middle of its surroundings (0.01%), against
  7.0% of the first plan; the plan holds little white above the base at
  all, 1.8 layers on average and 6 at most.
- The faces are near their prediction: measured over predicted in red,
  green and blue is 1.07, 1.03, 0.84 on the man's cheek (0.81 in red
  and 1.20 in blue on the first print), 1.03, 1.02, 0.92 on the baby's
  face and 1.00, 0.94, 1.04 on the woman's cheek. The boxes were placed
  by eye on the plan.
- Fine detail is softened as much as before at the same sizes on the
  print, camera blur included, so the finer nozzle did not sharpen what
  the plastic blurs. A column standing 0.2 mm or more above its
  surroundings passes about twice the predicted green.
- Dark parts are still lighter than predicted, by 1.26 in green at
  1.8 to 2.2 mm and 1.6 above that.

The print changed three things at once (white held even, shade lifted,
the nozzle), so their shares cannot be told apart from it. The specks'
going fits the white being held even, and the unchanged softening says
the nozzle is not what made the faces read; that is my reading. The
side by side is `out/rearlit/print3/compare.jpg` (prediction left,
photo right), with crops in `crop-man.jpg`, `crop-baby.jpg` and
`crop-woman.jpg`.

## 2026-12-22: suggestions judged by the part of the picture each set prints

Until now the ranking of sets for the print's own filaments judged the
whole picture (or a cutout's subject), including the parts an object on a
level prints with filaments of its own, and the ranking for a level
judged its whole mask, including what a later level covers. Each set is
now judged by what it prints (`levels::printed_by`): a level's own by
that level where no later one lies over it, the print's by the ground
and the objects without filaments of their own, both within a cutout's
subject. `photogen suggest --leave-out MASK` does the same from the
command line.

Tried on one of the user's own photos (a person carrying a child carrier
on a hillside trail, 8160 x 6144; the subject, by BiRefNet lite's mask,
is 40% of the picture). The user's library: 26 owned filaments, the ten
of `calibration.json` by their charted optics and sixteen by library
values. Sets of four, as a flat print of 5 layers of 0.08 mm. These are
the ranking's scores, predictions from its 32-pixel sample, which run
lower than a plan's color error; nothing was printed.

| Judged | Best five sets | Scores |
|---|---|---|
| Whole picture (the old ranking for the ground) | Translucent Cyan, Yellow, Magenta and Cotton White; the same with Panchroma Yellow for Translucent Yellow; Translucent Yellow, Army Blue, Cotton White, Polysonic Grey; the first with Pastel Ice for Cotton White; Translucent Yellow, Cotton White, Panchroma Blue, Polysonic Grey | 2.5, 2.9, 3.1, 3.1, 3.1 |
| The subject (`--keep`) | Translucent Cyan, Yellow, Magenta and Cotton White; the same with Panchroma Yellow; three sets on Pastel Ice with Translucent Yellow, Translucent Magenta and one of Army Blue, Panchroma Black, Panchroma Blue | 3.5, 3.8, 4.0, 4.1, 4.1 |
| The ground (`--leave-out`) | Translucent Cyan, Yellow, Magenta and Cotton White; Army Dark Green, Cotton White, Panchroma Orange, Translucent Grey; Army Dark Green, Cotton White, Panchroma Yellow, Translucent Grey; Translucent Natural, Army Dark Green, Cotton White, Panchroma Orange; Translucent Natural, Translucent Yellow, Panchroma Black, Polysonic Grey | 1.7, 1.8, 1.8, 1.8, 1.9 |

- The second to fifth sets for the ground change. Judged with the
  subject, they held blues and greys for the subject's shirt and
  carrier; those four score 2.2, 2.1, 2.5 and 2.2 on the ground alone.
  Judged alone, the ground is offered greens, an orange and greys at 1.8
  to 1.9. The first of those scores 3.6 on the whole picture and 6.0 on
  the subject, which is why the old ranking never showed it.
- The first set is the same four in all three rankings, the charted
  translucent cyan, yellow and magenta with Cotton White, with a
  different base (cyan under the subject, magenta under the ground). By
  this ranking a second set for the subject brings nothing on this photo
  that those four do not: 3.5 on the subject and 1.7 on the ground
  account for the whole picture's 2.5. (Overturned the same day by the
  entry below: the ranking judged a picture shrunk to 32 pixels, which
  hides the subject's darks.)
- Ten of the 26 are charted. The sets with Pastel Ice, Army Blue,
  Translucent Grey and Translucent Natural are ranked from library
  values, which have misled before (2026-12-10, 2026-12-18).

Outputs are in `out/personal/pxl-0704/` (the mask and the three lists).

## 2026-12-22: the ranking judged a shrunken picture, and a level's set moves the ground

The same photo as the entry above, planned at 100 mm (250 x 188 px, flat,
5 layers of 0.08 mm, the subject a level 1 mm up, `calibration.json`).
Two things the user saw in the screen, both looked into. Every figure
here is a prediction; nothing was printed.

**The user's judgment.** The contrast on the subjects with the set
ranked first (translucent cyan, yellow and magenta with Cotton White) is
"unimpressive"; the set ranked third for the subject (Pastel Ice,
Translucent Yellow, Army Blue, Translucent Magenta) "looks better,
though not without flaws".

**What the planner says of each set** (`simulate`; lightness is of the
printable colors as seen, the two errors are mean color error against
the source by level):

| Filaments (base first) | Lightness | Black taken | Ground | Subject |
|---|---|---|---|---|
| Translucent Magenta, Cyan, Yellow, Cotton White, everywhere | 42-86 | 5.8% | 3.7 | 6.9 |
| The same on a Translucent Cyan base | 44-87 | 4.7% | 3.8 | 6.7 |
| The same on a Cotton White base | 57-93 | 5.8% | 7.3 | 10.9 |
| The same on Cotton White with 10 layers | 47-93 | 4.9% | 4.4 | 7.0 |
| Charcoal Black, Cotton White, Translucent Magenta, Yellow, everywhere | 10-86 | 4.7% | 3.8 | 6.3 |
| Charcoal Black, Cotton White, Translucent Cyan, Yellow, everywhere | 10-86 | 4.7% | 5.4 | 6.7 |
| Subject's own: Pastel Ice, Translucent Yellow, Army Blue, Translucent Magenta | 25-79 | 1.0% | 4.0 | 6.1 |
| Subject's own: Cotton White, Translucent Cyan, Charcoal Black, Translucent Magenta | 10-93 | 4.7% | 3.4 | 6.4 |
| Subject's own: Cotton White, Translucent Cyan, Charcoal Black, Panchroma Red | 24-93 | 3.5% | 3.5 | 6.6 |
| Subject's own: Cotton White, Charcoal Black, Translucent Magenta, Yellow | 10-93 | 4.7% | 3.4 | 7.0 |
| Subject's own: Cotton White, Translucent Cyan, Yellow, Charcoal Black | 10-93 | 4.7% | 3.4 | 7.0 |
| Subject's own: Cotton White, Translucent Cyan, Army Blue, Polysonic Red | 25-93 | 1.0% | 4.0 | 6.3 |

(The subject's own sets stand over a ground of the first row's four;
their lightness is the subject's set's.)

- The first set prints nothing dark. Five layers of translucent
  filament, 0.4 mm, absorb too little: its darkest stack is a purple of
  lightness 42, and ten layers reach only 47 on white. On the subject the
  print as a calibrated photo would show it spans L* 44 to 82 (1st to
  99th percentile, CIELAB), against 26 to 82 with Charcoal Black and 20
  to 75 with Army Blue (by its library values).
- The subject needs five filaments: a dark for glasses, straps and
  shadow, cyan and white for a pale blue shirt, magenta for its flowers
  and for skin, yellow for skin and a green cap. Each set of four gives
  one up. In the predicted pictures (`sets-as-seen.png`, my reading)
  the first row has brown glasses and an orange face; without yellow the
  cap turns pale blue and the face pink; without cyan the shirt turns
  gray. The user's choice keeps a dark, the cap's green and the skin, on
  a pale blue base, at the cost of a paler shirt. The mean error
  separates these by half a unit, so it does not say which loss matters.

**Why the ranking put the first set first.** It judged the picture
shrunk to 32 pixels on its long side, where glasses, straps and shadows
are averaged into what surrounds them. The ranking's score for three
sets on the subject, judged at larger sizes (a scratch program calling
`suggest`):

| Set | 32 px | 64 px | 128 px | 256 px |
|---|---|---|---|---|
| Translucent Cyan, Magenta, Yellow, Cotton White | 3.5 | 4.4 | 5.1 | 5.5 |
| Charcoal Black, Cotton White, Translucent Magenta, Yellow | 5.1 | 5.3 | 5.4 | 5.5 |
| Pastel Ice, Translucent Yellow, Army Blue, Translucent Magenta | 3.9 | 4.5 | 4.9 | 5.1 |

At a print's detail the three change places, and the user's eye and the
ranking agree. The ranking now reduces the picture to 256 pixels on its
long side, about what a print holds, and judges 1,024 pixels picked
evenly from it (`suggest::DETAIL_PX`). On this photo that gives 5.5, 5.6
and 5.2 for the three sets, within 0.1 of judging every pixel, and ranks
the 14,950 sets of four in 0.8 s, as before. Ranked again:

- The subject: all of the best eight hold a dark filament (Charcoal
  Black, Army Blue or Panchroma Black). First, at 4.9, Translucent Cyan,
  Charcoal Black, Panchroma Red on Cotton White, and Translucent Cyan,
  Army Blue, Polysonic Red on Cotton White; third, at 5.0, Translucent
  Cyan, Charcoal Black, Translucent Magenta on Cotton White, which is
  charted throughout and shares three filaments with the ground's set,
  so one toolhead changes at the pause. The user's choice is seventh at
  5.1. Differences of 0.1 are within what picking pixels changes.
- The ground: translucent cyan, yellow and magenta with Cotton White on
  a magenta base, 2.1, then sets at 2.3 to 2.4.
- The whole picture: the same four at 3.6, level with Translucent
  Yellow, Army Blue, Polysonic Grey on Cotton White.

This overturns the entry above where it says a second set brings nothing
on this photo: that was the 32-pixel ranking. The ground's best set and
the subject's are different sets.

**The ground changes when only the subject's set does.** Sets printed
together are planned against one black, that of the set with the darkest
plain tone (2026-12-17), and the ground's tones and colors are fitted as
seen against it. Compared with the first row of the table, by the top
five layers of each ground pixel clear of the subject's edge, and by the
ground as a calibrated photo would show it (CIELAB):

| Subject's own set | Black taken | Ground pixels planned differently | Ground's picture moves by |
|---|---|---|---|
| Translucent Cyan (base), Yellow, Cotton White, Magenta | 4.7% | 72% | 6.3 mean, 95% under 20.2 |
| Pastel Ice (base), Translucent Yellow, Army Blue, Translucent Magenta | 1.0% | 91% | 8.5 mean, 95% under 20.8 |
| The same with Army Blue as its base | 1.0% | 91% | 8.5 mean, 95% under 20.8 |

- Between the last two, whose black is the same, 0.1% of the ground's
  pixels differ. So it is the black taken that moves the ground, and a
  change of base moves it when it changes that black, which is what the
  user noticed.
- A change of black from 5.8% to 4.7% of reflectance re-plans 72% of the
  ground and moves its picture by 6.3: the same fragility next to black
  as on the amaryllis (2026-12-18). The ground's four have no neutral
  dark, so what is taken out of each channel decides how colored their
  darks are judged to be.
- Army Blue's 1.0% is the red channel of a saturated blue by library
  values, not a black; the open question of what to take for black with
  a saturated filament (optical model) applies between sets too.

Whether a set should be planned against the other sets' black at all is
the user's to decide; it is listed in the roadmap. Outputs are in
`out/personal/pxl-0704/` (a folder for each plan, `sets-as-seen.png`,
`sets-as-seen-2.png`, the new rankings, and the 32-pixel ones in
`ranking-at-32px/`).

## 2026-12-22: each filament set planned against its own black

The user agreed to it ("Agreed on the shared black change, I think").
`plan_sets` now plans each set against the least its own filaments
reflect where they lie, as that set would be planned alone; the picture
of the whole print, the errors and the lightness reported keep the one
black of the set with the darkest plain tone. All numbers are the
model's predictions; nothing is printed.

**The hillside photo** (as above: 100 mm, the subject on a level 1 mm
up, the print's set Translucent Magenta as base, Cyan, Yellow, Cotton
White), ground pixels compared by their top five layers clear of the
subject's edge:

| Subject's own set | Black for the picture | Ground error | Subject error | Ground pixels differing from the row above |
|---|---|---|---|---|
| Translucent Cyan (base), Yellow, Cotton White, Magenta | 4.7% | 3.5 | 6.7 | |
| Cotton White (base), Translucent Cyan, Charcoal Black, Translucent Magenta | 4.7% | 3.5 | 6.4 | 0.4% |
| Pastel Ice (base), Translucent Yellow, Army Blue, Translucent Magenta | 1.0% | 5.1 | 6.1 | 0.3% (from the first) |

- The ground is the same print under each: as a calibrated photo would
  show it, it moves by 0.1 on average (CIELAB) between them, where the
  shared black moved it by 6.3 and 8.5. The few pixels that differ were
  not looked at.
- The subject's plans are as they were (0.1% of its pixels differ from
  the plans made with the shared black): each of these sets was already
  the one whose black was shared, or had the same.
- The ground's error beside the Pastel Ice set is 5.1 where the shared
  black gave 4.0: the error is judged against the picture's black, 1.0%
  from Army Blue's library values, and the ground is no longer planned
  for it. Against a 4.7% black it is 3.5, as it was 3.4 and 3.8.

**The amaryllis** (80 mm wide, the flower 0.8 mm up, the print's set
Translucent Cyan as base, Translucent Yellow, Charcoal Black, Cotton
White, today's `calibration.json`), where the print's set holds the
black and the flower's is planned against its own for the first time:

| The flower's filaments | Flower, shared black | Flower, its own black |
|---|---|---|
| Panchroma Yellow (slab), Red, Orange, Charcoal Black | 6.6 | 6.7 |
| Panchroma Orange (slab), Translucent Magenta, Translucent Yellow, Cotton White | 6.1 | 6.1 |
| Cotton White (slab), Translucent Magenta, Panchroma Orange, Charcoal Black | 8.5 | 8.6 |

The ground is 7.3 in all six. The "shared black" column is the build
of 2026-12-20. Outputs: `out/personal/pxl-0704/n-*` and `out/own-black/`.

## 2026-12-23: picking by clicking tried by the user; clicks answered in turn, a brush, and masks taken up again

**The user's report**, from picking subjects with a mouse on their own
photos, the example a child in a pushchair to be picked without the
pushchair, whose colors would spoil the set:

- The model does worse as points are added, on the object or off it. In
  the end it stops adding parts that lie almost under a point on the
  object. A few points give a surer mask with a smooth edge; many, each
  plain to the person clicking, give ragged edges and loose pieces
  inside, or leave out what was clicked.
- The blue tint does not say which pixels the mask will hold: it tints
  in part what does not make it into the mask, and cannot be seen on a
  blue subject.
- Once a mask is used there is no going back to change what was clicked,
  and no way to touch up what it misses.

**Why many clicks did worse.** Every change to the clicks was asked of
MobileSAM afresh: all the clicks at once, with no mask to start from.
The model takes a mask with its clicks and is made to be given its own
last answer with each further click, which it then corrects. Tried with a
scratch script through ONNX Runtime on the pinned files, sixteen clicks,
nine on the object and seven off it, added one at a time; the model's
256-pixel mask cut at zero, its loose pieces and holes counted, and the
length of its edge over that of the same mask opened and closed by two
cells:

| Photo | Asked about | Confidence | Pieces | Holes | Edge over smoothed |
|---|---|---|---|---|---|
| The user's (1080 x 1920) | all at once | 0.80 | 9 | 49 | 2.17 |
| | in turn, from the mask before | 0.99 | 1 | 0 | 1.07 |
| The frog | all at once | 0.95 | 7 | 45 | 1.79 |
| | in turn, from the mask before | 1.00 | 2 | 0 | 1.02 |

- At once, on the user's photo, confidence is highest at four to eight
  clicks (0.93) and falls after them, to between 0.76 and 0.80 from the
  twelfth; the holes grow from 6 at four clicks to 49 at sixteen. In turn it rises from the third click
  (0.93) to 0.99, and from the ninth the mask is one or two pieces with
  no hole. The same clicks in another order end the same in turn (8.7%
  of the photo, one piece).
- Keeping the most confident of the model's four guesses at each step,
  in place of its single answer, ends no better (0.99, one piece).
- By the tool itself (tract, `photogen object` with the same points, the
  nine on the object first): confidence 0.99 in turn against 0.80 at
  once on the user's photo, 1.00 against 0.95 on the frog; the masks it
  writes, cut at one half at 256 pixels, are one piece with no hole in
  turn, against two pieces with 11 holes and one piece with 8.
- Sixteen clicks in turn take 2.4 to 2.6 s from the command line, the
  model prepared once for each number of points. On the disc of the
  model tests eight clicks give the disc both ways (13.0% of the photo,
  confidence 1.00 in turn and 0.97 at once).
- Not tried: a box dragged round the object as a prompt; more than
  sixteen clicks; other photos; other click models.

**Built.**

- Clicks are answered in turn, each with the mask in use of the answer
  before (`Objects::answer_after`, `answer_in_turn`), in the screen, the
  browser's worker and `photogen object` (`--at-once` for the old way,
  which is what the reference helper does). The screen keeps up to 32
  answers, so Undo shows the answer before without asking.
- What the mask would keep is drawn as it will be: the model's mask
  enlarged as "Use" enlarges it and cut at one half, the rest of the
  photo dimmed, a white line with a black one outside it along the edge.
- A brush paints parts of the photo into the mask or out of it, over
  whatever the model answers (`SubjectMask::paint`), undone with the
  clicks.
- What a mask was picked with is kept beside it: "Pick…" for the
  subject and "Pick again…" for a level open the view as it was left.
  "Touch up…" opens any mask to be added to by clicks or mended with the
  brush; for a level it takes the place of "Add a part…".

**Seen** in the screenshot harness (`mending`) on the user's photo, the
desktop's own host and model: the sixteen clicks each answered 0.16 to
0.22 s after it, confidence 0.90 at the second and 0.99 at the last,
8.7% of the photo, the child without the pushchair; drags with the left
and the right button through the pointer made strokes painting in and
out; the mask used opened again with its clicks, stroke and answer, the
model asked nothing; touched up, a stroke took part of it out. Not seen:
any of it by hand, or in a browser, where the worker's program was built
but not run.

Outputs: `out/pick-in-turn/` (the frog's masks and the trial's
pictures); those of the user's photo are kept out of the repository.

## 2026-12-23: the reworked picking tried by the user

**The user's judgment**, after trying the picking of the entry above by
hand on the desktop: "much improved". The model's uncertainty is gone, so
clicks on the object and off it work as expected; the dimming is better;
the white outline is unambiguous; and the brush works well for touch-ups.

Not said, so not known: whether Shift-drag, taking a picked mask up again
("Pick…") and "Touch up…" were tried. Nothing of it has been tried in a
browser.

## 2026-12-23: a print keeps what it was planned from in its 3MF, and opens again

**The user's report:** after a print that deserves a closer look, the
exact settings it was made with have to be recalled, which loses some of
them. They asked whether projects could be saved and loaded, and whether
the exported 3MF, being an archive, could hold a snapshot to point at;
and suggested the 3MF could be the project's own file, with any 3MF not
exported here refused.

**What is built.** Every exported 3MF holds, in a `photogen/` folder
beside the model: the description of what was planned (`print.json`, which
was only written beside the file before, and not at all by the browser
page), and the project: `project.json` (the settings as the plan was
given them, each filament with the color, TD and measured optics it then
had, the print's name and whether it was framed), the photo as the file
it was opened from, the depth map, subject mask and shading map as PNGs,
and the levels as a levels file. The app opens such a file wherever it
opens a photo, `photogen compare` and `sheet` read the description from
it, and `photogen project` says what it holds and unpacks it.

**Measured** (the frog photo, 5221 x 3480 px, an 11.6 MB JPEG; Charcoal
Black, Cotton White, Translucent Yellow, Translucent Cyan with
`calibration.json`; this desktop):

| Print | 3MF | Of which |
|---|---|---|
| `simulate`, 180 mm, the defaults, no maps | 15.1 MB | the photo 11.6 MB |
| The app, 100 mm, cropped, with the depth map and the subject on a level | 27.4 MB | the photo 11.6 MB, the depth map 13.6 MB (16-bit, at the photo's size), the model 1.8 MB, the level's mask in its levels file 0.08 MB, the subject mask 0.17 MB, the description 0.02 MB |

- **Slicers.** The 180 mm file, asked of each slicer headless with
  `--info`: Snapmaker Orca, OrcaSlicer and Bambu Studio each read it as a
  manifold solid of 180 x 120 x 1.4 mm in 38,859 parts, as before the
  folder was added. (Snapmaker Orca and Bambu Studio print "Unable to
  create exclude triangles"; they print it for a file exported before
  this change too.) Not tried: opening it in a slicer's window, and
  whether a project saved from the slicer keeps the folder.
- **Opened again.** Through the screenshot harness with the desktop's
  own host: the second print of the table exported, then a second screen
  started with that 3MF and nothing else. It planned again 1.9 s after
  starting, and exported the same file, byte for byte; the photo kept is
  the photo's own file, byte for byte. In the stand-in test the job
  planned after opening equals the job exported: settings, filaments,
  picture and maps.
- **From the command line.** `photogen project` on the 180 mm file names
  the photo, the size, and the four filaments with their TDs and
  "measured optics"; `--out` wrote `photo.jpg`, identical to the photo,
  with `settings.json` and `filaments.json`. In the end-to-end tests
  `compare --print NAME.3mf` gives the report `--print NAME.print.json`
  gives, and a sheet laid out from two 3MFs has the description of the
  sheet laid out from their `.print.json` files.

**A change that goes with it.** The screen now keeps a shading map in the
16-bit values a PNG of it holds, as it already kept depth maps and masks
as their files would read: the map is shrunk to 768 pixels when opened,
and without this the map kept in the file would differ from the map
planned with in the last digits. No plan with a shading map was compared
before and after.

**Not done or not checked.** Nothing was tried by hand or in a browser
(the page is built with it, not run). A print opened again is planned
with the library's values as they are now; the kept values are compared
and the differences said, not planned with. `simulate` cannot plan a
3MF again. Nothing is kept of work that has no plan to export, nor of
the clicks and strokes a mask was picked with. Which build planned a
print is not recorded beyond the version number, which has not changed
since the project began.

Outputs: `out/project/` (the 180 mm file, unpacked) and
`out/app/project/` (the two exports and the picture of the second
screen).

## 2026-12-23: an export that leaves its pictures out, and comes back from them

**The user's decision**, on the entry above: an export may leave out what
it keeps of the print's making, but keeps it unless asked; the settings
should always be in the file, for looking into a print later, and ideally
enough to put the project together again if the original files are at
hand separately.

**What is built.** "Photo in the file" in the screen's toolbar (ticked
unless unticked, and remembered) and `simulate --export
--without-pictures` leave the photo, the depth map and the shading map
out of the 3MF. The file still holds what was planned, every setting,
each filament's values, the subject mask and the levels with their
masks, and names each picture left out by its file's name, its size in
pixels and a SHA-256 (of the photo's file; of a map's values). A picture
is taken back only if it is the very one: the desktop looks for each
beside the 3MF, the screen otherwise waits for the photo to be opened and
says of each map opened afterwards whether it is the print's, and
`photogen project --pictures DIR` does the same from the command line.

**Measured** (the print of the entry above: the frog at 100 mm, cropped,
with its depth map and the subject on a level; the screenshot harness
with the desktop's own host):

| Export | 3MF |
|---|---|
| With its pictures | 27.4 MB |
| Without them | 2.1 MB: the model 1.8 MB, the level's mask in its levels file 0.08 MB, the subject mask 0.17 MB, the description 0.02 MB, `project.json` under 0.01 MB |

- The file without pictures names the photo (5221 x 3480 px) and the
  depth map `frog-depth.png` (5221 x 3480 px).
- A screen started with that file alone, in a folder that also held the
  photo and the depth map under their names, planned the print and
  exported the first file, the one with its pictures, byte for byte.
- In the stand-in test, with nothing beside the file: the screen waits
  and asks for the photo by name; another photo is opened by itself with
  a note; the very photo, under another name, brings the print back
  without its maps; another depth map is said not to be the print's; the
  very depth map and shading map (the latter from its larger original)
  are known, and the job then planned equals the job exported.
- A project written an hour earlier, before pictures could be left out
  (its layout's first version), still opens: a test reads one.

**Not checked.** Nothing by hand or in a browser, where nothing can be
looked for beside the file. Whether a depth map made again by the model
comes out value for value as the one a print was planned with, and so is
known as it, was not tried. Of the slicers only Snapmaker Orca was asked
to read the two files of the table (headless, `--info`): each is the
same manifold solid of 100 x 74.8 x 3.24 mm in 20,738 parts.

Outputs: `out/app/project/` (the exports, `beside/lean.3mf` among them,
and the picture of the export's window).

## 2026-12-23: the screen reviewed by the user, and audited

**The user's judgment of the screen as it is** (data, in their words
where quoted):

- Parameters and panels: "labels and controls are all sized differently,
  controls are frequently piled next to each other, and panels don't have
  proper headers".
- Scrolling "is strange and scrolls to hide the header"; scroll points
  should be chosen deliberately.
- Look and feel: some of it is egui's limits, but a few components of our
  own could tidy it. Blender is their reference for showing this much
  function.
- Levels "is functional, but renders very strangely" and "might deserve a
  panel of its own".
- Tooltips and option wording: "strangely worded descriptions, hedging,
  and quasi-passive voice with strange word and sentence ordering"; "very
  LLM-coded". That every option has a useful description is "excellent".
- The automatic split of the two views is "useful and a good default"
  but should be resizable. A new user "might never think to check the
  drop-down to find the 3D view", which is "extremely useful
  functionality that's easy to miss"; a selector on each view might help.

**The audit** (counts from the code at commit `e1a7a81`; what is seen,
from the screenshot harness's pictures in `out/app/`):

- No theme is set: fonts, spacing and colors are egui's defaults.
- The left column's three panels each hold their heading inside their
  scroll area.
- Six grids on the main screen (maps, cutout, library, filament list,
  settings, color error) each size their own label column.
- 89 buttons, 26 of them small; 218 tooltips; 9 floating windows; 12
  pictures in each view's drop-down, 3D the last.
- `project-opened.png` (1600 x 1000, the frog with a depth map, a subject
  mask and one level): the Image panel takes 45% of the column, the most it may; the
  Filaments panel shows one row of its list; Settings ends at "Order",
  with Smoothness, Smallest region and the texture rows out of view; the
  levels list is not in view at all.
- `own-levels.png` (1600 x 1600): one level takes three wrapped lines
  and its own filaments a window over the picture.
- The app's tests drive the screen by events and state; the screenshot
  harness finds controls by label in 4 places. Rewording is not caught by
  a test.

The plan made from both is
[features/ui-design.md](features/ui-design.md). Nothing was built.

## 2026-12-23: the screen's design pass, stage 0: components, a theme and a new frame

**The user's choices** on the plan of the entry above: stacked panels
("exactly what I had in mind"), worth extra effort to make them look
good, with other toolkits as points of reference; Levels in the right
dock as an experiment ("I could see that working best either way"); the
chosen filaments first in tool order ("a great suggestion"); Inter, if
its licence is compatible; the wording rules as a starting point, with a
review pass on the labels later.

**Inter's licence.** Inter 4.1 is under the SIL Open Font License 1.1,
with no reserved font name (its `LICENSE.txt`, read from the project's
repository). The licence allows bundling and redistributing the font
with any software, asks that its copyright notice and licence go with it,
and forbids only selling the font by itself. The packaging already
accepts OFL-1.1 (`crates/photogen-app/about.toml`), since egui's built-in
emoji font is under it. Two weights are bundled, Regular and SemiBold,
411,640 and 419,744 bytes.

**Built** (commits `7d4e9be`, `98cdb5f`, `92f4643` and the one this entry
is in):

- `ui/`: thirteen modules of shared components. `tests/kit.rs` draws them
  on a page of their own and checks, among other things, that a panel's
  heading keeps its place while 60 rows scroll under it, that every
  number field of a column starts at the same x and is the same width,
  that a field dragged a third of its width moves a third of its range,
  and that a dragged divider is remembered. The page's picture is
  `out/ui/kit.png`.
- The frame (`app/shell.rs`): Image, Filaments and Settings as stacked
  panels that fold, Image as tall as its rows, the edge between
  Filaments and Settings draggable; Levels and Statistics as tabs in a
  dock at the right, opened by a level being made. The cutout's controls
  moved from the Image panel to a section at the foot of Settings.
- `app.rs` went from 4,324 lines to 3,112 by a move of code alone into
  `app/chrome.rs`, `image.rs`, `settings.rs`, `statistics.rs`, `views.rs`
  and `filaments.rs` (an agent's work; the lines removed equal the lines
  added).
- The gallery: 12 surfaces at 1024 x 700, 1280 x 800 and 1600 x 1000, 36
  pictures in 26 s.

**Seen** in the gallery, before (`out/ui/before/`) and after
(`out/ui/gallery/`), the frog with a depth map, a subject mask and one
level at 1600 x 1000 (`maps-level.png`):

| | Before | After |
|---|---|---|
| Image panel | 45% of the column, its levels below the fold | 5 rows, all in view |
| Filament list rows in view | 1 | 6 |
| Settings rows in view | 11, to "Order" | 13, to "Texture height" |
| Levels | not in view | in the dock, all of it in view |

At 1280 x 800 with the dock open the two views have 340 points between
the column and the dock, and the old strip above them wraps.

**Checks.** `just check`: 479 tests pass, 25 more ignored; clippy clean;
the browser builds made. Adding `egui_extras` 0.38.1 (MIT or Apache-2.0,
with `enum-map` 3.1.0, the same) moved egui, epaint, emath and ecolor in
the lock file from 0.38.0 to 0.38.1.

**Not checked.** Nothing by hand or in a browser. `cargo about` is not
installed on this machine, so the notices were not regenerated to see
Inter's paragraph and the licence's text in them. The rows inside the
panels, the views' strip, the windows and all the wording are as they
were.

## 2026-12-23: the screen's design pass, stages 1 and 2: every panel, view and window rebuilt, and one voice

**Built**, on the foundation of the entry above, by eight agents working
in parallel in worktrees of their own, each on files of its own, and a
ninth after them on the wording alone (their commits are merged into the
branch in that order):

| Part | What it is now | Commit |
|---|---|---|
| Filaments panel | The library and calibration as file rows; one table, the chosen filaments first in tool order | `9149b8a` |
| Toolbar, status bar, Export window | Commands only, Export's options in a menu; plan state, headline and messages in fixed places; the window in sections | `ad1b67b` |
| Levels | One row per level, dragged to reorder; the selected level's details, actions and filaments under the list | `6bfcd17` |
| Views | A header on each with buttons for Source, Print, 3D, Layers, Error and More; a divider that is dragged; maximize | `f577619` |
| Image and Settings | Four file rows; settings in folding sections, every one a property row | `30b2297` |
| Set-up guide, Printer, "Fetch a model?", picking | The shared window frame; the picking view's strip in the look of the views' headers | `182ae7d` |
| Statistics | Labelled values in folding sections; `Report.facts` carries the numbers | `3357e08` |
| Filament windows | Suggestions, library, update values and the filament form on the shared frame, their lists as tables | `d980245` |
| Wording | About 380 strings brought to one glossary and one set of forms | `a03d46c` |

**Counted** in `crates/photogen-app/src/app.rs` and `app/`, before
(commit `e1a7a81`) and after:

| | Before | After |
|---|---|---|
| Hand-built grids | 14 | 0 |
| Radio buttons | 17 | 0 |
| Small buttons | 26 | 0 |
| Colored labels | 29 | 0 |
| Sliders | not counted | 0 |
| Floating windows on the shared frame | 0 of 9 | 8 of 8 (a level's filaments are in the dock) |
| Notices | 0 | 107 |
| Hover texts | 218 | 175 |
| Lines of `app.rs` | 4,324 | 3,012 |

**Seen** in the gallery (`out/ui/before/` and `out/ui/gallery/`): on the
frog with a depth map, a subject mask and one level at 1600 x 1000, the
new screen shows the four chosen filaments and five more, the whole
Levels panel, and the Print, Layers and Color sections of the settings,
where the old one showed one filament row, none of the levels and 11
rows of settings. The agents and the lead looked at each part's pictures
at 1024 x 700, 1280 x 800 and 1600 x 1000.

**A fault found on the way.** The new number field pulled a value from
outside its range into the range by showing it (egui's drag value does
by default), so a settings file with a 400 mm width would have been
changed by opening the Settings panel. A test now draws every setting in
every mode with values beyond the fields' ranges and checks that none
changes; the field leaves such a value alone until it is moved.

**Wording.** Each agent reworded what it rebuilt by the rules of the
plan; the last pass fixed one word per thing and one form per pattern
(the glossary in [features/ui-design.md](features/ui-design.md)) and
reworded the messages nobody had. Its choices that the user may want to
look at first: "photo" for the picture opened, "picture" for what a view
shows; a level's filaments are "Shared" or "Separate" (were "The
print's" and "Its own"); "pick" only for clicking an object, "choose"
for files and values; "Preparing the photo" (was "Seeing the photo").
Every string as it now reads, by where it appears, is in
`out/ui/wording/review.md`, with the changes in `out/ui/wording/changes.md`
and each part's before-and-after table beside them (not in the
repository). The sentences the command line shares (`Report::lines()`,
the core's warnings) were left as they are.

**Checks.** `just check`: 514 tests pass, 33 more ignored (171 unit
tests in the app, 7 of the components' page); clippy clean; the browser
builds made. The gallery: 36 pictures. Each part has a picture test of
its own for states the gallery lacks.

**Not checked.** Nothing by hand, with a real mouse, or in a browser.
Hover texts were not looked at in pictures. Not drawn in any picture: a
TD1S meter plugged in, an export with a sheet of filament changes, a
read-only library, suggestions for a level, the set-up guide's "by hand"
path. The user has read none of the new wording. Helpers copied between
parts (the views' strip, the "measured" dot, a rimmed swatch, a window's
foot and where it opens) are not yet shared.

Outputs: `out/ui/gallery/`, `out/ui/before/`, `out/ui/kit.png`,
`out/ui/wording/`.
