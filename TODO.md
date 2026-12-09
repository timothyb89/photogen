# TODO

The state of each area in one line. Details, task lists and open questions
are in the linked plan. The order of work is in
[docs/roadmap.md](docs/roadmap.md).

Last updated: 2026-12-09. Overall: 54 of 119 tasks done.

## Areas

| Area | Goal | Tasks | Headline measure | Plan |
|---|---|---|---|---|
| Optical model | Predict the color of any stack of filament layers. | 5 / 7 | Predicted vs printed mixes: 2.3 mean (2.5 held out) | [plan](docs/features/optical-model.md) |
| Calibration | Measure a filament's real optics from a photo of a printed chart. | 9 / 15 | 4 of 21 owned filaments measured, from 2 charts photographed the old way | [plan](docs/features/calibration.md) |
| Validation | Check that measured optics predict mixed stacks on a real print. | 7 / 10 | 68 mixes: mean 2.3; printed photos: 4.7 (first print), 2.0 to 3.0 (four panels) | [plan](docs/features/validation.md) |
| Flat mode | Plan a level-topped print with color mixed through thin layers. | 7 / 11 | 1 photo and 3 test panels printed; the control panel is 3.5 from the source as seen, the first print's crop 12.5 | [plan](docs/features/flat-mode.md) |
| Relief mode | Plan a print whose height carries the tones, with color by region. | 5 / 10 | 1 panel printed: matches its prediction to 2.3 and the source to 3.4, level with flat | [plan](docs/features/relief-mode.md) |
| Tone and detail | Fit tones to the printable range while keeping contrast and texture. | 6 / 9 | Planning in as-viewed color brought a printed crop from 12.5 to 3.5 from the source, as measured; unjudged by eye | [plan](docs/features/tone-and-detail.md) |
| Filament library | Hold filament data and suggest sets for an image. | 4 / 7 | Suggestions cover flat mode only | [plan](docs/features/filament-library.md) |
| Export and printers | Hand the slicer a file that prints as planned. | 7 / 10 | 2 charts, 1 photo and a four-panel test sheet printed; 1 printer profile | [plan](docs/features/export.md) |
| Manual swaps | Use more filaments than toolheads through planned swaps. | 0 / 3 | Not started | [plan](docs/features/manual-swaps.md) |
| Depth and texture | Shape prints by the scene's depth and objects: texture, objects on planes, cutouts. | 0 / 19 | Planned in stages; nothing built | [plan](docs/features/depth-and-texture.md) |
| User interface | Offer the tool on desktop and in the browser. | 1 / 13 | Core builds for the browser; planned in stages; no UI | [plan](docs/features/ui.md) |
| Infrastructure | Keep the repository checked, licensed and documented. | 3 / 5 | 101 tests pass; committed; no license files | [plan](docs/features/infrastructure.md) |

## Now

- Take the user's judgment of the four printed panels and set defaults by it: covering, detail, relief against flat. ([flat](docs/features/flat-mode.md), [relief](docs/features/relief-mode.md), [tone and detail](docs/features/tone-and-detail.md))
- Put charts and prints under one light: re-photograph both charts and the first print with the tripod and ring light, then refit. ([calibration](docs/features/calibration.md), [validation](docs/features/validation.md))
- Alongside, needing no print: move the pipeline `simulate` runs into the core as one planning job, which the UI and the depth work both build on. ([UI](docs/features/ui.md))

## Next

- Maps beside the image as planner inputs, then cutouts, which no print result can change. ([depth and texture](docs/features/depth-and-texture.md))
- Browser bindings for the planning job and a first planning screen, once the UI approach is chosen. ([UI](docs/features/ui.md))
- Make the next sheet carry feature panels beside its calibration ones: depth texture under flat color, and two planes. ([depth and texture](docs/features/depth-and-texture.md))
- Build the single detail control, set by what the sheet's detail panel shows. ([tone and detail](docs/features/tone-and-detail.md))
- Account for light spreading between small regions, which the detailed panel shows the model lacks. ([flat](docs/features/flat-mode.md))
- Design one chart that carries both steps and mixes. ([calibration](docs/features/calibration.md))

## Waiting on the user

- How the four panels look in the hand: the control beside the first print, the covered highlights, the extra detail, and relief against flat. ([findings](docs/findings.md))
- Three photos with the new setup, no printing: the step chart, the validation chart and the first print. ([calibration](docs/features/calibration.md))
- The UI approach: a web front end wrapped for desktop (recommended), or an all-Rust UI. ([UI](docs/features/ui.md))
- Which depth and segmentation models to adopt, and whether model files are shipped or fetched. ([depth and texture](docs/features/depth-and-texture.md))
- Which feature panels the next sheet should carry. ([roadmap](docs/roadmap.md))
- Whether to commit the 36 MB of test images. ([infrastructure](docs/features/infrastructure.md))
- Optional: a second photo of the validation chart under more diffuse light, to measure glare. ([validation](docs/features/validation.md))
- A copyright holder for the license files. ([infrastructure](docs/features/infrastructure.md))
- Whether an LGPL raw decoder is acceptable in the main tool. ([calibration](docs/features/calibration.md))
- TD1S readings of the four charted filaments, once it arrives. ([filament library](docs/features/filament-library.md))
