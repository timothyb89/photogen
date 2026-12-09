# Depth and texture

Using the scene's depth and its objects to shape a print: a surface that
follows the scene, objects that sit on planes of their own, and prints cut
to a subject's outline.

**Status:** texture from depth works in flat mode and its sheet of four
panels is printing; cutouts work from a subject mask and none is printed
yet. Objects on planes are planned. After the first relief print, this is where the user
sees relief becoming worthwhile.
**Code:** `texture.rs`, `cutout.rs`, `job.rs` (`Maps`, `Settings`),
`export.rs` (`CornerShift`), `tools/depth_map.py`,
`tools/subject_mask.py`, CLI `simulate --depth --texture` and `--keep
--border --fit-subject --stepped-outline`.

## Why

The printed relief panel (2026-12-08), whose height follows tone alone,
looked interesting but odd, and blended color worse than flat mode. The
user's view: with segmentation and depth mapping, and texture added
deliberately where it makes sense, relief could be consistently
interesting ([findings](../findings.md)).

## How it works

What is built: a depth map beside the image with texture from it under
flat color, and a subject mask beside the image with cutouts from it.

- **Depth map.** `uv run tools/depth_map.py PHOTO OUT.png` runs Depth
  Anything V2 Small on this machine and writes a grayscale picture in which
  lighter is nearer. Any picture of that kind will do, at any resolution,
  so long as it shows the same view as the image.
- **Subject mask.** `uv run tools/subject_mask.py PHOTO OUT.png` runs
  BiRefNet lite on this machine and writes a grayscale picture that is
  white where the photo's subject is and black elsewhere, soft at the
  edges.
- **Into the job.** `simulate --depth FILE` hands the map to the planning
  job with the image. The job crops and resizes it with the image, so a
  crop has its own farthest and nearest points.
- **Height field.** The map's range, less a hundredth of its pixels at
  each end, is spread over the texture's height (`--texture`, 0.8 mm
  unless given): none at the farthest point, all of it at the nearest. It
  is blurred by one pixel and cut into layers, and bumps and pits under
  1 mm² are levelled.
- **Under the color.** The image is planned as a level flat print. Each
  pixel's stack is then raised on that many layers of the base's own
  filament. Over a base that hides what is beneath it the stack looks the
  same however thick the base, and the model is asked again all the same,
  so the predicted colors account for the extra base.
- **Slivers.** A printed layer now cuts each band of height through its
  stacks at a different depth, which leaves slivers where bands meet.
  Regions under 1 mm² within each printed layer join their surroundings,
  at the least cost in color, unless that would cost more than 20 per
  pixel or put a covered filament on top.
- **Pictures.** `texture.png` is the height field, and `shaded.png` the
  predicted print lit from the upper left so the surface shows. Relief
  prints get a `shaded.png` too. Statistics count the printed layers.

Texture applies to flat prints. A textured print exports, frames, joins a
sheet and is described for `compare` like any other.

Cutouts, with `simulate --keep MASK`:

- **Outline.** The mask is cropped and resized with the image, blurred by a
  pixel and cut at one half, so the outline is smooth. Parts thinner than
  `--min-width` (1.2 mm) are dropped, since they would not print or would
  snap off; so are kept islands under 4 mm², and holes that small are
  filled. More than one piece may remain.
- **Border.** With `--border MM`, a ring that wide around the outline is
  printed in one filament (`--border-filament`; the lightest neutral one
  unless named), over the same base and as tall as the column beside it,
  so it also follows texture and relief.
- **Planning.** What is cut away must not steer the plan, so those pixels
  are given the subject's mean color before planning and the slab-order
  search looks only at the subject. A depth map is treated the same way:
  the subject's own nearest and farthest points set the texture's range.
- **Size.** With `--fit-subject` the print is cropped to the subject and
  its border, so that `--width-mm` is the width of the piece itself. The
  bounds are found in three rounds, each at the scale the last one's piece
  implies, and compose with `--crop`.
- **Cutting.** Cut-away pixels are empty in every layer and have no base
  under them. Slivers are absorbed once, after the cut. Bumps and pits
  under 1 mm² are levelled counting the subject's pixels alone, since a
  bump the cut has reduced to a few pixels is a speck on the print.
- **Relief.** A relief cutout's ramp shares and heights describe the
  subject only.
- **Pictures and numbers.** Previews show what is cut away as white, the
  paper the piece would lie on, and `cutout.png` shows subject, border and
  cut-away. Color error counts the subject's pixels only; regions and tool
  changes count everything printed.
- **Export.** The 3MF holds only what is printed, and the saved description
  marks pixels where nothing is, base included. A cutout cannot take a
  frame, join a sheet or be read by `compare`; each refuses it and says
  why.
- **Printed outline.** The 3MF's outline is a smooth curve, not the
  pixels' stair steps. The corners of the pixel grid along the cut, and
  along the line between the subject and its border, are moved before the
  meshes are made (`export::CornerShift`), the same at every height and
  for every filament, so every part stays closed and meets its neighbours
  exactly. Each of 30 passes takes a corner half way toward the middle of
  its two neighbours and then gives back half of its own move and half of
  its neighbours' (HC smoothing), which straightens staircases without
  shrinking the piece. Corners on the image's edge and where more than two
  lines meet stay put, lines between colors inside the subject stay as
  they are, and no corner moves more than 0.45 of a pixel along either
  axis, so the printed edge lies within half a pixel of the planned one.
  Pixels with a moved corner are built one at a time (still merged up the
  layers), so no longer box runs past a moved corner. The plan, the
  pictures, the statistics and the saved description stay pixel by pixel.
  `--stepped-outline` (`Settings::smooth_outline` false) prints the steps.

## Results

From [findings](../findings.md), 2026-12-09. Predictions from the model on
the frog crop; nothing is printed yet.

- Texture leaves the predicted color where it was (3.4 from the source)
  and fragments the layers: 0.8 mm of it takes 1,053 regions (30 under
  1 mm²) to 2,219 (1,022). Absorbing the slivers gives 1,186 (35) at 3.6.
- More height costs a little more of both: 1,112 regions and 3.5 at
  0.48 mm, 1,280 and 3.7 at 1.2 mm.
- Tool changes rise with the layers: 20 level, 57 at 0.8 mm.
- In layer area a 90 x 60 mm panel goes from 594 cm² level to 769, 888 and
  1,035 cm² at 0.48, 0.8 and 1.2 mm.
- In the frog's depth map the frog is two near-level plateaus above the
  leaf: the model sees little depth within it.
- Cut out with BiRefNet lite's own mask and a 1.5 mm white border, the
  frog is 22% of the image in one piece, 127 x 62 mm of a 180 mm wide
  print, predicted at 3.4 from the source in 923 regions (22 small). The
  slicer reads the export as a manifold solid.
- Sized by its subject at 100 mm wide, the same cutout is a piece of
  100.0 x 49.2 mm, predicted at 3.3 in 660 regions (12 small), and
  3.3 cm³ on a 0.6 mm base.
- With its outline smoothed, the 100 mm cutout reads in the slicer as a
  manifold solid of the same volume to 0.01% (4,651.9 against 4,651.4
  mm³), in 154,824 facets against 92,424 and a 1.16 MB 3MF against
  0.69 MB.
- Textured and relief cutouts had rough outlines: 175 and 57 small regions
  against 22 for a level one. Levelling within the subject brings them to
  56 and 3, and the textured cutout's worst pixel from 59 to 30.
- Of three subject models tried on the four test images, BiRefNet lite
  gave the cleanest masks: the frog without its leaf, the bird with legs
  and beak, the flower whole, and nothing at all for the stream, which has
  no subject. It takes about 4 s a photo.

## Idea

Two kinds of map come with an image, and three uses follow from them. The
maps can be used together or apart. Depth and texture under flat color are
built (above); the rest of this section is planned.

### Maps

- **Depth:** how far each pixel is from the camera, relative within the
  image. From a local model, or from the map some phones store in the photo.
- **Objects:** which pixels belong to which thing, and which are the
  subject. From a local segmentation model, with the user able to correct
  it.

The core takes maps as plain arrays beside the image: a depth value today,
an object label and a keep-or-discard flag per pixel to come. It never
runs a model.
Each front end produces the maps (the CLI can also read them from image
files), which keeps the core free of I/O and lets any map be made or fixed
by hand.

### Texture from depth

Depth shapes the surface so that it reads as the scene, not only as its
brightness.

The planned form puts depth **under** the color, not in it: the opaque base
rises and falls with the depth map and the same thin color stack rides on
top. A stack's color does not depend on how thick an opaque base is beneath
it, so the color plan and its prediction are untouched, and flat mode's
color blending is kept. This is the flat-plus-texture hybrid that
[relief mode](relief-mode.md) lists as an open comparison; depth gives it a
height field that is not the image's tones.

Texture can be limited to chosen objects, so that it is added where the
scene calls for it and the rest stays level.

In relief mode itself, height already sets the tone, so depth cannot also
set it. There depth helps form regions and choose which ramp an object uses.

### Objects on planes

Objects sit at different heights, as layers of cut paper do in a diorama,
before any texture is added.

- Each plane is a slab that hides what is beneath it, then a color stack.
  Above the slab the color starts again from a known base, so a plane's
  colors do not depend on what lies under it.
- Planes that do not overlap in height can use different filaments, with a
  [manual swap](manual-swaps.md) between them: one filament set per plane.
  Within four filaments, planes work with no swap at all.
- The slab's thickness comes from measured optics. One 0.08 mm layer of
  Charcoal Black hides completely; Cotton White hides 31% per layer
  ([findings](../findings.md), 2026-12-08), which by calculation is about
  thirteen layers to hide 99%.
- Object order comes from the depth map where there is one, and from the
  user otherwise.

### Cutouts

Keep the subject and discard the rest, for a print with the subject's
outline: a magnet, an ornament, a sticker-like piece. Built; see "How it
works". Still to come: a way to compare a printed cutout with its plan.

## Where the models run

Today a Python helper runs the depth model and fetches its file, about
100 MB, from Hugging Face on first use. That is a stopgap for the command
line.

Models are to run in the front ends, on the user's machine. The user
decided on 2026-12-09 that weights must be under licenses that allow
redistribution, and that a model published under such a license may be
shipped with the desktop app even where its training data's terms are
narrower. There is no preference among models, and more than one may need
evaluating.

A browser page cannot carry a model of this size itself, so it fetches
one or is given one by the user. Hugging Face serves model files to pages
on other sites (checked 2026-12-09, [findings](../findings.md)); GitHub's
release downloads are not served that way.

| Target | Runtime |
|---|---|
| CLI and desktop | An inference library in the front end, with the model files beside the program. |
| Browser | The same model files, fetched from a host that serves them to pages, or picked from disk by the user. |

Candidates, with licenses to confirm before anything is added:

- Depth: Depth Anything V2 Small, in use through the helper. Its model
  card and that of the ONNX copy the helper fetches both state Apache-2.0
  (read 2026-12-09). The larger sizes are understood to be non-commercial,
  which was not checked.
- Subject for cutouts: BiRefNet lite, in use through its helper. Its code
  and weights are published as MIT (read 2026-12-09), and the 16-bit file
  is 115 MB. **It was trained on DIS5K, whose terms of use allow
  non-commercial research and educational use only** and prohibit
  commercial use "even after copying, editing, processing or any
  operations". The terms do not mention trained models, and the user does
  not expect weights to inherit them: it may be shipped (2026-12-09).
  IS-Net was trained on the same data. U²-Net's and IS-Net's authors state no licence for
  their weights, only for their code (Apache-2.0).
- Objects: a promptable segmentation model under Apache-2.0, which lets the
  user click the thing they mean.

The front ends are Rust on both targets ([UI](ui.md)), so an inference
library written in Rust that also builds for the browser would serve both
with one implementation. Whether one runs these models fast enough in a
browser is to be measured; the fallback there is a web inference library
called from the page.

## Dependencies

- **None on calibration** for maps as inputs and for cutouts.
- **A print** for texture from depth: how much height reads as texture, and
  whether stepped color layers look right at a slope. The sheet for it is
  laid out (the user's choice of first feature panel, 2026-12-09).
- **A print** for planes: whether the hiding slab resets color as
  calculated, and how plane edges look from the side.
- [Manual swaps](manual-swaps.md) for planes with different filament sets.
- The single planning job in the core ([UI](ui.md)), so that maps are one
  more input to it and not a second pipeline.

## Known limits

- **Untried on a print.** Whether color holds on a stepped surface, and
  whether the texture reads as the scene, are for the sheet to show.
- **Texture costs printing.** It adds layers, tool changes in every one of
  them, and some regions; see Results.
- **Depth is taken as the model gives it.** Height goes to the distances
  between things, so a subject comes out as a plateau with little shape of
  its own, and whatever is nearest the camera stands tallest whether or
  not it is the subject.
- **A translucent base** changes color a little as it thickens. The
  prediction includes that; the plan does not correct for it.
- A sloped surface is printed as steps of one layer, and the side of each
  step shows the filaments in it.
- The shaded picture is a guide to where the steps are, not a rendering of
  the print.
- A cutout's line in the statistics gives the subject's share "of the
  image"; sized by its subject, that is its share of the cropped rectangle.
- Sizing by the subject rounds to whole image pixels, so an image with
  fewer pixels than the print could miss the asked width by more than the
  two print pixels the tests hold it to.
- Narrow slits in an outline are not closed, and a border stops at the
  image's edge where the subject touches it.
- The printed outline differs from the pixel outline that was planned,
  predicted and described by up to half a pixel (0.2 mm at 0.4 mm). A
  piece a few pixels across loses up to 4% of its area to the smoothing,
  and a shallow staircase (steps eight pixels long) keeps about 40% of its
  jag. Where the outline meets the image's edge, as a piece sized by its
  subject does at its extremes, the last corner stays put and leaves a
  small flat.
- A smoothed outline makes the 3MF about 70% larger, since every pixel
  along it is built on its own.
- No cutout has been printed.
- A cutout cannot be read by `compare`, which relies on the rectangular
  frame.
- Depth from a single photo is relative and can be wrong about thin and
  reflective things.

## Tasks

Maps:

- [x] The planning job takes a depth map beside the image, at any resolution, and crops it with the image
- [x] The planning job takes a subject mask beside the image
- [ ] The planning job takes an object map
- [x] CLI reads a depth map from an image file (`--depth`)
- [x] CLI reads a subject mask from an image file (`--keep`)
- [ ] CLI reads an object map from an image file
- [x] Depth map from a local model through a helper script (`tools/depth_map.py`)
- [ ] Depth map from a local model in the CLI itself, from a model file shipped with it
- [ ] Depth map read from phone photos that carry one
- [x] Subject mask from a local model through a helper script (`tools/subject_mask.py`)
- [x] A subject model whose weights can be shipped, settled with the user (BiRefNet lite)
- [ ] Object map from a local model
- [ ] Depth and object models running in the browser

Cutouts:

- [x] Discarded pixels are empty through the base, in flat and relief
- [x] Smoothed outline with a minimum width for thin parts
- [x] Optional border around the subject
- [x] A cutout's export checked in the slicer
- [ ] Print a cutout
- [x] A cutout sized by its subject: cropped to the mask, with the subject's printed width given
- [x] Clean outlines on textured and relief cutouts
- [x] Relief details that describe only what is printed
- [x] A cutout's printed outline is a smooth curve, not pixel steps, checked manifold in the slicer
- [x] Cutouts in the desktop screen: mask, border and the cut shown

Texture from depth:

- [x] Flat-mode color over a base shaped by a height field
- [x] Slivers left where bands of height meet are absorbed
- [x] Statistics and previews show the texture's cost in layers, regions and height
- [x] A sheet of one crop level and at three texture heights, checked in the slicer
- [ ] Print the sheet, compare it with its prediction and have the user judge it
- [ ] Texture limited to chosen objects, added where the scene's structure calls for it
- [ ] Give a subject's own shape more of the height than the gaps between things
- [ ] Use depth and objects when forming relief regions

Objects on planes:

- [ ] Planes ordered front to back from depth or by the user
- [ ] A hiding slab under each plane, sized from measured optics
- [ ] Plan each plane's colors from its own base
- [ ] Print a two-plane panel and compare each plane with its prediction
- [ ] A filament set per plane, with the swap heights handed to manual swaps

## Open questions

- How much texture height is worth its print time? The sheet tries 0.48,
  0.8 and 1.2 mm.
- Should height follow true depth, or be reshaped so the subject stands
  out and has form? The frog's map argues for some reshaping.
- Should a plane's edge be a clean wall of one filament, so that the side of
  a step does not show its layers?
- Does the hiding slab need more layers than the calculation says, given
  that thin white over black hides less than the fitted curve
  ([optical model](optical-model.md))?
- Can a framed test print hold a cutout, so that `compare` still works?
- Which inference library runs the candidate models on both targets, and
  how long does each take in a browser?
- Is there a subject model as good as BiRefNet lite whose training data
  carries no terms of its own? Worth a look, without urgency.
