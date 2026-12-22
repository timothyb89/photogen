# Filament library and suggestions

Where filament data comes from, and choosing a set of filaments for an
image.

**Status:** the tool keeps a library of its own, built by hand or brought
in from HueForge's, and flat-mode suggestions work for a whole image, a
crop or a cutout's subject, from the command line and the desktop screen,
which also manages the library. A TD1S meter is read into the library from
the command line and the desktop screen; the user has read 20 filaments
with it, and since two of one spool's first eight readings were far off, a
filament takes a value from it only once three readings agree, its TD
alone or its color too. Its TD agrees with the charts and with
Polymaker's; its color is not a thick sample's. A library's filaments can
be brought up to the maker's published values, or a meter's TD where the
maker lists none, each change listed first. Someone
with no library is taken by a set-up guide to HueForge's library or to
Polymaker's published colors and TDs for 193 filaments, which ship inside
the tool, and ticks the ones they have.
**Code:** `filament.rs`, `suggest.rs`; library files, Polymaker's list
(`data/polymaker.json`, with a note beside it), starting a library and
better values for one (`start.rs`) in `photogen-io`; the
meter in `photogen-td1s`; CLI `filaments`, `library` (with `read` and `update`), `td1s`
and `suggest`; in the app, `library.rs`, `suggestions.rs`,
`app/filaments.rs`, `app/meter.rs` and `app/wizard.rs`.

## How it works

- **Which values to trust.** A filament's color and TD can come from four
  places, and what the charts showed of each ([findings](../findings.md),
  2026-12-17 and 2026-12-18, ten charted filaments) orders them:

  | | Best | | | Last |
  |---|---|---|---|---|
  | Color | a chart's measured optics | the maker's published color | a library's (HueForge's) | a TD1S's |
  | TD | a chart's measured optics | the maker's published TD | a TD1S's settled TD | a library's (HueForge's) |

  A chart replaces color and TD both: planning uses its measured optics
  and reads neither. The maker's values come next for both. For TD the
  meter and the maker are as good as each other against the charts; the
  maker's goes first because the charts side with it on two of the three
  translucents where they part, the meter reads the most opaque colors at
  the bottom of its scale, and a published color and TD belong together.
  The meter's TD comes before a library's older one and is the only TD
  for a filament no maker's list has. The meter's color is last: it is
  the color of light through the strand.
- **Bringing a library up to them.** `photogen library update`, and
  "Update values…" in the screen's library window ([UI](ui.md)), list the
  filaments of the user's library whose color or TD would change by that
  order (`Published::better_values`): the maker's published color and TD
  for a filament the maker's list has, and the settled TD of its TD1S
  readings, never their color, for one it has not. A filament is taken
  for the maker's when its brand and name are, when it is a PolyTerra
  color the list has as "Matte" or "Satin" of that name, when it carries
  the same measured optics, or when it is filed under the maker's name as
  brand; never by its name alone (`Published::entry_for`). Nothing
  changes until asked: the command says what would change and `--apply`
  changes it, for every filament or the ones named. A charted filament is
  listed and marked: its swatch and listed TD change, its plans do not.
  Readings and the owned flag stay. A value the user typed by hand cannot
  be told from one that came with a library, so it is offered a change
  like any other, which is why each is listed first.
- **The user's own library.** A JSON file of photogen's own: brand, name,
  material, color, TD and owned flag for each filament, and any readings
  of it by a TD1S meter (see [TD1S](#td1s) below), kept as
  `library.json` in photogen's settings folder (`%APPDATA%\photogen` on
  Windows) or wherever `PHOTOGEN_LIBRARY` names. `photogen library add`,
  `set` and `remove` change it and `photogen library path` says where it
  is. Two filaments of one brand and name are refused. The desktop
  screen's library window does the same, and imports, by the same rules
  ([UI](ui.md)).
- **A maker's list to start from.** Polymaker's published color and TD
  for its filaments ship inside the tool (`photogen_io::start::polymaker`,
  read at build time from `crates/photogen-io/data/polymaker.json`): 193
  filaments in 16 product lines, all Panchroma and PolyTerra PLA and
  Panchroma CoPE, converted once from Polymaker's sheet `Hex and TD
  Info.xlsx` by rules recorded in [findings](../findings.md) (2026-12-11).
  Each keeps its product line and the sheet's other lines it was listed
  under (PolyTerra PLA for the matte colors), which the set-up guide filters
  by. None comes owned: the user ticks what they have ([UI](ui.md)). What
  is shown is the maker's figure, and the library window marks such a
  filament "maker's".
- **The measured filaments among them.** The ten filaments in
  `calibration.json` are Polymaker's, named there as HueForge names them.
  Six are named the same in Polymaker's list (Panchroma Translucent Cyan,
  Translucent Yellow, Purple, Orange, Yellow, Red); for the other four the calibration
  entry lists, by hand, the name Polymaker's list gives them
  (`also_named`): PolyTerra Charcoal Black, Cotton White and Army Dark
  Green as Panchroma Matte Charcoal Black, Matte Cotton White and Matte
  Army Dark Green, Polymaker Translucent Magenta as Panchroma Translucent
  Magenta. Measured optics attach by the entry's name or one it lists,
  exactly, never by a near match; a test holds the ten pairs and checks
  that no other filament of the list is marked. Those ten show the
  maker's color and TD and plan with the measured optics. A filament
  measured again (`photogen fit`, `calibrate`) keeps the other names its
  entry listed.
- **Starting a library.** Making a first library writes it where the
  user's belongs, with the project's measurements beside it as
  `calibration.json`, refusing if a library is there and leaving a
  calibration that is there as it is; the desktop screen then reads that
  calibration by default. In a browser both are kept in the page's storage.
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
  filaments by brand and name, or by another name the entry lists for
  itself. See [calibration](calibration.md).
- **Suggestions.** `photogen suggest` tries every set of the requested size
  (default: the printer's tool count) from owned filaments and ranks them
  by the mean color error of printing the image flat with each. The image
  is reduced to 256 pixels on its long side, about what a print holds, and
  1,024 pixels picked evenly from it are judged (`suggest::DETAIL_PX`), so
  that detail the size of a print's pixel counts. `--require` pins filaments into every set. `--crop` judges only
  part of the image, and `--keep` with a subject mask judges only the
  subject, for a print that will be cut out to it. A set is judged by the
  part of the picture it would print (`levels::printed_by`): where
  objects stand on levels with filaments of their own, the print's set is
  judged by the ground and the objects without, and an object's own set
  by that object where no later one lies over it. From the command line
  that is `--leave-out MASK` for each object the set does not print, with
  `--keep MASK` for an object's own set. The desktop screen's "Suggest…"
  runs the same ranking for the image, crop, subject and levels on
  screen and plans a listed set with one click.
- **What could be bought.** `photogen suggest --buy`, and "What could I
  buy?" in the screen's suggestions, also try filaments the user does not
  have (`suggest::buying`). Each is put in the place of each member of
  their twelve best sets in turn (`suggest::purchases`), and the best set
  found with it is given with its gain on their best set. Two lists come
  back:
  - **Polymaker's.** The plain colors of the shipped list, of the
    material most of their filaments are, that they do not have
    (`Published::to_buy`): 95 PLA colors before theirs are taken out, 72
    for the user's library. Silk, sparkle, marble, glow, neon and
    color-shifting lines are left out.
  - **A kind of filament, from any maker.** 192 imagined filaments
    (`suggest::imagined`): twelve hues, each at three lightnesses at
    full strength and two at half, and four greys, each at TD 1.2, 4 and
    10 mm. Each is named for what to look for (`suggest::describe`:
    "medium-TD black", "low-TD light teal"). The best three kinds are
    given, each with its color, TD and the two of Polymaker's most like
    it (`suggest::most_like`). Kinds the user has already, by the same
    description of their own filaments, are not given.
  A gain under 0.5 is said to be no reason to buy
  (`suggest::WORTHWHILE_GAIN`).

## Results

- The user's library has 26 owned PLA filaments; 10 are measured.
- Twenty filaments are read with the TD1S, the ten charted ones among
  them ([findings](../findings.md), 2026-12-17 and 2026-12-18). The
  meter's TD agrees with the charts as far as one number can: with the
  color right, it gives the charted stacks to 4.2, Polymaker's TD to 4.2,
  the user's library TD to 4.7 and the best single TD to 3.8. Its color
  is not a thick sample's (white reads #ffffff, a grey reads blue) and
  helps no estimate. The color, not the TD, is what an estimate lacks.
- **No source but the chart caught Panchroma Yellow and Red**
  ([findings](../findings.md), 2026-12-18). The library, Polymaker and
  the meter agree on their TDs (4.3 and 1.9, the meter 1.8) and the first
  two on their colors (#ffe800, #e72f1d); charted, Yellow is a golden
  #fdbb40 at TD 5.0 and Red a duller #c64435 at TD 0.8. A print planned
  from the published values missed its flower's colors by 22.5 in a
  photo; the charted optics predict that photo to 10.4.
- Polymaker's published values against the same charts: an estimate
  from its color and TD is 8.6 from the charted behaviour on average,
  from the user's library values (HueForge's) 10.1, from the meter's
  10.2; charted optics have predicted prints to about 2. Polymaker's
  differ from the user's library on the PolyTerra colors and two
  translucents and are the better there (Army Dark Green TD 0.1 for
  1.8). Its TD is a factor of 1.45 from the meter's on average, the
  library's 1.78.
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
- Polymaker's list as shipped: 193 filaments in 16 product lines, from
  381 of the sheet's 1,298 rows; 914 rows had no TD (93 product lines,
  every one that is not PLA or CoPE among them) and 3 no single color
  ([findings](../findings.md), 2026-12-11). Its ten measured filaments
  are found by name and plan with their measured optics (a test plans four
  of them both ways and gets different stacks).
- On one of the user's photos with its subject as a level, the ground
  and the subject are ranked different sets: translucent cyan, yellow and
  magenta with Cotton White for the ground (2.1), and for the subject
  sets that all hold a dark filament, among them Translucent Cyan,
  Charcoal Black and Translucent Magenta on Cotton White (5.0), charted
  throughout and three filaments in common with the ground's. Scores are
  the ranking's, with sixteen of 26 filaments unmeasured
  ([findings](../findings.md), 2026-12-22).
- The ranking used to judge the picture shrunk to 32 pixels, which
  averages small darks away: it put the four with no dark filament first
  for that subject at 3.5, where judging every pixel of 256 gives 5.5
  and puts sets with a dark ahead. The user had judged that set's
  contrast unimpressive. Picking 1,024 pixels at 256 comes within 0.1 of
  judging them all, in the same time ([findings](../findings.md),
  2026-12-22).
- In the desktop screen, sets of four from the 22 owned filaments are
  ranked for the frog in 0.4 to 0.5 s, the same sets and scores as
  `photogen suggest` ([findings](../findings.md), 2026-12-09).
- The TD1S was read by the tool for the first time on 2026-12-10, on
  Windows: found on COM14 by its USB ids, with DTR and RTS raised, sending
  the expected lines, two `clearScreen` before each reading. One spool
  (Translucent Cyan, library TD 5.3), read eight times: six readings at
  TD 5.3 to 5.4 within 1.3 of each other in color, two far off (TD 11.1
  and TD 100, both purplish). Settled, the six give TD 5.3, #2b72f5; that
  color is 14.5 from the library's #08abfb, as measured by the meter,
  which may read the strand differently from a thick sample
  ([findings](../findings.md), 2026-12-10).

## Known limits

- Suggestions score flat mode only, and mostly from unmeasured filaments.
- **The meter's color is not the color the model needs**: taken as a
  filament's color, a grey would be blue (#80a2f2) and white #ffffff.
  Taking the TD alone leaves the color; taking both is for a filament
  with no published color, and says so.
- **Updating cannot tell a typed value from an old one**, and it knows
  one maker: a filament of another maker's gets only a meter's TD. It
  rests on ten charted filaments, all Polymaker's.
- The only maker's list that ships is Polymaker's, and only its lines
  with a published TD: its PolyLite, PolyMax, ABS, PETG, TPU and other
  lines have none in the sheet and are left out. Its figures are the
  maker's, a weaker guide than a measurement.
- Polymaker's sheet lists three colors twice with different values (Matte
  Pastel Ice at TD 1.8 and 0.1; Satin Blue and Satin Black in color); the
  row under the line's own name was kept, which may not be the right one.
- A calibration file gets a filament's other names only by hand: a
  chart supplies none. Once written they are kept through later fits.
- An import never updates a filament that is already there, and a
  filament's measured optics still live apart, in `calibration.json`.
- Suggestions do not explain themselves (why this set, what it gives up).
- **What could be bought is a loose guide.** It is the model's prediction
  from a published or imagined color and TD, beside measured optics for
  the user's charted filaments, and vendor values predicted those poorly.
  A filament is tried only in the twelve best sets, not every set. An
  imagined kind need not exist as a product. A set with a filament from
  Polymaker's list can be planned from the screen only once it is in the
  user's library; an imagined one cannot. A filament of the user's under
  another brand's name than Polymaker's or PolyTerra's is offered as if
  they did not have it.
- A ranking cannot be stopped part way, so the desktop screen lets one of
  changed inputs finish and drops its result.
- Renaming a filament leaves its measured optics behind in
  `calibration.json`, which finds filaments by brand and name.
- A suggestion's score comes from 1,024 pixels with no smoothing or
  lightness fitting, so it runs below what `simulate` reports for the
  same set (5.0 against 6.4 on one photo's subject), and differences of
  0.1 between sets are within what picking pixels changes. The detail
  judged is fixed at 256 pixels, not the print's own size.
- The score is a mean, so it does not say what a set gives up: on a
  subject that needs five filaments, sets that lose its yellow, its cyan
  or some of its dark score within half a unit of each other
  ([findings](../findings.md), 2026-12-22).
- Suggestions try every member of a set as the base and often choose a
  translucent or colored one. Nothing printed supports that yet.
- **The meter gives far-off readings** at some rate: two of the first
  eight of one spool. Why is not known (a strand not fully in, or the
  meter). The agreement rule below keeps them out; its tolerances rest on
  that one spool and may need widening for others, especially very
  translucent or very dark ones.
- Verified with the meter only on Windows and only with one spool: finding
  it on Linux and macOS, losing it and finding it again, and the TD1S row
  driven by hand are untried. On Windows the port listing gives Bluetooth
  ports as "unknown", not "Bluetooth".
- What the line's first field means is a guess: it rises by about 1e9 a
  second, so perhaps the meter's clock in nanoseconds. The second to
  fourth fields were empty in every line seen.
- Readings are kept per product (brand and name), not per spool, and all
  of a filament's readings are judged together: a new spool of another
  batch must outnumber the old one's agreeing readings to settle.
- In a browser the meter is read over Web Serial only where the browser
  has it (Chrome, Edge and Opera on the desktop), and that has not been
  tried with the meter ([UI](ui.md)).

## TD1S

The user has a BIQU AJAX TD1S, which reports a color and a TD per
filament in seconds, over USB serial as well as on its screen.

**What is known of it** came first from an unofficial MIT-licensed reader
(`j-mak/biqu-td1s`), and the user's first run bore it out
([findings](../findings.md), 2026-12-10): a USB serial device, vendor
0xE4B2, product 0x0045, at 115200 baud, sending lines of text. A reading is
a comma-separated line of at least six fields, the fifth the TD and the
sixth six hex digits of color (`51805838229,,,,5.3,2B74F9`). What the first
four fields mean is not known, so the whole line is kept. Lines without a
comma, such as the two `clearScreen` that come before each reading, are
messages for its own screen and ignored. Its TD tops out at 100.

**Which readings count.** A filament's readings are judged together
(`filament::agreement`). Two readings agree when their TDs are within
0.2 mm or 5% of the larger, whichever is wider, and their colors within a
color difference of 3. The largest group of readings within tolerance of
one of them (of equal groups, the one around the latest) is the agreeing
group; the rest are **set aside**: kept in the file, shown, never used.
Once **three** agree the filament is **settled**, and its value is the
group's median: the lower middle TD, which is one the meter gave, and the
lower middle of each color channel. Only a settled value can become the
filament's color and TD. A reading at the ceiling, TD 100, is called
suspect wherever it is shown. The numbers, from the first spool read
(constants in `filament.rs`):

- **Three to agree:** two of the eight readings were far off; with three,
  two bad readings would have to agree with each other and with a good
  one to pass, and a third push of the strand costs seconds.
- **TD within 0.2 mm or 5%:** the meter gives TD in 0.1 mm steps and the
  six good readings spread over one step (5.3 to 5.4, 2%); 0.2 mm allows
  two steps, and 5%, 2.5 times that spread, covers translucent filaments
  whose TD runs to tens of mm. The outliers were 5.7 mm and more away.
- **Color within 3:** the six good readings were at most 1.3 apart; the
  nearer outlier was 15.2 from them. 3 is over twice the one and a fifth
  of the other.

Nothing is stored about agreement: it is worked out from the readings each
time, so libraries recorded before the rule load as they are and are
judged by it.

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
is not planned again on the desktop screen. The settled value becomes the
filament's TD, or its color and TD, only when the user says so
(`filament::Taken`; `--use-td` or `--use`, "Use its TD" or "Use its color
and TD"). Charted filaments keep their measured optics from
`calibration.json` either way. A library without readings is written exactly as before, and
files written before readings were kept read unchanged.

**From the command line.**

- `photogen td1s` finds the meter, waits, and prints each reading, a TD of
  100 marked "the meter's ceiling: suspect"; `--port`, `--once`,
  `--timeout SECONDS`; `--raw` shows each whole line as it completes,
  messages included, and `--bytes` the bytes as the port hands them over,
  however a line is split between them. `--replay FILE` reads what a
  meter sent from a file instead.
- `photogen library read "NAME" ["NAME"…]` goes through filaments in the
  order given, asking for each spool until three of its readings agree
  (`--agree N` for more). Every reading is kept and saved at once, and
  each is answered with how many agree and which are set aside, then
  "Push it through again". Once settled it prints the median beside the
  library's TD and color, with the TD's difference and the color
  difference. Typing `s` and Enter skips a filament, its readings kept;
  `a` and Enter accepts the largest agreeing group so far, however small.
  `--use-td` takes each settled or accepted TD as the filament's, its
  color left as it is; `--use` takes the color too, and its help says
  whose color that is. Every name is checked before the first reading. It works on
  photogen's own library; with none yet, it says to import one first.
- `photogen filaments` and the library commands add `(N TD1S readings: K
  agree on TD … #…, J set aside)` or `(N TD1S readings, not settled: K of
  3 agree)` to a filament with readings, and nothing otherwise.

**In the desktop screen**, see [UI](ui.md): the library window's TD1S row
says whether the meter is found and on which port, readings go to the
filament whose form is open or to the one chosen in the list and are kept
at once, the row says how many agree and marks a set-aside or suspect
reading, and "Use its TD" or "Use its color and TD" takes the median
with a click, disabled until three agree.

**Planned use:**

1. Read the four charted filaments with it, and the four on the charts now
   printing, and compare with their measured optics.
2. Tune the conversion from color and TD to optics against their fitted
   values (tracked under [optical model](optical-model.md)).
3. Use it to give every spool better-than-library values, so suggestions can
   cover the whole library without a chart per four filaments.

Its color reads as the color of light through the strand, by what it
gives for 14 filaments (see Results), not by anything published: it is
not the model's thick-sample color and should not be taken as one. The
first of these is done. The second would gain
little while the color is the larger error. For the third, the meter's
TD is worth taking where it differs from the library's; a filament's
color still needs a chart, or a way to measure a thick sample.

## Tasks

- [x] Import HueForge library files
- [x] Filament lookup by name
- [x] Rank filament sets for an image (flat mode)
- [x] Overlay measured optics by brand and name
- [x] Judge suggestions by a crop or by a cutout's subject
- [x] Judge each set by the part of the picture it prints, where objects on levels have filaments of their own
- [x] Judge sets on pixels at a print's detail, so that small darks count
- [ ] Judge sets at the print's own size in pixels, from its width and nozzle
- [x] photogen's own library file, so filaments can be added, changed and removed without HueForge
- [x] HueForge's library as something to import from, never written to
- [x] Polymaker's published colors and TDs shipped with the tool, converted from its sheet by recorded rules, none owned
- [x] The measured filaments (ten) found in Polymaker's list by deliberate, tested names, planning with their measured optics
- [x] A filament measured again keeps the other names its calibration entry was given by hand
- [ ] Other makers' published lists, where they publish TDs and may be shipped
- [ ] Polymaker's list brought up to date when the sheet changes, by the same rules
- [x] TD1S readings kept with a filament in photogen's library, beside its color and TD, taken as them only when asked
- [x] Read the TD1S from the command line: `photogen td1s`, and `photogen library read` for several filaments in one run
- [x] Read the TD1S into the library from the desktop screen's library window
- [x] The TD1S read by this tool on the device itself: port found by USB ids, line format confirmed
- [x] A far-off reading never becomes a filament's value: readings settle when three agree, the rest set aside
- [ ] The agreement tolerances checked on more spools, the very translucent and the very dark among them
- [x] The charted filaments (ten) read with the TD1S and compared with their measured optics
- [x] A settled reading taken as a filament's TD alone, its color left as it is unless asked for
- [x] Polymaker's published values compared with the meter's and the charts'
- [x] A library's filaments brought up to the maker's published color and TD, or a meter's TD where the maker lists none, listed first and changed only when asked (`photogen library update`)
- [ ] TD1S readings per spool rather than per product, if batches turn out to differ
- [x] Say which one filament of Polymaker's list would improve an image's best set most, and by how much
- [x] Say what kind of filament, a color and a TD from any maker, would improve it most
- [ ] Plan with a filament to buy from the screen without first adding it to the library
- [ ] Have suggestions explain trade-offs (for example CMY with a black or white key against a set picked for the image)

## Open questions

- Should measurements be per spool rather than per product? Batches differ.
