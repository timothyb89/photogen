# One command for each thing the project builds and checks. `just` lists them.
# Each line is a plain command, so the same recipes run under sh on Linux
# and macOS and under PowerShell on Windows; where the two differ there is
# a recipe for each.

set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# The version of wasm-bindgen in Cargo.lock; the tool that writes the
# page's script must match it exactly.
wasm_bindgen := "0.2.130"
web_out := "out/web"

# List the recipes.
default:
    @just --list

# Everything that must pass before work is called finished.
check: test clippy check-browser

# Unit and end-to-end tests.
test:
    cargo test --release

# Lints, with warnings as failures.
clippy:
    cargo clippy --all-targets -- -D warnings

# The crates that must build for the browser, each without its desktop-only parts.
check-browser:
    cargo check -p photogen-core --target wasm32-unknown-unknown --no-default-features
    cargo check -p photogen-models --target wasm32-unknown-unknown --no-default-features
    cargo check -p photogen-td1s --target wasm32-unknown-unknown --no-default-features
    cargo check -p photogen-app --target wasm32-unknown-unknown
    cargo check -p photogen-model-worker --features run --target wasm32-unknown-unknown

# Run the desktop app.
app *args:
    cargo run --release -p photogen-app -- {{ args }}

# Run the command-line tool, e.g. `just cli simulate photo.jpg --filaments "a,b,c,d"`.
cli *args:
    cargo run --release -p photogen-cli -- {{ args }}

# Once per machine: what packaging the desktop app needs. The packager fetches
# the rest (NSIS on Windows, linuxdeploy on Linux) the first time it runs.
package-tools:
    cargo install cargo-packager --version 0.11.8 --locked
    cargo install cargo-about --version 0.9.3 --locked --features cli

# The desktop app's installer, into out/package. Built in a folder of its own
# with the C runtime inside the program, since a Windows machine need not
# have it installed.
[windows]
package: (_notices "x86_64-pc-windows-msvc")
    cargo build --release --locked -p photogen-app --bin photogen-app --target-dir target/package --config "target.x86_64-pc-windows-msvc.rustflags=['-C','target-feature=+crt-static']"
    cargo packager --release -p photogen-app --formats nsis

# The desktop app's packages, into out/package: a .deb, and an AppImage for
# everything else. They run on systems with a C library as new as this one's.
[linux]
package: (_notices "x86_64-unknown-linux-gnu") _apprun
    cargo build --release --locked -p photogen-app --bin photogen-app --target-dir target/package
    cargo packager --release -p photogen-app --formats deb,appimage

# The AppImage's launcher, put where the packager keeps its tools before it
# fetches the file itself: 0.11.8 saves it without leave for everyone to run
# it, which the tool that seals the AppImage refuses. Fixed after 0.11.8
# (cargo-packager issue 492); drop this when `package-tools` moves past it.
[linux]
_apprun:
    curl --fail --silent --show-error --location --create-dirs --output "${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage/AppRun-x86_64" https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64
    chmod 755 "${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage/AppRun-x86_64"

# The licences of everything built into the app, shipped beside it. Fails on
# a licence that crates/photogen-app/about.toml does not accept.
_notices target: _package-folder
    cargo about generate --fail --locked --manifest-path crates/photogen-app/Cargo.toml --target {{ target }} --output-file out/package/THIRD-PARTY-NOTICES.html crates/photogen-app/about.hbs

[unix]
_package-folder:
    mkdir -p out/package

[windows]
_package-folder:
    New-Item -ItemType Directory -Force out/package | Out-Null

# The nightly toolchain the models' threaded program is built with, pinned
# to a day so that the build is the same tomorrow. Only that program needs
# it: rebuilding the standard library with atomics is not possible on
# stable. Everything else, `just check` included, stays on the release
# named in rust-toolchain.toml.
models_nightly := "nightly-2026-08-31"

# Once per machine: what building the browser page needs.
web-tools:
    rustup target add wasm32-unknown-unknown
    rustup toolchain install {{ models_nightly }} --profile minimal --component rust-src
    cargo install wasm-bindgen-cli --version {{ wasm_bindgen }} --locked

# Build the browser page into out/web, ready for any static host.
web: && _web-files
    cargo build --release -p photogen-app --target wasm32-unknown-unknown
    wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir {{ web_out }} target/wasm32-unknown-unknown/release/photogen-app.wasm
    wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir {{ web_out }} target/wasm32-unknown-unknown/release/photogen-worker.wasm
    just web-models
    just web-models-threads

# The image models' worker program on one thread, loaded only when a model
# is asked for, and used where the page is not cross-origin isolated. Built
# with WebAssembly's SIMD (in every current browser), which runs the models
# about three times as fast, in a folder of its own so that the page's
# program is not rebuilt with it.
web-models:
    cargo build --release -p photogen-model-worker --features run --target wasm32-unknown-unknown --target-dir target/models --config "target.wasm32-unknown-unknown.rustflags=['-C','target-feature=+simd128']"
    wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir {{ web_out }} target/models/wasm32-unknown-unknown/release/photogen-model-worker.wasm

# The same program on a pool of threads, used where the page is
# cross-origin isolated: the pinned nightly, the standard library rebuilt
# with atomics and bulk memory, SIMD, and the linker told to share its
# memory between the workers, import it, and export what each thread needs
# to set up its own thread-local storage.
web-models-threads:
    cargo +{{ models_nightly }} build --release -p photogen-model-worker --features threads --target wasm32-unknown-unknown --target-dir target/models-threads -Z build-std=panic_abort,std --config "target.wasm32-unknown-unknown.rustflags=['-C','target-feature=+atomics,+bulk-memory,+simd128','-C','link-arg=--shared-memory','-C','link-arg=--max-memory=4294967296','-C','link-arg=--import-memory','-C','link-arg=--export=__wasm_init_tls','-C','link-arg=--export=__tls_size','-C','link-arg=--export=__tls_align','-C','link-arg=--export=__tls_base']"
    wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-name photogen-model-worker-threads --out-dir {{ web_out }} target/models-threads/wasm32-unknown-unknown/release/photogen-model-worker.wasm

# The page's own files: `_headers` has the host (Cloudflare Pages) serve the
# page cross-origin isolated, which the models' threads need.
[unix]
_web-files:
    cp crates/photogen-app/web/index.html crates/photogen-app/web/worker.js crates/photogen-app/web/_headers crates/photogen-model-worker/web/models.js {{ web_out }}/

[windows]
_web-files:
    Copy-Item crates/photogen-app/web/index.html, crates/photogen-app/web/worker.js, crates/photogen-app/web/_headers, crates/photogen-model-worker/web/models.js {{ web_out }}/

# Serve the built page at http://127.0.0.1:8765 to try it, with the headers
# `_headers` gives the host, so that the models run on threads here too.
serve:
    uv run --no-project python tools/serve.py {{ web_out }} 8765
