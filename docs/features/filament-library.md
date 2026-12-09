# Filament library and suggestions

Where filament data comes from, and choosing a set of filaments for an
image.

**Status:** HueForge import and flat-mode suggestions work; own-library
management and TD1S support are planned.
**Code:** `filament.rs`, `suggest.rs`, CLI `filaments` and `suggest`.

## How it works

- **Import.** A HueForge library file (`personal_library.json` or a vendor
  file) is read as is: brand, name, material, color, TD, owned flag. By
  default the CLI reads HueForge's own personal library from `%APPDATA%`.
- **Lookup.** Filaments are named on the command line by any unambiguous
  part of "Brand Name".
- **Calibration overlay.** Measured optics from `calibration.json` attach to
  filaments by brand and name. See [calibration](calibration.md).
- **Suggestions.** `photogen suggest` tries every set of the requested size
  (default: the printer's tool count) from owned filaments, plans a small
  version of the image with each in flat mode, and ranks sets by mean color
  error. `--require` pins filaments into every set.

## Results

- The user's library has 22 owned PLA filaments; 4 are measured.
- By the model on Polymaker's published values, and leaving aside a
  fluorescent yellow it cannot judge, no other plain Polymaker PLA color
  would improve the best set of four for any of the four test
  images by more than 0.5 ([findings](../findings.md), 2026-12-09). This is
  a prediction from vendor values, which are a weak guide. The library is
  short of measurements, not colors.
- Library values are a weak guide: from them alone the model misses a
  printed chart by 18% reflectance ([findings](../findings.md)).

## Known limits

- Suggestions score flat mode only, and mostly from unmeasured filaments.
- There is no way to add or edit filaments except through HueForge.
- Suggestions do not explain themselves (why this set, what it gives up).

## TD1S

The user has a BIQU AJAX TD1S on order, which reports a color and a TD per
filament in seconds. Planned use:

1. Measure the four charted filaments with it.
2. Tune the conversion from color and TD to optics against their fitted
   values (tracked under [optical model](optical-model.md)).
3. Use it to give every spool better-than-library values, so suggestions can
   cover the whole library without a chart per four filaments.

Unknown until it arrives: whether its color is read through the strand or
off a surface, which decides how its hex values relate to the model's
thick-sample color.

## Tasks

- [x] Import HueForge library files
- [x] Filament lookup by name
- [x] Rank filament sets for an image (flat mode)
- [x] Overlay measured optics by brand and name
- [ ] photogen's own library file, so filaments can be added without HueForge
- [ ] Import TD1S readings and record them per spool
- [ ] Have suggestions explain trade-offs (for example CMY with a black or white key against a set picked for the image)

## Open questions

- Should measurements be per spool rather than per product? Batches differ.
