//! Drawing a sketch with the mouse: what is being drawn, without any screen. Owned by the sketch agent.

use crate::app::App;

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

/// For the search palette: the tools of the sketch, in French and English.
pub fn tools(_app: &App) -> Vec<(&'static str, &'static str)> {
    Vec::new()
}

/// Takes the tool at this place of [`tools`].
pub fn choose(_app: &mut App, _tool: usize) {}
