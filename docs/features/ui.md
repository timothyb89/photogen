# User interface

A graphical front end for desktop and the browser. Today photogen is a
command-line tool only.

**Status:** planned. The core is kept ready for it: no I/O, and it compiles
for `wasm32-unknown-unknown` with the `parallel` feature off.

## Requirements gathered so far

- **Desktop and browser** from the same Rust core, all processing local.
- **Live preview** of source beside predicted print, with the statistics the
  CLI prints (color error, regions, tool changes, print size).
- **A detail slider**, from smooth to detailed, that sets smoothing and
  segmentation strength together. The user asked for this on 2026-12-07
  after finding the defaults remove organic texture
  ([tone and detail](tone-and-detail.md)).
- **Mode and filament choice:** flat or relief, number of ramps, filament
  set with suggestions.
- **Calibration and validation workflow:** generate a chart, load its photo,
  place or confirm corners, see the check images.
- **Explanations of trade-offs** in plain language, for example CMY with a
  key against a set picked for the image.

## Constraints on the core that the UI relies on

- Planning the default print takes a few seconds on desktop; a UI needs
  either a faster preview path or progress reporting.
- Raw photo development and corner finding are in a Python helper today,
  which a browser cannot run ([calibration](calibration.md)).

## Tasks

- [x] Core free of I/O and building for the browser target
- [ ] Choose the UI approach for desktop and browser
- [ ] Interactive planning: image, filaments, mode, detail slider, live preview and statistics
- [ ] Calibration and validation workflow with corner placement

## Open questions

- One UI codebase for both targets, or a web UI wrapped for desktop?
- How fast must a preview be to feel interactive, and what can be cached
  between slider moves (palette, ramps, pieces)?
