# photogen

A tool to turn your photos into 3D printable objects.

[Try it in your browser!](https://photogen.cursed.industries/) <sup><a href="https://photogen-preview.cursed.industries/">Preview version</a></sup>

## Screenshot

<p align="center">
    <a href="docs/screenshot.png"><img src="docs/screenshot.png" alt="Screenshot" width="700"></a><br>
    <i>Image: <a href="https://en.wikipedia.org/wiki/Ad%C3%A9lie_penguin#/media/File:Hope_Bay-2016-Trinity_Peninsula%E2%80%93Ad%C3%A9lie_penguin_(Pygoscelis_adeliae)_04.jpg">Andrew Shiva / Wikipedia</a></i>
</p>

## What is it?

Inspired by [HueForge](https://shop.thehueforge.com/) and
[OrcaSlicer-FullSpectrum](https://github.com/ratdoux/OrcaSlicer-FullSpectrum),
this analyzes photos along with a library of filaments, and produces a printable
mesh that mixes filaments to approximate colors from the source photo. It runs
entirely locally, in the browser or on the desktop.

Unlike HueForge, it's designed for use with photos, and does not require layers
to be a single color; it will freely mix filaments within a single layer to
achieve a target color for a given pixel in the reference image.

Beyond generating meshes for flat images, it can further process the image to
generate a cutout (automatically extracting the subject if desired) and use a
depth map for additional surface texturing. Individual image segments can even
be further segmented and raised for a diorama-like effect.

It runs entirely locally and requires no network access, except to download
models for depth estimation and image segmentation. This is optional: you can
ignore image model features entirely, fetch the model yourself, or bring your
own depth map and subject mask generated from any other model.

## Requirements

* A 3D printer with a toolchanger or AMS. Toolchangers like the Snapmaker U1 or
  Prusa XL are ideal, but not strictly necessary: with reasonably deep (3-4mm)
  of texturing and 4 filaments, you can usually expect fewer than 200 tool
  changes as a reasonable upper bound, which is doable on any AMS-style printer.
  Flat images will be fewer (potentially 20 or so). 
* Nozzles: 0.4mm or smaller. 0.4mm produces results with a somewhat pastel
  painting effect, and 0.2mm meaningfully improves effective resolution.
* Calibration: make sure your flow rates are well calibrated for the selected
  filaments. You might even consider overextruding slightly, especially on the
  lighter filaments, to better fill gaps.
* Only OrcaSlicer has been tested with the generated .3mf files, YMMV with other
  slicers.
* A desktop browser. It technically runs on mobile browsers but the UI is not
  designed for mobile and you won't like the result.

## Quick Start

1. Open the app in your browser at https://photogen.cursed.industries/
2. Configure your printer and filament library. You can start with Polymaker's
   published filaments as a template if you want to test the app quickly.
3. Drag and drop an image onto the app.
4. Under "Filaments", use the "Suggest" button to build a filament set
   recommendation and select it.
5. Once it finishes processing, you can export the .3mf and print.

To run it as a desktop app instead, get it from the
[releases page](https://github.com/timothyb89/photogen/releases):

- **Windows**: the `-setup.exe` installer. It isn't signed, so Windows may warn
  you the first time you run it.
- **Linux**: the `.deb` for Debian and Ubuntu, or the `.AppImage` for anything
  else. Both need a fairly recent system (glibc 2.39: Ubuntu 24.04, Debian 13 or
  newer).

**To use advanced features**:
- To add texturing, under Image -> Depth map, press "Make". You'll be prompted
  to download the depth model on the first try. Once it finishes processing,
  adjust the texture height as much as you like.

  Use the view mode selector dropdowns above the image previews to switch to 3D
  mode to see texture effects.
- To generate a cutout, use "Pick..." and click on the subject you want to cut
  out. You'll be prompted to download models on the first use. (The automatic
  and higher-quality model currently only works in the desktop app.)

**When printing**:
- Set infil to 100% rectilinear (OrcaSlicer will prompt you to switch to
  rectilinear)
- Use 0.08mm layers, or whichever value you have configured in the app's "Layer
  height" setting
- Make sure your nozzle size matches what's configured in the app.
- The objects in the slicer are named after the color configured in the app.
  **Ensure these objects and their filaments are assigned correctly in the
  slicer**.

### Ideal Photos

There's no strict rules on what photos you can or can't use, but there are some
guidelines worth following:
- Pick photos that would work well if they were oil or pastel paintings. 0.4mm
  nozzles can't reproduce detail all that well; 0.2mm is better, but still
  nowhere near the resolution of a photo printer.
- More colors require more toolheads. If you only have 4 toolheads, that
  realistically means you can pick 2-3 colors, a base, and a highlight. A
  combination that works well is:
  - Black base
  - White for highlights
  - 2 colors, ideally translucent / high TD, for blending. Translucent
    cyan/magenta/yellow are useful here.
- For depth maps / texture, close-up subjects tend to work best, but you can
  freely experiment or bring your own depth map.

### Levels and manual swaps

The "Levels" system allows you to designate parts of the image to be rendered at
different Z heights. On its own, this can be used to create raised islands for a
diorama-like effect.

However, beyond the plain visual effect, levels can each have their own filament
palette. If different filament sets are configured, manual pause points will be
automatically inserted into the generated .3mf project, and high-level
instructions will be provided for performing the swap. (The particulars depend
on your printer, but most printers will readily allow you to unload existing
filaments and load a new set when paused.)

As a concrete example, this allows you to use separate sets of filaments for the
background and the subject of an image, effectively giving you ~2-3 additional
colors without a substantial amount of manual effort.

To use levels:
- On desktop, as a quick-start, you can use "Levels" -> "Subject as a level" to
  run BiRefNet Lite on your image. It'll automatically pick the subject of the
  image and separate it from the background, and put both on separate levels.
- Otherwise, use "Levels" -> "Pick a level..." and click on an object in the
  image to highlight it. 

To assign a new filament set to a level:
- Select "Filaments" -> "Its own..." in the Image panel.
- Select the desired filaments, or use "Suggest..." in the dialog to pick the
  best sets from your filament library. (Or use the "What could I buy?" option
  to see what filaments you might be missing.)

At export time, if multiple filament sets are configured, additional
instructions will be written to a .txt file, alongside the .3mf; in the browser,
you'll see an additional save dialog.

Note that levels _do_ work in tandem with depth maps, but depth or texture on
any layer will enforce some minimum layer separation (depth-dependent) since
each level needs to be fully clear of the previous level to be printable. The
app won't let you export if they're overlapping, but the error is a bit obtuse
at the moment.

### Lithophanes

Multi-color lithophanes can be generated in the app with the Rear-lit mode in
the Settings panel. These tend to have better contrast and will usually free up
a toolhead slot for an additional color since black isn't needed, so you'll get
improved color reproduction.

To use:
1. Set Mode to Rear-lit
2. Set the holder opening dimensions. This is the size of the rectangular
   lithophane that comes off the printer, and should approximately match the LED
   panels you're using. The 144.5x96.5mm default matches some common kits
   available on Amazon.
3. Set other options as desired. They're mostly self-explanatory, but you can
   hover your cursor over the entries for descriptive tooltips if desired.

On picking filaments: automatic suggestions don't yet work properly for rear-lit
mode. You can start with one, but:
- Make sure you pick a white filament (I like Polymaker's Matte Cotton White)
  for the base.
- The 3 other filaments can be used for colors and mixing. You don't need black,
  as noted above, since dark colors can be created via depth.

There are various downsides and unsupported features:
- They tend to be taller, and thus take longer to print, and require more
  toolchanges.
- They require an LED panel that must be powered on to view the lithophane; they
  don't look particularly good unlit, and it can be hard to tell what the image
  is even meant to be without power.
- They require a dedicated lithophane frame designed for use with your
  particular LED panel. The frame needs to ensure the LEDs and printed
  lithophane have sufficient distance for the light to adequately diffuse,
  otherwise you'll be able to see spots for the LEDs.
- Cutouts and subject masks aren't supported.
- Levels and per-level filament sets (with manual swaps) aren't supported.
- Depth, subject, and shading maps are unused.
- It does not support more filaments you have toolheads (i.e. manual swaps). If
  you configure more toolheads than your printer actually has, it will not
  insert pauses for you.

Some features aren't yet supported but will be:
- Filament suggestions are still ranked for reflective prints, so some manual 
  selection is still needed.

## Features

- Works on arbitrary photos and doesn't require special preparation.
- Automatically suggests the best filaments from your library.
- Can generate a depth map using [Depth Anything V2](https://github.com/DepthAnything/Depth-Anything-V2)
  and use the result to add texture to the image.
- Can automatically generate cutouts with [BiRefNet Lite](https://github.com/zhengpeng7/birefnet)
  (automatic, high quality) or [MobileSAM](https://github.com/chaoningzhang/mobilesam)
  (runs in the browser, supports user-specified include/exclude points).
- Can add holes or tabs to the resulting mesh so the result can be used on a
  keychain or as a hanging ornament.
- Runs entirely locally, so your images are never shared.
- Can import filament libraries from your local HueForge library.
- Supports Biqu's TD1s filament sensor to easily import colors and TD values
  into your filament library, including over WebSerial in the browser.

## Roadmap

See [`TODO.md`](./TODO.md) for a large list of open items.

## LLM use disclosure

All the code was written using Claude, primarily Fable 5.2 for planning and core
implementation. You can see the planning documents I used in the
[`docs/` folder](./docs/).

## License

Copyright 2026 Tim Buckley. Licensed under either of the
[MIT license](./LICENSE-MIT) or the [Apache License 2.0](./LICENSE-APACHE), at
your option.
