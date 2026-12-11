# Filament library and suggestions

Where filament data comes from, and choosing a set of filaments for an
image.

**Status:** the tool keeps a library of its own, built by hand or brought
in from HueForge's, and flat-mode suggestions work for a whole image, a
crop or a cutout's subject, from the command line and the desktop screen,
which also manages the library. A TD1S meter is read into the library from
the command line and the desktop screen, written and tested against a
stand-in only: the meter has not yet been plugged into this machine. A
library to start from is planned.
**Code:** `filament.rs`, `suggest.rs`; library files in `photogen-io`; the
meter in `photogen-td1s`; CLI `filaments`, `library` (with `read`), `td1s`
and `suggest`; in the app, `library.rs`, `suggestions.rs`,
`app/filaments.rs` and `app/meter.rs`.

## How it works

- **The user's own library.** A JSON file of photogen's own: brand, name,
  material, color, TD and owned flag for each filament, and any readings
  of it by a TD1S meter (see [TD1S](#td1s) below), kept as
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
  ([findings](../findings.md), 2026-12-09). That was a prediction from
  library values, and charting four of those filaments overturned it
  (2026-12-10): the set suggested first then (Cotton White, Army Dark
  Green, Panchroma Purple, Panchroma Orange) goes from 4.6 to 9.9 on the
  whole photo, because the opaque three hide in a layer or two and cannot
  blend. With measured optics the best set for the faces and for the dog
  is Charcoal Black, Cotton White, Translucent Magenta and Translucent
  Yellow (4.5 to 4.6 on the faces photo, against 7.4 for the first four
  charted), every one of them measured.
- In the desktop screen, sets of four from the 22 owned filaments are
  ranked for the frog in 0.4 to 0.5 s, the same sets and scores as
  `photogen suggest` ([findings](../findings.md), 2026-12-09).
- Reading the TD1S is built but untried on the device. On this machine,
  without the meter, `photogen td1s` lists the seven serial ports in
  0.35 s, opening none, and says no port is a TD1S; readings replayed from
  a file and fed to the screen by a stand-in are kept and used as designed
  ([findings](../findings.md), 2026-12-10).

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
- **The TD1S has not been read by this tool yet.** Finding its port by USB
  ids, raising DTR and RTS, and the line format all come from an
  unofficial reader of it and are untested against the device; the code
  was tested against stand-ins (chunks of bytes, a replayed file). On
  this Windows machine the port listing gives Bluetooth ports as
  "unknown", not "Bluetooth".
- A line counts as ended at `\n` or `\r`. A meter that ends its lines some
  other way is heard only every 4096 bytes; `--raw` shows the bytes as they
  come, and a timeout says what arrived with no line ending.
- Readings are kept per product (brand and name), not per spool.
- In a browser the meter is not read; the library window says so. Reading
  it over Web Serial is a task under [UI](ui.md).

## TD1S

The user has a BIQU AJAX TD1S, which reports a color and a TD per
filament in seconds, over USB serial as well as on its screen.

**What is known of it** comes from reading an unofficial MIT-licensed
reader (`j-mak/biqu-td1s`), not from the maker or the device
([findings](../findings.md), 2026-12-10): a USB serial device, vendor
0xE4B2, product 0x0045, at 115200 baud, sending lines of text. A reading is
a comma-separated line of at least six fields, the fifth the TD and the
sixth six hex digits of color, with or without `#`
(`5856212600,,,,3.7,7A2938`). What the first four fields mean is not known,
so the whole line is kept. Lines without a comma, such as `clearScreen`,
are messages for its own screen and ignored.

**How it is read** (`photogen-td1s`). Parsing a line, and splitting bytes
into lines however they arrive, is pure and builds for the browser. With
the default `serial` feature, the meter's port is found among the ports
the system lists (through `serialport`, MPL-2.0, without `libudev`) by its
USB ids; no port is opened to look, since Bluetooth links appear as serial
ports and can hang when opened. A port can always be named instead. The
port is opened at 115200 baud and DTR and RTS are raised, since many USB
serial devices send only while DTR is up. Each reading is stamped with the
time it came (RFC 3339, UTC).

**Kept with the filament.** A filament in photogen's own library holds a
list of readings, oldest first: TD, color, when, and the line as sent.
They sit beside its color and TD and change neither: planning reads only
color, TD and measured optics, and a library changed only in its readings
is not planned again on the desktop screen. A reading becomes the
filament's color and TD only when the user says so (`--use`, or "Use").
Charted filaments keep their measured optics from `calibration.json`
either way. A library without readings is written exactly as before, and
files written before readings were kept read unchanged.

**From the command line.**

- `photogen td1s` finds the meter, waits, and prints each reading;
  `--port`, `--once`, `--timeout SECONDS`, and `--raw`, which shows every
  chunk of bytes received and every message on the error stream.
  `--replay FILE` reads what a meter sent from a file instead.
- `photogen library read "NAME" ["NAME"…]` goes through filaments in the
  order given: for each it says which to push through, waits for a
  reading, prints it beside the library's TD and color with the TD's
  difference and the color difference, keeps it, and saves the library
  before the next. `--use` also takes each as the filament's color and TD.
  Every name is checked before the first reading. It works on photogen's
  own library; with none yet, it says to import one first.
- `photogen filaments` and the library commands add `(N TD1S readings,
  latest TD … #…)` to a filament with readings, and nothing otherwise.

**In the desktop screen**, see [UI](ui.md): the library window's TD1S row
says whether the meter is found and on which port, readings go to the
filament whose form is open or to the one chosen in the list, are kept at
once, and "Use as its color and TD" takes one with a click.

**Planned use:**

1. Read the four charted filaments with it, and the four on the charts now
   printing, and compare with their measured optics.
2. Tune the conversion from color and TD to optics against their fitted
   values (tracked under [optical model](optical-model.md)).
3. Use it to give every spool better-than-library values, so suggestions can
   cover the whole library without a chart per four filaments.

Still unknown: whether its color is read through the strand or off a
surface, which decides how its hex values relate to the model's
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
- [x] TD1S readings kept with a filament in photogen's library, beside its color and TD, taken as them only when asked
- [x] Read the TD1S from the command line: `photogen td1s`, and `photogen library read` for several filaments in one run
- [x] Read the TD1S into the library from the desktop screen's library window
- [ ] The TD1S read by this tool on the device itself: port found by USB ids, line format confirmed
- [ ] The four charted filaments, and the four on the charts now printing, read with the TD1S and compared with their measured optics
- [ ] TD1S readings per spool rather than per product, if batches turn out to differ
- [ ] Have suggestions explain trade-offs (for example CMY with a black or white key against a set picked for the image)

## Open questions

- Should measurements be per spool rather than per product? Batches differ.
