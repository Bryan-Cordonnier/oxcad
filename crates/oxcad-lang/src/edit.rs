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
