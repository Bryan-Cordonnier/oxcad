//! Setting up a new function: which one, its faces, edges and values, and the text it would write. Without any
//! screen. Owned by the tools agent.
//!
//! Faces and edges are always chosen among those of `base`, the part without the new function: what only exists in the
//! preview cannot be written in the part.

use crate::app::App;
use crate::camera::{Camera, dot};
use crate::scene::{Hit, Scene, Selection};
use crate::session::Target;
use crate::sketching;
use crate::words::typed_number;
use oxcad_lang::{add_feature, fresh_name};
use oxcad_model::*;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Sketch,
    Extrude,
    Cut,
    Hole,
    Fillet,
    Chamfer,
}

impl Tool {
    pub const ALL: [Tool; 6] = [Tool::Sketch, Tool::Extrude, Tool::Cut, Tool::Hole, Tool::Fillet, Tool::Chamfer];

    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Tool::Sketch => ("Nouvelle esquisse", "New sketch"),
            Tool::Extrude => ("Extrusion", "Extrusion"),
            Tool::Cut => ("Enlèvement", "Cut"),
            Tool::Hole => ("Trous", "Holes"),
            Tool::Fillet => ("Congé", "Fillet"),
            Tool::Chamfer => ("Chanfrein", "Chamfer"),
        }
    }

    pub fn hint(self) -> (&'static str, &'static str) {
        match self {
            Tool::Sketch => ("Dessiner sur un plan ou une face plate", "Draw on a plane or a flat face"),
            Tool::Extrude => ("Donner de l'épaisseur à une esquisse", "Give thickness to a sketch"),
            Tool::Cut => ("Enlever de la matière avec une esquisse", "Remove material with a sketch"),
            Tool::Hole => ("Trous pour des vis", "Holes for screws"),
            Tool::Fillet => ("Arrondir des arêtes", "Round edges"),
            Tool::Chamfer => ("Casser des arêtes à 45 degrés", "Cut edges at 45 degrees"),
        }
    }

    fn keyword(self) -> &'static str {
        match self {
            Tool::Sketch => "sketch",
            Tool::Extrude => "extrude",
            Tool::Cut => "cut",
            Tool::Hole => "hole",
            Tool::Fillet => "fillet",
            Tool::Chamfer => "chamfer",
        }
    }
}

/// The kind of hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Clearance,
    Tap,
    Insert,
}

impl Fit {
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Fit::Clearance => ("Passage", "Clearance"),
            Fit::Tap => ("Taraudage", "Tapping"),
            Fit::Insert => ("Insert", "Insert"),
        }
    }

    fn word(self) -> &'static str {
        match self {
            Fit::Clearance => "clearance",
            Fit::Tap => "tap",
            Fit::Insert => "heat_insert",
        }
    }

    /// Drilled diameter, when this screw exists in this kind.
    pub fn diameter(self, screw: &str) -> Option<f64> {
        match self {
            Fit::Clearance => clearance_diameter(screw),
            Fit::Tap => tap_diameter(screw),
            Fit::Insert => heat_insert_hole(screw).map(|h| h.0),
        }
    }
}

pub const SCREWS: [&str; 6] = ["M2", "M3", "M4", "M5", "M6", "M8"];

/// Why a click did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotFlat,
    NotAnEdge,
    OtherFace,
    Unsure,
}

pub struct Creating {
    pub tool: Tool,
    /// The part without the new function.
    pub base: Arc<Scene>,
    /// Internal name of the new function.
    name: String,
    /// Extrusion and cut: internal name of the sketch.
    pub sketch: String,
    /// Length, depth, radius or width, as typed.
    pub size: String,
    pub through: bool,
    /// Extrusion and cut: usual, the other way, both sides.
    pub direction: usize,
    /// Holes: the drilled face, then each position as typed.
    pub face: Option<FaceName>,
    pub holes: Vec<[String; 2]>,
    pub screw: &'static str,
    pub fit: Fit,
    pub countersunk: bool,
    pub edges: Vec<EdgeQueryKind>,
    /// Clicks in the view fill the field of faces or edges.
    pub picking: bool,
    /// An empty part has been framed once on what is being made: the view does not move any more.
    pub(crate) framed: bool,
    pub refusal: Option<Refusal>,
}

/// Sketches that a function can use, then whether one already does.
pub fn sketches(part: &Part, scene: &Scene) -> Vec<(String, bool)> {
    let usable = |name: &str| {
        let report = scene.report.features.iter().find(|f| f.name == name).and_then(|f| f.sketch.as_ref());
        report.is_some_and(|s| s.unfinished.is_none() && s.conflict.is_empty())
    };
    let used = |name: &str| {
        part.features.iter().any(|f| match &f.kind {
            FeatureKind::Extrude(e) => e.profile == name,
            FeatureKind::Cut(c) => c.profile.name == name,
            FeatureKind::Revolve(r) => r.profile.name == name,
            _ => false,
        })
    };
    let all = part.features.iter().filter(|f| matches!(f.kind, FeatureKind::Sketch(_)) && usable(&f.name));
    all.map(|f| (f.name.clone(), used(&f.name))).collect()
}

/// Why this tool cannot be used now.
pub fn blocked(app: &App, tool: Tool) -> Option<(&'static str, &'static str)> {
    let Some(document) = &app.session.document else {
        return Some(("Créez ou ouvrez une pièce d'abord.", "Create or open a part first."));
    };
    let Ok(part) = document.part() else {
        return Some(("La pièce est illisible.", "The part cannot be read."));
    };
    // While another function is set up, its base is the part itself.
    let scene = match &app.creating {
        Some(creating) => &creating.base,
        None if app.session.build_error.is_some() => {
            return Some(("Corrigez d'abord l'erreur de la pièce.", "Fix the error of the part first."));
        }
        None => match &app.session.scene {
            Some(scene) if !app.session.is_rebuilding() => scene,
            _ => return Some(("La pièce se reconstruit.", "The part is rebuilding.")),
        },
    };
    let volume = !scene.mesh.triangles.is_empty();
    match tool {
        Tool::Sketch => None,
        Tool::Cut | Tool::Hole | Tool::Fillet | Tool::Chamfer if !volume => {
            Some(("Il n'y a pas encore de volume.", "There is no volume yet."))
        }
        Tool::Extrude | Tool::Cut if sketches(part, scene).is_empty() => {
            let mut drawn = scene.report.features.iter().filter_map(|f| f.sketch.as_ref()?.unfinished.as_ref());
            // An open or an empty drawing is another matter.
            if drawn.any(|e| !["E0301", "E0303"].contains(&e.code)) {
                return Some((
                    "L'esquisse ne peut pas encore servir : ouvrez-la, la raison y est écrite.",
                    "The sketch cannot be used yet: open it, the reason is written there.",
                ));
            }
            Some(("Dessinez d'abord une esquisse fermée.", "Draw a closed sketch first."))
        }
        _ => None,
    }
}

/// Opens a tool, with what is selected in the view. Anything else set up is dropped, nothing of it was written.
pub fn start(app: &mut App, tool: Tool) {
    app.commit_typing();
    if app.sketching.is_some() || app.session.question().is_some() || blocked(app, tool).is_some() {
        return;
    }
    let base = match app.creating.take() {
        Some(creating) => creating.base,
        None => match &app.session.scene {
            Some(scene) => scene.clone(),
            None => return,
        },
    };
    app.session.accept();
    app.session.try_text(None);
    let (Some(document), Some(part)) = (&app.session.document, app.session.part()) else { return };
    let usable = sketches(part, &base);
    let sketch = usable.iter().rev().find(|s| !s.1).or(usable.last()).map(|s| s.0.clone()).unwrap_or_default();
    let size = match tool {
        Tool::Extrude => "10",
        Tool::Cut | Tool::Hole => "5",
        _ => "1",
    };
    let mut creating = Creating {
        tool,
        name: fresh_name(document.text(), None, tool.keyword()),
        sketch,
        size: size.into(),
        through: tool == Tool::Hole,
        direction: 0,
        face: None,
        holes: Vec::new(),
        screw: "M3",
        fit: Fit::Clearance,
        countersunk: false,
        edges: Vec::new(),
        picking: true,
        framed: false,
        refusal: None,
        base,
    };
    creating.take_selection(app.session.selection.take());
    if tool != Tool::Sketch {
        leave_the_flat_view(app, &creating.base);
    }
    app.refused = None;
    app.notice = None;
    app.creating = Some(creating);
}

/// Straight at a sketch, as it is left after drawing, a change of thickness cannot be seen. A view that was turned by
/// hand no longer is straight, and stays.
fn leave_the_flat_view(app: &mut App, scene: &Scene) {
    let camera = app.camera;
    let straight_at = |frame: &Frame| {
        let mut straight = camera;
        straight.face(frame);
        (straight.yaw - camera.yaw).abs() < 1e-4 && (straight.pitch - camera.pitch).abs() < 1e-4
    };
    if scene.sketches.iter().any(|s| straight_at(&s.frame)) {
        let usual = Camera::default();
        (app.camera.yaw, app.camera.pitch, app.fit) = (usual.yaw, usual.pitch, true);
    }
}

/// Escape: forgets the last choice, then the function.
pub fn back(app: &mut App) {
    if let Some(creating) = &mut app.creating {
        creating.refusal = None;
        if creating.holes.pop().is_some() || creating.edges.pop().is_some() {
            return;
        }
        if creating.face.take().is_some() {
            return;
        }
    }
    cancel(app);
}

/// What must be done before anything else.
pub const UNFINISHED: (&str, &str) =
    ("Ajoutez ou annulez d'abord la fonction en cours.", "Add or cancel the current function first.");

/// ✖: the part was never touched.
pub fn cancel(app: &mut App) {
    app.session.try_text(None);
    (app.creating, app.notice) = (None, None);
}

/// Shows what the settings would give.
pub fn refresh(app: &mut App) {
    if app.creating.is_some() {
        let text = candidate(app);
        app.session.try_text(text);
    }
}

/// The part with the new function, when its settings are complete.
fn candidate(app: &App) -> Option<String> {
    app.creating.as_ref()?.text(app.session.document.as_ref()?.text())
}

/// ✔ is possible: what is shown is what would be written, and it builds.
pub fn can_add(app: &App) -> bool {
    candidate(app).is_some_and(|c| app.session.shown().is_some_and(|s| s.0 == c) && app.session.is_up_to_date())
}

/// Why ✔ is not possible.
pub fn not_ready(app: &App) -> (&'static str, &'static str) {
    if candidate(app).is_none() {
        ("Les réglages ne sont pas complets.", "The settings are not complete.")
    } else if app.session.build_error.is_some() {
        (
            "Ces réglages ne vont pas : la raison est en bas de la vue.",
            "These settings do not work: the reason is at the bottom of the view.",
        )
    } else {
        ("La pièce se reconstruit.", "The part is rebuilding.")
    }
}

/// ✔: one change, one step to undo.
pub fn add(app: &mut App) {
    if !can_add(app) {
        return;
    }
    let (Some(text), Some(creating)) = (candidate(app), app.creating.take()) else { return };
    if app.session.apply(text).is_ok() {
        (app.row, app.notice) = (Some(Target::Feature(creating.name)), None);
    }
}

/// Writes the empty sketch and opens it for drawing. `plane` is `XY`, `XZ`, `YZ` or `face(..)`.
pub fn new_sketch(app: &mut App, plane: &str) {
    let (Some(creating), Some(document)) = (&app.creating, &app.session.document) else { return };
    let name = creating.name.clone();
    let Ok(text) = add_feature(document.text(), "sketch", &name, &[("plane", plane)], None) else { return };
    if app.session.apply(text).is_ok() {
        app.creating = None;
        app.row = Some(Target::Feature(name.clone()));
        sketching::start(app, &name);
    }
}

/// A click on the part while a function is set up; `at` is in points from the middle of the view, as for
/// [`crate::camera::Camera`].
pub fn clicked(app: &mut App, scene: &Scene, hit: Hit, at: [f32; 2]) {
    let (camera, lang) = (app.camera, app.lang);
    let Some(creating) = &mut app.creating else { return };
    if !creating.picking {
        return;
    }
    creating.refusal = None;
    match creating.tool {
        Tool::Extrude | Tool::Cut => {}
        Tool::Fillet | Tool::Chamfer => creating.toggle_edge(scene, hit),
        Tool::Sketch | Tool::Hole => {
            // The face under the cursor, even next to an edge.
            let Some(shown) = scene.pick_face(&camera, at) else { return };
            let name = &scene.face_names[shown];
            // Inside a hole of the preview, there is nothing more to choose.
            if name.feature == creating.name {
                return;
            }
            let Some((face, frame)) = creating.flat_face(name) else { return };
            if creating.tool == Tool::Sketch {
                let plane = format!("face({face})");
                return new_sketch(app, &plane);
            }
            // Positions of one face mean nothing on another.
            if !creating.holes.is_empty() && creating.face.as_ref() != Some(&face) {
                creating.refusal = Some(Refusal::OtherFace);
                return;
            }
            creating.face = Some(face);
            if let Some(position) = on_face(&camera, at, &frame) {
                creating.holes.push(position.map(|v| lang.number(v)));
            }
        }
    }
}

/// Where the cursor is on the plane of a face, in the axes of the positions of its holes, to 0.1 mm.
fn on_face(camera: &Camera, at: [f32; 2], frame: &Frame) -> Option<[f64; 2]> {
    let [right, up, eye] = camera.axes();
    let start: [f32; 3] = std::array::from_fn(|i| {
        camera.target[i] + (right[i] * at[0] - up[i] * at[1]) * camera.scale - frame.origin[i] as f32
    });
    let [x, y, normal] = [frame.x, frame.y, frame.normal].map(|v| v.map(|c| c as f32));
    let facing = dot(eye, normal);
    if facing.abs() < 1e-3 {
        return None;
    }
    let along = -dot(start, normal) / facing;
    let p: [f32; 3] = std::array::from_fn(|i| start[i] + along * eye[i]);
    // Adding 0 turns -0 into 0.
    Some([x, y].map(|axis| (f64::from(dot(p, axis)) * 10.).round() / 10. + 0.))
}

impl Creating {
    fn take_selection(&mut self, selection: Option<Selection>) {
        match (self.tool, selection) {
            (Tool::Hole, Some(Selection::Face(face))) => {
                self.face = self.flat_face(&face).map(|f| f.0);
            }
            (Tool::Fillet | Tool::Chamfer, Some(Selection::Edge(edge))) => self.edges.push(edge),
            // All around the face.
            (Tool::Fillet | Tool::Chamfer, Some(Selection::Face(face))) => {
                let base = &self.base;
                let around = (0..base.edges.len())
                    .filter(|e| !base.is_seam(*e) && base.edges[*e].iter().any(|f| base.face_names[*f] == face));
                self.edges = around.filter_map(|e| base.edge_queries[e].clone()).collect();
            }
            _ => {}
        }
    }

    /// This face of the part, when a sketch or holes can go on it.
    fn flat_face(&mut self, name: &FaceName) -> Option<(FaceName, Frame)> {
        let Some(Hit::Face(face)) = self.base.find(&Selection::Face(name.clone())) else {
            self.refusal = Some(Refusal::Unsure);
            return None;
        };
        let Some(frame) = self.base.hole_frames[face] else {
            self.refusal = Some(Refusal::NotFlat);
            return None;
        };
        Some((name.clone(), frame))
    }

    /// The edge of the part that was clicked: itself, or the one that the preview replaced by a face.
    fn base_edge(&self, scene: &Scene, hit: Hit) -> Option<EdgeQueryKind> {
        let exists = |query: &EdgeQueryKind| self.base.find(&Selection::Edge(query.clone())).is_some();
        let faces: Vec<&FaceName> = match hit {
            Hit::Face(face) => vec![&scene.face_names[face]],
            Hit::Edge(edge) => match &scene.edge_queries[edge] {
                Some(query) if exists(query) => return Some(query.clone()),
                _ => scene.edges[edge].iter().map(|f| &scene.face_names[*f]).collect(),
            },
        };
        let new = faces.into_iter().filter(|f| f.feature == self.name);
        let mut replaced = new.filter_map(|f| match &f.role {
            FaceRole::Blend(a, b) => Some((a, b)),
            _ => None,
        });
        let (a, b) = replaced.next()?;
        let both = [(a, b), (b, a)].map(|(a, b)| EdgeQueryKind::Between((**a).clone(), (**b).clone()));
        both.into_iter().find(exists)
    }

    fn toggle_edge(&mut self, scene: &Scene, hit: Hit) {
        let Some(edge) = self.base_edge(scene, hit) else {
            let unsure = matches!(hit, Hit::Edge(e) if scene.edge_queries[e].is_none());
            self.refusal = Some(if unsure { Refusal::Unsure } else { Refusal::NotAnEdge });
            return;
        };
        match self.edges.iter().position(|e| *e == edge) {
            Some(i) => _ = self.edges.remove(i),
            None => self.edges.push(edge),
        }
    }

    /// What to light in a view of `scene`, which may be the preview.
    pub fn highlights(&self, scene: &Scene) -> Vec<Hit> {
        let face = self.face.iter().filter_map(|f| scene.find(&Selection::Face(f.clone())));
        let edges = self.edges.iter().filter_map(|edge| {
            scene.find(&Selection::Edge(edge.clone())).or_else(|| {
                // In the preview, the face that replaced it.
                let EdgeQueryKind::Between(a, b) = edge else { return None };
                let replaced = |f: &FaceName| {
                    let FaceRole::Blend(x, y) = &f.role else { return false };
                    f.feature == self.name && (**x == *a && **y == *b || **x == *b && **y == *a)
                };
                scene.face_names.iter().position(replaced).map(Hit::Face)
            })
        });
        face.chain(edges).collect()
    }

    /// The text of the part with the new function added to `text`, when the settings are complete.
    fn text(&self, text: &str) -> Option<String> {
        let number = |typed: &str| typed_number(typed).map(|v| v.to_string());
        let mut fields: Vec<(&str, String)> = Vec::new();
        match self.tool {
            Tool::Sketch => return None,
            Tool::Extrude | Tool::Cut => {
                if self.sketch.is_empty() {
                    return None;
                }
                fields.push(("profile", self.sketch.clone()));
                if self.tool == Tool::Extrude {
                    fields.push(("distance", number(&self.size)?));
                } else {
                    let depth = if self.through { "through".into() } else { number(&self.size)? };
                    fields.push(("depth", depth));
                }
                // `through` cuts on both sides.
                if self.direction > 0 && !(self.tool == Tool::Cut && self.through) {
                    fields.push(("direction", ["reverse", "symmetric"][self.direction - 1].into()));
                }
            }
            Tool::Hole => {
                let face = self.face.as_ref()?;
                let at: Option<Vec<String>> =
                    self.holes.iter().map(|[u, v]| Some(format!("({}, {})", number(u)?, number(v)?))).collect();
                let at = at.filter(|at| !at.is_empty())?;
                fields.push(("face", face.to_string()));
                fields.push(("at", format!("[{}]", at.join(", "))));
                fields.push(("size", self.screw.into()));
                fields.push(("fit", self.fit.word().into()));
                // An insert comes with its depth.
                if self.fit != Fit::Insert {
                    let depth = if self.through { "through".into() } else { number(&self.size)? };
                    fields.push(("depth", depth));
                }
                if self.countersinks() && self.countersunk {
                    fields.push(("head", "countersunk".into()));
                }
            }
            Tool::Fillet | Tool::Chamfer => {
                if self.edges.is_empty() {
                    return None;
                }
                let edges: Vec<String> = self.edges.iter().map(ToString::to_string).collect();
                fields.push(("edges", edges.join(" + ")));
                let size = if self.tool == Tool::Fillet { "radius" } else { "distance" };
                fields.push((size, number(&self.size)?));
            }
        }
        let fields: Vec<(&str, &str)> = fields.iter().map(|(n, v)| (*n, v.as_str())).collect();
        add_feature(text, self.tool.keyword(), &self.name, &fields, None).ok()
    }

    /// A countersunk head can be asked for.
    pub fn countersinks(&self) -> bool {
        self.fit == Fit::Clearance && countersink_diameter(self.screw).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_the_screen_is_found_on_the_face() {
        let camera = Camera { target: [3., 4., 5.], scale: 0.25, ..Camera::default() };
        let frame = Frame { origin: [1., 2., 10.], x: [1., 0., 0.], y: [0., 1., 0.], normal: [0., 0., 1.] };
        let [x, y, _] = camera.project([13.5, -5.3, 10.]);
        assert_eq!(on_face(&camera, [x, y], &frame), Some([12.5, -7.3]));
    }
}
