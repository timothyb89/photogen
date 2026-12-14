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
