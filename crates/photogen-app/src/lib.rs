//! photogen's planning screen: pick an image and filaments, move the
//! controls, see the predicted print beside the source, export it for the
//! slicer.
//!
//! Everything that touches the operating system (files, dialogs, threads)
//! is in [`native`], behind the [`host::Host`] interface; the rest builds
//! for any target.

pub mod app;
pub mod choice;
pub mod crop;
pub mod crossing;
pub mod host;
pub mod library;
pub mod maps;
pub mod pick;
pub mod pictures;
pub mod report;
pub mod schedule;
pub mod solid;
pub mod suggestions;
pub mod ui;
pub mod view;

#[cfg(not(target_arch = "wasm32"))]
pub mod native;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(target_arch = "wasm32")]
pub mod web_worker;
