//! Changes to the text of a part, each from a text to a new text: only what is asked changes, every other byte stays.
//! The rules are in docs/CONTRACTS.md, "Writing in the text".

use crate::lower::header;
use crate::parser::parse;
use crate::syntax::{SyntaxKind::*, SyntaxNode, span, tokens};
use oxcad_model::Diagnostic;

/// Replaces one value and nothing else: `set_value(text, "inner_round", "radius", "8")`.
/// `block` is a feature name, or `params`. In a sketch, `name` is also a dimension of `constrain`:
/// `set_value(text, "outline", "width", "40")` changes the 50 of `width: length(top, 50)`. The new text is only checked for syntax: `load` it next.
pub fn set_value(text: &str, block: &str, name: &str, value: &str) -> Result<String, Diagnostic> {
    let not_found = || Diagnostic::new("E0104", format!("no value `{name}` in `{block}`"), 0..0);
    let old = find(&parse(text).root, block, name).ok_or_else(not_found)?;
    let range = span(old.text_range());
    let edited = format!("{}{value}{}", &text[..range.start], &text[range.end..]);
    let parsed = parse(&edited);
    if let Some(error) = parsed.errors.into_iter().next() {
        return Err(error);
    }
    // `6 }` or `6 other: 7` would parse, but would change more than this value.
    if find(&parsed.root, block, name).is_none_or(|new| new.text() != value) {
        let span = range.start..range.start + value.len();
        return Err(Diagnostic::new("E0105", format!("`{value}` is not a single value"), span));
    }
    Ok(edited)
}

fn find(root: &SyntaxNode, block: &str, name: &str) -> Option<SyntaxNode> {
    let part = root.first_child()?;
    let block = part.children().filter(|c| c.kind() == Block).find(|c| {
        let words = header(c);
        if block == "params" { words == ["params"] } else { words.len() == 2 && words[1] == block }
    })?;
    let entry = |block: &SyntaxNode| {
        let mut entries = block.children().filter(|c| matches!(c.kind(), Field | Assign));
        entries.find(|c| tokens(c).next().is_some_and(|t| t.text() == name))?.first_child()
    };
    entry(&block).or_else(|| {
        let mut constrain = block.children().filter(|c| c.kind() == Block && header(c) == ["constrain"]);
        dimension(&constrain.find_map(|c| entry(&c))?)
    })
}

/// The number at the end of `length(top, 50)`; nothing in `horizontal(top)`.
fn dimension(constraint: &SyntaxNode) -> Option<SyntaxNode> {
    let mut children = constraint.children();
    let word = children.next().filter(|_| constraint.kind() == Call)?.text().to_string();
    let designated = match word.as_str() {
        "distance" | "angle" => 2,
        "length" | "radius" | "diameter" => 1,
        _ => return None,
    };
    children.nth(designated)
}

/// The text of a part without anything in it.
pub fn new_part(_name: &str) -> Result<String, Diagnostic> {
    todo!()
}

/// `extrude`, then `extrude1`, `extrude2`...: the first one that is free in the part, or in one of its sketches.
pub fn fresh_name(_text: &str, _sketch: Option<&str>, _stem: &str) -> String {
    todo!()
}

/// Adds a block `keyword name { field: value ... }` at the end of the part, or just after another feature.
pub fn add_feature(
    _text: &str,
    _keyword: &str,
    _name: &str,
    _fields: &[(&str, &str)],
    _after: Option<&str>,
) -> Result<String, Diagnostic> {
    todo!()
}

/// Adds lines to a sketch: `point p1 near (1, 2)`, `line l1 from p1 to p2`. `constraints` are names and values,
/// such as `("c1", "length(l1, 40)")`; they go in its `constrain` block, made when there is none.
pub fn add_to_sketch(
    _text: &str,
    _sketch: &str,
    _entries: &[String],
    _constraints: &[(String, String)],
) -> Result<String, Diagnostic> {
    todo!()
}

/// Writes a field, adds it when it is missing, or removes it with `None`.
pub fn set_field(_text: &str, _block: &str, _name: &str, _value: Option<&str>) -> Result<String, Diagnostic> {
    todo!()
}

/// Adds a value at the end of a list such as `at` or `open_faces`.
pub fn add_item(_text: &str, _block: &str, _name: &str, _value: &str) -> Result<String, Diagnostic> {
    todo!()
}

/// Removes a value of a list, from 0. The last one cannot be removed.
pub fn remove_item(_text: &str, _block: &str, _name: &str, _index: usize) -> Result<String, Diagnostic> {
    todo!()
}

/// Removes features, `["fillet1"]`, or things in a sketch, `["sketch1.l3", "sketch1.c2"]`. In a sketch, what cannot
/// stay without them goes too.
pub fn remove(_text: &str, _names: &[&str]) -> Result<String, Diagnostic> {
    todo!()
}

/// The features that use this one directly, in the order of the text: removing it breaks them.
pub fn users(_text: &str, _feature: &str) -> Vec<String> {
    todo!()
}
