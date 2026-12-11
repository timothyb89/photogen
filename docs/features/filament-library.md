# Filament library and suggestions

Where filament data comes from, and choosing a set of filaments for an
image.

**Status:** the tool keeps a library of its own, built by hand or brought
in from HueForge's, and flat-mode suggestions work for a whole image, a
crop or a cutout's subject, from the command line and the desktop screen,
which also manages the library. A library to start from and TD1S support
are planned.
**Code:** `filament.rs`, `suggest.rs`; library files in `photogen-io`; CLI
`filaments`, `library` and `suggest`; in the app, `library.rs`,
`suggestions.rs` and `app/filaments.rs`.

## How it works

- **The user's own library.** A JSON file of photogen's own: brand, name,
  material, color, TD and owned flag for each filament, kept as
  `library.json` in photogen's settings folder (`%APPDATA%\photogen` on
  Windows) or wherever `PHOTOGEN_LIBRARY` names. `photogen library add`,
  `set` and `remove` change it and `photogen library path` says where it
  is. Two filaments of one brand and name are refused. The desktop
  screen's library window does the same, and imports, by the same rules
  ([UI](ui.md)).
- **HueForge as an import.** `photogen library import [FILE]` brings in
  the filaments of a HueForge library (`personal_library.json`, HueForge's
  own by default, or a vendor file) that the user's library lacks, all of
  them or only the owned ones. Filaments already there keep their values.
  HueForge's files are only read: a file that is not photogen's own is
  never written over.
- **Which library is read.** Every command and the desktop screen read
  either form, from `--library` if given, else the user's own library,
  else HueForge's personal library if there is one. With none of those
  the tool says how to start one.
- **Lookup.** Filaments are named on the command line by any unambiguous
  part of "Brand Name".
- **Calibration overlay.** Measured optics from `calibration.json` attach to
  filaments by brand and name. See [calibration](calibration.md).
- **Suggestions.** `photogen suggest` tries every set of the requested size
  (default: the printer's tool count) from owned filaments, plans a small
  version of the image with each in flat mode, and ranks sets by mean color
  error. `--require` pins filaments into every set. `--crop` judges only
  part of the image, and `--keep` with a subject mask judges only the
  subject, for a print that will be cut out to it. The desktop screen's
  "Suggest…" runs the same ranking for the image, crop and subject on
  screen and plans a listed set with one click.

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
- On three of the user's own photos the charted four are predicted to
  turn faces and a white dog green (faces off by 9.9, shifted 8.2 toward
  green), where sets with Army Dark Green and an orange, purple, yellow
  or magenta are predicted at 2.9 on the faces with no shift
  ([findings](../findings.md), 2026-12-09). Those filaments are not
  charted, so this is a prediction from library values.
- In the desktop screen, sets of four from the 22 owned filaments are
  ranked for the frog in 0.4 to 0.5 s, the same sets and scores as
  `photogen suggest` ([findings](../findings.md), 2026-12-09).

## Known limits

- Suggestions score flat mode only, and mostly from unmeasured filaments.
- Someone starting with no library must type in each filament's color and
  TD. Nothing ships with the tool to start from; whether a maker's
  published values may be shipped is the user's decision.
- An import never updates a filament that is already there, and a
  filament's measured optics still live apart, in `calibration.json`.
- Suggestions do not explain themselves (why this set, what it gives up).
- A ranking cannot be stopped part way, so the desktop screen lets one of
  changed inputs finish and drops its result.
- Renaming a filament leaves its measured optics behind in
  `calibration.json`, which finds filaments by brand and name.
- A suggestion's score comes from a 32-pixel sample with no smoothing, so
  it runs below what `simulate` reports for the same set (3.1 against 4.6
  on one photo).
- Suggestions try every member of a set as the base and often choose a
  translucent or colored one. Nothing printed supports that yet.

## TD1S

The user has a BIQU AJAX TD1S, which reports a color and a TD per
filament in seconds, over USB serial as well as on its screen. Nothing is
read with it yet. Planned use:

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
- [x] Judge suggestions by a crop or by a cutout's subject
- [x] photogen's own library file, so filaments can be added, changed and removed without HueForge
- [x] HueForge's library as something to import from, never written to
- [ ] A library to start from for someone with no files, if makers' published values may be shipped
- [ ] Import TD1S readings and record them per spool
- [ ] Have suggestions explain trade-offs (for example CMY with a black or white key against a set picked for the image)

## Open questions

- Should measurements be per spool rather than per product? Batches differ.
