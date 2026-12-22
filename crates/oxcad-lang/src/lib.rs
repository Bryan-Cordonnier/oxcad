//! The `.part` language.
//!
//! text -> [`parse`] -> lossless tree -> [`load`] -> [`Part`]. The tree keeps every byte, so printing it gives the
//! text back, and an edit ([`set_value`]) replaces one value without touching the rest.

mod edit;
mod files;
mod lower;
mod lower_sketch;
mod parser;
mod syntax;

pub use edit::set_value;
pub use files::files_beside;
pub use parser::{Parse, parse};
pub use syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use oxcad_model::{Diagnostic, Part};

/// Reads a part, or lists everything that is wrong with it. `use` needs [`load_with`].
pub fn load(text: &str) -> Result<Part, Vec<Diagnostic>> {
    load_with(text, &|_| Err("the folder of this part is not known".into()))
}

/// [`load`] for a part that uses others: `read` returns the text of a file, or why it cannot. The path it gets is
/// always a `.part` file, relative to the folder of the part and inside of it; on a disk, use [`files_beside`].
pub fn load_with(text: &str, read: &dyn Fn(&str) -> Result<String, String>) -> Result<Part, Vec<Diagnostic>> {
    let parse = parse(text);
    if !parse.errors.is_empty() {
        return Err(parse.errors);
    }
    lower::lower(&parse.root, &mut files::Files::new(read)).map(|(part, _)| part)
}
