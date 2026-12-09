# User interface

A graphical front end for desktop and the browser. Today photogen is a
command-line tool only.

**Status:** planned, with work started alongside calibration by the user's
decision of 2026-12-09. The core has no I/O and compiles for
`wasm32-unknown-unknown` with the `parallel` feature off. The UI approach is
the user's choice and is open.
**Code:** none yet. `simulate` in `photogen-cli` holds the pipeline the UI
needs.

## Idea

The user's original description asks for a Rust tool with desktop and
browser targets and all processing local. The UI is the same planning
pipeline the CLI runs, made interactive: pick an image and filaments, move a
few controls, see the predicted print beside the source, export a file for
the slicer.

### Requirements gathered so far

- **Desktop and browser** from the same Rust core, all processing local.
- **Live preview** of source beside predicted print, with the statistics the
  CLI prints (color error, regions, tool changes, print size).
- **A detail slider**, from smooth to detailed, that sets smoothing and
  segmentation strength together. The user asked for this on 2026-12-07
  after finding the defaults remove organic texture
  ([tone and detail](tone-and-detail.md)).
- **Mode and filament choice:** flat or relief, number of ramps, filament
  set with suggestions.
- **Objects and depth:** show the object map and depth map, let the user
  correct them, pick the subject of a cutout and order objects front to back
  ([depth and texture](depth-and-texture.md)).
- **Calibration and validation workflow:** generate a chart, load its photo,
  place or confirm corners, see the check images.
- **Explanations of trade-offs** in plain language, for example CMY with a
  key against a set picked for the image.

### What keeps the UI safe from changes in the planners

Calibration and the look of prints are still moving: defaults, the detail
control, how flat stacks treat translucent filaments, relief against a
hybrid. The UI is built so that none of that reaches it:

- **One job in the core.** The steps `simulate` runs today (crop, size,
  palette or ramps, plan, statistics, preview images, print volume) become
  one function in the core that takes a settings value and the image and
  returns a result value. The CLI and every front end call it. A new planner
  option is then one new field with a default, not a change to each front
  end.
- **Settings and defaults live in the core.** The UI draws its controls from
  the settings value and never holds a default of its own, so retuning after
  a print changes no UI code.
- **Previews are the core's pictures.** The UI shows what the core renders.
  If the model learns about light spreading between small regions, the
  preview improves without the UI knowing.
- **Filaments and calibration are data.** New measurements arrive as a new
  `calibration.json`.

### Stages

1. **The job in the core.** Move the pipeline out of `photogen-cli` behind
   settings and result types that serialize, with progress reporting and a
   way to stop a run. The CLI's output must not change.
2. **Browser bindings.** A crate that exposes the job to JavaScript, run in
   a worker so the page stays responsive, and a measurement of how long the
   default print takes to plan there.
3. **A planning screen.** Image in, filament set, mode, the controls that
   exist, source beside predicted print, statistics, 3MF out. Enough to
   replace `simulate` for everyday use.
4. **A fast preview.** Plan a reduced image while a control moves and the
   full one when it stops; keep what does not depend on the control
   (palette, ramps, pieces) between runs.
5. **Filaments.** Load a library and calibration, show which filaments are
   measured, offer suggestions with their reasons.
6. **Objects and depth.** Views and corrections for the maps, once the core
   takes them ([depth and texture](depth-and-texture.md)).
7. **Calibration and validation.** Chart, photo, corners, check images.
   This waits on corner finding and raw reading moving out of the Python
   helper ([calibration](calibration.md)).
8. **Desktop packaging.**

Stage 1 is useful with no UI at all and is the same whatever approach is
chosen.

### Approach (a recommendation; the choice is open)

Recommended: a web front end over the core compiled for the browser, wrapped
for desktop, with the desktop build free to call the native core for speed.

- The browser is the more constrained target. A UI that works there works
  on desktop almost unchanged; the reverse is not true.
- Depth and object models already run in browsers through a web inference
  library, so the model work in [depth and texture](depth-and-texture.md)
  gets its browser half for little effort.
- Image views, drag and drop, file pickers and corner placement are what
  browsers are best at.
- The cost is a JavaScript toolchain beside Cargo, and a boundary between
  two languages to keep narrow. Stage 1's single job is that boundary.

The alternative is an all-Rust UI (an immediate-mode toolkit that draws to a
canvas on both targets). It keeps one language and calls the core directly.
It still needs a worker and JavaScript glue in the browser for planning and
for the models, and its text, layout and accessibility on the web are
weaker.

## Dependencies

- The detail control ([tone and detail](tone-and-detail.md)) for the slider.
  Until it exists the UI shows the separate smoothing options.
- Map inputs in the core ([depth and texture](depth-and-texture.md)) for
  stage 6.
- Corner finding and raw reading in Rust for stage 7, which includes the
  user's decision on an LGPL raw decoder ([calibration](calibration.md)).

## Known limits

- Planning the default print takes a few seconds on desktop. How long it
  takes in a browser, without threads, has not been measured.
- Raw photo development and corner finding are in a Python helper today,
  which a browser cannot run ([calibration](calibration.md)).
- About 250 lines of pipeline are in `photogen-cli`'s `simulate`, out of
  reach of any other front end.

## Tasks

- [x] Core free of I/O and building for the browser target
- [ ] Choose the UI approach for desktop and browser
- [ ] One planning job in the core, with settings and result types that serialize, used by `simulate` with unchanged output
- [ ] Progress reporting and stopping for a planning job
- [ ] Browser bindings for the planning job, running in a worker
- [ ] Measure planning time in the browser for the default print
- [ ] Planning screen: image, filaments, mode, controls, source beside prediction, statistics, 3MF download
- [ ] Fast preview while a control moves, with reuse of palette, ramps and pieces between runs
- [ ] Detail slider wired to the core's detail control
- [ ] Filament screen: library and calibration loading, measured marks, suggestions with reasons
- [ ] Object and depth views with correction, subject choice and front-to-back order
- [ ] Calibration and validation workflow with corner placement
- [ ] Desktop build

## Open questions

- One UI codebase for both targets, or a web UI wrapped for desktop? See the
  recommendation above.
- How fast must a preview be to feel interactive, and how small an image
  still shows what a control does?
- Where do a browser user's library and calibration live between visits?
