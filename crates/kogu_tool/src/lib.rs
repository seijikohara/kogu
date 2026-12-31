//! The interface between the tools of Kogu and its window.
//!
//! A tool describes its input with [`Field`]s, and answers with a [`Report`] or a
//! [`Problem`]. The window draws all of them. A tool therefore contains no code for the
//! window, and its tests need no window.
//!
//! - [`Tool::fields`] returns the fields for the present values, so a field can appear
//!   after a choice.
//! - [`Tool::run`] works on a background thread. The window cancels it through the
//!   [`Control`] after the next change of the input.
//! - [`Tool::recognize`] tells the start page what a pasted text or a dropped file is.
//! - [`Tool::start`] opens a connection that reports [`Event`]s until the user stops it.
//!
//! The texts of a tool are English sentences for the user. The input can be secret, so a
//! tool never writes it to a log or to the disk.

mod clip;
mod control;
mod field;
pub mod format;
mod info;
mod input;
mod language;
pub mod place;
mod problem;
mod report;
mod session;
mod start;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod tool;

pub use clip::{Clip, Clipping, Confidence, Recognition};
pub use control::{Control, Progress};
pub use field::{Choice, Field, Kind, Wants};
pub use info::{Group, Info};
pub use input::{Content, Input, Pair, Value};
pub use language::Language;
pub use problem::Problem;
pub use report::{
    Bytes, Cell, Column, Diff, DiffLine, DiffRow, Download, Fact, Facts, FileEntry, FileGroup,
    Files, Mark, Marks, Meter, Note, Part, Picture, Report, Table, Text, Tone, Tree, TreeNode,
};
pub use session::{Direction, Event, EventSink, Session};
pub use start::{Start, is_cloud_only};
pub use tool::{Tool, Trigger};
