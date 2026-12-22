//! The inside of a `sketch` block. Two ways to write it, which can be mixed: exact (`path`, `circle c { .. }`,
//! `point p at ..`), or drawn roughly (`near`) and then placed by a `constrain` block.

use crate::lower::{Fields, Lower, header, header_span, node_span};
use crate::syntax::{SyntaxKind::*, SyntaxNode, tokens};
use oxcad_model::{ConstraintKind::*, *};

/// What an argument of a constraint designates.
#[derive(Clone, Copy)]
enum Item {
    Point(usize),
    Line(usize),
    Round(usize),
}

fn words(entry: &SyntaxNode) -> Vec<String> {
    if entry.kind() == Block { header(entry) } else { tokens(entry).map(|t| t.text().to_string()).collect() }
}

/// How each constraint is written, and so the list of them.
fn usage(constraint: &str) -> Option<&'static str> {
    Some(match constraint {
        "coincident" => "coincident(point, point) or coincident(point, curve)",
        "horizontal" => "horizontal(line)",
        "vertical" => "vertical(line)",
        "parallel" => "parallel(line, line)",
        "perpendicular" => "perpendicular(line, line)",
        "equal" => "equal(line, line), or two arcs or circles",
        "tangent" => "tangent(curve, curve), with at least one arc or circle",
        "concentric" => "concentric(circle, circle), or arcs",
        "midpoint" => "midpoint(point, line)",
        "symmetric" => "symmetric(point, point, line)",
        "distance" => "distance(point, point, value) or distance(point, line, value)",
        "length" => "length(line, value)",
        "radius" => "radius(circle, value), or an arc",
        "diameter" => "diameter(circle, value), or an arc",
        "angle" => "angle(line, line, degrees)",
        _ => return None,
    })
}

impl Lower {
    pub(crate) fn sketch(&mut self, block: &SyntaxNode, fields: &mut Fields) -> Option<Sketch> {
        let plane = self.required(fields, "plane").and_then(|v| match v.text().to_string().as_str() {
            "XY" => Some(SketchPlane::Named(Plane::XY)),
            "XZ" => Some(SketchPlane::Named(Plane::XZ)),
            "YZ" => Some(SketchPlane::Named(Plane::YZ)),
            _ => {
                self.error("E0103", "only the planes XY, XZ and YZ are supported yet", node_span(&v));
                None
            }
        });
        let mut sketch = Sketch {
            plane: SketchPlane::Named(Plane::XY),
            points: Vec::new(),
            curves: Vec::new(),
            rects: Vec::new(),
            constraints: Vec::new(),
        };
        let entries: Vec<_> = block.children().filter(|e| e.kind() != Field).collect();
        if entries.is_empty() {
            self.error("E0104", "`sketch` needs a `path`, a `circle`, or points and curves", fields.owner_span.clone());
        }
        // Points, then curves, then constraints: each can use the previous ones wherever they are written.
        let rank = |entry: &SyntaxNode| match words(entry).first().map(String::as_str) {
            Some("point") => 0,
            Some("constrain") => 2,
            _ => 1,
        };
        for pass in 0..3 {
            for entry in entries.iter().filter(|e| rank(e) == pass) {
                self.sketch_entry(entry, &mut sketch);
            }
        }
        Some(Sketch { plane: plane?, ..sketch })
    }

    fn sketch_entry(&mut self, entry: &SyntaxNode, sketch: &mut Sketch) -> Option<()> {
        let span = node_span(entry);
        let words = words(entry);
        let mut words: Vec<&str> = words.iter().map(String::as_str).collect();
        let construction = words[0] == "construction" && words.len() > 1;
        if construction {
            words.remove(0);
        }
        if entry.kind() == Block {
            match words.as_slice() {
                ["path"] if !construction => self.path(entry, sketch),
                ["constrain"] if !construction => entry.children().for_each(|c| {
                    self.constraint(&c, sketch);
                }),
                ["circle", name] => {
                    let mut fields = self.fields(entry, "circle", header_span(entry));
                    let center = self.required(&mut fields, "center").and_then(|v| self.point(&v));
                    let diameter = self.required(&mut fields, "diameter").and_then(|v| self.expr(&v));
                    for (field, span, _) in fields.fields {
                        self.unknown("field in `circle`:", &field, span);
                    }
                    let (at, diameter) = (center?, diameter?);
                    let two = Expr { kind: ExprKind::Number(2.), span: diameter.span.clone() };
                    let span = diameter.span.clone();
                    let kind = ExprKind::Binary(BinaryOp::Div, Box::new(diameter), Box::new(two));
                    let radius = Expr { kind, span };
                    let center = sketch.points.len();
                    self.add_point(sketch, format!("{name}.center"), at, true, header_span(entry));
                    let kind = SketchCurveKind::Circle { center, radius, fixed: true };
                    self.add_curve(sketch, "circle", name, kind, construction, header_span(entry));
                }
                _ => self.unknown("sketch entry", words[0], header_span(entry)),
            }
            return Some(());
        }
        let values: Vec<_> = entry.children().collect();
        let (word, name, kind) = match (words.as_slice(), values.as_slice()) {
            (["point", name, how @ ("at" | "near")], [at]) if !construction => {
                let at = self.point(at)?;
                self.add_point(sketch, name.to_string(), at, *how == "at", span);
                return Some(());
            }
            (["line", name, "from", start, "to", end], []) => {
                let (start, end) = (self.named_point(sketch, start, &span), self.named_point(sketch, end, &span));
                ("line", name, SketchCurveKind::Line { start: start?, end: end? })
            }
            (["arc", name, "from", start, "to", end, "center", center, turn @ ("ccw" | "cw")], []) => {
                let [start, end, center] = [start, end, center].map(|p| self.named_point(sketch, p, &span));
                let ccw = *turn == "ccw";
                ("arc", name, SketchCurveKind::Arc { start: start?, end: end?, center: center?, ccw })
            }
            (["circle", name, "center", center, "radius", "near"], [radius]) => {
                let (center, radius) = (self.named_point(sketch, center, &span), self.expr(radius));
                ("circle", name, SketchCurveKind::Circle { center: center?, radius: radius?, fixed: false })
            }
            _ => {
                let expected = match words[0] {
                    "point" => "`point name near (x, y)`, or `at` when it is exact",
                    "line" => "`line name from point to point`",
                    "arc" => "`arc name from point to point center point ccw`, or `cw`",
                    "circle" => {
                        "`circle name center point radius near value` or `circle name { center: .., diameter: .. }`"
                    }
                    word => {
                        self.unknown("sketch entry", word, span);
                        return None;
                    }
                };
                self.error("E0104", format!("expected {expected}"), span);
                return None;
            }
        };
        self.add_curve(sketch, word, name, kind, construction, span);
        Some(())
    }

    /// Refuses a second use of a name: faces and messages designate things by it.
    fn new_name(&mut self, sketch: &Sketch, what: &str, name: &str, span: &Span) {
        let mut names = (sketch.points.iter().map(|p| &p.name))
            .chain(sketch.curves.iter().map(|c| &c.name))
            .chain(sketch.constraints.iter().map(|c| &c.name));
        if names.any(|n| n == name) {
            self.error("E0106", format!("{what} `{name}` is defined twice"), span.clone());
        }
    }

    fn add_point(&mut self, sketch: &mut Sketch, name: String, at: ExprPoint, fixed: bool, span: Span) {
        // The other points take the name of their curve, which is checked.
        if !name.contains('.') {
            self.new_name(sketch, "point", &name, &span);
        }
        sketch.points.push(SketchPoint { name, at, fixed, span });
    }

    fn add_curve(
        &mut self,
        sketch: &mut Sketch,
        what: &str,
        name: &str,
        kind: SketchCurveKind,
        construction: bool,
        span: Span,
    ) {
        self.new_name(sketch, what, name, &span);
        sketch.curves.push(SketchCurve { name: name.to_string(), kind, construction, span });
    }

    fn named_point(&mut self, sketch: &Sketch, name: &str, span: &Span) -> Option<usize> {
        let point = sketch.points.iter().position(|p| p.name == name);
        if point.is_none() {
            self.error("E0201", format!("there is no point `{name}` in this sketch"), span.clone());
        }
        point
    }

    fn path(&mut self, block: &SyntaxNode, sketch: &mut Sketch) {
        let first = sketch.points.len();
        let mut started = false;
        let mut closed = false;
        for entry in block.children() {
            let words = words(&entry);
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            let values: Vec<_> = entry.children().collect();
            let span = node_span(&entry);
            let (word, name, to, round) = match (words.as_slice(), values.as_slice()) {
                _ if entry.kind() != Statement => {
                    self.unknown("path entry", words[0], span);
                    continue;
                }
                (["start"], [at]) if !started => {
                    started = true;
                    let Some(at) = self.point(at) else { return };
                    self.add_point(sketch, "path.start".into(), at, true, span);
                    continue;
                }
                (["line" | "arc", ..], _) if closed => {
                    self.error("E0301", "`close` must be on the last line of the path", span);
                    continue;
                }
                (["line", name, "to"], [to]) if started => ("line", name, Some(to), None),
                (["line", name, "close"], []) if started => ("line", name, None, None),
                (["arc", name, "to", "center", turn @ ("ccw" | "cw")], [to, center]) if started => {
                    ("arc", name, Some(to), Some((center, *turn == "ccw")))
                }
                (["arc", name, "close", "center", turn @ ("ccw" | "cw")], [center]) if started => {
                    ("arc", name, None, Some((center, *turn == "ccw")))
                }
                (["start" | "line" | "arc", ..], _) => {
                    let message = "expected `start (x, y)` first, then `line name to (x, y)`, \
                                   `arc name to (x, y) center (x, y) ccw` or `cw`, and `close` instead of the last \
                                   `to (x, y)`";
                    self.error("E0104", message, span);
                    continue;
                }
                _ => {
                    self.unknown("path entry", words[0], span);
                    continue;
                }
            };
            // The last point that is on the path: after an arc comes its center.
            let start = match sketch.curves.last().map(|c| &c.kind) {
                Some(&(SketchCurveKind::Line { end, .. } | SketchCurveKind::Arc { end, .. })) if end >= first => end,
                _ => {
                    sketch.points[first].name = format!("{name}.start");
                    first
                }
            };
            let end = match to {
                None => {
                    closed = true;
                    first
                }
                Some(to) => {
                    let Some(at) = self.point(to) else { return };
                    self.add_point(sketch, format!("{name}.end"), at, true, span.clone());
                    sketch.points.len() - 1
                }
            };
            let kind = match round {
                None => SketchCurveKind::Line { start, end },
                Some((center, ccw)) => {
                    let Some(at) = self.point(center) else { return };
                    self.add_point(sketch, format!("{name}.center"), at, true, span.clone());
                    SketchCurveKind::Arc { start, end, center: sketch.points.len() - 1, ccw }
                }
            };
            self.add_curve(sketch, word, name, kind, false, span);
        }
        if !started {
            self.error("E0104", "`path` needs `start (x, y)`", header_span(block));
        }
    }

    /// `name: kind(arguments)`
    fn constraint(&mut self, entry: &SyntaxNode, sketch: &mut Sketch) -> Option<()> {
        let span = node_span(entry);
        let call = entry.first_child().filter(|c| entry.kind() == Field && c.kind() == Call);
        let Some(call) = call else {
            self.error("E0104", "expected `name: constraint(...)`, such as `width: distance(p, q, 40)`", span);
            return None;
        };
        let name = tokens(entry).next()?.text().to_string();
        let mut arguments: Vec<_> = call.children().collect();
        let word = arguments.remove(0).text().to_string();
        let Some(usage) = usage(&word) else {
            self.error("E0104", format!("unknown constraint `{word}`"), span);
            return None;
        };
        let mut value = None;
        let with_value = match word.as_str() {
            "distance" | "angle" => 3,
            "length" | "radius" | "diameter" => 2,
            _ => 0,
        };
        if arguments.len() == with_value {
            value = Some(self.expr(&arguments.pop()?)?);
        }
        let items: Vec<_> = arguments.iter().map(|a| self.item(sketch, a)).collect();
        let items = items.into_iter().collect::<Option<Vec<Item>>>()?;
        use Item::*;
        let kind = match (word.as_str(), items.as_slice(), value) {
            ("coincident", &[Point(a), Point(b)], _) => Coincident { a, b },
            ("coincident", &[Point(point), Line(curve) | Round(curve)], _)
            | ("coincident", &[Line(curve) | Round(curve), Point(point)], _) => OnCurve { point, curve },
            ("horizontal", &[Line(line)], _) => Horizontal { line },
            ("vertical", &[Line(line)], _) => Vertical { line },
            ("parallel", &[Line(a), Line(b)], _) => Parallel { a, b },
            ("perpendicular", &[Line(a), Line(b)], _) => Perpendicular { a, b },
            ("equal", &[Line(a), Line(b)] | &[Round(a), Round(b)], _) => Equal { a, b },
            ("tangent", &[Line(a) | Round(a), Round(b)] | &[Round(a), Line(b)], _) => Tangent { a, b },
            ("concentric", &[Round(a), Round(b)], _) => Concentric { a, b },
            ("midpoint", &[Point(point), Line(line)], _) => Midpoint { point, line },
            ("symmetric", &[Point(a), Point(b), Line(line)], _) => Symmetric { a, b, line },
            ("distance", &[Point(a), Point(b)], Some(value)) => Distance { a, b, value },
            ("distance", &[Point(point), Line(line)] | &[Line(line), Point(point)], Some(value)) => {
                LineDistance { point, line, value }
            }
            ("length", &[Line(line)], Some(value)) => Length { line, value },
            ("radius", &[Round(round)], Some(value)) => Radius { round, value },
            ("diameter", &[Round(round)], Some(value)) => Diameter { round, value },
            ("angle", &[Line(a), Line(b)], Some(value)) => Angle { a, b, value },
            _ => {
                self.error("E0105", format!("expected {usage}"), node_span(&call));
                return None;
            }
        };
        self.new_name(sketch, "constraint", &name, &span);
        sketch.constraints.push(Constraint { name, kind, span });
        Some(())
    }

    /// A point or a curve by its name, or `curve.start`, `curve.end`, `curve.center`.
    fn item(&mut self, sketch: &Sketch, node: &SyntaxNode) -> Option<Item> {
        let name = node.text().to_string();
        let curve = |name: &str| sketch.curves.iter().position(|c| c.name == name);
        let item = if node.kind() == Member {
            let of = node.first_child().and_then(|object| curve(&object.text().to_string()));
            let end = tokens(node).last()?.text().to_string();
            let point = of.and_then(|c| match (&sketch.curves[c].kind, end.as_str()) {
                (SketchCurveKind::Line { start, .. } | SketchCurveKind::Arc { start, .. }, "start") => Some(*start),
                (SketchCurveKind::Line { end, .. } | SketchCurveKind::Arc { end, .. }, "end") => Some(*end),
                (SketchCurveKind::Arc { center, .. } | SketchCurveKind::Circle { center, .. }, "center") => {
                    Some(*center)
                }
                _ => None,
            });
            point.map(Item::Point)
        } else {
            match curve(&name) {
                Some(c) if matches!(sketch.curves[c].kind, SketchCurveKind::Line { .. }) => Some(Item::Line(c)),
                Some(c) => Some(Item::Round(c)),
                None => sketch.points.iter().position(|p| p.name == name).map(Item::Point),
            }
        };
        if item.is_none() {
            self.error("E0201", format!("there is no point or curve `{name}` in this sketch"), node_span(node));
        }
        item
    }
}
