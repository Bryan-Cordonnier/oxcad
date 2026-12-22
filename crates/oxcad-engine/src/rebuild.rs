use crate::names::{after, edge_query, find_edges, find_face};
use crate::report::{FeatureReport, Report};
use crate::sketch;
use oxcad_model::*;
use oxcad_occt::{OpResult, Shape, extrude};
use std::collections::HashMap;

/// Printing tolerances: distance from the true surface (mm) and turn of one facet (radians).
const MESH_DEFLECTION: f64 = 0.05;
const MESH_ANGLE: f64 = 0.2;

/// A rebuilt part.
pub struct Build {
    pub shape: Shape,
    pub mesh: Mesh,
    /// Name of each face; `mesh.triangle_faces` holds indices in this list.
    pub face_names: Vec<FaceName>,
    /// The faces on both sides of each edge, as indices in `face_names`; `mesh.edge_lines` has the same order.
    /// Twice the same face is a seam: not an edge of the part, not to be drawn.
    pub edges: Vec<[usize; 2]>,
    pub report: Report,
}

impl Build {
    /// What to write in the text to designate an edge. `None` when the text could not find it again without a doubt.
    pub fn edge_query(&self, edge: usize) -> Option<EdgeQueryKind> {
        edge_query(&self.face_names, &self.edges, edge)
    }
}

struct Extrusion {
    profile: Profile,
    /// Middle of the extrusion along the profile normal.
    middle: f64,
}

struct Solid {
    shape: Shape,
    names: Vec<FaceName>,
}

/// Rebuilds the part from the first feature to the last. Stops at the first error.
pub fn build(part: &Part) -> Result<Build, Diagnostic> {
    let values = Values::new(&part.params)?;
    let mut sketches: HashMap<&str, Profile> = HashMap::new();
    let mut extrusions: HashMap<&str, Extrusion> = HashMap::new();
    let mut solid: Option<Solid> = None;
    let mut features = Vec::new();
    let end_of_part = part.features.last().map_or(0..0, |f| f.span.clone());

    for feature in &part.features {
        let kernel = |e: KernelError| kernel_error(feature, e);
        let name = feature.name.as_str();
        let before = solid.as_ref().map_or(Ok(0.), |s| s.shape.volume()).map_err(kernel)?;
        let detail = match &feature.kind {
            FeatureKind::Sketch(sketch) => {
                let profile = sketch::profile(sketch, &feature.span, &values)?;
                let detail = format!("closed, {} segments", profile.segments.len());
                sketches.insert(name, profile);
                detail
            }
            FeatureKind::Extrude(e) => {
                let profile = sketches.get(e.profile.as_str()).ok_or_else(|| {
                    Diagnostic::new(
                        "E0201",
                        format!("there is no sketch `{}` above", e.profile),
                        e.profile_span.clone(),
                    )
                })?;
                if solid.is_some() {
                    let message = "a second extrusion is not supported yet (bodies cannot be merged)";
                    return Err(Diagnostic::new("E0103", message, feature.span.clone()));
                }
                let distance = values.positive("the distance", &e.distance)?;
                let from = if e.symmetric { -distance / 2. } else { 0. };
                let op = extrude(profile, from, from + distance).map_err(kernel)?;
                let names = after(&op.history, name, &[], &[], Some(profile));
                solid = Some(Solid { shape: op.shape, names });
                extrusions.insert(name, Extrusion { profile: profile.clone(), middle: from + distance / 2. });
                format!("{distance} mm")
            }
            FeatureKind::Fillet { edges, radius } => {
                let size = values.positive("the radius", radius)?;
                let current = need_solid(&mut solid, feature)?;
                let count = current.blend(
                    name,
                    edges,
                    |shape, edges| shape.fillet(edges, size),
                    |e| blend_error("radius", size, radius, e),
                )?;
                format!("{count} edge(s), R{size}")
            }
            FeatureKind::Chamfer { edges, distance } => {
                let size = values.positive("the distance", distance)?;
                let current = need_solid(&mut solid, feature)?;
                let count = current.blend(
                    name,
                    edges,
                    |shape, edges| shape.chamfer(edges, size),
                    |e| blend_error("distance", size, distance, e),
                )?;
                format!("{count} edge(s), {size} mm")
            }
            FeatureKind::Hole(hole) => {
                let current = need_solid(&mut solid, feature)?;
                find_face(&current.names, &hole.face)?;
                let [low, high] = current.shape.bounds().map_err(kernel)?;
                // Longer than any path through the body.
                let depth = (0..3).map(|i| high[i] - low[i]).sum();
                let cylinders = hole
                    .at
                    .iter()
                    .map(|at| hole_cylinder(&hole.face, &extrusions, values.point(at)?, hole.diameter / 2., depth))
                    .collect::<Result<Vec<_>, _>>()?;
                let op = current.shape.drill(&cylinders).map_err(kernel)?;
                for (i, at) in hole.at.iter().enumerate() {
                    if !op.history.contains(&FaceOrigin::Tool(i)) {
                        let span = at[0].span.start..at[1].span.end;
                        return Err(Diagnostic::new("E0502", format!("hole {} removes no material", i + 1), span)
                            .with_hint("positions are measured from the middle of the segment and of the width"));
                    }
                }
                let names = after(&op.history, name, &current.names, &[], None);
                *current = Solid { shape: op.shape, names };
                format!("{} hole(s) {}, d {} through", hole.at.len(), hole.size, hole.diameter)
            }
        };
        let volume = solid.as_ref().map_or(Ok(0.), |s| s.shape.volume()).map_err(kernel)?;
        features.push(FeatureReport { name: name.to_string(), detail, volume_change: volume - before });
    }

    let Some(Solid { shape, names }) = solid else {
        return Err(Diagnostic::new("E0503", "the part has no volume: it needs an `extrude`", end_of_part));
    };
    let kernel = |e: KernelError| Diagnostic::new("E0501", format!("geometry kernel: {e}"), end_of_part.clone());
    let mesh = shape.tessellate(MESH_DEFLECTION, MESH_ANGLE).map_err(kernel)?;
    if !mesh.is_watertight() {
        return Err(Diagnostic::new("E0504", "the mesh of the part is not closed: it cannot be printed", end_of_part));
    }
    let report = Report {
        part: part.name.clone(),
        material: part.material.clone(),
        volume: shape.volume().map_err(kernel)?,
        bounds: shape.bounds().map_err(kernel)?,
        features,
        faces: names.len(),
        triangles: mesh.triangles.len(),
    };
    let edges = shape.edges().map_err(kernel)?;
    Ok(Build { shape, mesh, face_names: names, edges, report })
}

fn need_solid<'a>(solid: &'a mut Option<Solid>, feature: &Feature) -> Result<&'a mut Solid, Diagnostic> {
    solid.as_mut().ok_or_else(|| {
        let message = format!("`{}` needs a volume: put it after an `extrude`", feature.name);
        Diagnostic::new("E0503", message, feature.span.clone())
    })
}

fn kernel_error(feature: &Feature, e: KernelError) -> Diagnostic {
    Diagnostic::new("E0501", format!("`{}` failed in the geometry kernel: {e}", feature.name), feature.span.clone())
}

fn blend_error(what: &str, size: f64, expr: &Expr, e: KernelError) -> Diagnostic {
    let message = format!("a {what} of {size} mm does not fit on these edges ({e})");
    Diagnostic::new("E0505", message, expr.span.clone()).with_hint(format!("try a smaller {what}"))
}

impl Solid {
    /// Fillet or chamfer. Returns the number of edges.
    fn blend(
        &mut self,
        feature: &str,
        queries: &[EdgeQuery],
        op: impl Fn(&Shape, &[usize]) -> Result<OpResult, KernelError>,
        error: impl Fn(KernelError) -> Diagnostic,
    ) -> Result<usize, Diagnostic> {
        let edges = self.shape.edges().map_err(&error)?;
        let selected = find_edges(&self.names, &edges, queries)?;
        let result = op(&self.shape, &selected).map_err(&error)?;
        let names = after(&result.history, feature, &self.names, &edges, None);
        *self = Solid { shape: result.shape, names };
        Ok(selected.len())
    }
}

/// Position of a hole on the side face of an extrusion. The frame comes from the sketch segment, not from the face
/// as it is now, so a fillet on the side does not move the holes: u from the middle of the segment, along it;
/// v from the middle of the extrusion, along the sketch normal.
fn hole_cylinder(
    face: &FaceQuery,
    extrusions: &HashMap<&str, Extrusion>,
    [u, v]: Point2,
    radius: f64,
    height: f64,
) -> Result<Cylinder, Diagnostic> {
    let side = match &face.name.role {
        FaceRole::Side(segment) => extrusions
            .get(face.name.feature.as_str())
            .and_then(|e| Some((e, e.profile.segments.iter().find(|s| s.name == *segment)?))),
        _ => None,
    };
    let Some((extrusion, segment)) = side.filter(|(_, s)| s.curve == Curve::Line) else {
        let message = format!("holes on `{}` are not supported yet, only on a flat `name.side(segment)`", face.name);
        return Err(Diagnostic::new("E0103", message, face.span.clone()));
    };
    let delta = [segment.end[0] - segment.start[0], segment.end[1] - segment.start[1]];
    let length = delta[0].hypot(delta[1]);
    let along = [delta[0] / length, delta[1] / length];
    // Matter is on the left of a counter-clockwise contour.
    let turn = extrusion.profile.signed_area().signum();
    let inward = [-along[1] * turn, along[0] * turn];
    let middle = [(segment.start[0] + segment.end[0]) / 2., (segment.start[1] + segment.end[1]) / 2.];
    let frame = &extrusion.profile.frame;
    Ok(Cylinder {
        base: frame.point(middle[0] + u * along[0], middle[1] + u * along[1], extrusion.middle + v),
        direction: frame.direction(inward),
        radius,
        height,
    })
}
