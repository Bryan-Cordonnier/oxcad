//! What the 3D view shows: the last valid rebuild, and what is under the cursor.

use crate::camera::Camera;
use crate::words::Names;
use oxcad_engine::{Build, BuiltSketch, Report};
use oxcad_model::{EdgeQueryKind, FaceName, FaceRole, Frame, Mesh, Part};
use std::ops::Range;

pub struct Scene {
    /// Names in words of this very rebuild: the text may have changed since.
    pub names: Names,
    pub mesh: Mesh,
    pub face_names: Vec<FaceName>,
    pub edges: Vec<[usize; 2]>,
    /// `None` when the text could not designate this edge without a doubt.
    pub edge_queries: Vec<Option<EdgeQueryKind>>,
    /// See [`Build::hole_frames`].
    pub hole_frames: Vec<Option<Frame>>,
    pub sketches: Vec<BuiltSketch>,
    pub report: Report,
    /// Name and triangles of each body, for the export to 3MF.
    pub bodies: Vec<(String, Range<usize>)>,
}

/// Something of this rebuild. The numbers change at the next one: keep a [`Selection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Face(usize),
    Edge(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    Face(FaceName),
    Edge(EdgeQueryKind),
}

/// How near the cursor must be to take an edge, in points.
const EDGE_REACH: f32 = 6.;

impl Scene {
    pub fn new(text: &str, part: &Part, build: Build) -> Self {
        Self {
            names: Names::new(text, part),
            edge_queries: (0..build.edges.len()).map(|e| build.edge_query(e)).collect(),
            mesh: build.mesh,
            face_names: build.face_names,
            edges: build.edges,
            hole_frames: build.hole_frames,
            sketches: build.sketches,
            report: build.report,
            bodies: build.bodies.into_iter().map(|b| (b.name, b.triangles)).collect(),
        }
    }

    pub fn center(&self) -> [f32; 3] {
        let [low, high] = self.report.bounds;
        std::array::from_fn(|i| ((low[i] + high[i]) / 2.) as f32)
    }

    /// Half of the diagonal of the bounding box.
    pub fn radius(&self) -> f32 {
        let [low, high] = self.report.bounds;
        ((0..3).map(|i| (high[i] - low[i]).powi(2)).sum::<f64>().sqrt() / 2.) as f32
    }

    /// A cylinder seam has the same face on both sides: neither drawn nor picked.
    pub fn is_seam(&self, edge: usize) -> bool {
        self.edges[edge][0] == self.edges[edge][1]
    }

    /// `None`: this face or edge cannot be designated without a doubt.
    pub fn select(&self, hit: Hit) -> Option<Selection> {
        match hit {
            Hit::Face(face) => {
                let name = &self.face_names[face];
                let unique = self.face_names.iter().filter(|n| *n == name).count() == 1;
                (unique && name.role != FaceRole::Unnamed).then(|| Selection::Face(name.clone()))
            }
            Hit::Edge(edge) => self.edge_queries[edge].clone().map(Selection::Edge),
        }
    }

    /// The same thing after a rebuild, if it still exists.
    pub fn find(&self, selection: &Selection) -> Option<Hit> {
        let hits = match selection {
            Selection::Face(name) => self.face_names.iter().position(|n| n == name).map(Hit::Face),
            Selection::Edge(query) => self.edge_queries.iter().position(|q| q.as_ref() == Some(query)).map(Hit::Edge),
        };
        hits.filter(|hit| self.select(*hit).as_ref() == Some(selection))
    }

    /// The edge near the cursor if it is not hidden, else the face under it: the first one that the ray going into
    /// the screen meets.
    // shortcut: every triangle is tried at each move of the mouse, sort them in a tree above some 500 000.
    pub fn pick(&self, camera: &Camera, at: [f32; 2]) -> Option<Hit> {
        let points: Vec<_> = self.mesh.positions.iter().map(|p| camera.project(*p)).collect();
        let mut near = Vec::new();
        for (edge, line) in self.mesh.edge_lines.iter().enumerate().filter(|(e, _)| !self.is_seam(*e)) {
            let nearest = line
                .windows(2)
                .map(|s| nearest(points[s[0] as usize], points[s[1] as usize], at))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((distance, point)) = nearest.filter(|n| n.0 <= EDGE_REACH) {
                near.push((distance, point, edge));
            }
        }
        // Within the same point of the screen, the one in front.
        near.sort_by(|a, b| a.0.round().total_cmp(&b.0.round()).then(b.1[2].total_cmp(&a.1[2])));
        let tolerance = self.radius() * 2e-3;
        let visible = |p: &[f32; 3]| self.first_face(&points, [p[0], p[1]]).is_none_or(|f| f.0 <= p[2] + tolerance);
        if let Some((_, _, edge)) = near.iter().find(|(_, p, _)| visible(p)) {
            return Some(Hit::Edge(*edge));
        }
        self.first_face(&points, at).map(|(_, face)| Hit::Face(face))
    }

    /// The face under the cursor, even next to an edge.
    pub fn pick_face(&self, camera: &Camera, at: [f32; 2]) -> Option<usize> {
        let points: Vec<_> = self.mesh.positions.iter().map(|p| camera.project(*p)).collect();
        self.first_face(&points, at).map(|(_, face)| face)
    }

    /// Depth and number of the nearest face at a screen position. `points` are the projected vertices.
    fn first_face(&self, points: &[[f32; 3]], [x, y]: [f32; 2]) -> Option<(f32, usize)> {
        let mut first: Option<(f32, usize)> = None;
        for (triangle, face) in self.mesh.triangles.iter().zip(&self.mesh.triangle_faces) {
            let [a, b, c] = triangle.map(|i| points[i as usize]);
            let side = |p: [f32; 3], q: [f32; 3]| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
            let weights = [side(b, c), side(c, a), side(a, b)];
            let area: f32 = weights.iter().sum();
            if area == 0. || weights.iter().any(|w| w * area < 0.) {
                continue;
            }
            let depth = (weights[0] * a[2] + weights[1] * b[2] + weights[2] * c[2]) / area;
            if first.is_none_or(|f| depth > f.0) {
                first = Some((depth, *face as usize));
            }
        }
        first
    }
}

/// Distance on the screen from `at` to a segment, and its nearest point.
fn nearest(a: [f32; 3], b: [f32; 3], at: [f32; 2]) -> (f32, [f32; 3]) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0. { (((at[0] - a[0]) * dx + (at[1] - a[1]) * dy) / length).clamp(0., 1.) } else { 0. };
    let p: [f32; 3] = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
    ((p[0] - at[0]).hypot(p[1] - at[1]), p)
}
