//! The inside of a `sketch` block.

use crate::lower::{Fields, Lower, PLANNED, header_span, node_span};
use crate::syntax::{SyntaxKind::*, SyntaxNode, tokens};
use oxcad_model::*;

impl Lower {
    pub(crate) fn sketch(&mut self, block: &SyntaxNode, fields: &mut Fields) -> Option<Sketch> {
        let plane = self.required(fields, "plane").and_then(|v| match v.text().to_string().as_str() {
            "XY" => Some(Plane::XY),
            "XZ" => Some(Plane::XZ),
            "YZ" => Some(Plane::YZ),
            _ => {
                self.error("E0103", "only the planes XY, XZ and YZ are supported yet", node_span(&v));
                None
            }
        });
        let mut path = None;
        let mut unsupported = false;
        for entry in block.children().filter(|e| e.kind() != Field) {
            let word = tokens(&entry).next().map(|t| t.text().to_string()).unwrap_or_default();
            if word != "path" || entry.kind() != Block {
                unsupported = true;
                self.unknown("sketch entry", &word, node_span(&entry));
            } else if path.is_some() {
                self.error("E0103", "several paths in a sketch are not supported yet", node_span(&entry));
            } else {
                path = Some(self.path(&entry));
            }
        }
        if path.is_none() && !unsupported {
            self.error("E0104", "`sketch` needs a `path`", fields.owner_span.clone());
        }
        let (start, lines) = path??;
        Some(Sketch { plane: plane?, start, lines })
    }

    fn path(&mut self, block: &SyntaxNode) -> Option<(ExprPoint, Vec<SketchLine>)> {
        let mut start = None;
        let mut lines: Vec<SketchLine> = Vec::new();
        for entry in block.children() {
            let words: Vec<String> = tokens(&entry).map(|t| t.text().to_string()).collect();
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            let values: Vec<_> = entry.children().collect();
            let statement = entry.kind() == Statement;
            match (words.as_slice(), values.as_slice()) {
                (["start"], [point]) if statement && start.is_none() && lines.is_empty() => {
                    start = self.point(point);
                }
                (["line", name, "to"], [point]) if statement => {
                    self.line(&mut lines, name, &entry);
                    if let (Some(to), Some(line)) = (self.point(point), lines.last_mut()) {
                        line.to = Some(to);
                    }
                }
                (["line", name, "close"], []) if statement => self.line(&mut lines, name, &entry),
                ([word, ..], _) if PLANNED.contains(word) => self.unknown("path entry", word, node_span(&entry)),
                _ => {
                    let message = "expected `start (x, y)` first, then `line name to (x, y)` or `line name close`";
                    self.error("E0104", message, node_span(&entry));
                }
            }
        }
        if start.is_none() {
            self.error("E0104", "`path` needs `start (x, y)`", header_span(block));
        }
        Some((start?, lines))
    }

    fn line(&mut self, lines: &mut Vec<SketchLine>, name: &str, entry: &SyntaxNode) {
        if lines.iter().any(|l| l.name == name) {
            self.error("E0106", format!("line `{name}` is defined twice"), node_span(entry));
        }
        lines.push(SketchLine { name: name.to_string(), to: None, span: node_span(entry) });
    }
}
