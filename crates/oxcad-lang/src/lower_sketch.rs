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
        let mut sketch = None;
        let mut unsupported = false;
        for entry in block.children().filter(|e| e.kind() != Field) {
            let word = tokens(&entry).next().map(|t| t.text().to_string()).unwrap_or_default();
            if word != "path" || entry.kind() != Block {
                unsupported = true;
                self.unknown("sketch entry", &word, node_span(&entry));
            } else if sketch.is_some() {
                self.error("E0103", "several paths in a sketch are not supported yet", node_span(&entry));
            } else {
                sketch = Some(self.path(&entry));
            }
        }
        if sketch.is_none() && !unsupported {
            self.error("E0104", "`sketch` needs a `path`", fields.owner_span.clone());
        }
        let (points, curves) = sketch??;
        Some(Sketch { plane: plane?, points, curves, constraints: Vec::new() })
    }

    fn path(&mut self, block: &SyntaxNode) -> Option<(Vec<SketchPoint>, Vec<SketchCurve>)> {
        let mut points: Vec<SketchPoint> = Vec::new();
        let mut curves: Vec<SketchCurve> = Vec::new();
        let mut closed = false;
        for entry in block.children() {
            let words: Vec<String> = tokens(&entry).map(|t| t.text().to_string()).collect();
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            let values: Vec<_> = entry.children().collect();
            let statement = entry.kind() == Statement;
            let span = node_span(&entry);
            match (words.as_slice(), values.as_slice()) {
                (["start"], [point]) if statement && points.is_empty() && curves.is_empty() => {
                    let at = self.point(point)?;
                    points.push(SketchPoint { name: String::new(), at, fixed: true, span });
                }
                (["line", ..], _) if closed => {
                    self.error("E0301", "`close` must be on the last line of the path", span);
                }
                (["line", name, end @ ("to" | "close")], values)
                    if statement && !points.is_empty() && values.len() == (*end == "to") as usize =>
                {
                    if curves.iter().any(|c| c.name == *name) {
                        self.error("E0106", format!("line `{name}` is defined twice"), span.clone());
                    }
                    let start = points.len() - 1;
                    if curves.is_empty() {
                        points[0].name = format!("{name}.start");
                    }
                    closed = values.is_empty();
                    if let [to] = values {
                        let at = self.point(to)?;
                        points.push(SketchPoint { name: format!("{name}.end"), at, fixed: true, span: span.clone() });
                    }
                    let kind = SketchCurveKind::Line { start, end: if closed { 0 } else { start + 1 } };
                    curves.push(SketchCurve { name: name.to_string(), kind, construction: false, span });
                }
                ([word, ..], _) if PLANNED.contains(word) => self.unknown("path entry", word, span),
                _ => {
                    let message = "expected `start (x, y)` first, then `line name to (x, y)` or `line name close`";
                    self.error("E0104", message, span);
                }
            }
        }
        if points.is_empty() {
            self.error("E0104", "`path` needs `start (x, y)`", header_span(block));
        }
        (!points.is_empty()).then_some((points, curves))
    }
}
