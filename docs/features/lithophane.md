# Rear-lit prints

Planning a print that is looked at with a light behind it, as a lithophane
is, with color from the same layered filaments.

**Status:** begun. The model says what any stack passes and turns back,
and `photogen backlit` writes a chart for measuring that on a light panel.
Two charts are printed and photographed 17 mm off the LEDs in five
exposures each, and read by a scratch script
([findings](../findings.md), 2026-12-19): white, and translucent cyan,
yellow, magenta and grey on thin white, pass within a factor of about 1.1
of what front-lit optics predict (the middle miss), thick white within
about 1.2 in red and green and well under in blue. A third chart, of
thick stacks in wide wells, shows that the narrow wells lose light to
their walls and that thick stacks pass more green than predicted
(2026-12-20). Opaque colors on thick
white, from two older step cards, are predicted poorly. `photogen rearlit`
plans a picture by the light its columns pass and writes it as an insert
for the jig. One such print is made and photographed lit (the frog,
[findings](../findings.md), 2026-12-20): the user judges it "quite good
in person", brighter in color than front-lit prints; with the light's
fall-off taken out it is within 2.3 of its prediction in the mean over
about 1 mm, with tall columns passing more than predicted. It took about
5 hours 15 minutes to print. `photogen backlit-read` reads a photo of the
chart and `photogen fit --backlit` fits optics to front-lit and backlit
readings together; fitted so, both charts are within a typical 1.07 to
1.11 of the model, and Translucent Grey has optics. The joint optics
predict the printed frog worse than the present ones (2.8 against 2.3),
so they are not the ones in `calibration.json`. `backlit --thick` writes
a chart of thick stacks in wells twice as wide, to measure them clear of
the walls; it is not printed. The planning screen offers rear-lit prints
as a third mode, planning through the same run as the command line (seen
through the screenshot harness; untried by hand). Cards in the jig are
not read.
**Code:** `optics.rs` (`Passage`), `backlit.rs` (the charts),
`backlit_capture.rs` (reading a chart's photo), `calibration.rs` (the fit),
`rearlit.rs` (the model, the columns and the plan), `rearlit_job.rs` (one
run from an image and settings to a print, for every front end),
`tools/develop_backlit.py`, CLI `backlit`, `backlit-read`, `fit --backlit`, `fit --held`
and `rearlit`, and the screen's "Rear-lit" mode (`job::Mode::RearLit`).

## Idea

Export writes any stack of filaments per pixel, heights included, so a
rear-lit print needs no new geometry. What it needs is a planner that
chooses stacks by the light they pass, where today's chooses them by the
light they reflect.

- **What is seen.** Light from the panel passes through the stack; some of
  what the stack turns back is returned by the panel and tries again; and
  room light reflects off the front. Per channel:
  `seen = panel × T / (1 - R_back × R_panel) + room × R_front`.
  `T` and both reflectances come from the same `k` and `s` the model
  already holds, and layers compose exactly as they do now.
- **Tone comes from thickness.** One layer of Charcoal Black passes under
  1% of the light, so black cannot make mid-tones. White passes 66% at
  0.1 mm and 1.6% at 3.2 mm, a range of 40 to 1. That is relief mode's
  machinery (a height per pixel on a ramp of filaments), judged in
  transmitted color and allowed more than its 20 layers.
- **Color comes from thin translucent layers**, which pass most of the
  light in two channels and little in the third (sixteen layers of
  Translucent Yellow: 45% of the light, almost none of the blue).
- **The light is a setting of the plan**: the panel's color, how much of
  the print's own reflection it returns, and how bright the room is beside
  it. A print meant to look right lit and unlit is planned for both at
  once.

## Dependencies

- A light panel. The user has a set: 48 x 144 mm each, stackable, LEDs
  that need about 5 mm of distance to blend behind a base of the usual
  thickness, and a fairly cool white that has not been measured.
- The optical model and calibration, whose `k` and `s` this reuses. They
  were fitted from front-lit photos only, so every transmission figure is
  an extrapolation until a backlit photo checks it.
- Relief mode's ramps, regions and heights.
- The TD1S, which measures transmission through a filament directly and
  gives a second check on the optics.

## Photographing a print on the panel

A front-lit chart is read against the white paper around it. A backlit one
has no paper, a range of brightness a thousand times wider, and a light
that the print itself changes. What the photo needs:

- **Cover every LED the print does not.** A bare LED beside the chart is
  hundreds of times brighter than a thick patch, and its glare in the lens
  lands on the dark patches. An opaque black card with a window the size of
  the chart, in a dark room, removes it. The chart's black-backed patches
  pass nothing, so whatever they read is the glare that is left: they are
  the zero.
- **Even the light out with distance.** The model takes the light as
  diffuse and the same everywhere. The user finds a sheet of paper does
  not blend the LEDs and distance does. At 5 mm it is not enough for a
  chart: the LEDs are 12 mm apart, and identical wells differ by 4 to 1.
  At 17 mm the chart's reference wells still differ 1.6 to 1 across the
  plate, smoothly: a surface fitted through them predicts each within 3%.
- **Hide the LEDs themselves.** Thin clear filament shows them as points,
  at 17 mm as at 5 mm: wells of cyan or yellow alone under about 0.5 mm
  vary by 20 to 170% within themselves and cannot be read. A sheet of
  paper in a slot part-way up the gap makes them a glow: thin wells of
  magenta and grey alone then vary 11 to 27%. The paper costs evenness
  elsewhere: its own mottle shows (16% within a reference well against
  4% without it) and each reference well is predicted from the others
  within 6% against 3%. A rear-lit print stands on white, which hides
  the LEDs, so the paper matters only for fitting a filament's own
  optics.
- **Photograph a plain white card in the print's place**, with nothing
  else moved. A print gathers light from every direction behind it, so
  the bare LEDs as the camera sees them through an empty window are not
  the light a patch receives; a card of one stack everywhere shows that
  light, and stands in for the paper. Dividing by it takes out the
  panel's unevenness and its color patch by patch. What the card itself
  passes is one unknown scale for the fit, as each photo's exposure is
  now.
- **Bracket by shutter time only.** The bare light and a patch passing
  0.1% do not fit in one exposure. Aperture and ISO stay fixed, the shutter
  time steps (say 1/200 s, 1/13 s, 1 s), and the raw files are joined by
  their known ratio.
- **Mind flicker and warm-up.** Dimmed LEDs flicker; exposures shorter
  than about 1/50 s can catch part of a cycle, and an electronic shutter
  shows bands. Use the mechanical shutter, the panel at full brightness if
  that stops the flicker, and let it warm up, since LEDs shift in
  brightness and color as they heat. Take the white card's frame right
  before or after.
- **Measure what the panel returns.** A white stack sends most of the light
  back toward the panel, and a reflective panel returns it: predicted for
  0.4 mm of Cotton White over a panel returning 80%, 2.1 times the light of
  the same stack over a black one, against 1.1 times for cyan. The
  white card's frame cannot show this. A photo of the panel switched off,
  with white paper lying on part of it under the usual ring light, gives
  its reflectance.
  With a 5 mm gap the returned light also spreads sideways, so a patch's
  boost depends on its neighbors; the fit needs a term for it, or the chart
  needs patches of one kind repeated in different surroundings.
- **Square on, from a distance**, as now: what a stack passes changes with
  the angle it is seen from.
- **Keep the room light out**, or add it on purpose in a second photo to
  check the front-lit term.

**The jig.** The user's, printed in Charcoal Black: it
holds two stacked panels and a 144.5 x 96.5 x 2.8 mm insert about 17 mm
off the LEDs, in slots that cover 3 mm of the insert's edges. Two inserts
have windows for the printed cards (about 76 x 68 and 112 x 74 mm, 2.8 mm
thick). It mounts under the usual ring light, which is on for the photo
of the panel switched off and off for every backlit photo. A later chart
or trial print is an insert itself, with a black border wider than the
slots.

The front-lit reader cannot read a card in the jig: it takes its white
balance, exposure, lighting and the card's corners from white paper around
the card. The backlit reader is to be written for the jig: a lit card in a
black surround, its corners from a ring-lit frame, scaled by the white
card's frame.

The cards leave a gap in their windows, which the user covers with tape.
Opaque tape on the LED side keeps the card's face clear; lit from behind
the taped edge is dark either way, so the card's corners come from one
more frame with the ring light on and the panel off, the camera unmoved:
a white-edged card against the black jig.

Of the four printed cards three have a white edge. The step chart of
Translucent Cyan and Translucent Yellow was printed on black and passes
nothing: it serves as a reading of stray light. Those two filaments are
read from behind only in the 112 x 74 mm card's mixes until a chart is
printed for the purpose.

The panels draw about 2.3 W at full brightness (the user's measurement),
over an area large enough that heat is not expected to matter for a
photo. Prints meant to stay lit get ventilation holes in their holder.

## The backlit chart

`photogen backlit --filaments BLACK,WHITE,A,B` writes a chart that is
itself an insert for the jig: a black plate 144.4 x 96.4 x 2.76 mm with a
border the slots can cover and 104 wells of 8 mm, 13 by 8, between black
walls 1.6 mm wide. Each well holds one stack from the bed up and nothing
above it, so lit from behind, bed side to the light, it shows what that
stack alone passes; the walls keep one well's light out of the next. Its
description (`.json` beside the `.3mf`) says what is in each well, and
the command lists each with what it is predicted to pass.

For black, white and two colors the wells hold:

- white and each color alone at nine thicknesses from 0.2 mm (the first
  layer) to the whole 2.76 mm;
- black alone, as the zero, and one and two layers of it on thin white;
- each color at 1, 2, 4, 8 and 16 layers on 0.36 mm of white, and four
  layers of it on white of four thicknesses up to 2.12 mm, as a rear-lit
  print would carry color on tone;
- each color under white as well as on it, which pass nearly the same
  light and send different light back to the panel;
- the two colors over thin white in both orders and five proportions;
- 38 wells of 0.52 mm white spread through the grid, which show how the
  light varies across the chart and stand in for a plain white card.

More than two colors do not fit one chart; black and white go on each.
The first layer is thicker than the rest, so a stack cannot be turned
over exactly on the chart.

Thick white spreads light sideways into the wells' black walls: a
quarter to half way out, a well of 1.48 mm of white is at 97% of its
middle and one of 2.76 mm at 89%, falling to about 70% further out, where
thin wells and clear filaments stay level. The middle of a thick white
well therefore reads somewhat low, by an amount not measured.

`photogen backlit --thick` writes a second chart on the same plate for
the stacks the first measures worst: 28 wells 16 mm wide, 7 by 4, 11 of
them the reference, the rest holding only stacks of 1 mm and more (white
alone to the plate's thickness, each color on the 0.52 mm base and on
thick white, both colors together, and the plate itself for the stray
light). A 16 mm well's middle is 8 mm from any wall, where an 8 mm
well's middle half is 2 mm from one ([findings](../findings.md),
2026-12-20).

The existing step charts can be photographed this way at once. Their
white-backed rows are 2.6 mm thick and predicted to pass 0 to 11% per
channel (the bare white 4.5%, 2.5% and 0.8% in red, green and blue), which
tests the extrapolation in thick, warm white. They do not cover the thin
stacks a rear-lit print would be made of; the backlit chart does.

## Reading the chart and fitting to it

1. **Join the exposures.** `uv run tools/develop_backlit.py OUT.png
   RAW...` develops photos that differ only in shutter time with no tone
   curve and takes each pixel from the longest exposure that does not
   cut it off, scaled by the measured ratio to the shortest. A pixel cut
   off even in the shortest is written as white.
2. **Read.** `photogen backlit-read OUT.png --chart CHART.json
   --filaments` (the chart's, in the order `backlit` was given them)
   finds the lit squares in the photo, matches them to the chart's
   wells and fits where the chart lies from all of them: a black plate
   in a black jig shows no corners. The chart must be the right way up.
   Each well's middle half is averaged. What the well of black alone
   reads is taken off every well as stray light, and each well is then
   divided by a smooth surface through the 38 reference wells, so a
   reading is a share of what thin white would show in that well's
   place. The command says how well the references agree, compares
   every well with the filaments' present optics, and writes
   `reading.json` and `wells.png` (where each well was read). `--core`
   sets the share of each well's width that is read; a thick well that
   reads the same at 0.5 and 0.25 is level in its middle, clear of the
   walls' shade.
3. **Fit.** `photogen fit READING... --backlit READING...` fits one set
   of optics to front-lit patches and backlit wells together. A well
   counts by the logarithm of fitted over measured light, a factor of e
   as much as 0.1 of reflectance on a front-lit patch, with 0.5% of a
   reference well added to both sides so that near-black wells do not
   lead. Wells cut off at white, or uneven by more than a quarter (an
   LED showing through), are left out. `--panel-return` says what share
   of the light a well turns back the panel returns; it is given, not
   fitted, and is 0 unless said. `photogen fit --held FILE --backlit
   READING...` instead holds the absorption and scattering in FILE and
   fits only how unevenly each filament absorbs each channel (its
   split), which is what wells a couple of millimetres thick show. Give
   it the chart of wide wells alone: thin wells say nothing about a
   split, and the narrow charts' thick wells lose light to their walls. A filament no front-lit chart shows
   keeps about the balance of absorption to scattering its library
   values give it, since what a stack passes says little about what it
   turns back.

## Planning a print

`photogen rearlit PHOTO --filaments WHITE,A,B,C` plans a picture and
writes a 3MF with pictures of it lit, unlit, its heights, and the source
beside the lit prediction.

- **Columns.** Every pixel starts with a base of the first filament, the
  white (0.52 mm unless `--base-mm` says otherwise), enough to hide the
  lamps. Above it come more white and then each other filament as one
  slab, in the order given, to at most the holder's slot (2.76 mm in
  2.8). The print lies bed side to the light, so the white diffuses the
  light before the colors and the colors face the viewer.
- **Color.** A column shows what it passes over what the bare base
  passes, which is taken for white; the light's own color drops out.
  Every way of sharing the free layers among the filaments is tried
  (about 36,000 for four filaments) and those of one color are merged to
  the lowest.
- **Tone.** The picture is exposed so its lightest tone is the bare base;
  if its darkest then falls below the darkest column, its range is drawn
  in to fit.
- **Choice.** Each pixel takes the column nearest its color, a layer of
  height counted as 0.1 of color difference (`--height-cost`), so tone
  comes from thin color before thick white, which blurs and whose blue
  the model overstates. Each pixel then chooses again, drawn toward
  the white that the columns within 2 mm hold (the middle value of
  their layers of the carrier), a layer more or fewer counted as 1 of
  color difference (`--even-carrier`): one tone can be made of thick
  white or of thin white under more color, and the two side by side
  print as specks. A pixel is then held to its neighbours' layers
  (`--smoothness`).
- **Clean-up.** No region of one filament in a layer, and no pit, is
  left smaller than 1 mm² (`--min-region`). Each pixel of a small region
  takes the whole column of a pixel beside the region, the one nearest
  the color the pixel should show; what that leaves is settled a layer
  at a time, a pixel given to the air losing what stood above it, so
  columns stay solid. On the frog, with white left uneven, this takes
  46,410 regions to 6,525 and the predicted mean error from 1.0 to 1.7
  ([findings](../findings.md), 2026-12-19); with white held even the
  frog is 3,675 regions at 1.8 (2026-12-21).
- **Frame.** A border of the darkest column, 6 mm unless `--border-mm`
  says otherwise, surrounds the picture for the jig's slots to cover; no
  fifth filament is needed for it.

The command names any filament planned from library values instead of
measured optics. It does not use Charcoal Black: one layer of it leaks by
an amount that changes from print to print.

Both front ends plan through `rearlit_job::run`, from the settings every
print has (printer, pixel, layer and first-layer heights, crop, smoothness,
smallest region, and the base filament as the carrier) and a rear-lit
print's own (`rear_lit` in a settings file: the holder's opening and slot,
the frame, the base under the picture, the height cost, how even white
is held and the panel's return). Shade is lifted from a shading map
before planning, as for other prints ([tone and detail](tone-and-detail.md)):
the map and the subject mask show the whole view, and the run takes
the part the crop and the trim leave. On the pumpkin-patch photo with
40% of the shading kept on the subject, the man's face stands 1.31 mm
on average against 1.66 mm ([findings](../findings.md), 2026-12-21). In the screen it is the mode "Rear-lit": the panel shows those
settings in place of the printed width, color layers, base thickness and
lightness fit; the pictures are the source in its frame, the print lit
("Predicted print"), its color error, "Light off", its heights, its
layers from the bed up and the 3D view; the statistics say what the
command prints; and Export writes the 3MF with the lit picture beside
it. The screen's plan of the frog has the command line's heights, byte
for byte ([findings](../findings.md), 2026-12-20).

## The color of the light

- **It does not change a measurement**, as long as each patch is divided by
  the same channel of the white card's frame: transmission is a ratio. Two
  cautions. Three broad channels stand in for a spectrum, and a cool white
  LED's spectrum is a blue spike and a broad hump, so a saturated filament
  can read a little differently under it than under another light; and
  that blue spike is what makes Translucent Yellow fluoresce. Optics
  measured on the panel the print will be shown on avoid both.
- **The white card's frame also measures the color, less the card's own cast**, against the camera's
  own white, so it need not be found another way.
- **It does change the plan.** What is seen is the light's color times what
  the stack passes. In a dark room the eye takes the brightest part of the
  print for white, and the panel's color mostly drops out: the plan is
  judged against the lightest stack, as front-lit plans are judged against
  the darkest for black. In a lit room the eye keeps the room's white and a
  cool panel reads blue, so the plan must carry the panel's color.
- **It changes which filaments suit.** Cotton White passes more red than
  blue, 1.4 to 1 at 0.4 mm and 9 to 1 at 3.2 mm, so tones made by thickness
  turn orange as they darken. A cool panel offsets the thin end and cannot
  offset the thick end, since the cast grows with thickness. Shadows need a
  bluish or gray filament in the ramp, or a white that stays neutral, and
  suggestions scored in transmitted color would say which.
- **It reaches the mesh only through the plan.** No geometry depends on the
  light directly. The standoff does: a print can carry a rim that holds it
  the needed distance off the panel and covers the LEDs to the panel's
  edge.

## Known limits

- A second print, of a photo with faces in shade, is speckled on the
  shaded skin where its preview is smooth
  ([findings](../findings.md), 2026-12-21). The planner counts a thick
  white column and a thin white column under more color as the same
  tone and sets them side by side; printed, the thick white one is the
  darker. The model takes each column alone, as if its neighbours were
  like it, so it cannot see this. The planner now holds columns side by
  side to alike white, which takes such columns from 7.0% of that
  picture to 0.14%; in the print of 2026-12-22 dark specks cover 0.2% of the picture against 1.3% before.
- Both prints keep about half of the predicted contrast in detail under
  0.8 mm and two thirds under 1.6 mm, camera blur included. The preview
  shows detail at full strength.
- The model's figures are checked by two charts, read by a scratch
  script, for Cotton White and Translucent Cyan, Yellow, Magenta and
  Grey. Up to 0.92 mm the middle miss is a factor of 1.07 to 1.09 and
  the worst 1.4. Thicker, cyan and yellow hold (1.08) and magenta and
  grey read about 0.77 of the model. Translucent Grey has no measured
  optics; its library values understate how much it darkens.
- Thick white passes less blue than the model says: 0.16% at 2.76 mm
  against 0.60% by front-lit optics and 0.36% fitted with the backlit
  readings, and its red 2.9% against 3.9%. One absorption and one
  scattering per channel do not fit thick white from both sides. Blue
  through yellow is also under the model.
- The backlit charts and a printed picture disagree about thick
  stacks: fitted with the charts, the optics have the frog print pass
  less blue than it does (measured over predicted 1.3 to 4.7 from its
  middle heights up, against 1.0 to 1.8 by front-lit optics alone). A
  well between black walls loses light that a column among lit
  neighbours gets back: the same white passes 1.5 times the green at
  2.76 mm in a 16 mm well as in an 8 mm one, so the narrow charts'
  wells over 1 mm are not fit to calibrate by. The blue the frog photo
  showed in its dark parts is taken for stray light in that photo.
- Thick stacks pass more green than the model says, by the chart of
  wide wells: about 1.35 times through 2.76 mm of white or 2.24 mm of
  yellow, 1.8 times through 2.24 mm of cyan. Dark parts of a print come
  out lighter than its preview. The model has a term for it, a split
  of each channel into two halves absorbed unevenly, fitted for Cotton
  White and Translucent Cyan and Yellow (`out/backlit/read/split.json`).
  It brings those wells to a typical miss of 1.09x from 1.14x, on the
  chart it was fitted to; no chart or print it was not fitted to has
  tested it. Translucent Magenta has no split measured.
- Thick white passes less blue than predicted (0.38% against 0.60% at
  2.76 mm) and the split cannot lower it; that needs white's blue
  absorption, which the front-lit charts hold where it is.
- Translucent Grey's optics come from its backlit wells alone; the
  color it shows from the front is not measured.
- The panel's return is not measured; fits take it as nothing.
- A layer of black is not light-tight, and by how much changes from print
  to print: on thin white one layer passed 1.0% and 3.7% of green on the
  two charts against 0.3% predicted, and two layers 0.02% and 0.5%.
- Opaque colors on thick white are predicted poorly in the channels they
  take: sixteen layers of Orange pass 9% of the green that bare white
  does where none is predicted, one layer of Purple 32% of the red
  against 0.3%, sixteen of Red 18% of the red against 5%. Three channels
  cannot hold light that is mostly one narrow band.
- Gaps between printed lines, seams and under-filled spots pass light and
  show from behind far more than from the front. Not modelled.
- Scattering blurs detail carried by layers far from the viewer, and light
  spreads sideways in thick white, as the chart's thick wells and the
  soft edges of the step cards' rows show. Not modelled; front-lit
  prints already show the model lacks the second
  ([flat mode](flat-mode.md)).
- A rear-lit plan is more work for the printer than a flat one: cleaned
  up, the frog holds 3,675 separate regions over its 33 layers and calls
  for a filament 79 times, where the flat frog holds about 3,100 regions
  in all. As printed, before white was held even (6,525 regions, 94
  calls), it took about 5 hours 15 minutes; before the clean-up the
  slicer put it at 7.5 hours.
- The clean-up makes each pixel of a small region a copy of a neighbour,
  which flattens fine texture into patches of about a square millimetre.
- The light behind a print the size of the jig's insert is uneven:
  17 mm off the LEDs the frog print reads 0.92 of the middle 24 to
  32 mm in from the edge, 0.65 at 8 to 12 mm and about 0.5 at 2 to 4 mm
  (measured over predicted, in the photo). The user sees some fall-off
  at the edges in person and judges the photo's exaggerated. That figure includes the camera lens's own darkening
  toward the corners, which is not measured, so the panel's share is
  smaller. The plan takes the light as even.
- Tall columns in a printed picture pass more than predicted: in the
  frog's tallest seventh 1.26 times the green and 1.8 times the blue,
  which is 1.4% and 0.4% of white. Stray light in the photo, light
  spreading sideways in the print and the model are not told apart.
  In the photo the dark background reads grey-blue; in person the user
  sees it brown, as planned.
- Steps in height show as contour lines where the picture is a smooth,
  dark blur. The user finds them fine, an added effect of depth, so no
  work is planned against them.
- In the screen a rear-lit print is planned from the image, its crop and
  its shading map, the subject mask serving only to keep lifted shade
  to the subject: the depth map, the cutout and levels are not used,
  which a note under the mode says. Suggest still ranks filament
  sets by reflected color. A print of more filaments than the printer
  holds is exported without pauses for changing them, and its
  statistics say so. No description file is written beside the export,
  since no photo of a rear-lit print is read yet.
- The thick chart's walls are still black. Its wells' middles read
  level, so a chart without black walls is not needed. It was
  photographed without paper, and its eleven reference wells differ by
  up to 17% where LEDs show through, so each of its readings carries
  about that much doubt.
- Translucent Grey's optics are only in jointly fitted files. Its wells
  show it near neutral, slightly warm when thick, and weak: 2.76 mm dims
  green 18 times ([findings](../findings.md), 2026-12-20).
  `out/backlit/read/with-grey.json` adds them alone to the present
  calibration, by a scratch script; the fit cannot yet do that itself.
- A thin base passes more light and hides the LEDs less. Where that trade
  sits is not known. At 0.52 mm and 17 mm the frog print shows no LED
  pattern.

## Tasks

- [x] Predict what a stack passes, and what it reflects from its back, beside what it reflects from its front
- [ ] Read a card photographed in the black jig: corners from a ring-lit frame of the white-edged card against black, patches scaled by a plain white card's frame, joined from bracketed exposures
- [x] Photograph printed step charts in the jig and read their color rows against bare white
- [x] Compare those readings with the transmission predicted from the present optics, and record how far the extrapolation holds
- [ ] Measure the panel: its color from the white card's frame and its reflectance from a photo of it switched off
- [x] Decide from those readings whether front-lit optics serve or backlit readings must join the fit: they must, for the white that carries tone and for any filament without a front-lit chart
- [x] Write a chart for measuring what filaments pass: each alone in steps, on white and under it, mixed, with reference patches throughout, as an insert for the jig
- [x] Print the backlit chart and check it fits the jig and matches its description
- [x] Photograph the backlit chart in light even enough that its reference wells agree to a few percent
- [x] Read a photo of the backlit chart: its wells from the description, scaled by its own reference wells
- [x] Know how much light a thick well's walls take, or measure thick stacks in wider wells
- [x] Write a chart of thick stacks alone, in wells wide enough that their middles are far from the walls (`backlit --thick`), and read any share of a well's width (`backlit-read --core`)
- [x] Print and photograph the thick chart, and read its wells at two shares of their width to see whether their middles are level
- [x] Read a chart of few, wide wells: place it though its walls glow, and judge eleven reference wells fairly
- [x] Predict thick stacks' green: a term in the model that holds what 2 mm and more of white, cyan and yellow pass (`Optics::split`, `fit --held`)
- [x] Test the split on a print it was not fitted to (the pumpkin-patch print: no better and no worse, 4.3 either way)
- [ ] Measure Translucent Magenta's split from thick stacks in wide wells
- [ ] Photograph the thick chart again with paper in the jig's slot, so its reference wells agree to a few percent
- [x] Photograph the thin wells of a filament alone with the LEDs hidden behind paper part-way up the gap
- [x] Fit optics to front-lit and backlit readings together, with the panel's return as a term
- [x] Check the jointly fitted optics against the printed frog: they predict it worse, and are not taken as the calibration
- [x] Show a plan as other optics have it, to hold a calibration against a print already made (`rearlit --seen-with`)
- [ ] Describe the light in settings: the panel's color and reflectance and the room's share
- [x] Judge a rear-lit plan against its lightest stack as white, and say the range of tone the set can reach
- [x] Plan heights and filaments by transmitted color, with ramps longer than 20 layers and a base that passes light
- [x] Preview the print lit from behind and unlit
- [ ] Preview the print with the panel on in a lit room
- [x] Say how many regions of a filament a rear-lit plan's layers hold, and how many are small
- [x] Keep each layer's regions of a filament large enough to print cleanly
- [ ] Plan one print for both lit and unlit viewing
- [ ] Suggest filament sets by transmitted color
- [x] Size a print as an insert for the jig, with a dark frame for its slots to cover
- [ ] Give a print for a bare panel a rim that holds it off the LEDs and covers them
- [x] Offer rear-lit planning from the command line
- [x] Offer rear-lit planning from the screen, through the same run as the command line
- [x] Lift shade in a rear-lit plan from the shading map, kept to the subject by the subject mask (`rearlit --shading`, and the screen's shading map)
- [x] Print the pumpkin-patch photo with shade lifted and see whether its faces read (printed 2026-12-22 at 0.2 mm with white held even as well; the faces are within 16% of their prediction in each channel and the user judges it substantially better)
- [ ] Fit optics for one filament from backlit wells while the calibration's other filaments stay as they are
- [x] Print a rear-lit panel and compare it with its prediction
- [x] Print a second picture, one with faces in shade, and compare it with its prediction
- [x] Keep columns that stand side by side alike in how much white they hold, so one tone is not made of thick white beside thin white under color (`--even-carrier`, "Even white")
- [x] Print the pumpkin-patch photo with white held even and see whether the specks are gone (0.2% of the picture against 1.3%, in the same print)
- [ ] Print one photo at 0.4 mm and 0.2 mm with the same settings otherwise, to see what the nozzle alone changes
- [ ] Show in the preview how much fine detail a thick part of the print keeps
- [ ] Plan for the light's fall-off toward a panel's edges, from a measurement of it that leaves the lens out
- [ ] Tell stray light from the print's own light in dark parts: a print with a black mask over all but a dark patch

## Open questions

- How far off the LEDs must a thin-based print stand? About 5 mm serves a
  base of the usual thickness. At 17 mm, 0.52 mm of white shows no LED
  pattern and brightness still falls 1.6 to 1 toward the plate's edges.
- Does the eye take the lightest stack for white in practice, as it takes
  the darkest for black front-lit?
- Which side faces the viewer: the smooth first layer or the top? Front-lit
  prints show their top.
- Is a white that stays neutral through 3 mm sold, and does a "natural"
  translucent do better than Cotton White as the tone-carrying filament?
- Does a stronger translucent magenta or a translucent blue, and a
  neutral grey of middling strength, earn a place in the set? The model
  says blues, violets and thin dark tones are what the present library
  lacks ([findings](../findings.md), 2026-12-19); magenta's transmission
  is unmeasured.
- How do other tools do color lithophanes? PIXEstL is on the roadmap's
  list to learn from and has not been read.
