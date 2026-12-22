use oxcad_model::{Diagnostic, Frame, Profile, Segment, Sketch, SketchCurveKind, Span, Values};

/// Shorter than this, a segment is a mistake (mm).
const MIN_LENGTH: f64 = 1e-6;

/// Turns a sketch into the closed contour that features use. This is the only door of the sketch code.
pub(crate) fn profile(sketch: &Sketch, span: &Span, values: &Values) -> Result<Profile, Diagnostic> {
    let points = sketch.points.iter().map(|p| values.point(&p.at)).collect::<Result<Vec<_>, _>>()?;
    let mut segments: Vec<Segment> = Vec::new();
    let unsupported = |what, span: &Span| {
        Err(Diagnostic::new("E0103", format!("{what} are not supported in a sketch yet"), span.clone()))
    };
    for curve in &sketch.curves {
        let SketchCurveKind::Line { start, end } = curve.kind else {
            return unsupported("arcs and circles", &curve.span);
        };
        let (start, end) = (points[start], points[end]);
        if (end[0] - start[0]).hypot(end[1] - start[1]) < MIN_LENGTH {
            return Err(Diagnostic::new("E0302", format!("line `{}` has no length", curve.name), curve.span.clone()));
        }
        segments.push(Segment::line(&curve.name, start, end));
    }
    if let Some(constraint) = sketch.constraints.first() {
        return unsupported("constraints", &constraint.span);
    }
    if let (Some(first), Some(last), Some(curve)) = (segments.first(), segments.last(), sketch.curves.last())
        && first.start != last.end
    {
        return Err(Diagnostic::new("E0301", "the path is open", curve.span.clone())
            .with_hint("end the path with `line name close`"));
    }
    let profile = Profile { frame: Frame::from(sketch.plane), segments };
    if profile.segments.len() < 3 || profile.signed_area().abs() < MIN_LENGTH {
        return Err(Diagnostic::new("E0303", "the path encloses no surface", span.clone()));
    }
    Ok(profile)
}
