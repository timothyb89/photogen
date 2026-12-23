# Depth and texture

Using the scene's depth and its objects to shape a print: a surface that
follows the scene, objects that sit on planes of their own, and prints cut
to a subject's outline.

**Status:** texture from depth works in flat mode and its sheet of four
panels is printed and judged: color holds, the user likes the effect,
finds 1.2 mm the most interesting height and wants taller ones tried.
Texture of 3 and 5 mm plans cleanly with steep parts made cliffs on the
picture's edges, which the user chose as the default from a printed
cutout; terraces are an option.
Cutouts work from a subject mask and three are
printed, level and with 3 mm of texture, which the user finds quite good;
a textured cutout's height now spans the subject's own relief, with
nothing under everything and no notch in its border. A cutout can hang
by a hole, a loop or a tab, planned and exported but not yet printed; the user finds the hole reasonable and the loop easy to snap off, from the slicer. The tool makes both maps itself on the desktop, from the command line
or with a button in the desktop screen; the browser page makes depth maps
and picks by clicking in a worker, on threads where the page is isolated, but cannot run the subject
model, which needs more memory than a page gets. The mask
of a clicked object is made by the tool from the command line (agreeing
with the reference helper when asked about its points all at once), and in
the desktop screen the subject is picked by clicking it, each click
answered in about 0.2 s from the mask answered before, mended with a
brush where the model will not be told, and taken up again later.
Objects on levels of their own, from those masks, plan and export from
the command line and from the screen, where each level is made by
clicking objects (one or several picks), named, given a height and saved
with the others as one levels file; with texture over each level and as
cutouts, the screen's plan matching the command line's from the same
masks; a level can have filaments of its own, the print pausing under
it for them ([manual swaps](manual-swaps.md)); none is printed. After the first
relief print, this is where the user sees relief becoming worthwhile.
**Code:** `texture.rs`, `cutout.rs`, `levels.rs`, `job.rs` (`Maps`,
`Settings`), `export.rs` (`CornerShift`), `photogen_io::levels` (the
levels file), the app's `app/levels.rs`, the `photogen-models` crate
(`objects.rs` for clicks), CLI `depth`, `mask`, `object`, `simulate
--depth --texture --texture-smoothing --texture-steps --texture-steep`,
`--level --levels` and `--keep --border --fit-subject --stepped-outline
--hang --hang-at --hole --loop-width --tab-wall --tab-blend --tab-least`;
`tools/depth_map.py`, `tools/subject_mask.py` and `tools/object_mask.py`
as the reference.

## Why

The printed relief panel (2026-12-08), whose height follows tone alone,
looked interesting but odd, and blended color worse than flat mode. The
user's view: with segmentation and depth mapping, and texture added
deliberately where it makes sense, relief could be consistently
interesting ([findings](../findings.md)).

## How it works

What is built: a depth map beside the image with texture from it under
flat color, and a subject mask beside the image with cutouts from it.

- **Depth map.** `photogen depth PHOTO OUT.png` runs Depth Anything V2
  Small on this machine and writes a 16-bit grayscale PNG the size of the
  photo in which lighter is nearer, stretched to use the whole range. The
  model sees the photo with its shorter side at 518 pixels. Any picture of
  that kind will do, at any resolution, so long as it shows the same view
  as the image.
- **Subject mask.** `photogen mask PHOTO OUT.png` runs BiRefNet lite on
  this machine and writes an 8-bit grayscale PNG that is white where the
  photo's subject is and black elsewhere, soft at the edges. The model
  sees the photo squeezed to 1024 x 1024.
- **Object mask by clicking.** `photogen object PHOTO OUT.png --point X,Y
  [--point X,Y ...] [--not X,Y ...]` runs MobileSAM on this machine and
  writes an 8-bit grayscale PNG the size of the photo, white on the
  clicked object and grey where the model is unsure; points are shares of
  the width and height from the top left. It lists every guess with its
  share of the photo and the model's confidence, keeps one (`--guess N`
  another), writes each with `--candidates PREFIX` as `PREFIX_N.png`, and
  times each half. Several points are asked about in turn, as the screen
  asks about clicks: each `--point`, then each `--not`, with the mask
  answered before to start from. `--at-once` asks about them all together
  with no mask, which is what `uv run tools/object_mask.py` does with the
  same options through ONNX Runtime; it is the reference for that.
  - The model is two files kept apart (`Objects` in `photogen-models`):
    the encoder sees the photo once (`see`, or `see_within` for a crop of
    it, giving a `Seen` of about 4 MB to keep), shrunk with Pillow's
    bilinear filter so its long side is 1024, each side rounded half up;
    the decoder answers each set of clicks (`answer`), placed by the shrunk
    photo's own size, with four guesses (`Answer`), each a confidence and a
    256 x 256 mask.
  - **In turn.** The decoder takes a mask to start from, and was made to
    be given its own last answer with each further click, which it then
    corrects. `answer_after` passes one; `answer_in_turn` asks first about
    the clicks up to the first on the object (`first_question`), then
    about each later click with the guess kept from the answer before.
    Asked about many clicks at once with no mask, the model grows unsure
    and its mask breaks into pieces and holes
    ([findings](../findings.md), 2026-12-23).
  - The photo is shrunk in one pass (`prepare::srgb_8bit_shrunk`): each
    row of the part seen turned to 8-bit sRGB and resampled across, then
    down, the rows shared over the processors (none started where there
    are none, as in a browser). It gives the values the two steps gave
    apart exactly, without copying a crop or holding the photo as sRGB.
  - For a screen, `Answer::preview` gives a guess's 256 x 256 mask cut to
    the cells over the photo, as shares, to draw as it is; `Answer::share`
    its share of the photo from those cells. Neither enlarges to the photo.
  - tract cannot run the decoder file's last steps, whose size comes from
    an input at run time, so the decoder gives only `iou_predictions` and
    `low_res_masks` and `Answer::mask` enlarges a guess as those steps
    would: linear interpolation with pixel centres aligned to the
    encoder's 1024 square, the padding cut off, then to the photo, and a
    sigmoid for the soft edge.
  - **Which guess** (`Choice`, `objects::auto_guess`): the first guess is
    the model's single answer, meant for several clicks; the other three
    are sizes of what one click may mean. One click keeps the most
    confident of those three, several clicks the single answer, as the
    helper does.
  - Threads: half the processors the system offers (8 here), more being
    no faster. The encoder is prepared for one photo shape at a time, the
    decoder for each number of clicks (up to eight kept). The files are
    pinned and fetched as the other models' are (44 MB together).
- **In the desktop screen.** "Make" on the depth map row and "Find" on
  the subject mask row run the same models off the screen's thread, one
  at a time, with progress and a stop, after asking before a model is
  first fetched. The subject is looked for within the crop in force and
  placed back in the whole image. "Pick…" beside "Find" opens a view of
  the photo within the crop where a click says "this is it" and a
  right-click or Shift-click "not this"; the click model sees the photo
  once and answers each click in turn off the screen's thread, and what
  the mask would keep shows at once, the rest of the photo dimmed and a
  line along the mask's edge, stepped smaller or larger. A brush paints
  parts in and out by hand. "Use" makes it the subject mask as one from
  "Find" would be; "Pick…" then opens it again as it was left, and "Touch
  up…" adds to any mask or mends it with the brush ([UI](ui.md)).
- **The models.** All three run in the `photogen-models` crate, which the
  command line and the desktop app use, through
  [tract](https://github.com/sonos/tract), an ONNX runtime written in
  Rust. Its calls take a decoded photo and a model file, report each step
  (checking, fetching, loading, running, finishing) and stop between
  operations when asked; a loaded model is kept for the next photo.
  Photos are resized and normalised as Pillow does in the Python helpers,
  which remain the reference: the same bicubic weights (bilinear for
  MobileSAM), rounded to 8-bit levels after each pass. BiRefNet's 16-bit
  weights are worked in 32 bits.
- **Model files.** Each is pinned in the source by repository, commit,
  size and SHA-256. On first use it is fetched from Hugging Face into
  `photogen/models` in the user's cache folder (`%LOCALAPPDATA%` on
  Windows; `PHOTOGEN_MODELS` names another folder), to a temporary name
  that is renamed only once size and digest agree. A file already there is
  checked before each use and fetched again if it fails. Requests carry a
  generic user agent and nothing else; offline, the error names the file,
  its URL and where to save it by hand. `--model FILE` uses a file as it
  is.
- **Into the job.** `simulate --depth FILE` hands the map to the planning
  job with the image. The job crops and resizes it with the image, so a
  crop has its own farthest and nearest points.
- **Height field.** The map's range, less a hundredth of its pixels at
  each end, is spread over the texture's height (`--texture`, 0.8 mm
  unless given): none at the farthest point, all of it at the nearest. It
  is blurred (`--texture-smoothing MM`, `Settings::texture_smoothing_mm`;
  one printed pixel unless given, 0 for none), which sets how gently the
  surface moves between heights, and cut into layers, and bumps and pits
  under 1 mm² are levelled.
- **Steep parts** are where the surface rises by more than a stack of
  color layers (five) within two pixels: the boundaries between near and
  far things, which a depth model gives as soft steps a few pixels wide.
  `--texture-steep` (`Settings::texture_steep`, `texture::Steep`) says
  what they become:
  - `slope`: a slope a layer at a time, as the map gives
    it. Above about 1.2 mm each layer of it is a band a pixel wide, and
    every band carries five color layers, so each printed layer holds
    stripes too thin to print.
  - `cliff`: every steep point takes the height of the nearest point that
    is not steep (distance measured across the steep part, diagonals
    counting 1.4), so the surface stays level up to one cliff half way
    across. Two passes of a median over the steep part straighten the
    cliff's line. Gentle slopes are left exactly as they were.
  - `edge` (the default, the user's choice of 2026-12-10): as `cliff`,
    except that crossing a difference in color costs
    distance too, half a pixel for every unit of color difference in the
    level plan's predicted colors, so the cliff follows the strongest edge
    in the picture within the steep part. The picture only chooses where
    a cliff lies within a steep part; elsewhere it changes no height, so
    the grain within one thing is not printed into its surface. A
    settings file saved before steep parts could be chosen takes this
    default too: it was saved with no choice made.
- **Terraces.** With `--texture-steps N` (`Settings::texture_step_layers`)
  the surface rises N layers at a time, like stacked paper, and the
  tallest point is rounded to whole steps (3 mm with steps of five is
  3.2 mm). With N at least the five color layers, neighbouring terraces'
  color layers never share a printed layer; with N of ten, every other
  five printed layers hold the base alone, which saves tool changes.
- **Steps against the picture.** For a textured print `simulate` reports
  its steps of three layers or more between neighbouring pixels, the
  share that lie on an edge in the picture (neighbours whose colors in
  the source differ by 10 or more), the share within two pixels of one,
  and how far the others are (`Planned::step_edges`).
- **Under the color.** The image is planned as a level flat print. Each
  pixel's stack is then raised on that many layers of the base's own
  filament. Over a base that hides what is beneath it the stack looks the
  same however thick the base, and the model is asked again all the same,
  so the predicted colors account for the extra base.
- **Slivers.** A printed layer now cuts each band of height through its
  stacks at a different depth, which leaves slivers where bands meet,
  most of all on steep parts. Regions under 1 mm² within each printed
  layer join their surroundings, at the least cost in color, unless that
  would cost more than 20 per pixel or put a covered filament on top.
- **In the desktop screen**, beside the texture height (now up to 8 mm):
  the smoothing in mm, "auto" for one pixel; the steps in layers; and
  Slope, Cliff or Edge for steep parts.
- **Pictures.** `texture.png` is the height field, and `shaded.png` the
  predicted print lit from the upper left so the surface shows. Relief
  prints get a `shaded.png` too. Statistics count the printed layers.

Texture applies to flat prints. A textured print exports, frames, joins a
sheet and is described for `compare` like any other.

Cutouts, with `simulate --keep MASK`:

- **Outline.** The mask is cropped and resized with the image, blurred by a
  pixel and cut at one half, so the outline is smooth. Parts thinner than
  `--min-width` (1.2 mm) are dropped, since they would not print or would
  snap off; so are kept islands under 4 mm², and holes that small are
  filled. More than one piece may remain.
- **Border.** With `--border MM`, a ring that wide around the outline is
  printed in one filament (`--border-filament`; the lightest neutral one
  unless named), over the same base. It is its own filament from the base
  up; the subject's color layers already put that filament in nearly
  every printed layer, so it costs almost no tool changes.
- **Border height** (`--border-height`, `Settings::border_height`,
  `cutout::BorderHeight`; "Border height" in the desktop screen) matters
  on textured and relief cutouts:
  - `follow` (the default, "Follows the subject"): each pixel of the
    border aims at the column of its nearest subject pixel, then climbs
    and falls no faster than 1.5 layers a pixel
    (`cutout::BORDER_SLOPE_LAYERS`), centred on each step, and eight
    passes of a mean over its neighbours round the ends of each ramp.
    After rounding to whole layers no two neighbouring pixels of it
    differ by more than two, at any height. Where the subject has a cliff
    at its outline the border ramps across it, above the subject on the
    low side and below it on the high side for a few mm. Beside a subject
    of one height it is exactly that height.
  - `level` ("Level"): one height all the way round.
- **Border rise** (`--border-rise`, `Settings::border_rise`, 1 unless
  given; a number field from 0 to 1.5 in the screen): how much of the subject's
  rise the border takes, of the subject beside it when following and of
  the subject's highest point when level. The rise counts from the color
  layers on a flat print, so 0 stands the border as on a level print, and
  from the base in relief, so there 0 leaves the base alone. Above 1 the
  border stands proud of the subject as a lip, and the print grows taller
  to hold it. On a level cutout neither setting changes anything.
- **Planning.** What is cut away must not steer the plan, so those pixels
  are given the subject's mean color before planning and the slab-order
  search looks only at the subject. A depth map is treated the same way:
  the subject's own nearest and farthest points (less a hundredth of its
  pixels at each end) set the texture's range, so the asked height is the
  subject's own relief and its lowest point stands on the base. Cut-away
  pixels, and the subject's edge continued four pixels past the outline,
  play no part in the range.
- **The subject's rim.** A depth model's edges are a pixel or two off the
  mask's, so where the mask reaches past them the subject's outermost
  pixels carry the background's depth: a strip along the outline far
  below the subject, which the border beside it copied as a notch. The
  two pixels of the subject next to the outline (`cutout::DEPTH_RIM_PX`)
  take the depth of the subject just inside them; parts of the subject
  too thin to have an inside keep their own.
- **Size.** With `--fit-subject` the print is cropped to the subject and
  its border, so that `--width-mm` is the width of the piece itself. The
  bounds are found in three rounds, each at the scale the last one's piece
  implies, and compose with `--crop`.
- **Cutting.** Cut-away pixels are empty in every layer and have no base
  under them. Slivers are absorbed once, after the cut. Bumps and pits
  under 1 mm² are levelled counting the subject's pixels alone, since a
  bump the cut has reduced to a few pixels is a speck on the print.
- **Relief.** A relief cutout's ramp shares and heights describe the
  subject only.
- **Pictures and numbers.** Previews show what is cut away as white, the
  paper the piece would lie on, and `cutout.png` shows subject, border and
  cut-away. Color error counts the subject's pixels only; regions and tool
  changes count everything printed. A textured cutout's `shaded.png`
  shows its border at the height it was built.
- **Total height.** Where texture, relief or a loop makes a print taller
  than its base and color layers, `simulate`'s `Print:` line, the desktop screen's
  status bar and its statistics give its size as width x depth x height
  in mm, the height being the base and the tallest column
  (`Planned::total_height_mm`), as the export window and `--export`
  already did; the texture line still says how much of it is texture.
- **Export.** The 3MF holds only what is printed, and the saved description
  marks pixels where nothing is, base included. A cutout cannot take a
  frame, join a sheet or be read by `compare`; each refuses it and says
  why.
- **Printed outline.** The 3MF's outline is a smooth curve, not the
  pixels' stair steps. The corners of the pixel grid along the cut, and
  along the line between the subject and its border, are moved before the
  meshes are made (`export::CornerShift`), the same at every height and
  for every filament, so every part stays closed and meets its neighbours
  exactly. Each of 30 passes takes a corner half way toward the middle of
  its two neighbours and then gives back half of its own move and half of
  its neighbours' (HC smoothing), which straightens staircases without
  shrinking the piece. Corners on the image's edge and where more than two
  lines meet stay put, lines between colors inside the subject stay as
  they are, and no corner moves more than 0.45 of a pixel along either
  axis, so the printed edge lies within half a pixel of the planned one.
  Pixels with a moved corner are built one at a time (still merged up the
  layers), so no longer box runs past a moved corner. The plan, the
  pictures, the statistics and the saved description stay pixel by pixel.
  `--stepped-outline` (`Settings::smooth_outline` false) prints the steps.
- **Hanging** (`--hang hole|loop|tab`, `Settings::hang`, `cutout::Hang`;
  "Hang by" in the desktop screen): something to hang a cutout by, as a
  keychain or an ornament. Its place on the outline is, by default, the
  outermost printed point straight above the subject's centre of area, so
  the piece hangs straight. `--hang-at X,Y` (`Settings::hang_at`, as
  fractions of the image) asks for the point of the outline nearest that
  point instead; the screen sets it by a click on the whole image
  ("On the picture" beside "Place"), and "Centre" puts it back.
  - **A hole** (`--hole MM`, `Settings::hole_mm`, 3 mm unless given) goes
    straight in from its place toward the subject's centre of area, as
    near the outline as a wall of `cutout::HOLE_WALL_MM` (1.2 mm, three
    nozzle widths) allows, measured to the outline outside the border. If
    the piece has no room on that line, it goes to the nearest place with
    room and the output says so; if none has room, the plan is refused
    with the largest hole that would fit. It cuts through every layer and
    the base. It is taken out of the subject before the cut, so what it
    leaves is tidied with the rest, but the plan's colors and texture are
    made from the whole subject. The border rings the subject, not the
    hole; where its nearest part of the subject went with the hole, it
    follows the subject beside the hole.
  - **A loop** is a ring (`--loop-width MM`, `Settings::loop_width_mm`,
    1.6 mm unless given) round an opening of the hole's diameter. It
    stands out from its place, along the line from the subject's centre
    of area (straight up by default), just far enough that the opening
    clears the piece by half the ring's width, so the other half of the
    ring lies over the piece's edge and the two are one solid. It is of the
    border's filament, or the base's when there is no border, on the base.
  - **A tab** (`--hang tab`, `cutout::place_tab`) is the outline swelling
    out round a hole of the hole's diameter: a disc `--tab-wall`
    (`Settings::tab_wall_mm`, 2 mm unless given) wider all round than the
    hole, joined to the outline by fillets of radius `--tab-blend`
    (`Settings::tab_blend_mm`, 2.5 mm unless given). The fillets come from
    closing the piece and disc together (growing by the blend radius, then
    shrinking by as much) near the disc only, which rounds both corners
    where the disc meets the outline, so the outline's direction runs on
    through the join. The disc's centre is on the same line as a loop's,
    as deep in the piece as keeps the hole `cutout::TAB_CLEAR_MM` (0.8 mm,
    two lines) clear of the subject: the hole cuts only the border and the
    tab, never the picture, and as much of its rim as possible is the
    piece's own body. The 2 mm wall is wider than the ring's 1.6 because
    the wall beyond the hole alone holds a key ring. The tab is of the
    border's filament, one body with the border, or the base's with no
    border; its hole goes through the tab and the border under it.
  - **The loop's height.** Where clear of the piece it stands
    `cutout::LOOP_MIN_HEIGHT_MM` (1.6 mm with the base), or as tall as the
    tallest column of the piece it touches if that is taller: as thick as
    the default ring is wide, so the ring is as stiff across as along,
    against a 0.6 mm base alone that would bend and snap. From every
    column of the piece it touches it climbs no faster than a following
    border does along its length (1.5 layers a pixel, the ends of the
    climb rounded), so it meets the piece without a step; the piece
    itself is left as it was. So it is under a level border too: a ring is
    not part of the border.
  - **The tab's height** (`cutout::build_tab`). A tab is part of its
    border, stands no higher than it in every border mode, and its top is
    plain, one height all across: half way between the lowest and highest
    border columns it touches. Beside a level border, or any border on a
    piece with no texture, that is the border's own height, flush, and the
    border is left as it was. Where the subject steps under the join the
    border climbs or falls to the tab on either side no faster than 1.5
    layers a pixel, rising on one side and falling on the other, each by
    about half the step. Nothing of the tab's height is read from the
    depth map or the subject's surface. With no border, a tab climbs from
    the subject as a ring does, from the subject's own height.
  - **A least height for a tab** (`--tab-least MM`,
    `Settings::tab_least_mm`, "Tab height" set to "At least" in the screen; off
    unless asked, "as the border", and off in older settings files) raises
    the tab to that height, base included, and the border climbs to it on
    either side no faster than 1.5 layers a pixel. The ring keeps its own
    1.6 mm least and is not changed by it: the ring stands clear of the
    piece and alone carries the key ring, while a tab is backed along 8 mm
    of the piece and its border, so it is left as thin as the piece unless
    asked.
  - **A thin tab** (`Planned::tab_warning`) is warned of when its wall
    beyond the hole, as wide as asked and as tall as the tab stands with
    the base, is less across than `job::SOUND_SECTION_MM2`, 2.56 mm²: that
    of the ring at its defaults, 1.6 mm wide and 1.6 mm tall, the least
    judged to hold a key ring. With the default 2 mm wall a tab of 1.28 mm
    or more is sound; a level piece on a 0.6 mm base, 1.0 mm, is not. The
    warning says what it is and that a least height raises it: a
    `Warning:` line in `simulate` and the report, and a note under "Tab
    height" in the screen, from the last plan.
  - **Size.** The loop or tab is built after the plan. The print grows to
    hold it, with a pixel clear round it, and with `--fit-subject` the
    width asked for is the piece's without its loop or tab: adding or
    moving one does not shrink the picture. The `Print:` line gives the
    piece's real size, loop or tab included.
  - **Round.** The corners of the pixel grid along the hole's edge, a
    tab's hole, the loop's opening and its ring's outer edge are moved
    onto their circles (`Hanging::round_outline`, within the outline's
    half-pixel limit), and each is centred on a pixel so their discs are
    even. A tab's crown and fillets are smoothed with the rest of the
    outline: moved onto its circle, the crown's last corner stood a step
    off the fillet beside it.
  - **Statistics.** Color error, as before, counts the subject alone, now
    less the hole. Regions, tool changes and layers count everything
    printed, loop included. A line says where the hole or loop is, in mm
    from the piece's top left (`Planned::hang_words`).
- **Widths the nozzle cannot print well** (`job::width_warnings`): the
  border, a loop's ring, a tab's wall and a hole's wall are printed in
  whole pixels, so each is taken at its width rounded to whole pixels.
  Narrower than one line of the printer's nozzle it cannot print; one
  line wide it is a single wall that can tear or lift; two lines hold. A
  hole under 2 mm (`job::SMALLEST_USEFUL_HOLE_MM`) may not pass a key
  ring's wire, about 1.5 mm, since a printed hole comes out a little
  small, and one under a line closes up. Each is a warning, not a
  refusal: `simulate` prints a `Warning:` line, and the screen a few
  words beside the control with the sentence on hovering. None appears
  at the defaults.

Objects on levels, with `simulate --level MASK:MM` (repeatable, in order;
`Settings::levels`, one `levels::Level` per mask in `Maps::objects`):
stacked cut paper, each chosen object a flat sheet at its own height.

- **Names.** A `Level` has a name, which changes nothing in the plan and
  is left out of JSON when empty. `--level` names each level after its
  mask's file, without the extension (`leaf.png` is "leaf").
- **A levels file** (`photogen_io::levels`, `simulate --levels FILE`):
  every level's name, height and mask in one JSON file, bottom first,
  `{"format": "photogen levels", "version": 1, "levels": [{"name",
  "height_mm", "mask_png"}]}`, each mask the 8-bit grayscale PNG a mask is
  saved as, in base64 (the frog's two levels: 1.3 MB). One file is kept
  beside the photo, downloaded from a browser and uploaded again, and the
  command line plans from it as from the masks. A picture given in its
  place is one level named after the file, 1 mm high. Its levels are laid
  down before any `--level`. A file of another format or a newer version,
  a mask that does not read, or a height below 0 is refused with why.
- **Filaments of a level's own** (`Level::filaments`, `simulate
  --level-filaments LEVEL=NAMES`, and `"filaments": {"filaments",
  "base", "cover"}` by name in a levels file): the level's colors are
  planned with them on a slab of its own base, and where the printer
  cannot hold them beside the print's the print pauses under the level
  for them to be put in. How that is planned, scheduled and exported is in
  [manual swaps](manual-swaps.md). With them, levels are told apart before
  anything is planned, by the picture's own colors, where otherwise the
  lines between levels settle onto the edges of the level print's colors.
  Settings never carry the screen's levels: they travel with their masks.
- **In the screen** ([UI](ui.md)): "Pick a level…" opens the picking view,
  and "Use" makes the guess a level of its own; "Touch up…" keeps a
  level's mask and lays another pick over it (the more covered of the two
  at each pixel) or mends it with the brush, and "Pick again…" replaces
  it, opening with what it was picked with. The Levels tab lists each level, tinted in its
  own color, and the selected level's section names it, sets its height,
  moves it earlier or later, saves its mask or removes it; a notice says
  what the heights cost in tool changes
  (`levels::layers_with_color`: the printed layers that hold color, over
  the stack's 5).

- **Masks.** Each is an object's mask (`photogen object` makes them),
  cropped and resized with the image, smoothed by a pixel and cut at one
  half, as a cutout's is. They are laid down in the order given: where two
  overlap, **the later one is on top**, as a sheet laid down later would
  be. What no mask covers is the ground (level 0). In a cutout, what is
  cut away stands on no level (`levels::OUTSIDE`), and the ground is the
  rest of the subject.
- **Small things.** Parts of any level, the ground included, narrower than
  1.2 mm (`levels::MIN_WIDTH_MM`), and pieces and holes smaller than 4 mm²
  (`cutout::SPECK_MM2`), take the level of the nearest pixel that stays,
  in up to three rounds. A trench of ground a pixel or two wide where two
  masks nearly meet closes this way, and so does a strip of ground left
  between a mask and a cutout's outline.
- **Lines between levels on the picture's edges.** A mask's edge can lie a
  pixel or two off the picture's. The pixels within 2 px
  (`levels::EDGE_PX`, as `cutout::DEPTH_RIM_PX`) either side of every line
  between two levels are given again, each the level of the nearest pixel
  outside that strip, where crossing a difference in the level print's
  predicted colors costs distance as it does for cliffs on edges (half a
  pixel a unit), so the line moves onto the strongest edge in the picture
  within the strip. Two passes of the most common level among each
  pixel's neighbours straighten it, and small things are tidied again.
  This is `Steep::Edge`'s rule applied to levels; it is always on.
- **Printed edges.** The cliff round a level is a smooth curve in the
  3MF, as a cutout's outline is and by the same moves of the pixel grid's
  corners (`cutout::smooth_edges`; see "Printed outline" above): along
  every line between levels that stand at different heights, at every
  height, so the wall and the colors on both sides of it follow the
  curve. Where a cliff meets a cutout's outline the outline moves as it
  would with no cliff there; corners where three levels meet and corners
  on the image's edge stay put. A framed export keeps the curve, the
  frame unmoved round it. It is on unless `--stepped-outline` or the
  screen's "Smooth edges" turns it off, together with a
  cutout's outline. Steps of texture within a level stay on the pixels.
- **Height.** Each level rises its height in whole layers (1 mm is 13
  layers, 1.04 mm, at 0.08 mm), the base's filament under the same color
  stack, as texture does: the colors are planned as a level print and
  predicted again over the raised base.
- **Texture over levels.** With `--depth` and `--texture`, each level,
  the ground too, gets texture of its own, `--texture` tall: the depth
  range is taken over that level's own pixels (less a hundredth at each
  end), so every object has the whole texture height to itself, as a
  cutout's subject does. Its edge is continued four pixels past its
  outline and its outermost two pixels take the depth just inside them
  (`cutout::fill_depth_outside`), so the model's edge does not drag the
  object's rim down. Steep parts, terraces and smoothing are as set for
  texture. One texture height serves every level. A column's height is
  its level's and its texture's.
- **Cutouts.** Levels work with `--keep`: the border follows the column
  beside it, raised level and all, and ramps gently where a level's cliff
  meets the outline, as it does at texture's cliffs; a loop climbs to the
  raised piece it joins as it does to any column.
- **What comes back** (`Planned::levels`, a `levels::LevelMap` of each
  pixel's level and each level's layers; `Planned::level_use`, each
  level's layers, pixels, share of the image and tallest texture over
  it). `Planned::texture` is the whole rise, level and texture, so
  `texture.png`, `shaded.png`, the total height and the steps against the
  picture all show the levels. `simulate` and the screen's statistics
  print the same line (`Planned::levels_line`) naming each level, with its
  share of the picture (of the subject in a cutout), its height and its
  texture.
- **Without levels** nothing changes: masks given with no levels are
  ignored, and a settings file saved before levels reads as none.
- **Refused:** a level count that differs from the mask count, a negative
  or non-finite height, a mask of another view, a relief, and columns too
  tall to count.

## Results

From [findings](../findings.md), 2026-12-09. The printed sheet first
(measurements from one photo), then predictions from the model on the
frog crop.

- **Color holds on a textured surface up to 0.8 mm.** Smoothed over 1 mm,
  the printed panels differ from their predictions by 2.0 level, 1.8 at
  0.48 mm and 1.9 at 0.8 mm; against the source photo, as seen, by 3.5,
  3.2 and 3.2.
- **At 1.2 mm the frog's body reads lighter** in both of two photos (3.9
  and 5.3 lighter than predicted; the panel 2.9 and 3.3 from its
  prediction). The added light is the same in every channel, so it comes
  off that part's surface. The user does not see the panel as paler: the
  color mix came out "surprisingly accurately given the height
  variations".
- **The user's judgment:** they like the effect quite a bit. 1.2 mm is the
  most interesting of the three heights, and 3 mm or more is worth
  trying. The lines at the steps do not bother them much; some Cotton
  White is carried above the background it belongs to. The frog is only
  an "okay" demonstration.
- **Taller texture fragments on its steep parts as slopes** (predictions):
  small regions go from 64 at 1.2 mm to 420 at 2 mm, 1,142 at 3 mm and
  1,956 at 5 mm, and tool changes from 75 to 111, 163 and 260. At 3 mm,
  1,094 of the 1,142 lie where neighbouring pixels differ by three layers
  or more, which is 5% of the print; gentle slopes hold few.
- **Cliffs cure it** (predictions, frog crop): at 3 mm small regions fall
  from 1,142 to 40 as cliffs and 35 as cliffs on edges, the worst pixel
  from 72 to 32, the mean from 4.0 to 3.6; at 5 mm from 1,956 to 30 and
  27. At 1.2 mm they also help: 64 to 43 and 38, worst 43 to 33. Tool
  changes fall a little (163 to 149 at 3 mm).
- **Terraces of five layers** alone leave 328 small regions at 3 mm, since
  a steep part is still several one-pixel terraces; with cliffs on edges
  they give the fewest regions and the best color: 32 small, 3.5 mean,
  worst 30, as level (3.4, 30). Terraces of ten also cut tool changes by a
  quarter to a third (149 to 113 at 3 mm, 218 to 145 at 5 mm).
- **Steps on the picture's edges**: of steps of three layers or more at
  3 mm, 42% lie on an edge in the picture as slopes, 54% as cliffs and 64%
  as cliffs on edges (edges are 6% of all neighbouring pairs); 31% more
  lie within two pixels of one.
- **Smoothing** at 1.2 mm, as slopes: 0.8 mm leaves 37 small regions
  against 64 at one pixel (0.4 mm), worst 31 against 43, the same mean;
  none leaves 208. At 3 mm a slope needs about 3 mm of smoothing to lose
  its slivers (66 small), and its color is then worse than cliffs' (3.9
  mean, 95% under 10.7, against 3.6 and 9.1).
- **The whole frog cut out** at 100 mm with 3 mm of texture, where the
  subject has shape of its own: 205 small regions as slopes, 53 as cliffs,
  43 on edges and 26 on edges in terraces of five; mean error 4.1, 3.7, 3.7
  and 3.4 (3.3 level), with the range then taken over the whole picture.
  Exported on edges, Snapmaker Orca reads it as a manifold solid
  100.0 x 49.2 x 4.04 mm, as it does the 3 mm crop (90 x 60 x 4.04 mm).
- **Three frog cutouts printed** (2026-12-10, no photos): level, 3 mm on
  edges and 3 mm in terraces of ten. The smooth one is "quite good" and
  cliffs on edges "a good default"; terraces look "a little odd" on the
  frog and depend on the subject. Both textured ones stood on 12 layers
  (0.96 mm) under everything, and the smooth one's border had a notch.
- **The subject's own range** (2026-12-10, predictions): the printed 3 mm
  cutout's subject rose from 12 to 38 layers; it now rises from 0 to 38,
  so 3 mm is all relief, at 170 tool changes against 141 and 3.9 mean
  error against 3.7. The printed relief (26 layers) is now asked for as
  2.1 mm: 31 printed layers against 43, 123 tool changes against 141,
  6,798 mm³ against 10,583 (by the slicer).
- **The border's tool changes**: with nothing under everything, the
  border adds none (170 with it, 171 without at 3 mm; 79 and 79 at
  1.2 mm), against 15 and 6 before. A border dark below a white cap would
  save nothing and is not built.
- **The notch** was in the subject, not only the border: along the
  frog's back the outermost one or two rows stood 10 to 11 layers below
  the subject just inside them, at the background's depth. With the rim
  continued, the border's height along the back changes by a layer or
  two at a time; it stepped, by 11 to 17 layers, at the four places
  where the subject's own cliffs (head against back, legs against body)
  meet the outline.
- **A gentle border** (2026-12-10, predictions): following the subject,
  the 3 mm frog's border climbs at most 2 layers from one pixel to the
  next, against 17 before, and 2.1 mm's at most 2 against 11; each
  former step is a rounded ramp a few mm long. A relief cutout's border:
  2 against 16. Border modes change no tool changes (123 at 2.1 mm, 170
  or 171 at 3 mm, each way) and few regions (1,182 to 1,212 at 2.1 mm).
  The 2.1 mm export reads as a manifold solid 100.0 x 49.2 x 3.08 mm in
  the slicer, 6,798 mm³ following and 7,372 mm³ level.
- **Hanging the frog** (2026-12-10, predictions and checks of the
  exports; the 2.1 mm cutout above): above the subject's centre, 49.4 mm
  from the left, the hole sits with 1.2 mm of wall; the loop makes the
  piece 50.0 mm deep instead of 49.2 and stands 13 layers (1.64 mm),
  climbing from the border's 10 to 11 with no step over 1 layer (2 on a
  level piece). Color error is unchanged (3.9), tool changes too (123);
  regions rise by 2. On a level piece the loop adds 8 layers that hold it
  alone, which the tool-change count takes as 8 more (20 to 28). All six
  exports read as manifold in the slicer, and the hole's and opening's
  corners lie on their circles to 5 µm. Plans without a hole or loop are
  unchanged byte for byte.
- **A tab on the frog** (2026-12-10, predictions and checks of the export, its height since changed, see below):
  the piece stays 100.0 x 49.2 x 3.08 mm, the tab 13 layers
  (1.64 mm) at least, climbing from the border's 10 to 12 with no step
  over 1 layer (2 on a level piece); 1,211 regions, 123 tool changes,
  error 3.9, as without. It meets the piece along 8.4 mm of the former
  outline against the ring's 3.2 mm, and in the exported mesh its outline
  turns at most 16° over 0.4 mm near the join, against 13° on the same
  stretch without it and 134° where the ring meets the outline. Manifold
  in the slicer; its hole round to 5 µm. The user judged the hole
  "reasonable" and the ring easy to snap off, from the slicer's preview.
  The user found the tab "looks great" in the screen and the slicer.
- **The tab's plain top** (2026-12-10, predictions, with the eight-filament calibration, with the 1.6 mm floor since dropped:
  see below): on the 2.1 mm frog the tab's 152 columns stood at 10 to 13
  layers, climbing from the border, and now all stand at 13, the border
  beside them raised 1 to 2 layers in 25 columns. Placed where the head
  steps down to the back, they stood at 11 to 24 and now all at 18, the
  border on the low side raised by up to 6 layers and on the high side
  lowered by up to 4, no neighbouring columns more than 2 apart. Under a
  level border the tab is flush: all 5 layers on a level piece (before, 5
  to 13), all 31 at 2.1 mm.
- **A tab no higher than its border** (2026-12-10, predictions, with the
  eight-filament calibration). The 1.6 mm floor is gone unless asked for.
  On the level frog with a following border, the user's case, the tab
  stood at 13 layers (1.64 mm) with the border beside it raised to 12;
  now it and the border beside it stand at 5 (1.00 mm), the border as
  without a tab, and the plan's regions and tool changes are those
  without a tab (648 and 20, against 656 and 28); it is warned of as thin
  (2.0 mm² across). With `--tab-least 1.6` it is as before: 13 layers, 28
  tool changes, not warned of. On the 2.1 mm frog the tab stood at 13
  with the border beside it raised; now at 11 (1.48 mm), the border as
  without a tab (10 to 12), 1,181 regions and 123 tool changes as without,
  not warned of. At the head's step it is 18 layers, as before. The
  exports of both frogs are manifold in the slicer.
- **Steps show.** Within 0.8 mm of a one-layer step the print is 0.3 to
  0.4 further from its prediction, and about 2 further beside a step of
  two or three layers. In the photo the fastest changes of height carry
  light and dark dashes, and one-layer contours cross the leaf as thin
  lines.
- Texture leaves the predicted color where it was (3.4 from the source)
  and fragments the layers: 0.8 mm of it takes 1,053 regions (30 under
  1 mm²) to 2,219 (1,022). Absorbing the slivers gives 1,186 (35) at 3.6.
- More height costs a little more of both: 1,112 regions and 3.5 at
  0.48 mm, 1,280 and 3.7 at 1.2 mm.
- Tool changes rise with the layers: 20 level, 57 at 0.8 mm.
- In layer area a 90 x 60 mm panel goes from 594 cm² level to 769, 888 and
  1,035 cm² at 0.48, 0.8 and 1.2 mm.
- In the frog's depth map the frog is two near-level plateaus above the
  leaf: the model sees little depth within it.
- Cut out with BiRefNet lite's own mask and a 1.5 mm white border, the
  frog is 22% of the image in one piece, 127 x 62 mm of a 180 mm wide
  print, predicted at 3.4 from the source in 923 regions (22 small). The
  slicer reads the export as a manifold solid.
- Sized by its subject at 100 mm wide, the same cutout is a piece of
  100.0 x 49.2 mm, predicted at 3.3 in 660 regions (12 small), and
  3.3 cm³ on a 0.6 mm base.
- With its outline smoothed, the 100 mm cutout reads in the slicer as a
  manifold solid of the same volume to 0.01% (4,651.9 against 4,651.4
  mm³), in 154,824 facets against 92,424 and a 1.16 MB 3MF against
  0.69 MB.
- Textured and relief cutouts had rough outlines: 175 and 57 small regions
  against 22 for a level one. Levelling within the subject brings them to
  56 and 3, and the textured cutout's worst pixel from 59 to 30.
- Of three subject models tried on the four test images, BiRefNet lite
  gave the cleanest masks: the frog without its leaf, the bird with legs
  and beak, the flower whole, and nothing at all for the stream, which has
  no subject. It takes about 4 s a photo.
- Run by the tool itself on the frog, both maps agree with the Python
  helpers': the depth map to 0.0002 on average (worst pixel 0.03, on a 0..1
  scale), the mask to 0.0002 with 0.02% of pixels on the other side of
  one half. Measured on this desktop, a depth map takes about 2 to 3 s
  from the model file to the written map, and a mask about 24 s, of which
  about 10 s prepares the model; a second photo with the model kept takes
  14 s. The mask peaks at 4.7 GB of memory.
- In the desktop screen, for the frog, a depth map is made in 2.4 s and
  the subject found in 24 to 25 s, and the plan from them is the plan from
  the PNGs saved from them. Keeping the subject model loaded holds about
  0.3 GB and makes a second mask 14.6 s instead of 23.3 s, so the screen
  keeps it ([findings](../findings.md), 2026-12-09).
- **Clicked objects, run by the tool** ([findings](../findings.md),
  2026-12-10; measured on this desktop): on the same input, tract and ONNX
  Runtime agree to 3e-6 in confidence and 0.0008 in the masks' logits, and
  the tool's enlarging matches the model file's to 1.5e-5. From the JPEGs,
  for eight clicks on the four test images (frog, leaf, leaf not frog, eye,
  bird, ground not bird, petal, rock), the tool keeps the helper's guess
  every time, and its kept mask differs from the helper's in 0.0002% to
  0.009% of the photo's pixels, 0.22% for the leaf with a "not" on the
  frog, where the leaf's pale blotches hover about one half; the
  differences come from decoding the JPEG. The encoder runs in 0.65 to
  0.72 s on 8 threads and 1.2 s on one, a click in 42 to 48 ms and 70 ms,
  after shrinking the frog's 18-megapixel photo and, once a shape, 0.13 s
  and 0.12 s preparing. Shrinking took 0.45 s; in one pass over the
  processors it takes 0.07 s, with the same values. Loaded and after a
  photo and a click the model holds about 120 MB, with a peak of 266 MB
  while the encoder runs.
- **Many clicks** ([findings](../findings.md), 2026-12-23, a trial
  through ONNX Runtime): sixteen clicks on and off the object, asked
  about at once, gave a mask in 9 pieces with 49 holes at confidence 0.80
  on one of the user's photos and 7 pieces with 45 holes at 0.95 on the
  frog; asked about in turn, 1 piece with no hole at 0.99, and 2 pieces
  with none at 1.00. The tool's own masks agree: confidence 0.99 against
  0.80, and 1.00 against 0.95.
- **Picking in the desktop screen** ([findings](../findings.md),
  2026-12-10, with other work running on this desktop): the frog seen 1.0
  s after the view opens, the first tint 1.2 s; then a click's tint 0.05
  to 0.07 s after it, 0.15 to 0.3 s for the first click of a new number of
  clicks; the mask at the photo's size 0.1 to 0.2 s after "Use", planning
  as its saved PNG does. The model and the photo seen hold about 160 MB.
- **Objects on levels** ([findings](../findings.md), 2026-12-10;
  predictions on the whole frog at 150 mm, masks clicked with `photogen
  object`; nothing printed). Leaf at 1 mm and frog at 2 mm, level tops:
  3.40 mm tall in 30 printed layers; mean error 3.5 (level 3.5), 2,475
  regions (54 small) against 2,310 (53). Each level's color layers lie in
  printed layers of their own, so tool changes are three times the level
  print's (60 in the 15 layers with color, against 20), and the 15 layers
  between them hold the black base alone and need none. With 1 mm of
  texture over each level: 4.44 mm, 43 layers, 3,030 regions (68 small),
  168 tool changes, as 3 mm of texture alone costs (164). Of steps of
  three layers or more, 57% lie on an edge in the picture and 29% within
  2 px of one; without moving the lines onto edges, 46% and 40%, with 67
  small regions instead of 54. Cut out (frog and leaf, 1.5 mm border, frog
  1 mm up): a piece 150.0 x 60.0 x 2.44 mm, 56 tool changes against 20
  level; the border steps by at most a layer along its length and ramps
  beside the subject where the frog's cliff meets the outline (by up to 7
  layers, 6.5% of its pairs with the subject); a loop on the raised frog
  stands as tall as it and joins with steps of a layer. All exports read
  as manifold in the slicer, and plans without levels are unchanged byte
  for byte.
- **Objects on levels made in the screen** ([findings](../findings.md),
  2026-12-11; predictions on the whole frog at 180 mm; nothing printed):
  driven through the screen's own calls, a "leaf" level from two picks
  (24.4% and 19.2% of the photo) and a "frog" level (21.7%), at 1 and 2
  mm: the ground 33.5%, leaf 44.5%, frog 22.0%; 3.40 mm tall, mean error
  3.5 (level 3.5), 75 tool changes against 20, as the sentence beside the
  heights foretold (about 3 times, the 15 layers between counted once
  each). The command line's plan from the masks saved from the screen, and
  from the levels file, has every line of the screen's statistics and the
  same 3MF byte for byte, flat, with 1 mm of texture over each level, and
  cut out with texture; prints without levels export byte for byte as
  before.

## Idea

Two kinds of map come with an image, and three uses follow from them. The
maps can be used together or apart. Depth and texture under flat color are
built (above); the rest of this section is planned.

### Maps

- **Depth:** how far each pixel is from the camera, relative within the
  image. From a local model, or from the map some phones store in the photo.
- **Objects:** which pixels belong to which thing, and which are the
  subject. From a local segmentation model, with the user able to correct
  it.

The core takes maps as plain arrays beside the image: a depth value, a
share kept for a cutout, and a mask per chosen object, in order, for
levels; a single map labelling every object is still to come. It never
runs a model.
Each front end produces the maps (the CLI can also read them from image
files), which keeps the core free of I/O and lets any map be made or fixed
by hand.

### Texture from depth

Depth shapes the surface so that it reads as the scene, not only as its
brightness.

The planned form puts depth **under** the color, not in it: the opaque base
rises and falls with the depth map and the same thin color stack rides on
top. A stack's color does not depend on how thick an opaque base is beneath
it, so the color plan and its prediction are untouched, and flat mode's
color blending is kept. This is the flat-plus-texture hybrid that
[relief mode](relief-mode.md) lists as an open comparison; depth gives it a
height field that is not the image's tones.

Texture can be limited to chosen objects, so that it is added where the
scene calls for it and the rest stays level.

In relief mode itself, height already sets the tone, so depth cannot also
set it. There depth helps form regions and choose which ramp an object uses.

### Objects on planes

Objects sit at different heights, as layers of cut paper do in a diorama,
before any texture is added. Built as levels, with the user's order and
texture on top, and with a filament set and a slab of its own base for
each level that is given one (see "How it works" and
[manual swaps](manual-swaps.md)); what follows beyond that is planned.

- Each plane is a slab that hides what is beneath it, then a color stack.
  Above the slab the color starts again from a known base, so a plane's
  colors do not depend on what lies under it. As built, a level's slab is
  as thick as its height and the printer allow, and its colors are
  planned for what shows through it.
- A slab thick enough to hide would come from measured optics. One 0.08 mm layer of
  Charcoal Black hides completely; Cotton White hides 31% per layer
  ([findings](../findings.md), 2026-12-08), which by calculation is about
  thirteen layers to hide 99%.
- Object order comes from the depth map where there is one, and from the
  user otherwise.
- The user's view after printing terraces on the frog (2026-12-10): levels
  suit several distinct objects, or distinct parts of one, each chosen by
  clicking it, with the depth map's texture optionally added on top of
  each level. Stepping one smooth subject by height alone looked a
  little odd.

### Cutouts

Keep the subject and discard the rest, for a print with the subject's
outline: a magnet, an ornament, a sticker-like piece. Built; see "How it
works". Still to come: a way to compare a printed cutout with its plan.

## Where the models run

Models run on the user's machine, in the `photogen-models` crate (see "How
it works"). The user decided on 2026-12-09 that weights must be under
licenses that allow redistribution, and that a model published under such
a license may be shipped with the desktop app even where its training
data's terms are narrower, and fetched from Hugging Face on first use.

| Target | Runtime |
|---|---|
| CLI and desktop | tract, compiled into the program; nothing ships beside it. Model files are fetched into the user's cache on first use. |
| Browser | The same crate, without its fetching, in a worker program of its own (`photogen-model-worker`), loaded only when a model is asked for, on a pool of threads where the page is cross-origin isolated and on one thread elsewhere; the same files fetched by its loader from Hugging Face or picked from disk by the user, and kept in the page's storage. Depth and clicks; not the subject model. |

**Choice of runtime** ([findings](../findings.md), 2026-12-09). tract is
pure Rust under MIT OR Apache-2.0, as is everything it pulls in, and the
crate builds for `wasm32-unknown-unknown` without its fetching. The
alternative, ONNX Runtime through the `ort` crate, ran BiRefNet lite three
times as fast and the depth model four times, but it links a 360 MB prebuilt library that `ort`'s build
downloads from its own server. (ONNX Runtime also contains Eigen, under
MPL-2.0, which the user has since accepted.) It stays a possible swap
behind the crate's own API.

**For the browser** ([findings](../findings.md), 2026-12-11). Linking
tract into the page's own program would have made it three times the
size, so the models have a worker program of their own,
`photogen-model-worker`, which the page starts the first time "Make" or
"Pick…" is used: 21 MB (3.9 MB gzipped), built with WebAssembly SIMD,
which made the click model's encoder three times as fast (2.6 s against
8.4 s for the frog). Its loader, `models.js`, fetches each pinned file
with progress, checks its size and SHA-256 with the browser's own digest,
keeps it in the page's private file system and hands the bytes to the
program, which reads the model from memory (`Depth::from_bytes`,
`Subject::from_bytes`, `Objects::from_bytes`). The program then runs
exactly the desktop's steps (`work.rs`): the same crop and placing back
(`photogen_models::place`, shared with the desktop) and maps rounded as
their PNGs store them. On the frog the browser's depth map differs from
the desktop's by at most one level of 65535 (in 0.5% of pixels) and a
picked mask by one level of 255 in 0.0005%; the plans from them match the
desktop's line for line. The program is built twice. Where the page is
cross-origin isolated (its `_headers`, decided by the user on
2026-12-11), the loader runs `photogen-model-worker-threads`: built with a
nightly Rust pinned to 2026-08-31, the standard library rebuilt with
atomics, and `wasm-bindgen-rayon`, which starts a pool of workers sharing
the program's memory; tract's rayon kernels then use the pool. The pool
has half the logical processors the browser reports, at most 8. Elsewhere
the loader runs the single-threaded program. On 8 threads the click model
sees the frog in 0.8 to 1.0 s and the depth model runs in 1.5 to 1.9 s,
against 2.3 to 2.4 s and 5.3 to 5.5 s on one; the maps are the same to
the value. The subject model cannot run there: it asks for 822 MB in one
piece while running, which a 32-bit WebAssembly program near its 4 GB
cannot give.

Models in use:

- Depth: Depth Anything V2 Small. Its model card and that of the ONNX
  copy fetched both state Apache-2.0 (read 2026-12-09). The larger sizes
  are understood to be non-commercial, which was not checked.
- Subject for cutouts: BiRefNet lite. Its code and weights are published
  as MIT (read 2026-12-09), and the 16-bit file is 115 MB. **It was trained on DIS5K, whose terms of use allow
  non-commercial research and educational use only** and prohibit
  commercial use "even after copying, editing, processing or any
  operations". The terms do not mention trained models, and the user does
  not expect weights to inherit them: it may be shipped (2026-12-09).
  IS-Net was trained on the same data. U²-Net's and IS-Net's authors state no licence for
  their weights, only for their code (Apache-2.0).
- Objects, chosen 2026-12-10 and run by the tool from the command line
  and in the desktop screen: MobileSAM, which lets the user click the thing
  they mean. Whether it may ship is still the user's to say; the command
  fetches it on first use as it does the other models. Its code is Apache-2.0
  (LICENSE read in the repository); the ONNX copy fetched
  (`Acly/MobileSAM`, 28 MB encoder and 16 MB decoder) and the original
  weights it was exported from (`dhkim2810/MobileSAM`) are tagged MIT on
  their Hugging Face cards, which is not what the repository's own
  licence says; both are permissive. It was trained on 1% of SA-1B, whose
  data licence is "research purposes only" on Meta's page
  ([findings](../findings.md), 2026-12-10). The runner-up is SAM 2 tiny
  (Apache-2.0 for code and checkpoints, 155 MB).

## Dependencies

- **None on calibration** for maps as inputs and for cutouts.
- **A print** of taller texture, which now plans cleanly with cliffs, and
  the user's choice of its defaults.
- **A print** for planes: whether the hiding slab resets color as
  calculated, and how plane edges look from the side.
- [Manual swaps](manual-swaps.md) for planes with different filament sets.
- The single planning job in the core ([UI](ui.md)), so that maps are one
  more input to it and not a second pipeline.

## Known limits

- **One print of one image.** The frog's depth is mostly steps between
  things; an image with more shape of its own is untried.
- **Texture above about 1.2 mm leaves slivers as slopes**: steep parts
  become bands of height a pixel wide. Cliffs, the default, and terraces
  avoid it.
- **A cliff misses the picture's edge about a third of the time**, even
  on edges: a strip a pixel or two wide of one thing's color stands on
  the other side, as on the frog's green rim, which is as unlike the pale
  leaf outside it as the pale skin inside. The picture only moves a cliff
  within the steep part the depth map gives, so an edge further off than
  about three pixels is not found.
- **Cliffs on edges follow the picture's grain a little**: their line is
  more ragged than a plain cliff's, though straightened.
- **Smooth slopes and clean layers conflict at 3 mm and more.** A slope
  prints cleanly only if each layer of it is a few pixels wide, which at
  3 mm takes about 3 mm of smoothing and costs color.
- **Terraces flatten shape**: the frog's head becomes one plateau, and
  every terrace's edge is a contour line across a surface.
- **The edge measure is rough**: it counts steps of three layers or more against edges of 10 in the source
  picture; contours of terraces inside one thing count as off an edge,
  though they carry no color across.
- One raised part of the 1.2 mm panel reflects more light off its surface
  than the model expects, for a reason not found; the user does not see
  it.
- **Every step is a seam.** A change of one layer in height shifts all
  five color layers, so each contour of the height field is an edge in
  every layer, and it shows in the print as a thin line.
- **Texture costs printing.** It adds layers, tool changes in every one of
  them (about four a printed layer), and some regions; see Results.
  Terraces taller than the color stack save some.
- **Depth is taken as the model gives it.** Height goes to the distances
  between things, so a subject comes out as a plateau with little shape of
  its own, and whatever is nearest the camera stands tallest whether or
  not it is the subject.
- **A translucent base** changes color a little as it thickens. The
  prediction includes that; the plan does not correct for it.
- A sloped surface is printed as steps of one layer, and the side of each
  step shows the filaments in it.
- The shaded picture is a guide to where the steps are, not a rendering of
  the print.
- A cutout's line in the statistics gives the subject's share "of the
  image"; sized by its subject, that is its share of the cropped rectangle.
- Sizing by the subject rounds to whole image pixels, so an image with
  fewer pixels than the print could miss the asked width by more than the
  two print pixels the tests hold it to.
- Narrow slits in an outline are not closed, and a border stops at the
  image's edge where the subject touches it.
- The printed outline differs from the pixel outline that was planned,
  predicted and described by up to half a pixel (0.2 mm at 0.4 mm). A
  piece a few pixels across loses up to 4% of its area to the smoothing,
  and a shallow staircase (steps eight pixels long) keeps about 40% of its
  jag. Where the outline meets the image's edge, as a piece sized by its
  subject does at its extremes, the last corner stays put and leaves a
  small flat.
- A smoothed outline makes the 3MF about 70% larger, since every pixel
  along it is built on its own.
- Three cutouts are printed and none photographed.
- **A cutout's asked texture height is its subject's relief**, so a cutout
  planned before 2026-12-10 at a given height now stands with more relief
  and the same total height; at 3 mm on the frog that costs 29 more tool
  changes and 0.2 of mean color error. Asking for the old relief (2.1 mm
  for the printed 3 mm frog) saves 12 layers.
- **A following border leaves the subject where it ramps**: for a few mm
  either side of a cliff at the outline it stands below the subject on
  the high side, showing the subject's raised wall of base filament under
  its color cap, and above it on the low side.
- **The border is one height across its width**, and its slope limit is
  in pixels, so its ramps are longer in mm at a coarser pixel.
- **Only two pixels of rim are continued.** Where a depth model's edge
  falls further inside the mask, a strip of the subject still stands at
  the background's depth, and so does the border beside it. A relief
  cutout's border follows its columns as before.
- **Holes, loops and tabs are not printed.** The ring's strength at 1.6
  mm wide and 1.64 mm tall, the tab's, and how the join and the hole's
  edge feel in the hand, are unknown; so is whether a 3 mm opening takes
  a split ring. From the slicer the user finds the ring easy to snap off.
- **A tab at a step in the subject moves the border.** Beside a following
  border, where the subject steps under the join, the border is raised on
  the low side and lowered on the high side, up to half the step each,
  for a few mm, so there it stands above or below the subject beside it.
- **A tab is as thin as its border unless asked**: on a level piece on a
  0.6 mm base it is 1.0 mm, warned of but not raised. Its warning's
  threshold, the default ring's cross-section, is a judgment from the
  ring's own least, not a measured strength.
- **Width warnings take widths as whole pixels**, as the border and walls
  are drawn: a width half way between two pixels can fall either side of
  its warning by rounding, and a smoothed outline moves the printed edge
  up to 0.18 mm from them.
- **A tab's crown is a little flat**: smoothed with the outline, the top
  of its disc lies up to about 0.2 mm inside its circle, since no corner
  moves more than 0.45 of a pixel.
- **A tab's hole sits near, not over, the subject**: on the frog it takes
  only 4 pixels of the former piece, the border being 1.5 mm and the
  clearance 0.8 mm, so most of the hole's rim is tab.
- **A loop stands above a level piece.** On a level cutout (1.0 mm on a
  0.6 mm base) the loop's 1.64 mm adds eight printed layers that hold
  only the loop; the tool-change count rises by one a layer for them,
  though the printer keeps one tool through them.
- **A loop meets a subject's cliff with a step** where there is no border
  and the subject itself steps at the join; the climb is gentle only from
  a piece whose own edge is gentle, as a following border's is.
- **The hole's wall is measured on pixels**, to the pixel outline: the
  smoothed outline and the hole's moved corners can each lie up to 0.18
  mm (0.45 of a pixel) off it, so the printed wall can be thinner than
  1.2 mm by a little in the worst case. The hole's centre is rounded to a
  pixel, which leaves up to a pixel more wall than asked.
- **The place is a point, and the direction radial.** A loop stands out
  along the line from the subject's centre of area through its place, not
  square to the outline, and in a deep notch of the outline the nearest
  point may not be where a click meant. The screen marks the point
  clicked on the whole image, not the outline it goes to; the pictures of
  the plan show where it went.
- **One hole, loop or tab**, not two, and not more than one.
- A cutout's share "of the image" is of the print's rectangle, which a
  loop beyond the subject's bounds enlarges.
- **One print on levels, and it had stepped edges.** The user found the
  edges of the raised flower "fairly harsh" on the first print with a
  level ([findings](../findings.md), 2026-12-17, the amaryllis 0.8 mm
  up). The cliff's course is smoothed since; that has not been printed.
  Its drop is still a vertical wall of the raised base's filament under
  the color cap. Whether sheets read as cut paper is unjudged.
- **A smoothed cliff makes the 3MF larger**, as a smoothed outline does:
  1.2 MB against 0.7 MB for the amaryllis on one level.
- **Levels cost tool changes, not only height.** Levels more than the
  color stack (five layers) apart put each level's color layers in
  printed layers of their own, so the frog's three levels take three times
  the level print's tool changes (60 against 20); the layers between hold
  the base alone and need none, though the statistics count one for each.
  In a cutout, a border beside a raised level adds one in each of those
  layers.
- **A line between levels misses the picture's edge more often in a
  cutout**: on the frog cut out, 38% of its steps lie on an edge in the
  picture against 57% on the whole picture, partly because the frog's
  pale back meets the pale leaf with little edge for the rule to find,
  and the edge measure is rough. An edge further than 2 px from the mask's
  is not reached; a wider strip (3 px) did no better on the frog.
- **One texture height for every level**, and its range is each level's
  own, so a level with little depth in it is stretched over the whole
  height as much as one with much.
- **Narrow parts of an object go**: under 1.2 mm wide, or isolated and
  under 4 mm², they join the level round them, as do a smoothed mask's
  corners by a pixel or so. A long strip a little wider than that can
  also be taken by the level beside it when the picture shows no edge
  between them.
- **Levels follow the masks' order only**: nothing orders them by depth,
  and a mask may not hold a hole cut for another object that should lie
  beneath it.
- **A level's mask is held at the photo's size**, 4 bytes a pixel (73 MB
  for the frog), twice on the desktop (the list and the maps planned
  from) and once more in a browser's planning worker, which is sent them
  with the other maps. Three levels of the frog are about 0.4 GB on the
  desktop.
- **The tool-change sentence counts color layers, not changes**: it says
  how many printed layers hold color against a print without levels, so
  it foretells the multiple before texture, which spreads colors further.
  The statistics count one change in each layer between bands that holds
  the base alone (75 for the frog's three levels, against 60 real).
- **In a browser the models are slower and hungrier** (headless Chrome):
  reading a model is no faster on threads (the click model 1.7 s, the
  depth model 1.7 to 3.3 s, desktop 0.04 and part of 2.0); on 8 threads
  the click model sees the frog in 0.8 to 1.0 s (desktop 0.7) and answers
  a later click in 0.04 to 0.05 s, as the desktop does, and the depth
  model runs in 1.5 to 1.9 s. On one thread, where the page is not
  isolated, the same take 2.3 to 2.4 s, 0.12 to 0.13 s and 5.3 to 5.5 s.
  The worker's memory reaches 0.6 GB with the click model and 1.0 GB with
  the depth model, and is not given back until the worker ends.
- **The subject model does not run in a browser**: it fails 18 to 20 s
  into its run, out of memory, on the frog and on a 600 x 400 picture
  alike. "Find" is disabled there and points to "Pick…".
- What the models give cannot be edited by hand.
- A cutout cannot be read by `compare`, which relies on the rectangular
  frame.
- Depth from a single photo is relative and can be wrong about thin and
  reflective things.
- **The subject model is slow and large in memory under tract**: about
  24 s and 4.7 GB for a photo, against 8 s through ONNX Runtime (see
  "Choice of runtime"). The depth model takes 2 to 3 s against 0.6 s.
- A stop takes effect between the model's operations, not while tract
  prepares a model for a size (about 10 s for BiRefNet, 0.3 s for depth).
- **Clicking an object** ([findings](../findings.md), 2026-12-10): a click
  can mean a part, the whole or more, and the model's own confidence often
  favours the smallest part. MobileSAM's most confident guess was what
  the click meant in 10 of 12 test clicks; the two exceptions were clicks
  on ground cover around a bird, which gave one leaf. Its largest guess, or
  three clicks on the ground with two "not here" clicks, gave the ground
  without the bird. A single "not here" click changed nothing visible in
  these tests, and with the other models' largest guess it did not remove
  the bird from the ground. Edges at photo size were not examined
  closely, and no model keeps fine parts such as toes or feathers.
- **Picking in the screen** has been tried with a mouse for the subject
  and judged much improved once clicks were answered in turn
  ([findings](../findings.md), 2026-12-23); for levels it is untried.
  See [UI](ui.md) for its limits.
- **The click model's mask is a 256 x 256 answer enlarged**, so its edge
  is soft over several pixels of a large photo: each of its pixels spans
  four of the encoder's, about 20 of the frog's across.
- **The reference helper asks about all points at once**, so it agrees
  with the tool only under `--at-once`; in turn, the tool's masks have
  nothing to be compared with but the eye and the trial in
  [findings](../findings.md) (2026-12-23), which was two photos of
  sixteen clicks each. A box dragged round the object, which the model
  also takes, was not tried.
- **The tool's JPEG decoding differs from Pillow's** by a few levels in
  about one value in eight, so its masks differ from the helper's in a
  few pixels where the model is unsure (0.22% of the photo at most in the
  tests). Both are equally valid readings of the file.
- A photo-sized mask is 4 bytes a pixel in memory (73 MB for the frog),
  and the command makes all four guesses at that size to list their
  shares.
- The first use of each model needs the network: about 100, 115 and 44 MB.
- Adding the models made the command-line program 28 MB larger (3.9 to
  32.1 MB), nearly all of it tract.

## Tasks

Maps:

- [x] The planning job takes a depth map beside the image, at any resolution, and crops it with the image
- [x] The planning job takes a subject mask beside the image
- [ ] The planning job takes an object map
- [x] CLI reads a depth map from an image file (`--depth`)
- [x] CLI reads a subject mask from an image file (`--keep`)
- [ ] CLI reads an object map from an image file
- [x] Depth map from a local model through a helper script (`tools/depth_map.py`)
- [x] Depth map and subject mask from local models run by the tool itself on the desktop (`photogen depth`, `photogen mask`), with model files fetched on first use and checked
- [x] A button in the desktop app that makes the depth map and the subject mask for the open photo
- [ ] Depth map read from phone photos that carry one
- [x] Subject mask from a local model through a helper script (`tools/subject_mask.py`)
- [x] A subject model whose weights can be shipped, settled with the user (BiRefNet lite)
- [ ] Object map from a local model
- [x] A promptable model chosen for clicking on objects, with its licence read and its speed measured (MobileSAM; SAM 2 tiny the runner-up)
- [x] Object mask from a click through a helper script (`tools/object_mask.py`)
- [x] MobileSAM's encoder and decoder run in `photogen-models` through tract, the decoder cut before its last resize, with masks compared against the helper's
- [x] MobileSAM's files pinned (repository, commit, size, SHA-256) and fetched like the other models
- [x] Object mask from clicks made by the tool itself from the command line (`photogen object`), every guess listed with its share and confidence
- [x] The subject mask made in the desktop screen by clicking the photo, the encoder run once a photo and the decoder on each click
- [x] A way to show the model's guesses (whole, part, sub-part) and let the user pick, since confidence alone chooses a feather spot over a bird on some models
- [x] Clicks answered in turn, each from the mask answered before, by the tool (`photogen object`), the screen and the browser's worker, so that many clicks keep one whole mask
- [x] A picked mask mended by hand with a brush, taken up again with its clicks and strokes, and any mask touched up ([UI](ui.md))
- [x] The click model's photo shrunk in one pass over the processors, with the same values (0.07 s for the frog against 0.45 s)
- [x] The depth and click models read from their files' bytes, as a browser hands them over
- [x] Depth and click models running in the browser page, in a worker program of their own, with the desktop's maps
- [ ] The subject model running in the browser (out of memory there: a smaller model, or 64-bit WebAssembly)
- [x] The models on threads in the browser where the page is cross-origin isolated, with the same maps, and on one thread where it is not

Cutouts:

- [x] Discarded pixels are empty through the base, in flat and relief
- [x] Smoothed outline with a minimum width for thin parts
- [x] Optional border around the subject
- [x] A cutout's export checked in the slicer
- [x] Print a cutout (the frog, level and with 3 mm of texture two ways)
- [x] A textured cutout's height starts at the subject's own lowest point, with no layers under everything
- [x] A border that costs no needless tool changes (measured: with nothing under everything it costs none)
- [x] A border with no notches where the depth model's edge falls short of the outline
- [x] A border whose height changes gently along its length, ramping across the subject's cliffs, with a level mode and a rise multiplier
- [x] The print's total height shown wherever texture or relief changes it
- [x] Print a cutout with a gentle border and judge whether it still catches (the dog cutout: "border smoothing worked well", 2026-12-11)
- [x] A hole, or a loop at the edge, for hanging a cutout as a keychain or ornament: above the subject's centre or where asked, with its wall kept, joined without a step, round and manifold in the export
- [x] A hole or loop placed by a click on the picture in the desktop screen
- [x] A tab: the outline swelling round a hole with fillets on both sides, one body with the border, joined without a corner or a step, manifold in the export
- [x] A tab flush with a level border, and with a plain top beside a following one that the border climbs or falls to gently
- [x] A tab no higher than its border in every border mode, flush on a piece with no texture
- [x] A least height for a tab, off unless asked, from `simulate` and the screen, the border climbing to it
- [x] A warning, in `simulate`, the report and the screen, for a tab thinner than the default ring's cross-section
- [x] Warnings, in `simulate` and beside the screen's controls, for border, ring, tab and hole widths the nozzle cannot print or prints as one line, and for holes too small to pass a key ring
- [x] Print a cutout with a tab or a hole and judge its strength and how the join feels (the dog cutout's tab: "robust enough as is", 2026-12-11)
- [ ] Edit by hand what the models give: trim the mask, flatten or change the height of chosen parts
- [x] A cutout sized by its subject: cropped to the mask, with the subject's printed width given
- [x] Clean outlines on textured and relief cutouts
- [x] Relief details that describe only what is printed
- [x] A cutout's printed outline is a smooth curve, not pixel steps, checked manifold in the slicer
- [x] Cutouts in the desktop screen: mask, border and the cut shown

Texture from depth:

- [x] Flat-mode color over a base shaped by a height field
- [x] Slivers left where bands of height meet are absorbed
- [x] Statistics and previews show the texture's cost in layers, regions and height
- [x] A sheet of one crop level and at three texture heights, checked in the slicer
- [x] Print the sheet and compare it with its prediction
- [x] The user's judgment of the printed sheet: which height is worth it, and how the steps look
- [x] Tell the print from the photo where raised parts read lighter (a second photo, turned: the 0.8 mm panel's was glare, the 1.2 mm frog's body is the print's surface)
- [x] Texture of 3 mm and more that plans without slivers on its slopes (steep parts as cliffs)
- [x] A setting for how gently the surface moves between heights
- [x] Steps in height placed on the picture's own edges where the surface is steep, measured against the picture
- [x] Terraces: a surface that rises a chosen number of layers at a time
- [x] A 3 mm export checked in the slicer
- [x] The texture's defaults settled with the user from a print: cliffs on the picture's edges, no terraces
- [x] Cliffs on the picture's edges as the default for steep parts
- [ ] Keep a strip a pixel or two wide on the side of a step it belongs to, where the picture alone cannot tell
- [x] Print texture of 3 mm or more, on an image that suits it better than the frog (the user's dog, cut out: "came out very well", 2026-12-11)
- [ ] Keep one-layer contours of height from showing as lines across a surface
- [ ] Texture limited to chosen objects, added where the scene's structure calls for it
- [ ] Give a subject's own shape more of the height than the gaps between things
- [ ] Use depth and objects when forming relief regions

Objects on planes:

- [x] The planning job stands chosen objects on levels of their own from their masks and heights (`Maps::objects`, `Settings::levels`), the colors unchanged
- [x] The command line takes each level as a clicked object's mask and a height (`simulate --level MASK:MM`) and reports each level's share
- [x] The user chooses the objects, or parts of one, that make each plane, by clicking them in the desktop screen, and sets their heights there
- [x] A level built from several picks, picked again in place, laid earlier or later and removed, in the screen
- [x] Levels' names, heights and masks saved and opened again as one levels file, which `simulate --levels` plans from as the screen does
- [x] The screen's plan on levels matches the command line's from the same saved masks, line for line and 3MF byte for byte (the frog, flat, textured and cut out)
- [x] What levels' heights cost in tool changes said in a sentence beside the heights
- [x] Levels ordered by the user: a later object lies over an earlier one where they overlap
- [ ] Levels ordered front to back from the depth map
- [x] Depth texture added on top of each level, over that level's own range of depth
- [x] Lines between levels moved onto the picture's edges, and slivers, specks and pinholes of each level joined to the levels round them, measured on the frog
- [x] Levels in a cutout, with the border and a loop meeting a raised level without a step, exports checked manifold in the slicer
- [x] The cliffs between levels exported as smooth curves, in a frame too, sliced with the pause kept
- [ ] A print on levels with smoothed edges, judged against the first one's
- [ ] A texture height chosen for each level
- [ ] Print the frog on levels, whole and cut out, and judge whether it reads as stacked cut paper
- [ ] A hiding slab under each plane, sized from measured optics
- [x] Plan each plane's colors from its own base
- [ ] Print a two-plane panel and compare each plane with its prediction
- [x] A filament set per plane, with the swap heights handed to manual swaps

## Open questions

- Is a smooth course enough for a level's edge, or should its drop be
  softened too: a bevel of a few layers at the top of the cliff, which
  would put color on a slope and layers of several levels' colors in
  the same height, or a round only in the base under the color?
- How much texture height is worth its print time? The sheet tries 0.48,
  0.8 and 1.2 mm; the user finds the tallest the most interesting and
  wants 3 mm or more tried.
- Is a ramp of 1.5 layers a pixel gentle enough not to catch, or should
  the border be rounded across its width too (a fillet at its outer
  edge)? A print will say.
- Should the tab replace the ring as what "a loop" means? The agent
  thinks so: it meets the piece along more than twice the length, with no
  corner, and its wall is wider. Is a tab as thin as the border strong
  enough, and is the warning's threshold (the default ring's
  cross-section) the right one? Should its size count in the width asked for when
  sized by the subject (now it does not)? A print will say.
- Should a hole have a ring of the border's filament round it, so its
  wall shows one filament rather than the color layers cut through?
- Should height follow true depth, or be reshaped so the subject stands
  out and has form? The frog's map argues for some reshaping.
- Should a plane's edge be a clean wall of one filament, so that the side of
  a step does not show its layers? On levels the wall is the base's
  filament (black on the frog) up to the color cap.
- Should levels' heights be chosen to save tool changes? Levels within
  five layers of each other share printed layers of color; levels further
  apart multiply the tool changes by their number.
- Should each level have a texture height of its own, and should the
  ground have texture at all when objects stand on it?
- Does the hiding slab need more layers than the calculation says, given
  that thin white over black hides less than the fitted curve
  ([optical model](optical-model.md))?
- Can a framed test print hold a cutout, so that `compare` still works?
- Is the browser's wait on first use (the photo seen 2.7 s after the
  picking view opens on threads, most of it reading and checking the
  model) short enough, or worth hiding by reading the model as soon as
  the page has the files?
- Is ONNX Runtime's speed (three times tract's for the subject model) worth
  taking in a 360 MB prebuilt native library? The user's call; tract
  stands until then.
- Is there a subject model as good as BiRefNet lite whose training data
  carries no terms of its own? Worth a look, without urgency.
