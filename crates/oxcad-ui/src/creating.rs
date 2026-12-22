//! Setting up a new function: which one, its faces, edges and values, and the text it would write. Without any
//! screen. Owned by the tools agent.

use crate::app::App;
use crate::scene::{Hit, Scene};

pub struct Creating {}

/// Escape: forgets the last choice, then the function.
pub fn back(app: &mut App) {
    app.session.try_text(None);
    app.creating = None;
}

/// A click on the part while a function is set up; `at` is in points from the middle of the view, as for
/// [`crate::camera::Camera`].
pub fn clicked(_app: &mut App, _scene: &Scene, _hit: Hit, _at: [f32; 2]) {}
