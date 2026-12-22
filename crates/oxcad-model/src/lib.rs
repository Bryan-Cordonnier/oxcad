//! Types shared by every Oxcad crate. No parsing, no kernel, no I/O here.

mod diagnostic;
mod document;
mod geometry;

pub use diagnostic::{Diagnostic, Span};
pub use document::*;
pub use geometry::*;
