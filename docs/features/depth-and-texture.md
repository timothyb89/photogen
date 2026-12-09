# Depth and texture

Using the scene's depth and its objects to shape a print: a surface that
follows the scene, objects that sit on planes of their own, and prints cut
to a subject's outline.

**Status:** planned, with work started alongside calibration by the user's
decision of 2026-12-09. Nothing built; relief mode's color segmentation is
the starting point. After the first relief print, this is where the user
sees relief becoming worthwhile.
**Code:** none yet. `segment.rs` (pieces and graph-cut labelling) and
`export.rs` (empty cells in a print volume) are what it builds on.

## Why

The printed relief panel (2026-12-08), whose height follows tone alone,
looked interesting but odd, and blended color worse than flat mode. The
user's view: with segmentation and depth mapping, and texture added
deliberately where it makes sense, relief could be consistently
interesting ([findings](../findings.md)).

## Idea

Two kinds of map come with an image, and three uses follow from them. The
maps can be used together or apart.

### Maps

- **Depth:** how far each pixel is from the camera, relative within the
  image. From a local model, or from the map some phones store in the photo.
- **Objects:** which pixels belong to which thing, and which are the
  subject. From a local segmentation model, with the user able to correct
  it.

The core takes maps as plain arrays beside the image: a depth value, an
object label and a keep-or-discard flag per pixel. It never runs a model.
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
outline: a magnet, an ornament, a sticker-like piece.

- Discarded pixels are empty through every layer, base included.
- The outline is smoothed and thin parts are thickened or dropped, so that
  the piece prints and survives handling.
- An optional border of one filament around the subject, as stickers have.
- This is geometry only. It does not touch the color model, and it shortens
  prints.

## Where the models run

Models run in the front ends, on the user's machine, from files shipped
with the tool. The user decided on 2026-12-09 that weights must be under
licenses that allow redistribution, so that the browser tool can serve
them and nobody has to fetch weights by hand. There is no preference among
models yet, and more than one may need evaluating.

| Target | Runtime |
|---|---|
| CLI and desktop | An inference library in the front end, with the model files beside the program. |
| Browser | The same model files, served with the page. |

Candidates, with licenses to confirm before anything is added:

- Depth: Depth Anything V2 Small (Apache-2.0; the larger sizes are
  non-commercial and so are out).
- Subject for cutouts: a salient-object model under MIT or Apache-2.0.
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
  whether stepped color layers look right at a slope. A depth-textured
  panel is the first feature panel on the next sheet (the user's choice,
  2026-12-09).
- **A print** for planes: whether the hiding slab resets color as
  calculated, and how plane edges look from the side.
- [Manual swaps](manual-swaps.md) for planes with different filament sets.
- The single planning job in the core ([UI](ui.md)), so that maps are one
  more input to it and not a second pipeline.

## Known limits

- Texture under the color adds layers, and each layer then holds parts of
  many stacks, so regions and print time rise with the texture's height. By
  how much has not been measured.
- A sloped surface is printed as steps of one layer, and the side of each
  step shows the filaments in it.
- A cutout cannot be read by `compare`, which relies on the rectangular
  frame.
- Depth from a single photo is relative and can be wrong about thin and
  reflective things.

## Tasks

Maps:

- [ ] Planners accept a depth map, an object map and a keep mask beside the image
- [ ] CLI reads maps from image files
- [ ] Depth map from a local model in the CLI
- [ ] Depth map read from phone photos that carry one
- [ ] Object map and subject mask from a local model in the CLI
- [ ] Depth and object models running in the browser

Cutouts:

- [ ] Discarded pixels are empty through the base, in flat and relief
- [ ] Smoothed outline with a minimum width for thin parts
- [ ] Optional border around the subject
- [ ] Print a cutout

Texture from depth:

- [ ] Flat-mode color over a base shaped by a height field
- [ ] Texture limited to chosen objects, added where the scene's structure calls for it
- [ ] Statistics and previews show the texture's cost in layers, regions and height
- [ ] Print a textured panel beside a flat one and have the user judge it
- [ ] Use depth and objects when forming relief regions

Objects on planes:

- [ ] Planes ordered front to back from depth or by the user
- [ ] A hiding slab under each plane, sized from measured optics
- [ ] Plan each plane's colors from its own base
- [ ] Print a two-plane panel and compare each plane with its prediction
- [ ] A filament set per plane, with the swap heights handed to manual swaps

## Open questions

- How much texture height is worth its print time? A guess of 0.5 to 1 mm
  needs a print.
- Should a plane's edge be a clean wall of one filament, so that the side of
  a step does not show its layers?
- Does the hiding slab need more layers than the calculation says, given
  that thin white over black hides less than the fitted curve
  ([optical model](optical-model.md))?
- Can a framed test print hold a cutout, so that `compare` still works?
- Which inference library runs the candidate models on both targets, and
  how long does each take in a browser?
