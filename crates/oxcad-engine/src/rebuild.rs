use crate::names::{Merges, after, edge_query, find_edges, find_face};
use crate::report::{FeatureReport, Report};
use crate::sketch::{self, BuiltSketch, Surfaces};
use oxcad_model::*;
use oxcad_occt::{Contact, OpResult, Shape, extrude, revolve};
use oxcad_sketch::centroid;
use std::collections::HashMap;
use std::ops::Range;

/// Printing tolerances: distance from the true surface (mm) and turn of one facet (radians).
const MESH_DEFLECTION: f64 = 0.05;
const MESH_ANGLE: f64 = 0.2;
/// 100 m. A screw hole in a cube of 10 km already keeps the kernel busy for minutes, or gives an open mesh.
const LARGEST: f64 = 1e5;

/// A rebuilt part.
pub struct Build {
    /// All the bodies together; `None` while the part has no volume. The mesh and the lists of faces are then empty.
    pub shape: Option<Shape>,
    /// A finished part has a single body; see also [`Report::pieces`].
    pub bodies: Vec<BuiltBody>,
    pub mesh: Mesh,
    /// Name of each face; `mesh.triangle_faces` holds indices in this list.
    pub face_names: Vec<FaceName>,
    /// The faces on both sides of each edge, as indices in `face_names`; `mesh.edge_lines` has the same order.
    /// Twice the same face is a seam: not an edge of the part, not to be drawn.
    pub edges: Vec<[usize; 2]>,
    /// For each flat face, in the order of `face_names`: where the positions of a `hole` are measured from, and their
    /// axes. The normal goes out of the matter, so this frame may be left-handed.
    pub hole_frames: Vec<Option<Frame>>,
    /// In the order of the text.
    pub sketches: Vec<BuiltSketch>,
    pub report: Report,
}

pub struct BuiltBody {
    pub name: String,
    /// Its triangles in [`Build::mesh`]. Two bodies never share a vertex.
    pub triangles: Range<usize>,
}

impl Build {
    /// What to write in the text to designate an edge. `None` when the text could not find it again without a doubt.
    pub fn edge_query(&self, edge: usize) -> Option<EdgeQueryKind> {
        edge_query(&self.face_names, &self.edges, edge)
    }
}

struct Extrusion {
    profiles: Vec<Profile>,
    /// Ends along the profile normal.
    from: f64,
    to: f64,
}

struct Solid {
    shape: Shape,
    names: Vec<FaceName>,
}

struct Body {
    name: String,
    solid: Solid,
}

/// The part while it is rebuilt.
#[derive(Default)]
struct Bodies<'a> {
    list: Vec<Body>,
    extrusions: HashMap<&'a str, Extrusion>,
    merges: Merges,
}

/// Rebuilds the part from the first feature to the last. Stops at the first error.
pub fn build(part: &Part) -> Result<Build, Diagnostic> {
    let values = Values::new(&part.params)?;
    let mut sketches: HashMap<&str, Surfaces> = HashMap::new();
    let mut drawn = Vec::new();
    let mut bodies = Bodies::default();
    let mut features = Vec::new();
    let end_of_part = part.features.last().map_or(0..0, |f| f.span.clone());

    for feature in &part.features {
        let kernel = |e: KernelError| kernel_error(feature, e);
        let name = feature.name.as_str();
        let before = bodies.volume().map_err(kernel)?;
        let mut defined = None;
        let detail = match &feature.kind {
            FeatureKind::Sketch(sketch) => {
                let frame = bodies.frame(&sketch.plane, &values)?;
                let (surfaces, report, solved) = sketch::surfaces(sketch, frame, &feature.span, &values)?;
                let contours: Vec<_> = surfaces.iter().flatten().flat_map(Profile::contours).collect();
                let segments: usize = contours.iter().map(|c| c.len()).sum();
                let detail = match contours.len() {
                    0 => "unfinished".to_string(),
                    1 => format!("closed, {segments} segments"),
                    n => format!("{n} closed contours, {segments} segments"),
                };
                drawn.push(BuiltSketch { name: name.to_string(), frame, sketch: solved });
                sketches.insert(name, surfaces);
                defined = Some(report);
                detail
            }
            FeatureKind::Extrude(e) => {
                let profiles = find_sketch(&sketches, &e.profile, &e.profile_span)?;
                let (from, to) = match &e.extent {
                    Extent::Distance(distance) => ends(length(&values, "the distance", distance)?, e.direction),
                    Extent::UpTo(face) => bodies.up_to(face, &profiles[0].frame)?,
                };
                let solid = sweep(feature, profiles, |p| extrude(p, from, to))?;
                bodies.join(feature, solid, &e.body)?;
                bodies.extrusions.insert(name, Extrusion { profiles: profiles.to_vec(), from, to });
                format!("{} mm", rounded(to - from))
            }
            FeatureKind::Cut(cut) => {
                bodies.needed(feature)?;
                let profiles = find_sketch(&sketches, &cut.profile.name, &cut.profile.span)?;
                let frame = &profiles[0].frame;
                let beyond = bodies.reach(frame.origin).map_err(kernel)?;
                let tool = |(from, to)| sweep(feature, profiles, |p| extrude(p, from, to));
                let (from, to) = match &cut.depth {
                    CutDepth::Distance(depth) => ends(length(&values, "the depth", depth)?, cut.direction),
                    CutDepth::Through => (-beyond, beyond),
                    CutDepth::ThroughNext => {
                        let way = if cut.direction == Direction::Forward { 1. } else { -1. };
                        let tool = tool(ends(beyond, cut.direction))?;
                        let wall = bodies.first_wall(&tool.shape, frame.origin, frame.normal.map(|c| c * way));
                        let Some(end) = wall.map_err(kernel)? else { return Err(removes_nothing(feature)) };
                        // shortcut: ends flat, just behind the furthest point of the wall; follow the wall if
                        // something else ever stands that close behind a curved one.
                        ends(end + 1e-3, cut.direction)
                    }
                };
                bodies.cut(feature, &tool((from, to))?)?;
                bodies.extrusions.insert(name, Extrusion { profiles: profiles.to_vec(), from, to });
                match &cut.depth {
                    CutDepth::Distance(_) => format!("{} mm deep", rounded(to - from)),
                    CutDepth::Through => "through".to_string(),
                    CutDepth::ThroughNext => "through the first wall".to_string(),
                }
            }
            FeatureKind::Revolve(r) => {
                let profiles = find_sketch(&sketches, &r.profile.name, &r.profile.span)?;
                let (origin, axis) = axis_in(&profiles[0].frame, r)?;
                let degrees = r.angle.as_ref().map_or(Ok(360.), |a| values.positive("the angle", a))?;
                if degrees > 360. {
                    let message = format!("the angle is at most 360 degrees, it is {degrees}");
                    let span = r.angle.as_ref().map_or(feature.span.clone(), |a| a.span.clone());
                    return Err(Diagnostic::new("E0203", message, span).with_limit(360.));
                }
                let solid = sweep(feature, profiles, |p| revolve(p, origin, axis, degrees.to_radians()))?;
                bodies.join(feature, solid, &r.body)?;
                format!("{degrees} degrees")
            }
            FeatureKind::Combine(combine) => {
                bodies.combine(feature, combine)?;
                let tools: Vec<_> = combine.tools.iter().map(|t| t.name.as_str()).collect();
                let (tools, target) = (tools.join(", "), &combine.target.name);
                match combine.op {
                    CombineOp::Union => format!("{target} + {tools}"),
                    CombineOp::Subtract => format!("{target} - {tools}"),
                    CombineOp::Intersect => format!("common to {target}, {tools}"),
                }
            }
            FeatureKind::Fillet { edges, radius } => {
                let size = length(&values, "the radius", radius)?;
                let count = bodies.blend(feature, edges, ("radius", size, radius), Shape::fillet)?;
                format!("{count} edge(s), R{size}")
            }
            FeatureKind::Chamfer { edges, distance } => {
                let size = length(&values, "the distance", distance)?;
                let count = bodies.blend(feature, edges, ("distance", size, distance), Shape::chamfer)?;
                format!("{count} edge(s), {size} mm")
            }
            FeatureKind::Hole(hole) => {
                let depth = hole.depth.as_ref().map(|d| length(&values, "the depth", d)).transpose()?;
                let count = bodies.drill(feature, hole, depth, &values)?;
                let depth = depth.map_or("through".to_string(), |d| format!("x {d} mm"));
                let head = hole.countersink.map_or(String::new(), |d| format!(", countersunk d {d}"));
                format!("{count} hole(s) {}, d {} {depth}{head}", hole.size, hole.diameter)
            }
            FeatureKind::Shell(shell) => {
                let thickness = length(&values, "the thickness", &shell.thickness)?;
                bodies.shell(feature, shell, thickness)?;
                format!("walls of {thickness} mm, {} open face(s)", shell.open_faces.len())
            }
        };
        let volume = bodies.volume().map_err(kernel)?;
        features.push(FeatureReport {
            name: name.to_string(),
            detail,
            volume_change: volume - before,
            sketch: defined,
        });
    }
    finish(part, bodies, features, drawn, end_of_part)
}

/// Meshes and measures the finished bodies.
fn finish(
    part: &Part,
    bodies: Bodies,
    features: Vec<FeatureReport>,
    sketches: Vec<BuiltSketch>,
    end_of_part: Span,
) -> Result<Build, Diagnostic> {
    let kernel = |e: KernelError| Diagnostic::new("E0501", format!("geometry kernel: {e}"), end_of_part.clone());
    let mut whole: Option<Shape> = None;
    let mut mesh = Mesh::default();
    let (mut built, mut face_names, mut edges) = (Vec::new(), Vec::new(), Vec::new());
    let hole_frames = bodies.hole_frames().map_err(kernel)?;
    for Body { name, solid } in bodies.list {
        // Each body is meshed alone: two bodies side by side are closed one by one, not together.
        let own = solid.shape.tessellate(MESH_DEFLECTION, MESH_ANGLE).map_err(kernel)?;
        if !own.is_watertight() {
            let message = format!("the mesh of `{name}` is not closed: it cannot be printed");
            return Err(Diagnostic::new("E0504", message, end_of_part));
        }
        let (point, face, triangle) = (mesh.positions.len() as u32, face_names.len(), mesh.triangles.len());
        mesh.positions.extend(own.positions);
        mesh.triangles.extend(own.triangles.iter().map(|t| t.map(|p| p + point)));
        mesh.triangle_faces.extend(own.triangle_faces.iter().map(|f| f + face as u32));
        mesh.edge_lines.extend(own.edge_lines.iter().map(|line| line.iter().map(|p| p + point).collect()));
        edges.extend(solid.shape.edges().map_err(kernel)?.iter().map(|e| e.map(|f| f + face)));
        face_names.extend(solid.names);
        built.push(BuiltBody { name, triangles: triangle..mesh.triangles.len() });
        whole = Some(match whole {
            None => solid.shape,
            Some(others) => others.group(&solid.shape).map_err(kernel)?,
        });
    }
    let report = Report {
        part: part.name.clone(),
        material: part.material.clone(),
        volume: whole.as_ref().map_or(Ok(0.), Shape::volume).map_err(kernel)?,
        bounds: whole.as_ref().map_or(Ok([[0.; 3]; 2]), Shape::bounds).map_err(kernel)?,
        features,
        bodies: built.iter().map(|b| b.name.clone()).collect(),
        pieces: whole.as_ref().map_or(Ok(0), Shape::solids).map_err(kernel)?,
        faces: face_names.len(),
        triangles: mesh.triangles.len(),
    };
    Ok(Build { shape: whole, bodies: built, mesh, face_names, edges, hole_frames, sketches, report })
}

fn find_sketch<'a>(
    sketches: &'a HashMap<&str, Surfaces>,
    name: &str,
    span: &Span,
) -> Result<&'a [Profile], Diagnostic> {
    match sketches.get(name) {
        Some(Ok(profiles)) => Ok(profiles),
        Some(Err(why)) => Err(why.clone()),
        None => Err(Diagnostic::new("E0201", format!("there is no sketch `{name}` above"), span.clone())),
    }
}

/// Refuses a length, or a position, that is out of reach.
pub(crate) fn within_reach(what: &str, value: f64, span: &Span) -> Result<f64, Diagnostic> {
    // Written so that NaN is refused.
    if value.abs() <= LARGEST {
        return Ok(value);
    }
    Err(Diagnostic::new("E0203", format!("{what} is at most {LARGEST} mm, it is {value}"), span.clone())
        .with_limit(LARGEST))
}

fn length(values: &Values, name: &str, expr: &Expr) -> Result<f64, Diagnostic> {
    within_reach(name, values.positive(name, expr)?, &expr.span)
}

/// Ends of an extrusion along the sketch normal.
fn ends(distance: f64, direction: Direction) -> (f64, f64) {
    match direction {
        Direction::Forward => (0., distance),
        Direction::Backward => (-distance, 0.),
        Direction::Symmetric => (-distance / 2., distance / 2.),
    }
}

/// For the report: a sum of decimal lengths may end with 0.0000000001.
fn rounded(length: f64) -> f64 {
    (length * 1e6).round() / 1e6
}

fn dot(a: Point3, b: Point3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Frame of a flat face seen from outside. The origin is the point of its plane nearest to the origin of the part: like
/// the axes, it does not depend on the outline of the face, which other features change.
fn face_frame(on_face: Point3, normal: Point3) -> Frame {
    let origin = normal.map(|c| c * dot(on_face, normal));
    let [x, y, z] = normal;
    let level = x.hypot(y);
    let (x, y) = if level < 1e-9 {
        ([1., 0., 0.], [0., z.signum(), 0.])
    } else {
        ([-y / level, x / level, 0.], [-x * z / level, -y * z / level, level])
    };
    Frame { origin, x, y, normal }
}

/// Origin and direction of the axis in the frame of the sketch.
fn axis_in(frame: &Frame, revolve: &Revolve) -> Result<(Point2, Point2), Diagnostic> {
    let axis = match revolve.axis {
        Axis::X => [1., 0., 0.],
        Axis::Y => [0., 1., 0.],
        Axis::Z => [0., 0., 1.],
    };
    if dot(axis, frame.normal).abs() > 1e-9 || dot(frame.origin, frame.normal).abs() > 1e-7 {
        let message = format!("the axis {:?} is not in the plane of the sketch", revolve.axis);
        return Err(Diagnostic::new("E0508", message, revolve.axis_span.clone())
            .with_hint("it goes through the origin of the part"));
    }
    let origin = [-dot(frame.origin, frame.x), -dot(frame.origin, frame.y)];
    Ok((origin, [dot(axis, frame.x), dot(axis, frame.y)]))
}

fn removes_nothing(feature: &Feature) -> Diagnostic {
    Diagnostic::new("E0502", format!("`{}` removes no material", feature.name), feature.span.clone())
        .with_hint("a cut goes against the normal of its sketch; `direction: reverse` turns it around")
}

fn kernel_error(feature: &Feature, e: KernelError) -> Diagnostic {
    Diagnostic::new("E0501", format!("`{}` failed in the geometry kernel: {e}", feature.name), feature.span.clone())
}

/// A size close to the largest one below `size` that `fits`, itself tried; rounded down to 0.01 mm when that is possible.
fn largest(size: f64, fits: impl Fn(f64) -> bool) -> Option<f64> {
    let (mut low, mut high) = (0., size);
    for _ in 0..12 {
        let middle = (low + high) / 2.;
        if fits(middle) { low = middle } else { high = middle }
    }
    let short = (low * 100.).floor() / 100.;
    if short > 0. && fits(short) { Some(short) } else { (low > 0.).then_some(low) }
}

/// One solid per profile, all in one shape.
fn sweep(
    feature: &Feature,
    profiles: &[Profile],
    make: impl Fn(&Profile) -> Result<OpResult, KernelError>,
) -> Result<Solid, Diagnostic> {
    let kernel = |e: KernelError| kernel_error(feature, e);
    let mut all: Option<Solid> = None;
    for profile in profiles {
        let op = make(profile).map_err(kernel)?;
        let names = after(&op.history, &feature.name, &[], &[], Some(profile));
        all = Some(match all {
            None => Solid { shape: op.shape, names },
            Some(others) => {
                // Apart in the sketch, but two surfaces turned around an axis may meet.
                if others.shape.fuse(&op.shape).map_err(kernel)?.0 != Contact::Apart {
                    let message = "the solids made from the surfaces of this sketch touch or overlap";
                    return Err(Diagnostic::new("E0507", message, feature.span.clone()));
                }
                let shape = others.shape.group(&op.shape).map_err(kernel)?;
                Solid { shape, names: [others.names, names].concat() }
            }
        });
    }
    all.ok_or_else(|| Diagnostic::new("E0303", "the sketch encloses no surface", feature.span.clone()))
}

impl Bodies<'_> {
    fn volume(&self) -> Result<f64, KernelError> {
        self.list.iter().map(|b| b.solid.shape.volume()).sum()
    }

    fn needed(&self, feature: &Feature) -> Result<(), Diagnostic> {
        if self.list.is_empty() {
            let message = format!("`{}` needs a volume: put it after an `extrude`", feature.name);
            return Err(Diagnostic::new("E0503", message, feature.span.clone()));
        }
        Ok(())
    }

    fn find(&self, body: &Reference) -> Result<usize, Diagnostic> {
        self.list.iter().position(|b| b.name == body.name).ok_or_else(|| {
            let known: Vec<_> = self.list.iter().map(|b| b.name.as_str()).collect();
            Diagnostic::new("E0410", format!("there is no body `{}` at this point", body.name), body.span.clone())
                .with_hint(format!("bodies: {}", known.join(", ")))
        })
    }

    /// The bodies that have this face, at least one: a cut through several leaves the same names on each.
    fn all_with_face(&self, query: &FaceQuery) -> Result<Vec<usize>, Diagnostic> {
        let found: Vec<_> = (0..self.list.len()).filter(|i| self.list[*i].solid.names.contains(&query.name)).collect();
        if found.is_empty() {
            let all: Vec<_> = self.list.iter().flat_map(|b| b.solid.names.iter().cloned()).collect();
            find_face(&all, query)?; // always the error
        }
        Ok(found)
    }

    /// The only body that has this face.
    fn with_face(&self, query: &FaceQuery) -> Result<usize, Diagnostic> {
        self.single(&query.name, self.all_with_face(query)?, &query.span)
    }

    fn single(&self, face: &FaceName, bodies: Vec<usize>, span: &Span) -> Result<usize, Diagnostic> {
        if let [body] = bodies[..] {
            return Ok(body);
        }
        let names: Vec<_> = bodies.iter().map(|b| self.list[*b].name.as_str()).collect();
        let message = format!("`{face}` is on several bodies ({}): which one is meant is ambiguous", names.join(", "));
        Err(Diagnostic::new("E0402", message, span.clone()))
    }

    fn with_edges(&self, query: &EdgeQuery) -> Result<usize, Diagnostic> {
        let span = query.span.clone();
        match &query.kind {
            EdgeQueryKind::Between(a, b) => {
                let [on_a, on_b] =
                    [a, b].map(|name| self.all_with_face(&FaceQuery { name: name.clone(), span: span.clone() }));
                let (on_a, on_b) = (on_a?, on_b?);
                let both: Vec<_> = on_a.iter().copied().filter(|i| on_b.contains(i)).collect();
                if both.is_empty() {
                    let message = format!("`{a}` and `{b}` do not touch along an edge: they are on different bodies");
                    return Err(Diagnostic::new("E0403", message, span));
                }
                self.single(a, both, &span)
            }
            EdgeQueryKind::AllOf(face) => self.with_face(&FaceQuery { name: face.clone(), span }),
            EdgeQueryKind::Intersection(feature) => {
                let new = |name| self.merges.get(feature).is_some_and(|m| m.iter().any(|[_, new]| new.contains(name)));
                self.list
                    .iter()
                    .position(|b| b.solid.names.iter().any(new))
                    .ok_or_else(|| Diagnostic::new("E0403", format!("`{feature}` was not merged with anything"), span))
            }
        }
    }

    fn add(&mut self, feature: &Feature, name: &str, solid: Solid) -> Result<(), Diagnostic> {
        if self.list.iter().any(|b| b.name == name) {
            let message = format!("there is already a body `{name}`");
            return Err(Diagnostic::new("E0106", message, feature.span.clone()));
        }
        self.list.push(Body { name: name.to_string(), solid });
        Ok(())
    }

    /// Puts new matter where `choice` says.
    fn join(&mut self, feature: &Feature, solid: Solid, choice: &BodyChoice) -> Result<(), Diagnostic> {
        let touched = match choice {
            BodyChoice::New(name) => return self.add(feature, name.as_ref().unwrap_or(&feature.name), solid),
            BodyChoice::Existing(body) => {
                let index = self.find(body)?;
                if self.meet(feature, index, &solid.shape, &feature.name, &body.span)?.is_none() {
                    return Err(apart(&feature.name, body));
                }
                vec![index]
            }
            BodyChoice::Auto => {
                let mut touched = Vec::new();
                for index in 0..self.list.len() {
                    if self.meet(feature, index, &solid.shape, &feature.name, &feature.span)?.is_some() {
                        touched.push(index);
                    }
                }
                touched
            }
        };
        let Some((&home, others)) = touched.split_first() else {
            return self.add(feature, &feature.name, solid);
        };
        let sides = touched.iter().map(|i| [self.list[*i].solid.names.clone(), solid.names.clone()]).collect();
        self.merges.insert(feature.name.clone(), sides);
        self.absorb(feature, home, solid, &feature.name, &feature.span)?;
        for index in others.iter().rev() {
            let other = self.list.remove(*index);
            self.absorb(feature, home, other.solid, &other.name, &feature.span)?;
        }
        Ok(())
    }

    /// The union of a body and a shape, `None` when they are apart.
    fn meet(
        &self,
        feature: &Feature,
        index: usize,
        shape: &Shape,
        what: &str,
        span: &Span,
    ) -> Result<Option<OpResult>, Diagnostic> {
        let body = &self.list[index];
        let (contact, op) = body.solid.shape.fuse(shape).map_err(|e| kernel_error(feature, e))?;
        match contact {
            Contact::Apart => Ok(None),
            Contact::Joined => Ok(Some(op)),
            Contact::Edge => {
                let message = format!(
                    "`{what}` and body `{}` touch only along an edge or at a point: this cannot be made in one piece",
                    body.name
                );
                Err(Diagnostic::new("E0412", message, span.clone())
                    .with_hint("move one of them by at least 0.1 mm, so that they overlap or share a face"))
            }
        }
    }

    /// Merges a solid into a body; false when they are apart.
    fn absorb(
        &mut self,
        feature: &Feature,
        index: usize,
        solid: Solid,
        what: &str,
        span: &Span,
    ) -> Result<bool, Diagnostic> {
        let Some(op) = self.meet(feature, index, &solid.shape, what, span)? else { return Ok(false) };
        self.list[index].solid.become_result(feature, op, &solid.names);
        Ok(true)
    }

    fn combine(&mut self, feature: &Feature, combine: &Combine) -> Result<(), Diagnostic> {
        self.needed(feature)?;
        for tool in &combine.tools {
            let index = self.find(tool)?;
            if tool.name == combine.target.name {
                let message = format!("`{}` cannot be combined with itself", tool.name);
                return Err(Diagnostic::new("E0410", message, tool.span.clone()));
            }
            let solid = self.list.remove(index).solid;
            let target = self.find(&combine.target)?;
            let body = &mut self.list[target].solid;
            let sides = [body.names.clone(), solid.names.clone()];
            self.merges.entry(feature.name.clone()).or_default().push(sides);
            match combine.op {
                CombineOp::Union => {
                    if !self.absorb(feature, target, solid, &tool.name, &tool.span)? {
                        return Err(apart(&tool.name, &combine.target));
                    }
                }
                CombineOp::Subtract => {
                    if !body.cut(feature, &solid)? {
                        let message = format!("`{}` removes nothing from `{}`", tool.name, combine.target.name);
                        return Err(Diagnostic::new("E0502", message, tool.span.clone()));
                    }
                }
                CombineOp::Intersect => {
                    let op = body.shape.common(&solid.shape).map_err(|e| {
                        let message = format!("`{}` and `{}` have nothing in common", tool.name, combine.target.name);
                        Diagnostic::new("E0411", format!("{message} ({e})"), tool.span.clone())
                    })?;
                    body.become_result(feature, op, &solid.names);
                }
            }
        }
        Ok(())
    }

    fn shell(&mut self, feature: &Feature, shell: &Shell, thickness: f64) -> Result<(), Diagnostic> {
        self.needed(feature)?;
        let index = self.with_face(&shell.open_faces[0])?;
        let Some(only) = &shell.only else {
            self.list[index].solid = self.list[index].solid.shell(feature, shell, thickness)?;
            return Ok(());
        };
        // Hollow the extrusion alone, as it was made; what that removes from it is then removed from the body.
        let Some(Extrusion { profiles, from, to }) = self.extrusions.get(only.name.as_str()) else {
            let message = format!("there is no extrusion `{}` above", only.name);
            return Err(Diagnostic::new("E0201", message, only.span.clone()));
        };
        let alone = Feature { name: only.name.clone(), ..feature.clone() };
        let mut inside = sweep(&alone, profiles, |p| extrude(p, *from, *to))?;
        let walls = inside.shell(feature, shell, thickness)?;
        inside.cut(feature, &walls)?;
        if self.list[index].solid.cut(feature, &inside)? { Ok(()) } else { Err(removes_nothing(feature)) }
    }

    /// Drills screw holes. Returns their number.
    fn drill(
        &mut self,
        feature: &Feature,
        hole: &Hole,
        depth: Option<f64>,
        values: &Values,
    ) -> Result<usize, Diagnostic> {
        self.needed(feature)?;
        let kernel = |e: KernelError| kernel_error(feature, e);
        let [on_face, normal] = self.plane(&hole.face)?;
        let index = self.with_face(&hole.face)?;
        // Position of each hole, and where the text gives it.
        let spots: Vec<(Point3, Span)> = match &hole.at {
            HolePositions::Points(points) => {
                let (origin, u, v) = self.hole_axes(&hole.face.name, on_face, normal);
                let spot = |at: &ExprPoint| {
                    let [a, b] = values.point(at)?;
                    within_reach("a position", a, &at[0].span)?;
                    within_reach("a position", b, &at[1].span)?;
                    let point = std::array::from_fn(|i| origin[i] + a * u[i] + b * v[i]);
                    Ok((point, at[0].span.start..at[1].span.end))
                };
                points.iter().map(spot).collect::<Result<_, _>>()?
            }
            HolePositions::CentersOf(face) => {
                let extrusion = self.extrusions.get(face.name.feature.as_str());
                let (Some(extrusion), FaceRole::Start | FaceRole::End) = (extrusion, &face.name.role) else {
                    let message = format!("`{}` has no centres: it is not the end of an extrusion", face.name);
                    return Err(Diagnostic::new("E0405", message, face.span.clone()));
                };
                let center = |profile: &Profile| {
                    let [x, y] = centroid(profile);
                    let point = profile.frame.point(x, y, 0.);
                    // Brought onto the drilled face.
                    let height = dot(point, normal) - dot(on_face, normal);
                    (std::array::from_fn(|i| point[i] - height * normal[i]), face.span.clone())
                };
                extrusion.profiles.iter().map(center).collect()
            }
        };
        let solid = &mut self.list[index].solid;
        let [low, high] = solid.shape.bounds().map_err(kernel)?;
        // Without a depth, longer than any path through the body.
        let height = depth.unwrap_or_else(|| (0..3).map(|i| high[i] - low[i]).sum());
        let direction = normal.map(|c| -c);
        let radius = hole.diameter / 2.;
        let cylinders: Vec<_> =
            spots.iter().map(|(base, _)| Cylinder { base: *base, direction, radius, height }).collect();
        let op = solid.shape.drill(&cylinders).map_err(kernel)?;
        for (i, (_, span)) in spots.iter().enumerate() {
            if !op.history.contains(&FaceOrigin::Tool(i)) {
                let message = format!("hole {} removes no material", i + 1);
                return Err(Diagnostic::new("E0502", message, span.clone())
                    .with_hint("see where positions are measured from in the rules of the language"));
            }
        }
        let mut names = after(&op.history, &feature.name, &solid.names, &[], None);
        for (face, origin) in op.history.iter().enumerate() {
            if let FaceOrigin::Tool(i) = *origin
                && op.shape.plane(face).map_err(kernel)?.is_some()
            {
                names[face].role = FaceRole::Floor(i);
            }
        }
        *solid = Solid { shape: op.shape, names };
        if let Some(head) = hole.countersink {
            solid.countersink(feature, &hole.face.name, (head - hole.diameter) / 2.)?;
        }
        Ok(spots.len())
    }

    /// Origin and axes of the positions on a flat face, in the part. They come from the sketch behind the face, or
    /// from its plane alone: never from its outline, which other features change.
    fn hole_axes(&self, face: &FaceName, on_face: Point3, normal: Point3) -> (Point3, Point3, Point3) {
        if let Some(extrusion) = self.extrusions.get(face.feature.as_str()) {
            let frame = &extrusion.profiles[0].frame;
            let segments = || extrusion.profiles.iter().flat_map(Profile::contours).flatten();
            match &face.role {
                FaceRole::Start => return (frame.point(0., 0., extrusion.from), frame.x, frame.y),
                FaceRole::End => return (frame.point(0., 0., extrusion.to), frame.x, frame.y),
                FaceRole::Side(name) => {
                    if let Some(Segment { start, end, .. }) = segments().find(|s| s.name == *name) {
                        let delta = [end[0] - start[0], end[1] - start[1]];
                        let length = delta[0].hypot(delta[1]);
                        let middle = [(start[0] + end[0]) / 2., (start[1] + end[1]) / 2.];
                        let origin = frame.point(middle[0], middle[1], (extrusion.from + extrusion.to) / 2.);
                        return (origin, frame.direction(delta.map(|d| d / length)), frame.normal);
                    }
                }
                _ => {}
            }
        }
        // Any other flat face: u level and v upwards, X and Y when the face itself is level. On a face square to an
        // axis, these are the axes of the sketch plane parallel to it, even seen from behind.
        let Frame { origin, x: mut u, y: v, .. } = face_frame(on_face, normal);
        if v[2].abs() < 1e-9 {
            return (origin, u, [0., 1., 0.]);
        }
        if u[0] + u[1] < -1e-9 || ((u[0] + u[1]).abs() <= 1e-9 && u[0] < 0.) {
            u = u.map(|c| -c);
        }
        (origin, u, v)
    }

    /// See [`Build::hole_frames`].
    fn hole_frames(&self) -> Result<Vec<Option<Frame>>, KernelError> {
        let faces =
            self.list.iter().flat_map(|b| b.solid.names.iter().enumerate().map(|(i, n)| (&b.solid.shape, i, n)));
        faces
            .map(|(shape, face, name)| {
                Ok(shape.plane(face)?.map(|[on_face, normal]| {
                    let (origin, x, y) = self.hole_axes(name, on_face, normal);
                    Frame { origin, x, y, normal }
                }))
            })
            .collect()
    }

    /// Frame of a sketch.
    fn frame(&self, plane: &SketchPlane, values: &Values) -> Result<Frame, Diagnostic> {
        Ok(match plane {
            SketchPlane::Named(plane) => (*plane).into(),
            SketchPlane::Face(face) => {
                let [on_face, normal] = self.plane(face)?;
                face_frame(on_face, normal)
            }
            SketchPlane::Offset(from, distance) => {
                let frame = self.frame(from, values)?;
                let distance = within_reach("the offset", values.eval(distance)?, &distance.span)?;
                Frame { origin: frame.point(0., 0., distance), ..frame }
            }
        })
    }

    /// Removes a solid from every body.
    fn cut(&mut self, feature: &Feature, tool: &Solid) -> Result<(), Diagnostic> {
        let mut found = false;
        for body in &mut self.list {
            found |= body.solid.cut(feature, tool)?;
        }
        if found { Ok(()) } else { Err(removes_nothing(feature)) }
    }

    /// Far enough from this point to be outside of every body, in any direction.
    fn reach(&self, from: Point3) -> Result<f64, KernelError> {
        let mut reach = 0f64;
        for body in &self.list {
            let [low, high] = body.solid.shape.bounds()?;
            reach = reach.max((0..3).map(|i| (low[i] - from[i]).abs().max((high[i] - from[i]).abs())).sum());
        }
        Ok(reach + 1.)
    }

    /// Distance to the back of the first wall in the way of a tool.
    fn first_wall(&self, tool: &Shape, from: Point3, direction: Point3) -> Result<Option<f64>, KernelError> {
        let mut first: Option<[f64; 2]> = None;
        for body in &self.list {
            if let Some(wall) = body.solid.shape.first_wall(tool, from, direction)?
                && first.is_none_or(|f| wall[0] < f[0])
            {
                first = Some(wall);
            }
        }
        Ok(first.map(|wall| wall[1]))
    }

    /// Ends of an extrusion that stops at the plane of a face.
    fn up_to(&self, face: &FaceQuery, frame: &Frame) -> Result<(f64, f64), Diagnostic> {
        let [point, normal] = self.plane(face)?;
        let height = dot(point, frame.normal) - dot(frame.origin, frame.normal);
        if dot(normal, frame.normal).abs() < 1. - 1e-9 || height.abs() < 1e-6 {
            let what = if height.abs() < 1e-6 { "in the plane of" } else { "not parallel to" };
            let message = format!("`{}` is {what} the sketch: the extrusion cannot stop there", face.name);
            return Err(Diagnostic::new("E0406", message, face.span.clone()));
        }
        Ok((height.min(0.), height.max(0.)))
    }

    /// Point and outward normal of a flat face. A face cut in several parts, or on several bodies, still has a single
    /// plane.
    fn plane(&self, face: &FaceQuery) -> Result<[Point3; 2], Diagnostic> {
        let error = |code, message: String| Diagnostic::new(code, message, face.span.clone());
        let solids = self.all_with_face(face)?.into_iter().map(|i| &self.list[i].solid);
        let faces = solids
            .flat_map(|s| (0..s.names.len()).filter(move |f| s.names[*f] == face.name).map(move |f| (&s.shape, f)));
        let mut found: Option<[Point3; 2]> = None;
        for (shape, f) in faces {
            let plane = shape.plane(f).map_err(|e| error("E0501", format!("geometry kernel: {e}")))?;
            let Some([point, normal]) = plane else {
                return Err(error("E0405", format!("`{}` is not flat", face.name)));
            };
            if found.is_some_and(|[p, n]| dot(n, normal) < 1. - 1e-9 || (dot(p, n) - dot(point, n)).abs() > 1e-6) {
                return Err(error("E0402", format!("`{}` names faces in different planes", face.name)));
            }
            found = Some([point, normal]);
        }
        found.ok_or_else(|| error("E0401", format!("there is no face `{}`", face.name)))
    }

    /// Fillet or chamfer; `size` is its name, value and place in the text. Returns the number of edges.
    fn blend(
        &mut self,
        feature: &Feature,
        queries: &[EdgeQuery],
        (what, size, expr): (&str, f64, &Expr),
        op: impl Fn(&Shape, &[usize], f64) -> Result<OpResult, KernelError>,
    ) -> Result<usize, Diagnostic> {
        self.needed(feature)?;
        let owners = queries.iter().map(|q| self.with_edges(q)).collect::<Result<Vec<_>, _>>()?;
        let mut count = 0;
        for (index, Body { solid, .. }) in self.list.iter_mut().enumerate() {
            let own: Vec<_> =
                queries.iter().zip(&owners).filter(|(_, o)| **o == index).map(|(q, _)| q.clone()).collect();
            if own.is_empty() {
                continue;
            }
            let edges = solid.shape.edges().map_err(|e| kernel_error(feature, e))?;
            let selected = find_edges(&solid.names, &edges, &own, &self.merges)?;
            let result = op(&solid.shape, &selected, size).map_err(|e| {
                let message = format!("a {what} of {size} mm does not fit on these edges ({e})");
                let error = Diagnostic::new("E0505", message, expr.span.clone());
                match largest(size, |s| op(&solid.shape, &selected, s).is_ok()) {
                    Some(fits) => {
                        error.with_hint(format!("the largest {what} that fits is about {fits} mm")).with_limit(fits)
                    }
                    None => error.with_hint(format!("try a smaller {what}")),
                }
            })?;
            let names = after(&result.history, &feature.name, &solid.names, &edges, None);
            *solid = Solid { shape: result.shape, names };
            count += selected.len();
        }
        Ok(count)
    }
}

fn apart(what: &str, body: &Reference) -> Diagnostic {
    Diagnostic::new("E0411", format!("`{what}` does not touch body `{}`", body.name), body.span.clone())
        .with_hint("they must overlap or share a face")
}

impl Solid {
    /// Takes the result of an operation with another solid, whose faces have these names.
    fn become_result(&mut self, feature: &Feature, op: OpResult, other: &[FaceName]) {
        let names = after(&op.history, &feature.name, &[&self.names[..], other].concat(), &[], None);
        *self = Solid { shape: op.shape, names };
    }

    fn shell(&self, feature: &Feature, shell: &Shell, thickness: f64) -> Result<Solid, Diagnostic> {
        let kernel = |e: KernelError| kernel_error(feature, e);
        if self.shape.solids().map_err(kernel)? > 1 {
            let message = "this body is in several separate pieces: only one piece can be hollowed at a time";
            return Err(Diagnostic::new("E0506", message, feature.span.clone()));
        }
        let open = shell.open_faces.iter().map(|f| find_face(&self.names, f)).collect::<Result<Vec<_>, _>>()?;
        let op = self.shape.shell(&open, thickness).map_err(|e| {
            let message = format!("walls of {thickness} mm do not fit in this body ({e})");
            let error = Diagnostic::new("E0506", message, shell.thickness.span.clone());
            match largest(thickness, |t| self.shape.shell(&open, t).is_ok()) {
                Some(fits) => error.with_hint(format!("the largest that fits is about {fits} mm")).with_limit(fits),
                None => error.with_hint("try a smaller thickness"),
            }
        })?;
        let names = after(&op.history, &feature.name, &self.names, &[], None);
        Ok(Solid { shape: op.shape, names })
    }

    /// Widens the mouth of the holes of `feature` on this face into a 90 degree cone, which is a chamfer.
    fn countersink(&mut self, feature: &Feature, face: &FaceName, size: f64) -> Result<(), Diagnostic> {
        let kernel = |e: KernelError| kernel_error(feature, e);
        let edges = self.shape.edges().map_err(kernel)?;
        let is_bore = |f: usize| {
            let name = &self.names[f];
            name.feature == feature.name && matches!(name.role, FaceRole::Bore(_))
        };
        let is_mouth =
            |[a, b]: [usize; 2]| (self.names[a] == *face && is_bore(b)) || (self.names[b] == *face && is_bore(a));
        let mouths: Vec<_> = (0..edges.len()).filter(|e| is_mouth(edges[*e])).collect();
        let op = self.shape.chamfer(&mouths, size).map_err(|e| {
            let message = format!("a countersink {size} mm deep does not fit here ({e})");
            Diagnostic::new("E0505", message, feature.span.clone())
                .with_hint("it needs a wall thicker than that, and a flat face all around the hole")
        })?;
        let names = after(&op.history, &feature.name, &self.names, &edges, None);
        *self = Solid { shape: op.shape, names };
        Ok(())
    }

    /// Removes a solid; false when there was nothing to remove.
    fn cut(&mut self, feature: &Feature, tool: &Solid) -> Result<bool, Diagnostic> {
        let kernel = |e: KernelError| kernel_error(feature, e);
        let op = self.shape.cut(&tool.shape).map_err(kernel)?;
        let before = self.shape.volume().map_err(kernel)?;
        // The tool leaves a face, unless it takes away a whole piece. Volumes alone are only exact to about 12 digits.
        let tool_face = |o: &FaceOrigin| matches!(o, FaceOrigin::Kept(i) if *i >= self.names.len());
        if !op.history.iter().any(tool_face) && before - op.shape.volume().map_err(kernel)? < before * 1e-10 {
            return Ok(false);
        }
        self.become_result(feature, op, &tool.names);
        Ok(true)
    }
}
