//! Color prediction and print planning for multi-filament photo prints.
//!
//! The crate does no file or network I/O and builds for `wasm32` with the
//! `parallel` feature disabled.

pub mod backlit;
pub mod backlit_capture;
pub mod calibration;
pub mod capture;
pub mod color;
pub mod cutout;
pub mod export;
pub mod filament;
pub mod frame;
pub mod job;
pub mod levels;
pub mod optics;
mod par;
pub mod plan;
pub mod printer;
pub mod proof;
pub mod raster;
pub mod rearlit;
pub mod rearlit_job;
pub mod recipe;
pub mod relief;
pub mod segment;
pub mod shade;
pub mod suggest;
pub mod swaps;
pub mod texture;
pub mod validation;
pub mod watch;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid color {0:?}, expected #rrggbb")]
    InvalidColor(String),
    #[error("invalid filament library: {0}")]
    InvalidLibrary(String),
    #[error("no filament matches {0:?}")]
    FilamentNotFound(String),
    #[error("{query:?} matches several filaments: {}", matches.join(", "))]
    FilamentAmbiguous { query: String, matches: Vec<String> },
    #[error("{0}")]
    InvalidStack(String),
    #[error("{0}")]
    InvalidPrint(String),
    #[error("cannot read the chart from the photo: {0}")]
    InvalidCapture(String),
    #[error("writing 3MF failed: {0}")]
    Export(String),
    #[error("planning was stopped")]
    Stopped,
}
