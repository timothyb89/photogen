//! photogen's image models in a browser: a worker of their own beside the
//! planning page, so that the page stays live while a model runs and the
//! models' runtime (tract, about 16 MB of program) is loaded only by
//! someone who asks for a model.
//!
//! The page reads the worker's [`crossing::Reply`]s with this crate built
//! without its `run` feature. The worker's program (`src/main.rs`, with
//! `run`) is loaded by `web/models.js`, which fetches, checks and keeps the
//! model files and hands their bytes to [`web`]'s functions.

pub mod crossing;
#[cfg(any(feature = "run", test))]
pub mod work;
#[cfg(all(feature = "run", target_arch = "wasm32"))]
pub mod web;
