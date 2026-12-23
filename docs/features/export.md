# Export and printers

Turning a plan into a file the slicer can print, and describing the printer.

**Status:** 3MF export works; two charts, a photo and a sheet of four
prints printed from it, all on the Snapmaker U1. The printer is the
user's to describe and keep, from five templates (the U1 the default),
in the CLI, the screen and the set-up guide; nothing has been printed on
another printer yet. An exported 3MF holds what was planned and what it
was planned from (the photo, its maps, the levels, the filaments and the
settings), and the app opens it again as that project; three slicers
read the file as before. An export can leave the photo and its maps out:
the file then names them, keeps the rest, and comes back as the project
when those pictures are at hand. Slicer settings in the file are planned.
**Code:** `export.rs` (`write_3mf`, `write_3mf_parts`, `DESCRIPTION_PATH`), `swaps.rs`, `frame.rs`, `printer.rs` (`Printer`, `Kind`,
`TEMPLATES`), the printer in `job::Settings`; `photogen_io::project`
(`Project`, `description_from_3mf`); CLI `--export`, `--frame`,
`--crop`, `sheet`, `project`, `--printer`, `--nozzle`, `--printer-filaments`, `--bed`
and `printers`.

## How it works

- **Volume.** A plan becomes a grid of cells: a thick base layer, then thin
  layers, each cell holding a filament index or empty.
- **Meshes.** Each filament gets one mesh of boxes. Runs of cells along a
  row are merged, then identical runs down rows and up layers, to keep the
  file small. A cutout's outline and the cliffs between levels can move
  the corners of the pixel grid (`CornerShift`, see [depth and texture](depth-and-texture.md)); pixels
  with a moved corner are then built one at a time on their bent
  footprints, still merged up the layers, and everything else as before.
- **3MF.** One object per filament, grouped as parts of a single assembly,
  with each part's extruder set in `Metadata/model_settings.config` (the
  Bambu and Orca convention). Part N uses extruder N, in the order filaments
  were given. The archive's entries are marked as made on Unix whatever
  the machine, so one plan gives the same file, byte for byte, from
  Windows, elsewhere or the browser page.
- **Filament changes.** A print whose tools change filament partway up,
  or are not loaded in the order its filaments were given, is written
  with a part for each stretch of layers a filament stays in one tool, on
  that tool's extruder and named for its number in the slicer, with its pauses in
  `Metadata/custom_gcode_per_layer.xml` and a sheet of what to load and
  change beside the file (`NAME.swaps.txt`); see
  [manual swaps](manual-swaps.md). A framed one shows swatches of the
  print's own filaments only, which are in the tools of their numbers
  from the first layer.
- **Slicing.** The CLI prints the settings the file assumes: layer height,
  first layer height and 100% infill. It refuses a base thickness that is
  not a first layer plus whole layers. Unless given, the first layer is
  half the nozzle (`Printer::first_layer_mm`: 0.2 mm at 0.4 mm, and the
  0.1 mm the user's slicer gives a 0.2 mm nozzle) and the base the
  thickness nearest 1 mm that ends on a layer (`job::usual_base_mm`: 1 mm,
  and 0.98 mm at 0.2 mm). In the screen they move with the nozzle while
  they are still the old nozzle's own (`Settings::set_printer`), and
  "Defaults" gives the chosen printer's. A first layer or layer height
  over about 0.8 of the nozzle is warned of (`job::layer_warning`), in
  `simulate` and in the screen's Layers section.
- **Frame.** `--frame` surrounds the print with a 2 mm dark outline, a 2 mm
  light band and, below the image, a strip showing each tool's number and an
  8 mm swatch of its filament. The surround stands five layers high however
  tall the print is. It gives a photo of the print an outline to find, a
  white reference on every side, and a check that the tools were loaded in
  order. The frame is sized in millimetres (`FrameConfig::for_pixel`), so
  it is as wide on the print at any nozzle.
- **Description and preview.** Beside the 3MF, export writes
  `<name>.print.json` (every pixel's column of layers, the filaments, and
  where the image and swatches are) and `<name>.preview.png` (the whole
  print as the model expects it from above). The description is what a
  photo of the print will be compared with. The 3MF holds it too, as
  `photogen/print.json` beside the model (`Planned::export` puts it
  there, so every front end's file has it, the browser's among them), and
  `compare --print` and `sheet` take the 3MF in place of the file beside
  it (`description_from_3mf`). A print lit from behind has no description.
- **The project in the file.** An exported 3MF also keeps what the print
  was planned from, in the same `photogen/` folder, which a slicer passes
  by (`photogen_io::project`): `project.json` (the print's name, whether
  it was framed, every setting as the plan was given it, and each
  filament with its color, TD and measured optics as they then were),
  the photo as the file it was opened from (not decoded and packed
  again), the depth map, subject mask and shading map as the PNGs they
  would be saved as, and the levels as a levels file. The front end adds
  it to the file the core wrote (`Project::add_to`): the desktop app, the
  browser page and `simulate --export` all do. Nothing in it is dated, so
  the same print still gives the same file.
  - **Without its pictures.** An export can leave out the photo, the
    depth map and the shading map (`Project::add_to` with no pictures;
    "Keep the photo in the file" unticked in the screen, `simulate --export
    --without-pictures`), for a file to give to someone else. The
    settings, the filaments, the subject mask and the levels always stay:
    the masks are small, may exist in no other file, and show nothing the
    model does not. `project.json` says of every picture, left out or
    not, what its file was called, its size in pixels and a SHA-256: of
    the photo's file, and of a map's values as a file of it holds them,
    whatever kind of file that is. No folder a file lay in is recorded.
    A project read from such a file takes a picture back only if it is
    the very one (`take_photo`, `take_depth`, `take_shading`, and
    `find_in` for a folder holding them under their names); a shading
    map is also known from the larger picture the screen shrank it from.
  - **Opened again.** The app opens such a 3MF wherever it opens a photo
    ("Open…", a file dropped on the window, the command line): the photo,
    maps, levels, filaments and settings come back as they were
    ([UI](ui.md)). A 3MF that holds no project, a slicer's or one
    exported before this, is refused with words that say so, as is a
    project of a later version.
  - **From the command line.** `photogen project FILE.3mf` says what the
    print was planned from (photo, maps, size, each filament with the
    values it then had, levels) and `--out DIR` unpacks it: the photo,
    the maps, `levels.json`, `settings.json` (a settings file) and
    `filaments.json`. Of a file without its pictures it says which it
    names, with their digests, and `--pictures DIR` takes them from a
    folder that holds them.
- **Sheets.** `photogen sheet A.print.json B.print.json ...` lays several
  exported prints out in rows (`--columns`, default 2) as one framed print
  on one base, separated by 2 mm gutters built like the frame's band. The
  prints must be exported without frames and share filaments, pixel size,
  layer height and base; they may differ in size, mode and height. The
  sheet's description names each print and where it lies, and `compare`
  reports on each separately. With `simulate --crop` this lets one run of
  the printer try several ways of planning the same part of a picture.
- **Printer.** A printer (`printer::Printer`) is a name, how many
  filaments it holds without a manual swap, its bed (width and depth),
  its nozzle and its kind: a toolhead for each filament
  (`Kind::Toolchanger`) or one nozzle fed by a filament changer such as an
  AMS (`Kind::FedNozzle`). To the planner it is the nozzle, which is the
  pixel size unless one is set and the narrowest line the width warnings
  measure against, and the bed, which refuses a print too large; the
  number of filaments bounds a set in the screen and the size of
  suggested sets, and the CLI notes a set of the print's own larger than
  it, which prints only if no layer needs more of them at once than the
  printer holds; a level's own filaments are beyond that count and are
  changed in at a pause ([manual swaps](manual-swaps.md)). The kind changes nothing in the plan or the file: a fed nozzle
  makes the same 3MF. It changes what is said: where the plan's changes of
  filament are reported (the CLI after "Total:", the screen's statistics
  and the status bar's hover) a fed nozzle adds one sentence, that each
  change there also purges filament and takes time, more than a
  toolchanger's, and that nothing has been printed on such a printer yet.
  No time or amount is given: none has been measured.
- **Where it lives.** The printer is a field of the job's settings
  (`Settings::printer`), so a settings file saved from the screen names the
  printer it was planned for and plans the same print elsewhere, and the
  remembered settings carry it to the next run. A settings file or
  remembered state from before it has none, which means the U1, as every
  print until then was planned for it. The screen's "Defaults" leaves the
  printer alone, as it leaves the filaments chosen; loading a settings file
  takes the file's printer and says so in the status bar when it differs.
  The screen also remembers the last printer the user described that is
  none of the templates, to go back to after trying one.
- **Templates** (`printer::TEMPLATES`), each as its maker publishes it,
  with the nozzle it ships with and one filament changer where it takes
  several; sources and numbers are in [findings](../findings.md)
  (2026-12-11):

  | Short name | Template | Filaments | Bed (mm) | Nozzle |
  |---|---|---|---|---|
  | `u1` | Snapmaker U1 (default) | 4 toolheads | 270 x 270 | 0.4 mm |
  | `x1c` | Bambu Lab X1C with one AMS | 4, one nozzle | 256 x 256 | 0.4 mm |
  | `p1s` | Bambu Lab P1S with one AMS | 4, one nozzle | 256 x 256 | 0.4 mm |
  | `a1` | Bambu Lab A1 with AMS lite | 4, one nozzle | 256 x 256 | 0.4 mm |
  | `xl5` | Prusa XL with five toolheads | 5 toolheads | 360 x 360 | 0.4 mm |

  A printer takes 1 to 16 filaments (four changers of four, the most a
  template's maker supports), a positive bed and a nozzle over 0 and at
  most 2 mm; the planner refuses anything else.
- **Choosing it.** On the command line `simulate`, `suggest` and the chart
  commands take `--printer NAME` (a short or full name above; `u1` when
  absent), and `--nozzle MM`, `--printer-filaments N` and `--bed WxD` for
  numbers that differ; a printer whose bed or filaments differ is named
  "<template> as described" in messages. `photogen printers` lists the
  templates with their numbers and sources. A nozzle other than 0.4 mm
  gets a note that every measurement so far was made at 0.4 mm and 0.08 mm
  layers. The screen and the set-up guide are described in
  [UI](ui.md).

## Results

- Both charts loaded in Snapmaker Orca as valid solids with the right size
  and volume. Both printed correctly; the validation chart's 2.5 hour
  estimate matched the slicer's, and its tool strip confirmed the tool
  order.
- The framed frog prints (188 x 138 mm; flat 1.4 mm, relief up to 2.44 mm)
  load as manifold solids of the expected size. The flat one, on a 0.6 mm
  base, printed correctly with the tools in order.
- A sheet of four 90 x 60 mm prints of one crop of the frog (control,
  covered white, more detail, relief; 190 x 140 x 2.2 mm) loads as a
  manifold solid, and printed correctly with the tools in order
  (2026-12-08). Its relief panel stands up to 1.6 mm above the base beside
  flat panels of 0.4 mm.
- With the printer made the user's to choose, the frog's `simulate
  --export` with the default printer writes the same 3MF, description,
  preview and pictures, byte for byte, as before; `--printer x1c` writes
  the same 3MF too, as the kind changes only what is said
  ([findings](../findings.md), 2026-12-11).

- A print's project in its 3MF ([findings](../findings.md), 2026-12-23):
  the frog at 180 mm exported with its project is read by Snapmaker Orca,
  OrcaSlicer and Bambu Studio as the same manifold solid of 180 x 120 x
  1.4 mm. The file is 15.1 MB, of which the photo's own file is 11.6 MB.
  With a depth map and the subject on a level, at 100 mm, it is 27.4 MB
  (the photo 11.6 MB, the depth map 13.6 MB, the model 1.8 MB); the app
  given that file alone plans it again in 1.9 s and exports the same
  file, byte for byte. Exported without its pictures the same print is
  2.1 MB; opened from a folder that also holds the photo and the depth
  map, it exports the first file again, byte for byte.

## Known limits

- **A print's file holds the photo unless asked not to.** Whoever is
  given an exported 3MF is given the photo it was planned from, the maps
  and the filaments' records with it, and the file is larger by them: a
  large photo or a depth map at the photo's size can be several times the
  model. Without its pictures a file still holds the filaments' records,
  the photo's name, the subject mask and the levels' masks.
- **A print without its pictures comes back only from the very files.**
  A photo saved again, or a depth map made again, is another picture
  unless it comes out value for value the same; whether the depth model
  gives the same map twice was not tried. A map made here and never
  saved to a file has no name to be found by.
- **A print opened again is planned with the library as it is now**, not
  with the filament values kept in the file; the screen says which values
  have changed. The kept values are read by `photogen project` only.
- **What was planned is kept, not planned again from the command line.**
  `simulate` cannot take a 3MF; `photogen project --out` unpacks the
  photo, maps and levels for its options, and the settings as a file the
  app loads.
- **A project needs a plan.** It is written by an export, so work with
  nothing to export yet cannot be kept this way. The clicks and strokes a
  mask was picked with are not kept, only the mask. Which build of the
  program planned a print is not recorded beyond its version number.
- **Untried:** opening or exporting a project in a real browser (it is
  built for one), by hand on the desktop (tests and the screenshot
  harness drove it), and whether a slicer that saves its own project
  from the file keeps the folder.
- **Every measurement was made on the U1 at 0.4 mm and 0.08 mm layers.**
  A plan for another printer or nozzle is the model's prediction; the
  screen's printer window and `simulate` say so.
- **The Bambu templates were read through a search of Bambu's own pages**:
  bambulab.com, its store and its CDN refused automated fetches (403 and
  402), so their numbers are the excerpts a web search returned from those
  pages, not a page read whole. The Snapmaker and Prusa numbers were read
  from the maker's page or handbook directly.
- **The usable bed with a filament changer is taken as the whole bed.**
  Bambu's wiki says the P1 series' full volume is reachable only without
  the AMS; how much less is not in the template, and no print has tested
  it. Nothing reserves room for a purge tower.
- **The nozzle is one size for every tool.** The Prusa XL can carry a
  different nozzle on each toolhead; the planner has one pixel size.

- **The base is slow.** The slicer cuts the base at the color layers'
  height, so a 1 mm base is ten thin layers. `--base-thickness 0.6` halves
  that and changes nothing optically when the base filament is opaque. A
  thick-layered base needs per-height slicer settings, which the file does
  not carry.

- **The slicer does not know which filament is which.** Profiles and colors
  are assigned by hand after import, and the first chart was printed with
  tools in a different order from the one intended. The validation chart's
  numbered strip detects this after the fact; it does not prevent it.
- Geometry only: no filament colors, counts or print settings in the file.
  The slicer treats a file as a full project only when it claims to have
  been written by the slicer itself.
- **Changes of filament are counted, not weighed.** The plan reports
  one change per filament present in each layer and does nothing to
  reduce them or say what they cost. On a toolchanger a change costs
  seconds. On a printer that feeds one nozzle from a filament changer
  each costs a purge of filament and more time, and filament left in
  the nozzle could tint a thin color layer, which the model does not
  know of. No print has been made on such a printer.
- Other nozzle sizes can be chosen and plan, but none is printed. At
  0.2 mm the framed frog is the same 188 x 138 mm as at 0.4, 1.38 mm
  thick on its 0.98 mm base, in a 9.2 MB file
  ([findings](../findings.md), 2026-12-17). The chart commands have no
  printer's first layer: theirs stays 0.2 mm unless given. Whether
  narrower lines change a stack's color is what a print would show.
- A full-size relief print of the frog was planned and dropped: the user
  judged the relief panel not worth it as the mode stands.

## Tasks

- [x] 3MF with one part per filament and extruder assignment
- [x] Slicer check: files load as valid solids and both charts printed correctly
- [x] Slicing instructions and base-thickness check
- [x] Frame with outline, band and tool swatches, and a saved description of the print
- [x] Print the first photo in flat (2026-12-08)
- [x] Print part of an image (`--crop`) and lay several prints out as one framed sheet (`sheet`)
- [x] Print the four-panel frog sheet and photograph it (2026-12-08), relief panel included
- [x] An exported 3MF holds the description of what was planned, and `compare` and `sheet` read it from there
- [x] An exported 3MF keeps the photo, maps, levels, filaments and settings it was planned from, from the app, the browser page and `simulate --export`
- [x] The app opens an exported 3MF again as the project it holds, and exports the same file from it
- [x] `photogen project` says what an exported print was planned from and unpacks it
- [x] An export that leaves the photo, the depth map and the shading map out when asked, keeping the settings, filaments, masks and levels, from the app, the browser page and `simulate --export --without-pictures`
- [x] A print exported without its pictures put together again from them: found beside its 3MF on the desktop, or the photo opened after it, each taken only if it is the very picture
- [ ] A print opened again planned, when asked, with the filament values it was exported with in place of the library's
- [ ] A depth map made again by the model known as the one a print without its pictures was planned with, checked by a run
- [ ] `simulate` plans an exported print again from its 3MF, and says where the plan differs from the one kept in the file
- [ ] A project kept before there is a plan to export
- [ ] The clicks and strokes a mask was picked with kept in a print's project
- [ ] Which build of the program planned a print, kept with it
- [ ] Opening and exporting a project tried in a browser
- [ ] Embed filament count, colors and key print settings so the slicer opens ready to print
- [x] A printer the user can describe and keep: number of filaments, bed size, nozzle size and whether it changes tools or feeds one nozzle
- [x] Printer templates to choose from, the Snapmaker U1 among them
- [x] The printer chosen on the command line by template, with its nozzle, filaments and bed changeable, and the templates listed (`photogen printers`)
- [x] A plan for a printer that feeds one nozzle says that its changes cost a purge and time, and that none has been printed
- [ ] The Bambu templates' numbers checked by a person against Bambu's own pages, which refused automated reading
- [x] A frame as wide on the print at any nozzle
- [x] A first layer and base that follow the nozzle, and a warning for layers taller than it lays
- [ ] Plans and frames checked at 0.2 and 0.6 mm nozzles by a print
- [ ] What a plan's changes of filament cost on the chosen printer (time, and purged filament where one nozzle is fed by a changer), said with the plan
- [ ] A print on a printer that feeds one nozzle from a filament changer, to see whether thin color layers come out as planned

## Open questions

- Which further templates are wanted. Left out for now: the Bambu Lab H2D
  (two nozzles and an AMS, a kind of its own), the A1 mini and the
  Prusa XL with two toolheads.
- Which other options of a printer earn a place, once the planner or the
  screen uses them: the purge per change and the time per change (wait on
  a print, as the task above says), the area a purge tower or the changer
  takes from the bed, the build height (no print comes near it), the
  layer heights a nozzle allows, a nozzle per toolhead (the Prusa XL), and
  more than one filament changer by default (the X1C takes four AMS units;
  today the count is changed by hand).
- On a printer with one nozzle and a filament changer, is the usual
  purge enough for 0.08 mm color layers, or does the previous
  filament show in them? Needs a print.
- Is writing a slicer project file acceptable for interoperability, given it
  must identify itself as slicer-written to be read as one? Needs a look at
  what Orca accepts, from format facts only.
