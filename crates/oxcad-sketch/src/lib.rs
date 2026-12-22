//! From a sketch as written to exact positions and closed contours:
//! [`evaluate`] -> [`solve`] -> [`regions`]. [`drag`] follows the mouse from a solved sketch. No kernel here.

mod contour;
mod equations;
mod solve;

pub use contour::{Region, regions};
pub use solve::{Solution, SolveError, drag, solve};

use oxcad_model::*;

/// Replaces every calculation by its value.
pub fn evaluate(sketch: &Sketch, values: &Values) -> Result<Sketch<f64>, Diagnostic> {
    let points = sketch.points.iter().map(|p| {
        Ok(SketchPoint { name: p.name.clone(), at: values.point(&p.at)?, fixed: p.fixed, span: p.span.clone() })
    });
    let curves = sketch.curves.iter().map(|c| {
        let kind = match &c.kind {
            &SketchCurveKind::Line { start, end } => SketchCurveKind::Line { start, end },
            &SketchCurveKind::Arc { start, end, center, ccw } => SketchCurveKind::Arc { start, end, center, ccw },
            SketchCurveKind::Circle { center, radius, fixed } => SketchCurveKind::Circle {
                center: *center,
                radius: values.positive("the size of a circle", radius)?,
                fixed: *fixed,
            },
        };
        Ok(SketchCurve { name: c.name.clone(), kind, construction: c.construction, span: c.span.clone() })
    });
    let constraints = sketch
        .constraints
        .iter()
        .map(|c| Ok(Constraint { name: c.name.clone(), kind: evaluate_kind(&c.kind, values)?, span: c.span.clone() }));
    Ok(Sketch {
        plane: sketch.plane,
        points: points.collect::<Result<_, _>>()?,
        curves: curves.collect::<Result<_, _>>()?,
        constraints: constraints.collect::<Result<_, _>>()?,
    })
}

fn evaluate_kind(kind: &ConstraintKind, values: &Values) -> Result<ConstraintKind<f64>, Diagnostic> {
    use ConstraintKind::*;
    let length = |value| values.positive("this dimension", value);
    Ok(match kind {
        &Coincident { a, b } => Coincident { a, b },
        &OnCurve { point, curve } => OnCurve { point, curve },
        &Horizontal { line } => Horizontal { line },
        &Vertical { line } => Vertical { line },
        &Parallel { a, b } => Parallel { a, b },
        &Perpendicular { a, b } => Perpendicular { a, b },
        &Equal { a, b } => Equal { a, b },
        &Tangent { a, b } => Tangent { a, b },
        &Concentric { a, b } => Concentric { a, b },
        &Midpoint { point, line } => Midpoint { point, line },
        &Symmetric { a, b, line } => Symmetric { a, b, line },
        Distance { a, b, value } => Distance { a: *a, b: *b, value: length(value)? },
        LineDistance { point, line, value } => LineDistance { point: *point, line: *line, value: length(value)? },
        Length { line, value } => Length { line: *line, value: length(value)? },
        Radius { round, value } => Radius { round: *round, value: length(value)? },
        Diameter { round, value } => Diameter { round: *round, value: length(value)? },
        Angle { a, b, value } => {
            let degrees = values.positive("an angle", value)?;
            if degrees >= 180. {
                let message = format!("an angle must be less than 180 degrees, it is {degrees}");
                return Err(Diagnostic::new("E0203", message, value.span.clone())
                    .with_hint("for lines in the same direction, use `parallel`"));
            }
            Angle { a: *a, b: *b, value: degrees }
        }
    })
}
