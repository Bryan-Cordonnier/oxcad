//! Finds the positions: damped Newton steps (Levenberg-Marquardt), each the smallest move that satisfies the
//! constraints, so what they leave free stays where it was drawn.

use crate::equations::{Equations, Row, Rule};
use oxcad_model::*;

/// Steps of one attempt, refused ones included: a solve always ends.
const MAX_STEPS: usize = 200;
/// Largest error of a solution, for a drawing scaled to about 1.
const SOLVED: f64 = 1e-11;
/// A curve shorter than this has collapsed: that is no solution.
const COLLAPSED: f64 = 1e-9;
/// An arc written with rounded numbers passes when its ends are this near to the same radius (mm): half of the gap
/// that the kernel accepts.
const ROUND: f64 = 5e-8;
/// Below this part of its length, an equation says nothing that the previous ones do not.
const DEPENDENT: f64 = 1e-7;
/// Random moves (relative) before a new attempt: an exactly symmetrical drawing can block the solver.
const SHAKES: [f64; 3] = [0., 1e-3, 3e-2];
/// Ease of the point held by the mouse: the others move instead whenever they can.
const HELD: f64 = 1e-4;
/// Longest move of the mouse solved at once, for a drawing scaled to about 1.
const LONGEST_MOVE: f64 = 0.05;
const MAX_MOVES: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    /// The same sketch with its positions and radii solved.
    pub sketch: Sketch<f64>,
    /// Degrees of freedom left; 0 is fully defined.
    pub freedom: usize,
    /// Constraints that repeat what the ones above them say. Harmless, but one too many.
    // shortcut: read at the solution, so a drawing flat or tangent just there may list one wrongly; compare with a
    // nearby position if it bothers the interface.
    pub redundant: Vec<usize>,
    /// For each point, whether it can still move.
    pub loose_points: Vec<bool>,
    /// For each curve, whether it is a circle whose radius can still change.
    pub loose_radii: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SolveError {
    pub diagnostic: Diagnostic,
    /// The constraints that cannot hold together. Without any one of them, the others can.
    pub conflict: Vec<usize>,
}

struct Solver {
    equations: Equations,
    free: Vec<bool>,
    /// How easily each variable moves: 1, or less for the point held by the mouse.
    ease: Vec<f64>,
    spans: Vec<[usize; 2]>,
    /// Millimetres in one unit of the equations.
    size: f64,
}

pub fn solve(sketch: &Sketch<f64>) -> Result<Solution, SolveError> {
    let solver = Solver::new(sketch).map_err(|diagnostic| SolveError { diagnostic, conflict: Vec::new() })?;
    let start = solver.equations.start();
    let all: Vec<usize> = (0..solver.equations.rules.len()).collect();
    let Some(x) = solver.settle(&all, &start) else {
        return Err(solver.explain(&all, &start));
    };
    let (loose, freedom, redundant) = solver.analyse(&all, &x);
    let (points, radii) = loose.split_at(2 * sketch.points.len());
    Ok(Solution {
        sketch: solver.moved(sketch, &x),
        freedom,
        redundant,
        loose_points: points.chunks(2).map(|p| p[0] || p[1]).collect(),
        loose_radii: radii.to_vec(),
    })
}

/// The solved sketch once `point` is pulled towards `target`: the point goes there, or as near as the constraints let
/// it, and the rest follows. Every constraint still holds. Call it at each mouse move with the previous result.
pub fn drag(sketch: &Sketch<f64>, point: usize, target: Point2) -> Sketch<f64> {
    let Ok(mut solver) = Solver::new(sketch) else { return sketch.clone() };
    if sketch.points[point].fixed || !target.iter().all(|v| v.is_finite()) {
        return sketch.clone();
    }
    let target = target.map(|v| v / solver.size);
    solver.ease[2 * point..2 * point + 2].fill(HELD);
    let all: Vec<usize> = (0..solver.equations.rules.len()).collect();
    let mut x = solver.equations.start();
    let sides = solver.equations.sides(&x);
    // A long move goes by short ones, to stay on the same solution. What is left waits for the next call.
    for _ in 0..MAX_MOVES {
        let to_target = [target[0] - x[2 * point], target[1] - x[2 * point + 1]];
        let away = to_target[0].hypot(to_target[1]);
        let sizes = solver.spans.iter().filter(|s| s.contains(&point)).map(|&[a, b]| 0.5 * distance(&x, a, b));
        let part = (sizes.fold(LONGEST_MOVE, f64::min).max(5e-3) / away).min(1.);
        let mut pulled = x.clone();
        pulled[2 * point] += part * to_target[0];
        pulled[2 * point + 1] += part * to_target[1];
        let (next, solved) = solver.relax(&all, &sides, pulled);
        if !solved || solver.collapsed(&next) > solver.collapsed(&x) {
            break;
        }
        let moved = (next[2 * point] - x[2 * point]).hypot(next[2 * point + 1] - x[2 * point + 1]);
        x = next;
        if part == 1. || moved < 1e-6 {
            break;
        }
    }
    solver.moved(sketch, &x)
}

impl Solver {
    fn new(sketch: &Sketch<f64>) -> Result<Self, Diagnostic> {
        let mut largest = 0_f64;
        let mut check = |value: f64, span: &Span| {
            largest = largest.max(value.abs());
            // Beyond, the squares of the solver could overflow.
            if value.abs() < 1e100 {
                Ok(())
            } else {
                Err(Diagnostic::new("E0202", "this value is too large", span.clone()))
            }
        };
        for p in &sketch.points {
            check(p.at[0], &p.span)?;
            check(p.at[1], &p.span)?;
        }
        for c in &sketch.curves {
            if let SketchCurveKind::Circle { radius, .. } = c.kind {
                check(radius, &c.span)?;
                if radius <= 0. {
                    return Err(Diagnostic::new(
                        "E0203",
                        "the size of a circle must be greater than 0",
                        c.span.clone(),
                    ));
                }
            }
        }
        for c in &sketch.constraints {
            if let Some(value) = length(&mut c.kind.clone()) {
                check(*value, &c.span)?;
            }
        }
        // A power of two, so that scaling there and back loses nothing.
        let size = if largest > 1e-100 { largest.log2().ceil().exp2() } else { 1. };
        let mut scaled = sketch.clone();
        scaled.points.iter_mut().for_each(|p| p.at = p.at.map(|v| v / size));
        for c in &mut scaled.curves {
            if let SketchCurveKind::Circle { radius, .. } = &mut c.kind {
                *radius /= size;
            }
        }
        scaled.constraints.iter_mut().filter_map(|c| length(&mut c.kind)).for_each(|v| *v /= size);
        let equations = Equations::new(scaled, ROUND / size);
        let free = equations.free();
        Ok(Self { ease: vec![1.; free.len()], free, spans: equations.spans(), equations, size })
    }

    fn moved(&self, sketch: &Sketch<f64>, x: &[f64]) -> Sketch<f64> {
        let mut moved = sketch.clone();
        for (i, p) in moved.points.iter_mut().enumerate() {
            p.at = [x[2 * i] * self.size, x[2 * i + 1] * self.size];
        }
        for (i, c) in moved.curves.iter_mut().enumerate() {
            if let SketchCurveKind::Circle { radius, .. } = &mut c.kind {
                *radius = x[2 * sketch.points.len() + i] * self.size;
            }
        }
        moved
    }

    /// Positions that satisfy these rules, near `start`.
    fn settle(&self, rules: &[usize], start: &[f64]) -> Option<Vec<f64>> {
        let mut random = 1_u64;
        let sides = self.equations.sides(start);
        SHAKES.iter().find_map(|shake| {
            let mut x = start.to_vec();
            let coordinates = 2 * self.equations.sketch.points.len();
            for (v, _) in x[..coordinates].iter_mut().zip(&self.free).filter(|(_, free)| **free && *shake > 0.) {
                random = random.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                *v += shake * ((random >> 32) as f64 / 2_f64.powi(31) - 1.);
            }
            let (x, solved) = self.relax(rules, &sides, x);
            (solved && self.collapsed(&x) <= self.collapsed(start)).then_some(x)
        })
    }

    fn collapsed(&self, x: &[f64]) -> usize {
        let curves = self.equations.sketch.curves.iter().filter(|c| match c.kind {
            SketchCurveKind::Line { start, end } => distance(x, start, end) < COLLAPSED,
            SketchCurveKind::Arc { start, center, .. } => distance(x, start, center) < COLLAPSED,
            SketchCurveKind::Circle { .. } => false,
        });
        curves.count()
    }

    fn rows(&self, rules: &[usize], sides: &[f64], x: &[f64]) -> Vec<Row> {
        let mut rows = Vec::with_capacity(2 * rules.len());
        rules.iter().for_each(|r| self.equations.rows(*r, sides[*r], x, &self.free, &mut rows));
        rows
    }

    /// Goes down to the nearest place where the errors are zero, or as small as they get.
    fn relax(&self, rules: &[usize], sides: &[f64], mut x: Vec<f64>) -> (Vec<f64>, bool) {
        let cost = |rows: &[Row]| rows.iter().map(|r| r.error * r.error).sum::<f64>();
        let solved = |rows: &[Row]| rows.iter().all(|r| r.error.abs() <= SOLVED);
        let mut rows = self.rows(rules, sides, &x);
        let mut current = cost(&rows);
        let mut damping = 1e-2;
        for _ in 0..MAX_STEPS {
            if current == 0. {
                break;
            }
            // Fades with the error: the last steps are plain Newton steps, which double the exact digits.
            let next = step(&rows, &self.ease, damping * current.min(1.) + 1e-14).map(|mut dx| {
                let part = self.allowed(&x, &dx);
                dx.iter_mut().zip(&x).for_each(|(d, x)| *d = x + part * *d);
                dx
            });
            let next = next.map(|next| (self.rows(rules, sides, &next), next));
            match next {
                // A cost that is not a number is not smaller either.
                Some((next_rows, next)) if cost(&next_rows) < current => {
                    let before = current;
                    current = cost(&next_rows);
                    (rows, x) = (next_rows, next);
                    damping = (damping * 0.1).max(1e-6);
                    if current > before * (1. - 1e-7) {
                        break;
                    }
                }
                _ if solved(&rows) || damping > 1e12 => break,
                _ => damping *= 10.,
            }
        }
        let solved = solved(&rows);
        (x, solved)
    }

    /// The part of a step that turns or stretches no line and no radius by more than half of its length. A larger
    /// step could flip a small detail to its mirror image.
    fn allowed(&self, x: &[f64], dx: &[f64]) -> f64 {
        let mut part = 1_f64;
        let mut limit = |change: f64, most: f64| part = part.min(most / change.max(1e-300));
        for &[a, b] in &self.spans {
            limit(distance(dx, a, b), 0.5 * distance(x, a, b).max(1e-2));
        }
        for i in (2 * self.equations.sketch.points.len()..x.len()).filter(|i| self.free[*i]) {
            limit(-dx[i], 0.5 * x[i]);
            limit(dx[i], 0.5 * x[i].max(1e-2));
        }
        part
    }

    /// Whether each variable can still move, degrees of freedom left, and the constraints that remove none.
    fn analyse(&self, rules: &[usize], x: &[f64]) -> (Vec<bool>, usize, Vec<usize>) {
        let sides = self.equations.sides(x);
        let mut basis: Vec<Vec<f64>> = Vec::new();
        let mut redundant = Vec::new();
        for rule in rules {
            let mut useful = false;
            for row in self.rows(&[*rule], &sides, x) {
                let mut v = vec![0.; x.len()];
                row.gradient.iter().for_each(|(i, d)| v[*i] = *d);
                let length = norm(&v);
                // Twice, against rounding.
                for b in basis.iter().chain(&basis) {
                    let along: f64 = v.iter().zip(b).map(|(v, b)| v * b).sum();
                    v.iter_mut().zip(b).for_each(|(v, b)| *v -= along * b);
                }
                let left = norm(&v);
                if left > DEPENDENT * length {
                    useful = true;
                    v.iter_mut().for_each(|v| *v /= left);
                    basis.push(v);
                }
            }
            if let (Rule::Constraint(c), false) = (self.equations.rules[*rule], useful) {
                redundant.push(c);
            }
        }
        // A variable is held when moving it alone is entirely in the directions that the rules forbid.
        let held = |i: usize| basis.iter().map(|b| b[i] * b[i]).sum::<f64>() > 1. - 1e-9;
        let loose = self.free.iter().enumerate().map(|(i, free)| *free && !held(i)).collect();
        (loose, self.free.iter().filter(|f| **f).count() - basis.len(), redundant)
    }

    /// Names a smallest group of rules that cannot hold together.
    fn explain(&self, all: &[usize], start: &[f64]) -> SolveError {
        // The solver stopped at the best compromise: the rules that hold there are not part of the conflict.
        let sides = self.equations.sides(start);
        let (x, _) = self.relax(all, &sides, start.to_vec());
        let broken = |r: &usize| self.rows(&[*r], &sides, &x).iter().any(|row| row.error.abs() > 1e-7);
        let mut group: Vec<usize> = all.iter().copied().filter(broken).collect();
        if group.is_empty() || self.settle(&group, start).is_some() {
            group = all.to_vec();
        }
        // Take away what can be, by halves then one by one.
        let mut part = group.len().div_ceil(2);
        loop {
            let mut i = 0;
            while i < group.len() {
                let mut fewer = group.clone();
                fewer.drain(i..(i + part).min(group.len()));
                if !fewer.is_empty() && self.settle(&fewer, start).is_none() {
                    group = fewer;
                } else {
                    i += part;
                }
            }
            if part == 1 {
                break;
            }
            part = part.div_ceil(2);
        }

        let sketch = &self.equations.sketch;
        let (mut conflict, mut arcs) = (Vec::new(), Vec::new());
        for rule in group {
            match self.equations.rules[rule] {
                Rule::Arc(c) => arcs.push(&sketch.curves[c]),
                Rule::Constraint(c) => conflict.push(c),
            }
        }
        let list = |names: Vec<&str>| names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
        let names = list(conflict.iter().map(|c| sketch.constraints[*c].name.as_str()).collect());
        let diagnostic = match conflict.last() {
            None => {
                let message =
                    format!("the center of arc {} is not as far from both of its ends", list(vec![&arcs[0].name]));
                Diagnostic::new("E0306", message, arcs[0].span.clone())
            }
            Some(last) => {
                let span = sketch.constraints[*last].span.clone();
                let mut message = if conflict.len() == 1 {
                    format!("the constraint {names} cannot be satisfied")
                } else {
                    format!("these constraints contradict each other: {names}")
                };
                if !arcs.is_empty() {
                    message +=
                        &format!(" (with the shape of {})", list(arcs.iter().map(|a| a.name.as_str()).collect()));
                }
                Diagnostic::new("E0307", message, span).with_hint("remove or change one of them")
            }
        };
        SolveError { diagnostic, conflict }
    }
}

/// The dimension of a constraint, if it is a length.
fn length(kind: &mut ConstraintKind<f64>) -> Option<&mut f64> {
    use ConstraintKind::*;
    match kind {
        Distance { value, .. }
        | LineDistance { value, .. }
        | Length { value, .. }
        | Radius { value, .. }
        | Diameter { value, .. } => Some(value),
        _ => None,
    }
}

fn distance(x: &[f64], a: usize, b: usize) -> f64 {
    (x[2 * a] - x[2 * b]).hypot(x[2 * a + 1] - x[2 * b + 1])
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// The smallest move that cancels the errors: `E J^t y` where `(J E J^t + damping) y = -errors` and E is
/// the ease of each variable, by Cholesky. `None` when the damping is too small for the rounding errors.
fn step(rows: &[Row], ease: &[f64], damping: f64) -> Option<Vec<f64>> {
    let n = rows.len();
    let mut l = vec![0.; n * n];
    let mut dense = vec![0.; ease.len()];
    for i in 0..n {
        rows[i].gradient.iter().for_each(|(v, d)| dense[*v] = ease[*v] * d);
        for j in 0..=i {
            l[i * n + j] = rows[j].gradient.iter().map(|(v, d)| d * dense[*v]).sum();
        }
        rows[i].gradient.iter().for_each(|(v, _)| dense[*v] = 0.);
        l[i * n + i] += damping;
    }
    let mut y: Vec<f64> = rows.iter().map(|r| -r.error).collect();
    for i in 0..n {
        let (above, row) = l.split_at_mut(i * n);
        for j in 0..i {
            let other = &above[j * n..=j * n + j];
            let known: f64 = row[..j].iter().zip(other).map(|(a, b)| a * b).sum();
            row[j] = (row[j] - known) / other[j];
        }
        let pivot = row[i] - row[..i].iter().map(|v| v * v).sum::<f64>();
        // Also refuses a pivot that is not a number.
        if pivot.is_nan() || pivot <= 0. {
            return None;
        }
        row[i] = pivot.sqrt();
        y[i] = (y[i] - row[..i].iter().zip(&y).map(|(l, y)| l * y).sum::<f64>()) / row[i];
    }
    for i in (0..n).rev() {
        y[i] /= l[i * n + i];
        for j in 0..i {
            y[j] -= l[i * n + j] * y[i];
        }
    }
    let mut dx = vec![0.; ease.len()];
    for (row, y) in rows.iter().zip(&y) {
        row.gradient.iter().for_each(|(v, d)| dx[*v] += ease[*v] * d * y);
    }
    Some(dx)
}
