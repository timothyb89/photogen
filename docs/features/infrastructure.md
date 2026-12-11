# Project infrastructure

The repository, its checks, its license and its documentation.

**Status:** code, tests and docs are committed (from 2026-12-08); one
command runs each build and check (`just`); workflows that run the checks
and publish the browser page to Cloudflare Pages are written and have
never run, since there is no remote; there is no license file.

## What exists

- A Cargo workspace (edition 2024) with `photogen-core`, `photogen-io`,
  `photogen-models`, `photogen-model-worker` (the image models' worker
  program for the browser page, and what it says to the page),
  `photogen-td1s`, `photogen-cli` and `photogen-app`.
- Tests: 179 unit tests in the core, 92 in the app, 26 in the models crate,
  3 in the model worker crate, 11 in the file crate, 9 in the meter crate,
  1 in the command line and nine end-to-end tests that run the real binary
  on simulated photos of charts and prints, on pictures with masks and on
  a replayed meter: 330 in all (2026-12-11). All pass; clippy is clean; the
  core builds for `wasm32-unknown-unknown` without default features, and
  so do `photogen-models` (with or without its `run` feature, which
  brings tract) and `photogen-td1s` (its parsing, without its `serial`
  feature). The model worker's program is built for the browser by `just
  web-models`, with WebAssembly SIMD (`+simd128`, about three times as
  fast for the models; every current browser has it).
- One dependency is outside MIT, Apache-2.0 and BSD: `serialport` 4.10.1
  (MPL-2.0), for the TD1S, accepted by the user. It is used without its
  `libudev` feature, so Linux needs no system package. It brings
  `unescaper` on Linux, which is MIT OR GPL-3.0-only and so usable as MIT. The app builds for the browser
  (`cargo check -p photogen-app --target wasm32-unknown-unknown`, in
  AGENTS.md's checks); the page itself is built with `wasm-bindgen-cli`
  0.2.130, installed with `cargo install`, as
  [ui.md](ui.md) says. The page was checked in headless Chrome, driven
  through its debugging port by a throwaway PowerShell script, not kept. Five more tests run the real models and are
  ignored unless asked for (`cargo test --release -p photogen-models --
  --ignored`), since they need the model files; so are the app's
  screenshot tests, one of which also makes both maps for the frog and one
  picks the frog by clicking it, and its tests of keeping the subject and
  click models loaded (`--test models`).
- Four Python helpers run with `uv` (`tools/develop_raw.py`,
  `tools/depth_map.py`, `tools/subject_mask.py`, `tools/object_mask.py`),
  which declare their own dependencies. The last three are the reference
  for `photogen depth`, `photogen mask` and `photogen object`.
- A `justfile`: `just check` (tests, clippy with warnings as failures, and
  the five builds for the browser, the model worker's program among them),
  `just app`, `just cli`, `just web-tools`, `just web` (the page and both
  workers into `out/web/`), `just web-models` (the model worker alone) and
  `just serve`. Its recipes are plain commands, run by PowerShell on
  Windows and sh elsewhere. `just check` and `just web` were run on this
  Windows machine with the model worker (2026-12-11); the sh side has not
  been run.
- Two GitHub workflows, written from the actions' documentation and never
  run: `ci.yml` runs `just check` on Windows for every push and pull
  request; `publish.yml` builds the page on Linux with `just web` and
  uploads `out/web` to Cloudflare Pages with `cloudflare/wrangler-action`
  when master changes. The second needs two secrets
  (`CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`) and a variable
  (`CLOUDFLARE_PAGES_PROJECT`), and the Pages project's production branch
  set to `master`.
- This documentation, with upkeep rules in [../../AGENTS.md](../../AGENTS.md).

## Decisions waiting on the user

- **The test images.** `test-images/` holds 36 MB of CC BY-SA photos. They
  are not committed; `IMAGES.md`, which lists their sources, is.
- **License files.** The manifest says MIT OR Apache-2.0; the files need a
  copyright holder.
- **What to track.** `calibration.json`, the user's measurement data at the
  repository root, is committed so that the documented commands run, and
  built into the tool. Chart photos live in `out/`, which is ignored.
- **A maker's data in the repository.** Polymaker's published colors and
  TDs ship inside the tool, by the user's decision of 2026-12-11, as
  `crates/photogen-io/data/polymaker.json`, with `polymaker.md` beside it
  saying what it is, whose figures they are, the sheet it came from and
  when it was converted. A notices file, when there is one, should credit
  Polymaker for them.
- **Raw decoding in Rust.** The known Rust raw decoders are LGPL (not
  verified). The user accepts LGPL and MPL-2.0 dependencies
  ([roadmap](../roadmap.md)); an LGPL one stays behind an optional feature
  of a front end. Builds that include either need a notices file naming
  them, which does not exist yet.

## Tasks

- [x] Workspace, tests, lint and browser-target check
- [x] Design docs, task tracking and agent instructions
- [x] First commit (2026-12-08); work is committed as it is finished
- [ ] License files
- [ ] A notices file naming the MPL and LGPL code a build includes, shipped with the app and the browser page
- [ ] Continuous integration running tests, clippy and the browser-target check (written: `.github/workflows/ci.yml`; not yet run)
- [x] One command for each build (desktop, browser page), in place of the documented shell lines
- [ ] The browser page built and published to Cloudflare Pages by a workflow (written: `.github/workflows/publish.yml`; not yet run)
- [ ] A remote on GitHub, with the Cloudflare token, account and project name the publishing workflow needs
