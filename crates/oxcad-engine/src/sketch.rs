use crate::rebuild::within_reach;
use crate::report::SketchReport;
use oxcad_model::{Diagnostic, Frame, Profile, Sketch, Span, Values};
use oxcad_sketch::{evaluate, regions, solve};

/// Turns a sketch into the surfaces that features use, at least one, in the frame of its plane, and says how well it is defined. This is the only
/// door of the sketch code.
pub(crate) fn profiles(
    sketch: &Sketch,
    frame: Frame,
    span: &Span,
    values: &Values,
) -> Result<(Vec<Profile>, SketchReport), Diagnostic> {
    let solution = solve(&evaluate(sketch, values)?).map_err(|e| e.diagnostic)?;
    let profiles = regions(&solution.sketch, frame)?;
    if profiles.is_empty() {
        return Err(Diagnostic::new("E0303", "the sketch has no closed contour", span.clone()));
    }
    for segment in profiles.iter().flat_map(Profile::contours).flatten() {
        for value in segment.start {
            within_reach("a position of the sketch", value, span)?;
        }
    }
    let redundant = solution.redundant.iter().map(|i| sketch.constraints[*i].name.clone()).collect();
    Ok((profiles, SketchReport { freedom: solution.freedom, redundant }))
}
