//! Geometry kernel: OpenCascade behind a small C++ facade. No OpenCascade type gets out of this crate.
//!
//! Every operation returns a new shape and the origin of each of its faces. Face and edge indices are only
//! valid for the shape they come from.

use cxx::UniquePtr;
use oxcad_model::{Curve, Cylinder, FaceOrigin, KernelError, Mesh, Point2, Point3, Profile, Segment, signed_area};
use std::collections::HashMap;
use std::f64::consts::TAU;

#[cxx::bridge(namespace = "oxcad")]
mod ffi {
    struct Point {
        xyz: [f64; 3],
    }
    struct Segment {
        start: Point,
        /// Of an arc; ignored for a line.
        center: Point,
        /// 0 for a line.
        sweep: f64,
    }
    struct Contour {
        /// Number of its segments.
        count: usize,
        counter_clockwise: bool,
    }
    /// The outer contour, then the holes.
    struct Outline {
        segments: Vec<Segment>,
        contours: Vec<Contour>,
    }
    struct Tool {
        base: Point,
        direction: Point,
        radius: f64,
        height: f64,
    }
    enum OriginKind {
        Unknown,
        Kept,
        Edge,
        Face,
        Segment,
        Start,
        End,
        Tool,
    }
    struct Origin {
        kind: OriginKind,
        index: usize,
    }
    struct Output {
        shape: UniquePtr<Shape>,
        origins: Vec<Origin>,
        /// Some matter holds only by an edge or a point.
        pinched: bool,
    }
    enum Boolean {
        Fuse,
        Cut,
        Common,
    }
    struct EdgeFaces {
        faces: [usize; 2],
    }
    struct FacePlane {
        flat: bool,
        point: Point,
        normal: Point,
    }
    struct Triangle {
        points: [u32; 3],
        face: u32,
    }
    struct Line {
        points: Vec<u32>,
    }
    struct RawMesh {
        positions: Vec<Point>,
        triangles: Vec<Triangle>,
        edges: Vec<Line>,
    }

    unsafe extern "C++" {
        include!("oxcad-occt/cpp/facade.h");
        type Shape;
        fn extrude(outline: &Outline, normal: &Point, sweep: &Point) -> Result<Output>;
        fn revolve(outline: &Outline, normal: &Point, origin: &Point, axis: &Point, angle: f64) -> Result<Output>;
        fn fillet(shape: &Shape, edges: &[usize], radius: f64) -> Result<Output>;
        fn chamfer(shape: &Shape, edges: &[usize], distance: f64) -> Result<Output>;
        fn shell(shape: &Shape, open: &[usize], thickness: f64) -> Result<Output>;
        fn drill(shape: &Shape, tools: &[Tool]) -> Result<Output>;
        fn combine(a: &Shape, b: &Shape, kind: Boolean) -> Result<Output>;
        fn first_wall(shape: &Shape, tool: &Shape, from: &Point, direction: &Point) -> Result<[f64; 2]>;
        fn group(a: &Shape, b: &Shape) -> Result<UniquePtr<Shape>>;
        fn solids(shape: &Shape) -> Result<usize>;
        fn edges(shape: &Shape) -> Result<Vec<EdgeFaces>>;
        fn plane(shape: &Shape, face: usize) -> Result<FacePlane>;
        fn volume(shape: &Shape) -> Result<f64>;
        fn bounds(shape: &Shape) -> Result<[f64; 6]>;
        fn tessellate(shape: &Shape, deflection: f64, angle: f64) -> Result<RawMesh>;
    }
}

/// A solid. Immutable: operations return a new one.
pub struct Shape(UniquePtr<ffi::Shape>);

pub struct OpResult {
    pub shape: Shape,
    /// One origin per face of `shape`, in face order.
    pub history: Vec<FaceOrigin>,
}

/// How two shapes meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contact {
    Apart,
    /// Only along an edge or at a point: the result cannot be made.
    Edge,
    /// They overlap or share a surface.
    Joined,
}

fn failed(e: cxx::Exception) -> KernelError {
    KernelError(e.what().to_owned())
}

fn finish(output: Result<ffi::Output, cxx::Exception>) -> Result<OpResult, KernelError> {
    let output = output.map_err(failed)?;
    if output.pinched {
        return Err(KernelError("some matter would hold only by an edge or a point".into()));
    }
    Ok(converted(output))
}

fn converted(output: ffi::Output) -> OpResult {
    let history = output
        .origins
        .iter()
        .map(|o| match o.kind {
            ffi::OriginKind::Kept => FaceOrigin::Kept(o.index),
            ffi::OriginKind::Edge => FaceOrigin::Edge(o.index),
            ffi::OriginKind::Face => FaceOrigin::Face(o.index),
            ffi::OriginKind::Segment => FaceOrigin::Segment(o.index),
            ffi::OriginKind::Start => FaceOrigin::Start,
            ffi::OriginKind::End => FaceOrigin::End,
            ffi::OriginKind::Tool => FaceOrigin::Tool(o.index),
            _ => FaceOrigin::Unknown,
        })
        .collect();
    OpResult { shape: Shape(output.shape), history }
}

/// Largest gap between points that should be the same (mm); OpenCascade uses the same value.
const TOLERANCE: f64 = 1e-7;

fn check(profile: &Profile) -> Result<(), KernelError> {
    let error = |s: &Segment, what: &str| Err(KernelError(format!("segment `{}` {what}", s.name)));
    let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < TOLERANCE;
    for (contour, i, s) in profile.contours().flat_map(|c| c.iter().enumerate().map(move |(i, s)| (c, i, s))) {
        if !same(s.end, contour[(i + 1) % contour.len()].start) {
            return error(s, "does not end where the next one starts");
        }
        match s.curve {
            Curve::Line if same(s.start, s.end) => return error(s, "has no length"),
            Curve::Line => {}
            Curve::Arc { center, sweep } => {
                // Written so that NaN is refused; the margin accepts a full circle computed with rounding.
                if !(sweep.abs() > 0. && sweep.abs() < TAU + 1e-9) || same(s.start, center) {
                    return error(s, "is not an arc");
                }
                if !same(s.end, Segment::arc("", s.start, center, sweep).end) {
                    return error(s, "does not end on its arc");
                }
            }
        }
    }
    // An empty profile has no area either.
    if profile.contours().any(|c| signed_area(c).abs() < TOLERANCE) {
        return Err(KernelError("the profile encloses no surface".into()));
    }
    Ok(())
}

/// Extrudes a closed profile along its frame normal, from height `from` to height `to` (`from < to`).
pub fn extrude(profile: &Profile, from: f64, to: f64) -> Result<OpResult, KernelError> {
    check(profile)?;
    let normal = profile.frame.normal;
    let sweep = normal.map(|c| c * (to - from));
    finish(ffi::extrude(&outline(profile, from), &ffi::Point { xyz: normal }, &ffi::Point { xyz: sweep }))
}

/// Turns a closed profile around an axis of its plane, given in frame coordinates, by `angle` radians up to a full
/// turn, counter-clockwise seen from the tip of the axis. A full turn has no `Start` nor `End` face, and a segment on
/// the axis gives no face.
pub fn revolve(profile: &Profile, origin: Point2, axis: Point2, angle: f64) -> Result<OpResult, KernelError> {
    check(profile)?;
    if !(angle > 0. && angle < TAU + 1e-9) {
        return Err(KernelError("the angle must be more than 0 and at most a full turn".into()));
    }
    let [low, high] = sides(profile, origin, axis);
    if low < -TOLERANCE && high > TOLERANCE {
        return Err(KernelError("the profile crosses the axis".into()));
    }
    let point = |xyz| ffi::Point { xyz };
    finish(ffi::revolve(
        &outline(profile, 0.),
        &point(profile.frame.normal),
        &point(profile.frame.point(origin[0], origin[1], 0.)),
        &point(profile.frame.direction(axis)),
        angle,
    ))
}

/// Smallest and largest signed distance from the axis to the profile.
fn sides(profile: &Profile, origin: Point2, axis: Point2) -> [f64; 2] {
    let length = axis[0].hypot(axis[1]);
    let across = [-axis[1] / length, axis[0] / length];
    let distance = |p: Point2| (p[0] - origin[0]) * across[0] + (p[1] - origin[1]) * across[1];
    let mut range = [f64::INFINITY, f64::NEG_INFINITY];
    let mut add = |d: f64| range = [range[0].min(d), range[1].max(d)];
    for s in &profile.segments {
        add(distance(s.start));
        if let Curve::Arc { center, sweep } = s.curve {
            let [x, y] = [s.start[0] - center[0], s.start[1] - center[1]];
            for side in [1., -1.] {
                // Angle from the start of the arc to its furthest point on this side, the way the arc turns.
                let [u, v] = [across[0] * side, across[1] * side];
                let turn = (x * v - y * u).atan2(x * u + y * v) * sweep.signum();
                if turn.rem_euclid(TAU) <= sweep.abs() {
                    add(distance(center) + side * x.hypot(y));
                }
            }
        }
    }
    range
}

fn outline(profile: &Profile, height: f64) -> ffi::Outline {
    let point = |[x, y]: Point2| ffi::Point { xyz: profile.frame.point(x, y, height) };
    let segment = |s: &Segment| {
        let (center, sweep) = match s.curve {
            Curve::Line => (s.start, 0.),
            Curve::Arc { center, sweep } => (center, sweep.clamp(-TAU, TAU)),
        };
        ffi::Segment { start: point(s.start), center: point(center), sweep }
    };
    let contour = |c: &[Segment]| ffi::Contour { count: c.len(), counter_clockwise: signed_area(c) > 0. };
    ffi::Outline {
        segments: profile.contours().flatten().map(segment).collect(),
        contours: profile.contours().map(contour).collect(),
    }
}

impl Shape {
    pub fn fillet(&self, edges: &[usize], radius: f64) -> Result<OpResult, KernelError> {
        finish(ffi::fillet(&self.0, edges, radius))
    }

    pub fn chamfer(&self, edges: &[usize], distance: f64) -> Result<OpResult, KernelError> {
        finish(ffi::chamfer(&self.0, edges, distance))
    }

    /// Hollows the solid, keeping walls of this thickness inside its faces, without the `open` ones.
    pub fn shell(&self, open: &[usize], thickness: f64) -> Result<OpResult, KernelError> {
        let op = finish(ffi::shell(&self.0, open, thickness))?;
        let too_thick = || KernelError("the walls leave no room inside".into());
        let (before, after) = (self.volume()?, op.shape.volume()?);
        if !(after > 0. && after < before * (1. - 1e-9)) {
            return Err(too_thick());
        }
        // Walls thicker than half of the shape swap sides: the inside then looks the same way as the outside.
        for (face, origin) in op.history.iter().enumerate() {
            if let FaceOrigin::Face(source) = *origin
                && let (Some([_, n]), Some([_, m])) = (op.shape.plane(face)?, self.plane(source)?)
                && n[0] * m[0] + n[1] * m[1] + n[2] * m[2] > 0.
            {
                return Err(too_thick());
            }
        }
        Ok(op)
    }

    /// Removes cylinders.
    pub fn drill(&self, cylinders: &[Cylinder]) -> Result<OpResult, KernelError> {
        let tools: Vec<_> = cylinders
            .iter()
            .map(|c| ffi::Tool {
                base: ffi::Point { xyz: c.base },
                direction: ffi::Point { xyz: c.direction },
                radius: c.radius,
                height: c.height,
            })
            .collect();
        finish(ffi::drill(&self.0, &tools))
    }

    /// Both shapes in one, and how they met. In the history of `fuse`, `cut` and `common`, the faces of `other` are
    /// numbered after those of `self`. Coplanar faces are not merged, so that each keeps its name.
    pub fn fuse(&self, other: &Shape) -> Result<(Contact, OpResult), KernelError> {
        let output = ffi::combine(&self.0, &other.0, ffi::Boolean::Fuse).map_err(failed)?;
        let pinched = output.pinched;
        let op = converted(output);
        let contact = if pinched {
            Contact::Edge
        } else if op.shape.solids()? < self.solids()? + other.solids()? {
            Contact::Joined
        } else {
            Contact::Apart
        };
        Ok((contact, op))
    }

    /// Removes `other`.
    pub fn cut(&self, other: &Shape) -> Result<OpResult, KernelError> {
        finish(ffi::combine(&self.0, &other.0, ffi::Boolean::Cut))
    }

    /// Keeps what is in both.
    pub fn common(&self, other: &Shape) -> Result<OpResult, KernelError> {
        finish(ffi::combine(&self.0, &other.0, ffi::Boolean::Common))
    }

    /// Where a straight tool enters and leaves the first wall of this shape: distances from `from` along `direction`.
    pub fn first_wall(&self, tool: &Shape, from: Point3, direction: Point3) -> Result<Option<[f64; 2]>, KernelError> {
        let wall = ffi::first_wall(&self.0, &tool.0, &ffi::Point { xyz: from }, &ffi::Point { xyz: direction });
        Ok(Some(wall.map_err(failed)?).filter(|w| w[0].is_finite()))
    }

    /// Both shapes side by side, untouched. Faces and edges of `other` are numbered after those of `self`.
    pub fn group(&self, other: &Shape) -> Result<Shape, KernelError> {
        Ok(Shape(ffi::group(&self.0, &other.0).map_err(failed)?))
    }

    /// Number of separate solids.
    pub fn solids(&self) -> Result<usize, KernelError> {
        ffi::solids(&self.0).map_err(failed)
    }

    /// For each edge, the faces on its two sides (the same face twice on a seam).
    pub fn edges(&self) -> Result<Vec<[usize; 2]>, KernelError> {
        Ok(ffi::edges(&self.0).map_err(failed)?.into_iter().map(|e| e.faces).collect())
    }

    /// A point and the outward normal of a flat face, `None` for a curved one.
    pub fn plane(&self, face: usize) -> Result<Option<[Point3; 2]>, KernelError> {
        let plane = ffi::plane(&self.0, face).map_err(failed)?;
        Ok(plane.flat.then_some([plane.point.xyz, plane.normal.xyz]))
    }

    /// Exact volume in mm3.
    pub fn volume(&self) -> Result<f64, KernelError> {
        ffi::volume(&self.0).map_err(failed)
    }

    /// Smallest and largest corner of the bounding box.
    pub fn bounds(&self) -> Result<[Point3; 2], KernelError> {
        let [x0, y0, z0, x1, y1, z1] = ffi::bounds(&self.0).map_err(failed)?;
        Ok([[x0, y0, z0], [x1, y1, z1]])
    }

    /// Triangles at most `deflection` mm away from the surface, turning at most `angle` radians each.
    pub fn tessellate(&self, deflection: f64, angle: f64) -> Result<Mesh, KernelError> {
        let raw = ffi::tessellate(&self.0, deflection, angle).map_err(failed)?;
        // OpenCascade meshes each face apart, with the same points along shared edges: merge equal points.
        let mut mesh = Mesh::default();
        let mut seen = HashMap::new();
        let merged: Vec<u32> = raw
            .positions
            .iter()
            .map(|p| {
                let point = p.xyz.map(|c| c as f32 + 0.0); // + 0.0 turns -0.0 into 0.0
                *seen.entry(point.map(f32::to_bits)).or_insert_with(|| {
                    mesh.positions.push(point);
                    mesh.positions.len() as u32 - 1
                })
            })
            .collect();
        for t in &raw.triangles {
            let [a, b, c] = t.points.map(|i| merged[i as usize]);
            if a != b && b != c && c != a {
                mesh.triangles.push([a, b, c]);
                mesh.triangle_faces.push(t.face);
            }
        }
        mesh.edge_lines =
            raw.edges.iter().map(|line| line.points.iter().map(|i| merged[*i as usize]).collect()).collect();
        Ok(mesh)
    }
}
