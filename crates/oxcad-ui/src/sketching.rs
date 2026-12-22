//! Drawing a sketch with the mouse: what is being drawn, without any screen. Owned by the sketch agent.

use crate::app::App;
use oxcad_model::*;

pub struct Sketching {
    /// Internal name of the sketch.
    pub sketch: String,
}

/// Opens a sketch of the part for drawing. The functions after it are hidden meanwhile.
pub fn start(app: &mut App, sketch: &str) {
    app.session.show_until(Some(sketch.to_string()));
    app.sketching = Some(Sketching { sketch: sketch.to_string() });
}

/// Escape: forgets the line being drawn, then the tool, then leaves the sketch.
pub fn back(app: &mut App) {
    app.session.show_until(None);
    app.sketching = None;
}

/// Refuses a part whose sketch has a wrong dimension, or dimensions that contradict each other.
pub fn check(part: &Part, sketch: &str) -> Result<(), Diagnostic> {
    let values = Values::new(&part.params)?;
    for feature in part.features.iter().filter(|f| f.name == sketch) {
        if let FeatureKind::Sketch(sketch) = &feature.kind {
            oxcad_sketch::solve(&oxcad_sketch::evaluate(sketch, &values)?).map_err(|e| e.diagnostic)?;
        }
    }
    Ok(())
}
