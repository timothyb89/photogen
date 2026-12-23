# User interface

A graphical front end for desktop and the browser.

**Status:** a desktop planning screen works: it plans, shows and exports
what `simulate` does, with the same numbers, and shows the print in 3D.
It suggests filament sets for what is on screen and manages the user's
own filament library, with HueForge's as an import, reading a TD1S meter
into it on the desktop, a filament taking only the median of readings that
agree (the meter found and opened here, its readings not yet taken by
hand in the window). It lifts hard shadows from a shading map the
user opens (untried by hand, and in a browser). It plans and exports
prints to be lit from behind as a third mode, "Rear-lit" (seen through
the screenshot harness; untried by hand and in a browser). It makes depth maps
and subject masks with the image models on this machine, and lets the user
pick the subject by clicking it. The user tried that with a mouse and
found it hard on a photo that takes many clicks; since then each click is
answered from the mask answered before, what the mask would keep is
shown by dimming the rest and lining its edge, a brush paints parts in
and out, and a mask can be taken up again or touched up (seen in tests
and the screenshot harness, pointer drags among them). The user tried
that too and found it much improved: clicks on and off the object work
as expected, and the dimming, the outline and the brush are right
([findings](../findings.md), 2026-12-23). A print exported here keeps
its photo, maps, levels, filaments and settings in its 3MF and opens
again from it as it was; "Keep the photo in the file" unticked leaves the photo
and its maps out of an export, which then comes back when its photo is
beside it or opened after it (both seen in tests and the screenshot
harness).
It stands
objects on levels of their own, each made by clicking objects, named and
given a height in a list that says what the heights cost in tool
changes, tinted over the picture and planned, shown and exported as the
command line plans them from the same masks. A level, the subject among
them at one click, can have separate filaments beyond what the
printer holds: the list offers the height at which it stands clear, the
statistics say each pause, and the export shows the sheet of filament
changes (seen only in tests and the screenshot harness, untried with a
mouse). The user has tried it
and found it useful for experimenting; all six of their layout points are
built, the crop being the one setting with a tool of its own. The same
screen runs in a browser from a folder of static files, with the same
numbers and a byte-identical 3MF, planning, ranking and exporting in a web
worker so the page stays live, shows the stage and can stop a plan; it
makes depth maps and picks the subject by clicking in a second worker, on threads where the page is cross-origin isolated,
loaded only when first asked for, with the desktop's maps and plans (in
headless Chrome; untried by hand), but cannot run the subject model.
The printer is chosen from five templates or described, in a window the
toolbar opens and as the set-up guide's first step (seen only through the
screenshot harness). The screen was then redesigned on components shared
by every panel ([interface design](ui-design.md)): the new layout is seen
only in tests and the screenshot harness, and is untried by hand.
**Code:** the `photogen-app` crate (egui): `native.rs` answers the screen
on the desktop and `web.rs` in a browser, with `web/planning.rs` handing
work to the worker; `crossing.rs` (what crosses to the worker and back,
and the worker's side), `web_worker.rs` and `worker_main.rs` (the
worker's program, `photogen-worker`); the page and the worker's loader in
`crates/photogen-app/web/`; `web/models.rs` and the `photogen-model-worker`
crate (with `web/models.js`) for the image models in a browser; `job.rs` (`Settings`, `run`, `Planned`,
`Exported`) and `watch.rs` (`Stage`) in the core; the `photogen-io` crate
for files, read from paths or from bytes; `photogen-models` for the maps;
`pick.rs` (one picking's state: clicks and brush strokes, undo, the
model's answers in turn and the guess in use, and what is kept of it
beside the mask) and `app/picking.rs` (its view) for picking by clicking;
`app/levels.rs` for objects on levels and their separate filaments;
`app/project.rs` for what an export keeps and the opening of it again
(`photogen_io::project` holds the file's layout); `report.rs`
for what the statistics say, pauses included. The screen's panels each
have a file of their own beside `app.rs` (which holds the state and the
planning) and `app/shell.rs` (the frame they stand in), and are built
from the shared components and theme of `ui/`
([interface design](ui-design.md)): `app/chrome.rs` (toolbar, status bar, Export
window), `app/image.rs`, `app/filaments.rs`, `app/settings.rs`,
`app/statistics.rs` and `app/views.rs` (the middle of the screen).

## How it works

Run it with `cargo run --release -p photogen-app`, optionally followed by
an image and `--depth`, `--keep`, `--levels` (a levels file), `--library`, `--calibration`, `--filaments "a,b,c,d"`,
`--settings FILE` or `--export FILE.3mf` (export the first plan) to start
ready-loaded.

### In a browser

The `justfile` at the repository's root holds the commands. Once per
machine, install the target, the pinned nightly toolchain the models'
threaded program needs (`nightly-2026-08-31`, with its standard library's
source) and the tool that writes the page's script, at the version of
`wasm-bindgen` in `Cargo.lock`:

```sh
just web-tools
```

Build the four programs into `out/web/`: the page's, its planning
worker's, and the model worker's twice, on one thread (`just web-models`,
stable, with WebAssembly SIMD, in `target/models/`) and on a pool of
threads (`just web-models-threads`, the pinned nightly, in
`target/models-threads/`), each in a folder of its own so that the page's
program is not rebuilt. `just web` also copies `_headers`, which has the
host serve every address with `Cross-Origin-Opener-Policy: same-origin`
and `Cross-Origin-Embedder-Policy: require-corp`, making the page
cross-origin isolated, which threads need. Serve the folder to try the
page; `just serve` runs `tools/serve.py` through `uv`, a few lines over
Python's own server that sends the headers `_headers` names, so the
models run on threads here too. Any other static server works, with the
models on one thread:

```sh
just web
just serve
```

and open <http://127.0.0.1:8765/>. Files can also be named in the address,
relative to the page, to start ready-loaded as the desktop's command line
does; the page fetches them from its own server and nothing else:
`?image=dev/frog.jpg&library=dev/library.json&calibration=dev/calibration.json&filaments=charcoal%20black,cotton%20white,translucent%20yellow,translucent%20cyan`,
with `depth=`, `keep=` (a mask), `levels=` (a levels file), `settings=`, `export=frog.3mf` (download
the first plan), `pictures=Predicted print,3D`, `import=` (bring a library
into the browser's own), `suggest`, `make=depth` (press "Make" once the
image is in), `pick=0.594,0.508` (open "Pick…", click there as shares of
the photo seen, and use the model's choice), `fresh` (ignore what was
remembered), `noworker` (plan on the page itself, for comparison) and
`threads=4` (the models' threads, in place of the rule, for measuring).
`make` and `pick` ask before fetching a model, as the buttons do.
Put the files under `out/web/dev/`.

In the page, `web.rs` answers what `native.rs` answers on the desktop:

- **Opening** is the browser's file picker or a drop on the page; the
  bytes are read in the page and decoded by `photogen-io`'s from-bytes
  forms, the same code the desktop reads files with. Nothing the user
  opens leaves the page.
- **Saving** (the 3MF, settings, saved maps, a copy of the library) is a
  download. Only the 3MF is exported, not its preview and description,
  with, for a print that pauses, its sheet of filament changes as a
  second download.
- **Between visits** the browser's storage for the page keeps the screen's
  settings and choices (eframe's own storage, saved every 30 s and when the
  page is closed), the user's own library (imported from an uploaded
  HueForge or photogen file, or built in the library window; "Export a
  copy…" downloads it) and the calibration, once one is opened. With none
  of these (no library kept and nothing remembered), the set-up guide
  opens, as on a desktop's first run; it offers a HueForge library file to
  upload, or Polymaker's list. The images and maps are not kept.
- **Planning, suggestions and export** run in a web worker beside the
  page (`web/planning.rs`, `crossing.rs`), so the page stays live. The
  worker is started when first needed, from `worker.js`, which loads the
  second program, `photogen-worker` (0.8 MB). The page hands it the image
  once, its pixels as a transferred buffer, and the maps once, serialized
  (postcard), each under a number; a plan then sends only its filaments
  and settings. Stages come back as messages and the status bar names
  them, as on the desktop. The result comes back as plain data, the
  `Summary` the desktop also shows from: the report's lines, the pictures
  as pixel buffers, the 3D solid's faces and the printed layers' cells.
  The worker keeps the last plan it made, so an export is that plan's 3MF
  with no planning again; if the worker no longer has it (it was ended
  since), it plans it again from the same request, which gives the same
  file. **Stop** ends the worker (a worker busy in one long call cannot
  read a message, and a shared flag would need cross-origin isolation
  headers that a plain static server does not send); the next request
  starts a fresh one and hands it the image again, and a ranking or export
  it had in hand is asked of the fresh one. Where no worker can be
  started, or its program cannot be loaded, the work is done on the
  page's thread as before, and the status bar says so. Times go to the
  browser's console, with the statistics and, for an export, the 3MF's
  length and FNV-1a fingerprint.
- **The image models** run in a second worker of their own
  (`web/models.rs` on the page; the `photogen-model-worker` crate and its
  loader `models.js` in the worker), started the first time "Make" or
  "Pick…" is used, so its program (21 MB, 3.9 MB gzipped, with the models'
  runtime) is downloaded by no one else. "Make" and "Pick…" work as on the
  desktop, with the same question before a model is first fetched; "Find"
  is disabled, its hover saying the subject model needs more memory at
  once than a browser gives a page and pointing to "Pick…". The page looks
  in its own storage at start for files kept from earlier visits. The
  question names each file, its size and licence, the Hugging Face address
  and "this browser/models/<file>" as where it is kept, and offers "Pick
  the file…" for a copy downloaded by hand; once every file is there the
  run starts without another question. The worker fetches each file with
  progress on the row, checks its size and SHA-256 as the desktop does,
  and keeps it in the page's private file system (the origin's own
  storage), chosen over Cache Storage because the headless Chrome here
  refused to open Cache Storage at all while the private file system
  worked, and because it holds plain files under their pinned names. Where
  the browser will not keep a file (storage refused or full), it is used
  for that visit only and the page says so. Stop ends the worker, taking
  the models it had read; otherwise the worker stays, with its models and
  the photo it saw, while the page is open, so that picking again on the
  same photo and crop starts at once. A model that fails inside the
  program (as the subject model does, out of memory) ends the worker with
  the program's own message. Clicks are answered and "Use" makes the
  mask in the worker too, so the page is never held by a model. Maps made
  here are rounded as their PNGs store them, as on the desktop.
  **Threads.** The page starts the worker as `models.js?threads=N`, N
  being half the logical processors the browser reports, at most 8
  (`crossing::threads_for`; one a core on most desktops, which leaves the
  machine usable and, measured, gives up little: past 4 threads a click
  is no faster and the photo is seen 0.1 to 0.2 s sooner at 16 than at
  8). Where the page is cross-origin isolated the loader imports the
  threaded program (`photogen-model-worker-threads`) and starts its pool
  with `wasm-bindgen-rayon`, whose helper workers load the same program by
  its own address (its `no-bundler` build, so nothing in the loader or the
  recipe is patched). Where it is not (served without the headers, or a
  browser without shared memory), or the threaded program fails to start,
  the loader imports the single-threaded SIMD program instead; the hover
  of "Make" and "Pick…" says how many threads the models run on, or why
  only one. Stop ends the worker and with it the pool's workers.
  Isolation was checked against the rest of the page: the planning
  worker, downloads (the exported 3MF is byte for byte the same either
  way), the browser's storage, Web Serial's presence, and a fetch of a
  model file from Hugging Face, which sends the CORS headers a
  cross-origin isolated page needs.
- **The TD1S** is read over Web Serial (`web/meter.rs`) in browsers that
  have it (Chrome, Edge and Opera on the desktop) and on a page served
  over https or from this machine. The browser lists the ports and the
  user chooses, so the TD1S row has "Choose the meter…", which opens the
  browser's list with the TD1S's USB ids as its filter; the browser
  remembers the choice, and on later visits the page opens a port it was
  allowed before without asking. The port is opened at 115200 baud with
  DTR and RTS raised, its bytes are made lines and readings by
  `photogen_td1s`, as on the desktop, and a reading then goes where it
  goes there. Other browsers' rows say plainly that they cannot read a
  serial port and that Chrome, Edge or Opera, the desktop app and
  `photogen library read` can; a page that is not a secure context says
  it needs https. `navigator.serial` is reached by name, so no unstable
  web-sys bindings are needed.

- **A toolbar along the top.** "Open…", "Export…" with an options menu
  beside it ("Frame for photographing", disabled with its reason for a
  cutout and for a rear-lit print; "Keep the photo in the file"; "Show
  the last export…"), "Crop", "Printer: <name>", which opens the
  printer's window, and the buttons "Levels" and "Statistics", which open
  the right dock on those tabs.
- **Inputs, on the left: three panels.** Image (the photo and its three
  maps), Filaments (the library, the calibration and the filaments to
  print with) and Settings, stacked in a column. Each has a heading that
  stays in place, folds the panel and holds the panel's own buttons; only
  the body under a heading scrolls. Image is as tall as its four rows.
  The edge between Filaments and Settings is dragged, and a folded panel
  gives its room to the next. The column's width, the Filaments panel's
  height and which panels are folded are remembered. They are stacked
  rather than side by side because three columns left the two pictures
  under 500 points wide at 1280 (a browser tab's usual width), while
  stacked the pictures keep the rest of the window.
- **What the Image panel and Settings take in.** A photo, opened or
  dropped on the window, and an optional depth map, an optional shading
  map and an optional subject mask. A shading map (a picture of the
  scene's light, which `tools/shading_map.py` makes outside the screen;
  nothing here makes one) brings lifted shadows with it, at the share of
  the shading the core starts from. Its Shading section of Settings has
  "Shading kept" for that share and, with a subject mask open, "Subject
  only", which keeps the change to the subject, ticked unless unticked
  ([tone and detail](tone-and-detail.md)); it is kept at no more than 768
  pixels on its longer side, and "Source" shows the picture so lit. The
  desktop's command line takes `--shading` and the page's address
  `shading=`. A depth map brings texture with it, at the height the core
  starts from, in a Texture section with "Height" (to 8 mm),
  "Smoothing", "Steps" and "Steep parts"
  ([depth and texture](depth-and-texture.md)). A mask switches the
  Cutout section on, in its heading, with "Size by subject", "Smooth
  outline", "Narrowest part", "Border", "Border filament", "Border
  height", "Border rise" and what the piece "Hang by": None, a hole, a
  loop or a tab, with the hole's diameter ("Hole"), the loop's ring width
  ("Loop ring"), the tab's width and fillet radius ("Tab width", "Tab
  fillet"), the tab's height ("At least", with a "Least height", or "As
  border", the default) and the "Place". The rows that depend on a
  choice show only under it. A width the nozzle cannot print, or prints as one fragile line, gets a few words in the warning colour on a row under its control, the reason on hovering (`job::width_warnings`, as `simulate` words it); a tab the last plan made thinner than holds a key ring gets the same under "Tab height" (`Planned::tab_warning`), and the report's warning line.
- **The Filaments panel** has the library (the user's own, or HueForge's
  if they have not made one, unless another is opened) and a calibration
  file (`calibration.json` in the working folder if there is one) as file
  rows, then the filaments as one table: the chosen filaments first, in
  tool order, then the other owned ones, each with swatch, TD and a mark
  for measured ones. Up to one per tool is chosen, one of them as the
  base, and in flat mode any of them as "Never on top". "Suggest…" and
  "Manage…" are in the panel's heading.
- **Maps made here.** "Make" on the depth map row runs Depth Anything V2
  Small on the whole image; "Find" on the subject mask row runs BiRefNet
  lite within the crop in force, and the mask it returns is placed back in
  the whole image's frame, nothing kept outside the crop. The row's hover
  says that cropping to the subject first gives a better mask. Each runs
  through `Host` on a thread of its own, one model at a time, beside
  planning; the row shows the step from the model (checking, fetching
  with megabytes and a bar, loading, running with a bar, finishing) and a
  Stop button. Before a model is first fetched the screen asks, naming the
  model, its size and licence, the Hugging Face address and the folder it
  will be kept in; once the file is there it does not ask again. A
  failure shows the models crate's message, which names the address and
  where to put the file by hand. A made map is used at once as an opened
  file would be (a depth map brings texture, a mask turns the cutout on),
  rounded as its PNG would store it, so the plan is the one its saved file
  gives. The row says "made here", and "Save…" in its "…" menu writes a PNG. When the
  crop changes after the subject was found, the row says the mask was
  found within another crop and offers "Find again"; it does not run
  on its own. The subject model stays loaded after its first run, so a
  second mask is quicker. "Make" and "Find" wait while picking.
- **Picking the subject by clicking it.** "Pick…" beside "Find" opens a
  picking view in the middle, in place of the pictures (the crop tool and
  the hole's placing give it up, and take it back): the photo within the
  crop in force, as "Find" looks within it. A click says "this is it"; a
  right-click or a Shift-click says "not this"; a caption over the
  photo says so. Clicks are marked, green with a plus and red with a minus. Undo
  (or Ctrl+Z) takes back the last click or stroke, or the clearing of
  them; Clear takes them all away. What the mask would keep shows as soon
  as the model answers: the rest of the photo is dimmed, and a white line
  with a black one outside it runs along the mask's edge, so that it
  reads on a subject of any color. It is drawn from the model's mask
  enlarged as "Use" enlarges it and cut at one half, as a print's outline
  is, at 1024 pixels on the longer side of what is shown
  (`Picking::covered`, `kept`, `pick::drawn`): a pixel is plainly in or
  out. Smaller and Larger step through
  the model's guesses by the share of the photo they cover; guesses with
  nine tenths of their cells in common are one size (on the frog two of
  the four are the whole frog), so a step always changes what is shown. The
  line beside them says which size is in use, of how many, its share, the
  model's confidence and whether it is the model's choice (`Choice::Auto`,
  which a new click's answer starts as) or the user's; the size in use is
  the mask the next click's answer starts from. "Use" makes the guess the
  subject mask: it is brought to the photo's size and placed back in the
  whole image off the screen's thread, rounded as its PNG would store it,
  and then is exactly a mask from "Find": the cutout comes on, the row says
  "picked here", "Save…" in its menu writes it, and a later crop marks it "Picked
  within another crop" with "Pick again…". "Cancel" leaves the masks as
  they were.
  - **In turn.** The model is asked about one click more each time, with
    the mask in use of its answer to the clicks before to start from
    (`Picking::next_request`, `Host::answer_clicks`); the first question
    is the clicks up to the first on the object. Asked about every click
    afresh, as it was at first, its mask broke up as clicks were added
    ([findings](../findings.md), 2026-12-23). Up to 32 answers are kept,
    each with the clicks and sizes it follows from, so Undo goes back to
    the answer shown before without asking, and clicks whose answers are
    gone are asked about again in turn from the first.
  - **The brush.** "Brush" beside "Click" turns the pointer into a round
    brush, shown as a ring, its radius set by a number field (0.3% to 15% of the
    longer side of what is shown, 2% to begin with). A drag paints the
    photo under it into the mask; a right-drag or Shift-drag paints it
    out. Strokes lie over whatever the model answers, in the order made,
    and are undone one at a time with the clicks. With no click on the
    object, "Use" makes the mask of the strokes alone, without the model.
    On the mask, a stroke is wholly in or out with its rim softened over
    a pixel (`SubjectMask::paint`).
  - **Taken up again.** What a mask was picked with (the clicks, the
    sizes, the strokes, what there is to undo, and the model's last
    answer) is kept beside it (`pick::Kept`) while it is that mask:
    "Pick…" then opens the view as it was left, asking the model nothing
    unless the crop has changed, and "Clear" starts afresh. Finding,
    opening or clearing a mask lets it go, as closing the app does.
  - **Touched up.** "Touch up…", under the subject mask's row once there
    is a mask, opens the view on the mask as it is, wherever it came from
    (`Target::Mend`): what it has shows as kept, clicks lay the model's
    answer over it (the more covered of the two at each pixel), and the
    brush paints parts in and out of both. A mask made this way is
    touched up again from what it is; "Pick…" on it starts afresh.
  - **Off the screen's thread.** Opening the view has the host see the
    photo within the crop (`Host::see_for_picking`): it fetches the two
    files if asked to, reads the model, shrinks the photo and runs the
    encoder on a thread of its own, showing the step and a Stop button as
    "Make" and "Find" do. Each click is asked about on a
    thread of its own (`Host::answer_clicks`), one request at a time:
    clicks made while one is answered are asked about, in turn, when it
    returns, and the last answer stays drawn until the next replaces it.
    Answers carry the picking's ticket and a request number; others are
    let go.
  - **The photo, the crop and the image.** The host keeps the photo it saw
    last (about 4 MB) beside the model, so opening the view again on the
    same photo and crop answers at once. Clicks are kept as shares of the
    whole image: when the crop changes underneath (its numbers in the
    settings), the photo is seen again within the new crop, clicks inside
    it are kept and the rest dropped. Opening another image ends the
    picking and the row says so.
  - **First use.** Before the model is first fetched the same window as
    for the other models asks, naming both files (MobileSAM's encoder, 28
    MB, and decoder, 16 MB, both MIT), their addresses and where they will
    be kept, and offers to fetch 45 MB.
  - **Memory.** The click model, once read, stays loaded until the app
    closes, as the subject model does, with the last photo seen: about 160
    MB once clicks of one, two and three points have been answered. It
    runs on `objects::threads()`, half the processors.
  - **For what.** A picking is made for a `Target`: the subject mask,
    the subject mask touched up, or
    a level (`ForLevel`: a new one, one picked again, or one touched
    up, the level known by an id that stays with it as it moves). The
    view's title says which, and its words ("click the object",
    what "Use" and "Cancel" do) follow.
- **Objects on levels** (`app/levels.rs`), in the Levels tab of the right
  dock: buttons for the list, one row for each level (color, name,
  height, layers), bottom first (laid down first; a later one lies over
  an earlier one where they overlap), and under the list the selected
  level's details and actions. Making, opening or receiving a level opens
  the dock on this tab.
  - **Made by clicking.** "Pick a level…" opens the picking view; while
    picking for a level, the levels already made are tinted over the
    photo in their colors (each mask shrunk to 512 px on its longest side
    once, when first drawn), all but the one being picked again or
    touched up, which shows as what the mask would keep. "Use"
    makes the guess a level of its own, named "Level N" and a millimetre
    above the highest so far; the dock then says "Picked a new level, 1
    mm up. Name it and set its height below."
    The mask is brought to the photo's size and rounded as its PNG
    stores it, as a picked subject is.
  - **Each level** is a row of the list, dragged to reorder it. The
    selected level's section under the list has "Name" (a text box),
    "Height" (a number field, 0 to 10 mm, with the whole layers it rounds
    to), "Order" (its place in the order, with buttons that move it
    earlier or later), "Mask" (the file name, or "made here", with
    "Save…" for its mask as a PNG, the form `simulate --level` reads),
    "Pick again…" (a new mask in place of its own, the view opening with
    what it was picked with while its mask is that pick), "Touch up…"
    (its mask kept, with another pick laid over it, the more covered of
    the two at each pixel, or mended with the brush) and "Remove". One
    picked within a crop other than the one now set says so.
  - **The cost** in a notice under the list, from the heights and the
    stack in force: "Colors lie in 15 printed layers instead of 5, so
    expect about 3.0 times the tool changes. Levels within 0.40 mm of
    each other share layers.", in the warning color from twice; with every
    level on the ground it says that the levels add no tool changes; with
    texture it adds that texture spreads the colors over more layers. The
    hover explains why.
  - **Kept.** "Save the levels…" in the dock's "…" menu writes every level,
    names, heights, masks and filaments, as one levels file
    (`PHOTO-levels.json`, a download in a browser), and "Open levels or a
    mask…" in the same menu reads one back in place of the levels on
    screen, or adds a single mask picture as one more level, 1 mm up
    ([depth and texture](depth-and-texture.md)). Settings never carry the
    levels: they are put into the plan's settings when it is asked for,
    left out of saved and remembered settings, and a settings file that
    names some has them dropped, with a note saying so.
  - **Planned** as `simulate --level` plans: the plan's settings take the
    levels, names and heights, and its maps the masks, in order; in
    relief they are left out (the dock says why) and the relief plans. A
    change of name or height plans again as any setting does; a change of
    mask, order or count as a new map does. Once the first plan with
    levels arrives, the "Levels" picture, in a view's "More" menu, shows
    the image as planned, each level tinted in its color over it (55%),
    the ground as it is. The Statistics tab has a Levels section naming
    each level with its share, height, layers and the mean color error
    over it, as `simulate` prints, and its Texture section becomes
    "Levels and texture". The 3D view, the predicted print and the export
    show the levels as any plan's.
  - **The subject as a level.** "Subject as a level" in the Levels tab
    adds the subject mask, whichever of "Find", "Pick…" or "Open…" gave
    it, as one more level called "Subject", a step above the highest,
    whether or not the print is cut out to it; so the subject that
    BiRefNet found can stand on a level with separate filaments. A mask
    found within a crop carries the "Picked within another crop" mark as
    a picked level does.
  - **Separate filaments** (`Row::own`, a `Choice` as the print's
    filaments are). The selected level's Filaments section has "Print
    with": "Shared" plans the level with the print's filaments, and
    "Separate" shows a table of owned filaments like the Filaments
    panel's (swatch, TD, base, never on top; `choose_filaments`, shared
    with the panel), to choose up to as many as the printer holds,
    numbered by no tool since the tools they go in are worked out by the
    plan. Nothing chosen plans the level with the shared filaments;
    choosing "Shared" clears the separate ones. Changes are planned as any
    setting's are. They go to the plan as `simulate --levels`
    gives them: `photogen_io::levels::with_filaments` finds them in the
    library by label and appends those the print lacks after the print's
    own, and `Settings::print_set` says how many are the print's; with
    none added the job is exactly the one made before levels had sets.
    Every picture, the 3D view, the layer colours and the report index
    that whole list. They travel by label in the levels file; one opened
    from a file written by hand, with parts of labels as the command line
    takes them, is matched to whole labels when read. A settings file
    never brings `print_set`, as it never brings levels.
  - **Height help.** Where any level has separate filaments, each level
    standing lower than `Settings::least_level_mm` (the least height at
    which the printer holds what every layer needs, its colors clear of
    those below it that use other filaments), counted in whole layers,
    is marked too low in the list, and its section says "Too low for
    separate filaments." with "Raise to <height> mm", which sets it. The
    planner's refusal is shown under the list in full, wrapped, as well as
    in the status bar.
  - **Smooth edges.** With any level in the list, "Smooth edges" (on to
    begin with) prints the cliff round each level as a curve rather than
    a wall stepped at every pixel. It is the same setting as the cutout's
    "Smooth outline", shown in both places, since a print can have levels
    with no subject mask. The 3D picture shows the curve; the flat
    pictures stay pixel by pixel.
  - **Suggestions for a level.** "Suggest…" in the selected level's
    Filaments section, once "Separate" is chosen, opens the suggestions
    for that level: the window is titled for it, the ranking judges the
    level's part of the picture as a cutout's subject is judged
    (`SuggestOptions::keep`), "In every set" offers the level's separate
    filaments, and "Use" makes the set the level's own, leaving the
    print's alone. "Suggest…" in the Filaments panel goes back to the
    print's. Each ranking judges what its set would print
    (`levels::printed_by`): a level's separate set, the level where no
    later level lies over it; the print's, the ground and the levels
    without separate filaments; both within the subject when the print is
    cut out. The window says so ("…the whole photo, leaving out Subject,
    which has separate filaments"), and a ranking is made again when a
    level is given or loses its separate filaments, moves in the list or
    changes its mask. A rear-lit print has no levels, so its filaments
    are judged by all of it.
  - **In a browser** the same: picking runs in the model worker, the masks
    go to the planning worker with the other maps, and saving is a
    download. The settings cross to the worker as the text of a settings
    file inside the message, since postcard, reading fields by place,
    cannot read a settings field left out when empty.
- **The printer** (`app/printer.rs`). "Printer: <name>" in the toolbar
  opens a window, at any time, and the set-up guide's first step holds
  the same controls: the template to start from (the five of
  [export](export.md), and "Your own: <name>" once the user has described
  one), its name, how it changes filament (a toolhead for each, or one
  nozzle fed by a filament changer), the filaments it holds (1 to 16), its
  bed (width by depth, in mm) and its nozzle: 0.2, 0.4, 0.6 or 0.8 at a
  click, or any value from 0.1 to 2 mm typed or dragged. Under them, for a
  template, the maker's specification it came from with its address; a
  line that every measurement so far was printed with a 0.4 mm nozzle and
  0.08 mm layers, so a plan at another is the model's prediction (in the
  warning colour when the nozzle is not 0.4 mm); and for a fed nozzle the
  sentence the statistics carry about its changes. A change plans again.
  The printer is part of the settings ([export](export.md) says why), so
  it is remembered with them, kept by "Defaults", and taken from a loaded
  settings file with a note in the status bar when that changes it. A
  printer that is no template is also kept as the user's own, to go back
  to. What follows the printer: the Printed width field runs to the
  bed's width, the Pixel size's Auto is the nozzle, the thin-width
  warnings measure against the nozzle, the filament list lets up to as
  many be chosen as the printer holds and numbers them by tool on a
  toolchanger and by slot on a fed nozzle, with an orange line when more
  are chosen than it holds (from a printer changed under them; they are
  kept), and "Suggest…" ranks sets of as many as it holds, following a
  change. A fed nozzle's plan has the changes sentence under "Total:" in
  the statistics and on the status bar's headline's hover.
- **What could I buy?** A box beside "Owned only" in the suggestions.
  Ticked, the ranking also says what one more filament would bring (see
  [filament library](filament-library.md)), listed above the sets of the
  user's own filaments: kinds of filament to look for from any maker, then
  filaments of Polymaker's list, each with score, gain, color, TD and the
  set it joins. "Use" works where every filament of the set is in the
  library. With the best gain under 0.5 it says that no one filament
  would visibly improve on the best set. It crosses to the browser's
  worker with the rest of the ranking.
- **Suggested filaments** ("Suggest…" in the Filaments panel's heading) rank sets
  through the core's own ranking, as `photogen suggest` does: the image,
  the crop in force and, for a cutout, its subject, judged as a flat print
  of the settings' layers. Options: owned only (on), filaments per set (one
  per tool) and which of the chosen filaments must be in every set. The
  best eight are listed with score, swatches and names, the base marked,
  how many are measured, and "Use", which chooses that set and base and so
  plans it. The window says that the score comes from a thousand pixels
  of the image at about a print's detail and runs lower than a plan's
  color error, and that unmeasured filaments make
  a set less certain. Ranking runs off the screen's thread, 0.4 s after
  the image, crop, subject, library or options last changed, one at a
  time; a ranking whose inputs changed, or that ends after the window is
  closed, is let go.
- **The filament library** ("Manage…" in the Filaments panel's heading) lists every
  filament with swatch, brand, name, material, TD, an owned tick and the
  measured mark, with a filter. Filaments are added and changed in a form
  (color by picker or `#rrggbb`, TD, material, brand, name, owned) and
  removed after a confirmation; owned is ticked in the list. "Import…"
  brings in a library file, HueForge's or photogen's, and "Import
  HueForge's library" in the "…" menu beside it its personal library, all
  of it or with "Owned only" the owned filaments, and
  says how many came in and how many were there already. Changes are
  written with `photogen-io`'s `save_library`, which refuses a file that
  is not photogen's own; a refusal is shown in the window. When the screen
  is reading HueForge's library because the user has none of their own,
  the row says so, and the first change, or "Make my library from this",
  makes their own library from it. A photogen library that was opened is
  changed in place; a HueForge file that was opened is only read, with the
  offer to bring it in. After a change the list is read again, and chosen
  filaments stay chosen by brand and name, a renamed one under its new name.
- **The TD1S in the library window** (`app/meter.rs`). While the window is
  open the host listens for a TD1S meter on a thread of its own, finding
  its port by USB ids among the ports listed, none opened to look, and
  looking again every 2 s while it is missing or lost. The TD1S row says
  "listening on COM14", or "not found" with why, and has a port chooser
  ("found by USB ids", or any port listed). A circle in the list's TD1S
  column chooses the filament readings go to, beside "agreeing/all" and
  "settled" once three agree (the hover lists every reading, the set-aside
  and ceiling ones marked). A reading goes to the filament whose form is
  open, or else to the one chosen, and is kept with it at once. The row
  shows it with its swatch, "Set aside: it disagrees with the others" or
  "the meter's ceiling: suspect" when it is, then how many agree: "2 of 3
  readings agree; 1 set aside. Push it through again", or once settled,
  the median with its swatch beside the filament's current TD and color.
  "Use its TD" takes the median TD with one click and leaves the color;
  "Use its color and TD" takes both, and says on hovering that the
  meter's color is of light through the strand, for a filament with no
  published color. Each is disabled, saying why, until three agree or
  once the filament has that value. A filament's open form has the same
  two. Agreement follows
  the rule in [filament library](filament-library.md#td1s). So reading a
  spool is one click to choose it, three or more pushes of the strand, and
  one click to use the value. In the add-a-filament form every reading is
  kept with the filament when saved, and the color and TD are filled once
  three agree; in a filament's form a reading is kept at once and, once
  its readings settle, the form's two buttons put the median in the
  fields for Save. A reading with no filament to go to is shown with "Add a filament
  with it…".
  Readings are written one at a time, each after the last has been read
  back. A library changed only in its readings is not planned or ranked
  again. In a browser the meter is read over Web Serial (see "In a
  browser" above).
- **"Update values…" in the library window** (`app/filaments.rs`:
  `update_window`, `take_updates`; `library.rs`: `Change::TakeBetter`)
  lists every filament that could take a better color or TD, by the
  order of sources in [filament library](filament-library.md)
  (`Published::better_values`): Polymaker's published color and TD where
  Polymaker lists the filament, naming the maker's filament where the
  library calls it otherwise (a PolyTerra color under its Panchroma Matte
  name), or the settled TD of its TD1S readings where it lists none,
  never the meter's color. Each row shows the filament, its swatch and
  color now and the new one, its TD now and the new one, where the values
  come from, and "measured" for a filament measured from a chart, which
  keeps planning with its measurements. Every row starts ticked, and the
  window says that a value typed by hand looks like any other here.
  "Update N filaments" takes the ticked ones in one change, all or none,
  and one save, as `photogen library update --apply` does, and a plan is
  made again where a planned filament changed. On HueForge's own library
  the first update makes the user's own, as any change does; a file
  opened only to read refuses it. The button is disabled, saying why,
  when nothing would change. The rows are worked out again each frame
  from the library on screen, so a reading that arrives shows at once.
  Seen in a picture (`out/app/library-update.png`, from the
  `library_with_td1s` screenshot test), not used by hand or in a browser.
- **The first run: the set-up guide** (`app/wizard.rs`, a window titled
  "Set up your printer and filaments"). It opens by itself when all three hold:
  nothing is remembered from an earlier run (the screen's saved state:
  eframe's storage on the desktop, the page's storage in a browser; the
  desktop's `--fresh` and the page's `?fresh` count as nothing
  remembered), no library was named (`--library`, `?library=`), and the
  library first read is not one of the user's own (there is none, or it
  is HueForge's personal library read in its place). It never opens by
  itself for anyone with a library of their own or a remembered run, and
  it is reopened on purpose with "Set-up guide…" in the library window or
  "Choose your filaments…" in the empty Filaments panel, at its second
  step, with the first a click back.
  1. *Your printer.* Opened by itself, the guide starts here, with the U1
     chosen: the printer's controls as its window has them (above), and
     "Next". The next step shows "Printer, <name>", with "Back" to come
     back.
  2. *Where your filaments come from.* From HueForge: on the desktop,
     "Use" for HueForge's filament library when it is found (only read),
     and "Other file…"; in a browser, "Choose a file…" to upload one. Or
     "Choose from 193 filaments" of Polymaker's, with a line saying the
     figures are Polymaker's own (its sheet and the date converted), that
     a maker's figures are a weaker guide than a measurement (15.4
     against 2.3 on a printed sheet), and that the 8 marked measured plan
     with this project's measurements. Or "Add them by hand", which
     closes the guide and opens the add form; the empty Filaments panel
     then says what it said before, with the guide among its ways in.
  3. *The filaments you have.* The filaments offered, with a filter
     (name, product line, brand, and older line names such as PolyTerra),
     a product line (Polymaker's) or brand (a file's) to show, "Ticked
     only", and "Untick those shown". Polymaker's come with none ticked; a
     file's come ticked as it marks them owned, to be checked. Filaments
     the user's library has already are shown greyed, "in your library",
     and cannot be ticked. "Make my library (N ticked)" puts every
     filament offered in, the ticked marked as theirs, or "Add N to my
     library" adds those not there to the user's own, leaving every
     filament already there as it was.
  4. *Your library is ready*: how many filaments, how many marked as
     theirs, where it is kept, and the next step ("Open a photo to plan a
     print of it, or drop one on the window.", with "Open a photo…"). The
     library is written as the first-library rules
     say ([filament library](filament-library.md)): never over one that is
     there, with the project's measurements beside it unless a calibration
     is there, which the screen then uses unless one was chosen.
  The library window marks a filament carrying a maker's figures
  "maker's", with the same words on hover, and above the filament list a
  line says how many of the owned carry Polymaker's figures.
- **The next step, where the user looks.** Until a plan is on screen the
  views say what is missing, with a button that does it: "Open a photo to
  plan a print of it, or drop one on the window." with "Open a photo…"
  in the Source view; in the other, "No filaments yet…" with "Choose your
  filaments…", "Open a photo to plan a print of it.", "Tick up to {n}
  filaments to print with on the left, or let Suggest… rank sets of them
  for this photo." with "Suggest filaments…", the core's refusal ("Cannot
  plan this print: …"), or "Planning…". Above the filament table a notice
  says the same for the list: open a photo first, tick up to as many as
  the printer holds or press Suggest…, how many tools are used, or that
  no filament is marked as owned. The status bar says the step at its
  left too ("Next: open a photo with Open…, or drop one on the window.",
  "Next: choose your filaments…", "Next: tick up to {n} filaments on the
  left."), and once planned, "Next: Export…" until something is exported.
  The add-a-filament form says what
  color and TD are and where they come from, and the first one opened in
  a run says once how far typed-in values can be trusted (15.4 against
  2.3 on a printed sheet) and what measures a filament today.
- **Settings.** One control for each field of the core's `Settings`,
  starting from `Settings::default()`, in folding sections: Print,
  Layers, Color, and Texture, Shading and Cutout when the photo has the
  map for them. Layers, smoothness, smallest region and pixel size have
  an "Auto" button on the field that leaves the choice to the core and
  shows the value in force. Controls that do not apply in the current
  mode are hidden. The heading's "Save…", "Load…" and "Defaults" save,
  load and reset settings; "Defaults" leaves the filament choice alone.
- **The crop.** Its four numbers stay as a fine adjustment, and "Crop" in
  the toolbar (or "Draw" beside the numbers) shows the whole image with
  the crop as a rectangle to drag by its edges, corners or middle, what is
  left out dimmed. It can keep its shape while dragged; double-click or
  "Whole photo" takes it off. Nothing is planned until the drag ends. When
  a cutout is sized by its subject the crop is the area the subject is
  looked for in, and is labelled so.
- **Placing a hole, loop or tab.** "On the picture" beside the cutout's
  "Place" shows the whole image, the crop dimmed round it, and a click
  puts the hole, loop or tab on the outline nearest the point clicked
  (`Settings::hang_at`); a ring marks the point. "Above the center" there,
  or "Center" beside "Place", goes back to straight above the subject's
  centre of area; "Done" returns to the pictures. Each click is planned.
  Placing and cropping take the middle in turn.
- **Planning.** A change is planned 0.4 s after the last one, off the
  screen's thread, one plan at a time. A change made while a plan runs
  stops that plan at its next stage and is planned instead. The status
  bar names the stage a plan has reached, with a Stop button, then how
  long it took, or what the core refused and why. A plan stopped with the
  button is not planned again until a setting or input changes, and the
  status bar says so.
- **Pictures, in the middle.** Two views, each with a header of buttons
  for Source, Print, 3D, Layers and Error and a "More" menu for the
  others (shaded surface, as measured, light off, height, ramps, the
  cutout and the levels), then "Fit" and a button that maximizes the view.
  A narrow header falls back to a drop-down. The views zoom and pan
  together, and magnified pixels are drawn as blocks, one per nozzle
  width. The layer's and the 3D view's own controls sit over their own
  view. The divider between the views is dragged, and double-clicked back
  to automatic. Where nothing is printed (what a cutout cuts away, a
  layer's empty cells) a gray checkerboard shows through, its squares a
  fixed size on screen.
- **3D** (`solid.rs`) draws the print as a solid, as a slicer's preview
  would: every column at its height from the print volume, its top in the
  predicted color of its pixel, its exposed sides in the filament printed
  at each layer there, and nothing where the print is absent, so a cutout
  stands alone. Light comes from the upper left of the image and mostly
  from above, as on the shaded picture: tops keep their predicted color
  and sides turned from the light are darker. Drag turns it, a drag with
  the right or middle button moves it, scroll zooms about the pointer and
  a double-click or "Front view" goes back to the first view, from in front
  and a little to the left. A "Height" field over the view stretches heights from true scale up
  to 10 times. The view fits what is printed,
  not the rectangle it was cut from.
  The solid is built once per plan, on the planning thread: level runs of
  each row become one top whose colors come from a picture of the
  prediction, and sides are merged where they stand on the same height
  with the same bands. Each frame projects its corners in parallel
  projection and hands egui one mesh of triangles drawn far side first;
  for a height field drawn row by row and run by run from the far corner
  that order is exact, so no depth buffer or GPU code of its own is
  needed, and it draws the same way in a browser. Each face is drawn half
  a point larger than it is, to close the cracks where one long top meets
  several short ones.
  - **A cutout's outline as the export has it.** A smoothed cutout's plan
    carries the export's own corner positions (`Planned::outline`, a
    `CornerShift`, holes and tabs rounded into it by the hanging code).
    The solid moves every corner of the lattice by it, and builds each
    pixel with a moved corner on its own, as the export does, so the
    outline, the border's edges, the hole and the tab are the curves and
    circles the slicer shows. The export moves corners only near the
    outline and along the cliffs between levels, which it draws as
    curves the same way, so colors and texture's steps inside stay on
    the pixel lattice in both. A wall moved off the lattice's directions is lit, and turned
    away from the eye, by its own direction, kept beside the solid for
    those walls alone.
  - **Smoothed edges.** egui blends the edges of what it draws itself but
    hands a mesh's triangles to the graphics card as they are, so on the
    desktop the window is drawn with four samples a pixel (eframe's
    `multisampling`, which its wgpu renderer honours). In a browser eframe
    asks for a WebGL context with the browser's defaults, which include
    antialiasing; nothing is set for it there.
- **Statistics, in the right dock.** What `simulate` prints, as labelled
  values in folding sections (Print, Color error, Tool changes,
  Filaments, and Levels, Cutout, Texture, Relief, Light and Layers where
  they apply), in the dock's Statistics tab, which the toolbar's
  "Statistics" button opens. The status bar always carries the headline:
  the print's size, its color error and its tool changes. For a print
  with levels with separate filaments the statistics add, as `simulate`
  does, a section "Filaments of <level>" for each such level's set
  (`Planned::sets_lines`), the mean color error by level in the Levels
  section (`Planned::level_errors`), and, under Tool changes, a "Pause n
  of m" for each pause: its height and, by the slicer's filament numbers,
  what comes out and what goes in, from the same `Sheet` the export
  gives. The headline then ends "pauses once to change filaments" (or "N
  times"), and its hover lists the pauses. Where some layer needs more
  filaments at once than the printer holds (`Planned::schedule` is none)
  the headline says so in the warning colour, and the statistics say that
  no loading prints it: choose no more for the print than the printer
  holds, and give a level separate filaments. The Filaments panel, with
  more chosen than the printer holds, says to untick some, a level being
  able to have separate filaments.
- **Export.** A 3MF, framed for photographing or not, written with its
  description and preview by the same code as the CLI's. A window then
  gives the slicing instructions. A cutout cannot be framed, and the
  screen says why. For a print that pauses, the window gives the layer
  height and infill, says where the sheet of filament changes was
  written (`NAME.swaps.txt` beside the 3MF, by `photogen_io::write_export`)
  and shows it, `Sheet::text` in a scrolling box with "Copy": what to load
  at the start, each pause with its height, layer number and changes, and
  the slicer's and printer's notes. In a browser the worker sends the
  sheet's text back with the 3MF (`ExportedFile::sheet`) and the page
  downloads it as a second file, `NAME.swaps.txt`, and shows it the same
  way. An export with no pause is shown as before, its filaments in tool
  order.
- **A print keeps its project, and opens again.** An export puts what the
  plan on screen was made from in the 3MF with the model ([export](export.md)):
  the photo's own file where the host had it (`Event::Image::source`; a
  16-bit PNG of the picture otherwise), the maps, the levels, the
  filaments as planned with and the settings the job was given
  (`App::project`, taken only from a plan made from the inputs as they
  are). The export's window says the file holds them, and that whoever
  is given the file is given the photo. "Open…" takes
  such a 3MF as it takes a photo, as does a file dropped on the window
  and the command line: the host tells a 3MF from a picture by its first
  bytes (`host::opened`) and the screen puts the project in place of
  what is there (`App::open_project`): photo, maps (their rows name the
  3MF), levels with their own filaments, the print's filaments by label
  with the base and the never-on-top marks, every setting, the printer
  (said in the status bar when it changes) and the "Frame for photographing" option. The
  status bar says "Opened NAME.3mf as it was exported".
  - **The same plan.** What is opened is planned as it was exported: the
    job's settings, filaments, picture and maps are equal, value for
    value. A shading map is kept at the size and in the 16-bit values a
    file of it holds (`photogen_io::picture_as_saved`), as depth maps and
    masks already were, so the map planned with is the map kept.
  - **The library as it is now.** The filaments are found in the library
    by label and planned with its values. Where those are not the values
    kept in the file, a note names each filament and what changed: its
    TD, its color, its measured optics, or that it is no longer there
    (`project::changed_since`).
  - A 3MF with no project is refused in the status bar with why.
  - **Without the photo.** "Keep the photo in the file" in Export's options menu, ticked
    unless the user unticks it and remembered between runs, says whether
    an export keeps the photo, the depth map and the shading map or only
    names them ([export](export.md)); the export's window then lists what
    the file names and says to keep those files. Opening such a file, the
    desktop looks in its folder for each named picture and takes those
    that are the very ones. If the photo is still missing the print
    waits, the screen as it was, and the status bar asks for the photo
    by name and size; the next photo opened brings the print back if it
    is that photo, whatever it is now called, and is otherwise opened by
    itself with a note saying it is not the one
    (`App::photo_while_waiting`). A depth map or shading map the file
    only names is asked for the same way once the print is open, the
    settings that need it kept meanwhile; each one opened or made is said
    to be, or not to be, the map the print was planned with
    (`App::say_if_expected_depth`), until the very one has been.
- **Between runs** it remembers the library, calibration, filaments,
  settings with the printer among them, the user's own printer, which
  tab the right dock is open on (or that it is closed), the left
  column's width, the Filaments panel's height, which panels are folded
  and the split between the views.
- **Room for what comes next.** Corrections to a map (touching up the
  subject) belong on its row; choosing among several objects is the
  picking view asked for another target.

Inside, everything that touches the machine (files, dialogs, the planning
thread) is behind one interface, `Host`, with two implementations:
`native.rs` on the desktop and `web.rs` in a browser, chosen when the
program is built. The screen asks the host two questions about where it
is: whether the image models can run there, and whether a TD1S can be
read there. A finished plan reaches the
screen as a `Summary` of plain data, made where the plan was made; the
desktop's host also hands over the plan itself for exporting, and the
browser's keeps it in the worker. The 3MF's archive is written
as made on Unix whatever the machine, so a print gives the same file from
Windows and from a browser. The screen is tested against a stand-in for it, and pictures
of the screen are made by ignored tests in `tests/screenshots.rs`, which
write to `out/app/`. `library_with_td1s` needs only HueForge's library:
it copies its owned filaments to `out/app/td1s-library.json` as a library
of photogen's own, opens the library window, and hands the screen made-up
readings as the meter's host would (`library-td1s*.png`). `picking` needs
the photo, the click model and HueForge's library: it opens the picking
view through the desktop's own host, clicks through the screen's own calls
(not the pointer) on the frog, on the leaf and on the leaf with a "not" on
the frog, times each from click to tint, uses the frog and checks its plan
against its saved PNG's (`pick-*.png`). `mending` needs a photo and
clicks on it (`PHOTOGEN_APP_MARKS`): it makes each click in turn and
prints the model's confidence after it, drags the brush with the left and
the right button through the pointer itself, uses the mask, opens it
again and touches it up (`mend-*.png`). `project` needs a photo, and
takes its depth map and subject mask if given: it crops, changes
settings, puts the subject on a level, exports, opens a second screen
given only that 3MF, exports again and requires the two files to be the
same, byte for byte; then exports without the pictures into a folder
holding the photo and the depth map, opens a third screen on that file
and requires its export to be the first file again (`out/app/project/`).
`levels` needs the same as
`picking`: it makes
a "leaf" level from two picks and a "frog" level over it, writes the
list, the tints while picking, the levels picture and the 3D view
(`levels*.png`), and the statistics, masks, levels file and 3MF to
`out/app/levels/` for the command line to plan from, and opens the levels
file again to check it plans the same; with the depth map and a mask it
does the same textured and cut out. `own_filaments` needs the photo, its
subject mask and HueForge's library: it makes the subject a level with
separate filaments, first too low and then raised to the height
offered, and writes the list with its filaments and the statistics, and the
export's sheet (`own-*.png`), with the report, levels file, 3MF and
sheet in `out/app/own/` for `simulate --levels` to be compared with.
`solid_view` needs the photo, its
depth map and mask: it plans the frog cut out with a tab at 100 and 180
mm, times the solid's building and a frame, and writes the 3D pane alone,
whole and close on the tab and the nose (`solid-<view>-<tag>.png`, the tag
from `PHOTOGEN_APP_TAG`); with `PHOTOGEN_APP_SUPERSAMPLE=2` it draws at
twice the pixels and averages them back, standing in for multisampling.

`gallery` saves the same surfaces at 1024 x 700, 1280 x 800 and 1600 x
1000 points to `out/ui/gallery/<width>x<height>/<surface>.png`, for a
change to the layout to be compared before and after: `start` (nothing
opened), `flat` (the frog planned with four filaments), `views-3d-layers`,
`picking` (the click-to-pick view, once the click model has seen the
photo), one `window-*` per floating window over the flat plan (export,
suggestions, library, printer, the set-up guide's first step), then
`maps-level` (the frog with its depth map, its subject mask and the subject
as a level), `statistics` and `window-level-filaments` over that. It
drives the screen by its own calls, never by finding a control by its
label, so it keeps working as the controls change, and does not check
the pictures for unnamed controls. The frog is `PHOTOGEN_APP_IMAGE` or
the one in `test-images/`; its maps `PHOTOGEN_APP_DEPTH` and
`PHOTOGEN_APP_MASK`, or by default the ones made in the main checkout's
`out/`. The library is the one the desktop reads, which the harness's host
never writes. A surface that cannot be made is skipped and said, and the
others are still made.

## Results

From [findings](../findings.md), 2026-12-09:

- For the default frog, for the frog with a depth map, and for the frog
  cut out with a 2 mm border, the screen's statistics match `simulate`'s
  line for line.
- Planning alone, without reading the photo, takes 0.3 s for the default
  flat frog, 0.5 to 0.7 s with texture and 3.4 to 5.6 s in relief.
- The user's first try: it works for the basic workflow and is useful for
  experimenting, and it makes the need for depth and subject maps made in
  the app, and filament recommendations, more apparent. Their six layout
  points are recorded in findings.
- The 3D view of the 180 mm frog (450 x 300 columns), measured on this
  desktop: built in 5 to 10 ms; each frame projected and passed through
  egui in under 0.2 ms with texture and 2.6 to 8.3 ms in relief. A
  made-up 450 x 350 print with nothing to merge takes 0.08 to 0.28 s a
  frame. Drawing on the graphics card is not included.
- Drawing a cutout's smoothed outline in 3D (2026-12-10, the frog cut out
  with a 1.5 mm border and a tab, textured): at 100 mm the solid has 8,038
  faces instead of 5,106, built in 1.1 to 1.2 ms instead of 0.9 to 1.0 ms
  and projected in 0.13 to 0.18 ms a frame instead of 0.06 to 0.09 ms; at
  180 mm, 14,735 faces instead of 9,315, 3.4 to 3.5 ms instead of 2.8 ms
  and 0.32 to 0.33 ms instead of 0.13 to 0.14 ms. The worst case, with no
  outline, is unchanged (about 52 ms a frame projected). The tab's hole is
  drawn round and the outline as a curve, as the export has them.
- Suggestions for the whole frog from 22 owned filaments, sets of four,
  are ranked in 0.4 to 0.5 s, and list the same eight sets and scores as
  `photogen suggest`.
- For the frog, a depth map is made in the screen in 2.4 s and the subject
  found in 24 to 25 s; the plan from them, cut out with texture, matches
  line for line and layer for layer the plan from the PNGs saved from
  them. A second mask with the subject model kept takes 14.6 s instead of
  23.3 s, for about 0.3 GB held.
- Picking with many clicks ([findings](../findings.md), 2026-12-23, the
  screenshot harness on one of the user's photos): sixteen clicks, nine
  on a child and seven on the pushchair, blanket and snow round him, each
  answered 0.16 to 0.22 s after it; the model's confidence rises from
  0.90 at the second to 0.99 at the last, and the mask is the child
  without the pushchair in one piece. Drags with the left and right
  buttons made strokes painting in and out; the mask used opened again
  with its clicks, stroke and answer, nothing asked of the model. Tried
  by the user with a mouse the same day: "much improved"; the model's
  uncertainty is gone, so clicks on and off the object work as expected,
  the dimming is better, the white outline is unambiguous and the brush
  works well for touch-ups.
- A print opened again from its file ([findings](../findings.md),
  2026-12-23, the screenshot harness with the desktop's own host): the
  frog with its depth map, its subject on a level, a crop and changed
  settings, exported at 100 mm (27.4 MB); a second screen given only
  that 3MF planned it again in 1.9 s and exported the same file, byte
  for byte. Exported without its pictures it is 2.1 MB; a third screen
  given that file, in a folder holding the photo and the depth map,
  exported the first file again, byte for byte.
- Picking the frog's subject by clicking it (2026-12-10, measured with
  other work running on this desktop): the photo is seen 1.0 s after the
  view opens, the model read first; the first click's tint follows 0.16 to
  0.19 s later (1.2 s from opening), as the decoder is prepared for one
  click. Once a number of clicks has been answered, a click's tint is
  drawn 0.05 to 0.07 s after it; the first click of a new number takes
  0.15 to 0.3 s. Reopened on the same photo the view is ready in 0.005 s;
  a new crop is seen in 1.0 to 1.4 s. "Use" brings the guess to the
  photo's size in 0.1 to 0.2 s, and the plan from it matches the plan from
  its saved PNG line for line. On the frog the model's choice for a click
  on its back is the whole frog (22% of the photo), "Larger" the frog and
  much of the leaf (56%); a click on the leaf gives its upper part without
  the frog. Held: about 160 MB.
- In a browser (headless Chrome on this desktop, drawing through
  SwiftShader), the frog plans with the desktop's statistics line for line:
  3.5 mean, 95% under 7.9, 20 tool changes flat; 3.6 and 8.2 with texture;
  4.2 and 9.1 in relief. Its 3MF is byte for byte the command line's.
  Planning takes 2.3 to 2.9 s flat, 2.7 to 3.1 s with texture and 3.5 to
  4.1 s in relief (desktop: 0.3 s, 0.5 to 0.7 s, 3.4 to 5.6 s); reading the
  photo 1.6 to 2.7 s; ranking suggestions 6.0 to 6.9 s (desktop 0.4 to
  0.5 s). The first frame is drawn 0.15 to 0.46 s after the page is opened
  from a local server. The program is 7.5 MB (2.6 MB gzipped) with 85 KB
  of script.
- With the work in a worker, the page stays live while the frog plans:
  stages arrive as messages and Stop ends a plan at once. The statistics
  are unchanged line for line (flat, texture, relief), and the 3MF from
  the worker is byte for byte the command line's, flat and textured. In
  the same session, the frog planned in 3.2 to 4.3 s flat, 4.1 to 4.2 s
  with texture and 6.1 to 8.2 s in relief in the worker, against 2.3, 2.5
  to 2.6 and 3.9 to 4.0 s on the page; suggestions in 9.5 to 9.7 s against
  5.9 to 6.0 s. Much of the difference is the page drawing while it waits,
  in software in this headless browser: with the spinner taken out, flat
  planning in the worker took 2.8 to 3.0 s. Handing over the photo costs 0.02 s on
  the page and 0.03 s in the worker, the depth map 0.14 s, and reading a
  plan's summary (3.6 to 12.6 MB) 0.01 s. The worker's program is 0.8 MB
  (0.3 MB gzipped); the page's grew to 7.6 MB.
- The image models in the page (2026-12-11, headless Chrome on this
  desktop, software drawing, one thread, the frog, model files already
  kept by the page): picking, from opening the view to the photo seen
  6.0 s, with the worker started, the files read and checked and the model
  read, while the first plan ran beside it; the first click's tint 0.36 s
  after it (6.4 s from opening); later clicks 0.14 to 0.31 s; "Use"
  0.30 s. "Make" gave the depth map 11.1 s after it was pressed. The plans
  from both match the command line's from the desktop's maps line for
  line (textured 3.6 mean, 95% under 8.2, 59 tool changes; cut out, a
  piece 123.2 x 58.0 mm, 3.3 and 7.9 flat, 3.5 and 8.7 textured). The
  subject model fails there, out of memory. The page's own program grew
  by 50 KB (20 KB gzipped).
- The image models on threads in the page (2026-12-11, the same way, 8
  threads by the rule, against the single-threaded program the same
  hour): the photo seen 2.7 to 3.0 s after the picking view opened
  (4.3 to 4.6 s on one thread), the first click's tint 0.17 to 0.20 s
  later (0.25 to 0.27), "Use" 0.15 to 0.23 s (0.16 to 0.26), and "Make"
  3.5 to 5.0 s (9.0 to 9.4). Most of what remains on first use is reading
  and checking the files and reading the model (about 2.3 s), which
  threads do not speed. Once seen, a photo takes 0.8 to 1.0 s and a later
  click 0.04 to 0.05 s (2.3 to 2.4 s and 0.12 to 0.13 s on one thread).
  Plans match the desktop's as before; the threaded program is 20.8 MB
  (3.8 MB gzipped), the one-thread program 21.3 MB (3.9 MB), and a visitor
  downloads one of them.

- Objects on levels made in the screen ([findings](../findings.md),
  2026-12-11, the screenshot test `levels` on the frog, with other work
  on this desktop): the photo seen and the first click answered 1.1 to 2.5 s
  after the view opened on a new photo, 0.1 to 0.3 s on later pickings;
  the plan from a "leaf" of two picks at 1 mm and a "frog" at 2 mm has
  every line of `simulate`'s statistics from the masks saved from the
  screen, and from the levels file, and the same 3MF byte for byte, flat,
  textured and cut out; the levels file opened again plans the same.

- The set-up guide, driven on the desktop by the screenshot test
  `first_run` (no library, no HueForge, no calibration): it opened by
  itself; choosing Polymaker's list and ticking six filaments made the
  library (193 filaments, 6 owned) and its calibration in 1.1 s; from
  there to a plan of the frog took 3.7 s of the screen's time, clicks not
  counted, with the same set and numbers as the measured start before it
  (error 3.5 mean, 20 tool changes; a prediction). In headless Chrome on a
  profile that had never opened the page, the guide opened by itself
  ([findings](../findings.md), 2026-12-11).

## Idea

The user's original description asks for a Rust tool with desktop and
browser targets and all processing local. The UI is the same planning
pipeline the CLI runs, made interactive: pick an image and filaments, move a
few controls, see the predicted print beside the source, export a file for
the slicer.

### Requirements gathered so far

- **Desktop and browser** from the same Rust core, all processing local.
- **Live preview** of source beside predicted print, with the statistics the
  CLI prints (color error, regions, tool changes, print size).
- **A detail slider**, from smooth to detailed, that sets smoothing and
  segmentation strength together. The user asked for this on 2026-12-07
  after finding the defaults remove organic texture
  ([tone and detail](tone-and-detail.md)).
- **Mode and filament choice:** flat or relief, number of ramps, filament
  set with suggestions.
- **Objects and depth:** show the object map and depth map, let the user
  correct them, pick the subject of a cutout and order objects front to back
  ([depth and texture](depth-and-texture.md)).
- **Calibration and validation workflow:** generate a chart, load its photo,
  place or confirm corners, see the check images.
- **Explanations of trade-offs** in plain language, for example CMY with a
  key against a set picked for the image.

### What keeps the UI safe from changes in the planners

Calibration and the look of prints are still moving: defaults, the detail
control, how flat stacks treat translucent filaments, relief against a
hybrid. The UI is built so that none of that reaches it:

- **One job in the core.** `job::run` takes an image, the maps that go
  with it (a depth map so far), a filament set, a printer and a `Settings`
  value, and returns the plan with its statistics,
  the pictures that preview it and its print volume: crop, size, palette or
  ramps, plan. The CLI calls it and every front end will. A new planner
  option is one new field with a default, not a change to each front end.
  Settings read and write as JSON, and fields left out take their defaults.
- **Settings and defaults live in the core.** The UI draws its controls from
  the settings value and never holds a default of its own, so retuning after
  a print changes no UI code.
- **Previews are the core's pictures.** The UI shows what the core renders.
  If the model learns about light spreading between small regions, the
  preview improves without the UI knowing.
- **Filaments and calibration are data.** New measurements arrive as a new
  `calibration.json`.
- **One way to files.** `Planned::export` makes the 3MF, the description
  kept for `compare` and the preview, framed or not, and `photogen-io`
  reads libraries, images and depth maps and writes exports. The CLI and
  the app share both, so they leave the same files behind.

### Stages

1. **The job in the core.** Done for planning itself: the pipeline is out
   of `photogen-cli`, behind settings that serialize, and `simulate` writes
   the same files as before. `job::run_watched` tells a front end each
   stage as the run reaches it and stops the run when told to. The result
   that crosses a worker boundary as plain data is the app's `Summary`,
   built from `Planned`; the core's own result stays as it is.
2. **A planning screen on desktop.** Done and tried by the user: image
   in, filament set, mode, the controls that exist, source beside
   predicted print, statistics, 3MF out, with planning off the UI thread.
   Their layout points followed, with a 3D view of the print and library
   management.
3. **A fast preview.** Plan a reduced image while a control moves and the
   full one when it stops; keep what does not depend on the control
   (palette, ramps, pieces) between runs.
4. **The same screen in a browser.** Built and measured, with planning,
   suggestions and export in a web worker so the page stays live. Still to
   come: a try by hand in a real browser.
5. **Filaments.** Done apart from reasons: a library and calibration are
   loaded, measured filaments marked, sets suggested for what is on
   screen, and the library managed in the app. Suggestions do not yet say
   why.
6. **Objects and depth.** Maps made in the app are done, and the subject
   can be picked by clicking it; several objects, views and corrections
   are to come
   ([depth and texture](depth-and-texture.md)).
7. **Calibration and validation.** Chart, photo, corners, check images.
   This waits on corner finding and raw reading moving out of the Python
   helper ([calibration](calibration.md)).
8. **Desktop packaging.**

Stage 1 is useful with no UI at all.

### Approach

An all-Rust UI in egui, desktop first, with the browser build made from the
same code. The user prefers all-Rust, especially on desktop, and left the
choice to the agent (2026-12-09).

- The tool is used at a desk, beside a slicer and a printer, with local
  files. Desktop is where it has to be good.
- It is a tool of number fields, lists and image panes, with some drawing over an
  image (corners, object choice). That is what an immediate-mode toolkit is
  good at, and the screens call the core directly with nothing in between.
- One language, one build tool and one set of checks.
- egui draws the same UI to a canvas in a browser, which covers the
  browser target without a second front end.

What this gives up, and how the plan guards against it:

- **A browser page drawn on a canvas** has weaker text handling,
  accessibility and phone support than one built from web elements. That is
  accepted for a tool used at a desk.
- **A browser has no threads by default**, so planning there runs in a
  web worker, across a message boundary: the job's settings serialize,
  and the result crosses as the app's plain `Summary`.
- **Models in a browser** run through `photogen-models`, whose runtime
  (tract) compiles for the browser, in a worker of their own; a web
  inference library remains the fallback if a model needs more than tract
  gives there ([depth and texture](depth-and-texture.md)).
- **If the browser build disappoints**, a web front end can replace it over
  the same job without touching the core or the desktop UI.

Toolkits under licenses other than MIT or Apache-2.0 were not considered.

## Dependencies

- The detail control ([tone and detail](tone-and-detail.md)) for the slider.
  Until it exists the UI shows the separate smoothing options.
- Map inputs in the core ([depth and texture](depth-and-texture.md)) for
  stage 6.
- Corner finding and raw reading in Rust for stage 7; an LGPL raw decoder
  is accepted for it ([calibration](calibration.md)).

## Known limits

- On a phone the page loads and runs its models, but the screen is laid
  out for a desktop window and is not usable at that size (the user's
  report, 2026-12-11).
- On this desktop a whole `simulate` run of the 180 mm frog takes 0.8 s
  flat, 1.1 s with texture and 3.6 s in relief
  ([findings](../findings.md), 2026-12-09).
- **In a browser the page is still held while it reads a photo**, about
  2.5 s for the frog: decoding is on the page's thread. Planning,
  suggestions and export are in the worker.
- **The worker plans more slowly than the page did** in the headless
  browser it was measured in (3.2 to 4.3 s flat against 2.3 s), much of
  it from the page drawing its spinner in software meanwhile; on a real
  graphics card that drawing should cost little, which has not been
  measured.
- **The photo is held three times in a browser** once a model has run,
  by the page, the planning worker and the model worker: 218 MB each for
  the frog as linear color. Stopping a plan ends
  the worker, so the next plan hands the photo over again (0.05 s) and
  starts a worker (under 0.1 s); a ranking or export the worker had in
  hand starts again in the fresh one. The worker keeps only the last plan
  for exporting; a stale one is planned again.
- **A page opened as a file** (`file://`) does not start at all, worker or
  not: browsers refuse its module scripts. The page-thread fallback is for
  a browser that cannot start the worker or load its program, and was
  checked by serving the page without the worker's files.
- **The page has not been driven by hand.** It was opened, planned and
  exported in headless Chrome through its address; the file picker, drop,
  downloads by a person, the library window's storage and the drawing on
  a real graphics card have been exercised only through the code shared
  with the desktop, the stand-in tests and one import by address.
- **The image models in a browser** were run only through the address
  (`make=depth`, `pick=…`) in headless Chrome, with the model files put
  in the page's storage by a scratch page that hands them over as "Pick
  the file…" does; one file was fetched from Hugging Face by the loader
  in a scratch page, under isolation. A fetch shown in the window (its
  progress, a stop part way), storage refused or full, the question
  window and "Pick the file…" by hand, and browsers other than the two
  below are untried. Served by Cloudflare Pages with its `_headers`, the
  page ran its models on 8 threads in the user's desktop browser (the
  hover said so), with a depth map about as fast as the desktop app's, and
  on 2 threads in Safari on a phone (their report, 2026-12-11). The model worker
  holds 0.6 GB after picking and 1.0 GB after the depth model, a little
  more on threads, and keeps it while the page is open (WebAssembly's
  memory does not shrink); Stop is the only way to give it back. On one
  thread, where the page is not isolated, the click model sees the photo
  in 2.3 to 2.4 s, not the desktop's 0.7; on 8 threads in 0.8 to 1.0 s.
  Each of the pool's workers loads the program again, which prints a
  harmless deprecation notice from `wasm-bindgen-rayon`'s helper on the
  console. The threaded program needs a nightly Rust pinned to a day; a
  later `wasm-bindgen-rayon` or nightly may need the recipe's flags
  revisited.
  "Find" cannot run in a browser at all: BiRefNet lite asks for 822 MB at
  once while running and the worker, with WebAssembly's 4 GB, cannot have
  it, on a small image as on the frog.
- In a browser only the 3MF is exported, without the preview and
  description that `photogen compare` reads. A library opened from a file
  is changed in the page for that visit only; the user's own, in the
  browser's storage, is kept. The browser keeps a few megabytes for a
  page; the frog's 22-filament library takes 3 KB, so no limit was met.
  Images and maps are not kept between visits.
- Raw photo development and corner finding are in a Python helper today,
  which a browser cannot run ([calibration](calibration.md)).
- On the desktop a planning job stops only between its stages, not within
  one; in a browser it stops at once, as its worker is ended. The core's
  result, `Planned`, holds the stack model and is not plain data; the app
  makes a plain `Summary` of it, which costs the desktop one copy of the
  printed layers' cells (0.7 MB for the flat frog).
- Sheets and charts are still put together in `photogen-cli`.
- **A rear-lit print uses the shading map alone of the maps.** In the
  mode "Rear-lit" shade is lifted as in the other modes, the subject
  mask serving only to keep that to the subject; the depth map, the
  cutout and levels are not used, and a note under the mode says so; Suggest ranks by reflected color in every mode
  ([rear-lit prints](lithophane.md)).
- **A shading map cannot be made in the screen.** Its model needs PyTorch
  and about 5 GB of files, so the user runs `tools/shading_map.py` and
  opens what it writes; the row's hover says so. In a browser that means a
  second program on the same computer.
- **Untried by hand.** The user has driven the live window, its dialogs
  and the basic workflow. Remembering between runs and stopping a long
  plan were exercised only through tests that stand in for them, and the
  crop tool, checkerboard, new layout, suggestions, library window, first
  run, maps made by the models and picking by clicking only in rendered
  pictures and those tests. The screenshot test
  never writes a library, so saving from the window has been checked
  against a stand-in and, for the files themselves, a test of the import
  in a temporary folder.
- **Suggestions** cannot be stopped part way: one whose inputs changed
  runs to its end (under a second for the frog) and is then let go. They
  score flat mode only, even when the screen is in relief, and do not say
  why a set is good. The must-include choice offers only the filaments
  chosen now.
- **The library window** does not carry measured optics with a renamed
  filament: they stay in the calibration file under the old name, and the
  form says so. Making one's own library on the first change takes all of
  HueForge's, owned or not; "Make my library from this" can take the owned
  only.
- **The TD1S row** has been seen in rendered pictures with the meter
  plugged in: the host found it on COM14 by its USB ids and opened it
  ("listening on COM14"), but no strand was pushed, so the readings shown
  were made up and handed to the screen as the host would. Readings from
  the meter itself, losing it and finding it again, and the row driven by
  hand are untried. A reading arriving while the filament's form is open
  goes to the form's filament, not the one chosen in the list.
- **The TD1S over Web Serial** has been built and checked only so far:
  the page builds and starts, and headless Chrome on a page served from
  this machine has `navigator.serial` and refuses a port chooser not
  opened by a click, as the page expects. No port was chosen, so opening
  the meter, raising DTR and RTS, and reading it in a browser are untried,
  and so is whether egui's handling of a click still counts as the user's
  gesture for the browser. In headless Chrome `getPorts` gave no answer
  within 2 s; if a real browser did the same, the row would stay at
  "looking for it…", with "Choose the meter…" still there.
- Only an image can be dropped on the window, not a depth map or a mask.
  Dropping onto a map's row would tell them apart, but where the pointer
  is during a file drag is not reliably known on Windows and could not be
  checked without a person at the window, so it was left.
- The crop is the only setting with a tool of its own; the others are
  number fields.
- The status bar names a plan's stage and shows no progress within it.
- The statistics' wording and the error, height, ramps and layer pictures
  are written twice, in the CLI and in the app, and have begun to differ:
  the app shows unprinted cells over a checkerboard where the CLI's
  `layer_*.png` and `cutout.png` hatch them.
- **Maps made in the app.** A model run cannot be stopped while the
  subject model is first prepared (about 10 s); a stop is answered once
  that is done. The subject model, once used, stays loaded (about 0.3 GB)
  until the app closes. A run's peak memory is the model's own: about
  4.7 GB for the subject. A mask found within one crop is marked, not
  found again, when the crop changes. Making maps has been tried only in
  rendered pictures and the stand-in tests, not by hand; nothing was
  fetched in those runs (the models were already in the cache), so the
  download's progress has been seen only in tests of the step words.
- **Opening a print again** has been driven only through tests and the
  screenshot harness: not by hand, and not in a browser. It is planned
  with the library's values as they are now; the values kept in the file
  are only compared with them. Nothing is kept of work that has not been
  exported, and a mask opened this way is a mask alone, without the
  clicks and strokes it was picked with. A print exported without its
  pictures waits for one photo only: another photo ends the wait, and
  the 3MF must be opened again. In a browser nothing is looked for
  beside the file, so the photo and maps are always opened by hand.
- **Picking by clicking.** The user has picked with a mouse, reported
  what was then changed, and tried the changes: answering in turn, the
  picture of what is kept and the brush work as wanted on the desktop
  ([findings](../findings.md), 2026-12-23). Whether they tried
  Shift-drag, taking a mask up again and "Touch up…" is not known, and
  none of it has been tried in a browser. The view fits the
  photo within the crop and cannot zoom, so a small object is picked and
  painted at the size it is shown; cropping close first is the way to a
  larger view. The model's mask is 256 x 256 enlarged, so its edge is
  smooth but coarse (each of its cells is about 20 of the frog's pixels
  across); the brush is as fine as the photo. What a mask was picked
  with is kept only while the app is open and the mask is that pick: a
  saved mask opened again, or a level from a levels file, is touched up,
  not taken up. "Touch up…" needs the click model on the machine even to
  paint. A box dragged round the object, which the model also takes, is
  not offered. The first click
  of each number of clicks (up to eight are kept prepared) waits about
  0.15 s more for the decoder to be prepared. Seeing the photo cannot be
  stopped while tract prepares the encoder for its shape (about 0.13 s).
  The click model and the last photo seen stay held (about 160 MB) until
  the app closes.
- The app's program grew from 18.7 MB to 46.5 MB with the models'
  runtime.
- **Objects on levels** have been made only through the screen's own
  calls in the screenshot test, not with a mouse, and not in a browser:
  the browser page builds with them, its worker is tested on the desktop
  to plan levels as the screen does, and the levels file's download and
  upload are untried. Opening a levels file replaces the levels on
  screen; there is no undo for that, nor for "Remove". The tint over the
  photo while picking is made from the whole mask once per change (a few
  tens of milliseconds for the frog, not measured). A level's name is
  part of the plan's settings, so renaming one plans again. Levels are
  kept across another image being opened, as the other maps are, though
  their masks are of the old photo; the core refuses masks of another
  shape. Levels are not remembered between runs: they are kept only in a
  levels file.
- **The 3D view** is a parallel projection, not a perspective one. Sides
  show each filament's library color, not the light that a translucent
  layer lets through. A smoothed cutout's outline follows the export's
  corners, but colors and height steps inside it stay on the pixel lattice
  (as the export's do), so contour lines of texture still look stepped. The
  far-side-first order is exact for the lattice; with the outline's
  corners moved (under half a pixel) it has been checked only by eye, in
  pictures from four views. The hole's wall shows each pixel's facet as a
  band of its own shade. It cannot look from below the bed.
  **The smoothing of its edges has not been seen**: the test renderer
  draws one sample a pixel, so the pictures stand in for multisampling by
  drawing at twice the pixels and averaging four to one, which is
  close to, not the same as, four-sample multisampling. The window was
  started with multisampling on this desktop and ran, but nobody looked
  at it; the browser's antialiasing is the browser's default, unchecked. A print with no level runs to merge, every column a
  different height and filament from its neighbours, takes 0.08 to 0.28 s
  a frame; real plans of the frog take a few milliseconds.
  Its time on a graphics card and in a browser has not been measured, and
  turning it by hand has not been tried in a live window.

- **The set-up guide is untried by anyone but its tests.** In a browser,
  only its first step was seen: choosing a file to upload, the list and
  making the library there are not tried. The window takes a few frames
  to grow to a new step, during which its buttons are not drawn; egui
  draws those frames at once in a live window, but that was seen only in
  the test harness.
- A HueForge user who chooses Polymaker's list in the guide gets a library
  of that list only; HueForge's filaments are brought in afterwards with
  Import.
- **The printer's window, the guide's printer step and the three panels**
  were seen only in the screenshot harness (the `gallery`'s pictures in
  `out/ui/gallery/` and `tests/setup.rs`'s in `out/ui/setup/`), at
  1600 x 1000, 1280 x 800 and 1024 x 700 points, and not in a browser.
  At 1024 x 700 the Filaments panel shows the library and calibration
  rows and the four chosen filaments before it scrolls. Dragging the
  edge between Filaments and Settings was not tried by hand.
- **A printer changed under a chosen set is not trimmed to it**: the
  filaments chosen stay and the list says that more are chosen than the
  printer holds, and to untick some. A level's separate filaments are not
  trimmed either; the planner refuses a set larger than the printer holds.
- **Levels with separate filaments** were made only through the
  screen's own calls, in the stand-in tests and the screenshot harness:
  no one has chosen "Separate", ticked filaments, pressed "Raise to…",
  "Subject as a level" or the level's "Suggest…" with a mouse, and none
  of it has run in a browser beyond the worker's side, tested on the
  desktop (the sheet's second download is untried; a browser may ask
  before allowing a page a second download, and the window shows the
  sheet with "Copy" either way). The height offered is the least at which
  the level stands clear with the others where they are: raising it
  further can bring its colors among a higher level's, which the planner
  then refuses with a height of its own. The level's list is the
  library's owned filaments, as the panel's is; an unowned filament named
  in a levels file shows there once chosen. Nothing says which tool a
  separate filament goes in until the export's sheet does. A level's separate set
  is not remembered between runs, any more than the level is.

## Tasks

- [x] Core free of I/O and building for the browser target
- [x] Choose the UI approach for desktop and browser (all-Rust, egui, desktop first)
- [x] One planning job in the core, with settings that serialize, used by `simulate` with unchanged output
- [x] Progress reporting and stopping for a planning job, stage by stage
- [ ] Stopping within a long stage, if the browser's timings call for it
- [x] A planning result that crosses a worker boundary as plain data: summary, pictures and 3MF
- [x] Framed export and the print's description through the job, and file handling shared in `photogen-io`
- [x] Desktop planning screen: image, filaments, mode, controls, source beside prediction, statistics, 3MF out
- [x] Settings saved, loaded and remembered between runs
- [x] The user tries the screen on their own photo and says what is missing or awkward
- [x] The screen shows the stage a plan has reached and stops a plan whose inputs have changed
- [x] A Stop button for the running plan, which then waits for a change
- [x] A depth map brings its texture with it, from one default shared with the CLI
- [ ] One source for the statistics' wording and the diagnostic pictures, shared by CLI and app
- [x] Every control labelled for screen readers
- [x] The crop drawn as a rectangle on the picture
- [x] A cutout's hole, loop or tab chosen beside the other cutout controls and placed by a click on the picture
- [x] A width of border, ring, tab or hole that the nozzle prints badly noted under its control
- [x] A tab's least height chosen beside its other controls, "as the border" unless ticked, with a note under it when the planned tab is thin
- [x] Unprinted pixels shown over a checkerboard of fixed on-screen size
- [x] The split between filaments and settings, and the left column's width, dragged and remembered
- [x] Export in a toolbar, statistics in a right-hand dock opened from the toolbar, their headline in the status bar
- [x] A 3D view of the planned print that can be turned and zoomed
- [x] The 3D view draws a smoothed cutout's outline, hole and tab where the export puts them, at no cost to prints without one
- [x] The 3D view's edges smoothed by multisampling on the desktop
- [x] The 3D view's smoothed edges seen in a live window and in a real browser
- [ ] A depth map or subject mask dropped on its own row of the window
- [ ] Dedicated controls for settings that want more than a number field
- [x] Library management in the app, with a HueForge library as one thing to import
- [x] A TD1S row in the library window: the meter found and listened for, readings kept with the chosen filament and used with one click
- [x] The TD1S row shows how many readings agree, marks the odd ones, and uses only a settled value
- [ ] The TD1S row tried by hand with the meter plugged in
- [x] The TD1S read in the browser page over Web Serial, where the browser has it, and said plainly where it has not
- [ ] The TD1S read over Web Serial with the meter, by hand in a real browser
- [x] Depth maps made in the app
- [x] Subject masks made in the app
- [x] Hard shadows lifted from a shading map opened in the screen, with "Shading kept" for the share kept and "Subject only" to keep it to the subject
- [ ] The shading map's rows tried by hand, on the desktop and in a browser
- [x] A print to be lit from behind planned, shown (lit, light off, heights, layers, 3D) and exported from the screen, as the mode "Rear-lit", on the desktop and through the browser's worker
- [ ] The rear-lit mode tried by hand, on the desktop and in a browser
- [x] The subject picked in the app by clicking it: the model's guess shown at once as a tint, stepped smaller or larger, and used as a found mask is
- [x] Picking by clicking tried by hand with a mouse (the user's report: it degrades with many clicks, the tint is unclear, and a mask cannot be gone back to)
- [x] Each click answered from the mask answered before, so that many clicks keep one whole mask
- [x] What the mask would keep shown as it will be: the rest of the photo dimmed, a light and dark line along its edge
- [x] A brush that paints parts of the photo into the mask or out of it, over whatever the model answers
- [x] A picked mask opened again with its clicks and strokes, for the subject and for a level, and any mask touched up
- [x] The reworked picking (many clicks, the dimmed picture and its outline, the brush) tried by hand on the desktop (2026-12-23: "much improved")
- [ ] The reworked picking tried in a browser
- [x] An exported print opened again from its 3MF as it was exported: photo, maps, levels, filaments and settings, with a note of filament values that have changed since
- [x] "Keep the photo in the file" in Export's options menu, remembered, and a print exported without its photo brought back by the photo beside it or opened after it, with each map opened said to be the print's or not
- [ ] Opening an exported print, with and without its pictures, tried by hand, on the desktop and in a browser
- [ ] A larger view while picking and painting (zoom), for small objects
- [x] Objects on levels made in the screen by clicking them: a list with names, heights, order, colors and their cost in tool changes, tinted over the picture, planned and exported as `simulate --level` plans them, saved and opened as one levels file
- [ ] Objects on levels made by hand with a mouse, on the desktop and in a real browser (the levels file downloaded and uploaded there)
- [x] A level given separate filaments in the screen, chosen from the library as the print's are, kept by label in the levels file and planned as `simulate --levels` plans that file
- [x] The least height at which a level stands clear said beside it, with a button that sets it, and the planner's refusal shown in full under the levels
- [x] The subject mask made a level with one click, whether or not the print is cut out
- [x] Suggestions for a level's own filaments, judged on its part of the picture
- [x] Suggestions for the print's filaments leave out levels with separate filaments, and a level's leave out what a later level covers
- [x] Each level's set, the color error by level and each pause in the statistics and the status bar, and no loading said where none prints the plan
- [x] A switch for smoothing the levels' edges, beside the levels, sharing the cutout's setting
- [x] A TD1S reading taken as a filament's TD alone or with its color, by two buttons in the meter's row and in a filament's form
- [x] The library's filaments brought up to the maker's published values, or a meter's TD, from a window that lists each change with a tick
- [x] The sheet of filament changes shown after an export that pauses, written beside the 3MF on the desktop and downloaded with it in a browser
- [ ] Levels with separate filaments made, raised and exported by hand with a mouse, on the desktop and in a real browser
- [ ] Fast preview while a control moves, with reuse of palette, ramps and pieces between runs
- [x] The planning screen running in a browser from static files, planning on the page's thread, with the desktop's numbers and 3MF
- [x] Planning in a web worker, so the page stays live and shows stages while it plans
- [ ] The worker's planning time measured with the page drawn on a graphics card
- [x] Measure planning time in the browser for the default print
- [x] The browser page tried by hand in a real browser, opening, saving and the library window included
- [x] A first run that shows someone with no filament library how to proceed: the ways in explained, the next step said where they look
- [x] A set-up guide on a first run with nothing of the user's own: HueForge's library or Polymaker's list, then the filaments they own ticked by them, ending with a library that plans
- [x] The set-up guide reopened on purpose from the library window, adding to a library without changing what is in it
- [ ] The first run tried by a newcomer (someone other than the user), on the desktop and in a browser
- [x] "Make" and "Pick…" run their models in the browser page, in a worker loaded only when first asked for, with the files fetched after the same question, checked and kept in the page's storage, or picked from disk
- [ ] "Find" in the browser page (the subject model runs out of WebAssembly's memory there)
- [x] A model file fetched from Hugging Face by the page's loader, checked and kept, under cross-origin isolation
- [ ] The image models driven by hand in a real browser, a fetch from Hugging Face shown in the window included
- [x] The image models on a pool of threads where the page is cross-origin isolated (`_headers`), on one thread where it is not, both built by `just web`
- [x] The threaded build published and tried on Cloudflare Pages
- [x] Filaments in a panel of its own, resizable, beside Image and Settings
- [x] The printer chosen from templates or described in the app, and asked for in the set-up guide
- [ ] The printer's window, the set-up guide's printer step and the three panels tried by hand
- [ ] Detail slider wired to the core's detail control
- [x] Filament screen: library and calibration loading, measured marks, and suggestions for the image, crop and subject on screen
- [ ] Suggestions in the filament screen that give their reasons
- [x] "What could I buy?" in the suggestions: one filament of Polymaker's list, or a kind from any maker, with its gain
- [x] The first layer and base follow the printer's nozzle, with a warning under the layer fields for layers too tall for it
- [ ] Object and depth views with correction, subject choice and front-to-back order
- [ ] Calibration and validation workflow with corner placement
- [x] Desktop packaging: an installable build for Windows (`just package`; how it is made and what is untried is in [infrastructure](infrastructure.md))

## Open questions

- Is a layout for a phone-sized screen wanted? The page runs there; the
  screen does not fit.
- How fast must a preview be to feel interactive, and how small an image
  still shows what a control does?
- A browser user's library and calibration live in the browser's storage
  for the page, which the browser may clear. Is a downloaded copy, made by
  hand, enough of a backup?
