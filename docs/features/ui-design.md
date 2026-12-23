# Interface design

Make the planning screen easy to read and tidy to look at: consistent
panels and controls, predictable scrolling, a Levels panel, views that are
easy to find and resize, and plain wording. What the screen does is
described in [ui.md](ui.md); this plan changes how it is laid out, drawn
and worded, not what it plans.

**Status:** stage 0 is built (2026-12-23): the shared components and the
theme, the screen's frame on them (three panels with fixed headings on the
left, Levels and Statistics as tabs in a dock on the right), the panels in
files of their own, and the gallery. What the panels hold is still drawn
with the old rows and wording; stage 1 rebuilds it. Seen only in tests
and the screenshot harness.
**Code:** the `photogen-app` crate: `ui/` (the components; `ui/mod.rs`
lists them, `tests/kit.rs` shows each in use and saves `out/ui/kit.png`),
`app/shell.rs` (the frame), the panels in `app/chrome.rs`, `app/image.rs`,
`app/filaments.rs`, `app/settings.rs`, `app/statistics.rs`, `app/levels.rs`
and `app/views.rs`; the gallery is the `gallery` test in
`tests/screenshots.rs`.

## Idea

### What is wrong today

From the user's review and the audit
([findings](../findings.md), 2026-12-23, "the screen reviewed"):

**Layout**

- The left column is three stacked panels (Image, Filaments, Settings).
  Each puts its heading inside its own scroll area, so scrolling hides the
  heading.
- The Image panel grows to fit its contents and takes the room from the
  panels below. At 1600 x 1000 with a subject mask and one level, the
  Filaments panel shows one row of its list, Settings ends before
  Smoothness, and the levels list is below the fold of the Image panel.
- The Image panel holds four unrelated things: the photo, its maps, the
  cutout's 14 controls (shown greyed when the cutout is off) and the
  levels.
- Settings is one flat list of about 20 rows with no grouping. Rows come
  and go with the mode.
- The toolbar mixes commands (Open, Export), export options (Frame for
  photographing, Photo in the file), a tool (Crop), a setting (Printer)
  and a view toggle (Statistics).

**Controls**

- Six grids on the main screen each size their own label column, so
  labels and controls start at a different place in each block.
- Rows are built by hand from different parts: a slider and a number box;
  an "auto" checkbox, a slider and a number box; a checkbox, a button and
  four unlabeled number boxes (Crop); a row of radio buttons; a checkbox
  whose label repeats the row's label (Fit lightness).
- Two button sizes are mixed in the same rows (26 small, 63 regular).
- Labels end in a colon in Image and Filaments and not in Settings.
- Hints, notes and warnings appear as weak text, orange text and captions
  over the pictures, with no single style or place.
- The app sets no theme: fonts, spacing and colors are egui's defaults.

**Levels**

- The list is the last thing in the Image panel. Each level is three
  wrapped lines: name, height and Remove; five small buttons; its
  filaments. A cost note and a status sentence follow as loose text.
- A level's own filaments open in a floating window that covers the
  picture being worked on.

**Views**

- Two drop-downs in a shared strip choose what the panes show. Nothing
  ties a drop-down to its pane, and the strip calls them "first" and
  "second".
- 12 pictures are in each drop-down. 3D is the last entry.
- The layer slider and the 3D controls appear in the shared strip and
  push both panes down.
- The split is chosen automatically (side by side or stacked, whichever
  shows the pictures larger) and cannot be dragged.

**Wording**

- 218 tooltips, plus labels, notes and status messages. Many are long
  chains of clauses ("Stand chosen objects, or parts of one, on flat
  sheets of their own height, as cut paper: pick each by clicking it…"),
  some restate the label ("Printed width": "Printed width in mm"), and
  some describe the mechanism and not the effect ("Error-diffusion
  strength from 0 (off) to 1").

**Windows**

- Nine floating windows (export report, suggestions, library, update
  values, filament form, level filaments, model fetch, printer, set-up
  guide) each lay themselves out. Some have a collapse triangle and some
  do not. Long paths wrap mid-word. Lists scroll with their column
  headings.
- Statistics is a column of wrapped sentences with one table.

### Target layout

```
┌──────────────────────────────────────────────────────────────────────────┐
│ Open…  Export… ▾ │ Crop │ Printer: Snapmaker U1         Levels  Statistics │
├──────────────────┬─────────────────────────────────────┬─────────────────┤
│ ▾ IMAGE          │ Source│Print│3D│Layers│Error│More ▾  │ Levels│Statistics│
│   Photo    …     │                                     │ Pick…  Open… Save…│
│   Depth    …     │               pane 1                │ ■ Subject  0.40 mm│
│   Shading  …     │                                     │ ■ Leaf     0.80 mm│
│   Subject  …     ├══════════ drag to resize ═══════════┤ ─────────────────│
│ ▾ FILAMENTS      │ Source│Print│3D│Layers│Error│More ▾  │ Subject          │
│   1 ■ Black  base│                                     │   Height  0.40 mm│
│   2 ■ White      │               pane 2                │   Filaments  …   │
│   …              │                                     │   Pick again…    │
│ ▾ SETTINGS       │                                     │   Touch up…      │
│   ▸ Print        │                                     │                  │
│   ▾ Layers       │                                     │                  │
│      Layer height│                                     │                  │
├──────────────────┴─────────────────────────────────────┴─────────────────┤
│ Planned in 0.7 s │ 100 × 75 × 3.24 mm · error 3.7 · 110 tool changes │ …   │
└──────────────────────────────────────────────────────────────────────────┘
```

- **Left column: three panels with fixed headers.** Image, Filaments,
  Settings. A header holds the title, a collapse arrow and the panel's
  own actions, and never scrolls. Only the body scrolls.
  - Image holds the photo and its three maps, four rows, and takes its
    natural height.
  - Filaments lists the chosen filaments first, in tool order, then the
    rest of the library. Its height is the user's to drag.
  - Settings takes the rest and is grouped into sections that fold:
    Print (mode, width, crop, pixel size), Layers, Color, then Texture,
    Shading, Cutout, Relief and Rear-lit when they apply. The cutout's
    controls move here from the Image panel; its section's header holds
    the on/off box, and the section folds when it is off.
- **Right dock: Levels and Statistics as tabs.** Levels is a list of one
  row per level (color, name, height) with the selected level's details
  under it: height, its filaments, and the actions now on five small
  buttons. A level's own filaments are chosen in the dock, not in a
  floating window. The cost of the heights is one notice at the foot of
  the list.
- **Views: each pane has its own header.** The common pictures are
  buttons (Source, Print, 3D, Layers, Error), the rest under "More". A
  pane's own controls (the layer slider, the 3D controls, Fit) sit in its
  header. The split stays automatic until the divider is dragged; a
  dragged split is remembered, and double-clicking the divider goes back
  to automatic. A pane can be maximized.
- **Toolbar: commands only.** Export's two options move into a menu on
  the Export button. Every item is one size.
- **Status bar:** plan state on the left, the headline in the middle, the
  latest message on the right. What to do next is said in one place.

### Shared components

egui's stock widgets do most of this. The gaps worth filling with our own
components, in a new `ui/` module that every panel uses:

| Component | What it is for |
|---|---|
| Theme | One place for sizes, spacing, colors and text styles: one row height, one button size, one label column width, an accent color, colors for notice, warning and error |
| Panel | A fixed header (title, collapse, actions) over a body that scrolls. One scroll area per panel, none nested |
| Section | A folding group inside a panel body, optionally with an on/off box in its header. Open or shut is remembered |
| Property row | A label in a fixed column and a control that fills the rest. The tooltip belongs to the whole row |
| Number field | One control in place of a slider and a number box: drag to change, a fill that shows where the value sits in its range, click to type, the unit inside. With an "auto" variant that shows the value in force |
| Segmented choice | Two to five exclusive choices as joined buttons, in place of radio rows and for the panes' picture buttons |
| File row | A file's name (shortened in the middle, full path on hover) with its actions; the rare ones in a "…" menu |
| Notice | A one-line note, warning or error with one look, used wherever the screen speaks |
| Split | A draggable divider between two panes, with an automatic position |
| Table | Column headings that stay put over rows that scroll (`egui_extras`, MIT or Apache-2.0, is the likely base) |
| Window | One frame for every floating window: title, close, padding, a row of buttons at the foot |

Blender is the reference for density and for the number field, panel and
section; Lightroom's and OrcaSlicer's side panels for stacked panels with
headings. Nothing is copied from them; the components are written here.

The text is set in Inter 4.1, bundled as two weights (Regular for text,
SemiBold for headings, 0.8 MB together) under the SIL Open Font License
1.1. That licence lets a font be bundled and redistributed with software
under any licence, provided its copyright notice and licence text go
with it and the font is not sold by itself; it places nothing on the
program. It is already among the licences the packaging accepts, because
egui's built-in emoji font is under it. The licence text is beside the
font (`assets/fonts/Inter-LICENSE.txt`) and Inter is named in the notices
shipped with the app.

### Wording rules

For every tooltip, label, note and message:

1. Say what the control does to the print, starting with a verb. Then,
   if it helps, when to change it or what it costs.
2. One or two sentences, about 25 words. More belongs in the docs.
3. Do not restate the label. Do not describe the algorithm.
4. Active voice, present tense, sentence case. No chains of clauses
   joined by semicolons or colons.
5. One word per thing, from a glossary kept with the theme (level,
   subject, cutout, base, tool, layer).
6. Units and "0 turns it off" go last.
7. Every rewrite is checked against the code it describes.

Examples of the change (to be checked against the code when applied):

| Where | Now | Proposed |
|---|---|---|
| Levels | Stand chosen objects, or parts of one, on flat sheets of their own height, as cut paper: pick each by clicking it. They are laid down in order, a later one over an earlier one where they overlap. With a depth map, each gets the texture's height over its own range of depth | Raise parts of the picture to their own height, like layered cut paper. Later levels cover earlier ones where they overlap. |
| Remove level | Take this level away; the ground takes its place | Delete this level. |
| Dither | Error-diffusion strength from 0 (off) to 1 | Mixes neighbouring colors to suggest in-between tones. Higher is smoother from a distance and grainier up close. 0 turns it off. |
| Smallest region | Absorb regions smaller than this area in mm²: of one filament in a layer when flat or lit from behind, of one ramp in relief (0 = off) | Merges specks smaller than this into their surroundings. Higher prints cleaner and loses fine detail. 0 turns it off. |
| Defaults | Put every setting back to its default, as if the image's maps had just been opened: … | Reset all settings. Your filament choices are kept. |
| Statistics | Everything `photogen simulate` says about the plan | Show the print's size, color accuracy and tool changes. |

### Stages

The work is cut so that several agents can run at once without editing
the same files. Stage 0 is what makes that possible and is done first, by
one agent.

| Stage | Package | Owns | Runs |
|---|---|---|---|
| 0 | Foundation: the `ui/` components and theme; `app.rs` split into one file per panel with no change in behavior; a screenshot gallery of every surface at three window sizes | `ui/`, `app.rs`, new `app/*.rs` | alone, first |
| 0 | Wording pilot: the glossary, and a before-and-after sheet for the Settings panel for the user to mark up. No code | `out/ui/wording/` | beside the foundation |
| 1 | Image and Settings panels | `app/image.rs`, `app/settings.rs` | in parallel |
| 1 | Filaments panel | the panel's part of `app/filaments.rs` | in parallel |
| 1 | Levels panel and the right dock | `app/levels.rs`, `app/dock.rs` | in parallel |
| 1 | Views: pane headers, picture buttons, the split | `app/views.rs`, `view.rs`, `solid.rs` | in parallel |
| 1 | Toolbar, status bar and messages | `app/chrome.rs` | in parallel |
| 2 | Windows and tables | `app/wizard.rs`, `app/printer.rs`, `app/models.rs`, `app/meter.rs`, the windows in `app/filaments.rs` | in parallel, after stage 1 is merged |
| 2 | Statistics as grouped values | `app/statistics.rs`, `report.rs` | in parallel |
| 2 | Wording applied everywhere, by one agent for one voice | strings in every file | after the two above |
| 3 | Review: the gallery before and after, the checks, the browser build, and the user's trial | none | last |

Rules for an agent on a package:

- Read `crates/photogen-app/src/ui/mod.rs` and `tests/kit.rs` first: they
  list the components and show each in use.
- Work in a worktree branched from the foundation's commit, and edit only
  the files the package owns. A change needed elsewhere (a new component,
  a theme value) is asked of whoever holds stage 0, not made in place.
- Build from the `ui/` components. No sizes, colors or spacing written in
  a panel.
- Keep every control's accessible name. Keep what the screen plans and
  exports: the app's tests pass unchanged except where they name a
  layout.
- State remembered between runs keeps loading from an older version.
- Show the result: gallery screenshots before and after in
  `out/ui/<package>/`, and `just check`.
- Tick the package's own tasks in this file. Leave `ui.md`, `TODO.md` and
  `findings.md` to whoever merges, so that parallel branches do not
  collide.

## Dependencies

- egui 0.38 and `egui_kittest`, as now. `egui_extras` (MIT or
  Apache-2.0) if its table is used.
- The screenshot harness (`crates/photogen-app/tests/screenshots.rs`),
  which gains the gallery.
- No change to the core, the planners or the file formats.

## Known limits

- egui draws text and lays out in one pass. Right-aligned and
  equal-width controls need fixed sizes from the theme, which is why the
  theme comes first.
- The same code runs in the browser; each package is built for it but
  the browser is tried by hand only in stage 3.
- The app's tests drive the screen by events and state, and the
  screenshot harness finds controls by label in four places, so
  rewording is cheap to make but is not caught by tests. The user's read
  of the wording pilot is the check.

## Tasks

Foundation

- [x] A theme sets the sizes, spacing, colors and text styles, with Inter for the text
- [ ] No panel sets a size, color or spacing of its own
- [x] A panel's header stays in place while its body scrolls, shown by a test
- [x] Sections fold, and remember whether they are open
- [x] Property rows share one label column, shown by a test on the components' page
- [ ] Every row of the left column is a property row
- [x] A number field does the work of a slider and a number box, with an "auto" variant
- [x] A segmented choice does the work of a row of radio buttons
- [x] A file row shows a name shortened in the middle, the full path on hover and its actions
- [x] One notice style for notes, next steps, warnings and errors
- [ ] Every note, warning and error on the screen is a notice
- [x] A divider between two panes can be dragged, and double-clicked back to automatic
- [x] A table whose headings stay put (`egui_extras`), drawn on the components' page
- [x] One frame for floating windows is written (`ui/window.rs`); no window uses it yet
- [x] `app.rs` is split into one file per panel, with the tests passing unchanged
- [x] The gallery saves every surface at 1024 x 700, 1280 x 800 and 1600 x 1000

Panels

- [ ] The Image panel is the photo and its maps, four rows
- [x] The cutout's controls are a section of Settings
- [ ] Settings is grouped into folding sections
- [ ] No row is built by hand: every setting is a property row
- [ ] The Filaments panel lists the chosen filaments first, in tool order
- [ ] With a mask and a level at 1600 x 1000, the chosen filaments and the first Settings section are all in view

Levels

- [x] Levels has a panel of its own in a right dock, in a tab beside Statistics, and a level made opens it
- [ ] A level is one row; the selected level's details and actions are under the list
- [ ] A level's own filaments are chosen in the dock, not in a floating window
- [ ] Levels are reordered by dragging, or by buttons on the selected level
- [ ] The cost of the heights and any refusal are notices in the panel

Views

- [x] Each pane has a header with buttons for the common pictures, 3D among them
- [x] A pane's own controls (layer, 3D, Fit) are in its header and do not move the other pane
- [x] The split is automatic until dragged, is remembered, and goes back to automatic on a double-click
- [x] A pane can be maximized and restored

Toolbar, status and messages

- [ ] The toolbar holds commands only; Export's options are in its menu
- [ ] The status bar has fixed places for plan state, headline and the latest message
- [ ] What to do next is said in one place

Windows and statistics

- [ ] Every floating window uses the shared frame, with its buttons at the foot
- [ ] Lists in windows keep their column headings while they scroll
- [ ] Paths show as file names, with the full path on hover
- [ ] Statistics is grouped values under headings, not sentences

Wording

- [ ] A glossary, and a before-and-after sheet for Settings read by the user
- [ ] Every tooltip, label, note and message follows the wording rules
- [ ] Labels use one form (no colons, sentence case) everywhere

Review

- [ ] The gallery compared before and after at three sizes
- [ ] The new screen tried by the user on the desktop
- [ ] The new screen tried in a browser

## Open questions

The user chose on 2026-12-23: stacked panels, with extra care for how
they look and other toolkits kept in mind; Levels in the right dock, as a
trial; the chosen filaments first, in tool order; Inter, if its licence
allows (it does, see above); the wording rules as the start, with a
review pass on the labels later.

- Whether the right dock suits Levels is to be judged once it is used.
- At 1280 x 800 with the dock open, the two views have 340 points
  between a 450-point left column and the dock. The column can narrow
  once its rows are number fields; whether that is enough is to be seen.
- Two sentences of the user's review were cut short: the comparison with
  Blender ("exposes similar functionality without…") and Levels ("might
  deserve a panel of its own, and we should…").
