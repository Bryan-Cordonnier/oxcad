//! Tree -> [`Part`]: what each block and field means. Everything we do not know is an error, never ignored.

use crate::files::{Files, sketch_behind};
use crate::syntax::{SyntaxKind::*, SyntaxNode, compact, lex, span, tokens};
use oxcad_model::*;
use std::collections::{HashMap, HashSet};

/// Words of the language study that have no implementation yet, to tell them from typing mistakes.
pub(crate) const PLANNED: &[&str] = &["pattern", "diameter"];

/// `export name = positions`: what other parts can read, beside the parameters.
pub(crate) struct Export {
    pub name: String,
    span: Span,
    pub at: HolePositions,
}

pub(crate) fn lower(root: &SyntaxNode, files: &mut Files) -> Result<(Part, Vec<Export>), Vec<Diagnostic>> {
    let mut lower = Lower { errors: Vec::new(), used: Vec::new(), positions: HashMap::new() };
    let part = lower.root(root, files);
    match part {
        Some(part) if lower.errors.is_empty() => Ok(part),
        _ => Err(lower.errors),
    }
}

pub(crate) struct Lower {
    errors: Vec<Diagnostic>,
    /// Names given to other parts by `use`.
    used: Vec<String>,
    /// Positions that they export, by full name: `box.insert_positions`.
    positions: HashMap<String, Vec<Point2>>,
}

pub(crate) fn node_span(node: &SyntaxNode) -> Span {
    span(node.text_range())
}

/// Words before the `{` of a block, strings with their quotes.
pub(crate) fn header(block: &SyntaxNode) -> Vec<String> {
    let mut words = Vec::new();
    for element in block.children_with_tokens().take_while(|e| e.kind() != LBrace) {
        if !element.kind().is_trivia() {
            words.push(element.to_string());
        }
    }
    words
}

/// From the first word of a block to the last one before its `{`.
pub(crate) fn header_span(block: &SyntaxNode) -> Span {
    let end = block.children_with_tokens().take_while(|e| e.kind() != LBrace).filter(|e| !e.kind().is_trivia()).last();
    node_span(block).start..end.map_or(node_span(block).end, |e| span(e.text_range()).end)
}

fn name_of(node: &SyntaxNode) -> Option<String> {
    (node.kind() == Name).then(|| node.text().to_string())
}

/// `base.side(c)` -> ("base", "side", ["c"]); `base.start` -> ("base", "start", []).
fn member_call(node: &SyntaxNode) -> Option<(String, String, Vec<SyntaxNode>)> {
    let (member, args) = if node.kind() == Call {
        let mut children = node.children();
        (children.next()?, children.collect())
    } else {
        (node.clone(), Vec::new())
    };
    if member.kind() != Member {
        return None;
    }
    let object = name_of(&member.first_child()?)?;
    Some((object, tokens(&member).last()?.text().to_string(), args))
}

/// The fields of a block, taken one by one; what is left at the end is unknown.
pub(crate) struct Fields {
    owner: String,
    pub(crate) owner_span: Span,
    pub(crate) fields: Vec<(String, Span, SyntaxNode)>,
}

impl Lower {
    pub(crate) fn error(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.errors.push(Diagnostic::new(code, message, span));
    }

    pub(crate) fn error_count(&self) -> usize {
        self.errors.len()
    }

    pub(crate) fn unknown(&mut self, what: &str, word: &str, span: Span) {
        if PLANNED.contains(&word) {
            self.error("E0103", format!("`{word}` is not supported yet"), span);
        } else {
            self.error("E0104", format!("unknown {what} `{word}`"), span);
        }
    }

    fn root(&mut self, root: &SyntaxNode, files: &mut Files) -> Option<(Part, Vec<Export>)> {
        let mut children = root.children();
        let block = children.next();
        let Some((block, words)) = block.map(|b| (b.clone(), header(&b))).filter(|(b, words)| {
            b.kind() == Block && words.len() == 2 && words[0] == "part" && words[1].starts_with('"')
        }) else {
            self.error("E0104", "a file starts with `part \"Name\" {`", 0..0);
            return None;
        };
        if let Some(extra) = children.next() {
            self.error("E0104", "a file contains a single part", node_span(&extra));
        }
        let mut part = Part {
            name: words[1].trim_matches('"').to_string(),
            material: None,
            params: Vec::new(),
            features: Vec::new(),
        };
        let mut exports = Vec::new();
        let mut seen = HashSet::new();
        for entry in block.children().skip_while(|c| c.kind() == Literal) {
            let word = tokens(&entry).next().map(|t| t.text().to_string()).unwrap_or_default();
            let key = match entry.kind() {
                Block if word != "params" => header(&entry).get(1).cloned().unwrap_or_default(),
                Assign => tokens(&entry).nth(1).map(|t| t.text().to_string()).unwrap_or_default(),
                Statement if word == "use" => tokens(&entry).last().map(|t| t.text().to_string()).unwrap_or_default(),
                _ => word.clone(),
            };
            if !key.is_empty() && !seen.insert(key.clone()) {
                self.error("E0106", format!("`{key}` is defined twice"), node_span(&entry));
            }
            match (entry.kind(), word.as_str()) {
                (Field, "units") => {
                    if let Some(value) = self.field_value(&entry).filter(|v| v.text() != "mm") {
                        self.error("E0103", "only `units: mm` is supported yet", node_span(&value));
                    }
                }
                (Field, "material") => part.material = self.field_value(&entry).and_then(|v| self.word(&v)),
                (Block, "params") => part.params.extend(self.params(&entry)),
                (Statement, "use") => part.params.extend(self.use_part(&entry, files)),
                (Assign, "export") => exports.extend(self.export(&entry)),
                (Block, _) => part.features.extend(self.feature(&entry, &word)),
                _ => self.unknown("entry", &word, node_span(&entry)),
            }
        }
        for export in &exports {
            if part.params.iter().any(|p| p.name == export.name) {
                self.error("E0106", format!("`{}` is already a parameter", export.name), export.span.clone());
            }
            if let HolePositions::CentersOf(face) = &export.at
                && let Err(e) = sketch_behind(&part, face)
            {
                self.errors.push(e);
            }
        }
        Some((part, exports))
    }

    fn export(&mut self, entry: &SyntaxNode) -> Option<Export> {
        let words: Vec<_> = tokens(entry).map(|t| t.text().to_string()).collect();
        let ([_, name, _], Some(value)) = (words.as_slice(), entry.first_child()) else {
            self.error("E0104", "write `export name = [(x, y)]` or `export name = centers_of(face)`", node_span(entry));
            return None;
        };
        Some(Export { name: name.clone(), span: node_span(entry), at: self.positions(&value)? })
    }

    fn field_value(&mut self, field: &SyntaxNode) -> Option<SyntaxNode> {
        field.first_child()
    }

    /// `use "box.part" as box`: the parameters of that part, already evaluated, named `box.wall`.
    fn use_part(&mut self, entry: &SyntaxNode, files: &mut Files) -> Vec<Param> {
        let span = node_span(entry);
        let words: Vec<_> = tokens(entry).map(|t| t.text().to_string()).collect();
        let file = entry.first_child().filter(|v| v.kind() == Literal && v.text().to_string().starts_with('"'));
        let (Some(file), [_, word, alias]) = (file, words.as_slice()) else {
            self.error("E0104", "write `use \"file.part\" as name`", span);
            return Vec::new();
        };
        if word != "as" {
            self.error("E0104", "write `use \"file.part\" as name`", span);
            return Vec::new();
        }
        self.used.push(alias.clone());
        let file = file.text().to_string();
        let file = file.trim_matches('"');
        let shared = match files.open(file) {
            Ok(shared) => shared,
            Err(e) => {
                match &files.cycle {
                    Some(circle) => self.error("E0108", format!("these parts use each other: {circle}"), span),
                    None => self.error("E0107", format!("cannot use `{file}`: {e}"), span),
                }
                return Vec::new();
            }
        };
        self.positions.extend(shared.positions.iter().map(|(name, at)| (format!("{alias}.{name}"), at.clone())));
        let param = |(name, value): &(String, f64)| Param {
            name: format!("{alias}.{name}"),
            value: Expr { kind: ExprKind::Number(*value), span: span.clone() },
        };
        shared.params.iter().map(param).collect()
    }

    fn params(&mut self, block: &SyntaxNode) -> Vec<Param> {
        let mut params: Vec<Param> = Vec::new();
        for entry in block.children() {
            let name = tokens(&entry).next().map(|t| t.text().to_string()).unwrap_or_default();
            if entry.kind() != Assign || tokens(&entry).count() != 2 {
                self.error("E0104", "expected `name = value`", node_span(&entry));
                continue;
            }
            if params.iter().any(|p| p.name == name) {
                self.error("E0106", format!("parameter `{name}` is defined twice"), node_span(&entry));
            }
            if let Some(value) = entry.first_child().and_then(|v| self.expr(&v)) {
                params.push(Param { name, value });
            }
        }
        params
    }

    fn feature(&mut self, block: &SyntaxNode, keyword: &str) -> Option<Feature> {
        let head = header_span(block);
        if !matches!(
            keyword,
            "sketch" | "extrude" | "fillet" | "chamfer" | "hole" | "combine" | "cut" | "revolve" | "shell"
        ) {
            self.unknown("feature", keyword, head);
            return None;
        }
        let words = header(block);
        if words.len() != 2 || words[1].starts_with(['"', '(']) {
            self.error("E0104", format!("write `{keyword} name {{`"), head);
            return None;
        }
        let mut fields = self.fields(block, &words[0], head.clone());
        let kind = match keyword {
            "sketch" => self.sketch(block, &mut fields).map(FeatureKind::Sketch),
            "extrude" => self.extrude(&mut fields).map(FeatureKind::Extrude),
            "cut" => self.cut(&mut fields).map(FeatureKind::Cut),
            "shell" => {
                let open_faces = self.required(&mut fields, "open_faces").and_then(|v| self.list(&v, Self::face));
                let thickness = self.required(&mut fields, "thickness").and_then(|v| self.expr(&v));
                let only = self.optional(&mut fields, "only_bodies_of").map(|v| self.reference(&v));
                let only = if let Some(only) = only { Some(only?) } else { None };
                let shell = open_faces.zip(thickness);
                shell.map(|(open_faces, thickness)| FeatureKind::Shell(Shell { open_faces, thickness, only }))
            }
            "revolve" => self.revolve(&mut fields).map(FeatureKind::Revolve),
            "combine" => self.combine(&mut fields).map(FeatureKind::Combine),
            "hole" => self.hole(&mut fields).map(FeatureKind::Hole),
            "fillet" => {
                let edges = self.required(&mut fields, "edges").and_then(|v| self.edges(&v));
                let radius = self.required(&mut fields, "radius").and_then(|v| self.expr(&v));
                edges.zip(radius).map(|(edges, radius)| FeatureKind::Fillet { edges, radius })
            }
            _ => {
                let edges = self.required(&mut fields, "edges").and_then(|v| self.edges(&v));
                let distance = self.required(&mut fields, "distance").and_then(|v| self.expr(&v));
                edges.zip(distance).map(|(edges, distance)| FeatureKind::Chamfer { edges, distance })
            }
        };
        self.no_other(fields);
        Some(Feature { name: words[1].clone(), span: head, kind: kind? })
    }

    /// Collects `name: value`. Only sketches may contain anything else.
    pub(crate) fn fields(&mut self, block: &SyntaxNode, owner: &str, owner_span: Span) -> Fields {
        let mut fields: Vec<(String, Span, SyntaxNode)> = Vec::new();
        for entry in block.children() {
            let Some(name) = tokens(&entry).next() else { continue };
            if entry.kind() != Field {
                if !matches!(owner, "sketch" | "repeat") {
                    self.unknown(&format!("entry in `{owner}`:"), name.text(), node_span(&entry));
                }
                continue;
            }
            let name_span = span(name.text_range());
            if fields.iter().any(|f| f.0 == name.text()) {
                self.error("E0106", format!("field `{}` is given twice", name.text()), name_span);
            } else if let Some(value) = entry.first_child() {
                fields.push((name.text().to_string(), name_span, value));
            }
        }
        Fields { owner: owner.to_string(), owner_span, fields }
    }

    /// Whatever was not taken is unknown.
    pub(crate) fn no_other(&mut self, fields: Fields) {
        for (name, span, _) in fields.fields {
            self.unknown(&format!("field in `{}`:", fields.owner), &name, span);
        }
    }

    pub(crate) fn optional(&mut self, fields: &mut Fields, name: &str) -> Option<SyntaxNode> {
        let index = fields.fields.iter().position(|f| f.0 == name)?;
        Some(fields.fields.remove(index).2)
    }

    pub(crate) fn required(&mut self, fields: &mut Fields, name: &str) -> Option<SyntaxNode> {
        let value = self.optional(fields, name);
        if value.is_none() {
            self.error("E0104", format!("`{}` needs a field `{name}`", fields.owner), fields.owner_span.clone());
        }
        value
    }

    /// A single word such as `PETG`.
    fn word(&mut self, value: &SyntaxNode) -> Option<String> {
        let word = name_of(value);
        if word.is_none() {
            self.error("E0105", format!("expected a word, found `{}`", value.text()), node_span(value));
        }
        word
    }

    /// Checks that a field has the only value we support.
    fn only(&mut self, name: &str, value: &SyntaxNode, supported: &str) -> Option<()> {
        if value.text() == supported {
            return Some(());
        }
        let message = format!("`{name}: {}` is not supported yet, only `{name}: {supported}`", value.text());
        self.error("E0103", message, node_span(value));
        None
    }

    fn extrude(&mut self, fields: &mut Fields) -> Option<Extrude> {
        let profile = self.required(fields, "profile");
        let body = self.body_choice(fields);
        // `up_to` replaces `distance` and `direction`, which are then unknown fields.
        let (extent, direction) = match self.optional(fields, "up_to") {
            Some(face) => (self.face(&face).map(Extent::UpTo), Some(Direction::Forward)),
            None => {
                let direction = self.direction(fields, [Direction::Forward, Direction::Backward]);
                let distance = self.required(fields, "distance").and_then(|v| self.expr(&v));
                (distance.map(Extent::Distance), direction)
            }
        };
        let profile = profile?;
        let profile_span = node_span(&profile);
        let profile = self.word(&profile)?;
        Some(Extrude { profile, profile_span, extent: extent?, direction: direction?, body: body? })
    }

    fn cut(&mut self, fields: &mut Fields) -> Option<Cut> {
        let profile = self.required(fields, "profile").and_then(|v| self.reference(&v));
        let depth = self.required(fields, "depth").and_then(|v| match v.text().to_string().as_str() {
            "through" => Some(CutDepth::Through),
            "through_next" => Some(CutDepth::ThroughNext),
            _ => self.expr(&v).map(CutDepth::Distance),
        });
        let given = fields.fields.iter().find(|f| f.0 == "direction").map(|f| f.1.clone());
        // Into the matter when the sketch is on a face.
        let direction = self.direction(fields, [Direction::Backward, Direction::Forward])?;
        match (&depth, given) {
            (Some(CutDepth::Through), Some(span)) => {
                self.error("E0104", "`depth: through` cuts on both sides: it takes no `direction`", span);
            }
            (Some(CutDepth::ThroughNext), Some(span)) if direction == Direction::Symmetric => {
                self.error("E0105", "`depth: through_next` goes one way only", span);
            }
            _ => {}
        }
        Some(Cut { profile: profile?, depth: depth?, direction })
    }

    fn revolve(&mut self, fields: &mut Fields) -> Option<Revolve> {
        let profile = self.required(fields, "profile").and_then(|v| self.reference(&v));
        let axis = self.required(fields, "axis").and_then(|v| {
            let axis = match v.text().to_string().as_str() {
                "X" => Axis::X,
                "Y" => Axis::Y,
                "Z" => Axis::Z,
                other => {
                    let message = format!("expected the axis `X`, `Y` or `Z`, found `{other}`");
                    self.error("E0105", message, node_span(&v));
                    return None;
                }
            };
            Some((axis, node_span(&v)))
        });
        let angle = self.optional(fields, "angle").map(|v| self.expr(&v));
        let body = self.body_choice(fields);
        let (axis, axis_span) = axis?;
        let angle = match angle {
            Some(angle) => Some(angle?),
            None => None,
        };
        Some(Revolve { profile: profile?, axis, axis_span, angle, body: body? })
    }

    /// `usual` when nothing is written, then `reverse`.
    fn direction(&mut self, fields: &mut Fields, [usual, reverse]: [Direction; 2]) -> Option<Direction> {
        let Some(value) = self.optional(fields, "direction") else { return Some(usual) };
        match value.text().to_string().as_str() {
            "symmetric" => Some(Direction::Symmetric),
            "reverse" => Some(reverse),
            other => {
                let message = format!("expected `symmetric` or `reverse`, found `{other}`");
                self.error("E0105", message, node_span(&value));
                None
            }
        }
    }

    /// `auto` (or nothing), `new`, `new "name"`, or the name of a body.
    fn body_choice(&mut self, fields: &mut Fields) -> Option<BodyChoice> {
        let Some(value) = self.optional(fields, "body") else { return Some(BodyChoice::Auto) };
        if value.kind() == New {
            let name = tokens(&value).last()?.text().trim_matches('"').to_string();
            // `target:` and `tools:` could not write another name.
            if lex(&name).iter().map(|t| t.0).ne([Ident]) {
                let message = "the name of a body is a single word of letters, digits and `_`";
                self.error("E0105", message, node_span(&value));
                return None;
            }
            return Some(BodyChoice::New(Some(name)));
        }
        let body = self.reference(&value)?;
        Some(match body.name.as_str() {
            "auto" => BodyChoice::Auto,
            "new" => BodyChoice::New(None),
            _ => BodyChoice::Existing(body),
        })
    }

    fn reference(&mut self, node: &SyntaxNode) -> Option<Reference> {
        Some(Reference { name: self.word(node)?, span: node_span(node) })
    }

    /// `[a, b]`, at least one.
    fn list<T>(&mut self, node: &SyntaxNode, item: impl Fn(&mut Self, &SyntaxNode) -> Option<T>) -> Option<Vec<T>> {
        if node.kind() == List && node.first_child().is_some() {
            return node.children().map(|n| item(self, &n)).collect();
        }
        self.error("E0105", format!("expected a list `[a, b]`, found `{}`", node.text()), node_span(node));
        None
    }

    fn combine(&mut self, fields: &mut Fields) -> Option<Combine> {
        let op = self.required(fields, "op").and_then(|v| match v.text().to_string().as_str() {
            "union" => Some(CombineOp::Union),
            "subtract" => Some(CombineOp::Subtract),
            "intersect" => Some(CombineOp::Intersect),
            other => {
                let message = format!("expected `union`, `subtract` or `intersect`, found `{other}`");
                self.error("E0105", message, node_span(&v));
                None
            }
        });
        let target = self.required(fields, "target").and_then(|v| self.reference(&v));
        let tools = self.required(fields, "tools").and_then(|v| self.list(&v, Self::reference));
        Some(Combine { op: op?, target: target?, tools: tools? })
    }

    fn hole(&mut self, fields: &mut Fields) -> Option<Hole> {
        let face = self.required(fields, "face").and_then(|v| self.face(&v));
        let at = self.required(fields, "at").and_then(|v| self.positions(&v));
        let size = self.required(fields, "size").map(|v| (v.text().to_string(), node_span(&v)));
        let fit = self.required(fields, "fit");
        let depth = self.optional(fields, "depth");
        let head = self.optional(fields, "head").map(|v| self.only("head", &v, "countersunk"));
        let (size, size_span) = size?;
        let fit = fit?;
        let sized = match fit.text().to_string().as_str() {
            "clearance" => clearance_diameter(&size).map(|d| (d, None)),
            "tap" => tap_diameter(&size).map(|d| (d, None)),
            "heat_insert" => heat_insert_hole(&size).map(|(d, depth)| (d, Some(depth))),
            other => {
                let message = format!("expected `clearance`, `tap` or `heat_insert`, found `{other}`");
                self.error("E0105", message, node_span(&fit));
                return None;
            }
        };
        let Some((diameter, usual_depth)) = sized else {
            let message = format!("unknown screw size `{size}` for `fit: {}`", fit.text());
            self.error("E0105", message, size_span);
            return None;
        };
        let depth = match (depth, usual_depth) {
            (Some(value), _) if value.text() == "through" => None,
            (Some(value), _) => Some(self.expr(&value)?),
            (None, Some(usual)) => Some(Expr { kind: ExprKind::Number(usual), span: node_span(&fit) }),
            (None, None) => {
                self.error("E0104", "`hole` needs a field `depth`", fields.owner_span.clone());
                return None;
            }
        };
        let countersink = match head {
            Some(supported) => {
                supported?;
                let head = countersink_diameter(&size);
                if head.is_none() {
                    self.error("E0105", format!("no countersunk head is known for `{size}`"), size_span);
                }
                Some(head?)
            }
            None => None,
        };
        Some(Hole { face: face?, at: at?, size, diameter, depth, countersink })
    }

    /// `centers_of(face)`, or what [`Self::points`] reads.
    fn positions(&mut self, node: &SyntaxNode) -> Option<HolePositions> {
        if node.kind() == Call
            && let [callee, face] = node.children().collect::<Vec<_>>().as_slice()
            && callee.text() == "centers_of"
        {
            return self.face(face).map(HolePositions::CentersOf);
        }
        self.points(node).map(HolePositions::Points)
    }

    /// `[(x, y), ..]`, or the positions that another part exports.
    pub(crate) fn points(&mut self, node: &SyntaxNode) -> Option<Vec<ExprPoint>> {
        if node.kind() != Member {
            return self.list(node, Self::point);
        }
        let name = compact(node);
        let Some(positions) = self.positions.get(&name) else {
            self.error("E0201", format!("no part used here exports positions named `{name}`"), node_span(node));
            return None;
        };
        let number = |value| Expr { kind: ExprKind::Number(value), span: node_span(node) };
        Some(positions.iter().map(|p| p.map(number)).collect())
    }

    pub(crate) fn face(&mut self, node: &SyntaxNode) -> Option<FaceQuery> {
        // `round.face(edge_between(a, b))`: the face that a fillet or a chamfer put in place of this edge.
        if let Some((feature, call, args)) = member_call(node)
            && call == "face"
            && let [edge] = args.as_slice()
            && let [callee, a, b] = edge.children().collect::<Vec<_>>().as_slice()
            && edge.kind() == Call
            && callee.text() == "edge_between"
        {
            let mut sides = [self.face(a)?.name, self.face(b)?.name];
            sides.sort_by_key(|s| s.to_string());
            let [a, b] = sides.map(Box::new);
            return Some(FaceQuery { name: FaceName { feature, role: FaceRole::Blend(a, b) }, span: node_span(node) });
        }
        // `h.bore[0]`, `h.floor[0]`: by the position of the hole in its list, from 0.
        if let [holes, index] = node.children().collect::<Vec<_>>().as_slice()
            && node.kind() == Index
            && let Some((feature, role, _)) = member_call(holes).filter(|_| holes.kind() == Member)
            && let Ok(index) = compact(index).parse()
            && let Some(role) = match role.as_str() {
                "bore" => Some(FaceRole::Bore(index)),
                "floor" => Some(FaceRole::Floor(index)),
                _ => None,
            }
        {
            return Some(FaceQuery { name: FaceName { feature, role }, span: node_span(node) });
        }
        let role = match member_call(node) {
            Some((feature, role, args)) => match (role.as_str(), args.as_slice()) {
                ("start", []) if node.kind() == Member => Some((feature, FaceRole::Start)),
                ("end", []) if node.kind() == Member => Some((feature, FaceRole::End)),
                // `side(a)`, `side(r.bottom)` for one side of a rectangle, `side(s[0])` in a `repeat`.
                ("side", [segment]) => {
                    let name = matches!(segment.kind(), Name | Member | Index).then(|| compact(segment));
                    name.map(|s| (feature, FaceRole::Side(s)))
                }
                ("inside", [face]) => Some((feature, FaceRole::Inside(Box::new(self.face(face)?.name)))),
                _ => None,
            },
            None => None,
        };
        let Some((feature, role)) = role else {
            let message = "only the faces `name.start`, `name.end`, `name.side(segment)`, `name.bore[0]`, \
                           `name.floor[0]`, `name.inside(face)` and `name.face(edge_between(a, b))` are supported yet";
            self.error("E0103", message, node_span(node));
            return None;
        };
        Some(FaceQuery { name: FaceName { feature, role }, span: node_span(node) })
    }

    /// `a + b` becomes two queries.
    fn edges(&mut self, node: &SyntaxNode) -> Option<Vec<EdgeQuery>> {
        let children: Vec<_> = node.children().collect();
        if node.kind() == Binary && tokens(node).all(|t| t.kind() == Plus) {
            let mut all = self.edges(&children[0])?;
            all.extend(self.edges(&children[1])?);
            return Some(all);
        }
        let span = node_span(node);
        if node.kind() == Call && children[0].text() == "edge_between" && children.len() == 3 {
            let (a, b) = (self.face(&children[1])?, self.face(&children[2])?);
            return Some(vec![EdgeQuery { kind: EdgeQueryKind::Between(a.name, b.name), span }]);
        }
        if node.kind() == Call && children[0].text() == "intersection_edges" && children.len() == 2 {
            return Some(vec![EdgeQuery { kind: EdgeQueryKind::Intersection(self.word(&children[1])?), span }]);
        }
        if let Some((feature, call, args)) = member_call(node)
            && let ("edges", [end]) = (call.as_str(), args.as_slice())
        {
            let role = match end.text().to_string().as_str() {
                "start" => Some(FaceRole::Start),
                "end" => Some(FaceRole::End),
                _ => None,
            };
            if let Some(role) = role {
                return Some(vec![EdgeQuery { kind: EdgeQueryKind::AllOf(FaceName { feature, role }), span }]);
            }
        }
        let message = "only `edge_between(face, face)`, `name.edges(start)`, `name.edges(end)` and \
                       `intersection_edges(name)` are supported yet";
        self.error("E0103", message, span);
        None
    }

    pub(crate) fn point(&mut self, node: &SyntaxNode) -> Option<ExprPoint> {
        let values: Vec<_> = node.children().collect();
        if node.kind() == Tuple
            && let [x, y] = values.as_slice()
        {
            let (x, y) = (self.expr(x), self.expr(y));
            return Some([x?, y?]);
        }
        self.error("E0105", format!("expected a point `(x, y)`, found `{}`", node.text()), node_span(node));
        None
    }

    pub(crate) fn expr(&mut self, node: &SyntaxNode) -> Option<Expr> {
        let children: Vec<_> = node.children().collect();
        let kind = match (node.kind(), children.as_slice()) {
            (Name, _) => ExprKind::Param(node.text().to_string()),
            (Literal, _) if tokens(node).all(|t| t.kind() == Number) => {
                ExprKind::Number(node.text().to_string().parse().ok()?)
            }
            (Unary, [value]) => ExprKind::Neg(Box::new(self.expr(value)?)),
            (Tuple, [value]) if value.kind() != Field => return self.expr(value),
            (Binary, [left, right]) => {
                let op = match tokens(node).next()?.kind() {
                    Plus => BinaryOp::Add,
                    Minus => BinaryOp::Sub,
                    Star => BinaryOp::Mul,
                    _ => BinaryOp::Div,
                };
                let (left, right) = (self.expr(left), self.expr(right));
                ExprKind::Binary(op, Box::new(left?), Box::new(right?))
            }
            (Member, [object]) => {
                let (name, object) = (compact(node), compact(object));
                if self.positions.contains_key(&name) {
                    self.error("E0105", format!("`{name}` is a list of positions, not a number"), node_span(node));
                    return None;
                }
                if !self.used.contains(&object) {
                    let message = format!("`{name}`: no part is named `{object}` here");
                    let hint = "`use \"file.part\" as name` above gives a name to another part";
                    self.errors.push(Diagnostic::new("E0201", message, node_span(node)).with_hint(hint));
                    return None;
                }
                ExprKind::Param(name)
            }
            _ => {
                self.error(
                    "E0105",
                    format!("expected a number or a calculation, found `{}`", node.text()),
                    node_span(node),
                );
                return None;
            }
        };
        Some(Expr { kind, span: node_span(node) })
    }
}
