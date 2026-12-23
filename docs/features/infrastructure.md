# Project infrastructure

The repository, its checks, its license and its documentation.

**Status:** code, tests and docs are committed (from 2026-12-08); one
command runs each build and check (`just`), on one Rust release named in
`rust-toolchain.toml`; the workflow that publishes the browser page to
Cloudflare Pages works for a push to master, which lands in the preview
environment, and its tag to production has not been reported run; the
checks workflow ran once and failed on a lint this machine's older Rust
did not have, which is fixed and has not been run there again; the desktop
app is packaged for Windows and Linux by one command, and a workflow, not run
yet, attaches the packages to a GitHub release; the license files are in
place.

## What exists

- A Cargo workspace (edition 2024) with `photogen-core`, `photogen-io`,
  `photogen-models`, `photogen-model-worker` (the image models' worker
  program for the browser page, and what it says to the page),
  `photogen-td1s`, `photogen-cli` and `photogen-app`.
- Tests: 253 unit tests in the core, 171 in the app and 7 of its shared
  components on a page of their own, 27 in the models crate,
  4 in the model worker crate, 23 in the file crate, 9 in the meter crate,
  3 in the command line, fourteen end-to-end tests that run the real binary
  on simulated photos of charts and prints, on pictures with masks and on
  a replayed meter, and two that start the desktop app's program: 514 in all, 33 more ignored that need files on this
  machine (2026-12-23). All pass; clippy is clean; the
  core builds for `wasm32-unknown-unknown` without default features, and
  so do `photogen-models` (with or without its `run` feature, which
  brings tract) and `photogen-td1s` (its parsing, without its `serial`
  feature). The model worker's program is built for the browser twice:
  by `just web-models` on the pinned release with WebAssembly SIMD (`+simd128`, about
  three times as fast for the models; every current browser has it), and
  by `just web-models-threads` on a pool of threads.
- **Two toolchains, both pinned.** Everything is built and checked on the
  Rust release named in `rust-toolchain.toml` (1.100.1, with clippy and
  the browser target), here and in both workflows, which install it with
  `rustup toolchain install`. The lints are errors, so a release that adds
  a lint would otherwise fail a push that touched nothing it flags; that
  happened on the first run of the checks workflow (2026-12-11), when this
  machine was on 1.98 and GitHub on 1.100. Raising the release is done on
  purpose: change the version, run `just check`, fix what it finds. The
  one exception is the models' threaded program, which needs the
  standard library rebuilt with atomics and bulk memory (`-Z build-std`),
  so a nightly: pinned to `nightly-2026-08-31` (rustc 1.100.0-nightly of
  2026-08-30) in the `justfile`, installed with `rust-src` by `just
  web-tools`. Its other flags: SIMD, and the linker told to share and
  import the program's memory (at most 4 GB) and to export the symbols
  each thread sets up its own storage with. It brings
  `wasm-bindgen-rayon` 1.3.0 (Apache-2.0, built with its `no-bundler`
  feature, so that its helper workers load the program by its own address
  and the generated files need no patching), `crossbeam-channel` 0.5.17
  and `wasm_sync` 0.1.2 (both MIT OR Apache-2.0), only in that program.
- **`_headers`** (`crates/photogen-app/web/_headers`), copied into
  `out/web/` by `just web`, has Cloudflare Pages serve every address with
  `Cross-Origin-Opener-Policy: same-origin` and
  `Cross-Origin-Embedder-Policy: require-corp`, which make the page
  cross-origin isolated, as the threads need. `just serve` runs
  `tools/serve.py` (Python through `uv`), which sends what `_headers`
  says. `require-corp` was kept rather than `credentialless`: the only
  cross-origin request the page makes, a model file from Hugging Face,
  is a CORS request that Hugging Face answers, and it went through.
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
  for `photogen depth`, `photogen mask` and `photogen object`. A fifth,
  `tools/serve.py`, serves the built page with its headers.
- A `justfile`: `just check` (tests, clippy with warnings as failures, and
  the five builds for the browser, the model worker's program among them),
  `just app`, `just cli`, `just web-tools`, `just web` (the page, its
  workers and `_headers` into `out/web/`), `just web-models` and `just
  web-models-threads` (the model worker's two programs alone) and `just
  serve`. Its recipes are plain commands, run by PowerShell on
  Windows and sh elsewhere. `just check` and `just web` were run on this
  Windows machine with the model worker (2026-12-11); on Linux `just web-tools` and
  `just web` ran in the publishing workflow that day, by the user's report,
  and `just check` has not been run there.
- Two GitHub workflows, written from the actions' documentation.
  `ci.yml` runs `just check` on Windows for every push and pull request.
  `publish.yml` builds the page on Linux with `just web-tools` (which
  installs the pinned nightly) and `just web` and uploads `out/web` to
  Cloudflare Pages with `cloudflare/wrangler-action`. It needs two secrets
  (`CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`) and a variable
  (`CLOUDFLARE_PAGES_PROJECT`).
- Where a published page lands. A Pages project has two environments,
  production and preview, and no way to promote an upload from one to the
  other. An upload is labelled with a branch name: the project's production
  branch means production (`<project>.pages.dev` and the project's own
  domains), any other name means preview, at `<name>.<project>.pages.dev`
  and at an address of its own for that one upload. So `publish.yml` never
  uses the name of the branch it built from. It asks Cloudflare for the
  project's production branch and labels the upload with that for a push of
  a `v*` tag, and with `preview` for a push to master, so the latest master
  is always at `preview.<project>.pages.dev`. Run by hand it asks which. It
  stops before building if Cloudflare names no production branch, or names
  one called `preview`. The project's production branch needs no setting:
  whatever it is, only a tag is published under it.
- A preview under a domain of the user's own is Cloudflare's "custom
  domain on a branch": add the domain to the project in the dashboard, then
  point its CNAME record at `preview.<project>.pages.dev`. Cloudflare's
  page says it works only with a proxied record in Cloudflare's own DNS;
  otherwise the domain shows production. Not set up or tried.
- This documentation, with upkeep rules in [../../AGENTS.md](../../AGENTS.md).

### Packages of the desktop app

`just package` builds the app and packages it into `out/package/`, once
`just package-tools` has installed cargo-packager 0.11.8 and cargo-about
0.9.3: on Windows an installer (`photogen-app_<version>_x64-setup.exe`,
made with NSIS), on Linux a `.deb` and an AppImage. The settings are in
`crates/photogen-app/Cargo.toml` under `package.metadata.packager`, and the
version is the workspace's. dist (formerly cargo-dist) was looked at and
makes no `.deb` or AppImage.

- **Windows.** Installed for the user alone, so no administrator is asked
  for, in `%LOCALAPPDATA%\photogen`. The models' folder is within it; the
  uninstaller removes only what it installed, so the models stay, as do the
  library and settings in `%APPDATA%\photogen`. The packaged program has the
  C runtime inside it, since the ordinary build needs `VCRUNTIME140.dll`,
  which not every machine has. It is marked as a program with a window, so
  that no terminal opens beside it; it still prints to the terminal it is
  started from, and an error that stops it from starting is shown in a
  message box when there is no terminal.
- **Linux.** The program needs a C library as new as the system it is built
  on: 2.39 on Ubuntu 24.04. The `.deb` names the libraries the program is
  linked with and those it opens as it runs. The AppImage carries OpenSSL
  and takes the rest from the system.
- **Notices.** `THIRD-PARTY-NOTICES.html`, made by cargo-about and installed
  with the app, lists every crate built into it with its licence and a link
  to its source, the MPL-2.0 one (`serialport`) among them, and credits
  Polymaker. `crates/photogen-app/about.toml` lists the licences accepted;
  a crate under any other stops the packaging.
- **Icon.** `crates/photogen-app/assets/icon.svg`, a stack of translucent
  layers, with PNG and ICO copies made from it: the agent's drawing, for the
  user to keep or replace. The packages' identifier is
  `industries.cursed.photogen`, accepted by the user.
- **A way round a fault in cargo-packager 0.11.8:** it saves the AppImage's
  launcher without leave for everyone to run it, which the current
  appimagetool refuses. `just package` puts the file in place first with
  the right mode. It is fixed upstream after 0.11.8 (their issue 492).
- **Releasing.** `.github/workflows/release.yml` runs `just package` on
  Windows and on Ubuntu 24.04 when a `v*` tag is pushed, installs and starts
  what it made, and attaches the packages to the tag's GitHub release, which
  it makes if there is none. It stops at once if the tag is not the version
  in `Cargo.toml`, so raise that first. Run by hand it builds and tries the
  packages and keeps them with the run, releasing nothing. The same tag
  publishes the browser page to production.

Known limits: nothing is signed, so Windows warns about the installer the
first time it is run; there is no macOS package, which would want a
developer account to be signed; the packages are for x86-64 only.

## Decisions waiting on the user

- **The test images.** `test-images/` holds 36 MB of CC BY-SA photos. They
  are not committed; `IMAGES.md`, which lists their sources, is.
- **What to track.** `calibration.json`, the user's measurement data at the
  repository root, is committed so that the documented commands run, and
  built into the tool. Chart photos live in `out/`, which is ignored.
- **A maker's data in the repository.** Polymaker's published colors and
  TDs ship inside the tool, by the user's decision of 2026-12-11, as
  `crates/photogen-io/data/polymaker.json`, with `polymaker.md` beside it
  saying what it is, whose figures they are, the sheet it came from and
  when it was converted. The desktop app's notices credit Polymaker for
  them.
- **Raw decoding in Rust.** The known Rust raw decoders are LGPL (not
  verified). The user accepts LGPL and MPL-2.0 dependencies
  ([roadmap](../roadmap.md)); an LGPL one stays behind an optional feature
  of a front end. Builds that include either need a notices file naming
  them; the desktop app's packages have one.

## Tasks

- [x] Workspace, tests, lint and browser-target check
- [x] Design docs, task tracking and agent instructions
- [x] First commit (2026-12-08); work is committed as it is finished
- [x] License files (`LICENSE-MIT`, `LICENSE-APACHE`), shipped with the desktop packages too
- [x] A notices file naming the MPL and LGPL code a build includes, shipped with the desktop app's packages
- [ ] A notices file shipped with the browser page
- [x] The desktop app packaged by one command: an installer for Windows, a `.deb` and an AppImage for Linux
- [ ] The packages attached to a GitHub release by a workflow, when a `v*` tag is pushed (written: `.github/workflows/release.yml`; not run)
- [x] The Windows installer run, and the app started from the Start menu (by the user, 2026-12-20)
- [ ] The app removed again by its uninstaller, and the `.deb` installed (the release workflow does both)
- [ ] Continuous integration running tests, clippy and the browser-target check (`.github/workflows/ci.yml` ran 2026-12-11 and failed on a newer release's lint; fixed, not run there since)
- [x] One Rust release for every build and check, here and in the workflows (`rust-toolchain.toml`)
- [x] One command for each build (desktop, browser page), in place of the documented shell lines
- [x] The browser page built on Linux and uploaded to Cloudflare Pages by a workflow (ran 2026-12-11, by the user's report; the upload landed in preview)
- [x] A remote on GitHub, with the Cloudflare token, account and project name the publishing workflow needs
- [x] A push to master published to the preview environment (worked 2026-12-11, by the user's report, with a domain of their own showing it)
- [ ] A `v*` tag published to production (written: `.github/workflows/publish.yml`; not reported run)
