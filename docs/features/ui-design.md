# Interface design

How the planning screen is laid out, drawn and worded: consistent panels
and controls, predictable scrolling, a Levels panel, views that are easy
to find and resize, and plain wording. What the screen does is described
in [ui.md](ui.md); this is how it looks and reads.

**Status:** built on 2026-12-23 from the user's review of the old screen:
shared components and a theme, and every panel, view and window rebuilt
on them, with the wording brought to one set of rules. Seen in tests and
the screenshot harness only. The user has not tried it by hand or read
the new wording, and it has not been run in a browser.
**Code:** the `photogen-app` crate. `ui/` holds the components and the
theme (`ui/mod.rs` lists them; `tests/kit.rs` shows each in use and saves
`out/ui/kit.png`). `app/shell.rs` is the frame. Each part of the screen
has a file: `app/chrome.rs` (toolbar, status bar, Export window),
`app/image.rs`, `app/filaments.rs`, `app/settings.rs`, `app/levels.rs`,
`app/statistics.rs`, `app/views.rs`, `app/picking.rs`, `app/wizard.rs`,
`app/printer.rs`. Pictures for judging the look come from the `gallery`
test in `tests/screenshots.rs` and from `tests/chrome.rs`,
`tests/views.rs`, `tests/setup.rs`, `tests/statistics.rs` and
`tests/library_windows.rs`.

## How it works

### The frame

```
┌──────────────────────────────────────────────────────────────────────────┐
│ Open…  Export… ▾ │ Crop                  Printer: Snapmaker U1 │ Levels  Statistics │
├──────────────────┬─────────────────────────────────────┬─────────────────┤
│ ▾ Image          │ Source│Print│3D│Layers│Error│More  Fit ▢│ Levels│Statistics│
│   Photo     …    │                                     │ Pick a level…   ⋯ │
│   Depth map …    │               view 1                │ ■ Subject 1.00 mm │
│   Shading map …  │                                     │ ───────────────── │
│   Subject mask … ├══════════ drag to resize ═══════════┤ ▾ Subject         │
│ ▾ Filaments      │ Source│Print│3D│Layers│Error│More  Fit ▢│   Name   Height  │
│   1 ■ Black    ● │                                     │   Order  Mask     │
│   2 ■ White      │               view 2                │ ▾ Filaments       │
│ ▾ Settings       │                                     │   The print's│Its own │
│   ▾ Print        │                                     │                   │
│   ▾ Layers       │                                     │                   │
├──────────────────┴─────────────────────────────────────┴─────────────────┤
│ Planned in 0.7 s ● Next: Export… │ 100 × 75 × 3.24 mm; error 3.7; 110 tool changes │ … │
└──────────────────────────────────────────────────────────────────────────┘
```

- **Left column:** Image, Filaments and Settings, stacked. Each has a
  heading that stays in place, folds the panel, and holds the panel's own
  buttons. Only the body under a heading scrolls, in one scroll area.
  Image is as tall as its rows. The edge between Filaments and Settings
  is dragged. A folded panel gives its room to the next one.
- **Right dock:** Levels and Statistics as tabs, opened and closed from
  the toolbar. Making, opening or receiving a level opens it on Levels.
- **Middle:** two views, or the picking, crop or hole-placing view.
- What is remembered between runs: the column's width, the Filaments
  panel's height, which panels are folded, which tab the dock is open on,
  the split between the views, and (by egui) which sections are folded.

### The components

Every part of the screen is built from `ui/`, so sizes, colors and
spacing are set once, in `ui/theme.rs`.

| Component | What it is |
|---|---|
| Theme | One row height (22), one label column (118), the colors, and the text set in Inter |
| Panel | A heading (title, fold, actions) over a body that scrolls |
| Section | A folding group inside a body, optionally with an on/off box in its heading |
| Property row | A label in the label column and a control filling the rest; hovering the row says what it does |
| Number field | Drag to change, click to type; the fill shows where the value sits in its range; an "Auto" variant hands the value back to the planner. A value outside the range, from a settings file, is left alone until the field is moved |
| Segmented choice, tabs | Two to five exclusive choices as joined buttons; tabs for what a panel shows |
| File row | A file name shortened in the middle, the whole path on hover, and its actions |
| Notice | A note, next step, warning, error or "done", each with its mark; a one-line form for the status bar |
| Split | A divider between two panes that is dragged, and double-clicked back to automatic |
| Table | Column headings that stay while rows scroll (`egui_extras`) |
| Window | One frame for floating windows: title, close, a lead line, buttons at the foot |
| Buttons, icons | A highlighted button for what a window or the screen is for; quiet, tool and icon buttons; a few signs drawn here |

Blender is the reference for density and for the number field, panel and
section; Lightroom's and OrcaSlicer's side panels for stacked panels with
headings. Nothing is copied from them.

The text is set in Inter 4.1, bundled as two weights (Regular and
SemiBold, 0.8 MB together) under the SIL Open Font License 1.1. That
licence lets a font be bundled and redistributed with software under any
licence, provided its copyright notice and licence text go with it and
the font is not sold by itself. The packaging already accepts it,
because egui's built-in emoji font is under it. The licence text is
beside the font (`assets/fonts/Inter-LICENSE.txt`) and Inter is named in
the notices template.

### The parts

- **Image:** four file rows: photo, depth map, shading map, subject
  mask. The common action is a button on the row; the rest are in a "…"
  menu. A running model shows its progress under its row.
- **Filaments:** the library and calibration as file rows, then one
  table: the chosen filaments first, in tool order, then the rest of the
  library. "Suggest…" and "Manage…" are in the heading. A level's own
  filaments are listed by the same table.
- **Settings:** folding sections: Print, Layers, Color, and Texture,
  Shading and Cutout when the image has the map for them. The cutout is
  switched on in its section's heading. Rows that depend on a choice in
  the same section appear only under that choice.
- **Levels:** actions for the list, then one row per level (color, name,
  height, layers), dragged to reorder. Under the list, the selected
  level: name, height, order, mask, its actions, and its filaments
  (Shared with the print, or Separate and chosen there).
- **Statistics:** folding sections of labelled values: Print, Color
  error, Tool changes, Filaments, and Levels, Cutout, Texture, Relief,
  Light and Layers when they apply. `report.rs` carries the numbers as
  values (`Report.facts`) beside the sentences the command line shares.
- **Views:** each has a header with buttons for Source, Print, 3D,
  Layers and Error and a "More" menu for the others, "Fit" and a
  maximize button. A narrow header keeps Print and 3D longest and falls
  back to a drop-down. A view's own controls (the layer, the 3D height)
  sit over its own picture, so neither view moves the other. The split
  is automatic until the divider is dragged.
- **Toolbar:** Open…, Export… (highlighted when there is a plan to
  export) with its options in a menu beside it, Crop, the printer, and
  the dock's two buttons.
- **Status bar:** the plan's state and the next step at the left, the
  print's headline in the middle, the latest message at the right with
  the earlier ones on hover.
- **Windows:** Export, Suggested filaments, Filament library, Update
  filament values, the filament form, the set-up guide, Printer and
  "Fetch a model?" all use the shared frame, with their lists as tables.
  The filament windows open beside the left column where there is room.
- **Picking, crop and hole placing:** a strip of tools and buttons in the
  look of the views' headers, with the instruction as a caption over the
  photo.

### Wording rules

For every tooltip, label, note and message:

1. Say what the control does to the print, starting with a verb. Then,
   if it helps, when to change it or what it costs.
2. One or two sentences, about 25 words. More belongs in the docs.
3. Do not restate the label. Do not describe the algorithm.
4. Active voice, present tense, sentence case. No chains of clauses
   joined by semicolons or colons.
5. One word per thing, from the glossary below.
6. Units and "0 turns it off" go last.
7. Every rewrite is checked against the code it describes.

The glossary: one word for each thing.

| Word | Means | Not |
| --- | --- | --- |
| photo | The picture the user opens and plans from | image (for that) |
| picture | What a view shows (Source, Print, 3D, Layers…); also the printed picture inside a rear-lit frame | image |
| depth map, shading map, subject mask | The three maps, by these names | depth image, light map, mask (alone, for the subject's) |
| mask | A level's outline, and the subject mask in short |  |
| subject | What the subject mask shows | object (for it) |
| object | Something clicked in the photo while picking |  |
| pick | Mark an object by clicking it in the photo (Pick…, Pick again…, Pick a level…) | pick (for choosing a file or a value) |
| choose | Select a file, a value, a filament set or a printer | pick |
| tick / untick | Set or clear a check box | check |
| level | A part of the picture raised to its own height | layer (for it), sheet |
| ground | Where no level is | base (for it) |
| layer | One printed layer |  |
| color layers | The layers that hold color, above the base |  |
| base | The slab under the colors, and the filament that prints it | carrier (except the rear-lit statistics, which name it once) |
| cutout | Printing only the subject, cut to its outline |  |
| border | The rim of one filament around a cutout |  |
| hole, loop, tab | The three ways to hang a cutout |  |
| filament | A spool's material, by brand and name |  |
| chosen filaments, the print's filaments | The filaments ticked in the Filaments panel | main filaments |
| shared / separate filaments | Whether a level prints with the print's filaments or with a set chosen for it and loaded at a pause | "filaments of its own", "its own" |
| library, your library | The filament list photogen keeps for the user | your own library |
| read-only | A library photogen reads but does not change | "only read" |
| calibration | The file of measured filament optics |  |
| measured | Measured from a printed chart | calibrated |
| maker's figures, published values | Colors and TDs from a maker's sheet |  |
| TD | Transmission distance, in mm, named once in full where first met |  |
| TD1S, the meter | The BIQU AJAX TD1S filament meter |  |
| tool / slot | Where a filament sits: the printer's own word, `Printer::holder()` | tool (written in where the printer decides) |
| tool changes | The cost of changing filament, for every printer | filament changes (for the count) |
| pause | A stop in the print to load filaments |  |
| plan / planned | What photogen works out; "Planned in 0.7 s" |  |
| print | The object made, and the plan of it on screen |  |
| export, 3MF | Writing the file for the slicer, and that file | exported print (for the file) |
| set-up guide, the guide | The four-step window that makes a library | wizard |
| model | A machine-learning model that runs on this machine |  |

And one form for each pattern.

| Pattern | Chosen form |
| --- | --- |
| Spelling | American: color, center, gray, neighboring, license, around (not "round"), halfway, toward |
| Case | Sentence case for labels, buttons, headings and window titles |
| Labels | No colon, no final period |
| Tooltip on a control | Starts with a verb in the imperative ("Set…", "Choose…", "Print…"), then when to change it or what it costs; full sentences, ending with a period |
| Tooltip on a value (statistics, file names) | A noun phrase or sentence saying what the value is, ending with a period |
| Window lead | A sentence in the third person saying what the window does ("Ranks sets of…", "Adds a filament…") |
| "0 turns it off" | Last, after the effect |
| Button that opens a window, a dialog or a mode needing more input | Ends in "…" (Open…, Export…, Suggest…, Pick…, Touch up…, Manage…) |
| Button that acts at once, or toggles a mode in place | No "…" (Crop, Draw, Find, Clear, Use) |
| Ending a mode or an editor that applies as you go | Done (crop, hole, printer) |
| Closing a window | Close; Cancel where the window would change something |
| Disabled control | Its hover says what to do first, as an imperative sentence ("Open a photo first.", "Finish picking first. Only one model runs at a time.") |
| Next step in a panel or window | A notice that starts with the verb ("Tick the filaments to print with…") |
| Next step in the status bar | "Next: " then the step |
| Sentences in notices and messages | End with a period; fragments ("Planned in 0.7 s", "Made in 3 s", "Planning…") do not |
| Can not | "cannot", never "can't" |
| Failure | "Could not read {file}: {why}"; "Cannot plan this print: {why}"; "Export failed: {why}" |
| A reason inside a sentence | Lowercase, no final period, e.g. a meter's "the port closed (was the meter unplugged?)" |
| A colon | Only before a value or an error's own text, never to join two clauses |
| Semicolons | None |
| Naming a control in text | Its label as shown, with its "…", no quotes: "let Suggest… pick them", "Tick Owned only first" |
| File names | Bare, no quotes: "Wrote frog.3mf". Messages give the file's name where the user chose the place, and the full path where photogen chose it (your library, the calibration) |
| Sizes | `180 x 120 mm`, `309 x 146 px`: an ASCII x with spaces |
| A factor | `1.00 ×` in a number field (Border rise) |
| Units | A space before mm, mm², px, MB, KB and s; none before % |
| Decimals | As the planner gives them; mm to two places in levels and statistics |
| Step counts | "Step 2 of 4" |
| Counts shown of a list | "26 of 26 shown, 26 owned" |

### Rules for a change to the screen

- Build from the `ui/` components. A size, color or spacing that the
  theme lacks is added to the theme, not written in a panel.
- One scroll area per panel or window. Nothing inside it scrolls again.
- Keep every control's accessible name.
- New strings follow the wording rules.
- Look at the result: the gallery at 1024 x 700, 1280 x 800 and
  1600 x 1000, and the part's own picture test.

## Results

From [findings](../findings.md), 2026-12-23 ("the screen's design pass,
stages 1 and 2"):

- On the frog with a depth map, a subject mask and one level at
  1600 x 1000, the old screen showed one row of the filament list, none
  of the levels and 11 rows of settings. The new one shows the four
  chosen filaments and five more, the whole Levels panel, and the Print,
  Layers and Color sections.
- The parts hold no hand-built grid (there were 14), radio button (17),
  small button (26), colored label (29) or slider. The eight floating
  windows all use the shared frame. 107 things the screen says are
  notices.
- Hover texts went from 218 to 175, and about 380 strings were reworded
  in the last pass alone.
- 171 unit tests in the app and 7 of the components on a page of their
  own. Five picture tests beside the gallery's 36 pictures.

## Known limits

- Nothing has been tried by hand or in a browser. Tooltips, dragging with
  a real mouse and the menus were exercised only through simulated
  events, and hover texts were not looked at in pictures.
- At 1024 x 700 with the dock open, the two views share about 280 points
  and fall back to a drop-down each. Closing the dock gives the room
  back.
- Some helpers are copied between parts where a part could not reach
  another's private function while both were being written: the strip of
  the middle views (`views.rs`, `picking.rs`), the "measured" dot
  (`filaments.rs`, `wizard.rs`, `statistics.rs`), a swatch with a rim, a
  wrapper round a window's foot, and where a window opens. They draw the
  same; they should live once in `ui/`.
- A few sizes are still written in the parts (short fields over a view,
  the gap between the views, column gaps in tables).
- The two views' buttons have the same names for a screen reader
  ("Source" twice), and the printer's nozzle buttons are named by their
  number alone.
- Paths show as file names with the whole path on hover, except where a
  folder is named in a sentence (where HueForge keeps its library) and in
  messages written when a library is saved.
- Sentences that come from the core (the layer and width warnings, the
  fed-nozzle note) are shared with the command line and were not
  reworded.
- States not drawn in any picture: a meter that is plugged in, an export
  with a sheet of filament changes, a library that is only read,
  suggestions for a level.
- `cargo about` is not installed on the machine this was built on, so the
  notices were not regenerated to see Inter's paragraph in them.

## Tasks

Foundation

- [x] A theme sets the sizes, spacing, colors and text styles, with Inter for the text
- [x] A panel's header stays in place while its body scrolls, shown by a test
- [x] Sections fold, and remember whether they are open
- [x] Property rows share one label column, shown by a test on the components' page
- [x] Every row of the left column is a property row or a file row
- [x] A number field does the work of a slider and a number box, with an "auto" variant
- [x] A number field leaves a value outside its range alone until it is moved
- [x] A segmented choice does the work of a row of radio buttons
- [x] A file row shows a name shortened in the middle, the full path on hover and its actions
- [x] One notice style for notes, next steps, warnings and errors, used for every one on the screen
- [x] A divider between two panes can be dragged, and double-clicked back to automatic
- [x] A table whose headings stay put (`egui_extras`)
- [x] `app.rs` is split into one file per panel
- [x] The gallery saves every surface at 1024 x 700, 1280 x 800 and 1600 x 1000
- [ ] No part sets a size, color or spacing of its own
- [ ] Helpers copied between parts live once in `ui/`

Panels

- [x] The Image panel is the photo and its maps, four rows
- [x] Settings is grouped into folding sections, the cutout's controls among them
- [x] No row is built by hand: every setting is a property row
- [x] The Filaments panel lists the chosen filaments first, in tool order
- [x] With a mask and a level at 1600 x 1000, the chosen filaments and the first Settings section are all in view

Levels

- [x] Levels has a panel of its own in a right dock, in a tab beside Statistics, and a level made opens it
- [x] A level is one row; the selected level's details and actions are under the list
- [x] A level's own filaments are chosen in the dock, not in a floating window
- [x] Levels are reordered by dragging, or by buttons on the selected level
- [x] The cost of the heights and any refusal are notices in the panel

Views

- [x] Each view has a header with buttons for the common pictures, 3D among them
- [x] A view's own controls do not move the other view: Fit in its header, the layer and 3D controls over its own picture
- [x] The split is automatic until dragged, is remembered, and goes back to automatic on a double-click
- [x] A view can be maximized and restored
- [ ] The two views' buttons are told apart by a screen reader

Toolbar, status and messages

- [x] The toolbar holds commands only; Export's options are in its menu
- [x] The status bar has fixed places for plan state, headline and the latest message
- [x] What to do next is said in one style: in the status bar, and as a notice where the step is taken

Windows and statistics

- [x] Every floating window uses the shared frame, with its buttons at the foot
- [x] Lists in windows keep their column headings while they scroll
- [x] Paths show as file names, with the full path on hover
- [x] Statistics is grouped values under headings, not sentences
- [x] The picking, crop and hole-placing views have one strip in the look of the views' headers

Wording

- [x] A glossary of one word per thing
- [x] Every tooltip, label, note and message in the app follows the wording rules
- [ ] The wording read by the user, from the review sheet
- [ ] Sentences shared with the command line and the core reworded with it

Review

- [x] The gallery compared before and after at three sizes
- [ ] The new screen tried by the user on the desktop
- [ ] The new screen tried in a browser
- [ ] Whether the right dock suits Levels, judged in use
- [ ] The views given more room at 1024 x 700 with the dock open

## Open questions

- Whether the right dock suits Levels is the user's to judge once used;
  they chose it as a trial.
- Two sentences of the user's review were cut short: the comparison with
  Blender ("exposes similar functionality without…") and Levels ("might
  deserve a panel of its own, and we should…").
