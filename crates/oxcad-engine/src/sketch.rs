use crate::expr::Values;
use oxcad_model::{Diagnostic, Frame, Profile, Segment, Sketch, Span};

/// Shorter than this, a segment is a mistake (mm).
const MIN_LENGTH: f64 = 1e-6;

/// Turns a sketch into the closed contour that features use. This is the only door of the sketch code.
pub(crate) fn profile(sketch: &Sketch, span: &Span, values: &Values) -> Result<Profile, Diagnostic> {
    let first = values.point(&sketch.start)?;
    let mut start = first;
    let mut segments = Vec::new();
    for (i, line) in sketch.lines.iter().enumerate() {
        let last = i + 1 == sketch.lines.len();
        if last != line.to.is_none() {
            let message = if last { "the path is open" } else { "`close` must be on the last line of the path" };
            return Err(
                Diagnostic::new("E0301", message, line.span.clone()).with_hint("end the path with `line name close`")
            );
        }
        let end = line.to.as_ref().map_or(Ok(first), |to| values.point(to))?;
        if (end[0] - start[0]).hypot(end[1] - start[1]) < MIN_LENGTH {
            return Err(Diagnostic::new("E0302", format!("line `{}` has no length", line.name), line.span.clone()));
        }
        segments.push(Segment { name: line.name.clone(), start, end });
        start = end;
    }
    let profile = Profile { frame: Frame::from(sketch.plane), segments };
    if profile.segments.len() < 3 || profile.signed_area().abs() < MIN_LENGTH {
        return Err(Diagnostic::new("E0303", "the path encloses no surface", span.clone()));
    }
    Ok(profile)
}
