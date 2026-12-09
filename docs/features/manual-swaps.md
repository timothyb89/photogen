# Manual filament swaps

Using more filaments than the printer has toolheads, by planning orderly
manual swaps during the print.

**Status:** planned; nothing built.

## Idea

Four toolheads limit a print to four filaments at any one height, not to four
in total. A tool can be reloaded with a different filament between layers.
The planner would decide which filament each tool holds over which range of
layers, so that:

- swaps are few and happen at layer boundaries, with a pause;
- each swap is announced clearly (which tool, which filament, at what
  height);
- the plan takes advantage of what is loaded at each height. In relief mode
  this fits naturally, because ramps already use different filaments at
  different heights.

This connects to regions and depth ordering
([depth and texture](depth-and-texture.md)): parts of the image that sit at
different heights could use different filament sets.

## Dependencies

- A trustworthy [optical model](optical-model.md), since more filaments mean
  more predictions that cannot all be charted.
- Measured or TD1S values for more of the library
  ([filament library](filament-library.md)).
- Filament identity carried into the slicer ([export](export.md)), because a
  swap plan is useless if the slicer cannot say which tool is which.

## Tasks

- [ ] Design: how swaps are represented, what limits them, how they are scored
- [ ] Planner that assigns filaments to tools over layer ranges, for relief and flat modes
- [ ] Output: pause points in the print file and a swap sheet for the user

## Open questions

- How are pauses expressed for the U1 through Snapmaker Orca?
- Does a purge after a manual swap need planning for?
