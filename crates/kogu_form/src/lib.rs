//! The fields of a tool in the window.
//!
//! [`Form`] owns the values and the editors. [`Options`] and [`Inputs`] draw its two
//! halves, so the page decides their places.
#![allow(
    missing_docs,
    missing_debug_implementations,
    reason = "the library exists only for the app and its tests"
)]

mod choice;
mod control;
mod files;
mod form;
mod frame;
mod inputs;
mod line;
mod number;
mod options;
mod pairs;
mod paths;
mod problem;
mod suggest;
mod text;

pub use form::{Form, FormEvent};
pub use inputs::{Arrangement, INPUTS_CONTEXT, Inputs};
pub use options::Options;
