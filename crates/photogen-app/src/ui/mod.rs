//! The parts every panel of the screen is built from, and the one place
//! their look is set.
//!
//! A panel does not choose sizes, colors or spacing: it asks for a
//! [`panel::header`] over a [`panel::body`], folds groups of settings into
//! [`section::Section`]s, and lays each setting out as a [`prop`] row, a
//! label in one shared column and a control filling the rest. So every
//! label and control on the screen starts at the same place and is the
//! same height, and a change of look is made here once.
//!
//! | Need | Use |
//! |---|---|
//! | Sizes, colors, text styles | [`theme`] |
//! | A panel with a heading that stays while its contents scroll | [`panel::header`], [`panel::body`] |
//! | Tabs over a panel | [`segmented::tabs`] |
//! | A folding group of settings | [`section::Section`] |
//! | One setting: label and control | [`prop::row`], [`prop::number`], [`prop::number_auto`], [`prop::toggle`], [`prop::choice`] |
//! | A number: drag, or click to type | [`number::NumberField`] |
//! | Two to five exclusive choices | [`segmented::segmented`] |
//! | A file's name and what can be done with it | [`file::row`] |
//! | A note, a warning or an error | [`notice`] |
//! | Two panes with a divider to drag | [`split`] |
//! | A floating window | [`window`] |
//! | A list with column headings that stay put | [`table`] |
//! | Buttons | [`button`] |

pub mod button;
pub mod file;
pub mod icon;
pub mod notice;
pub mod number;
pub mod panel;
pub mod prop;
pub mod section;
pub mod segmented;
pub mod split;
pub mod table;
pub mod theme;
pub mod window;

pub use notice::{Kind, notice};
pub use number::NumberField;
pub use section::Section;
