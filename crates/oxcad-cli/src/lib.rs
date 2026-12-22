//! What the terminal and the AI access share: from the text of a part to a build, and the text that answers.

use oxcad_engine::Build;
use std::{collections::HashMap, io, io::Cursor, path::Path};

/// Why a part gives no build, as `error E.... at file:line:column: ...` lines.
#[derive(Debug)]
pub enum Failure {
    /// The text is not a part: it does not parse, or it says something the language refuses.
    Load(String),
    /// The text is a part, but the engine cannot rebuild it.
    Build(String),
}

impl Failure {
    pub fn message(self) -> String {
        match self {
            Failure::Load(message) | Failure::Build(message) => message,
        }
    }
}

/// Loads and rebuilds `text`. `path` is where the part is, for its `use`; `shown` is its name in the messages.
pub fn compile(path: &Path, shown: &str, text: &str) -> Result<Build, Failure> {
    let part = oxcad_lang::load_with(text, &oxcad_lang::files_beside(path))
        .map_err(|errors| Failure::Load(errors.iter().map(|e| e.render(shown, text)).collect::<Vec<_>>().join("\n")))?;
    oxcad_engine::build(&part).map_err(|e| Failure::Build(e.render(shown, text)))
}

/// The faces and the edges, written as the text of a part designates them.
pub fn designations(build: &Build) -> String {
    let faces: Vec<String> = build.face_names.iter().map(ToString::to_string).collect();
    let mut count = HashMap::new();
    faces.iter().for_each(|face| *count.entry(face).or_insert(0) += 1);
    let mut out = String::from("faces:");
    for (i, face) in faces.iter().enumerate() {
        if face.ends_with(".unnamed") || faces[..i].contains(face) {
            continue;
        }
        out += &format!("\n  {face}");
        if count[face] > 1 {
            out +=
                &format!("  ({} faces have this name: fine for a plane or `up_to`, not alone elsewhere)", count[face]);
        }
    }
    out += "\nedges:";
    for (edge, [a, b]) in build.edges.iter().enumerate() {
        // Twice the same face is the seam of a cylinder, not an edge.
        if a != b
            && let Some(query) = build.edge_query(edge)
        {
            out += &format!("\n  {query}");
        }
    }
    out
}

/// The bytes of a binary STL, or of a 3MF with one object per body.
pub fn mesh_bytes(build: &Build, three_mf: bool) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if three_mf {
        oxcad_engine::write_3mf(build, Cursor::new(&mut bytes))?;
    } else {
        oxcad_engine::write_stl(&build.mesh, &mut bytes)?;
    }
    Ok(bytes)
}
