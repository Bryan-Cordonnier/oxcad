//! What the user is doing, without any screen: the open part, the rebuild in progress, the function being edited.
//! The panels only draw this and call its methods.

use crate::document::{Document, SaveError, write_atomic};
use crate::scene::{Scene, Selection};
use crate::sketching::check;
use crate::words::{Names, dimension, is_from_elsewhere};
use crate::worker::{self, Reply, Request};
use oxcad_engine::{Build, BuiltBody, SketchReport};
use oxcad_model::*;
use std::io::{self, Cursor};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

/// Where a number is written in the part.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Slot {
    Param(String),
    /// Feature, then field.
    Field(String, &'static str),
    /// Feature, hole, then 0 along or 1 across.
    HoleAt(String, usize, usize),
    /// Sketch, then constraint.
    Dimension(String, String),
    /// Sketch, then a `rect` or a `circle { .. }` in it, then its field.
    Shape(String, String, &'static str),
}

impl Slot {
    /// The sketch that this number shapes.
    fn sketch(&self) -> Option<&str> {
        match self {
            Slot::Dimension(sketch, _) | Slot::Shape(sketch, ..) => Some(sketch),
            _ => None,
        }
    }
}

/// The user typed a number over a value that follows a parameter or a calculation: we ask, never decide.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub slot: Slot,
    pub value: f64,
    /// The parameter that can be changed instead, for the whole part.
    pub param: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Params,
    Feature(String),
}

/// A text that cannot be the part, and why: the reason is about a value written in that text.
pub type Refusal = (String, Diagnostic);

pub struct Editing {
    pub target: Target,
    /// Where ✖ goes back to.
    before: String,
}

pub struct Session {
    pub document: Option<Document>,
    /// The last valid rebuild, kept while the current text does not build.
    pub scene: Option<Arc<Scene>>,
    /// The same for the whole part: `scene` stops at the sketch being drawn.
    whole: Option<Arc<Scene>>,
    /// Why the current text does not build.
    pub build_error: Option<Diagnostic>,
    pub save_error: Option<SaveError>,
    pub selection: Option<Selection>,
    pub editing: Option<Editing>,
    question: Option<Question>,
    /// The last number typed in a sketch was refused: the text with it, and why. The part did not change.
    pub refused: Option<Refusal>,
    /// A text shown but not in the part yet, while a new function is set up.
    tried: Option<(String, Result<Part, Diagnostic>)>,
    /// The view stops after this function: what comes later is not rebuilt.
    until: Option<String>,
    revision: u64,
    done: u64,
    /// `None` only while closing.
    requests: Option<Sender<Request>>,
    replies: Receiver<Reply>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Session {
    /// The kernel crashes when the program ends in the middle of a rebuild.
    fn drop(&mut self) {
        self.requests = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Session {
    /// `wake` is called from another thread when a rebuild ends.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (requests, replies, thread) = worker::start(wake);
        Self {
            document: None,
            scene: None,
            whole: None,
            build_error: None,
            save_error: None,
            selection: None,
            editing: None,
            question: None,
            refused: None,
            tried: None,
            until: None,
            revision: 0,
            done: 0,
            requests: Some(requests),
            replies,
            thread: Some(thread),
        }
    }

    pub fn open(&mut self, path: &Path) -> io::Result<()> {
        let document = Document::open(path)?;
        self.document = Some(document);
        (self.scene, self.whole) = (None, None);
        self.save_error = None;
        self.selection = None;
        self.editing = None;
        (self.question, self.refused) = (None, None);
        self.tried = None;
        self.until = None;
        self.rebuild();
        Ok(())
    }

    /// Changes the whole text as one step that can be undone, saves and rebuilds. A text that does not load is
    /// refused. Build it with the functions of `oxcad_lang` that change a text.
    pub fn apply(&mut self, text: String) -> Result<(), Diagnostic> {
        let Some(document) = &mut self.document else { return Ok(()) };
        document.read(&text)?;
        self.tried = None;
        if document.replace(text) {
            self.changed();
        } else {
            self.rebuild();
        }
        Ok(())
    }

    /// Shows what a text would give, without touching the part; `None` goes back to the part.
    pub fn try_text(&mut self, text: Option<String>) {
        let Some(document) = &self.document else { return };
        if self.tried.as_ref().map(|t| &t.0) == text.as_ref() {
            return;
        }
        self.tried = text.map(|text| {
            let part = document.read(&text);
            (text, part)
        });
        self.rebuild();
    }

    /// Rebuilds the part only up to this function, or all of it with `None`.
    pub fn show_until(&mut self, feature: Option<String>) {
        if self.until != feature {
            self.until = feature;
            self.rebuild();
        }
    }

    /// The text and the part that the view is about: the one being tried, else the document.
    pub fn shown(&self) -> Option<(&str, Result<&Part, &Diagnostic>)> {
        match (&self.tried, &self.document) {
            (Some((text, part)), _) => Some((text, part.as_ref())),
            (None, Some(document)) => Some((document.text(), document.part())),
            (None, None) => None,
        }
    }

    pub fn part(&self) -> Option<&Part> {
        self.document.as_ref()?.part().ok()
    }

    /// Names in words of the current text.
    pub fn names(&self) -> Option<Names> {
        Some(Names::new(self.document.as_ref()?.text(), self.part()?))
    }

    pub fn is_rebuilding(&self) -> bool {
        self.done != self.revision
    }

    /// The scene shows the current text.
    pub fn is_up_to_date(&self) -> bool {
        self.scene.is_some() && !self.is_rebuilding() && self.build_error.is_none()
    }

    /// The scene is the whole part, and there is something in it.
    pub fn can_export(&self) -> bool {
        self.is_up_to_date()
            && self.tried.is_none()
            && self.until.is_none()
            && self.scene.as_ref().is_some_and(|s| !s.mesh.triangles.is_empty())
    }

    pub fn is_saved(&self) -> bool {
        self.document.as_ref().is_none_or(Document::is_saved)
    }

    /// Takes the finished rebuild, if any. Says whether the scene changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(reply) = self.replies.try_recv() {
            // An older text, or another part.
            if reply.revision != self.revision {
                continue;
            }
            self.done = reply.revision;
            match reply.result {
                Ok(scene) => {
                    // Chosen by name, so it survives; forgotten when it no longer exists.
                    self.selection = self.selection.take().filter(|s| scene.find(s).is_some());
                    if self.until.is_none() && self.tried.is_none() {
                        self.whole = Some(scene.clone());
                    }
                    self.scene = Some(scene);
                    self.build_error = None;
                    changed = true;
                }
                Err(error) => self.failed(error),
            }
        }
        changed
    }

    fn rebuild(&mut self) {
        self.revision += 1;
        self.build_error = None;
        let Some((text, part)) = self.shown() else { return };
        match part {
            Ok(part) => {
                let mut part = part.clone();
                if let Some(last) = part.features.iter().position(|f| Some(&f.name) == self.until.as_ref()) {
                    part.features.truncate(last + 1);
                }
                let request = Request { revision: self.revision, text: text.to_string(), part };
                let requests = self.requests.as_ref().expect("only taken when closing");
                requests.send(request).expect("the rebuild thread never ends before the window");
            }
            Err(error) => {
                let error = error.clone();
                self.failed(error);
                self.done = self.revision;
            }
        }
    }

    fn failed(&mut self, error: Diagnostic) {
        self.build_error = Some(error);
        if self.until.is_none() && self.tried.is_none() && self.whole.is_some() {
            self.scene = self.whole.clone();
        }
    }

    pub fn save(&mut self, force: bool) {
        if let Some(document) = &mut self.document {
            self.save_error = document.save(force).err();
        }
    }

    fn changed(&mut self) {
        self.refused = None;
        self.save(false);
        self.rebuild();
    }

    /// Takes what somebody else wrote in the file, when nothing is unsaved: one step that can be undone. Says whether
    /// it did.
    pub fn look_at_the_disk(&mut self) -> bool {
        if self.tried.is_some() || self.question().is_some() {
            return false;
        }
        let Some(document) = &mut self.document else { return false };
        if !document.take_disk_changes() {
            return false;
        }
        // ✖ goes back to their version, not over it.
        if let Some(editing) = &mut self.editing {
            editing.before = document.text().to_string();
        }
        self.refused = None;
        self.drop_missing_target();
        self.rebuild();
        true
    }

    pub fn undo(&mut self) {
        if self.document.as_mut().is_some_and(Document::undo) {
            self.drop_missing_target();
            self.changed();
        }
    }

    pub fn redo(&mut self) {
        if self.document.as_mut().is_some_and(Document::redo) {
            self.drop_missing_target();
            self.changed();
        }
    }

    fn drop_missing_target(&mut self) {
        let exists = |target: &Target| match target {
            Target::Params => true,
            Target::Feature(name) => self.feature(name).is_some(),
        };
        if self.editing.as_ref().is_some_and(|e| !exists(&e.target)) {
            self.editing = None;
        }
        self.question = None;
    }

    pub fn feature(&self, name: &str) -> Option<&Feature> {
        self.part()?.features.iter().find(|f| f.name == name)
    }

    /// Opens the settings of a function. Refused while a question waits for its answer.
    pub fn edit(&mut self, target: Target) {
        if self.question().is_some() || self.part().is_none() {
            return;
        }
        let before = self.document.as_ref().map(|d| d.text().to_string()).unwrap_or_default();
        self.editing = Some(Editing { target, before });
    }

    pub fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }

    pub fn accept(&mut self) {
        if self.question().is_none() {
            self.editing = None;
        }
    }

    /// Back to the values found when the settings were opened, as one step that can be undone.
    pub fn cancel(&mut self) {
        self.question = None;
        if let (Some(editing), Some(document)) = (self.editing.take(), &mut self.document)
            && document.replace(editing.before)
        {
            self.changed();
        }
    }

    /// Escape: first forgets the question, then closes the settings.
    pub fn back(&mut self) {
        if self.question.take().is_none() && self.editing.take().is_none() {
            self.selection = None;
        }
    }

    pub fn expr(&self, slot: &Slot) -> Option<&Expr> {
        let (feature, field) = match slot {
            Slot::Param(name) => return self.part()?.params.iter().find(|p| p.name == *name).map(|p| &p.value),
            Slot::Field(feature, field) => (feature, *field),
            Slot::HoleAt(feature, hole, axis) => {
                return match &self.feature(feature)?.kind {
                    FeatureKind::Hole(Hole { at: HolePositions::Points(at), .. }) => at.get(*hole)?.get(*axis),
                    _ => None,
                };
            }
            Slot::Shape(feature, name, field) => {
                let FeatureKind::Sketch(s) = &self.feature(feature)?.kind else { return None };
                if let Some(rect) = s.rects.iter().find(|r| r.name == *name) {
                    return match *field {
                        "size.x" => Some(&rect.size[0]),
                        "size.y" => Some(&rect.size[1]),
                        _ => rect.corner_radius.as_ref(),
                    };
                }
                return match &s.curves.iter().find(|c| c.name == *name)?.kind {
                    // The language reads `diameter: d` as the radius `d / 2`.
                    SketchCurveKind::Circle {
                        radius: Expr { kind: ExprKind::Binary(_, diameter, _), .. },
                        fixed: true,
                        ..
                    } => Some(diameter),
                    _ => None,
                };
            }
            Slot::Dimension(feature, name) => {
                return match &self.feature(feature)?.kind {
                    FeatureKind::Sketch(s) => {
                        s.constraints.iter().find(|c| c.name == *name).and_then(|c| dimension(&c.kind)).map(|d| d.0)
                    }
                    _ => None,
                };
            }
        };
        match (&self.feature(feature)?.kind, field) {
            (FeatureKind::Extrude(Extrude { extent: Extent::Distance(value), .. }), "distance") => Some(value),
            (FeatureKind::Cut(Cut { depth: CutDepth::Distance(value), .. }), "depth") => Some(value),
            (FeatureKind::Revolve(revolve), "angle") => revolve.angle.as_ref(),
            (FeatureKind::Shell(shell), "thickness") => Some(&shell.thickness),
            (FeatureKind::Hole(hole), "depth") => hole.depth.as_ref(),
            (FeatureKind::Fillet { radius, .. }, "radius") => Some(radius),
            (FeatureKind::Chamfer { distance, .. }, "distance") => Some(distance),
            _ => None,
        }
    }

    pub fn value(&self, slot: &Slot) -> Option<f64> {
        // When a parameter is wrong, the plain numbers can still be shown and corrected.
        self.eval(self.expr(slot)?)
    }

    pub fn eval(&self, expr: &Expr) -> Option<f64> {
        let values = Values::new(&self.part()?.params).or_else(|_| Values::new(&[])).ok()?;
        values.eval(expr).ok()
    }

    /// The user typed a number.
    pub fn enter(&mut self, slot: Slot, value: f64) {
        self.refused = None;
        let Some(expr) = self.expr(&slot) else { return };
        if is_number(expr) {
            return self.write(&slot, value, slot.sketch());
        }
        let param = match &expr.kind {
            ExprKind::Param(name)
                if !is_from_elsewhere(name) && self.expr(&Slot::Param(name.clone())).is_some_and(is_number) =>
            {
                Some(name.clone())
            }
            _ => None,
        };
        self.question = Some(Question { slot, value, param });
    }

    /// Answers the question: changes the parameter for the whole part, or replaces the link by the number.
    pub fn answer(&mut self, everywhere: bool) {
        let Some(question) = self.question.take() else { return };
        let slot = match &question.param {
            Some(param) if everywhere => &Slot::Param(param.clone()),
            _ => &question.slot,
        };
        self.write(slot, question.value, question.slot.sketch());
    }

    /// `sketch`: the one being drawn. A number that it cannot follow is refused, the drawing never breaks.
    fn write(&mut self, slot: &Slot, value: f64, sketch: Option<&str>) {
        let value = value.to_string();
        if let Some(sketch) = sketch {
            match self.checked(slot, &value, sketch) {
                Ok(text) => {
                    let changed = self.document.as_mut().is_some_and(|d| d.replace(text));
                    self.finish(Ok(changed));
                }
                Err(refusal) => self.refused = Some(refusal),
            }
            return;
        }
        let Some(document) = &mut self.document else { return };
        let result = match slot {
            Slot::Param(name) => document.set("params", name, &value),
            Slot::Field(feature, field) => document.set(feature, field, &value),
            Slot::HoleAt(feature, hole, axis) => {
                document.set(feature, &format!("at[{hole}].{}", ["x", "y"][*axis]), &value)
            }
            Slot::Dimension(..) | Slot::Shape(..) => unreachable!("they have a sketch"),
        };
        self.finish(result);
    }

    /// The text with this number, if the sketch can follow it.
    fn checked(&self, slot: &Slot, value: &str, sketch: &str) -> Result<String, Refusal> {
        let document = self.document.as_ref().expect("the slot was read in it");
        let text = match slot {
            Slot::Param(name) => document.with("params", name, value),
            Slot::Dimension(sketch, name) => document.with(sketch, name, value),
            Slot::Shape(sketch, name, field) => document.with(&format!("{sketch}.{name}"), field, value),
            Slot::Field(..) | Slot::HoleAt(..) => unreachable!("not in a sketch"),
        }
        .map_err(|error| (document.text().to_string(), error))?;
        match document.read(&text).and_then(|part| check(&part, sketch)) {
            Ok(()) => Ok(text),
            Err(error) => Err((text, error)),
        }
    }

    /// What the last rebuild says of a sketch, when it is about the current text.
    pub fn sketch_report(&self, name: &str) -> Option<&SketchReport> {
        let scene = self.scene.as_ref().filter(|_| self.is_up_to_date())?;
        scene.report.features.iter().find(|f| f.name == name)?.sketch.as_ref()
    }

    pub fn is_number_written_at(&self, span: &Span) -> bool {
        let text = self.document.as_ref().and_then(|d| d.text().get(span.clone()));
        text.is_some_and(|t| t.starts_with(|c: char| c.is_ascii_digit() || c == '-'))
    }

    /// The kind of hole may not exist for every screw.
    pub fn accepts_hole_size(&self, feature: &str, size: &str) -> bool {
        self.document.as_ref().is_some_and(|d| d.with(feature, "size", size).is_ok())
    }

    pub fn set_hole_size(&mut self, feature: &str, size: &str) {
        let Some(document) = &mut self.document else { return };
        let result = document.set(feature, "size", size);
        self.finish(result);
    }

    fn finish(&mut self, result: Result<bool, Diagnostic>) {
        match result {
            Ok(true) => self.changed(),
            Ok(false) => {}
            // The text is untouched; not expected for a number in a part that loads.
            Err(error) => self.build_error = Some(error),
        }
    }
}

fn is_number(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Number(_) => true,
        ExprKind::Neg(value) => is_number(value),
        _ => false,
    }
}

pub fn export_stl(scene: &Scene, path: &Path) -> io::Result<()> {
    let mut bytes = Vec::new();
    oxcad_engine::write_stl(&scene.mesh, &mut bytes)?;
    write_atomic(path, &bytes)
}

/// One object per body, with its name.
pub fn export_3mf(scene: &Scene, path: &Path) -> io::Result<()> {
    let bodies =
        scene.bodies.iter().map(|(name, triangles)| BuiltBody { name: name.clone(), triangles: triangles.clone() });
    // The writer only reads the bodies, the mesh and the name of the part; the shape cannot leave its thread.
    let build = Build {
        shape: None,
        bodies: bodies.collect(),
        mesh: scene.mesh.clone(),
        face_names: Vec::new(),
        edges: Vec::new(),
        hole_frames: Vec::new(),
        sketches: Vec::new(),
        report: scene.report.clone(),
    };
    let mut bytes = Cursor::new(Vec::new());
    oxcad_engine::write_3mf(&build, &mut bytes)?;
    write_atomic(path, bytes.get_ref())
}
