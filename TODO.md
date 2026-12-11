# TODO

The state of each area in one line. Details, task lists and open questions
are in the linked plan. The order of work is in
[docs/roadmap.md](docs/roadmap.md).

Last updated: 2026-12-10. Overall: 153 of 224 tasks done.

## Areas

| Area | Goal | Tasks | Headline measure | Plan |
|---|---|---|---|---|
| Optical model | Predict the color of any stack of filament layers. | 5 / 7 | Predicted vs printed mixes: 1.9 mean, 95% under 3.8, from optics that had not seen them | [plan](docs/features/optical-model.md) |
| Calibration | Measure a filament's real optics from a photo of a printed chart. | 11 / 17 | 8 of 21 owned filaments measured, from 4 charts and a printed sheet under one light; one set of optics fits all five photos to 0.7 to 1.4 | [plan](docs/features/calibration.md) |
| Validation | Check that measured optics predict mixed stacks on a real print. | 9 / 11 | 68 mixes: mean 1.9 held out; printed photos: 4.0 (first print), 1.6 to 3.1 (four panels), 2.0 (a level panel the calibration had not seen) | [plan](docs/features/validation.md) |
| Flat mode | Plan a level-topped print with color mixed through thin layers. | 8 / 12 | 1 photo and 3 test panels printed and judged; the defaults stand | [plan](docs/features/flat-mode.md) |
| Relief mode | Plan a print whose height carries the tones, with color by region. | 6 / 10 | 1 panel printed: matches its prediction to 2.0, but judged odd and worse at blending color; not the default | [plan](docs/features/relief-mode.md) |
| Tone and detail | Fit tones to the printable range while keeping contrast and texture. | 8 / 11 | Planning in as-viewed color looks about the same to the user; less smoothing looks worse at 0.4 mm | [plan](docs/features/tone-and-detail.md) |
| Filament library | Hold filament data and suggest sets for an image. | 12 / 17 | The tool keeps its own library, managed from the CLI or the desktop screen, with HueForge as an import and TD1S readings kept beside each filament's values; the meter is read, and a filament takes only the median of three readings that agree (one spool: 6 of 8 agreed, 2 set aside); suggestions cover flat mode only, rank the frog's sets in 0.5 s in the screen, and predict the charted four turn skin green | [plan](docs/features/filament-library.md) |
| Export and printers | Hand the slicer a file that prints as planned. | 7 / 9 | 2 charts, 1 photo and two four-panel test sheets printed; 1 printer profile | [plan](docs/features/export.md) |
| Manual swaps | Use more filaments than toolheads through planned swaps. | 0 / 3 | Not started | [plan](docs/features/manual-swaps.md) |
| Depth and texture | Shape prints by the scene's depth and objects: texture, objects on planes, cutouts. | 55 / 77 | Texture from depth is printed and liked: color holds (1.8 to 3.3 from prediction, level 2.0), and at 3 mm, with steep parts as cliffs on the picture's edges, the printed frog cutout is "quite good"; cutouts work from a mask, sized by the subject, with a border and a smooth printed outline, and three are printed; a textured cutout now spans its subject's own relief (the printed relief in 31 layers instead of 43, 123 tool changes instead of 141) with a border that costs no tool changes, has no notch and ramps gently where the subject steps (no step over 2 layers, against 17), and the total height is shown; a cutout can hang by a round hole or a loop joined without a step (the frog's loop climbs at most 1 layer a pixel and costs no tool changes at 2.1 mm), not yet printed; the tool makes both maps itself on the desktop, from the CLI or the screen (a mask in 24 s); clicking on objects is settled as MobileSAM, which the tool runs from the CLI (`photogen object`) with the helper's guess in all eight test clicks and masks within 0.22% of its pixels (encoder 0.7 s, a click 45 ms), and in the desktop screen the subject is picked by clicking it, its tint 0.05 to 0.3 s after a click (several objects to come); clicked objects stand on levels of their own from the CLI (`--level`), with texture over each, cut out or not, at three times the level print's tool changes for the frog's three levels (60 against 20), not printed | [plan](docs/features/depth-and-texture.md) |
| User interface | Offer the tool on desktop and in the browser. | 29 / 44 | A desktop planning screen plans, shows and exports what `simulate` does, with the same numbers, shows the print in 3D, suggests filament sets, manages the library, makes depth maps and subject masks and picks the subject by clicking it (1.2 s to the first tint on a new photo, untried with a mouse); the same screen runs in a browser with the same numbers and 3MF, planning the frog in a web worker (3.2 to 8.2 s in headless Chrome) while the page shows the stage and can stop it | [plan](docs/features/ui.md) |
| Infrastructure | Keep the repository checked, licensed and documented. | 3 / 6 | 310 tests pass; committed; no license or notices files | [plan](docs/features/infrastructure.md) |

## Now

- Print the frog cutout again, at 2.1 mm with the gentle border, as a keychain with a tab or a hole (`frog-tab.3mf`, `frog-hole.3mf`, made by `simulate --hang tab|hole`), and judge whether the border catches, how strong the tab is and how the join feels; the ring looked easy to snap off in the slicer. ([depth and texture](docs/features/depth-and-texture.md))

## Next

- Objects on levels in the desktop screen: click an object, set its height, see the levels; the core and the CLI plan them now. ([depth and texture](docs/features/depth-and-texture.md))
- Editing by hand what the models give. ([depth and texture](docs/features/depth-and-texture.md))
- Print taller texture on an image that suits it better than the frog; the user's dog photo, cut out, is their candidate. ([depth and texture](docs/features/depth-and-texture.md))
- Reshape depth so a subject stands out and has form of its own. ([depth and texture](docs/features/depth-and-texture.md))
- A 0.2 mm nozzle trial of the frog crop, later: the user expects it to lengthen prints substantially. ([tone and detail](docs/features/tone-and-detail.md), [export](docs/features/export.md))
- A second image at 0.4 mm, to check that the frog's lessons hold: one of the user's photos with Charcoal Black, Cotton White, Translucent Magenta and Translucent Yellow, all measured now. ([calibration](docs/features/calibration.md), [filament library](docs/features/filament-library.md))
- Remove glare by place in the frame from readings of dark tones. ([validation](docs/features/validation.md))
- Account for light spreading between small regions, which the detailed panel shows the model lacks. ([flat](docs/features/flat-mode.md))
- Design one chart that carries both steps and mixes. ([calibration](docs/features/calibration.md))

## Waiting on the user

- Objects on levels, planned from the command line and not printed: whether to print the frog on levels (leaf 1 mm, frog 2 mm, or as a cutout with the frog 1 mm up) to judge the cut-paper look, and whether the agent's choices stand: a later mask lies on top, one texture height for every level over each level's own depth, the ground textured too, and parts under 1.2 mm or 4 mm² joined to their surroundings. Levels further apart than five layers multiply the tool changes. ([depth and texture](docs/features/depth-and-texture.md), [roadmap](docs/roadmap.md))
- Whether the tab should replace the ring as what "a loop" means (recommended: yes), and after printing a keychain: whether its least height (1.6 mm with the base, so taller than a level piece), its being left out of the width asked for when sized by the subject, its 2 mm wall and 2.5 mm fillets, and the hole's 1.2 mm wall are right. ([depth and texture](docs/features/depth-and-texture.md))
- A look at the reworked desktop screen: the toolbar, the statistics panel that starts closed, the crop tool, the checkerboard behind cutouts, the 3D view, the filament screen ("Suggest…" and "Manage…"; your first change there makes your own library from HueForge's), and "Make", "Find" and "Pick…" on the depth map and subject mask rows (try "Find" after cropping to the subject; in "Pick…" a click says "this is it", a right-click or Shift-click "not this", Smaller and Larger step through the model's guesses, and "Use" takes it; nobody has tried it with a mouse yet). Optionally the browser page, built and served as ui.md says under "In a browser": it now plans in a worker, so it stays live and has a Stop button (the desktop has one too). ([UI](docs/features/ui.md))
- Optional: which owned filaments to chart next. None is needed for the next print: the best set for your photos (Charcoal Black, Cotton White, Translucent Magenta, Translucent Yellow) is measured. Sets just below it lean on Panchroma Yellow, Panchroma Black, Army Blue and Translucent Natural. ([filament library](docs/features/filament-library.md))
- Optional: a photo of the first print with the new setup, to tell how much of its larger error was the old photo. ([validation](docs/features/validation.md))
- Whether MobileSAM may ship and be fetched on first use, for clicking on objects (code Apache-2.0, weights tagged MIT, trained on a 1% sample of SA-1B, "research purposes only"); runner-up SAM 2 tiny. `photogen object` and the screen's "Pick…" already fetch it on first use, as the other models are fetched. ([depth and texture](docs/features/depth-and-texture.md), [roadmap](docs/roadmap.md))
- Whether a library to start from may ship makers' published colors and TDs (Polymaker's sheet, for one), for people with no HueForge library. ([filament library](docs/features/filament-library.md))
- Whether to commit the 36 MB of test images. ([infrastructure](docs/features/infrastructure.md))
- A copyright holder for the license files. ([infrastructure](docs/features/infrastructure.md))
- Optional: whether a mask in about 8 s instead of 24 s is worth moving the models to ONNX Runtime, which brings a 360 MB prebuilt native library; not recommended for now. ([depth and texture](docs/features/depth-and-texture.md))
- TD1S readings of the four charted filaments and the four on the two charts read on 2026-12-10 (Army Dark Green, Translucent Magenta, Panchroma Orange, Panchroma Purple): `photogen library import --owned-only` if you have no library of your own yet, then `photogen library read "charcoal black" "cotton white" "translucent yellow" "translucent cyan"` plus the other four. Each spool is asked for until three readings agree (far-off ones are set aside; `s` skips, `a` accepts what agrees); `--use` would take the agreed value. The desktop screen's "Manage…" window does the same. Say whether any spool will not settle, which would mean the tolerances are too tight for it. ([filament library](docs/features/filament-library.md))
