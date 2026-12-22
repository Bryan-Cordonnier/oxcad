//! From a sketch as written to exact positions and closed contours:
//! [`evaluate`] -> [`solve`] -> [`regions`]. [`drag`] follows the mouse from a solved sketch. No kernel here.

mod contour;
mod equations;
mod solve;

pub use contour::{centroid, regions};
pub use solve::{Solution, SolveError, drag, solve};

use contour::JOINED;
use oxcad_model::*;

/// Largest dimension or position (mm): the limit of the engine, known here so that a drawing can refuse at once.
pub const LARGEST: f64 = 1e5;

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
    let mut evaluated = Sketch {
        plane: sketch.plane.clone(),
        points: points.collect::<Result<_, _>>()?,
        curves: curves.collect::<Result<_, _>>()?,
        rects: Vec::new(),
        constraints: constraints.collect::<Result<_, _>>()?,
    };
    sketch.rects.iter().try_for_each(|r| add_rect(&mut evaluated, r, values))?;
    Ok(evaluated)
}

/// Draws a rectangle with exact points.
fn add_rect(sketch: &mut Sketch<f64>, rect: &SketchRect, values: &Values) -> Result<(), Diagnostic> {
    let [x, y] = values.point(&rect.center)?;
    // Half of the sides.
    let a = values.positive("the width of a rectangle", &rect.size[0])? / 2.;
    let b = values.positive("the height of a rectangle", &rect.size[1])? / 2.;
    let most = a.min(b);
    let mut radius = 0.;
    if let Some(expr) = &rect.corner_radius {
        radius = values.eval(expr)?;
        let error = |message| Err(Diagnostic::new("E0203", message, expr.span.clone()));
        if radius < 0. {
            return error(format!("the radius of the corners cannot be negative, it is {radius}"));
        }
        if radius > most + JOINED {
            return error(format!(
                "the radius of the corners is at most half of the smaller side, {most}: it is {radius}"
            ))
            .map_err(|e: Diagnostic| e.with_limit(most));
        }
        // A side or a corner without length is not drawn.
        if radius > most - JOINED {
            radius = most;
        } else if radius < JOINED {
            radius = 0.;
        }
    }
    let (u, v) = (a - radius, b - radius);
    // Start and end of each side, then the center of the corner that follows it.
    let sides = [
        ("bottom", [-u, -b], [u, -b], [u, -v]),
        ("right", [a, -v], [a, v], [u, v]),
        ("top", [u, b], [-u, b], [-u, v]),
        ("left", [-a, v], [-a, -v], [-u, -v]),
    ];
    let mut point = |name: String, [dx, dy]: Point2| {
        sketch.points.push(SketchPoint { name, at: [x + dx, y + dy], fixed: true, span: rect.span.clone() });
        sketch.points.len() - 1
    };
    let name = &rect.name;
    let starts = sides.map(|(side, start, ..)| point(format!("{name}.{side}.start"), start));
    for (i, (side, start, end, center)) in sides.into_iter().enumerate() {
        let next = starts[(i + 1) % 4];
        let mut curve = |part: String, kind| {
            let name = format!("{name}.{part}");
            sketch.curves.push(SketchCurve { name, kind, construction: false, span: rect.span.clone() });
        };
        if radius == 0. {
            curve(side.into(), SketchCurveKind::Line { start: starts[i], end: next });
            continue;
        }
        let mut last = starts[i];
        if start != end {
            last = point(format!("{name}.{side}.end"), end);
            curve(side.into(), SketchCurveKind::Line { start: starts[i], end: last });
        }
        let center = point(format!("{name}.corner{}.center", i + 1), center);
        curve(format!("corner{}", i + 1), SketchCurveKind::Arc { start: last, end: next, center, ccw: true });
    }
    Ok(())
}

fn evaluate_kind(kind: &ConstraintKind, values: &Values) -> Result<ConstraintKind<f64>, Diagnostic> {
    use ConstraintKind::*;
    let length = |expr: &Expr| {
        let value = values.positive("this dimension", expr)?;
        if value > LARGEST {
            let message = format!("this dimension is at most {LARGEST} mm, it is {value}");
            return Err(Diagnostic::new("E0203", message, expr.span.clone()).with_limit(LARGEST));
        }
        Ok(value)
    };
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
                    .with_hint("for lines in the same direction, use `parallel`")
                    .with_limit(180.));
            }
            Angle { a: *a, b: *b, value: degrees }
        }
    })
}
