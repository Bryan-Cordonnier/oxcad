//! `use`: what a part reads in others. Files are read once each, and only beside the part or below.

use crate::lower::{Export, lower};
use oxcad_model::*;
use oxcad_sketch::{centroid, evaluate, regions, solve};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

/// Longest chain of parts, each using the next: a longer one is an error rather than a stack overflow.
const MAX_CHAIN: usize = 16;

/// The parameters and the exported positions of a part, evaluated.
pub(crate) struct Shared {
    pub params: Vec<(String, f64)>,
    pub positions: Vec<(String, Vec<Point2>)>,
}

pub(crate) struct Files<'a> {
    /// Gives the text of a file.
    read: &'a dyn Fn(&str) -> Result<String, String>,
    /// The files being read, each used by the previous one.
    chain: Vec<String>,
    known: HashMap<String, Result<Rc<Shared>, String>>,
    /// Parts that use each other in a circle, once found.
    pub cycle: Option<String>,
}

impl<'a> Files<'a> {
    pub fn new(read: &'a dyn Fn(&str) -> Result<String, String>) -> Self {
        Self { read, chain: Vec::new(), known: HashMap::new(), cycle: None }
    }

    /// `file` as written in the part being read.
    pub fn open(&mut self, file: &str) -> Result<Rc<Shared>, String> {
        let path = beside_file(self.chain.last().map_or("", String::as_str), file)?;
        if let Some(known) = self.known.get(&path) {
            return known.clone();
        }
        if let Some(first) = self.chain.iter().position(|open| *open == path) {
            let circle = [&self.chain[first..], std::slice::from_ref(&path)].concat().join(" -> ");
            self.cycle = Some(circle);
            return Err("these parts use each other".into());
        }
        if self.chain.len() == MAX_CHAIN {
            return Err(format!("more than {MAX_CHAIN} parts use each other in a chain"));
        }
        self.chain.push(path.clone());
        let shared =
            (self.read)(&path).and_then(|text| self.load(&text).map(Rc::new).map_err(|e| e.render(&path, &text)));
        self.chain.pop();
        self.known.insert(path, shared.clone());
        shared
    }

    fn load(&mut self, text: &str) -> Result<Shared, Diagnostic> {
        let parse = crate::parse(text);
        if let Some(error) = parse.errors.into_iter().next() {
            return Err(error);
        }
        let (part, exports) = lower(&parse.root, self).map_err(|mut errors| errors.remove(0))?;
        let values = Values::new(&part.params)?;
        // Not what this part itself reads elsewhere.
        let own = part.params.iter().filter(|p| !p.name.contains('.'));
        let params = own.map(|p| Ok((p.name.clone(), values.eval(&p.value)?))).collect::<Result<_, _>>()?;
        let positions = exports.iter().map(|e| Ok((e.name.clone(), positions(&part, &values, e)?)));
        Ok(Shared { params, positions: positions.collect::<Result<_, _>>()? })
    }
}

/// The path of a file from the folder of the first part, when it is written in the part `from`.
fn beside_file(from: &str, file: &str) -> Result<String, String> {
    if !file.ends_with(".part") {
        return Err("only `.part` files can be used".into());
    }
    let folder = from.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut path: Vec<&str> = folder.split('/').filter(|f| !f.is_empty()).collect();
    for step in file.split('/') {
        match step {
            "." => {}
            "" | ".." => return Err("a part only uses files of its own folder or below".into()),
            _ if step.contains(['\\', ':']) => return Err("folders are separated by `/`".into()),
            _ => path.push(step),
        }
    }
    Ok(path.join("/"))
}

/// Reads the files that the part saved at `part` may use, for [`crate::load_with`].
pub fn files_beside(part: &Path) -> impl Fn(&str) -> Result<String, String> + use<> {
    let folder = part.parent().filter(|f| !f.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf();
    move |file| {
        let error = |e: std::io::Error| e.to_string();
        let folder = folder.canonicalize().map_err(error)?;
        // A link could lead anywhere.
        let path = folder.join(file).canonicalize().map_err(error)?;
        if !path.starts_with(&folder) || path.extension().is_none_or(|e| e != "part") || !path.is_file() {
            return Err("it is not a `.part` file of this folder or below".into());
        }
        std::fs::read_to_string(path).map_err(error)
    }
}

/// The sketch whose surfaces have these centres: the face must be an end of an extrusion or of a cut.
pub(crate) fn sketch_behind<'p>(part: &'p Part, face: &FaceQuery) -> Result<&'p Sketch, Diagnostic> {
    let named = |name: &str| part.features.iter().find(|f| f.name == name).map(|f| &f.kind);
    let profile = match (named(&face.name.feature), &face.name.role) {
        (Some(FeatureKind::Extrude(e)), FaceRole::Start | FaceRole::End) => &e.profile,
        (Some(FeatureKind::Cut(c)), FaceRole::Start | FaceRole::End) => &c.profile.name,
        _ => {
            let message = format!("`{}` has no centres: it is not the end of an extrusion", face.name);
            return Err(Diagnostic::new("E0405", message, face.span.clone()));
        }
    };
    match named(profile) {
        Some(FeatureKind::Sketch(sketch)) => Ok(sketch),
        _ => Err(Diagnostic::new("E0201", format!("there is no sketch `{profile}`"), face.span.clone())),
    }
}

/// Exported positions, in the axes of the sketch.
fn positions(part: &Part, values: &Values, export: &Export) -> Result<Vec<Point2>, Diagnostic> {
    match &export.at {
        HolePositions::Points(points) => points.iter().map(|p| values.point(p)).collect(),
        HolePositions::CentersOf(face) => {
            let solution = solve(&evaluate(sketch_behind(part, face)?, values)?).map_err(|e| e.diagnostic)?;
            Ok(regions(&solution.sketch, Plane::XY.into())?.iter().map(centroid).collect())
        }
    }
}
