//! What a `.part` text means: parameters and an ordered list of features.

use crate::Span;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: String,
    pub material: Option<String>,
    pub params: Vec<Param>,
    pub features: Vec<Feature>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Number(f64),
    Param(String),
    Neg(Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
}

pub type ExprPoint = [Expr; 2];

/// One block of the text, one line of the feature tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    pub name: String,
    /// The block header (`fillet inner_round`).
    pub span: Span,
    pub kind: FeatureKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FeatureKind {
    Sketch(Sketch),
    Extrude(Extrude),
    Fillet { edges: Vec<EdgeQuery>, radius: Expr },
    Chamfer { edges: Vec<EdgeQuery>, distance: Expr },
    Hole(Hole),
    Cut(Cut),
    Revolve(Revolve),
    Combine(Combine),
    Shell(Shell),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plane {
    XY,
    XZ,
    YZ,
}

/// Where a sketch is drawn.
#[derive(Debug, Clone, PartialEq)]
pub enum SketchPlane {
    Named(Plane),
    /// On a flat face, seen from outside: see docs/CONTRACTS.md for its axes.
    Face(FaceQuery),
    /// Parallel to another one, this far along its normal (negative: the other way).
    Offset(Box<SketchPlane>, Expr),
}

/// Points, the curves between them, and the constraints that place them. Points, curves and constraints are designated
/// by their index here and by their name in the text and in face names; a name is unique in its sketch.
/// `V` is an [`Expr`] as written, a `f64` once evaluated.
#[derive(Debug, Clone, PartialEq)]
pub struct Sketch<V = Expr> {
    pub plane: SketchPlane,
    pub points: Vec<SketchPoint<V>>,
    pub curves: Vec<SketchCurve<V>>,
    /// Always empty once evaluated: they have become points and curves, after the others.
    pub rects: Vec<SketchRect<V>>,
    pub constraints: Vec<Constraint<V>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SketchPoint<V = Expr> {
    /// The points of a path are named after its curves: `a.start`, `a.end`, `b.center`.
    pub name: String,
    pub at: [V; 2],
    /// Exactly there. Otherwise `at` is a rough position that the solver corrects.
    pub fixed: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SketchCurve<V = Expr> {
    /// Names the face that an extrusion makes from this curve.
    pub name: String,
    pub kind: SketchCurveKind<V>,
    /// Only helps to place the others: not part of the contour.
    pub construction: bool,
    pub span: Span,
}

/// Points are indices in [`Sketch::points`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SketchCurveKind<V = Expr> {
    Line {
        start: usize,
        end: usize,
    },
    /// From `start` to `end`, counter-clockwise or not, seen from the tip of the plane normal.
    Arc {
        start: usize,
        end: usize,
        center: usize,
        ccw: bool,
    },
    Circle {
        center: usize,
        radius: V,
        fixed: bool,
    },
}

/// A rectangle, its corners rounded or not. Not yet curves: how many it has depends on the value of its radius.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchRect<V = Expr> {
    /// Its curves are `r.bottom`, `r.right`, `r.top`, `r.left`, then `r.corner1` to `r.corner4` from the bottom right,
    /// counter-clockwise. Those without length do not exist.
    pub name: String,
    pub center: [V; 2],
    pub size: [V; 2],
    pub corner_radius: Option<V>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constraint<V = Expr> {
    pub name: String,
    pub kind: ConstraintKind<V>,
    pub span: Span,
}

/// Indices in [`Sketch::points`] and [`Sketch::curves`]. "Line" is a curve that must be a line, "round" an arc or a
/// circle; `load` checks it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConstraintKind<V = Expr> {
    Coincident {
        a: usize,
        b: usize,
    },
    OnCurve {
        point: usize,
        curve: usize,
    },
    Horizontal {
        line: usize,
    },
    Vertical {
        line: usize,
    },
    Parallel {
        a: usize,
        b: usize,
    },
    Perpendicular {
        a: usize,
        b: usize,
    },
    /// Two lines of the same length, or two rounds of the same radius.
    Equal {
        a: usize,
        b: usize,
    },
    /// At least one of the two is round.
    Tangent {
        a: usize,
        b: usize,
    },
    Concentric {
        a: usize,
        b: usize,
    },
    Midpoint {
        point: usize,
        line: usize,
    },
    Symmetric {
        a: usize,
        b: usize,
        line: usize,
    },
    Distance {
        a: usize,
        b: usize,
        value: V,
    },
    LineDistance {
        point: usize,
        line: usize,
        value: V,
    },
    Length {
        line: usize,
        value: V,
    },
    Radius {
        round: usize,
        value: V,
    },
    Diameter {
        round: usize,
        value: V,
    },
    /// Degrees, between 0 and 180. Between the directions leaving the common point of the lines, or from start to end
    /// for each when they have none.
    Angle {
        a: usize,
        b: usize,
        value: V,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Extrude {
    pub profile: String,
    pub profile_span: Span,
    pub extent: Extent,
    pub direction: Direction,
    pub body: BodyChoice,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Extent {
    Distance(Expr),
    /// To the plane of a flat face parallel to the sketch.
    UpTo(FaceQuery),
}

/// Relative to the sketch normal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
    /// Half of the distance on each side of the sketch plane.
    Symmetric,
}

/// Something named elsewhere in the text.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub name: String,
    pub span: Span,
}

/// Where new matter goes. A body is named after the feature that created it, unless `New` gives a name.
#[derive(Debug, Clone, PartialEq)]
pub enum BodyChoice {
    /// Merged with every body it touches, else a new body.
    Auto,
    New(Option<String>),
    Existing(Reference),
}

/// An extrusion that removes matter from every body on its way.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub profile: Reference,
    pub depth: CutDepth,
    pub direction: Direction,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CutDepth {
    Distance(Expr),
    /// Everything on both sides of the sketch plane; the direction does not matter.
    Through,
    /// The first wall met.
    ThroughNext,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Revolve {
    pub profile: Reference,
    /// Goes through the origin of the part and must lie in the sketch plane.
    pub axis: Axis,
    pub axis_span: Span,
    /// Degrees, counter-clockwise around the axis; a full turn when absent.
    pub angle: Option<Expr>,
    pub body: BodyChoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// The tool bodies disappear; the result keeps the name of the target.
#[derive(Debug, Clone, PartialEq)]
pub struct Combine {
    pub op: CombineOp,
    pub target: Reference,
    pub tools: Vec<Reference>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombineOp {
    Union,
    Subtract,
    Intersect,
}

/// Hollows a body, leaving walls inside its present faces.
#[derive(Debug, Clone, PartialEq)]
pub struct Shell {
    pub open_faces: Vec<FaceQuery>,
    pub thickness: Expr,
    /// Hollows this extrusion only, as if it was not merged with the rest of its body.
    pub only: Option<Reference>,
}

/// Screw holes starting from `face`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    pub face: FaceQuery,
    /// Positions in the face frame, see docs/CONTRACTS.md.
    pub at: HolePositions,
    pub size: String,
    /// Drilled diameter, from the size and fit tables.
    pub diameter: f64,
    /// `None` goes through the whole body.
    pub depth: Option<Expr>,
    /// Diameter of a 90 degree countersink on the face.
    pub countersink: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HolePositions {
    Points(Vec<ExprPoint>),
    /// The centre of each contour of the sketch behind an extrusion end, in sketch order.
    CentersOf(FaceQuery),
}

/// A face, designated by what created it. Never by a number.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceQuery {
    pub name: FaceName,
    pub span: Span,
}

/// `edges: a + b` is a list of queries; the edges selected are their union.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeQuery {
    pub kind: EdgeQueryKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EdgeQueryKind {
    /// `edge_between(a, b)`: the single edge shared by two faces.
    Between(FaceName, FaceName),
    /// `base.edges(start)`: every edge of one face.
    AllOf(FaceName),
    /// `intersection_edges(merge)`: where the matter merged by this feature meets the rest.
    Intersection(String),
}

/// Stable name of a face: the feature that created it, and from what.
/// Several faces share one name after a cut splits a face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceName {
    pub feature: String,
    pub role: FaceRole,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaceRole {
    /// Extrusion face on the lower end along the sketch normal, and the opposite one.
    Start,
    End,
    /// Extrusion face born from this sketch segment.
    Side(String),
    /// Wall of the hole at this index (from 0) in the `at` list.
    Bore(usize),
    /// Bottom of that hole when it is blind.
    Floor(usize),
    /// Inner face that a shell left behind this face.
    Inside(Box<FaceName>),
    /// Fillet or chamfer face that replaced the edge between two faces, in alphabetical order.
    Blend(Box<FaceName>, Box<FaceName>),
    /// The kernel gave no origin: cannot be referenced from the text.
    Unnamed,
}

/// As written in the text, for the names the language can read.
impl fmt::Display for FaceName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.feature, self.role)
    }
}

impl fmt::Display for FaceRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FaceRole::Start => write!(f, "start"),
            FaceRole::End => write!(f, "end"),
            FaceRole::Side(segment) => write!(f, "side({segment})"),
            FaceRole::Bore(index) => write!(f, "bore[{index}]"),
            FaceRole::Floor(index) => write!(f, "floor[{index}]"),
            FaceRole::Inside(face) => write!(f, "inside({face})"),
            FaceRole::Blend(a, b) => write!(f, "face(edge_between({a}, {b}))"),
            FaceRole::Unnamed => write!(f, "unnamed"),
        }
    }
}

impl fmt::Display for EdgeQueryKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EdgeQueryKind::Between(a, b) => write!(f, "edge_between({a}, {b})"),
            EdgeQueryKind::AllOf(face) => write!(f, "{}.edges({})", face.feature, face.role),
            EdgeQueryKind::Intersection(feature) => write!(f, "intersection_edges({feature})"),
        }
    }
}

/// Clearance hole diameter in mm for a metric screw: ISO 273:1979, medium series.
// Checked on 22/12/2026 in the identical IS 1821:1987, https://law.resource.org/pub/in/bis/S01/is.1821.1987.pdf
pub fn clearance_diameter(size: &str) -> Option<f64> {
    Some(match size {
        "M2" => 2.4,
        "M3" => 3.4,
        "M4" => 4.5,
        "M5" => 5.5,
        "M6" => 6.6,
        "M8" => 9.0,
        _ => return None,
    })
}

/// Drill diameter in mm before tapping a metric coarse thread: about the nominal diameter minus the pitch.
// Checked on 22/12/2026 in https://amesweb.info/Screws/metric-tap-drill-chart.aspx, which cites ISO 2306:1972.
pub fn tap_diameter(size: &str) -> Option<f64> {
    Some(match size {
        "M2" => 1.6,
        "M3" => 2.5,
        "M4" => 3.3,
        "M5" => 4.2,
        "M6" => 5.0,
        "M8" => 6.8,
        _ => return None,
    })
}

/// Diameter and depth in mm of the hole for a heat-set insert.
// M3 x 5.7 of CNC Kitchen: hole of 4.0 mm, at least 1 mm deeper than the insert, checked on 22/12/2026 in
// https://www.cnckitchen.com/s/CNCKitchen_Heat-Set-Insert-Dimensions-and-Design-Guidelines.pdf
// shortcut: only this insert; complete it with the ones really used, their makers all differ.
pub fn heat_insert_hole(size: &str) -> Option<(f64, f64)> {
    (size == "M3").then_some((4.0, 6.7))
}

/// Largest theoretical head diameter in mm of a 90 degree countersunk screw: `dk` of ISO 10642:1997, from M3.
// Checked on 22/12/2026 in the sample of the standard at standards.iteh.ai (M3, M5, M6, M8) and, for all, in
// https://www.westfieldfasteners.co.uk/Standards/ScrewBolt-SHCsk-M.html
pub fn countersink_diameter(size: &str) -> Option<f64> {
    Some(match size {
        "M3" => 6.72,
        "M4" => 8.96,
        "M5" => 11.2,
        "M6" => 13.44,
        "M8" => 17.92,
        _ => return None,
    })
}

/// Density in g/cm3 of the printing materials we know.
pub fn density(material: &str) -> Option<f64> {
    Some(match material {
        "PLA" => 1.24,
        "PETG" => 1.27,
        "ABS" => 1.04,
        _ => return None,
    })
}
