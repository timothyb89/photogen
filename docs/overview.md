# photogen: overview

photogen turns a photo into a multi-filament 3D print that reproduces the
photo's colors when viewed from the front. It is built for printers with
several toolheads, which can change filament within a layer, and it plans
prints from a physical model of how thin layers of filament look when stacked.

This document describes what exists today. For what is planned, see
[roadmap.md](roadmap.md); for the current state of each area, see
[../TODO.md](../TODO.md).

## Why it exists

HueForge, the established tool for this, was designed around manual filament
swaps: one filament per layer, so a print is a single stack shared by the
whole image. A toolchanger can instead put different filaments side by side in
the same layer, so each part of the image can have its own stack. photogen
plans for that directly.

It keeps HueForge's two descriptive numbers per filament (a color and a
transmission distance, TD) as a starting point, but it does not trust them.
Filaments are measured from a printed chart, and plans are made from the
measurements.

## Constraints

- **Local and offline.** No processing leaves the machine. The only
  network use is fetching a model file on its first use.
- **Rust core, two targets.** The core library must build for desktop and for
  the browser (`wasm32-unknown-unknown`). It does no file or network I/O.
- **License.** MIT OR Apache-2.0. Nothing is copied from AGPL, GPL or
  non-commercial sources; see [../AGENTS.md](../AGENTS.md) for the boundary.
- **Printers.** The Snapmaker U1 (four toolheads, 0.4 mm nozzle, 270 mm
  bed) is the default and the only printer anything has been printed on.
  The user can choose another from five templates or describe theirs:
  how many filaments it holds, its bed, its nozzle, and whether it has a
  toolhead per filament or feeds one nozzle from a filament changer. See
  [features/export.md](features/export.md).

## The pipeline

```
filament library ──► optics per filament ──► stack model ──► planner ──► preview
 (own or HueForge)   (estimated from color    (color of any    (flat or      │
                      and TD, or measured      stack of         relief)      ▼
                      from a printed chart)    layers)                    3MF for
                                                                         the slicer
```

1. **Filaments** come from the user's own library file, which can be
   built by hand, started from the filaments this project measured, or
   brought in from a HueForge library, or straight from a
   HueForge library file. Each has a color, a TD and, once calibrated,
   measured optics.
   See [features/filament-library.md](features/filament-library.md).
2. **Optics** are an absorption and a scattering coefficient per color
   channel. They are estimated from color and TD, or fitted to a photo of a
   printed chart. See [features/optical-model.md](features/optical-model.md)
   and [features/calibration.md](features/calibration.md).
3. **The stack model** predicts the color of any sequence of thin layers over
   a base.
4. **A planner** chooses a stack for every pixel. There are two:
   - [flat mode](features/flat-mode.md): a level top, with color mixed
     through a few thin layers;
   - [relief mode](features/relief-mode.md): height follows the image's
     tones, as in a lithophane, with regions of the image built from
     different filament sequences.
5. **Tone fitting** bends the image's shadows and highlights into the range
   the filaments can print. Colors are planned and judged as the print is
   seen, with its darkest tone taken for black, not as a photo measures
   them. Before that, optionally, hard shadows are lifted with a picture of
   the scene's light, so that a shaded face does not print as a dark patch.
   See [features/tone-and-detail.md](features/tone-and-detail.md).
6. **Texture**, optionally, raises the base under a flat print's colors by
   the scene's depth, so the surface follows the scene; its steep parts
   become cliffs on the picture's edges, and its height can rise in
   terraces. **Levels** stand chosen objects each on a flat sheet of its
   own height, as cut paper, with texture over each if asked, and
   with filaments of its own if given them: the print then pauses under
   the level for them to be put in, so a print can use more filaments
   than the printer holds
   ([features/manual-swaps.md](features/manual-swaps.md)). A **cutout**
   prints only the image's subject, with its
   outline, its texture spanning the subject's own relief, and can hang by
   a hole or a loop. The depth map, subject mask and the masks of clicked
   objects come from image models the tool runs itself. See
   [features/depth-and-texture.md](features/depth-and-texture.md).
7. **Output** is a set of preview images and a 3MF file with one part per
   filament, or per filament and tool where tools change filament at a
   pause, with the pauses and a sheet of what to change. See
   [features/export.md](features/export.md).

Whether the model's predictions hold for real prints is tested with a second
printed chart of mixed stacks, which is then fitted together with the first.
See [features/validation.md](features/validation.md).

## Repository layout

| Path | What it holds |
|---|---|
| `crates/photogen-core` | The library: model, planners, charts, photo reading, export. No I/O. |
| `crates/photogen-io` | The files the front ends share: reading libraries, images, depth maps, shading maps and levels files, writing exported prints, and the project an exported 3MF keeps of what it was planned from (`project`). |
| `crates/photogen-models` | Depth maps, subject masks and the masks of clicked objects from image models run on this machine (tract), and fetching and checking their files. |
| `crates/photogen-model-worker` | The image models in a browser: a worker program of their own beside the page, loaded only when a model is asked for, built twice (on a pool of threads, with a pinned nightly Rust, for a page served cross-origin isolated by its `_headers`; on one thread otherwise), with its loader `web/models.js` (fetching, checking and keeping the model files), and what it says to the page. |
| `crates/photogen-td1s` | Reading a BIQU AJAX TD1S filament meter: what it sends, parsed with no I/O (builds for the browser), and its serial port, found by its USB ids, behind the default `serial` feature. |
| `crates/photogen-cli` | The `photogen` command-line tool. |
| `crates/photogen-app` | The planning screen, in egui, with filament suggestions, library management, depth maps and subject masks made by the models (in a browser, depth maps only), the subject picked by clicking it, objects on levels made by clicking them, and hard shadows lifted from a shading map the user opens. Desktop: `cargo run --release -p photogen-app`. Browser: built into `out/web/` and served from there, as [features/ui.md](features/ui.md) says under "In a browser"; the page is `crates/photogen-app/web/index.html`. |
| `tools/develop_raw.py` | Develops a camera raw file to linear data and finds a chart's corners. Run with `uv run`. |
| `tools/depth_map.py` | The reference for `photogen depth`: the same depth map through onnxruntime. Run with `uv run`. |
| `tools/shading_map.py` | Makes a photo's shading map with Marigold's intrinsic image model, for `simulate --shading`. The user fetches the model (weights under CreativeML Open RAIL++-M). Run with `uv run`. |
| `tools/subject_mask.py` | The reference for `photogen mask`, and a way to try other subject models. Run with `uv run`. |
| `tools/object_mask.py` | The reference for `photogen object`, and a way to try other click-to-select models. Run with `uv run`. |
| `tools/serve.py` | Serves the built browser page from this machine with the headers its host sends (`just serve`). Run with `uv run`. |
| `justfile` | One command for each build and check, the desktop app's packages (`just package`) among them. |
| `test-images/` | Four CC BY-SA photos used for experiments (sources in `IMAGES.md`). |
| `docs/` | This documentation. |
| `calibration.json` | Measured optics for the filaments calibrated so far. |
| `out/` | Generated files: charts, photos, previews. Not tracked by git. |

### Core modules

| Module | Role |
|---|---|
| `color` | sRGB, linear RGB and Oklab conversions; color difference. |
| `optics` | Layer reflectance and transmittance; estimating optics from color and TD. |
| `filament` | Library files, import, lookup, TD1S readings kept with a filament, and the calibration overlay. |
| `recipe` | The stack model and the palette of all stacks for flat mode. |
| `job` | One planning run from image, filaments and settings to a plan, its statistics and previews, and its export for the slicer; what every front end calls. |
| `watch` | The stages of a planning run, for a front end to show and to stop one. |
| `plan` | Flat planner, tone fitting, per-layer clean-up, plan statistics. |
| `relief` | Relief planner. |
| `segment` | Edge-following pieces and graph-cut labelling, used by relief. |
| `shade` | Lifting a photo's shadows by a gain made from a shading map. |
| `texture` | Depth maps, the height field made from one (smoothed, steep parts made cliffs on the picture's edges, terraces), raising a plan's stacks on it, and measuring its steps against the picture. |
| `cutout` | Subject masks, the outline and border made from one, cutting a plan to it, and the moves that print an outline and the cliffs between levels as curves. |
| `levels` | Objects on levels: which level each pixel stands on, from objects' masks in order, and the rise of each with its texture. |
| `suggest` | Ranks filament sets from the library for an image. |
| `swaps` | Prints of more filaments than the printer holds: what each level with filaments of its own stands on, which filament each tool holds from which layer, and the sheet of what to load and change. |
| `calibration` | Chart types, the calibration chart, and the optics fit for one chart or several together. |
| `validation` | The validation chart, the comparison of photo with model, and saved chart readings. |
| `backlit` | The chart for measuring what filaments pass when lit from behind. |
| `backlit_capture` | Reading a photo of that chart: its wells found and placed, each as a share of the reference wells' light. |
| `rearlit` | A print planned by the light its columns pass: the model, the columns a set offers, and the plan. |
| `rearlit_job` | One rear-lit planning run, from an image and settings to a print with its pictures and file: what the command line and the screen both call. |
| `capture` | Reading a chart from a photo: perspective, lighting, patch values. |
| `export` | Print volume, meshes and 3MF. |
| `frame` | The surround that makes a photo of a print readable, the saved description of a print, and sheets of several prints. |
| `proof` | Reading a photo of a print against its plan: references, expected colors, measured stacks. |
| `printer` | A printer as the planner sees it, its kind, and the templates to start from. |
| `raster`, `par` | Image buffer, optional parallelism. |

## The command-line tool

| Command | What it does |
|---|---|
| `filaments` | Lists a library, marking measured filaments and those with TD1S readings. |
| `library` | Keeps the user's own library: add, change, remove, import from HueForge's, and `read` filaments with a TD1S. |
| `td1s` | Listens to a TD1S filament meter and shows each reading, or everything it sends with `--raw`. |
| `simulate` | Plans an image with a filament set, level or with texture from a depth map, with chosen objects on levels of their own (masks, or a levels file the app saves) and filaments of their own if given, whole or cut to its subject by a mask, with hard shadows lifted from a shading map; writes previews and optionally a 3MF with a frame and a description. |
| `suggest` | Ranks filament sets from the library for an image (flat mode only); `--buy` also says which filament of Polymaker's list, or what kind from any maker, would improve the best set. |
| `calibration` | Writes a printable calibration chart. |
| `calibrate` | Fits optics from a photo of a printed calibration chart. |
| `validation` | Writes a printable chart of mixed stacks, with its description file. |
| `backlit` | Writes a printable chart for measuring the light filaments pass on a light panel, with its description file; `--thick` writes one of thick stacks in wide wells. |
| `backlit-read` | Reads a photo of that chart lit from behind, compares it with the filaments' optics and saves the reading for `fit --backlit`. |
| `rearlit` | Plans a picture to be looked at with a light panel behind it and writes it as an insert for the panel's holder. |
| `validate` | Compares a photo of a printed validation chart with the model. |
| `fit` | Fits optics to the saved readings of several charts at once. |
| `sheet` | Lays several exported prints out as one framed print, to try several plans in one run. |
| `compare` | Compares a photo of a framed print or sheet with what was planned. |
| `project` | Says what an exported print was planned from, which its 3MF keeps (photo, maps, levels, filaments, settings), and unpacks it. |
| `depth` | Makes a photo's depth map with a model run on this machine, fetching the model the first time. |
| `mask` | Makes a mask of a photo's subject the same way. |
| `printers` | Lists the printer templates `--printer` names, with their numbers and sources. |

`photogen <command> --help` lists every option.

## Terms

- **TD (transmission distance):** HueForge's measure of how far light gets
  through a filament, in mm. Higher is more translucent.
- **Stack:** the filaments of one pixel's thin layers, bottom to top.
- **Base:** the thick slab under every stack (1 mm by default).
- **Ramp:** in relief mode, a fixed sequence of filament slabs. A pixel on a
  ramp chooses only how tall to be.
- **Hiding:** how much of what lies beneath it one layer conceals.
- **Color difference:** 100 times the Oklab distance between two colors.
  About 2 is just noticeable side by side.
- **Region:** a connected area of one filament within one layer. Fewer and
  larger regions print faster and more cleanly.
