//! Constraints as equations: each is a few numbers that must be zero, with their exact derivatives.

use oxcad_model::{ConstraintKind::*, *};
use std::f64::consts::{PI, TAU};
use std::ops::{Add, Mul, Sub};

/// The most coordinates one constraint reads: two arcs (12) and their contact point (2).
const SLOTS: usize = 14;
/// Below this a length has no direction; the drawing is scaled to about 1.
const TINY: f64 = 1e-12;

/// A value and its derivatives with respect to the coordinates that the constraint reads.
#[derive(Clone, Copy)]
struct Dual {
    v: f64,
    d: [f64; SLOTS],
}

impl Dual {
    /// A function of `self` and `b`, from its value and its two partial derivatives.
    fn chain(self, b: Dual, v: f64, da: f64, db: f64) -> Dual {
        Dual { v, d: std::array::from_fn(|i| da * self.d[i] + db * b.d[i]) }
    }

    fn over(self, b: Dual) -> Dual {
        let v = b.v.max(TINY);
        self.chain(b, self.v / v, 1. / v, -self.v / (v * v))
    }

    fn scale(self, k: f64) -> Dual {
        self.chain(self, k * self.v, k, 0.)
    }

    fn plus(self, k: f64) -> Dual {
        Dual { v: self.v + k, ..self }
    }
}

impl Add for Dual {
    type Output = Dual;
    fn add(self, b: Dual) -> Dual {
        self.chain(b, self.v + b.v, 1., 1.)
    }
}

impl Sub for Dual {
    type Output = Dual;
    fn sub(self, b: Dual) -> Dual {
        self.chain(b, self.v - b.v, 1., -1.)
    }
}

impl Mul for Dual {
    type Output = Dual;
    fn mul(self, b: Dual) -> Dual {
        self.chain(b, self.v * b.v, b.v, self.v)
    }
}

type Vec2 = [Dual; 2];

fn sub(a: Vec2, b: Vec2) -> Vec2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn middle(a: Vec2, b: Vec2) -> Vec2 {
    [(a[0] + b[0]).scale(0.5), (a[1] + b[1]).scale(0.5)]
}

fn dot(a: Vec2, b: Vec2) -> Dual {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Vec2, b: Vec2) -> Dual {
    a[0] * b[1] - a[1] * b[0]
}

/// A zero vector is taken as pointing along x, so that a constraint can pull its ends apart.
fn len(a: Vec2) -> Dual {
    let v = a[0].v.hypot(a[1].v);
    if v < TINY { a[0].chain(a[1], v, 1., 0.) } else { a[0].chain(a[1], v, a[0].v / v, a[1].v / v) }
}

/// One equation: its error, and its derivatives as (variable, value).
pub(crate) struct Row {
    pub error: f64,
    pub gradient: Vec<(usize, f64)>,
}

#[derive(Clone, Copy)]
pub(crate) enum Rule {
    /// Both ends of this arc are at the same distance from its center.
    Arc(usize),
    Constraint(usize),
}

/// Variables: x and y of point `i` at `2 i` and `2 i + 1`, then one radius per curve (unused but for circles).
pub(crate) struct Equations {
    /// Scaled to about 1.
    pub sketch: Sketch<f64>,
    pub rules: Vec<Rule>,
    /// For each rule, a point that both curves share, if any.
    contacts: Vec<Option<usize>>,
}

/// Reads the variables of one rule, and remembers which.
struct Reader<'a> {
    x: &'a [f64],
    used: Vec<usize>,
}

impl Reader<'_> {
    fn var(&mut self, id: usize) -> Dual {
        let slot = self.used.iter().position(|u| *u == id).unwrap_or_else(|| {
            self.used.push(id);
            self.used.len() - 1
        });
        let mut d = [0.; SLOTS];
        d[slot] = 1.;
        Dual { v: self.x[id], d }
    }

    fn point(&mut self, i: usize) -> Vec2 {
        [self.var(2 * i), self.var(2 * i + 1)]
    }
}

impl Equations {
    /// `round`: how far from round an arc between fixed points may be.
    pub fn new(sketch: Sketch<f64>, round: f64) -> Self {
        let arcs = (0..sketch.curves.len()).filter(|c| {
            let SketchCurveKind::Arc { start, end, center, .. } = sketch.curves[*c].kind else { return false };
            let [a, b, o] = [start, end, center].map(|p| &sketch.points[p]);
            let radius = |p: &SketchPoint<f64>| (p.at[0] - o.at[0]).hypot(p.at[1] - o.at[1]);
            !(a.fixed && b.fixed && o.fixed && (radius(a) - radius(b)).abs() <= round)
        });
        let rules: Vec<Rule> = arcs.map(Rule::Arc).chain((0..sketch.constraints.len()).map(Rule::Constraint)).collect();
        let mut equations = Self { contacts: Vec::new(), sketch, rules };
        // Points held together by `coincident` count as one.
        let mut group: Vec<usize> = (0..equations.sketch.points.len()).collect();
        for c in &equations.sketch.constraints {
            if let Coincident { a, b } = c.kind {
                let (a, b) = (group[a], group[b]);
                group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
            }
        }
        let contact = |rule: &Rule| match *rule {
            Rule::Constraint(c) => match equations.sketch.constraints[c].kind {
                Tangent { a, b } => {
                    let on_b = equations.points_on(b);
                    equations.points_on(a).into_iter().find(|p| on_b.iter().any(|q| group[*p] == group[*q]))
                }
                Angle { a, b, .. } => {
                    let (ends_a, ends_b) = (equations.line(a), equations.line(b));
                    ends_a.into_iter().find(|p| ends_b.iter().any(|q| group[*p] == group[*q])).map(|p| group[p])
                }
                _ => None,
            },
            Rule::Arc(_) => None,
        };
        let mut contacts: Vec<_> = equations.rules.iter().map(contact).collect();
        // For an angle the contact is only used to turn both lines away from it: keep that instead.
        for (rule, contact) in equations.rules.iter().zip(&mut contacts) {
            if let (Rule::Constraint(c), Some(p)) = (*rule, *contact)
                && let Angle { a, b, .. } = equations.sketch.constraints[c].kind
            {
                let leaves = |line| group[equations.line(line)[0]] == p;
                *contact = (leaves(a) != leaves(b)).then_some(p);
            }
        }
        equations.contacts = contacts;
        equations
    }

    pub fn start(&self) -> Vec<f64> {
        let radii = self.sketch.curves.iter().map(|c| match c.kind {
            SketchCurveKind::Circle { radius, .. } => radius,
            _ => 0.,
        });
        self.sketch.points.iter().flat_map(|p| p.at).chain(radii).collect()
    }

    /// Which variables may move.
    pub fn free(&self) -> Vec<bool> {
        let radii = self.sketch.curves.iter().map(|c| matches!(c.kind, SketchCurveKind::Circle { fixed: false, .. }));
        self.sketch.points.iter().flat_map(|p| [!p.fixed; 2]).chain(radii).collect()
    }

    /// Pairs of points whose distance gives the size of a detail of the drawing.
    pub fn spans(&self) -> Vec<[usize; 2]> {
        let curves = self.sketch.curves.iter().flat_map(|c| match c.kind {
            SketchCurveKind::Line { start, end } => vec![[start, end]],
            SketchCurveKind::Arc { start, end, center, .. } => vec![[start, center], [end, center]],
            SketchCurveKind::Circle { .. } => vec![],
        });
        let distances = self.sketch.constraints.iter().filter_map(|c| match c.kind {
            Distance { a, b, .. } => Some([a, b]),
            _ => None,
        });
        curves.chain(distances).collect()
    }

    fn line(&self, curve: usize) -> [usize; 2] {
        match self.sketch.curves[curve].kind {
            SketchCurveKind::Line { start, end } => [start, end],
            _ => panic!("`{}` is not a line", self.sketch.curves[curve].name),
        }
    }

    fn center(&self, curve: usize) -> Option<usize> {
        match self.sketch.curves[curve].kind {
            SketchCurveKind::Line { .. } => None,
            SketchCurveKind::Arc { center, .. } | SketchCurveKind::Circle { center, .. } => Some(center),
        }
    }

    fn round_center(&self, curve: usize) -> usize {
        self.center(curve)
            .unwrap_or_else(|| panic!("`{}` is neither an arc nor a circle", self.sketch.curves[curve].name))
    }

    fn points_on(&self, curve: usize) -> Vec<usize> {
        let mut points = match self.sketch.curves[curve].kind {
            SketchCurveKind::Line { start, end } | SketchCurveKind::Arc { start, end, .. } => vec![start, end],
            SketchCurveKind::Circle { .. } => vec![],
        };
        points.extend(self.sketch.constraints.iter().filter_map(|c| match c.kind {
            OnCurve { point, curve: on } | Midpoint { point, line: on } if on == curve => Some(point),
            _ => None,
        }));
        points
    }

    fn radius(&self, r: &mut Reader, curve: usize) -> Dual {
        match self.sketch.curves[curve].kind {
            SketchCurveKind::Arc { start, center, .. } => len(sub(r.point(start), r.point(center))),
            _ => r.var(2 * self.sketch.points.len() + curve),
        }
    }

    fn direction(&self, r: &mut Reader, line: usize) -> Vec2 {
        let [start, end] = self.line(line);
        sub(r.point(end), r.point(start))
    }

    /// Distance from a line, positive on its left.
    fn left_of(&self, r: &mut Reader, line: usize, p: Vec2) -> Dual {
        let u = self.direction(r, line);
        cross(u, sub(p, r.point(self.line(line)[0]))).over(len(u))
    }

    /// Angle from `a` to `b` in radians, between -pi and pi.
    fn turn(&self, r: &mut Reader, rule: usize, a: usize, b: usize) -> Dual {
        let (u, v) = (self.direction(r, a), self.direction(r, b));
        let sign = if self.contacts[rule].is_some() { -1. } else { 1. };
        let (sin, cos) = (cross(u, v).scale(sign), dot(u, v).scale(sign));
        let square = (sin.v * sin.v + cos.v * cos.v).max(TINY * TINY);
        sin.chain(cos, sin.v.atan2(cos.v), cos.v / square, -sin.v / square)
    }

    /// Several solutions are mirror images: which side the drawing is on. Read once at the start and then kept, so
    /// that the solver cannot change its mind on the way.
    pub fn sides(&self, x: &[f64]) -> Vec<f64> {
        let r = &mut Reader { x, used: Vec::new() };
        let sign = |v: f64| if v < 0. { -1. } else { 1. };
        (0..self.rules.len())
            .map(|rule| {
                r.used.clear();
                let Rule::Constraint(c) = self.rules[rule] else { return 0. };
                match self.sketch.constraints[c].kind {
                    LineDistance { point, line, .. } => {
                        let p = r.point(point);
                        sign(self.left_of(r, line, p).v)
                    }
                    Angle { a, b, .. } => sign(self.turn(r, rule, a, b).v),
                    Tangent { a, b } => match (self.center(a), self.center(b)) {
                        (Some(p), Some(q)) => {
                            let apart = len(sub(r.point(p), r.point(q))).v;
                            let (ra, rb) = (self.radius(r, a).v, self.radius(r, b).v);
                            // 0 when each is outside the other, else which one is the largest.
                            if apart > ra.max(rb) { 0. } else { sign(ra - rb) }
                        }
                        (None, Some(center)) => {
                            let center = r.point(center);
                            sign(self.left_of(r, a, center).v)
                        }
                        (_, None) => {
                            let center = r.point(self.round_center(a));
                            sign(self.left_of(r, b, center).v)
                        }
                    },
                    _ => 0.,
                }
            })
            .collect()
    }

    /// The equations of one rule at `x`.
    pub fn rows(&self, rule: usize, side: f64, x: &[f64], free: &[bool], out: &mut Vec<Row>) {
        let r = &mut Reader { x, used: Vec::with_capacity(SLOTS) };
        let (first, second) = self.errors(r, rule, side);
        for error in [Some(first), second].into_iter().flatten() {
            let gradient = r.used.iter().zip(error.d).filter(|(v, d)| free[**v] && *d != 0.).map(|(v, d)| (*v, d));
            out.push(Row { error: error.v, gradient: gradient.collect() });
        }
    }

    fn errors(&self, r: &mut Reader, rule: usize, side: f64) -> (Dual, Option<Dual>) {
        let kind = match self.rules[rule] {
            Rule::Arc(curve) => {
                let SketchCurveKind::Arc { end, center, .. } = self.sketch.curves[curve].kind else { unreachable!() };
                return (self.radius(r, curve) - len(sub(r.point(end), r.point(center))), None);
            }
            Rule::Constraint(c) => self.sketch.constraints[c].kind,
        };
        let one = match kind {
            Coincident { a, b } => {
                let [x, y] = sub(r.point(a), r.point(b));
                return (x, Some(y));
            }
            Concentric { a, b } => {
                let [x, y] = sub(r.point(self.round_center(a)), r.point(self.round_center(b)));
                return (x, Some(y));
            }
            Midpoint { point, line } => {
                let [a, b] = self.line(line).map(|p| r.point(p));
                let [x, y] = sub(r.point(point), middle(a, b));
                return (x, Some(y));
            }
            Symmetric { a, b, line } => {
                let (a, b, u) = (r.point(a), r.point(b), self.direction(r, line));
                return (self.left_of(r, line, middle(a, b)), Some(dot(u, sub(b, a)).over(len(u))));
            }
            OnCurve { point, curve } => {
                let p = r.point(point);
                match self.center(curve) {
                    None => self.left_of(r, curve, p),
                    Some(center) => len(sub(p, r.point(center))) - self.radius(r, curve),
                }
            }
            Horizontal { line } => self.direction(r, line)[1],
            Vertical { line } => self.direction(r, line)[0],
            Parallel { a, b } => {
                let (u, v) = (self.direction(r, a), self.direction(r, b));
                cross(u, v).over(len(u)).over(len(v))
            }
            Perpendicular { a, b } => {
                let (u, v) = (self.direction(r, a), self.direction(r, b));
                dot(u, v).over(len(u)).over(len(v))
            }
            Equal { a, b } => match self.center(a) {
                None => len(self.direction(r, a)) - len(self.direction(r, b)),
                Some(_) => self.radius(r, a) - self.radius(r, b),
            },
            Tangent { a, b } => self.tangent(r, rule, side, a, b),
            Distance { a, b, value } => len(sub(r.point(a), r.point(b))).plus(-value),
            LineDistance { point, line, value } => {
                let p = r.point(point);
                self.left_of(r, line, p).scale(side).plus(-value)
            }
            Length { line, value } => len(self.direction(r, line)).plus(-value),
            Radius { round, value } => self.radius(r, round).plus(-value),
            Diameter { round, value } => self.radius(r, round).plus(-value / 2.),
            Angle { a, b, value } => {
                let turn = self.turn(r, rule, a, b);
                let error = turn.v - side * value.to_radians();
                Dual { v: error - TAU * ((error + PI) / TAU).floor(), ..turn }
            }
        };
        (one, None)
    }

    fn tangent(&self, r: &mut Reader, rule: usize, side: f64, a: usize, b: usize) -> Dual {
        // The line first, if there is one.
        let (a, b) = if self.center(b).is_none() { (b, a) } else { (a, b) };
        let center = r.point(self.round_center(b));
        if let Some(contact) = self.contacts[rule] {
            // The distance to the center is already the radius there and is at its extreme: its derivative would be
            // zero. The directions at the contact point say the same thing without that.
            let p = r.point(contact);
            let to_b = sub(p, center);
            return match self.center(a) {
                None => {
                    let u = self.direction(r, a);
                    dot(u, to_b).over(len(u))
                }
                Some(other) => {
                    let to_a = sub(p, r.point(other));
                    cross(to_a, to_b).over(len(to_a))
                }
            };
        }
        let radius = self.radius(r, b);
        match self.center(a) {
            None => self.left_of(r, a, center).scale(side) - radius,
            Some(other) => {
                let apart = len(sub(r.point(other), center));
                let other_radius = self.radius(r, a);
                if side == 0. { apart - (radius + other_radius) } else { apart - (other_radius - radius).scale(side) }
            }
        }
    }
}
