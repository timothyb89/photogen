# TODO

The state of each area in one line. Details, task lists and open questions
are in the linked plan. The order of work is in
[docs/roadmap.md](docs/roadmap.md).

Last updated: 2026-12-09. Overall: 61 of 122 tasks done.

## Areas

| Area | Goal | Tasks | Headline measure | Plan |
|---|---|---|---|---|
| Optical model | Predict the color of any stack of filament layers. | 5 / 7 | Predicted vs printed mixes: 1.9 mean, 95% under 3.8, from optics that had not seen them | [plan](docs/features/optical-model.md) |
| Calibration | Measure a filament's real optics from a photo of a printed chart. | 10 / 15 | 4 of 21 owned filaments measured, from 2 charts and a printed sheet under one light | [plan](docs/features/calibration.md) |
| Validation | Check that measured optics predict mixed stacks on a real print. | 8 / 10 | 68 mixes: mean 1.9 held out; printed photos: 4.0 (first print), 1.6 to 3.1 (four panels) | [plan](docs/features/validation.md) |
| Flat mode | Plan a level-topped print with color mixed through thin layers. | 8 / 12 | 1 photo and 3 test panels printed and judged; the defaults stand | [plan](docs/features/flat-mode.md) |
| Relief mode | Plan a print whose height carries the tones, with color by region. | 6 / 10 | 1 panel printed: matches its prediction to 2.0, but judged odd and worse at blending color; not the default | [plan](docs/features/relief-mode.md) |
| Tone and detail | Fit tones to the printable range while keeping contrast and texture. | 8 / 11 | Planning in as-viewed color looks about the same to the user; less smoothing looks worse at 0.4 mm | [plan](docs/features/tone-and-detail.md) |
| Filament library | Hold filament data and suggest sets for an image. | 4 / 7 | Suggestions cover flat mode only | [plan](docs/features/filament-library.md) |
| Export and printers | Hand the slicer a file that prints as planned. | 7 / 9 | 2 charts, 1 photo and a four-panel test sheet printed; 1 printer profile | [plan](docs/features/export.md) |
| Manual swaps | Use more filaments than toolheads through planned swaps. | 0 / 3 | Not started | [plan](docs/features/manual-swaps.md) |
| Depth and texture | Shape prints by the scene's depth and objects: texture, objects on planes, cutouts. | 0 / 20 | Planned in stages, nothing built; where the user sees relief becoming worthwhile | [plan](docs/features/depth-and-texture.md) |
| User interface | Offer the tool on desktop and in the browser. | 2 / 13 | Core builds for the browser; approach chosen (all-Rust, egui); no UI | [plan](docs/features/ui.md) |
| Infrastructure | Keep the repository checked, licensed and documented. | 3 / 5 | 101 tests pass; committed; no license files | [plan](docs/features/infrastructure.md) |

## Now

- Move the pipeline `simulate` runs into the core as one planning job, which the UI and the depth work both build on. ([UI](docs/features/ui.md))

## Next

- Maps beside the image as planner inputs, then depth texture under flat color, for a panel on the next sheet. ([depth and texture](docs/features/depth-and-texture.md))
- A desktop planning screen in egui over the planning job. ([UI](docs/features/ui.md))
- Cutouts, which no print result can change. ([depth and texture](docs/features/depth-and-texture.md))
- Prepare a 0.2 mm nozzle trial of the frog crop, with and without extra detail, if the user wants it: size the frame in mm and check the photo's resolution first. ([tone and detail](docs/features/tone-and-detail.md), [export](docs/features/export.md))
- A second image at 0.4 mm, to check that the frog's lessons hold; it can be the next sheet's image, and likely needs more filaments charted. ([calibration](docs/features/calibration.md))
- Find why identical dark stacks read differently across one photo. ([validation](docs/features/validation.md))
- Account for light spreading between small regions, which the detailed panel shows the model lacks. ([flat](docs/features/flat-mode.md))
- Design one chart that carries both steps and mixes. ([calibration](docs/features/calibration.md))

## Waiting on the user

- What the next print is: a 0.2 mm nozzle trial, which needs no new features, or the next 0.4 mm sheet, which waits on depth texture. ([roadmap](docs/roadmap.md))
- Which owned filaments to chart next; suggested: Translucent Magenta, Translucent Natural, Panchroma Black and Panchroma Yellow. No new filament is recommended. ([filament library](docs/features/filament-library.md))
- Optional: a photo of the first print with the new setup, to tell how much of its larger error was the old photo. ([validation](docs/features/validation.md))
- Whether to commit the 36 MB of test images. ([infrastructure](docs/features/infrastructure.md))
- A copyright holder for the license files. ([infrastructure](docs/features/infrastructure.md))
- Whether an LGPL raw decoder is acceptable in the main tool; recommended yes, as an optional feature outside the core. ([calibration](docs/features/calibration.md))
- TD1S readings of the four charted filaments, once it arrives. ([filament library](docs/features/filament-library.md))
