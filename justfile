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

# Once per machine: what building the browser page needs.
web-tools:
    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version {{ wasm_bindgen }} --locked

# Build the browser page into out/web, ready for any static host.
web: && _web-files
    cargo build --release -p photogen-app --target wasm32-unknown-unknown
    wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir {{ web_out }} target/wasm32-unknown-unknown/release/photogen-app.wasm
    wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir {{ web_out }} target/wasm32-unknown-unknown/release/photogen-worker.wasm
    just web-models

# The image models' worker program, loaded only when a model is asked for.
# Built with WebAssembly's SIMD (in every current browser), which runs the
# models about three times as fast, in a folder of its own so that the
# page's program is not rebuilt with it.
web-models:
    cargo build --release -p photogen-model-worker --features run --target wasm32-unknown-unknown --target-dir target/models --config "target.wasm32-unknown-unknown.rustflags=['-C','target-feature=+simd128']"
    wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir {{ web_out }} target/models/wasm32-unknown-unknown/release/photogen-model-worker.wasm

[unix]
_web-files:
    cp crates/photogen-app/web/index.html crates/photogen-app/web/worker.js crates/photogen-model-worker/web/models.js {{ web_out }}/

[windows]
_web-files:
    Copy-Item crates/photogen-app/web/index.html, crates/photogen-app/web/worker.js, crates/photogen-model-worker/web/models.js {{ web_out }}/

# Serve the built page at http://127.0.0.1:8765 to try it.
serve:
    uv run --no-project python -m http.server 8765 --bind 127.0.0.1 --directory {{ web_out }}
