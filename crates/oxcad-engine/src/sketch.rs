use oxcad_model::{Diagnostic, Frame, Profile, Sketch, Span, Values};
use oxcad_sketch::{evaluate, regions, solve};

/// Turns a sketch into the closed contour that features use. This is the only door of the sketch code.
pub(crate) fn profile(sketch: &Sketch, span: &Span, values: &Values) -> Result<Profile, Diagnostic> {
    let solution = solve(&evaluate(sketch, values)?).map_err(|e| e.diagnostic)?;
    let regions = regions(&solution.sketch)?;
    let Some(first) = regions.first() else {
        return Err(Diagnostic::new("E0303", "the sketch has no closed contour", span.clone()));
    };
    let extra = match (first.holes.first(), regions.get(1)) {
        (Some(hole), _) => Some((hole, "a contour inside another is not supported yet")),
        (_, Some(other)) => Some((&other.outer, "several separate contours in a sketch are not supported yet")),
        _ => None,
    };
    if let Some((contour, message)) = extra {
        let curve = sketch.curves.iter().find(|c| c.name == contour[0].name);
        return Err(Diagnostic::new("E0103", message, curve.map_or(span, |c| &c.span).clone()));
    }
    Ok(Profile { frame: Frame::from(sketch.plane), segments: first.outer.clone() })
}
