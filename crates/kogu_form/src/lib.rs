//! The fields of a tool in the window.
//!
//! [`Form`] owns the values and the editors. [`Options`] and [`Inputs`] draw its two
//! halves, so the page decides their places.
#![allow(
    missing_docs,
    missing_debug_implementations,
    reason = "the library exists only for the app and its tests"
)]

mod form;
mod inputs;
mod options;

pub use form::{Form, FormEvent};
pub use inputs::{Arrangement, Inputs};
pub use options::Options;
