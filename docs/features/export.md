# Export and printers

Turning a plan into a file the slicer can print, and describing the printer.

**Status:** 3MF export works; two charts, a photo and a sheet of four
prints printed from it. Slicer settings, a printer the user can
describe and printer templates are planned.
**Code:** `export.rs`, `frame.rs`, `printer.rs`, CLI `--export`, `--frame`,
`--crop` and `sheet`.

## How it works

- **Volume.** A plan becomes a grid of cells: a thick base layer, then thin
  layers, each cell holding a filament index or empty.
- **Meshes.** Each filament gets one mesh of boxes. Runs of cells along a
  row are merged, then identical runs down rows and up layers, to keep the
  file small. A cutout's outline can move the corners of the pixel grid
  (`CornerShift`, see [depth and texture](depth-and-texture.md)); pixels
  with a moved corner are then built one at a time on their bent
  footprints, still merged up the layers, and everything else as before.
- **3MF.** One object per filament, grouped as parts of a single assembly,
  with each part's extruder set in `Metadata/model_settings.config` (the
  Bambu and Orca convention). Part N uses extruder N, in the order filaments
  were given. The archive's entries are marked as made on Unix whatever
  the machine, so one plan gives the same file, byte for byte, from
  Windows, elsewhere or the browser page.
- **Slicing.** The CLI prints the settings the file assumes: layer height,
  first layer height and 100% infill. It refuses a base thickness that is
  not a first layer plus whole layers.
- **Frame.** `--frame` surrounds the print with a 2 mm dark outline, a 2 mm
  light band and, below the image, a strip showing each tool's number and an
  8 mm swatch of its filament. The surround stands five layers high however
  tall the print is. It gives a photo of the print an outline to find, a
  white reference on every side, and a check that the tools were loaded in
  order.
- **Description and preview.** Beside the 3MF, export writes
  `<name>.print.json` (every pixel's column of layers, the filaments, and
  where the image and swatches are) and `<name>.preview.png` (the whole
  print as the model expects it from above). The description is what a
  photo of the print will be compared with, so it must be kept.
- **Sheets.** `photogen sheet A.print.json B.print.json ...` lays several
  exported prints out in rows (`--columns`, default 2) as one framed print
  on one base, separated by 2 mm gutters built like the frame's band. The
  prints must be exported without frames and share filaments, pixel size,
  layer height and base; they may differ in size, mode and height. The
  sheet's description names each print and where it lies, and `compare`
  reports on each separately. With `simulate --crop` this lets one run of
  the printer try several ways of planning the same part of a picture.
- **Printer.** One built-in profile: Snapmaker U1 (4 tools, 270 mm bed,
  0.4 mm nozzle). The nozzle sets the pixel size. A printer is three
  things to the planner: how many filaments it holds without a manual
  swap, its bed and its nozzle. Whether those filaments sit on tools of
  their own or feed one nozzle through a changer changes nothing in the
  plan or the file.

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

## Known limits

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
- One printer, one nozzle size. The frame is sized in pixels, so at a
  0.2 mm nozzle it would be half as wide; it and the photo's resolution
  need checking before a 0.2 mm print is compared.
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
- [ ] Embed filament count, colors and key print settings so the slicer opens ready to print
- [ ] A printer the user can describe and keep: number of filaments, bed size, nozzle size and whether it changes tools or feeds one nozzle
- [ ] Printer templates to choose from, the Snapmaker U1 among them
- [ ] Plans and frames checked at 0.2 and 0.6 mm nozzles
- [ ] What a plan's changes of filament cost on the chosen printer (time, and purged filament where one nozzle is fed by a changer), said with the plan
- [ ] A print on a printer that feeds one nozzle from a filament changer, to see whether thin color layers come out as planned

## Open questions

- Which printers get templates, and which of a printer's options the
  planner needs beyond filaments, bed and nozzle (the user named those
  three and "other relevant options", 2026-12-11).
- On a printer with one nozzle and a filament changer, is the usual
  purge enough for 0.08 mm color layers, or does the previous
  filament show in them? Needs a print.
- Is writing a slicer project file acceptable for interoperability, given it
  must identify itself as slicer-written to be read as one? Needs a look at
  what Orca accepts, from format facts only.
