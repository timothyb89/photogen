# Manual filament swaps

Using more filaments than the printer holds, by changing the filament in
some of its tools at planned pauses.

**Status:** a level can be planned with filaments of its own; the plan
says which tool holds what from which layer and where it pauses, and the
export carries the parts by tool, the pauses, and a sheet of what to load
and change. From the command line and levels files; the screen's part is
in [UI](ui.md). One print made with a pause, on the U1: it paused, the
toolheads were unloaded and loaded while paused, and the match of
numbers to toolheads held; its two unmeasured filaments printed off
their predicted colors, and charting them since accounts for most of it.
**Code:** `swaps.rs` (`slabs`, `Schedule`, `Sheet`), `levels::OwnSet`,
`job.rs` (`Settings::print_set`, `plan_sets`, `SetUse`,
`Settings::least_level_mm`), `recipe.rs` (`SetSpec`, `Palette::build_on`),
`export::write_3mf_parts`; `photogen_io::levels` (`SavedSet`,
`with_filaments`); CLI `simulate --level-filaments`.

## How it works

A printer holds a few filaments at any one height, not in total. Where
the layers that need one set lie wholly below the layers that need
another, the print can pause between them while other filaments are put
in. Objects on levels ([depth and texture](depth-and-texture.md)) give
such prints: each level's colors lie in the few layers just above its own
height.

- **A level's own filaments.** A level may name filaments of its own
  (`Level::filaments`: the set, which of them is its base, and any never
  to be on top), in place of the print's. The job is given every filament
  it uses in one list, the print's own first (`Settings::print_set` says
  how many those are): the ground and every level without filaments of
  its own are planned with the print's.
- **Each set plans its own part.** Levels are told apart first, by the
  objects' masks settled onto the picture's own edges. Then each set
  plans the whole picture with everything outside its part filled in with
  its part's mean color, as a cutout is planned, so its tones are fitted
  to its own part; the plans are put together by level.
- **The slab.** A level's colors lie on its base filament. Where that is
  not the print's base, the level stands on what the level below it
  stands on, and then on a slab of its own base from as low as the
  printer can hold that filament beside what those layers already need:
  from the first layer when the print has that filament too, otherwise
  from just above the colors of everything below. The level's colors are
  planned for what the slab, as thick as it is, reflects over what is
  under it, and the plan says how light the bare slab is beside a whole
  base of the same filament.
- **Each set's own black for planning, one for the picture.** A set is
  planned against the least its own filaments reflect where they lie, as
  it would be printed alone, so choosing other filaments for a level
  leaves the ground's plan as it was. The picture of the whole print,
  the errors and the lightness the plan reports are seen against one
  black, that of the set that prints the darkest plain tone, the print's
  own unless a level's is clearly darker ([findings](../findings.md),
  2026-12-17 and 2026-12-22).
- **What must hold.** In every layer the filaments needed, colors, slabs
  and a cutout's border, are at most what the printer holds. Levels whose
  colors share layers must therefore share filaments or fit the printer
  together; otherwise the plan is refused, naming the layer, the
  filaments, and the height at which the level would stand clear
  (`Settings::least_level_mm`): above the colors, texture included, of
  everything below it. A border defaults to the lightest filament that
  every set has, so that it stays in its tool from the base to the top.
- **The schedule** (`Schedule::plan`) is read from the finished print,
  whatever planned it: which filaments each layer holds. Each stage runs
  from its pause up through as many layers as the tools can hold the
  filaments of together, so no schedule has fewer pauses, and a pause
  comes as late as it can. A filament numbered below the tool count goes
  in the tool of its number where that is free, so a print of no more
  filaments than tools is loaded in the order given and exports byte for
  byte as before. At a pause the filament that leaves is one the stage
  does not use, the one needed again latest.
- **The export.** A print whose tools change filament is written with one
  part for each stretch of layers a filament stays in one tool, on that
  tool's extruder, named for the filament, the slicer's number for it
  and the pause ("Panchroma Red (filament 2, from the pause at 1.40
  mm)"), so the slicer is given no more extruders than the printer has. The pauses go in the
  file where Bambu Studio's family of slicers keeps them
  (`Metadata/custom_gcode_per_layer.xml`), each at the top of the first
  layer printed after it, since the slicer pauses before the layer whose
  top it is given. The file claims to be nobody's but photogen's.
- **The sheet** (`Sheet`, printed by `simulate --export` and written
  beside the file as `NAME.swaps.txt`): what each of the slicer's
  filament numbers starts with; for each pause the print's height, the
  slicer's layer number and the layer's top as the slicer's preview shows
  it, and which number changes from what to what; how to open the file so
  that the pause is read, how to check for it and add it by hand; and
  what is known of pausing at the printer.
- **Numbers are the slicer's, toolheads the user's.** A tool in the
  schedule is one of the slicer's filament numbers. Which toolhead or
  slot of the printer each prints from is chosen when the print is sent,
  where the printer has the slicer's filaments matched to its own, and
  need not be the one of the same number: both parts of a number go
  wherever it was matched, so the plan holds for any match. The sheet,
  the part names, the pause's message and the plan's pause lines
  therefore speak of filament numbers, and the sheet says to note the
  match and make each change at the toolhead its number was given. The
  printer has to keep the match through the pause.
- **A plain print of more filaments than tools** is still planned, to be
  looked at, and says that no loading prints it; if its layers happen to
  allow a schedule (a relief's ramps could) it gets one.

## Results

Predictions, then one print ([findings](../findings.md), 2026-12-17):

- The amaryllis, its flower on a level 0.8 mm up: with the print's own
  four the flower's mean color error is 8.4 and the whole picture's 5.2;
  with Panchroma Yellow, Red, Orange and Charcoal Black on the flower
  (Yellow and Red from library values) 3.3 and 4.0, for one pause at
  1.40 mm and three tools changed; with four measured filaments 6.1 and
  4.7, two tools changed. The ground stays at 4.1 to 4.2.
- The frog gains nothing: the print's own four suit the frog best.
- That export, sliced by Snapmaker Orca 2.4.2 from the command line with
  the U1's profile, pauses (`M600`) at the start of the layer topped at
  1.48 mm, as its sheet says, and uses four tools.
- The user opened it in the slicer, found its parts and their names to
  agree with the sheet, and sent it to the U1 with the slicer's filaments
  matched to other toolheads than those of their numbers. By their
  report it printed: the pause worked as expected, the printer allowed
  an unload and load while paused, and the match held afterwards.
- Its colors were "a bit off". A photo of it, set by the paper and the
  ground since the print has no frame (a rough measurement), differs
  from the prediction by 7 where Charcoal Black lies with the measured
  Orange and by 22 to 35 where it lies with Panchroma Yellow, whose
  values are the library's: those stacks printed darker and about half
  as colorful, the flower's sheath gray-green for yellow-green. Yellow
  by itself is off by 18.
- With Panchroma Yellow and Red charted ([findings](../findings.md),
  2026-12-18) the same photo is predicted to 10.4 on the flower, from
  22.5 by the values it was planned with (both from reflectances; rough
  measurements). Planned from the measurements, the flower's set reaches
  6.0 to 6.6, not the 3.3 its library values promised, against 8.5 for
  the print's own four: about the gain of the measured set tried before
  it (6.1).

## Known limits

- **One print, by the user's report.** What the sheet says of the U1
  during a pause comes from its firmware's published configuration and
  users' reports, and one print that went as it says. What the pause
  left on that print was not said.
- **A level's colors are only as good as its filaments' values.** The
  one print's level was planned with two filaments from library values,
  and its predicted gain (3.3 against 8.4 on the flower) was not seen:
  measured, the set gives 6.0 to 6.6. Nothing warns that a level's own
  set is unmeasured.
- **A filament nobody sees can cost a change.** Under an opaque top layer
  the plan picks among filaments by differences too small to see, and a
  ground that so uses all four of its filaments leaves no toolhead free
  for the level's: the amaryllis planned from the measurements changes
  three at its pause where two would do, until Cotton White is left off
  the ground's list ([optical model](optical-model.md)).
- **How the pause reached the slicer's window is not known.** That
  Snapmaker Orca reads the pause when the file is opened as a project,
  and drops it on an import as geometry, is read from a fork's source,
  for an older version; the user's print paused, by the file or by a
  pause added by hand.
- **Bambu Studio does not read the pause** from a file it did not write;
  the sheet says how to add it by hand. Bambu's printers are reported not
  to offer loading and unloading while paused.
- **The slicer does not know a tool's filament changed.** It shows the
  first filament's color for both, uses its profile's temperatures, and
  primes the changed tool as for any change of tool. Sets are not checked
  for printing alike.
- **Filament sets go with levels only.** A print without levels, or the
  bands of height of a textured print, cannot be given sets by height.
- **Nothing chooses the sets together.** Each set is ranked by the part
  of the picture it prints: `suggest --keep MASK` for an object's own,
  `suggest --leave-out MASK` for the print's with that object left out,
  and the screen's "Suggest…" for either
  ([filament library](filament-library.md)). Nothing proposes sets for
  several levels at once, or prefers sets that share filaments so that
  fewer tools change: on one of the user's photos a subject's set a
  tenth behind the best shares three filaments with the ground's
  ([findings](../findings.md), 2026-12-22).
- **A part is not planned for the black beside it.** Each set is planned
  against its own black, so a ground with no dark filament is planned as
  if its darkest tone were black even next to a subject that prints one:
  judged against the darker black its error is higher than a plan aimed
  at that black would give (5.1 against 4.0 on one photo's ground beside
  a set whose black is 1.0% by library values), and by its own no
  different. Which the eye does has not been tested against a print
  ([findings](../findings.md), 2026-12-22).
- **A thin slab lets what is under it show.** The plan accounts for it
  and says how light the slab is; nothing advises a height from it.
- **A set with a saturated, unmeasured filament can lose its blacks**,
  with or without levels: see the last entry of
  [findings](../findings.md) for 2026-12-17 and
  [optical model](optical-model.md).
- **The pause comes as late as it can**, just under the first layer that
  needs a new filament. Whether a pause there marks the print, and
  whether earlier would be better, waits on a print.

## Tasks

- [x] Design: swaps as what each tool holds from which layer, limited by what the printer holds in every layer, with the fewest pauses
- [x] A level planned with filaments of its own, on a slab of its own base, with the print's set over the rest
- [x] A schedule of what each tool holds, read from any finished plan, and a plan refused where no loading prints a level's own filaments
- [x] Output: one part for each stretch a filament is in a tool, the pauses in the print file, and a sheet of what to load and change
- [x] The pause found where planned in G-code sliced from an export by Snapmaker Orca's command line
- [ ] The exported file opened as a project in Snapmaker Orca's window, to see that the pause arrives and the user's presets stay
- [x] A print with one pause on the U1: toolheads unloaded and loaded while paused, the match of numbers to toolheads holding, and the level's colors compared with their prediction
- [ ] What the pause leaves on the print, looked at on the printed amaryllis
- [x] The amaryllis's flower predicted again with Panchroma Yellow and Red measured from a chart, and compared with the photo of the print
- [ ] A warning where a level's own set holds a filament that is not measured
- [ ] A way for Bambu Studio to take the pause, or the by-hand route checked there
- [ ] Sets suggested for each level together, preferring shared filaments
- [ ] Filament sets by height for prints without levels: bands of a textured print, and a relief's ramps planned to fit a schedule
- [ ] A slab height advised from measured optics where what is under it shows
- [ ] Sets checked for printing alike (material and temperatures), or the sheet saying what to set at each pause

## Open questions

- Where should a pause fall when there is a choice: as late as possible,
  as now, or as early, so that the first layers after it are slab?
- Is the tower's ordinary prime enough after a tool's filament is changed
  by hand, on top of what loading at the screen purges?
- Should a level's slab reach lower by lowering the ground's colors, or
  by giving up a filament of the ground's set?
- Does a part with no dark filament read as planned beside one that
  prints black? Each set is planned against its own black (the user's
  decision, 2026-12-22); a print with both would say.
