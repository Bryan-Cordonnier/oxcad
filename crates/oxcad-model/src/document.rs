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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plane {
    XY,
    XZ,
    YZ,
}

/// Points, the curves between them, and the constraints that place them. Points, curves and constraints are designated
/// by their index here and by their name in the text and in face names; a name is unique in its sketch.
/// `V` is an [`Expr`] as written, a `f64` once evaluated.
#[derive(Debug, Clone, PartialEq)]
pub struct Sketch<V = Expr> {
    pub plane: Plane,
    pub points: Vec<SketchPoint<V>>,
    pub curves: Vec<SketchCurve<V>>,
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
    pub distance: Expr,
    /// Half of the distance on each side of the sketch plane.
    pub symmetric: bool,
}

/// Screw holes through the whole body, starting from `face`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    pub face: FaceQuery,
    /// Positions in the face frame, see docs/CONTRACTS.md.
    pub at: Vec<ExprPoint>,
    pub size: String,
    /// Drilled diameter, from the size and fit tables.
    pub diameter: f64,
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
        }
    }
}

/// Clearance hole diameter in mm for a metric screw (ISO 273, medium series).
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

/// Density in g/cm3 of the printing materials we know.
pub fn density(material: &str) -> Option<f64> {
    Some(match material {
        "PLA" => 1.24,
        "PETG" => 1.27,
        "ABS" => 1.04,
        _ => return None,
    })
}
