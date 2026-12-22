use crate::rebuild::within_reach;
use crate::report::SketchReport;
use oxcad_model::{Diagnostic, Frame, Profile, Sketch, Span, Values};
use oxcad_sketch::{evaluate, regions, solve};

/// A sketch after a rebuild: what a drawing on the screen starts from.
#[derive(Debug, Clone)]
pub struct BuiltSketch {
    pub name: String,
    /// Where its plane is in the part.
    pub frame: Frame,
    /// Solved, or as written when its constraints contradict each other. The points, curves and constraints written in
    /// the text keep their index; those of the `rect` come after.
    pub sketch: Sketch<f64>,
}

/// The surfaces of a sketch, or why no feature can use it yet.
pub(crate) type Surfaces = Result<Vec<Profile>, Diagnostic>;

/// Solves a sketch in the frame of its plane, finds its surfaces, and says how well it is defined. An unfinished
/// drawing is not an error here, only for the feature that uses it. This is the only door of the sketch code.
pub(crate) fn surfaces(
    sketch: &Sketch,
    frame: Frame,
    span: &Span,
    values: &Values,
) -> Result<(Surfaces, SketchReport, Sketch<f64>), Diagnostic> {
    let evaluated = evaluate(sketch, values)?;
    let names = |list: &[usize]| list.iter().map(|i| sketch.constraints[*i].name.clone()).collect();
    let solution = match solve(&evaluated) {
        Ok(solution) => solution,
        Err(e) => {
            let report = SketchReport {
                freedom: 0,
                redundant: Vec::new(),
                conflict: names(&e.conflict),
                unfinished: Some(e.diagnostic.clone()),
            };
            return Ok((Err(e.diagnostic), report, evaluated));
        }
    };
    let surfaces = regions(&solution.sketch, frame).and_then(|profiles| {
        if profiles.is_empty() {
            return Err(Diagnostic::new("E0303", "the sketch has no closed contour", span.clone()));
        }
        Ok(profiles)
    });
    for value in solution.sketch.points.iter().flat_map(|p| p.at) {
        within_reach("a position of the sketch", value, span)?;
    }
    let report = SketchReport {
        freedom: solution.freedom,
        redundant: names(&solution.redundant),
        conflict: Vec::new(),
        unfinished: surfaces.as_ref().err().cloned(),
    };
    Ok((surfaces, report, solution.sketch))
}
