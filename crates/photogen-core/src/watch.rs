//! Following a planning run from outside: which part it has reached, and a
//! way to stop it. A front end shows the stage while it waits, and stops a
//! run whose settings have changed under it.

use serde::{Deserialize, Serialize};

use crate::Error;

/// The parts of a planning run, in the order a run reaches them. A flat
/// print has no regions or heights to settle and a relief has no stacks to
/// choose, so no run passes through them all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Cropping the image and bringing it to the print's size.
    Sizing,
    /// Working out what the filaments can print: a flat print's palette of
    /// stacks, or a relief's ramps.
    Colors,
    /// Relief: dividing the image between the ramps.
    Regions,
    /// Flat: choosing a stack for every pixel and smoothing the choice.
    Stacks,
    /// Relief: choosing every pixel's height.
    Heights,
    /// Absorbing regions and levelling bumps too small to print well.
    Tidying,
    /// Raising the base under the colors by the depth map.
    Texture,
    /// Cutting the print to its subject's outline and building the border
    /// around it.
    Cutting,
    /// Predicting the print's colors and counting what it costs to print.
    Measuring,
}

/// Told each stage as a run reaches it, and possibly again within a long
/// one. Answers whether the run should go on; once it answers no, the run
/// ends with [`Error::Stopped`].
pub type Watch<'a> = &'a dyn Fn(Stage) -> bool;

/// A watch that lets every run finish.
pub fn unwatched(_: Stage) -> bool {
    true
}

/// Reports that a run has reached `stage`, and ends it if it is to stop.
pub(crate) fn reached(watch: Watch, stage: Stage) -> Result<(), Error> {
    if watch(stage) { Ok(()) } else { Err(Error::Stopped) }
}
