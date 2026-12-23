//! Curves joined end to end into closed contours, and which contour is a hole in which.

use oxcad_model::*;
use std::f64::consts::TAU;

/// Ends closer than this are the same point: the gap that the kernel accepts (mm).
pub(crate) const JOINED: f64 = 1e-7;
/// Shorter than this, a curve is a mistake (mm).
const MIN_LENGTH: f64 = 1e-6;

/// The surfaces drawn by a solved sketch, in the frame of its plane. The first curve of a contour gives its direction.
pub fn regions(sketch: &Sketch<f64>, frame: Frame) -> Result<Vec<Profile>, Diagnostic> {
    let curves: Vec<&SketchCurve<f64>> = sketch.curves.iter().filter(|c| !c.construction).collect();
    let segments = curves.iter().map(|c| segment(sketch, c)).collect::<Result<Vec<_>, _>>()?;
    let contours = contours(&curves, &segments)?;
    for (i, a) in segments.iter().enumerate() {
        for (b, curve) in segments.iter().zip(&curves).skip(i + 1) {
            if let Some(p) = crossing(a, b) {
                let message = format!("`{}` and `{}` cross or touch at {}", a.name, b.name, show(p));
                return Err(Diagnostic::new("E0305", message, curve.span.clone()));
            }
        }
    }
    // After the crossings: two equal halves that cross also have no area.
    for contour in &contours {
        if signed_area(contour).abs() < MIN_LENGTH {
            let first = curves.iter().find(|c| c.name == contour[0].name).expect("made from the curves");
            return Err(Diagnostic::new("E0303", "the path encloses no surface", first.span.clone()));
        }
    }
    let inside: Vec<Vec<usize>> = (0..contours.len())
        .map(|i| {
            let p = contours[i][0].start;
            (0..contours.len()).filter(|j| *j != i && contains(&contours[*j], p)).collect()
        })
        .collect();
    let mut regions = Vec::new();
    for (i, contour) in contours.iter().enumerate().filter(|(i, _)| inside[*i].len().is_multiple_of(2)) {
        let hole = |j: &usize| inside[*j].len() == inside[i].len() + 1 && inside[*j].contains(&i);
        let holes = (0..contours.len()).filter(hole).map(|j| contours[j].clone()).collect();
        regions.push(Profile { frame, segments: contour.clone(), holes });
    }
    Ok(regions)
}

fn show(p: Point2) -> String {
    let [x, y] = p.map(|v| (v * 1000.).round() / 1000. + 0.);
    format!("({x}, {y})")
}

fn sub(a: Point2, b: Point2) -> Point2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Point2, b: Point2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Point2, b: Point2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn distance(a: Point2, b: Point2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// `a + u * k`
fn along(a: Point2, u: Point2, k: f64) -> Point2 {
    [a[0] + k * u[0], a[1] + k * u[1]]
}

fn segment(sketch: &Sketch<f64>, curve: &SketchCurve<f64>) -> Result<Segment, Diagnostic> {
    let at = |i: usize| sketch.points[i].at;
    let (segment, length) = match curve.kind {
        SketchCurveKind::Line { start, end } => {
            (Segment::line(&curve.name, at(start), at(end)), distance(at(start), at(end)))
        }
        SketchCurveKind::Arc { start, end, center, ccw } => {
            let (start, end, center) = (at(start), at(end), at(center));
            let (u, v) = (sub(start, center), sub(end, center));
            let turn = cross(u, v).atan2(dot(u, v)).rem_euclid(TAU);
            let sweep = if ccw { turn } else { turn - TAU };
            if distance(start, end) < MIN_LENGTH {
                let message = format!("arc `{}` starts and ends at the same point", curve.name);
                return Err(Diagnostic::new("E0302", message, curve.span.clone()).with_hint("use a `circle`"));
            }
            (Segment::arc(&curve.name, start, center, sweep), distance(start, center))
        }
        SketchCurveKind::Circle { center, radius, .. } => {
            let [x, y] = at(center);
            (Segment::arc(&curve.name, [x + radius, y], [x, y], TAU), radius)
        }
    };
    if length < MIN_LENGTH {
        return Err(Diagnostic::new("E0302", format!("`{}` has no length", curve.name), curve.span.clone()));
    }
    Ok(segment)
}

fn full_circle(s: &Segment) -> bool {
    matches!(s.curve, Curve::Arc { sweep, .. } if sweep.abs() == TAU)
}

/// Start and end; none for a full circle.
fn ends(s: &Segment) -> Vec<Point2> {
    if full_circle(s) { vec![] } else { vec![s.start, s.end] }
}

fn reversed(s: &Segment) -> Segment {
    match s.curve {
        Curve::Line => Segment::line(&s.name, s.end, s.start),
        Curve::Arc { center, sweep } => Segment::arc(&s.name, s.end, center, -sweep),
    }
}

fn contours(curves: &[&SketchCurve<f64>], segments: &[Segment]) -> Result<Vec<Vec<Segment>>, Diagnostic> {
    // The other ends at the same place as this one: (segment, 0 for its start, 1 for its end).
    let neighbours = |i: usize, side: usize| {
        let p = ends(&segments[i])[side];
        let all =
            segments.iter().enumerate().flat_map(|(j, s)| ends(s).into_iter().enumerate().map(move |(k, q)| (j, k, q)));
        all.filter(move |(j, k, q)| (*j, *k) != (i, side) && distance(p, *q) < JOINED).map(|(j, k, _)| (j, k)).collect()
    };
    // Last to first: an open path is reported where it stops.
    for (i, segment) in segments.iter().enumerate().rev() {
        for (side, p) in ends(segment).into_iter().enumerate().rev() {
            let next: Vec<(usize, usize)> = neighbours(i, side);
            let span = curves[i].span.clone();
            if next.is_empty() {
                let end = ["start", "end"][side];
                let message = format!("the path is open: nothing meets the {end} of `{}` at {}", segment.name, show(p));
                return Err(Diagnostic::new("E0301", message, span)
                    .with_hint("end the path with `line name close`, or make the two ends the same point"));
            }
            if next.len() > 1 {
                let mut names = vec![format!("`{}`", segment.name)];
                names.extend(next.iter().map(|(j, _)| format!("`{}`", segments[*j].name)));
                let message = format!("more than two curves meet at {}: {}", show(p), names.join(", "));
                return Err(Diagnostic::new("E0304", message, span)
                    .with_hint("a contour has two curves at each corner; mark the others `construction`"));
            }
        }
    }
    let mut used = vec![false; segments.len()];
    let mut contours = Vec::new();
    for first in 0..segments.len() {
        let mut contour = Vec::new();
        let (mut i, mut side) = (first, 0);
        while !used[i] {
            used[i] = true;
            contour.push(if side == 0 { segments[i].clone() } else { reversed(&segments[i]) });
            if !full_circle(&segments[i]) {
                (i, side) = neighbours(i, 1 - side)[0];
            }
        }
        if !contour.is_empty() {
            contours.push(contour);
        }
    }
    Ok(contours)
}

/// On the segment, ends included.
fn on(s: &Segment, p: Point2) -> bool {
    let from_start = sub(p, s.start);
    match s.curve {
        Curve::Line => {
            let u = sub(s.end, s.start);
            let length = distance(s.start, s.end);
            let along = dot(u, from_start) / length;
            (cross(u, from_start) / length).abs() < JOINED && along > -JOINED && along < length + JOINED
        }
        Curve::Arc { center, sweep } => {
            let (u, v) = (sub(s.start, center), sub(p, center));
            let radius = distance(s.start, center);
            let turn = (cross(u, v).atan2(dot(u, v)) * sweep.signum()).rem_euclid(TAU);
            let margin = JOINED / radius;
            (distance(p, center) - radius).abs() < JOINED && (turn < sweep.abs() + margin || turn > TAU - margin)
        }
    }
}

/// A point that both have, apart from the ends where they are joined.
fn crossing(a: &Segment, b: &Segment) -> Option<Point2> {
    let (ends_a, ends_b) = (ends(a), ends(b));
    let joints: Vec<Point2> =
        ends_a.iter().copied().filter(|p| ends_b.iter().any(|q| distance(*p, *q) < JOINED)).collect();
    // An end on the other curve: a contact, or two curves over each other.
    let mut points = ends_a;
    points.extend(ends_b);
    let circle = |s: &Segment| match s.curve {
        Curve::Line => None,
        Curve::Arc { center, .. } => Some((center, distance(s.start, center))),
    };
    let (line, round) = if circle(a).is_none() { (a, b) } else { (b, a) };
    // Two curves already joined at a point can only cross again at its mirror image. Computing it from that point
    // stays exact when they are tangent there.
    let joint = joints.first().copied();
    let (axis, unit, half) = match (circle(line), circle(round)) {
        (None, None) => {
            let (u, v) = (sub(a.end, a.start), sub(b.end, b.start));
            let k = cross(sub(b.start, a.start), v) / cross(u, v);
            // Parallel lines give no finite `k`; the ends above are enough for them.
            if k.is_finite() && joint.is_none() {
                points.push(along(a.start, u, k));
            }
            (a.start, u, None)
        }
        (None, Some((center, radius))) => {
            let length = distance(line.start, line.end);
            let u = sub(line.end, line.start).map(|v| v / length);
            let foot = along(line.start, u, dot(u, sub(center, line.start)));
            let apart = distance(foot, center);
            (foot, u, (apart < radius + JOINED).then(|| (radius * radius - apart * apart).max(0.).sqrt()))
        }
        (Some((c, r)), Some((d, s))) => {
            let apart = distance(c, d);
            if apart < JOINED {
                // Same center: two equal circles, or arcs that their ends already compare.
                if full_circle(a) && full_circle(b) {
                    points.push(a.start);
                }
                (c, [1., 0.], None)
            } else {
                let u = sub(d, c).map(|v| v / apart);
                let to_foot = (apart * apart + r * r - s * s) / (2. * apart);
                let touch = apart < r + s + JOINED && apart > (r - s).abs() - JOINED;
                let half = touch.then(|| (r * r - to_foot * to_foot).max(0.).sqrt());
                (along(c, u, to_foot), [-u[1], u[0]], half)
            }
        }
        (Some(_), None) => unreachable!("the line comes first"),
    };
    match (half, joint) {
        (Some(_), Some(p)) => points.push(along(p, unit, -2. * dot(unit, sub(p, axis)))),
        (Some(half), None) => points.extend([along(axis, unit, half), along(axis, unit, -half)]),
        (None, _) => {}
    }
    points.into_iter().find(|p| joints.iter().all(|j| distance(*j, *p) > MIN_LENGTH) && on(a, *p) && on(b, *p))
}

/// Whether the contour turns around `p`, which is not on it.
fn contains(contour: &[Segment], p: Point2) -> bool {
    let turns = contour.iter().map(|s| {
        let (u, v) = (sub(s.start, p), sub(s.end, p));
        let chord = if full_circle(s) { 0. } else { cross(u, v).atan2(dot(u, v)) };
        match s.curve {
            // Between the arc and its chord, the arc passes on the other side of the point.
            Curve::Arc { center, sweep }
                if distance(p, center) < distance(s.start, center)
                    && (full_circle(s) || cross(sub(s.end, s.start), sub(p, s.start)) * sweep < 0.) =>
            {
                chord + TAU * sweep.signum()
            }
            _ => chord,
        }
    });
    turns.sum::<f64>().abs() > TAU / 2.
}

/// Centre of the surface of a profile.
pub fn centroid(profile: &Profile) -> Point2 {
    let (mut area, mut moment) = (0., [0.; 2]);
    for (i, contour) in profile.contours().enumerate() {
        // Contours turn either way: count the outer one as positive and the holes as negative.
        let sign = signed_area(contour).signum() * if i == 0 { 1. } else { -1. };
        area += sign * signed_area(contour);
        let own = first_moment(contour);
        moment = [moment[0] + sign * own[0], moment[1] + sign * own[1]];
    }
    moment.map(|m| m / area)
}

/// Integral of the position over the surface inside a contour, signed like [`signed_area`].
fn first_moment(contour: &[Segment]) -> Point2 {
    let mut moment = [0.; 2];
    for s in contour {
        // Triangle from the origin to the chord, plus what is between the chord and the arc.
        let chord = (s.start[0] * s.end[1] - s.end[0] * s.start[1]) / 2.;
        for i in 0..2 {
            moment[i] += chord * (s.start[i] + s.end[i]) / 3.;
        }
        if let Curve::Arc { center, sweep } = s.curve {
            let [x, y] = [s.start[0] - center[0], s.start[1] - center[1]];
            let bulge = (x * x + y * y) * (sweep - sweep.sin()) / 2.;
            let (sin, cos) = (sweep / 2.).sin_cos();
            // Towards the middle of the arc.
            let out = 2. / 3. * (x * x + y * y) * sin.powi(3);
            moment[0] += bulge * center[0] + out * (x * cos - y * sin);
            moment[1] += bulge * center[1] + out * (x * sin + y * cos);
        }
    }
    moment
}
