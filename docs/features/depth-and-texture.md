# Depth and texture

Giving prints a physical texture that follows the scene, and using the
scene's structure to organize color.

**Status:** planned; relief mode's color segmentation is the starting point.
After the first relief print, this is where the user sees relief becoming
worthwhile.

## Ideas

- **Depth from the photo.** Estimate a depth map with a local model, or read
  the one a phone stores in its JPEG. Depth Anything V2 Small is the
  candidate: Apache-2.0, small enough to run in a browser with WebGPU.
- **Texture from depth.** Use depth, not only tone, to shape the relief, so
  that the surface reads as the scene and not just as its brightness.
- **Z-ordering of segments.** Segment the image into objects and order them
  front to back, so each object can sit at its own height.
- **Color reset regions.** Where an object sits on a flat plane at a known
  height, the stack beneath it can start again from a known color. That
  frees its colors from what lies under neighboring objects, and gives
  [manual swaps](manual-swaps.md) natural boundaries.

## Why

The printed relief panel (2026-12-08), whose height follows tone alone,
looked interesting but odd, and blended color worse than flat mode. The
user's view: with segmentation and depth mapping, and texture added
deliberately where it makes sense, relief could be consistently
interesting.

## What exists

Relief mode divides the image into regions that follow its edges
([relief mode](relief-mode.md)), by color only. The pieces and the graph-cut
optimizer in `segment.rs` are the base for object- and depth-aware regions.

## Dependencies

- A way to run a model locally on desktop and in the browser, within the
  offline and license constraints.
- Real relief prints, to learn how much height variation prints well.

## Tasks

- [ ] Depth map input: from a local model and from phone photos that carry one
- [ ] Use depth in relief heights and in forming regions
- [ ] Z-ordered segments with color reset planes
- [ ] Flat-mode color with texture added where the scene's structure calls for it

## Open questions

- Does depth-driven height conflict with tone-driven height in relief mode,
  where height already sets the tone? The flat-color-plus-texture hybrid may
  be where depth belongs.
- Model runtime: which inference library keeps the core free of I/O and
  builds for both targets?
