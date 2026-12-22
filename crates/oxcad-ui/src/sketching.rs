//! Drawing a sketch with the mouse, without any screen: what the cursor snaps to, what each tool writes in the part,
//! and the steps of a drawing. Owned by the sketch agent.
//!
//! The drawing is solved here from the current text, at once: the rebuild comes later from another thread, and only
//! gives where the plane is. So the names used are never old ones, and a fast second click sees the first.

use crate::app::App;
use crate::camera::Camera;
use crate::session::{Refusal, Session, Slot};
use crate::words::{self, Lang, dimension, typed_number};
use oxcad_lang::{add_to_sketch, fresh_name, remove, set_value};
use oxcad_model::*;
use oxcad_sketch::{LARGEST, SolveError, drag, evaluate, regions, solve};
use std::collections::HashSet;

/// Closer than this (mm), two positions are the same.
const SAME: f64 = 1e-6;
/// An arc wider than this (mm) is a straight line for the hand that draws it.
const FLATTEST: f64 = 1e4;

pub struct Sketching {
    /// Internal name of the sketch.
    pub sketch: String,
    /// The text that `drawing` is about.
    text: String,
    pub drawing: Option<Drawing>,
    /// Why there is no drawing.
    pub wrong: Option<Diagnostic>,
    /// Where the plane is in the part; `None` until the first rebuild with this sketch.
    pub frame: Option<Frame>,
    /// How the drawing is on the screen now.
    pub board: Option<Board>,
    pub tool: Option<Tool>,
    pub element: Option<Element>,
    pub selected: Vec<Item>,
    pub note: Option<Note>,
    /// The number being typed in the view rather than in the bar.
    pub field: Option<Slot>,
}

/// Where the sketch plane is on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Board {
    pub frame: Frame,
    pub camera: Camera,
    /// Middle of the view.
    pub center: [f32; 2],
}

impl Board {
    pub fn screen(&self, p: Point2) -> [f32; 2] {
        let [x, y] = self.camera.show(&self.frame, p);
        [self.center[0] + x, self.center[1] + y]
    }

    pub fn plane(&self, at: [f32; 2]) -> Option<Point2> {
        self.camera.point_on(&self.frame, [at[0] - self.center[0], at[1] - self.center[1]])
    }

    /// How far from the cursor things are taken (mm).
    pub fn reach(&self) -> f64 {
        10. * f64::from(self.camera.scale)
    }

    /// Step of the light grid (mm): 1, 2 or 5 times a power of ten, never too tight on the screen.
    pub fn grid(&self) -> f64 {
        let least = 12. * f64::from(self.camera.scale);
        let ten = 10_f64.powf(least.log10().floor());
        [1., 2., 5.].into_iter().map(|n| n * ten).find(|step| *step >= least).unwrap_or(10. * ten)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Line,
    Rectangle,
    Circle,
    Arc,
    Dimension,
    Relation(Relation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Horizontal,
    Vertical,
    Perpendicular,
    Parallel,
    Equal,
    Tangent,
}

pub const TOOLS: [Tool; 5] = [Tool::Line, Tool::Rectangle, Tool::Circle, Tool::Arc, Tool::Dimension];
pub const RELATIONS: [Relation; 6] = [
    Relation::Horizontal,
    Relation::Vertical,
    Relation::Perpendicular,
    Relation::Parallel,
    Relation::Equal,
    Relation::Tangent,
];
pub const FINISH: (&str, &str) = ("Terminer l'esquisse", "Finish the sketch");

impl Tool {
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Tool::Line => ("Ligne", "Line"),
            Tool::Rectangle => ("Rectangle", "Rectangle"),
            Tool::Circle => ("Cercle", "Circle"),
            Tool::Arc => ("Arc", "Arc"),
            Tool::Dimension => ("Cote", "Dimension"),
            Tool::Relation(relation) => relation.name(),
        }
    }
}

impl Relation {
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Relation::Horizontal => ("Horizontal", "Horizontal"),
            Relation::Vertical => ("Vertical", "Vertical"),
            Relation::Perpendicular => ("Perpendiculaire", "Perpendicular"),
            Relation::Parallel => ("Parallèle", "Parallel"),
            Relation::Equal => ("Égal", "Equal"),
            Relation::Tangent => ("Tangent", "Tangent"),
        }
    }
}

/// Something of the sketch, by its internal name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Point(String),
    Curve(String),
    Constraint(String),
}

/// What is started and not in the part yet.
#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    /// The first point of a line, a rectangle, a circle or an arc. `first`: where the chain of lines began.
    From { first: Option<String>, place: Place },
    /// Both ends of an arc.
    Arc(Place, Place),
    /// What a dimension measures so far, and the number typed.
    Measure { items: Vec<Item>, text: String },
    /// The first curve of a relation between two.
    Relation(Item),
    /// A point held by the mouse, and how the drawing follows.
    Drag { point: usize, sketch: Box<Sketch<f64>> },
}

/// Something worth telling, never a mistake of the user.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// This point was written exactly there.
    Fixed,
    /// This point is held by the dimensions.
    Held,
    /// These curves are exact, the mouse does not change them.
    Exact,
    /// Part of a whole: not removed alone.
    Whole,
    /// The drawing already says so.
    Already,
    /// The three points are on a line.
    Flat,
    /// This relation is not for these curves.
    WrongCurves,
    NotANumber,
    Refused(Refusal),
}

impl From<Diagnostic> for Note {
    fn from(error: Diagnostic) -> Self {
        // [`written`] adds the text.
        Note::Refused((String::new(), error))
    }
}

/// A sketch of the current text, solved.
pub struct Drawing {
    /// As written, before solving.
    rough: Sketch<f64>,
    /// Solved, or as written when its constraints contradict each other.
    pub sketch: Sketch<f64>,
    pub freedom: usize,
    /// Constraints in excess.
    pub redundant: Vec<usize>,
    loose_points: Vec<bool>,
    loose_radii: Vec<bool>,
    pub conflict: Option<SolveError>,
    /// Why no feature can use it yet.
    pub open: Option<Diagnostic>,
    /// Points and curves before these are written one by one in the text; the others come from a `rect`.
    points: usize,
    curves: usize,
    /// The numbers of the exact shapes, and how they are drawn.
    pub shapes: Vec<(Slot, Gauge, f64)>,
}

/// How a dimension is drawn, in the sketch plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gauge {
    /// Between two points, beside them.
    Span(Point2, Point2),
    /// From a point to its foot on a line, then the end of the line that is the nearest to that foot.
    Foot(Point2, Point2, Point2),
    Diameter(Point2, f64),
    /// From the center to this point of the curve.
    Radius(Point2, Point2),
    /// Around a point, between two directions.
    Angle(Point2, Point2, Point2),
}

impl Drawing {
    pub fn new(part: &Part, name: &str) -> Result<Self, Diagnostic> {
        let values = Values::new(&part.params)?;
        let written = part.features.iter().find(|f| f.name == name);
        let Some(FeatureKind::Sketch(written)) = written.map(|f| &f.kind) else {
            return Err(Diagnostic::new("E0201", "this sketch is not in the part", 0..0));
        };
        let rough = evaluate(written, &values)?;
        let shapes = shapes(name, written, &values)?;
        let (points, curves) = (written.points.len(), written.curves.len());
        let mut drawing = match solve(&rough) {
            Ok(s) => Self {
                sketch: s.sketch,
                freedom: s.freedom,
                redundant: s.redundant,
                loose_points: s.loose_points,
                loose_radii: s.loose_radii,
                conflict: None,
                open: None,
                rough,
                points,
                curves,
                shapes,
            },
            Err(error) => Self {
                sketch: rough.clone(),
                freedom: 0,
                redundant: Vec::new(),
                loose_points: rough.points.iter().map(|p| !p.fixed).collect(),
                loose_radii: vec![false; rough.curves.len()],
                conflict: Some(error),
                open: None,
                rough,
                points,
                curves,
                shapes,
            },
        };
        drawing.open = regions(&drawing.sketch, Plane::XY.into()).err();
        Ok(drawing)
    }

    pub fn is_empty(&self) -> bool {
        self.sketch.points.is_empty() && self.sketch.curves.is_empty()
    }

    pub fn point(&self, name: &str) -> Option<usize> {
        self.sketch.points.iter().position(|p| p.name == name)
    }

    pub fn curve(&self, name: &str) -> Option<usize> {
        self.sketch.curves.iter().position(|c| c.name == name)
    }

    fn has(&self, item: &Item) -> bool {
        match item {
            Item::Point(name) => self.point(name).is_some(),
            Item::Curve(name) => self.curve(name).is_some(),
            Item::Constraint(name) => self.sketch.constraints.iter().any(|c| c.name == *name),
        }
    }

    pub fn is_loose(&self, item: &Item) -> bool {
        match item {
            Item::Point(name) => self.point(name).is_some_and(|p| self.loose_points[p]),
            Item::Curve(name) => self.curve(name).is_some_and(|c| {
                self.loose_radii[c] || ends(&self.sketch, c).into_iter().any(|p| self.loose_points[p])
            }),
            Item::Constraint(_) => false,
        }
    }

    /// The shape written as a whole that this belongs to: its numbers are its dimensions.
    fn shape_of(&self, item: &Item) -> Option<&Slot> {
        let (Item::Point(name) | Item::Curve(name)) = item else { return None };
        let whole = name.split('.').next()?;
        let mut slots = self.shapes.iter().map(|s| &s.0).filter(|s| matches!(s, Slot::Shape(_, n, _) if n == whole));
        let height = name.contains(".left") || name.contains(".right");
        slots.clone().find(|s| height && matches!(s, Slot::Shape(_, _, "size.y"))).or_else(|| slots.next())
    }

    /// The nearest point in reach, else the nearest curve.
    pub fn hit(&self, at: Point2, reach: f64) -> Option<Item> {
        if let Some(p) = self.nearest_point(at, reach) {
            return Some(Item::Point(self.sketch.points[p].name.clone()));
        }
        let (c, _) = self.nearest_curve(at, 0.7 * reach)?;
        Some(Item::Curve(self.sketch.curves[c].name.clone()))
    }

    fn nearest_point(&self, at: Point2, reach: f64) -> Option<usize> {
        let near = self.sketch.points.iter().enumerate().map(|(i, p)| (i, distance(p.at, at)));
        // The first one written wins between points at the same place.
        near.filter(|n| n.1 <= reach).reduce(|a, b| if b.1 < a.1 - SAME { b } else { a }).map(|n| n.0)
    }

    fn nearest_curve(&self, at: Point2, reach: f64) -> Option<(usize, Point2)> {
        let near = (0..self.sketch.curves.len()).map(|c| (c, nearest_on(&self.sketch, c, at)));
        near.filter(|n| distance(n.1, at) <= reach).min_by(|a, b| distance(a.1, at).total_cmp(&distance(b.1, at)))
    }
}

/// The numbers of the shapes written with exact numbers. Those of a `repeat` are shared: not changed from here.
fn shapes(sketch: &str, written: &Sketch, values: &Values) -> Result<Vec<(Slot, Gauge, f64)>, Diagnostic> {
    let slot = |name: &str, field| Slot::Shape(sketch.to_string(), name.to_string(), field);
    let mut shapes = Vec::new();
    for curve in written.curves.iter().filter(|c| !c.name.contains('[')) {
        if let SketchCurveKind::Circle { center, radius, fixed: true } = &curve.kind {
            let radius = values.eval(radius)?;
            let gauge = Gauge::Diameter(values.point(&written.points[*center].at)?, radius);
            shapes.push((slot(&curve.name, "diameter"), gauge, 2. * radius));
        }
    }
    for rect in written.rects.iter().filter(|r| !r.name.contains('[')) {
        let ([x, y], [w, h]) = (values.point(&rect.center)?, values.point(&rect.size)?);
        let (left, right, low, high) = (x - w / 2., x + w / 2., y - h / 2., y + h / 2.);
        shapes.push((slot(&rect.name, "size.x"), Gauge::Span([left, low], [right, low]), w));
        shapes.push((slot(&rect.name, "size.y"), Gauge::Span([right, low], [right, high]), h));
        if let Some(radius) = &rect.corner_radius {
            let r = values.eval(radius)?;
            let (center, out) = ([left + r, high - r], r / 2_f64.sqrt());
            let gauge = Gauge::Radius(center, [center[0] - out, center[1] + out]);
            shapes.push((slot(&rect.name, "corner_radius"), gauge, r));
        }
    }
    Ok(shapes)
}

/// Refuses a part whose sketch has a wrong dimension, or dimensions that contradict each other.
pub fn check(part: &Part, sketch: &str) -> Result<(), Diagnostic> {
    checked(part, sketch).map(|_| ())
}

fn checked(part: &Part, sketch: &str) -> Result<Drawing, Diagnostic> {
    let drawing = Drawing::new(part, sketch)?;
    if let Some(error) = drawing.conflict {
        return Err(error.diagnostic);
    }
    if let Some(p) = drawing.sketch.points.iter().find(|p| !p.at.iter().all(|v| v.abs() <= LARGEST)) {
        let message = format!("a position is at most {LARGEST} mm from the origin");
        return Err(Diagnostic::new("E0203", message, p.span.clone()).with_limit(LARGEST));
    }
    let is_huge = |kind: SketchCurveKind<f64>| match kind {
        SketchCurveKind::Circle { radius, .. } => 2. * radius > LARGEST,
        _ => false,
    };
    if let Some(c) = drawing.sketch.curves.iter().find(|c| is_huge(c.kind)) {
        let message = format!("a diameter is at most {LARGEST} mm");
        return Err(Diagnostic::new("E0203", message, c.span.clone()).with_limit(LARGEST));
    }
    Ok(drawing)
}

// ---- Geometry in the sketch plane ----

fn sub(a: Point2, b: Point2) -> Point2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: Point2, b: Point2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn distance(a: Point2, b: Point2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The points that place a curve.
fn ends(sketch: &Sketch<f64>, curve: usize) -> Vec<usize> {
    match sketch.curves[curve].kind {
        SketchCurveKind::Line { start, end } => vec![start, end],
        SketchCurveKind::Arc { start, end, center, .. } => vec![start, end, center],
        SketchCurveKind::Circle { center, .. } => vec![center],
    }
}

fn round(sketch: &Sketch<f64>, curve: usize) -> Option<(Point2, f64)> {
    match sketch.curves[curve].kind {
        SketchCurveKind::Line { .. } => None,
        SketchCurveKind::Arc { start, center, .. } => {
            let center = sketch.points[center].at;
            Some((center, distance(sketch.points[start].at, center)))
        }
        SketchCurveKind::Circle { center, radius, .. } => Some((sketch.points[center].at, radius)),
    }
}

/// Where an arc starts, and how much it turns from there; counter-clockwise is positive. A circle is a full turn.
fn turn(sketch: &Sketch<f64>, curve: usize) -> Option<(f64, f64)> {
    use std::f64::consts::TAU;
    let SketchCurveKind::Arc { start, end, center, ccw } = sketch.curves[curve].kind else { return Some((0., TAU)) };
    let angle = |p: usize| {
        let [x, y] = sub(sketch.points[p].at, sketch.points[center].at);
        y.atan2(x)
    };
    let (from, to) = (angle(start), angle(end));
    let sweep = (if ccw { to - from } else { from - to }).rem_euclid(TAU);
    Some((from, if ccw { sweep } else { -sweep }))
}

/// A curve as a line through points, to draw it.
pub fn outline(sketch: &Sketch<f64>, curve: usize) -> Vec<Point2> {
    let Some((center, radius)) = round(sketch, curve) else {
        return ends(sketch, curve).into_iter().map(|p| sketch.points[p].at).collect();
    };
    let (from, sweep) = turn(sketch, curve).expect("it is round");
    const STEPS: u32 = 72;
    (0..=STEPS).map(|i| around(center, radius, from + sweep * f64::from(i) / f64::from(STEPS))).collect()
}

fn around(center: Point2, radius: f64, angle: f64) -> Point2 {
    [center[0] + radius * angle.cos(), center[1] + radius * angle.sin()]
}

/// The middle of a curve, on it.
pub fn middle(sketch: &Sketch<f64>, curve: usize) -> Point2 {
    match round(sketch, curve) {
        None => {
            let [a, b] = [0, 1].map(|i| sketch.points[ends(sketch, curve)[i]].at);
            [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.]
        }
        Some((center, radius)) => {
            let (from, sweep) = turn(sketch, curve).expect("it is round");
            around(center, radius, from + sweep * 0.375)
        }
    }
}

fn nearest_on(sketch: &Sketch<f64>, curve: usize, at: Point2) -> Point2 {
    let Some((center, radius)) = round(sketch, curve) else {
        let [a, b] = [0, 1].map(|i| sketch.points[ends(sketch, curve)[i]].at);
        let (along, to) = (sub(b, a), sub(at, a));
        let length = along[0] * along[0] + along[1] * along[1];
        let t = if length > 0. { ((to[0] * along[0] + to[1] * along[1]) / length).clamp(0., 1.) } else { 0. };
        return [a[0] + t * along[0], a[1] + t * along[1]];
    };
    let [x, y] = sub(at, center);
    let on = around(center, radius, y.atan2(x));
    if is_on_arc(sketch, curve, on) {
        return on;
    }
    let ends = ends(sketch, curve);
    let [a, b] = [ends[0], ends[1]].map(|p| sketch.points[p].at);
    if distance(a, at) < distance(b, at) { a } else { b }
}

/// Whether a point of the whole circle is on the drawn part of it.
fn is_on_arc(sketch: &Sketch<f64>, curve: usize, p: Point2) -> bool {
    let (Some((center, _)), Some((from, sweep))) = (round(sketch, curve), turn(sketch, curve)) else { return true };
    let [x, y] = sub(p, center);
    let angle = (y.atan2(x) - from) * sweep.signum();
    angle.rem_euclid(std::f64::consts::TAU) <= sweep.abs()
}

/// Where a curve meets a level line (`axis` 1) or an upright one (`axis` 0), the nearest to `at`.
fn meet(sketch: &Sketch<f64>, curve: usize, axis: usize, value: f64, at: Point2) -> Option<Point2> {
    let point = |other: f64| if axis == 1 { [other, value] } else { [value, other] };
    match round(sketch, curve) {
        None => {
            let [a, b] = [0, 1].map(|i| sketch.points[ends(sketch, curve)[i]].at);
            let t = (value - a[axis]) / (b[axis] - a[axis]);
            // Not a number when the line is parallel.
            (0. ..=1.).contains(&t).then(|| point(a[1 - axis] + t * (b[1 - axis] - a[1 - axis])))
        }
        Some((center, radius)) => {
            let away = value - center[axis];
            let half = (radius * radius - away * away).max(0.).sqrt();
            let both = [center[1 - axis] - half, center[1 - axis] + half].map(point);
            let on = both.into_iter().filter(|p| away.abs() <= radius && is_on_arc(sketch, curve, *p));
            on.min_by(|a, b| distance(*a, at).total_cmp(&distance(*b, at)))
        }
    }
}

/// The center of the circle through three points, and whether the way from `a` to `b` by `by` is counter-clockwise.
pub fn arc_through(a: Point2, b: Point2, by: Point2) -> Option<(Point2, bool)> {
    let (u, v) = (sub(b, a), sub(by, a));
    let twice = 2. * cross(u, v);
    let (uu, vv) = (u[0] * u[0] + u[1] * u[1], v[0] * v[0] + v[1] * v[1]);
    let center = [(v[1] * uu - u[1] * vv) / twice, (u[0] * vv - v[0] * uu) / twice];
    // Written so that a value that is not a number is refused.
    (center[0].hypot(center[1]) <= FLATTEST).then(|| ([a[0] + center[0], a[1] + center[1]], twice < 0.))
}

// ---- What the cursor snaps to ----

#[derive(Debug, Clone, PartialEq)]
pub enum To {
    /// Only the light grid.
    Grid,
    Origin,
    Point(String),
    Curve(String),
    /// On a `rect`: the position only, the language has no constraint for it yet.
    Shape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Along {
    Horizontal,
    Vertical,
}

/// Where a click goes, shown before it.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub at: Point2,
    pub to: To,
    /// Level with the start of the line, or right above or below it.
    pub along: Option<Along>,
}

/// `from`: where the line being drawn starts.
pub fn snap(drawing: &Drawing, cursor: Point2, from: Option<Point2>, reach: f64, grid: f64) -> Place {
    let aligned = |at: Point2| {
        let [dx, dy] = sub(at, from?).map(f64::abs);
        match () {
            _ if dy <= SAME && dx > SAME => Some(Along::Horizontal),
            _ if dx <= SAME && dy > SAME => Some(Along::Vertical),
            _ => None,
        }
    };
    if let Some(p) = drawing.nearest_point(cursor, reach) {
        let SketchPoint { name, at, .. } = &drawing.sketch.points[p];
        let to = if p < drawing.points { To::Point(name.clone()) } else { To::Shape };
        return Place { at: *at, to, along: aligned(*at) };
    }
    if distance(cursor, [0., 0.]) <= reach {
        return Place { at: [0., 0.], to: To::Origin, along: aligned([0., 0.]) };
    }
    let near = 0.7 * reach;
    // The axis whose coordinate is the one of the start.
    let level = from.filter(|f| distance(*f, cursor) > reach).and_then(|f| {
        let [dx, dy] = sub(cursor, f).map(f64::abs);
        let axis = if dy <= dx { 1 } else { 0 };
        (dx.min(dy) <= near).then(|| (axis, f[axis]))
    });
    if let Some((c, on)) = drawing.nearest_curve(cursor, near) {
        let both = level.and_then(|(axis, value)| meet(&drawing.sketch, c, axis, value, cursor));
        let at = both.filter(|p| distance(*p, cursor) <= reach).unwrap_or(on);
        let to = if c < drawing.curves { To::Curve(drawing.sketch.curves[c].name.clone()) } else { To::Shape };
        return Place { at, to, along: aligned(at) };
    }
    let mut at = cursor.map(|v| (v / grid).round() * grid + 0.);
    if let Some((axis, value)) = level {
        at[axis] = value;
    }
    Place { at, to: To::Grid, along: aligned(at) }
}

/// The radius that the cursor gives to a circle.
pub fn radius_to(center: Point2, cursor: Point2, grid: f64) -> f64 {
    ((distance(center, cursor) / grid).round() * grid).max(grid)
}

// ---- What the tools write ----

/// At most 4 decimals.
fn number(value: f64) -> String {
    format!("{}", (value * 1e4).round() / 1e4 + 0.)
}

fn position([x, y]: Point2) -> String {
    format!("({}, {})", number(x), number(y))
}

/// Changes to one sketch in a row: only the last text goes in the part, as one step to undo.
pub struct Draft<'a> {
    pub text: String,
    sketch: &'a str,
    read: &'a dyn Fn(&str) -> Result<Part, Diagnostic>,
}

impl<'a> Draft<'a> {
    pub fn new(text: &str, sketch: &'a str, read: &'a dyn Fn(&str) -> Result<Part, Diagnostic>) -> Self {
        Self { text: text.to_string(), sketch, read }
    }

    fn checked(&self) -> Result<Drawing, Diagnostic> {
        checked(&(self.read)(&self.text)?, self.sketch)
    }

    fn entry(&mut self, stem: &str, write: impl FnOnce(&str) -> String) -> Result<String, Diagnostic> {
        let name = fresh_name(&self.text, Some(self.sketch), stem);
        self.text = add_to_sketch(&self.text, self.sketch, &[write(&name)], &[])?;
        Ok(name)
    }

    fn constraint(&mut self, stem: &str, call: String) -> Result<(), Diagnostic> {
        let name = fresh_name(&self.text, Some(self.sketch), stem);
        self.text = add_to_sketch(&self.text, self.sketch, &[], &[(name, call)])?;
        Ok(())
    }

    /// A constraint that nobody asked for in so many words: left out when the drawing says it already, or cannot.
    fn hint(&mut self, call: String) -> Result<(), Diagnostic> {
        let before = (self.text.clone(), self.checked().map_or(0, |d| d.redundant.len()));
        self.constraint("c", call)?;
        if self.checked().map_or(true, |d| d.redundant.len() > before.1) {
            self.text = before.0;
        }
        Ok(())
    }

    /// The name of the point at a place: the one that is there, or a new one.
    fn point(&mut self, place: &Place) -> Result<String, Diagnostic> {
        let on = match &place.to {
            // `line l1 from a.end` does not exist: the points of a `path` have no name of their own.
            To::Point(name) if !name.contains('.') => return Ok(name.clone()),
            To::Origin => return self.entry("origin", |name| format!("point {name} at (0, 0)")),
            To::Point(name) | To::Curve(name) => Some(name),
            To::Grid | To::Shape => None,
        };
        let point = self.entry("p", |name| format!("point {name} near {}", position(place.at)))?;
        if let Some(on) = on {
            self.hint(format!("coincident({point}, {on})"))?;
        }
        Ok(point)
    }

    fn segment(&mut self, start: &str, end: &str, along: Option<Along>) -> Result<(), Diagnostic> {
        let line = self.entry("l", |name| format!("line {name} from {start} to {end}"))?;
        match along {
            Some(Along::Horizontal) => self.hint(format!("horizontal({line})")),
            Some(Along::Vertical) => self.hint(format!("vertical({line})")),
            None => Ok(()),
        }
    }

    /// Returns the names of both ends.
    pub fn line(&mut self, start: &Place, end: &Place) -> Result<[String; 2], Diagnostic> {
        let ends = [self.point(start)?, self.point(end)?];
        self.segment(&ends[0], &ends[1], end.along)?;
        Ok(ends)
    }

    /// From one corner to the opposite one.
    pub fn rectangle(&mut self, a: &Place, c: &Place) -> Result<(), Diagnostic> {
        let near = |at| Place { at, to: To::Grid, along: None };
        let (b, d) = (near([c.at[0], a.at[1]]), near([a.at[0], c.at[1]]));
        let [a, b, c, d] = [self.point(a)?, self.point(&b)?, self.point(c)?, self.point(&d)?];
        for (start, end, along) in [
            (&a, &b, Along::Horizontal),
            (&b, &c, Along::Vertical),
            (&c, &d, Along::Horizontal),
            (&d, &a, Along::Vertical),
        ] {
            self.segment(start, end, Some(along))?;
        }
        Ok(())
    }

    pub fn circle(&mut self, center: &Place, radius: f64) -> Result<(), Diagnostic> {
        let center = self.point(center)?;
        self.entry("c", |name| format!("circle {name} center {center} radius near {}", number(radius))).map(|_| ())
    }

    pub fn arc(&mut self, start: &Place, end: &Place, center: Point2, ccw: bool) -> Result<(), Diagnostic> {
        // Always written counter-clockwise.
        let (start, end) = if ccw { (start, end) } else { (end, start) };
        let (start, end) = (self.point(start)?, self.point(end)?);
        let center = self.point(&Place { at: center, to: To::Grid, along: None })?;
        self.entry("a", |name| format!("arc {name} from {start} to {end} center {center} ccw")).map(|_| ())
    }

    /// Writes the positions that changed: the next solve starts from what is shown.
    fn settle(&mut self, drawing: &Drawing, to: &Sketch<f64>) -> Result<(), Diagnostic> {
        let differs = |a: f64, b: f64| (a - b).abs() > 5e-5;
        for (was, now) in drawing.rough.points.iter().zip(&to.points).filter(|p| !p.0.fixed) {
            if differs(was.at[0], now.at[0]) || differs(was.at[1], now.at[1]) {
                let block = format!("{}.{}", self.sketch, now.name);
                self.text = set_value(&self.text, &block, "near", &position(now.at))?;
            }
        }
        for (was, now) in drawing.rough.curves.iter().zip(&to.curves) {
            if let (SketchCurveKind::Circle { radius: was, fixed: false, .. }, SketchCurveKind::Circle { radius, .. }) =
                (was.kind, now.kind)
                && differs(was, radius)
            {
                let block = format!("{}.{}", self.sketch, now.name);
                self.text = set_value(&self.text, &block, "radius", &number(radius))?;
            }
        }
        Ok(())
    }
}

/// A constraint as the text has it.
fn call(sketch: &Sketch<f64>, kind: &ConstraintKind<f64>) -> String {
    use ConstraintKind::*;
    let point = |p: usize| &sketch.points[p].name;
    let curve = |c: usize| &sketch.curves[c].name;
    match *kind {
        Coincident { a, b } => format!("coincident({}, {})", point(a), point(b)),
        OnCurve { point: p, curve: c } => format!("coincident({}, {})", point(p), curve(c)),
        Horizontal { line } => format!("horizontal({})", curve(line)),
        Vertical { line } => format!("vertical({})", curve(line)),
        Parallel { a, b } => format!("parallel({}, {})", curve(a), curve(b)),
        Perpendicular { a, b } => format!("perpendicular({}, {})", curve(a), curve(b)),
        Equal { a, b } => format!("equal({}, {})", curve(a), curve(b)),
        Tangent { a, b } => format!("tangent({}, {})", curve(a), curve(b)),
        Concentric { a, b } => format!("concentric({}, {})", curve(a), curve(b)),
        Midpoint { point: p, line } => format!("midpoint({}, {})", point(p), curve(line)),
        Symmetric { a, b, line } => format!("symmetric({}, {}, {})", point(a), point(b), curve(line)),
        Distance { a, b, value } => format!("distance({}, {}, {})", point(a), point(b), number(value)),
        LineDistance { point: p, line, value } => {
            format!("distance({}, {}, {})", point(p), curve(line), number(value))
        }
        Length { line, value } => format!("length({}, {})", curve(line), number(value)),
        Radius { round, value } => format!("radius({}, {})", curve(round), number(value)),
        Diameter { round, value } => format!("diameter({}, {})", curve(round), number(value)),
        Angle { a, b, value } => format!("angle({}, {}, {})", curve(a), curve(b), number(value)),
    }
}

/// The dimension between these things, with its present value; `None` when there is none.
pub fn measure(drawing: &Drawing, items: &[Item]) -> Option<ConstraintKind<f64>> {
    use ConstraintKind::*;
    let sketch = &drawing.sketch;
    let point = |name: &str| drawing.point(name).filter(|p| *p < drawing.points);
    let curve = |name: &str| drawing.curve(name).filter(|c| *c < drawing.curves);
    let is_line = |c: usize| round(sketch, c).is_none();
    let kind = match items {
        [Item::Curve(c)] => {
            let c = curve(c)?;
            match (round(sketch, c), sketch.curves[c].kind) {
                (None, _) => {
                    let ends = ends(sketch, c);
                    Length { line: c, value: distance(sketch.points[ends[0]].at, sketch.points[ends[1]].at) }
                }
                (Some((_, radius)), SketchCurveKind::Arc { .. }) => Radius { round: c, value: radius },
                (Some((_, radius)), _) => Diameter { round: c, value: 2. * radius },
            }
        }
        [Item::Point(a), Item::Point(b)] => {
            let (a, b) = (point(a)?, point(b)?);
            Distance { a, b, value: distance(sketch.points[a].at, sketch.points[b].at) }
        }
        [Item::Point(p), Item::Curve(c)] | [Item::Curve(c), Item::Point(p)] => {
            let (point, line) = (point(p)?, curve(c).filter(|c| is_line(*c))?);
            LineDistance { point, line, value: from_line(sketch, line, sketch.points[point].at) }
        }
        [Item::Curve(a), Item::Curve(b)] => {
            let (a, b) = (curve(a).filter(|c| is_line(*c))?, curve(b).filter(|c| is_line(*c))?);
            let (_, u, v) = corner(sketch, a, b);
            let sine = cross(u, v) / (u[0].hypot(u[1]) * v[0].hypot(v[1]));
            if sine.abs() < 1e-6 {
                let point = ends(sketch, a)[0];
                LineDistance { point, line: b, value: from_line(sketch, b, sketch.points[point].at) }
            } else {
                Angle { a, b, value: cross(u, v).abs().atan2(u[0] * v[0] + u[1] * v[1]).to_degrees() }
            }
        }
        _ => return None,
    };
    // Points at the same place, or a point of the line itself.
    value(&kind).filter(|v| *v > SAME).map(|_| kind)
}

fn from_line(sketch: &Sketch<f64>, line: usize, p: Point2) -> f64 {
    let [a, b] = [0, 1].map(|i| sketch.points[ends(sketch, line)[i]].at);
    cross(sub(b, a), sub(p, a)).abs() / distance(a, b)
}

/// Where two lines meet, and the directions that an angle between them is measured from: leaving their common point,
/// or from start to end when they have none.
fn corner(sketch: &Sketch<f64>, a: usize, b: usize) -> (Point2, Point2, Point2) {
    let ([a, b], [c, d]) = {
        let (first, second) = (ends(sketch, a), ends(sketch, b));
        ([first[0], first[1]], [second[0], second[1]])
    };
    let joined = |p: usize, q: usize| {
        let held = |k: &ConstraintKind<f64>| matches!(*k, ConstraintKind::Coincident { a, b } if (a, b) == (p, q) || (a, b) == (q, p));
        p == q || sketch.constraints.iter().any(|c| held(&c.kind))
    };
    let at = |p: usize| sketch.points[p].at;
    let (mut u, mut v) = (sub(at(b), at(a)), sub(at(d), at(c)));
    for (p, q, back) in [(a, c, [false, false]), (a, d, [false, true]), (b, c, [true, false]), (b, d, [true, true])] {
        if joined(p, q) {
            u = if back[0] { [-u[0], -u[1]] } else { u };
            v = if back[1] { [-v[0], -v[1]] } else { v };
            return (at(p), u, v);
        }
    }
    let t = cross(sub(at(c), at(a)), v) / cross(u, v);
    let meeting = [at(a)[0] + t * u[0], at(a)[1] + t * u[1]];
    (if t.is_finite() { meeting } else { at(a) }, u, v)
}

fn value(kind: &ConstraintKind<f64>) -> Option<f64> {
    let mut kind = *kind;
    value_mut(&mut kind).copied()
}

fn value_mut(kind: &mut ConstraintKind<f64>) -> Option<&mut f64> {
    use ConstraintKind::*;
    match kind {
        Distance { value, .. }
        | LineDistance { value, .. }
        | Length { value, .. }
        | Radius { value, .. }
        | Diameter { value, .. }
        | Angle { value, .. } => Some(value),
        _ => None,
    }
}

/// How a dimension is drawn, and its value.
pub fn gauge(sketch: &Sketch<f64>, kind: &ConstraintKind<f64>) -> Option<(Gauge, f64)> {
    use ConstraintKind::*;
    let at = |p: usize| sketch.points[p].at;
    let gauge = match *kind {
        Length { line, .. } => Gauge::Span(at(ends(sketch, line)[0]), at(ends(sketch, line)[1])),
        Distance { a, b, .. } => Gauge::Span(at(a), at(b)),
        LineDistance { point, line, .. } => {
            let (p, a, b) = (at(point), at(ends(sketch, line)[0]), at(ends(sketch, line)[1]));
            let along = sub(b, a);
            let to = sub(p, a);
            let t = (to[0] * along[0] + to[1] * along[1]) / (along[0] * along[0] + along[1] * along[1]);
            let on = |t: f64| [a[0] + t * along[0], a[1] + t * along[1]];
            Gauge::Foot(p, on(t), on(t.clamp(0., 1.)))
        }
        Diameter { round: c, .. } => {
            let (center, radius) = round(sketch, c)?;
            Gauge::Diameter(center, radius)
        }
        Radius { round: c, .. } => Gauge::Radius(round(sketch, c)?.0, middle(sketch, c)),
        Angle { a, b, .. } => {
            let (at, u, v) = corner(sketch, a, b);
            Gauge::Angle(at, u, v)
        }
        _ => return None,
    };
    Some((gauge, value(kind)?))
}

/// A relation between these curves; `Ok(None)` while one is missing.
fn relate(drawing: &Drawing, relation: Relation, items: &[&Item]) -> Result<Option<ConstraintKind<f64>>, Note> {
    use ConstraintKind::*;
    let mut curves = Vec::new();
    for item in items {
        let Item::Curve(name) = item else { return Err(Note::WrongCurves) };
        curves.push(drawing.curve(name).filter(|c| *c < drawing.curves).ok_or(Note::Exact)?);
    }
    let is_round: Vec<bool> = curves.iter().map(|c| round(&drawing.sketch, *c).is_some()).collect();
    Ok(Some(match (relation, &curves[..], &is_round[..]) {
        (Relation::Horizontal, &[line], [false]) => Horizontal { line },
        (Relation::Vertical, &[line], [false]) => Vertical { line },
        (Relation::Equal | Relation::Tangent, [_], _) => return Ok(None),
        (Relation::Perpendicular | Relation::Parallel, [_], [false]) => return Ok(None),
        (_, [a, b], _) if a == b => return Ok(None),
        (Relation::Perpendicular, &[a, b], [false, false]) => Perpendicular { a, b },
        (Relation::Parallel, &[a, b], [false, false]) => Parallel { a, b },
        (Relation::Equal, &[a, b], [x, y]) if x == y => Equal { a, b },
        (Relation::Tangent, &[a, b], [x, y]) if *x || *y => Tangent { a, b },
        _ => return Err(Note::WrongCurves),
    }))
}

// ---- The steps of a drawing ----

/// Opens a sketch of the part for drawing. The functions after it are hidden meanwhile.
pub fn start(app: &mut App, sketch: &str) {
    if app.session.question().is_some() {
        return;
    }
    (app.session.editing, app.session.selection, app.session.refused, app.refused) = (None, None, None, None);
    app.session.show_until(Some(sketch.to_string()));
    app.sketching = Some(Sketching {
        sketch: sketch.to_string(),
        text: String::new(),
        drawing: None,
        wrong: None,
        frame: None,
        board: None,
        tool: None,
        element: None,
        selected: Vec::new(),
        note: None,
        field: None,
    });
    refresh(app);
}

/// Leaves the sketch, which is already in the part.
pub fn finish(app: &mut App) {
    // A question waits for its answer.
    if app.commit_typing() && app.session.question().is_none() {
        leave(app);
    }
}

fn leave(app: &mut App) {
    app.session.refused = None;
    app.session.show_until(None);
    app.sketching = None;
}

/// Escape: forgets the line being drawn or what is chosen, then the tool, then leaves the sketch.
pub fn back(app: &mut App) {
    if app.session.question().is_some() {
        return app.session.back();
    }
    app.session.refused = None;
    let Some(s) = &mut app.sketching else { return };
    s.note = None;
    if s.element.take().is_some() {
        return;
    }
    if !s.selected.is_empty() {
        s.selected.clear();
    } else if s.tool.take().is_none() {
        finish(app);
    }
}

/// What the search of tools offers in a sketch, in French and in English.
pub fn tools(_app: &App) -> Vec<(&'static str, &'static str)> {
    TOOLS.into_iter().chain(RELATIONS.map(Tool::Relation)).map(Tool::name).chain([FINISH]).collect()
}

/// `tool`: its place in [`tools`].
pub fn choose(app: &mut App, tool: usize) {
    match TOOLS.into_iter().chain(RELATIONS.map(Tool::Relation)).nth(tool) {
        Some(tool) => set_tool(app, Some(tool)),
        None => finish(app),
    }
}

pub fn set_tool(app: &mut App, tool: Option<Tool>) {
    if !app.commit_typing() || app.session.question().is_some() {
        return;
    }
    app.session.refused = None;
    if let Some(s) = &mut app.sketching {
        (s.tool, s.element, s.note) = (tool, None, None);
        s.selected.clear();
    }
}

/// Follows the part: called at each frame and after each change.
pub fn refresh(app: &mut App) {
    let App { sketching, session, fit, .. } = app;
    let (Some(s), Some(document)) = (sketching.as_mut(), session.document.as_ref()) else { return };
    if s.text != document.text() {
        s.text = document.text().to_string();
        let drawing = document.part().map_err(Clone::clone).and_then(|part| Drawing::new(part, &s.sketch));
        (s.drawing, s.wrong) = match drawing {
            Ok(drawing) => (Some(drawing), None),
            Err(error) => (None, Some(error)),
        };
        s.forget_missing();
        // Undone up to before it existed.
        if session.part().is_some() && session.feature(&s.sketch).is_none() {
            return leave(app);
        }
    }
    if let Some(scene) = session.scene.as_ref().filter(|_| session.is_up_to_date())
        && let Some(built) = scene.sketches.iter().find(|b| b.name == s.sketch)
        && s.frame != Some(built.frame)
    {
        *fit |= s.frame.is_none();
        s.frame = Some(built.frame);
    }
}

impl Sketching {
    /// After an undo, what was started may hold on to something that is gone.
    fn forget_missing(&mut self) {
        let Some(drawing) = &self.drawing else {
            self.element = None;
            return self.selected.clear();
        };
        self.selected.retain(|item| drawing.has(item));
        let now = |place: &mut Place| match &place.to {
            // The solver may have moved it.
            To::Point(name) => drawing.point(name).map(|p| place.at = drawing.sketch.points[p].at).is_some(),
            To::Curve(name) => drawing.curve(name).is_some(),
            To::Grid | To::Origin | To::Shape => true,
        };
        let stays = match &mut self.element {
            Some(Element::From { place, .. }) => now(place),
            Some(Element::Arc(a, b)) => now(a) && now(b),
            Some(Element::Relation(item)) => drawing.has(item),
            Some(Element::Measure { .. } | Element::Drag { .. }) | None => false,
        };
        if !stays {
            self.element = None;
        }
    }

    /// The constraint being set up, for the preview.
    pub fn measured(&self) -> Option<ConstraintKind<f64>> {
        let Some(Element::Measure { items, .. }) = &self.element else { return None };
        measure(self.drawing.as_ref()?, items)
    }
}

pub fn not_a_number(app: &mut App) {
    note(app, Note::NotANumber);
}

fn note(app: &mut App, note: Note) {
    if let Some(s) = &mut app.sketching {
        s.note = Some(note);
    }
}

/// What the last action has to tell.
pub fn note_words(app: &App) -> Option<String> {
    let lang = app.lang;
    let refused = |(text, error): &Refusal| {
        let part = app.session.document.as_ref()?.read(text);
        Some(words::error(lang, text, part.as_ref().ok(), error))
    };
    if let Some(refusal) = &app.session.refused {
        return refused(refusal);
    }
    let text = match app.sketching.as_ref()?.note.as_ref()? {
        Note::Refused(refusal) => return refused(refusal),
        Note::Fixed => lang.t(
            "Ce point a une position exacte : la souris ne le déplace pas.",
            "This point has an exact position: the mouse does not move it.",
        ),
        Note::Held => lang.t(
            "Ce point est déjà tenu par les cotes : changez une cote pour le déplacer.",
            "This point is already held by the dimensions: change one of them to move it.",
        ),
        Note::Exact => lang.t(
            "Ce trait a une position exacte : rien à régler de plus dessus.",
            "This line has an exact position: there is nothing more to set on it.",
        ),
        Note::Whole => lang.t(
            "Ce trait fait partie d'un ensemble : il ne s'enlève pas tout seul.",
            "This line is part of a whole: it cannot be removed alone.",
        ),
        Note::Already => {
            lang.t("Le dessin l'impose déjà : rien à ajouter.", "The drawing already says so: nothing to add.")
        }
        Note::Flat => lang.t(
            "Ces trois points sont alignés : écartez le dernier pour faire un arc.",
            "These three points are on a line: move the last one away to make an arc.",
        ),
        Note::WrongCurves => {
            lang.t("Cette relation ne va pas avec ces traits.", "This relation does not go with these lines.")
        }
        Note::NotANumber => lang.t("Ce n'est pas un nombre. Exemple : 12,5", "This is not a number. Example: 12.5"),
    };
    Some(text.into())
}

/// Changes the sketch as one step to undo. What does not hold is told and leaves the part as it was.
fn commit<T>(app: &mut App, change: impl FnOnce(&mut Draft, &Drawing) -> Result<T, Note>) -> Option<T> {
    let App { sketching: Some(Sketching { sketch, drawing: Some(drawing), .. }), session, .. } = app else {
        return None;
    };
    let result = written(session, sketch, drawing, change).and_then(|(text, value)| {
        session.apply(text)?;
        Ok(value)
    });
    match result {
        Ok(value) => {
            refresh(app);
            Some(value)
        }
        Err(why) => {
            note(app, why);
            None
        }
    }
}

fn written<T>(
    session: &Session,
    sketch: &str,
    drawing: &Drawing,
    change: impl FnOnce(&mut Draft, &Drawing) -> Result<T, Note>,
) -> Result<(String, T), Note> {
    let document = session.document.as_ref().expect("a sketch is drawn in a part");
    let read = |text: &str| document.read(text);
    let mut draft = Draft::new(document.text(), sketch, &read);
    let result = draft.settle(drawing, &drawing.sketch).map_err(Note::from).and_then(|()| {
        let value = change(&mut draft, drawing)?;
        // A drawing that was already in conflict has to be mended step by step.
        if drawing.conflict.is_none() {
            draft.checked()?;
        }
        Ok(value)
    });
    match result {
        Ok(value) => Ok((draft.text, value)),
        Err(Note::Refused((_, error))) => Err(Note::Refused((draft.text, error))),
        Err(note) => Err(note),
    }
}

/// Writes a constraint that the user asked for. Says whether it is in the part.
fn constrain(app: &mut App, stem: &str, kind: ConstraintKind<f64>) -> bool {
    commit(app, |draft, drawing| {
        draft.constraint(stem, call(&drawing.sketch, &kind))?;
        let is_exact = |c: usize| ends(&drawing.sketch, c).into_iter().all(|p| drawing.sketch.points[p].fixed);
        let exact = match kind {
            ConstraintKind::Horizontal { line } | ConstraintKind::Vertical { line } => is_exact(line),
            ConstraintKind::Length { line, .. } => is_exact(line),
            _ => false,
        };
        if exact {
            return Err(Note::Exact);
        }
        if drawing.conflict.is_none() && draft.checked()?.redundant.len() > drawing.redundant.len() {
            return Err(Note::Already);
        }
        Ok(())
    })
    .is_some()
}

/// A click in the sketch plane. `over`: the number or the mark under the cursor. `more`: adds to what is chosen.
pub fn click(app: &mut App, at: Point2, over: Option<Item>, more: bool) {
    if !app.commit_typing() {
        return;
    }
    refresh(app);
    if app.session.question().is_some() {
        return;
    }
    app.session.refused = None;
    let Some(s) = &mut app.sketching else { return };
    s.note = None;
    let (Some(drawing), Some(board)) = (&s.drawing, &s.board) else { return };
    let (reach, grid) = (board.reach(), board.grid());
    let hit = over.or_else(|| drawing.hit(at, reach));
    let from = match (&s.tool, &s.element) {
        (Some(Tool::Line), Some(Element::From { place, .. })) => Some(place.at),
        _ => None,
    };
    let place = snap(drawing, at, from, reach, grid);
    match (s.tool, s.element.clone()) {
        (None, _) => {
            if !more {
                s.selected.clear();
            }
            if let Some(item) = hit {
                match s.selected.iter().position(|i| *i == item) {
                    Some(i) => _ = s.selected.remove(i),
                    None => s.selected.push(item),
                }
            }
        }
        (Some(Tool::Line | Tool::Rectangle | Tool::Circle | Tool::Arc), None) => {
            s.element = Some(Element::From { first: None, place });
        }
        (Some(Tool::Line), Some(Element::From { first, place: from })) => {
            if distance(from.at, place.at) <= SAME {
                return;
            }
            if let Some([start, end]) = commit(app, |draft, _| Ok(draft.line(&from, &place)?)) {
                let first = first.unwrap_or(start);
                let closed = first == end;
                let next = Place { at: place.at, to: To::Point(end), along: None };
                if let Some(s) = &mut app.sketching {
                    s.element = (!closed).then_some(Element::From { first: Some(first), place: next });
                    // The solver may have moved it a little.
                    s.forget_missing();
                }
            }
        }
        (Some(Tool::Rectangle), Some(Element::From { place: from, .. })) => {
            let size = sub(place.at, from.at);
            if size[0].abs() > SAME && size[1].abs() > SAME {
                done(app, |draft, _| Ok(draft.rectangle(&from, &place)?));
            }
        }
        (Some(Tool::Circle), Some(Element::From { place: center, .. })) => {
            let radius = radius_to(center.at, at, grid);
            done(app, |draft, _| Ok(draft.circle(&center, radius)?));
        }
        (Some(Tool::Arc), Some(Element::From { place: from, .. })) => {
            if distance(from.at, place.at) > SAME {
                s.element = Some(Element::Arc(from, place));
            }
        }
        (Some(Tool::Arc), Some(Element::Arc(start, end))) => match arc_through(start.at, end.at, at) {
            Some((center, ccw)) => done(app, |draft, _| Ok(draft.arc(&start, &end, center, ccw)?)),
            None => s.note = Some(Note::Flat),
        },
        (Some(Tool::Dimension), _) => match hit {
            Some(item) => pick(app, item),
            None => enter_measure(app),
        },
        (Some(Tool::Relation(relation)), first) => {
            // Beside everything: nothing to say.
            let Some(item) = hit else { return };
            let mut items = Vec::new();
            if let Some(Element::Relation(first)) = &first {
                items.push(first);
            }
            items.push(&item);
            match relate(drawing, relation, &items) {
                Ok(Some(kind)) => {
                    s.element = None;
                    constrain(app, "c", kind);
                }
                Ok(None) => s.element = Some(Element::Relation(item)),
                Err(why) => s.note = Some(why),
            }
        }
        // The elements of another tool: they are forgotten when it changes.
        _ => s.element = None,
    }
}

/// An element that ends with this click.
fn done(app: &mut App, change: impl FnOnce(&mut Draft, &Drawing) -> Result<(), Note>) {
    if commit(app, change).is_some()
        && let Some(s) = &mut app.sketching
    {
        s.element = None;
    }
}

/// Something is clicked to be measured.
fn pick(app: &mut App, item: Item) {
    let lang = app.lang;
    let Some(s) = &mut app.sketching else { return };
    let Some(drawing) = &s.drawing else { return };
    if let Item::Constraint(name) = &item {
        let slot = Slot::Dimension(s.sketch.clone(), name.clone());
        s.element = None;
        return open(app, slot);
    }
    if let Some(slot) = drawing.shape_of(&item).cloned() {
        s.element = None;
        return open(app, slot);
    }
    let mut items = match s.element.take() {
        Some(Element::Measure { items, .. }) if items.len() == 1 && items[0] != item => items,
        _ => Vec::new(),
    };
    items.push(item);
    let mut kind = measure(drawing, &items);
    if kind.is_none() && items.len() == 2 {
        // They do not go together: start again from the last one.
        items.remove(0);
        kind = measure(drawing, &items);
    }
    let text = kind.and_then(|k| value(&k)).map(|v| lang.number(v)).unwrap_or_default();
    if kind.is_none() && matches!(items[0], Item::Curve(_)) {
        s.note = Some(Note::Exact);
    } else {
        s.element = Some(Element::Measure { items, text });
    }
}

/// Puts the dimension being typed in the part.
pub fn enter_measure(app: &mut App) {
    let lang = app.lang;
    let Some(s) = &mut app.sketching else { return };
    let (Some(mut kind), Some(Element::Measure { text, .. })) = (s.measured(), &s.element) else {
        s.element = None;
        return;
    };
    let Some(value) = value_mut(&mut kind) else { return };
    // The field shows a rounded value, which is also what gets written.
    match typed_number(text) {
        Some(typed) => *value = typed,
        None => return s.note = Some(Note::NotANumber),
    }
    if *value > 0. && lang.number(*value) == "0" {
        // Would be written as 0.
        *value = 0.;
    }
    if constrain(app, "d", kind)
        && let Some(s) = &mut app.sketching
    {
        s.element = None;
    }
}

/// A new dimension that was typed goes in the part like any other number, whatever is clicked next. Says whether
/// none is left to correct.
pub fn keep_measure(app: &mut App) -> bool {
    let is_typed = |app: &App| {
        let Some(Sketching { element: Some(Element::Measure { text, .. }), .. }) = &app.sketching else { return false };
        let proposed = app.sketching.as_ref().and_then(Sketching::measured).and_then(|kind| value(&kind));
        // As numbers: the language may have changed meanwhile.
        proposed.is_some_and(|v| typed_number(text) != typed_number(&app.lang.number(v)))
    };
    if !is_typed(app) {
        return true;
    }
    enter_measure(app);
    !is_typed(app)
}

/// Opens the field of a number in the view.
pub fn open(app: &mut App, slot: Slot) {
    app.commit_typing();
    if app.session.question().is_some() {
        return;
    }
    if let Some(shown) = app.shown(&slot)
        && let Some(s) = &mut app.sketching
    {
        app.typing = Some((slot.clone(), shown));
        s.field = Some(slot);
    }
}

/// The left button starts to pull what is at `at`.
pub fn drag_start(app: &mut App, at: Point2) {
    app.commit_typing();
    refresh(app);
    if app.session.question().is_some() {
        return;
    }
    app.session.refused = None;
    let Some(s) = &mut app.sketching else { return };
    let (Some(drawing), Some(board), None) = (&s.drawing, &s.board, s.tool) else { return };
    s.note = None;
    let Some(point) = drawing.nearest_point(at, board.reach()) else { return };
    if drawing.sketch.points[point].fixed {
        s.note = Some(Note::Fixed);
    } else if !drawing.loose_points[point] {
        s.note = Some(Note::Held);
    } else {
        s.element = Some(Element::Drag { point, sketch: Box::new(drawing.sketch.clone()) });
    }
}

pub fn drag_to(app: &mut App, at: Point2) {
    if let Some(Sketching { element: Some(Element::Drag { point, sketch }), .. }) = &mut app.sketching {
        **sketch = drag(sketch, *point, at.map(|v| v.clamp(-LARGEST, LARGEST)));
    }
}

/// The button is released: all the positions are written, once.
pub fn drag_end(app: &mut App) {
    let Some(s) = &mut app.sketching else { return };
    if let Some(Element::Drag { sketch, .. }) = s.element.take() {
        commit(app, |draft, drawing| Ok(draft.settle(drawing, &sketch)?));
    }
}

/// Removes what is chosen, and what cannot stay without it.
pub fn delete(app: &mut App) {
    let Some(s) = &app.sketching else { return };
    let selected = s.selected.clone();
    let names: HashSet<String> = selected
        .iter()
        .map(|item| {
            let (Item::Point(name) | Item::Curve(name) | Item::Constraint(name)) = item;
            // `r.bottom` goes with the whole of `r`.
            format!("{}.{}", s.sketch, name.split('.').next().unwrap_or(name))
        })
        .collect();
    if names.is_empty() {
        return;
    }
    let mut names: Vec<&str> = names.iter().map(String::as_str).collect();
    names.sort_unstable();
    commit(app, |draft, _| {
        draft.text = remove(&draft.text, &names).map_err(|_| Note::Whole)?;
        Ok(())
    });
}

/// The dimensions of the sketch in the order of the text, then the numbers of its exact shapes: where each is written
/// and what it is called.
pub fn numbers(app: &App) -> Vec<(Slot, String)> {
    let lang: Lang = app.lang;
    let Some(s) = &app.sketching else { return Vec::new() };
    let Some(FeatureKind::Sketch(sketch)) = app.session.feature(&s.sketch).map(|f| &f.kind) else {
        return Vec::new();
    };
    let dimensions = sketch.constraints.iter().filter_map(|c| Some((c, dimension(&c.kind)?)));
    let mut numbers: Vec<_> = dimensions
        .enumerate()
        .map(|(i, (c, (_, fr, en)))| {
            let label = format!("{} {} · {}", lang.t("Cote", "Dimension"), i + 1, lang.t(fr, en));
            (Slot::Dimension(s.sketch.clone(), c.name.clone()), label)
        })
        .collect();
    let (mut rectangles, mut circles) = (0, 0);
    // Read from the text: a wrong number must stay within reach when there is no drawing.
    let shape = |name: &str, field| Slot::Shape(s.sketch.clone(), name.to_string(), field);
    for rect in sketch.rects.iter().filter(|r| !r.name.contains('[')) {
        rectangles += 1;
        let of = format!("{} {rectangles}", lang.t("Rectangle", "Rectangle"));
        numbers.push((shape(&rect.name, "size.x"), format!("{of} · {}", lang.t("Largeur", "Width"))));
        numbers.push((shape(&rect.name, "size.y"), format!("{of} · {}", lang.t("Hauteur", "Height"))));
        if rect.corner_radius.is_some() {
            numbers.push((shape(&rect.name, "corner_radius"), format!("{of} · {}", lang.t("Coins", "Corners"))));
        }
    }
    for curve in sketch.curves.iter().filter(|c| !c.name.contains('[')) {
        if let SketchCurveKind::Circle { fixed: true, .. } = curve.kind {
            circles += 1;
            let label = format!("{} {circles} · {}", lang.t("Cercle", "Circle"), lang.t("Diamètre", "Diameter"));
            numbers.push((shape(&curve.name, "diameter"), label));
        }
    }
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLATE: &str = r#"part "P" {
    sketch s {
        plane: XY
        point a at (0, 0)
        point b near (41, 1)
        point c near (39, 29)
        line bottom from a to b
        line right from b to c
        circle hole center c radius near 5
        path {
            start (60, 0)
            line side to (60, 40)
            line top to (90, 40)
            line back close
        }
        rect r { center: (-50, 0), size: (20, 10) }
        constrain {
            flat: horizontal(bottom)
            width: length(bottom, 40)
        }
    }
}
"#;

    fn drawing(text: &str) -> Drawing {
        Drawing::new(&oxcad_lang::load(text).unwrap(), "s").unwrap()
    }

    fn at(p: Point2, q: Point2) {
        assert!(distance(p, q) < 1e-6, "{p:?} {q:?}");
    }

    #[test]
    fn what_can_still_move() {
        let d = drawing(PLATE);
        let loose = |name: &str| d.is_loose(&Item::Point(name.into()));
        assert_eq!([loose("a"), loose("b"), loose("c")], [false, false, true]);
        assert!(!d.is_loose(&Item::Curve("bottom".into())) && d.is_loose(&Item::Curve("hole".into())));
        assert!(d.open.is_some() && d.conflict.is_none());
    }

    #[test]
    fn snapping() {
        let d = drawing(PLATE);
        let s = |cursor, from| snap(&d, cursor, from, 1., 5.);
        let place = s([40.4, 0.3], None);
        at(place.at, [40., 0.]);
        assert_eq!((place.to, place.along), (To::Point("b".into()), None));
        assert_eq!(s([40.4, 0.3], Some([0., 0.])).along, Some(Along::Horizontal));
        // The points of a path have a name too; those of a `rect` give their position only.
        assert_eq!(s([60.1, 40.2], None).to, To::Point("side.end".into()));
        assert_eq!(s([-40.1, 5.1], None).to, To::Shape);
        let place = s([20.2, 0.5], None);
        at(place.at, [20.2, 0.]);
        assert_eq!(place.to, To::Curve("bottom".into()));
        // On a curve and level at the same time.
        let place = s([59.8, 20.4], Some([50., 20.]));
        at(place.at, [60., 20.]);
        assert_eq!((place.to, place.along), (To::Curve("side".into()), Some(Along::Horizontal)));
        // Else the grid, and level with the start.
        let place = s([22., 13.], None);
        assert_eq!((place.at, place.to, place.along), ([20., 15.], To::Grid, None));
        let place = s([12.7, 18.6], Some([12.3, 7.]));
        assert_eq!((place.at, place.along), ([12.3, 20.], Some(Along::Vertical)));

        let empty = drawing("part \"P\" { sketch s { plane: XY } }");
        assert_eq!(snap(&empty, [0.3, -0.4], None, 1., 5.).to, To::Origin);
    }

    #[test]
    fn arcs() {
        let (center, ccw) = arc_through([10., 0.], [-10., 0.], [0., 10.]).unwrap();
        at(center, [0., 0.]);
        assert!(ccw);
        assert!(!arc_through([10., 0.], [-10., 0.], [0., -10.]).unwrap().1);
        assert_eq!(arc_through([0., 0.], [10., 0.], [5., 0.]), None);
        assert_eq!(arc_through([0., 0.], [10., 0.], [10., 0.]), None);
    }

    #[test]
    fn dimensions_between_things() {
        let d = drawing(PLATE);
        let (p, c) = (|n: &str| Item::Point(n.into()), |n: &str| Item::Curve(n.into()));
        let text = |items: &[Item]| measure(&d, items).map(|k| call(&d.sketch, &k));
        assert_eq!(text(&[c("bottom")]).unwrap(), "length(bottom, 40)");
        assert_eq!(text(&[c("hole")]).unwrap(), "diameter(hole, 10)");
        assert_eq!(text(&[p("a"), p("side.start")]).unwrap(), "distance(a, side.start, 60)");
        assert_eq!(text(&[c("side"), p("a")]).unwrap(), "distance(a, side, 60)");
        assert_eq!(text(&[c("side"), c("top")]).unwrap(), "angle(side, top, 90)");
        // Parallel: a distance. `top` ends where `side` does not.
        assert_eq!(text(&[c("bottom"), c("top")]).unwrap(), "distance(a, top, 40)");
        assert_eq!(text(&[p("a"), c("bottom")]), None);
        assert_eq!(text(&[c("hole"), c("side")]), None);
        assert_eq!(text(&[c("r.top")]), None);
    }

    /// The reason of a refusal is the real one.
    #[test]
    fn dimensions_that_do_not_hold() {
        let part = |from: &str, to: &str| oxcad_lang::load(&PLATE.replace(from, to)).unwrap();
        let refused = |to: &str| check(&part("length(bottom, 40)", to), "s").unwrap_err();
        for value in ["0", "-5"] {
            let error = refused(&format!("length(bottom, {value})"));
            assert_eq!((error.code, error.limit), ("E0203", None));
        }
        assert_eq!(refused("length(bottom, 100001)").limit, Some(LARGEST));
        assert_eq!(refused("angle(bottom, right, 180)").limit, Some(180.));
        assert_eq!(refused("length(bottom, 40) again: length(bottom, 41)").code, "E0307");
        assert!(check(&part("40)", "100000)"), "s").is_ok());
    }

    fn draw(change: impl FnOnce(&mut Draft)) -> Drawing {
        let read = |text: &str| oxcad_lang::load(text).map_err(|e| e[0].clone());
        let mut draft = Draft::new("part \"P\" {\n    sketch s { plane: XY }\n}\n", "s", &read);
        change(&mut draft);
        oxcad_lang::load(&draft.text).unwrap_or_else(|e| panic!("{e:?}\n{}", draft.text));
        drawing(&draft.text)
    }

    fn place(x: f64, y: f64) -> Place {
        Place { at: [x, y], to: To::Grid, along: None }
    }

    #[test]
    fn a_rectangle_is_free_but_stays_square() {
        let d = draw(|draft| {
            let origin = Place { at: [0., 0.], to: To::Origin, along: None };
            draft.rectangle(&origin, &place(40., 25.)).unwrap();
        });
        // Its width and its height.
        assert_eq!((d.freedom, d.redundant.len(), d.sketch.constraints.len()), (2, 0, 4));
        assert!(d.open.is_none(), "{:?}", d.open);
    }

    #[test]
    fn a_line_level_between_fixed_points_says_nothing_twice() {
        let d = draw(|draft| {
            let origin = Place { at: [0., 0.], to: To::Origin, along: None };
            let level = Place { along: Some(Along::Horizontal), ..place(40., 0.) };
            let [first, second] = draft.line(&origin, &level).unwrap();
            assert_ne!(first, second);
            // The same line again: the points are reused, and level is known already.
            let (a, b) = (To::Point(first), To::Point(second));
            draft.line(&Place { to: a, ..origin }, &Place { to: b, ..level }).unwrap();
        });
        assert_eq!((d.sketch.points.len(), d.sketch.curves.len(), d.sketch.constraints.len()), (2, 2, 1));
    }

    #[test]
    fn round_things() {
        let d = draw(|draft| {
            draft.circle(&place(5., 5.), 3.).unwrap();
            let (a, b, by) = (place(30., 0.), place(50., 0.), [40., 10.]);
            let (center, ccw) = arc_through(a.at, b.at, by).unwrap();
            assert!(!ccw);
            draft.arc(&a, &b, center, ccw).unwrap();
        });
        let arc = (0..2).find(|c| matches!(d.sketch.curves[*c].kind, SketchCurveKind::Arc { .. })).unwrap();
        at(nearest_on(&d.sketch, arc, [40., 30.]), [40., 10.]);
        assert_eq!(d.freedom, 3 + 5);
    }
}
