# Roadmap

The order of work and why. For the state of each area see
[../TODO.md](../TODO.md); for what exists today see [overview.md](overview.md).

## Where the project is

The pipeline runs end to end in software: library, optical model, two
planners, previews, 3MF export, chart calibration and a validation chart.
Two charts and one photo (the frog, flat mode) have been printed and read.

The model's predictions for mixed stacks have been checked against a real
print: 2.3 mean color difference over 68 mixes with optics fitted from both
charts, against 14.0 from library values ([findings](findings.md)). The
first printed photo matches its prediction to 4.7 over the whole image, and
the user judges it a worthwhile first result: good greens and contrast, an
oil-painting look, and jarring opaque-white highlights. It also showed that
the preview, not the print, was what looked washed out. Plans and previews
now use as-viewed color, which the user judges substantially closer to the
print. A sheet of four small prints of one crop, each changing one thing,
has been printed, read and judged: all four match their predictions to 2
to 3. Flat mode with its current smoothing stays the default; covering
white helps a little; more detail looks worse at 0.4 mm; relief as it
stands looks odd and blends color worse.

Both charts were re-photographed on a tripod under a ring light. Read that
way, optics from the step chart alone predict the 68 mixes to 1.9 on
average with 95% under 3.8, and `calibration.json` is now one fit of both
charts and the sheet.

## Two tracks

From 2026-12-09, by the user's decision, work runs on two tracks so that
feature development does not wait on an open-ended series of test prints.

- **Print-gated:** phases 3 and 4. Each step needs a print, a photo or the
  user's eye before the next.
- **Not print-gated:** phases 5 and 6, begun now. They are built on the
  parts of the pipeline that prints have stopped moving: a stack's predicted
  color, the plan as a filament for every pixel of every layer, the print
  volume and the 3MF. Optics that had not seen the validation chart predict
  its 68 mixes to 1.9 on average, close to the 1.5 the model reaches when
  fitted to them ([findings](findings.md)), so the model's form is not
  expected to change.

What prints can still change is which plan is chosen: defaults, the detail
control and its range per nozzle, stack depth for translucent filaments,
light spreading between small regions. The features are planned so those
arrive as settings and as better previews, not as changes to their design
([UI](features/ui.md), [depth and texture](features/depth-and-texture.md)).

Two parts of the feature work do wait on a print: texture from depth, and
objects on planes. So that prints are not spent on calibration alone, each
sheet from here on carries feature panels beside its calibration ones.

The tracks meet in one place, the pipeline that `simulate` runs. Moving it
into the core as a single job comes first, so that both build on it.

## Phases

### 1. A color model that can be trusted (done for now)

Print and read the validation chart, then fix what it shows. Done: the
model's form was kept, and calibration now fits both charts together.

- Read the validation photo and report predicted against printed color for
  the 68 mixes ([validation](features/validation.md)).
- Decide the model changes from the result: separate surface reflection,
  change color space, or neither ([optical model](features/optical-model.md)).
- Re-fit from both charts if calibration data is the gap
  ([calibration](features/calibration.md)).

**Done when:** predicted against printed color difference for the mixes is
low enough to plan from. Proposed bar: mean under 3 and 95% under 6. The bar
is a proposal to be set against what the first results look like.

**Result:** mean 2.3 and 95% under 6.2 (about 2.5 and 6.4 held out).
Flat-style mixes pass (2.1, 4.7); relief-style mixes pass on the mean and
miss on the tail (2.6, 7.7), where clear filament sits on top of black and
glare in the photo is the likely cause. The recommendation is to move on:
a printed photo now tells more than another chart would.

### 2. A first real photo print (done)

Print one photo in flat mode and one in relief, photograph them, and compare
with the predictions.

- This is the first test of the planners, the slicer hand-off and the look,
  as opposed to the model.
- Settle the black level and contrast question with a real print in hand
  ([tone and detail](features/tone-and-detail.md)).

**Done when:** a printed photo matches its preview closely enough that the
preview can be used to make decisions, and the user judges the print worth
iterating on.

**So far:** the flat print met both conditions once the preview was drawn
as viewed. Relief is untested on a real print. Rather than a second full
print, the next run is a sheet of four 90 x 60 mm prints of the frog's head:
flat as now planned (the control), flat with white covered, flat with more
detail, and relief. It checks as-viewed planning and starts phase 3's
questions in one run of about the same length. It printed and reads well
([findings](findings.md)), and the user has judged it: phase 2 is done.

### 3. Look and control (current)

Make the output look the way the user wants, with controls to match.

- Try a 0.2 mm nozzle on the same crop, with and without extra detail: the
  user expects it to move the look from oil painting toward photograph,
  and to lengthen prints substantially, so it waits
  ([tone and detail](features/tone-and-detail.md)).
- A single detail control whose range depends on the nozzle
  ([tone and detail](features/tone-and-detail.md)).
- Relief is parked as a mode of its own until depth and segmentation can
  drive it ([relief mode](features/relief-mode.md),
  [depth and texture](features/depth-and-texture.md)).
- A second image, to check that what was learned on the frog holds.
- Flat stacks that suit translucent filaments ([flat mode](features/flat-mode.md)).
- Suggestions that score relief and explain themselves
  ([filament library](features/filament-library.md)).

### 4. More filaments

- TD1S readings for the whole library, with the conversion to optics tuned
  against charted filaments ([filament library](features/filament-library.md)).
- An improved calibration chart and more charted filaments
  ([calibration](features/calibration.md)).
- Manual swap planning for more than four filaments per print
  ([manual swaps](features/manual-swaps.md)): built for levels with
  filaments of their own, with the pause in the exported file and a sheet
  of what to change; a print with a pause to come.

### 5. Depth and texture (begun, alongside phases 3 and 4)

In order, cheapest and least dependent first
([depth and texture](features/depth-and-texture.md)):

- A depth map as an input to the planning job, from a model run locally by
  a helper (done).
- Texture from depth under flat color (done), then a printed sheet to
  judge it (printed and judged), then taller texture with steep parts as
  cliffs or terraces (planned cleanly; to be chosen and printed).
- Cutouts: prints with the subject's outline, from a mask a model makes
  (done; none printed yet).
- Models run by the tool itself (done on the desktop, from the command
  line and the app's buttons, the subject also picked in the app by
  clicking it; the browser to come), then object maps.
- Objects on levels from clicked objects' masks, with texture over each
  (done from the command line and the screen; a print to come), and a
  filament set per level on a slab of its own base
  ([manual swaps](features/manual-swaps.md); done, unprinted), then a
  slab sized to hide what is under it.

### 6. A user interface (begun, alongside phases 3 and 4)

- One planning job in the core, then a desktop planning screen in egui with
  live preview, then the same screen in a browser ([UI](features/ui.md)).
- Filaments, objects and depth, and desktop packaging follow.
- The calibration workflow comes last. It requires corner finding and raw
  reading to move out of the Python helper.

### 7. Rear-lit prints (planned)

- A transmission term in the model, the printed charts read on a light
  panel to check it, then heights and filaments planned by the light a
  stack passes ([rear-lit prints](features/lithophane.md)).

### Throughout

- Filament identity and settings in the 3MF, and what changes of
  filament cost on the chosen printer ([export](features/export.md)).
- Commits, license files and CI ([infrastructure](features/infrastructure.md)).

## Why this order

- Phases 1 and 2 turn predictions into measurements. Work on look, filament
  choice or UI before then would be tuned against a model that may be wrong.
  The first natural-looking preview turned out to be one the measured
  filaments could not print ([findings](findings.md)).
- Phase 3 comes before more filaments because the controls and the look
  decide what "a good filament set" means.
- The UI's controls are still being discovered, so it is built to draw them
  from the core's settings and to hold no defaults of its own. Its planning
  screens come first and its calibration workflow last.
- Within depth and texture, maps and cutouts come first because no print
  result can change them; texture and planes come after, each with a panel
  on a test sheet.

Work that needs no print runs while one is printing or awaited; see
"Two tracks" above.

## Decisions

Made by the user:

| Date | Decision |
|---|---|
| 2026-12-07 | Rust core with desktop and browser targets; all processing local. |
| 2026-12-07 | MIT OR Apache-2.0, unless code from OrcaSlicer is used in a way that requires AGPL. |
| 2026-12-07 | Default to the Snapmaker U1 and a 0.4 mm nozzle; more printer profiles later. |
| 2026-12-07 | Embedding filaments and settings in the 3MF is a later polish item. |
| 2026-12-07 | A detail slider is wanted in the eventual UI. |
| 2026-12-07 | The color model is good enough to move on to a first photo print (mean 2.3, 95% under 6.2). |
| 2026-12-07 | The first photo print is the tree frog test image. |
| 2026-12-08 | The flat frog print is a worthwhile first result; the direction stands. |
| 2026-12-08 | The as-viewed rendering is substantially closer to the print than measured color; surface sheen is the remaining, minor difference. |
| 2026-12-08 | Start committing. No preference about worktrees; one session changes the repository at a time. |
| 2026-12-08 | Photos are now taken on a tripod with a ring light. |
| 2026-12-08 | Flat mode stays the default. Relief as it stands degrades color blending; it becomes worth pursuing with segmentation, depth and deliberate texture. |
| 2026-12-08 | Extra detail looks worse at 0.4 mm and is best kept for a 0.2 mm nozzle. |
| 2026-12-08 | Covered highlights are a bit less jarring on the frog; covering stays an option. |
| 2026-12-09 | The pipeline is viable. Feature work (UI, depth and objects) runs alongside calibration, and test prints carry feature panels so that a print is not spent on calibration alone. |
| 2026-12-09 | Depth has two modes, usable together or apart: texture from depth, and object separation (objects on planes with their own filament sets, and cutouts). |
| 2026-12-09 | UI: a vague preference for all-Rust, especially on desktop, with the choice left to the agent. Chosen: all-Rust in egui, desktop first, the browser build from the same code. |
| 2026-12-09 | Models: no preference among them, and more than one may be evaluated. Weights must be under licenses that allow redistribution, so the browser tool can ship them and users do not fetch them by hand. |
| 2026-12-09 | The first feature panel on the next sheet is depth texture; the agent may change that for a reason. |
| 2026-12-09 | Work may be committed directly to master. |
| 2026-12-09 | A model published under a permissive licence may be shipped with the desktop app even if its training data's terms are narrower (BiRefNet lite, trained on DIS5K): the user does not expect weights to inherit a dataset's terms. A compelling model with a less ambiguous licence may be evaluated, without urgency. |
| 2026-12-09 | In a browser, models may be fetched from a host that serves them to browser pages, or supplied by the user. |
| 2026-12-09 | Depth Anything V2 Small and BiRefNet lite may be shipped with the desktop app and fetched from Hugging Face on first use. |
| 2026-12-09 | The next print stays at 0.4 mm: a 0.2 mm nozzle is expected to lengthen prints substantially. It is the depth texture sheet. |
| 2026-12-09 | Texture from depth is worth pursuing: of 0.48, 0.8 and 1.2 mm the tallest is the most interesting, and 3 mm or more is to be tried. Its color is accurate enough and the lines at its steps are tolerable. The frog is only an "okay" demonstration; depth with a cutout (the user's dog photo) looks promising. |
| 2026-12-10 | Steep parts of a textured surface become cliffs on the picture's edges by default: printed at 3 mm on the frog cutout, the result is "quite good". Terraces stay an option and are not the default; stepping one smooth subject looked a little odd. Smoothing stays at one pixel. |
| 2026-12-10 | Levels are for distinct objects, or distinct parts of one, chosen by the user by clicking them, with depth texture optionally on top of each. |
| 2026-12-10 | Later features wanted: editing by hand what the models give (trim, flatten, change height), and a hole or loop for hanging a cutout. |
| 2026-12-10 | Texture height means the height added by texture; the print's total height is shown beside it. |
| 2026-12-10 | A cutout's border changes height gently along its length and need not match the subject beside it (the printed notch was harsh enough to catch on fabric), with a level mode and a multiplier for its rise. |
| 2026-12-10 | Dependencies under MPL-2.0 and the LGPL are acceptable, an LGPL raw decoder included. Kept as practice, not asked for by the user: LGPL code stays behind an optional feature of a front end and out of the core. |
| 2026-12-10 | A cutout should also be able to hang by a bump merged into its border (the tab), at least as a further mode: in the slicer the ring looked easy to snap off, and the hole reasonable. |
| 2026-12-10 | A tab stands no higher than the border it is part of, in every border mode; a tab taller than a level piece's border was reported as a fault. |
| 2026-12-10 | The first run needs attention: the screen does not show someone with no filament library how to proceed. The browser's largest gaps are the image models, then reading the TD1S there. |
| 2026-12-10 | Backlog, once hosting is settled: build tooling beyond documented shell lines (a justfile, say) and a workflow that builds and publishes. |
| 2026-12-10 | The browser page is hosted on Cloudflare Pages, built and published by GitHub Actions. The model files come from Hugging Face for now; Cloudflare R2 is the fallback if that fails. |
| 2026-12-11 | On a first run with no configuration of the user's own, a wizard asks where their filaments come from: an import from HueForge, or Polymaker's published definitions, which therefore ship with the tool; it then has them mark the filaments they own. Taken to settle the two questions open on the starter set: filaments are owned only when the user says so, and what is shown for them is the maker's figure. |
| 2026-12-11 | Polymaker's published colors and TDs are included with the tool, with attribution. |
| 2026-12-11 | The browser page runs its image models on threads: the host chosen can set the headers that needs, so the user sees no downside. |
| 2026-12-11 | Backlog: a printer can be configured (number of toolheads, bed size, nozzle size, other options that matter) and chosen from a few common templates, the U1 being one; the set-up guide asks for it too. |
| 2026-12-11 | Backlog: "Filaments" becomes a dedicated, resizable panel alongside Image and Settings. |
| 2026-12-11 | Next to build, agreed: objects on levels in the app, and the printer configuration with the Filaments panel. |
| 2026-12-11 | The dog cutout is the candidate for the 0.2 mm nozzle trial, once all four nozzles are swapped. |
| 2026-12-11 | Publishing: a push to master publishes the browser page to Cloudflare Pages' preview environment, and a push of a tag or release to production. Previews under the user's own domain would be useful and are less necessary. |
| 2026-12-17 | Shadow reduction goes forward with Marigold's intrinsic model making the shading map, from a separate helper for which the user fetches the model themselves (code Apache-2.0, weights CreativeML Open RAIL++-M); the tool neither ships nor fetches it. ShadowRefiner, tried beside it, did not do better on either photo and is dropped. |

| 2026-12-17 | Manual filament swap planning is next from the backlog: filament sets for levels as planned; a simplified form in which the subject mask's subject is a level above the background, each with its own set if wanted, since the subject model's cutouts are better than the click model's and nobody should have to choose between levels and it; and a summary or instructions at export, the pauses set in the 3MF where that can be done and otherwise the user told how to set them, with the swapping explained for when a pause is reached. |
| 2026-12-17 | A finer nozzle adds detail to a print of the same size: the frame is as wide at any nozzle, the first layer and base follow the nozzle (the slicer's first layer at 0.2 mm is 0.1 mm, with 0.08 mm layers after), and smoothing is as strong on the print at any pixel size. |
| 2026-12-17 | The suggestions say what could be bought: one filament of Polymaker's list, and a hypothetical kind ("a high-TD red") to look for from other brands. "Nothing helps much" is a valued answer. |
| 2026-12-17 | The sheet of filament changes speaks of the slicer's filament numbers, not the printer's toolheads: which toolhead each number prints from is chosen when the print is sent, and the sheet should tell users they have that freedom. |
| 2026-12-17 | Taking a TD1S reading is split in two: its TD alone, or its color and TD. The meter's color is far off a filament's printed color, but a reading is better than nothing where no color is published. |
| 2026-12-17 | Which source to trust for a filament's color: a chart, then the maker's published color, then HueForge's, then the TD1S's; the order for TD may differ. A library gets a way to be brought up to the better values, where they are an improvement. |
| 2026-12-18 | Rear-lit prints (lithophanes) get a plan. The first check is the printed charts photographed on the user's light panels (48 x 144 mm, stackable, a cool white, about 5 mm off the print to blend the LEDs). |
| 2026-12-18 | Backlit photos are taken in a jig the user modelled, printed in Charcoal Black: two stacked panels, a swappable 144.5 x 96.5 x 2.8 mm insert about 5 mm off the LEDs held in slots that cover 3 mm of its edges, and inserts with windows for the printed cards, under the usual ring light. Distance blends the LEDs; a paper diffuser does not. |
| 2026-12-19 | The jig is reprinted with 12 mm more between the LEDs and the insert, about 17 mm in all, after the first photo showed 5 mm too uneven to measure with. |
| 2026-12-20 | The desktop app is to be published as files on GitHub releases, for Windows and Linux at a minimum; macOS can wait if it needs attestation or developer credentials. |
| 2026-12-20 | photogen is licensed MIT OR Apache-2.0, copyright Tim Buckley. The desktop packages' identifier is `industries.cursed.photogen`. |
| 2026-12-22 | Filament sets printed together are each planned against their own black, so that the ground does not change with a level's filaments; one shared black is kept for the picture of the whole print ("agreed, I think"). |
| 2026-12-23 | A print is to be traceable to what it was planned from without recalling it: the exported 3MF keeps a snapshot (the photo, maps and settings), and may serve as the project's own file, opened here again, any 3MF not exported here being refused (the user's request and suggestion). |
| 2026-12-23 | An export may leave its pictures out, but keeps them unless asked; the settings always stay in the file, for looking into a print later, with enough to put the project together again when the original files are at hand. |
| 2026-12-23 | The screen gets a design pass, planned before it is built and cut so that several agents can work on it at once: panels with headers, consistent controls, deliberate scroll points, a Levels panel, plainer wording ([interface design](features/ui-design.md)). |
| 2026-12-23 | The two views keep their automatic split as the default, and the split becomes resizable. |
| 2026-12-23 | The interface design plan goes ahead. The left column is stacked panels with fixed headings, worth extra care to make them look good, with other toolkits as points of reference. Levels go in a dock at the right beside Statistics, as a trial. Filaments are listed chosen first, in tool order. The text is set in Inter, its licence (SIL Open Font License 1.1) being compatible with how the app is distributed. The wording rules are the starting point; a review pass on the labels comes later. |

Open, waiting on the user:

- The interface design, now built: a trial by hand, whether the dock at
  the right suits Levels, and a read of the wording
  (`out/ui/wording/review.md`), where the last pass made choices that
  are the user's to keep or change: "photo" for what is opened and
  "picture" for what a view shows; a level's filaments as "Shared" or
  "Separate"; "pick" only for clicking an object. Two sentences of the
  review were cut short (on Blender and on Levels) and may hold more.
- Prints that keep their projects: the agent's choices in building
  them, to keep or change. What "the pictures" are: the photo, the depth
  map and the shading map; the subject mask and the levels' masks stay
  in the file either way, being small, sometimes in no other file, and
  no more than the model shows. A picture left out is known again by a
  SHA-256 (of the photo's file; of a map's values), with its file's name
  and size in pixels, and no folder it lay in. The photo is kept as its
  own file, and a depth map at the size it was opened at. A project is
  opened with the same buttons as a photo; one without its photo waits
  for the next photo opened. A print opened again is planned with the
  library's values as they are now, the screen saying which have changed
  since. Nothing is dated, so the same print gives the same file. The
  clicks and strokes of a picked mask are not kept.

- Whether the splits fitted to the thick chart
  (`out/backlit/read/split.json`, 2026-12-20) should go into
  `calibration.json`. They change only what rear-lit plans predict, fit
  the chart they came from better and leave the printed frog's
  prediction where it was. The pumpkin-patch print (2026-12-21) is
  predicted alike with and without them, so it does not decide.
  Recommended: leave them out until a print or chart shows a difference
  ([rear-lit prints](features/lithophane.md)).

- Whether the optics fitted to front-lit and backlit readings together
  (`out/backlit/read/joint.json`, 2026-12-20) should replace those in
  `calibration.json`. Recommended: no. They fit the backlit charts
  somewhat better and add Translucent Grey, but predict the printed frog
  worse (2.8 against 2.3), and so do optics fitted with the chart of
  wide wells (`joint-wide.json`, 2.7)
  ([rear-lit prints](features/lithophane.md)).

- The amaryllis after Panchroma Yellow and Red were charted (2026-12-18):
  print it again from the measurements
  (`out/calibrate-new/amaryllis-measured.3mf`, flower predicted at 6.0
  where the library values had promised 3.3), or have a set suggested
  for the flower from the ten measured filaments first
  ([manual swaps](features/manual-swaps.md)).
- Choices made by the agent in building filament changes, to keep or
  change ([manual swaps](features/manual-swaps.md)): a level's own
  filaments replace the print's for that level, the first named making
  its slab; a pause comes as late as it can, just under the first layer
  that needs a new filament; the tool given up at a pause is any the
  rest of the print does not use, the lowest numbered first; the picture
  of the whole print is seen against the black of whichever set prints
  the darkest tone; a level too low
  to stand clear is refused with the height that works, not raised for
  the user; a cutout's border defaults to the lightest filament every set
  has; a framed print shows only the print's own filaments' swatches;
  the 3MF carries the pauses without claiming to be a slicer's file,
  which Snapmaker Orca and OrcaSlicer read and Bambu Studio does not.
- The order of sources for a filament's TD, chosen by the agent: a
  chart, then the maker's published TD, then the TD1S's, then a
  library's. The meter and the maker tie against the charts; the other
  way round would take the user's own spool's reading before the
  maker's figure ([filament library](features/filament-library.md);
  [findings](findings.md), 2026-12-17).
- Whether a level's edge should be softened in its drop as well as its
  course: the course is a smooth curve since 2026-12-17, the drop a
  vertical wall. A bevel would put color on a slope and bring several
  levels' colors into the same layers, which filaments of a level's own
  cannot share with a pause; rounding only the base under the color
  would not. Waits on a print of the smoothed edge
  ([depth and texture](features/depth-and-texture.md)).
- Whether the slicer runs made while finding how pauses are read may
  have sent crash reports: Snapmaker Orca ships a crash reporter, five of
  its command-line runs on test files crashed, and a report could hold
  this machine's paths ([findings](findings.md), 2026-12-17).

- Whether the browser page should get a layout for a phone-sized screen:
  it runs there, models included, and the screen is not usable at that
  size.
- Choices made by the agent in building printers, to keep or change: the
  printer is part of a job's settings, so a saved settings file carries it
  and loading one changes the printer (with a note); "Defaults" keeps it;
  templates are the U1 (default), Bambu Lab X1C, P1S (each with one AMS),
  A1 with AMS lite and Prusa XL with five toolheads, the Bambu numbers
  read through search excerpts of Bambu's pages, which refused automated
  reading; a printer holds 1 to 16 filaments; options beyond filaments,
  bed, nozzle and kind wait until the planner uses them
  ([export](features/export.md)). And in the screen: Image, Filaments and
  Settings stacked as three resizable panels in the left column (17%,
  43% and the rest of its height to start), not side by side, and the
  printer in the toolbar's "Printer: <name>" button and as the set-up
  guide's first step, the guide reopened on purpose at the filaments
  ([UI](features/ui.md)).
- Choices made by the agent in shipping Polymaker's list, to keep or
  change: only colors with a TD above zero ship (every PolyLite, PolyMax,
  ABS, PETG, TPU and other line without one is left out); Panchroma CoPE
  ships beside the PLA, its colors named "CoPE …"; PolyTerra PLA and
  PolyTerra PLA+ colors are filed under Panchroma Matte and Satin, branded
  "Panchroma" with Polymaker's own color names ("Matte Charcoal Black"),
  where HueForge says "PolyTerra Charcoal Black"; where the sheet gives a
  color twice with different values, the row under the line's own name is
  kept (Matte Pastel Ice TD 1.8, not 0.1); and four of the measured
  filaments are taken to be the same as Polymaker's renamed ones
  (PolyTerra Charcoal Black, Cotton White and Army Dark Green as Panchroma
  Matte, Polymaker Translucent Magenta as Panchroma Translucent Magenta)
  ([filament library](features/filament-library.md)).

- Whether to commit the test images (36 MB).
- Optional: which owned filaments to chart next. None is needed for the
  next print: the set that suits the user's photos best (Charcoal Black,
  Cotton White, Translucent Magenta, Translucent Yellow) is measured. Sets
  just below it lean on Panchroma Black, Army Blue and Translucent
  Natural (Panchroma Yellow, which they also used, is measured now)
  ([filament library](features/filament-library.md)).
- Optional: whether the subject model's speed is worth switching the
  runtime to ONNX Runtime (about 8 s a mask against tract's 24 s), which
  brings in a 360 MB prebuilt native library fetched at build time (its
  Eigen, under MPL-2.0, is no longer an obstacle). Not recommended for
  now: tract is fast enough to use and builds from source
  ([depth and texture](features/depth-and-texture.md)).
- Whether MobileSAM, recommended as the click-to-select model, may ship
  with the app and be fetched from Hugging Face on first use (about 44 MB).
  Its code is Apache-2.0 and the copy of its weights fetched carries an MIT
  tag; it was trained on a 1% sample of SA-1B, whose data licence is
  "research purposes only" as Meta's page says. The user has said dataset
  terms do not worry them, as with BiRefNet; this asks for it to be
  recorded for this model. Runner-up SAM 2 tiny (Apache-2.0 throughout,
  155 MB) trained on the same data and more ([depth and
  texture](features/depth-and-texture.md)).
- Choices made by the agent for objects on levels, to keep or change
  after a print: where masks overlap the later one lies on top; one
  texture height serves every level, each over its own range of depth,
  the ground included; parts of a level under 1.2 mm wide, and pieces and
  holes under 4 mm², join the levels round them; lines between levels move
  up to 2 px onto the picture's edges, always. Also whether levels should
  be chosen close enough to share printed layers of color, since levels
  further apart multiply tool changes ([depth and
  texture](features/depth-and-texture.md)).
- Choices made by the agent for objects on levels in the screen, to keep
  or change: levels travel in one levels file (JSON, each level's name,
  height and mask as a base64 PNG, read by `simulate --levels`), never in
  settings, and are not remembered between runs; opening a levels file
  replaces the levels on screen, a single mask picture adds one; a new
  level is called "Level N" and stands 1 mm above the highest so far; the
  left picture switches to "Levels" once the first plan with them
  arrives; the tool-change sentence turns to the warning color from twice
  the changes of a print without levels ([UI](features/ui.md)).
- Whether the tab replaces the ring as what "a loop" means (the agent
  recommends it: from the slicer the user found the ring easy to snap
  off), and choices made by the agent for hanging a cutout, to keep or
  change after a print: a loop or tab stands at least 1.6 mm with the
  base (taller than a level 1.0 mm piece); with "size by the subject" the
  width asked for is the piece's without it; a hole's wall is at least
  1.2 mm, a tab's 2 mm with 2.5 mm fillets and its hole 0.8 mm from the
  subject ([depth and texture](features/depth-and-texture.md)).
- Whether to look for a smaller subject model for the browser, where
  BiRefNet lite runs out of memory, or leave "Find" to the desktop and
  "Pick…" to the browser ([depth and texture](features/depth-and-texture.md)).

## Dependencies

What the project takes from others, beyond the small common crates, and
under what licence. Each was checked from its crate's metadata and its
dependency tree.

- **tract** (`tract-onnx`, `tract-linalg`, 0.23), MIT OR Apache-2.0: runs
  the image models in `photogen-models`. Everything it pulls in is MIT,
  Apache-2.0, BSD, Zlib or Unicode, or offers one of them.
- **ureq** 3 with **native-tls**, MIT OR Apache-2.0: fetches model files,
  through the system's TLS (SChannel on Windows, OpenSSL elsewhere,
  Apache-2.0).
- **sha2** 0.11, MIT OR Apache-2.0: checks model files.
- For the browser page: **wasm-bindgen** 0.2, **js-sys** and **web-sys**
  0.3, **wasm-bindgen-futures** 0.4 (all MIT OR Apache-2.0), and eframe's
  WebGL renderer, **egui_glow** and **glow** (MIT OR Apache-2.0, glow also
  Zlib). Everything the page is built from (248 crates) is MIT,
  Apache-2.0, BSD, Zlib, Unicode-3.0, CC0, Unlicense or BlueOak, or offers
  one of them, with the OFL and Ubuntu font licences for egui's built-in
  fonts as on the desktop. The tool `wasm-bindgen-cli` 0.2.130 (MIT OR
  Apache-2.0) writes the page's script.
- **postcard** 1.2 with **cobs** 0.3, MIT OR Apache-2.0: the compact
  serde format plans and their pictures cross between the browser page
  and its worker in.
- For the desktop app on Windows: **windows-sys** 0.61 (MIT OR Apache-2.0),
  to print to the terminal the app was started from, and **winresource**
  0.1 (MIT), which gives the program its icon as it is built.
- Tools that package the desktop app, not built into it: **cargo-packager**
  0.11.8 and **cargo-about** 0.9.3 (both MIT OR Apache-2.0).

## Prior art to learn from, not copy

| Project | Relevance | License |
|---|---|---|
| HueForge | TD, filament libraries, single-stack relief prints | proprietary |
| OrcaSlicer FullSpectrum fork | TD-based mixing in a slicer; maps images onto side walls | AGPL-3.0 |
| Lumina Layers | Four colors by five layers with a photographed lookup table | GPL-3.0 |
| AutoForge | Optimizing HueForge-style stacks | CC BY-NC-SA |
| PIXEstL | Color lithophanes from layered filaments | see project |
| Depth Anything V2 Small | Depth from a single photo, small enough for the browser | Apache-2.0 |

The rule for reading these is in [../AGENTS.md](../AGENTS.md).
