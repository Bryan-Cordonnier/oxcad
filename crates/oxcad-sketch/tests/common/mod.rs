//! Draws sketches without the language.
#![allow(dead_code)]

use oxcad_model::{ConstraintKind::*, *};

pub struct Draw(pub Sketch<f64>);

impl Draw {
    pub fn new() -> Self {
        let plane = SketchPlane::Named(Plane::XY);
        Draw(Sketch { plane, points: vec![], curves: vec![], rects: vec![], constraints: vec![] })
    }

    fn point(&mut self, at: Point2, fixed: bool) -> usize {
        let name = format!("p{}", self.0.points.len());
        self.0.points.push(SketchPoint { name, at, fixed, span: 0..0 });
        self.0.points.len() - 1
    }

    pub fn near(&mut self, x: f64, y: f64) -> usize {
        self.point([x, y], false)
    }

    pub fn at(&mut self, x: f64, y: f64) -> usize {
        self.point([x, y], true)
    }

    fn curve(&mut self, kind: SketchCurveKind<f64>) -> usize {
        let name = format!("c{}", self.0.curves.len());
        self.0.curves.push(SketchCurve { name, kind, construction: false, span: 0..0 });
        self.0.curves.len() - 1
    }

    pub fn line(&mut self, start: usize, end: usize) -> usize {
        self.curve(SketchCurveKind::Line { start, end })
    }

    pub fn arc(&mut self, start: usize, end: usize, center: usize, ccw: bool) -> usize {
        self.curve(SketchCurveKind::Arc { start, end, center, ccw })
    }

    pub fn circle(&mut self, center: usize, radius: f64) -> usize {
        self.curve(SketchCurveKind::Circle { center, radius, fixed: false })
    }

    pub fn add(&mut self, kind: ConstraintKind<f64>) -> usize {
        let name = format!("k{}", self.0.constraints.len());
        self.0.constraints.push(Constraint { name, kind, span: 0..0 });
        self.0.constraints.len() - 1
    }

    /// Lines joining these points, closed.
    pub fn polygon(&mut self, points: &[usize]) -> Vec<usize> {
        (0..points.len()).map(|i| self.line(points[i], points[(i + 1) % points.len()])).collect()
    }

    /// First corner fixed at the origin, sides horizontal and vertical, no size.
    pub fn rectangle(corners: [Point2; 3]) -> (Self, Vec<usize>) {
        let mut d = Draw::new();
        let mut points = vec![d.at(0., 0.)];
        points.extend(corners.map(|[x, y]| d.near(x, y)));
        let sides = d.polygon(&points);
        for (i, &line) in sides.iter().enumerate() {
            d.add(if i % 2 == 0 { Horizontal { line } } else { Vertical { line } });
        }
        (d, sides)
    }
}

/// How far a sketch is from satisfying a constraint, worked out apart from the solver.
pub fn error(s: &Sketch<f64>, kind: ConstraintKind<f64>) -> f64 {
    let p = |i: usize| s.points[i].at;
    let sub = |a: Point2, b: Point2| [a[0] - b[0], a[1] - b[1]];
    let len = |v: Point2| v[0].hypot(v[1]);
    let cross = |a: Point2, b: Point2| a[0] * b[1] - a[1] * b[0];
    let ends = |c: usize| match s.curves[c].kind {
        SketchCurveKind::Line { start, end } => Some([p(start), p(end)]),
        _ => None,
    };
    let dir = |c: usize| ends(c).map(|[a, b]| sub(b, a)).unwrap();
    let round = |c: usize| match s.curves[c].kind {
        SketchCurveKind::Arc { start, center, .. } => (p(center), len(sub(p(start), p(center)))),
        SketchCurveKind::Circle { center, radius, .. } => (p(center), radius),
        _ => panic!(),
    };
    let from_line = |c: usize, q: Point2| {
        let [a, b] = ends(c).unwrap();
        cross(sub(b, a), sub(q, a)) / len(sub(b, a))
    };
    // Sine and cosine of the angle between two lines.
    let turn = |a: usize, b: usize| {
        let (u, v) = (dir(a), dir(b));
        let k = len(u) * len(v);
        (cross(u, v) / k, (u[0] * v[0] + u[1] * v[1]) / k)
    };
    let middle = |a: Point2, b: Point2| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
    match kind {
        Coincident { a, b } => len(sub(p(a), p(b))),
        OnCurve { point, curve } if ends(curve).is_some() => from_line(curve, p(point)).abs(),
        OnCurve { point, curve } => (len(sub(p(point), round(curve).0)) - round(curve).1).abs(),
        Horizontal { line } => dir(line)[1].abs(),
        Vertical { line } => dir(line)[0].abs(),
        Parallel { a, b } => turn(a, b).0.abs(),
        Perpendicular { a, b } => turn(a, b).1.abs(),
        Equal { a, b } if ends(a).is_some() => (len(dir(a)) - len(dir(b))).abs(),
        Equal { a, b } => (round(a).1 - round(b).1).abs(),
        Tangent { a, b } if ends(a).is_some() => (from_line(a, round(b).0).abs() - round(b).1).abs(),
        Tangent { a, b } if ends(b).is_some() => (from_line(b, round(a).0).abs() - round(a).1).abs(),
        Tangent { a, b } => {
            let ((c, r), (d, q)) = (round(a), round(b));
            let apart = len(sub(c, d));
            (apart - r - q).abs().min((apart - (r - q).abs()).abs())
        }
        Concentric { a, b } => len(sub(round(a).0, round(b).0)),
        Midpoint { point, line } => len(sub(p(point), ends(line).map(|[a, b]| middle(a, b)).unwrap())),
        Symmetric { a, b, line } => {
            let u = dir(line);
            let across = sub(p(b), p(a));
            from_line(line, middle(p(a), p(b))).abs() + ((u[0] * across[0] + u[1] * across[1]) / len(u)).abs()
        }
        Distance { a, b, value } => (len(sub(p(a), p(b))) - value).abs(),
        LineDistance { point, line, value } => (from_line(line, p(point)).abs() - value).abs(),
        Length { line, value } => (len(dir(line)) - value).abs(),
        Radius { round: c, value } => (round(c).1 - value).abs(),
        Diameter { round: c, value } => (2. * round(c).1 - value).abs(),
        Angle { a, b, value } => {
            // Either way round: the solver tests check which one where it matters.
            let (sin, cos) = turn(a, b);
            let angle = sin.abs().atan2(cos).to_degrees();
            (angle - value).abs().min((180. - angle - value).abs())
        }
    }
}

/// Every constraint holds, arcs are round, and all is finite.
pub fn check(s: &Sketch<f64>, tolerance: f64) {
    for c in &s.constraints {
        let e = error(s, c.kind);
        assert!(e < tolerance, "{}: {:?} is wrong by {e}", c.name, c.kind);
    }
    for c in &s.curves {
        if let SketchCurveKind::Arc { start, end, center, .. } = c.kind {
            let [a, b, o] = [start, end, center].map(|i| s.points[i].at);
            let radius = |p: Point2| (p[0] - o[0]).hypot(p[1] - o[1]);
            assert!((radius(a) - radius(b)).abs() < tolerance, "arc {}", c.name);
        }
    }
    assert!(s.points.iter().all(|p| p.at.iter().all(|v| v.is_finite())));
}

pub fn assert_at(s: &Sketch<f64>, point: usize, expected: Point2) {
    let at = s.points[point].at;
    let far = (at[0] - expected[0]).hypot(at[1] - expected[1]);
    assert!(far < 1e-9, "point {point} is at {at:?} instead of {expected:?}");
}

/// Fixed seed: the same numbers at every run.
pub struct Random(pub u64);

impl Random {
    /// Between -1 and 1.
    pub fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 32) as f64 / 2_f64.powi(31) - 1.
    }

    pub fn below(&mut self, n: usize) -> usize {
        ((self.unit() + 1.) / 2. * n as f64) as usize
    }
}
