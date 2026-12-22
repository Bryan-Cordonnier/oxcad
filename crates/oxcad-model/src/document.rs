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

/// A closed path of straight lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Sketch {
    pub plane: Plane,
    pub start: ExprPoint,
    pub lines: Vec<SketchLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SketchLine {
    pub name: String,
    /// `None` is `close`: back to the start point.
    pub to: Option<ExprPoint>,
    pub span: Span,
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
