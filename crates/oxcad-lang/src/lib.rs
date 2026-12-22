//! The `.part` language.
//!
//! text -> [`parse`] -> lossless tree -> [`load`] -> [`Part`]. The tree keeps every byte, so printing it gives the
//! text back, and an edit ([`set_value`]) replaces one value without touching the rest.

mod edit;
mod lower;
mod lower_sketch;
mod parser;
mod syntax;

pub use edit::set_value;
pub use parser::{Parse, parse};
pub use syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use oxcad_model::{Diagnostic, Part};

/// Reads a part, or lists everything that is wrong with it.
pub fn load(text: &str) -> Result<Part, Vec<Diagnostic>> {
    let parse = parse(text);
    if parse.errors.is_empty() { lower::lower(&parse.root) } else { Err(parse.errors) }
}
