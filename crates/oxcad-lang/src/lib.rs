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

/// Reads a part, or lists everything that is wrong with it. `use` needs [`load_with`].
pub fn load(text: &str) -> Result<Part, Vec<Diagnostic>> {
    load_from(text, None)
}

/// [`load`] for a part that uses the parameters of others: `read` returns the text of the file named by a `use`, or
/// why it cannot.
pub fn load_with(text: &str, read: &dyn Fn(&str) -> Result<String, String>) -> Result<Part, Vec<Diagnostic>> {
    load_from(text, Some(read))
}

fn load_from(text: &str, read: Option<lower::Read>) -> Result<Part, Vec<Diagnostic>> {
    let parse = parse(text);
    if parse.errors.is_empty() { lower::lower(&parse.root, read) } else { Err(parse.errors) }
}
