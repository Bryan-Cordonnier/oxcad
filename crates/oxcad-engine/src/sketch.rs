use oxcad_model::{Diagnostic, Profile, Sketch, Span, Values};
use oxcad_sketch::{evaluate, regions, solve};

/// Turns a sketch into the surfaces that features use, at least one. This is the only door of the sketch code.
pub(crate) fn profiles(sketch: &Sketch, span: &Span, values: &Values) -> Result<Vec<Profile>, Diagnostic> {
    let solution = solve(&evaluate(sketch, values)?).map_err(|e| e.diagnostic)?;
    let profiles = regions(&solution.sketch)?;
    if profiles.is_empty() {
        return Err(Diagnostic::new("E0303", "the sketch has no closed contour", span.clone()));
    }
    Ok(profiles)
}
