//! Changes to the text of a part, each from a text to a new text: only what is asked changes, every other byte stays.
//! The rules are in docs/CONTRACTS.md, "Writing in the text".
//!
//! [`insert`] and [`cut`] are the two halves of one rule: `cut` takes back exactly the bytes `insert` put.

use crate::lower::{header, node_span};
use crate::parser::parse;
use crate::syntax::{SyntaxKind::*, SyntaxNode, lex, span, tokens};
use oxcad_model::{Diagnostic, Span};
use rowan::Direction;
use std::collections::{BTreeSet, HashSet};

/// Replaces one value and nothing else: `set_value(text, "inner_round", "radius", "8")`.
/// `block` is `params`, a feature, or something in a sketch (`sketch1.c1`); `name` is a field, then `[2]`, `.x`, `.y`:
/// `at[2].x`. In a sketch, `name` is also a dimension of `constrain`: `set_value(text, "outline", "width", "40")`
/// changes the 50 of `width: length(top, 50)`. The new text is only checked for syntax: `load` it next.
pub fn set_value(text: &str, block: &str, name: &str, value: &str) -> Result<String, Diagnostic> {
    let old = find_value(&parse(text).root, block, name).ok_or_else(|| no_value(block, name))?;
    check_value(value)?;
    let edited = splice(text, node_span(&old), value);
    let root = tree(&edited)?;
    // Some values only make sense elsewhere: `radius near` takes no calculation.
    if find_value(&root, block, name).is_none_or(|new| new.text() != value) {
        return Err(not_single(value));
    }
    Ok(edited)
}

/// The text of a part without anything in it. What quotes cannot hold is replaced in the name.
pub fn new_part(name: &str) -> Result<String, Diagnostic> {
    let name = name.replace('"', "'").replace(char::is_control, " ");
    let name = name.trim();
    if name.is_empty() {
        return Err(error("E0105", "a part needs a name"));
    }
    Ok(format!("part \"{name}\" {{\n    units: mm\n}}\n"))
}

/// `extrude1`, then `extrude2`...: the first one that is free in the part, or in one of its sketches.
pub fn fresh_name(text: &str, sketch: Option<&str>, stem: &str) -> String {
    let root = parse(text).root;
    let taken: HashSet<String> = match sketch.and_then(|s| find_block(&root, s)) {
        Some(sketch) => things(&sketch).into_iter().map(|t| t.name).collect(),
        None => part_names(&root),
    };
    (1..).map(|n| format!("{stem}{n}")).find(|name| !taken.contains(name)).expect("numbers never end")
}

/// Adds a block `keyword name { field: value ... }` at the end of the part, or just after another feature.
pub fn add_feature(
    text: &str,
    keyword: &str,
    name: &str,
    fields: &[(&str, &str)],
    after: Option<&str>,
) -> Result<String, Diagnostic> {
    check_name(keyword)?;
    check_name(name)?;
    let root = tree(text)?;
    let part = part(&root).ok_or_else(|| error("E0104", "a file starts with `part \"Name\" {`"))?;
    let after = match after {
        Some(after) => {
            Some(find_block(&root, after).filter(|_| !after.contains('.')).ok_or_else(|| no_block(after))?)
        }
        None => entries(&part).last().cloned(),
    };
    let entry = Entry { head: format!("{keyword} {name}"), lines: Some(named_values(fields, ":")?) };
    checked(insert(text, &part, after.as_ref(), &entry, true))
}

/// Adds lines to a sketch: `point p1 near (1, 2)`, `line l1 from p1 to p2`. `constraints` are names and values,
/// such as `("c1", "length(l1, 40)")`; they go in its `constrain` block, made when there is none.
pub fn add_to_sketch(
    text: &str,
    sketch: &str,
    new_entries: &[String],
    constraints: &[(String, String)],
) -> Result<String, Diagnostic> {
    let is_constrain = |entry: &SyntaxNode| entry.kind() == Block && header(entry) == ["constrain"];
    let mut text = text.to_string();
    for new in new_entries {
        check_entry(new)?;
        let block = find_sketch(&tree(&text)?, sketch)?;
        let after = entries(&block).into_iter().rfind(|e| !is_constrain(e));
        text = insert(&text, &block, after.as_ref(), &Entry { head: new.clone(), lines: None }, false);
    }
    for (name, value) in constraints {
        let line = named_values(&[(name.as_str(), value.as_str())], ":")?.remove(0);
        let block = find_sketch(&tree(&text)?, sketch)?;
        let all = entries(&block);
        // An empty `constrain` is left alone: it would go with the last constraint removed from it.
        let constrain = all.iter().rfind(|e| is_constrain(e) && !entries(e).is_empty());
        text = match constrain {
            Some(c) => insert(&text, c, entries(c).last(), &Entry { head: line, lines: None }, false),
            None => {
                let new = Entry { head: "constrain".into(), lines: Some(vec![line]) };
                insert(&text, &block, all.last(), &new, false)
            }
        };
    }
    find_sketch(&tree(&text)?, sketch)?;
    Ok(text)
}

/// Writes a field, adds it when it is missing, or removes it with `None`.
pub fn set_field(text: &str, block: &str, name: &str, value: Option<&str>) -> Result<String, Diagnostic> {
    let root = tree(text)?;
    let node = find_block(&root, block).ok_or_else(|| no_block(block))?;
    if let Some(value) = value
        && find_value(&root, block, name).is_some()
    {
        return set_value(text, block, name, value);
    }
    check_name(name)?;
    match (value, field(&node, name)) {
        (None, None) => Ok(text.to_string()),
        (None, Some(field)) => checked(cut(text, &field)),
        (Some(_), _) if node.kind() != Block => Err(no_value(block, name)),
        (Some(value), _) => {
            let equals = if block == "params" { " =" } else { ":" };
            let head = named_values(&[(name, value)], equals)?.remove(0);
            let all = entries(&node);
            let after = all.iter().rfind(|e| matches!(e.kind(), Field | Assign)).or(all.last());
            checked(insert(text, &node, after, &Entry { head, lines: None }, false))
        }
    }
}

/// Adds a value at the end of a list such as `at` or `open_faces`.
pub fn add_item(text: &str, block: &str, name: &str, value: &str) -> Result<String, Diagnostic> {
    let list = find_list(text, block, name)?;
    check_value(value)?;
    let Some(last) = list.last_child() else {
        let start = node_span(&list).start + 1;
        return checked(splice(text, start..start, value));
    };
    let Span { start, end } = node_span(&last);
    if !starts_line(text, start) {
        return checked(splice(text, end..end, &format!(", {value}")));
    }
    let (from, to) = (line_start(text, start), line_end(text, end));
    let (indent, rest) = (&text[from..start], &text[end..to]);
    if ends_line(rest) && rest.contains("//") {
        // The comment stays beside the value it is about.
        let (before, after) = if rest.trim_start().starts_with(',') { ("", ",") } else { (",", "") };
        let new = format!("{before}{rest}{indent}{value}{after}{}", line_ending(text, to));
        return checked(splice(text, end..to, &new));
    }
    checked(splice(text, end..end, &format!(",{}{indent}{value}", line_ending(text, from))))
}

/// Removes a value of a list, from 0. The last one cannot be removed.
pub fn remove_item(text: &str, block: &str, name: &str, index: usize) -> Result<String, Diagnostic> {
    let list = find_list(text, block, name)?;
    let item = list.children().nth(index).ok_or_else(|| no_value(block, &format!("{name}[{index}]")))?;
    let Span { start, end } = node_span(&item);
    let (previous, next) = (item.prev_sibling(), item.next_sibling());
    let commented = |range: Span| text[range].contains("//");
    let rest = &text[end..line_end(text, end)];
    let own_comma = rest.trim_start().starts_with(',');
    let comma = comma_after(&item);
    let edited = match (previous, next) {
        (None, None) => return Err(error("E0105", format!("`{name}` needs at least one value"))),
        // On its own lines, with comments: they go with it, those of its neighbours stay.
        (previous, _)
            if starts_line(text, start)
                && ends_line(rest)
                && (own_comma || previous.is_some())
                && (rest.contains("//") || previous.as_ref().is_some_and(|p| commented(node_span(p).end..start))) =>
        {
            let edited = splice(text, own_lines(text, start, end), "");
            match previous.as_ref().and_then(comma_after) {
                Some(comma) if !own_comma => splice(&edited, comma, ""),
                _ => edited,
            }
        }
        (Some(previous), _) if !commented(node_span(&previous).end..start) => {
            splice(text, node_span(&previous).end..end, "")
        }
        (None, Some(next)) if !commented(end..node_span(&next).start) => {
            splice(text, start..node_span(&next).start, "")
        }
        (previous, _) => match (comma, previous.as_ref().and_then(comma_after)) {
            (Some(comma), _) => splice(text, start..comma.end, ""),
            (None, Some(comma)) => splice(&splice(text, start..end, ""), comma, ""),
            (None, None) => splice(text, start..end, ""),
        },
    };
    checked(edited)
}

/// Removes features, `["fillet1"]`, or things in a sketch, `["sketch1.l3", "sketch1.c2"]`. In a sketch, what cannot
/// stay without them goes too.
pub fn remove(text: &str, names: &[&str]) -> Result<String, Diagnostic> {
    let root = tree(text)?;
    let (mut features, mut sketches) = (BTreeSet::new(), BTreeSet::new());
    for &name in names {
        if name == "params" || find_block(&root, name).is_none() {
            return Err(no_block(name));
        }
        match name.split_once('.') {
            Some((sketch, _)) => sketches.insert(sketch),
            None => features.insert(name),
        };
    }
    let mut all: Vec<String> = features.iter().map(|f| f.to_string()).collect();
    for sketch in sketches.difference(&features) {
        let asked = names.iter().filter_map(|n| n.split_once('.')).filter(|n| n.0 == *sketch).map(|n| n.1).collect();
        let gone = cascade(&things(&find_sketch(&root, sketch)?), asked);
        all.extend(gone.iter().map(|name| format!("{sketch}.{name}")));
    }
    let mut text = text.to_string();
    for name in all {
        // Already gone with the block it was in.
        let Some(node) = find_block(&tree(&text)?, &name) else { continue };
        // A `constrain`, `path` or `repeat` does not stay without anything in it.
        let holder = node.parent().filter(|p| {
            matches!(header(p)[0].as_str(), "constrain" | "path" | "repeat") && things(p).len() == 1
        });
        text = cut(&text, &holder.unwrap_or(node));
    }
    checked(text)
}

/// The features that use this one directly, in the order of the text: removing it breaks them. An `export` that uses
/// it is there too, by its name.
pub fn users(text: &str, feature: &str) -> Vec<String> {
    let root = parse(text).root;
    let (Some(part), Some(block)) = (part(&root), find_block(&root, feature)) else { return Vec::new() };
    let mut bodies = vec![feature.to_string()];
    let own = field(&block, "body").and_then(|f| f.first_child()).filter(|v| v.kind() == New);
    bodies.extend(own.and_then(|v| quoted(&v)));

    let used_by = |entry: &SyntaxNode| {
        if entry.kind() == Assign {
            return names_a_face(entry, feature);
        }
        entry.children().filter(|c| c.kind() == Field).any(|field| {
            let names = |known: &[String]| {
                let mut names = field.descendants().filter(|n| n.kind() == Name);
                names.any(|n| known.iter().any(|k| n.text() == k.as_str()))
            };
            match header(&field)[0].as_str() {
                "profile" | "only_bodies_of" => names(&bodies[..1]),
                "target" | "tools" | "body" => names(&bodies[..]),
                _ => names_a_face(&field, feature),
            }
        })
    };
    let others = entries(&part).into_iter().filter(|e| matches!(e.kind(), Block | Assign) && *e != block);
    others.filter(used_by).filter_map(|e| header(&e).get(1).cloned()).collect()
}

/// `feature.end`, `feature.edges(start)` or `intersection_edges(feature)` somewhere in this value.
fn names_a_face(value: &SyntaxNode, feature: &str) -> bool {
    // `side(r.bottom)` names a segment of a sketch, which may be called like a feature.
    let is_segment = |member: &SyntaxNode| {
        member.ancestors().skip(1).filter(|a| a.kind() == Call).any(|call| {
            let callee = call.first_child().filter(|c| c.kind() == Member && c != member);
            callee.is_some_and(|c| tokens(&c).last().is_some_and(|t| t.text() == "side"))
        })
    };
    value.descendants().any(|node| {
        let children: Vec<_> = node.children().collect();
        match (node.kind(), children.as_slice()) {
            (Member, [object]) => object.kind() == Name && object.text() == feature && !is_segment(&node),
            (Call, [callee, name]) => callee.text() == "intersection_edges" && name.text() == feature,
            _ => false,
        }
    })
}

// Finding things by name.

fn error(code: &'static str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(code, message, 0..0)
}

fn no_value(block: &str, name: &str) -> Diagnostic {
    error("E0104", format!("no value `{name}` in `{block}`"))
}

fn no_block(name: &str) -> Diagnostic {
    error("E0104", format!("there is no `{name}` in this part"))
}

fn not_single(value: &str) -> Diagnostic {
    error("E0105", format!("`{value}` is not a single value"))
}

fn tree(text: &str) -> Result<SyntaxNode, Diagnostic> {
    let parsed = parse(text);
    parsed.errors.into_iter().next().map_or(Ok(parsed.root), Err)
}

fn checked(text: String) -> Result<String, Diagnostic> {
    tree(&text).map(|_| text)
}

fn part(root: &SyntaxNode) -> Option<SyntaxNode> {
    root.first_child().filter(|b| b.kind() == Block)
}

/// Just after the `{` of a block.
fn opening(block: &SyntaxNode) -> usize {
    let brace = tokens(block).find(|t| t.kind() == LBrace);
    brace.map_or(node_span(block).end, |t| span(t.text_range()).end)
}

/// What is between the braces: the name of a part is a node too.
fn entries(block: &SyntaxNode) -> Vec<SyntaxNode> {
    let opening = opening(block);
    block.children().filter(|c| node_span(c).start >= opening).collect()
}

/// `params`, `extrude1`, or `sketch1.c1`.
fn find_block(root: &SyntaxNode, name: &str) -> Option<SyntaxNode> {
    if let Some((sketch, name)) = name.split_once('.') {
        let sketch = find_sketch(root, sketch).ok()?;
        return things(&sketch).into_iter().find(|t| t.name == name).map(|t| t.node);
    }
    entries(&part(root)?).into_iter().filter(|e| e.kind() == Block).find(|block| {
        let words = header(block);
        if name == "params" { words == ["params"] } else { words.len() == 2 && words[1] == name }
    })
}

fn find_sketch(root: &SyntaxNode, name: &str) -> Result<SyntaxNode, Diagnostic> {
    let found = Some(name).filter(|n| !n.contains('.')).and_then(|n| find_block(root, n));
    found.filter(|b| header(b)[0] == "sketch").ok_or_else(|| error("E0104", format!("there is no sketch `{name}`")))
}

/// The whole entry `name: value` or `name = value`.
fn field(block: &SyntaxNode, name: &str) -> Option<SyntaxNode> {
    let mut fields = block.children().filter(|c| matches!(c.kind(), Field | Assign));
    fields.find(|c| tokens(c).next().is_some_and(|t| t.text() == name))
}

fn find_value(root: &SyntaxNode, block: &str, name: &str) -> Option<SyntaxNode> {
    let node = find_block(root, block)?;
    let (name, mut path) = name.split_at(name.find(['[', '.']).unwrap_or(name.len()));
    let value = match node.kind() {
        Block => field(&node, name).and_then(|f| f.first_child()),
        Statement => value_after(&node, name),
        _ => None,
    };
    let dimension_named = || {
        let mut constrain = node.children().filter(|c| c.kind() == Block && header(c) == ["constrain"]);
        dimension(&constrain.find_map(|c| field(&c, name))?.first_child()?)
    };
    let mut value = value.or_else(dimension_named)?;
    while !path.is_empty() {
        let (kind, index, rest) = if let Some(rest) = path.strip_prefix('[') {
            let (index, rest) = rest.split_once(']')?;
            (List, index.parse::<usize>().ok()?, rest)
        } else if let Some(rest) = path.strip_prefix(".x") {
            (Tuple, 0, rest)
        } else {
            (Tuple, 1, path.strip_prefix(".y")?)
        };
        path = rest;
        let is_point = || value.children().count() == 2;
        value = Some(&value).filter(|v| v.kind() == kind && (kind == List || is_point()))?.children().nth(index)?;
    }
    Some(value)
}

/// In a statement, a value has the name of the word before it: `near (1, 2)`; `radius near 5` is a `radius`.
fn value_after(statement: &SyntaxNode, name: &str) -> Option<SyntaxNode> {
    let mut words: Vec<String> = Vec::new();
    for element in statement.children_with_tokens().filter(|e| !e.kind().is_trivia()) {
        if let Some(value) = element.as_node() {
            // `point radius near (1, 2)` has a point named `radius`.
            let radius = words.len() > 3 && words.ends_with(&["radius".into(), "near".into()]);
            let label = if radius { "radius" } else { words.last()?.as_str() };
            if label == name {
                return Some(value.clone());
            }
        }
        words.push(element.to_string());
    }
    None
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

fn find_list(text: &str, block: &str, name: &str) -> Result<SyntaxNode, Diagnostic> {
    let value = find_value(&tree(text)?, block, name).ok_or_else(|| no_value(block, name))?;
    let not_list = || error("E0105", format!("`{name}` is not a list in `{block}`"));
    Some(value).filter(|v| v.kind() == List).ok_or_else(not_list)
}

/// The text between the quotes of `new "name"`.
fn quoted(new: &SyntaxNode) -> Option<String> {
    Some(tokens(new).last()?.text().trim_matches('"').to_string())
}

/// Every name that a new feature or parameter cannot have.
fn part_names(root: &SyntaxNode) -> HashSet<String> {
    let mut names: HashSet<String> = ["params", "auto", "new"].map(String::from).into();
    names.extend(root.descendants().filter(|n| n.kind() == New).filter_map(|n| quoted(&n)));
    for entry in part(root).iter().flat_map(entries) {
        let words = header(&entry);
        names.extend(match entry.kind() {
            Block | Assign => words.get(1).cloned(),
            Statement => words.last().cloned(),
            _ => words.first().cloned(),
        });
        if words == ["params"] {
            names.extend(entries(&entry).iter().filter_map(|p| header(p).first().cloned()));
        }
    }
    names
}

// The inside of a sketch.

#[derive(PartialEq)]
enum Kind {
    /// `near`: it goes with the last curve that uses it.
    Loose,
    Curve,
    Other,
}

/// Something that has a name in a sketch.
struct Thing {
    name: String,
    node: SyntaxNode,
    kind: Kind,
    /// Names it cannot do without: the points of a line, what a constraint holds.
    uses: Vec<String>,
}

fn things(block: &SyntaxNode) -> Vec<Thing> {
    let constrain = header(block) == ["constrain"];
    let mut things = Vec::new();
    for node in entries(block) {
        let words = header(&node);
        let mut words: Vec<&str> = words.iter().map(String::as_str).collect();
        if node.kind() == Field {
            if constrain {
                things.push(Thing { name: words[0].into(), kind: Kind::Other, uses: held(&node), node });
            }
            continue;
        }
        if words.len() > 1 && matches!(words[0], "construction" | "item") {
            words.remove(0);
        }
        match words.as_slice() {
            ["constrain" | "path"] => things.extend(self::things(&node)),
            [word @ ("point" | "line" | "arc" | "circle" | "rect" | "repeat"), name, rest @ ..] => {
                let points = rest.chunks_exact(2).filter(|p| matches!(p[0], "from" | "to" | "center"));
                let uses = points.map(|p| p[1].to_string()).collect();
                let kind = match *word {
                    "point" if rest.first() == Some(&"near") => Kind::Loose,
                    "line" | "arc" | "circle" => Kind::Curve,
                    _ => Kind::Other,
                };
                things.push(Thing { name: name.to_string(), node: node.clone(), kind, uses });
                if *word == "repeat" {
                    things.extend(self::things(&node));
                }
            }
            _ => {}
        }
    }
    things
}

/// `l1` and `p1` in `distance(l1.start, p1, w)`: `w` is a parameter.
fn held(constraint: &SyntaxNode) -> Vec<String> {
    let Some(call) = constraint.first_child().filter(|c| c.kind() == Call) else { return Vec::new() };
    let value = dimension(&call);
    let held = call.children().skip(1).filter(|c| Some(c) != value.as_ref());
    held.filter_map(|c| c.first_token()).map(|t| t.text().to_string()).collect()
}

fn used_by(things: &[Thing], which: impl Fn(&Thing) -> bool) -> HashSet<&str> {
    things.iter().filter(|t| which(t)).flat_map(|t| t.uses.iter().map(String::as_str)).collect()
}

/// What goes when `asked` goes.
fn cascade(things: &[Thing], asked: HashSet<&str>) -> Vec<String> {
    let mut gone: HashSet<&str> = asked;
    loop {
        let before = gone.len();
        let blocks: HashSet<_> =
            things.iter().filter(|t| gone.contains(t.name.as_str())).map(|t| t.node.text_range()).collect();
        let follows = |t: &&Thing| {
            t.uses.iter().any(|u| gone.contains(u.as_str()))
                || t.node.ancestors().any(|a| blocks.contains(&a.text_range()))
        };
        let more: Vec<_> = things.iter().filter(follows).map(|t| t.name.as_str()).collect();
        gone.extend(more);
        if gone.len() == before {
            break;
        }
    }
    let left_alone = used_by(things, |t| t.kind == Kind::Curve && gone.contains(t.name.as_str()));
    let kept = used_by(things, |t| !gone.contains(t.name.as_str()));
    let goes = |t: &&Thing| {
        let name = t.name.as_str();
        gone.contains(name) || t.kind == Kind::Loose && left_alone.contains(name) && !kept.contains(name)
    };
    things.iter().filter(goes).map(|t| t.name.clone()).collect()
}

// Checking what is about to be written: it must stay the one thing it is said to be.

fn is_one_line(text: &str) -> bool {
    !text.contains(['\n', '\r']) && lex(text).iter().all(|t| t.0 != Comment)
}

fn check_name(name: &str) -> Result<(), Diagnostic> {
    if lex(name).iter().map(|t| t.0).eq([Ident]) {
        return Ok(());
    }
    Err(error("E0105", format!("`{name}` is not a name: letters without accents, digits and `_` only")))
}

/// The range of the error is in `value`.
fn check_value(value: &str) -> Result<(), Diagnostic> {
    const FIELD: &str = "x: ";
    let root = tree(&format!("{FIELD}{value}")).map_err(|mut e| {
        e.span = e.span.start.saturating_sub(FIELD.len())..e.span.end.saturating_sub(FIELD.len());
        e
    })?;
    let written = root.first_child().and_then(|f| f.first_child());
    if is_one_line(value) && root.children().count() == 1 && written.is_some_and(|v| v.text() == value) {
        return Ok(());
    }
    Err(not_single(value))
}

fn check_entry(entry: &str) -> Result<(), Diagnostic> {
    let root = tree(entry)?;
    let is_entry = |n: &SyntaxNode| {
        n.text() == entry && matches!(n.kind(), Statement | Block) && header(n) != ["constrain"]
    };
    if is_one_line(entry) && root.first_child().is_some_and(|n| is_entry(&n)) {
        return Ok(());
    }
    Err(error("E0105", format!("`{entry}` is not a single line of a sketch")))
}

/// `name: value`, each checked.
fn named_values(fields: &[(&str, &str)], equals: &str) -> Result<Vec<String>, Diagnostic> {
    let line = |(name, value): &(&str, &str)| -> Result<String, Diagnostic> {
        check_name(name)?;
        check_value(value)?;
        Ok(format!("{name}{equals} {value}"))
    };
    fields.iter().map(line).collect()
}

// Writing: only here are positions in the text used.

fn splice(text: &str, range: Span, new: &str) -> String {
    format!("{}{new}{}", &text[..range.start], &text[range.end..])
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// After the end of the line.
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |i| at + i + 1)
}

/// How the line that ends at `at` ends.
fn line_ending(text: &str, at: usize) -> &'static str {
    if text[..at].ends_with("\r\n") { "\r\n" } else { "\n" }
}

fn starts_line(text: &str, at: usize) -> bool {
    text[line_start(text, at)..at].trim().is_empty()
}

/// Nothing but commas and a comment until the end of the line.
fn ends_line(rest: &str) -> bool {
    let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    rest.is_empty() || rest.starts_with("//")
}

/// The line at `at` is blank, or closes the block.
fn is_gap(text: &str, at: usize) -> bool {
    let line = text[at..line_end(text, at)].trim();
    line.is_empty() || line.starts_with('}')
}

fn comma_after(node: &SyntaxNode) -> Option<Span> {
    let mut after = node.siblings_with_tokens(Direction::Next).skip(1).filter(|e| !e.kind().is_trivia());
    after.next().filter(|e| e.kind() == Comma).map(|e| span(e.text_range()))
}

/// The lines of something, with the comment lines just above.
fn own_lines(text: &str, start: usize, end: usize) -> Span {
    let mut from = line_start(text, start);
    while from > 0 && text[line_start(text, from - 1)..from].trim_start().starts_with("//") {
        from = line_start(text, from - 1);
    }
    from..line_end(text, end)
}

/// Something to write in a block: one line, or a block with these lines.
struct Entry {
    head: String,
    lines: Option<Vec<String>>,
}

/// Writes an entry after another, or first. `spaced`: with a blank line before, where the block has some.
fn insert(text: &str, block: &SyntaxNode, after: Option<&SyntaxNode>, entry: &Entry, spaced: bool) -> String {
    let at = after.map_or(opening(block), |a| node_span(a).end);
    let line = line_end(text, at);
    let rest = &text[at..line];
    if ends_line(rest) {
        let eol = line_ending(text, line);
        let unit = indent_unit(text, block);
        let indent = match after.map(|a| node_span(a).start) {
            Some(start) if line_start(text, start) >= opening(block) => indent_at(text, start).to_string(),
            _ => format!("{}{unit}", indent_at(text, node_span(block).start)),
        };
        let mut new = String::new();
        if spaced && after.is_some() && is_gap(text, line) {
            new += eol;
        }
        new += &format!("{indent}{}", entry.head);
        if let Some(lines) = &entry.lines {
            new += &format!(" {{{eol}");
            for line in lines {
                new += &format!("{indent}{unit}{line}{eol}");
            }
            new += &format!("{indent}}}");
        }
        return splice(text, line..line, &format!("{new}{eol}"));
    }
    let mut new = entry.head.clone();
    if let Some(lines) = &entry.lines {
        new += &format!(" {{ {} }}", lines.join(", "));
    }
    let next = at + rest.len() - rest.trim_start().len();
    let closes = text[next..].starts_with('}');
    if after.is_none() {
        let separator = match (closes, next > at) {
            (false, _) => ", ",
            (true, true) => " ",
            (true, false) => "",
        };
        return splice(text, next..next, &format!("{new}{separator}"));
    }
    // `a {} b {}` has no comma: the new entry must not run into what follows.
    let new = if closes || text[next..].starts_with(',') { format!(", {new}") } else { format!(" {new},") };
    splice(text, at..at, &new)
}

/// Spaces and tabs at the start of the line.
fn indent_at(text: &str, at: usize) -> &str {
    let line = &text[line_start(text, at)..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// One more level, as in the rest of the part.
fn indent_unit<'t>(text: &'t str, block: &SyntaxNode) -> &'t str {
    let part = block.ancestors().filter(|a| a.kind() == Block).last();
    let first = part.as_ref().and_then(|p| entries(p).into_iter().next()).map(|e| node_span(&e).start);
    let first = first.filter(|start| starts_line(text, *start)).map_or("", |start| indent_at(text, start));
    let outer = part.map_or("", |p| indent_at(text, node_span(&p).start));
    first.strip_prefix(outer).filter(|unit| !unit.is_empty()).unwrap_or("    ")
}

/// Removes an entry of a block, with its comments when it has its own lines.
fn cut(text: &str, entry: &SyntaxNode) -> String {
    let Span { start, end } = node_span(entry);
    if starts_line(text, start) && ends_line(&text[end..line_end(text, end)]) {
        let mut lines = own_lines(text, start, end);
        let above = line_start(text, lines.start.saturating_sub(1));
        // Of two blank lines around it, one stays.
        if text[above..lines.start].trim().is_empty() && is_gap(text, lines.end) {
            lines.start = above;
        }
        return splice(text, lines, "");
    }
    let opening = entry.parent().map_or(0, |b| opening(&b));
    let same_line = |range: &Span| !text[range.clone()].contains('\n');
    let previous = entry.prev_sibling().map(|p| node_span(&p).end).filter(|p| *p >= opening);
    if let Some(previous) = previous.filter(|p| same_line(&(*p..start))) {
        // The comma between the neighbours stays when there are two, as `insert` found it.
        let to = if text[previous..start].contains(',') {
            None
        } else {
            comma_after(entry).filter(|comma| same_line(&(end..comma.end)))
        };
        return splice(text, previous..to.map_or(end, |comma| comma.end), "");
    }
    if let Some(next) = entry.next_sibling().map(|n| node_span(&n).start).filter(|n| same_line(&(end..*n))) {
        return splice(text, start..next, "");
    }
    let line = text[end..line_end(text, end)].trim_end_matches(['\r', '\n']);
    let rest = line.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    let kept = if rest.starts_with("//") { "" } else { rest };
    splice(text, start..end + line.len() - kept.len(), "")
}
