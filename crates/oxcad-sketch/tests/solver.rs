mod common;

use common::*;
use oxcad_model::{ConstraintKind::*, *};
use oxcad_sketch::{SolveError, solve};
use std::time::{Duration, Instant};

const ROUGH: [Point2; 3] = [[38., 1.], [41., 24.], [-1., 26.]];

#[test]
fn constrained_rectangle() {
    let (mut d, sides) = Draw::rectangle(ROUGH);
    d.add(Length { line: sides[0], value: 40. });
    d.add(Length { line: sides[1], value: 25. });
    let solution = solve(&d.0).unwrap();
    for (point, expected) in [[0., 0.], [40., 0.], [40., 25.], [0., 25.]].into_iter().enumerate() {
        assert_at(&solution.sketch, point, expected);
    }
    assert_eq!((solution.freedom, solution.redundant), (0, vec![]));
}

/// Base of `base` on the x axis, the other sides are 40 and 30.
fn triangle(rough_top: Point2, base: f64) -> Draw {
    let mut d = Draw::new();
    let (a, b, c) = (d.at(0., 0.), d.near(45., 2.), d.near(rough_top[0], rough_top[1]));
    let sides = d.polygon(&[a, b, c]);
    d.add(Horizontal { line: sides[0] });
    d.add(Distance { a, b, value: base });
    d.add(Distance { a, b: c, value: 40. });
    d.add(Distance { a: b, b: c, value: 30. });
    d
}

#[test]
fn triangle_from_three_sides_stays_on_the_side_where_it_is_drawn() {
    for (rough, y) in [([30., 20.], 24.), ([30., -20.], -24.)] {
        let solution = solve(&triangle(rough, 50.).0).unwrap();
        assert_at(&solution.sketch, 1, [50., 0.]);
        assert_at(&solution.sketch, 2, [32., y]);
        assert_eq!((solution.freedom, solution.redundant), (0, vec![]));
    }
}

#[test]
fn a_small_change_of_a_dimension_is_a_small_move() {
    // From almost flat (10) to almost flat (70), always from the same rough drawing.
    let mut previous: Option<Point2> = None;
    for step in 0..=590 {
        let base = 10.5 + step as f64 / 10.;
        let solved = solve(&triangle([30., 20.], base).0).unwrap().sketch;
        let x = (base * base + 40. * 40. - 30. * 30.) / (2. * base);
        let top = [x, (1600. - x * x).sqrt()];
        assert_at(&solved, 2, top);
        if let Some(p) = previous {
            assert!((p[0] - top[0]).hypot(p[1] - top[1]) < 3.);
        }
        previous = Some(top);
    }
}

#[test]
fn triangle_from_angles() {
    let mut d = Draw::new();
    let (a, b, c) = (d.at(0., 0.), d.at(10., 0.), d.near(3., 6.));
    let sides = d.polygon(&[a, b, c]);
    // Inner angles, although the sides follow each other: they are measured from the common corner.
    d.add(Angle { a: sides[0], b: sides[2], value: 60. });
    d.add(Angle { a: sides[1], b: sides[0], value: 60. });
    let solution = solve(&d.0).unwrap();
    assert_at(&solution.sketch, c, [5., 75_f64.sqrt()]);
    assert_eq!(solution.freedom, 0);
}

#[test]
fn arc_tangent_to_two_lines() {
    let mut d = Draw::new();
    let (o, p, q, end) = (d.at(0., 0.), d.near(37., 1.), d.near(52., 12.), d.at(50., 30.));
    let center = d.near(38., 13.);
    let (a, arc, b) = (d.line(o, p), d.arc(p, q, center, true), d.line(q, end));
    d.add(Horizontal { line: a });
    d.add(Vertical { line: b });
    d.add(Tangent { a, b: arc });
    d.add(Tangent { a: arc, b });
    d.add(Radius { round: arc, value: 10. });
    let solution = solve(&d.0).unwrap();
    assert_at(&solution.sketch, p, [40., 0.]);
    assert_at(&solution.sketch, q, [50., 10.]);
    assert_at(&solution.sketch, center, [40., 10.]);
    assert_eq!((solution.freedom, solution.redundant), (0, vec![]));
}

#[test]
fn inscribed_circle() {
    let mut d = Draw::new();
    let corners = [d.at(0., 0.), d.at(30., 0.), d.at(0., 40.)];
    let sides = d.polygon(&corners);
    let center = d.near(8., 12.);
    let circle = d.circle(center, 5.);
    sides.iter().for_each(|a| {
        d.add(Tangent { a: *a, b: circle });
    });
    let solution = solve(&d.0).unwrap();
    assert_at(&solution.sketch, center, [10., 10.]);
    let SketchCurveKind::Circle { radius, .. } = solution.sketch.curves[circle].kind else { panic!() };
    assert!((radius - 10.).abs() < 1e-9);
    assert_eq!((solution.freedom, solution.redundant), (0, vec![]));
}

#[test]
fn the_other_constraints() {
    let mut d = Draw::new();
    let (o, right, top) = (d.at(0., 0.), d.at(20., 0.), d.at(0., 20.));
    let (axis_x, axis_y) = (d.line(o, right), d.line(o, top));
    // Mirror image, middle, and a line equal and parallel to another.
    let (p, mirror, middle) = (d.at(6., 5.), d.near(-5., 6.), d.near(1., 4.));
    let bar = d.line(p, mirror);
    d.add(Symmetric { a: p, b: mirror, line: axis_y });
    d.add(Midpoint { point: middle, line: bar });
    let (q, r) = (d.at(3., 30.), d.near(22., 32.));
    let copy = d.line(q, r);
    d.add(Parallel { a: axis_x, b: copy });
    d.add(Equal { a: axis_x, b: copy });
    // Two circles: same center and radius, the third touches the first from outside on the x axis.
    let (c1, c2, c3) = (d.at(50., 0.), d.near(52., 1.), d.near(66., 1.));
    let circles = [d.circle(c1, 9.), d.circle(c2, 12.), d.circle(c3, 4.)];
    d.add(Diameter { round: circles[0], value: 20. });
    d.add(Concentric { a: circles[0], b: circles[1] });
    d.add(Equal { a: circles[0], b: circles[1] });
    d.add(Tangent { a: circles[0], b: circles[2] });
    d.add(OnCurve { point: c3, curve: axis_x });
    d.add(Radius { round: circles[2], value: 5. });
    // At 7 from the x axis, on the first circle, on the left.
    let on = d.near(43., 6.);
    d.add(OnCurve { point: on, curve: circles[0] });
    d.add(LineDistance { point: on, line: axis_x, value: 7. });
    let same = d.near(0., 1.);
    d.add(Coincident { a: same, b: on });
    let solution = solve(&d.0).unwrap();
    check(&solution.sketch, 1e-9);
    assert_eq!((solution.freedom, solution.redundant), (0, vec![]));
    for (point, expected) in [
        (mirror, [-6., 5.]),
        (middle, [0., 5.]),
        (r, [23., 30.]),
        (c2, [50., 0.]),
        (c3, [65., 0.]),
        (on, [50. - 51_f64.sqrt(), 7.]),
        (same, [50. - 51_f64.sqrt(), 7.]),
    ] {
        assert_at(&solution.sketch, point, expected);
    }
}

#[test]
fn what_is_free_stays_where_it_was_drawn() {
    let mut d = Draw::new();
    let (a, b) = (d.near(1.1, 2.2), d.near(33.3, 4.4));
    let line = d.line(a, b);
    let solution = solve(&d.0).unwrap();
    assert_eq!((&solution.sketch, solution.freedom), (&d.0, 4));
    d.add(Horizontal { line });
    let solution = solve(&d.0).unwrap();
    assert_at(&solution.sketch, a, [1.1, 3.3]);
    assert_at(&solution.sketch, b, [33.3, 3.3]);
    assert_eq!(solution.freedom, 3);

    let (mut d, sides) = Draw::rectangle(ROUGH);
    d.add(Length { line: sides[0], value: 40. });
    let solution = solve(&d.0).unwrap();
    assert_eq!(solution.freedom, 1);
    assert_at(&solution.sketch, 1, [40., 0.]);
    let height = solution.sketch.points[2].at[1];
    assert!((24. ..=26.).contains(&height), "{height}");
}

#[test]
fn a_repeated_constraint_is_named() {
    let (mut d, sides) = Draw::rectangle(ROUGH);
    d.add(Length { line: sides[0], value: 40. });
    d.add(Length { line: sides[1], value: 25. });
    let extra = [d.add(Length { line: sides[2], value: 40. }), d.add(Parallel { a: sides[1], b: sides[3] })];
    let solution = solve(&d.0).unwrap();
    assert_eq!((solution.freedom, solution.redundant), (0, extra.to_vec()));
}

/// The named group cannot hold, and would without any one of its members.
fn check_conflict(sketch: &Sketch<f64>, error: &SolveError) {
    assert!(!error.conflict.is_empty() && !error.diagnostic.message.contains("NaN"));
    let only = |keep: &[usize]| {
        let constraints = keep.iter().map(|c| sketch.constraints[*c].clone()).collect();
        solve(&Sketch { constraints, ..sketch.clone() })
    };
    assert!(only(&error.conflict).is_err());
    for left_out in &error.conflict {
        let rest: Vec<usize> = error.conflict.iter().copied().filter(|c| c != left_out).collect();
        assert!(only(&rest).is_ok(), "{} is not part of the conflict", sketch.constraints[*left_out].name);
    }
}

#[test]
fn contradictions_are_named() {
    let (mut d, sides) = Draw::rectangle(ROUGH);
    let width = d.add(Length { line: sides[0], value: 40. });
    d.add(Length { line: sides[1], value: 25. });
    let other = d.add(Length { line: sides[2], value: 41. });
    let error = solve(&d.0).unwrap_err();
    check_conflict(&d.0, &error);
    // Both widths and what makes them equal, but neither the height nor the horizontal sides being the reason.
    assert!(error.conflict.contains(&width) && error.conflict.contains(&other), "{error:?}");
    assert!(!error.conflict.contains(&5), "the height is not in it: {error:?}");
    assert_eq!(error.diagnostic.code, "E0307");
    assert!(error.diagnostic.message.contains("`k4`") && error.diagnostic.message.contains("`k6`"), "{error:?}");

    // Too short to close.
    let d = triangle([30., 20.], 100.);
    let error = solve(&d.0).unwrap_err();
    check_conflict(&d.0, &error);
    assert_eq!(error.conflict, [1, 2, 3]);

    // Would only hold for a line reduced to a point.
    let mut d = Draw::new();
    let (a, b) = (d.at(0., 0.), d.near(10., 9.));
    let line = d.line(a, b);
    d.add(Horizontal { line });
    d.add(Vertical { line });
    let error = solve(&d.0).unwrap_err();
    assert_eq!(error.conflict, [0, 1]);

    // Between things that cannot move.
    let mut d = Draw::new();
    let (a, b) = (d.at(0., 0.), d.at(10., 0.));
    d.add(Distance { a, b, value: 10. });
    d.add(Distance { a, b, value: 11. });
    assert_eq!(solve(&d.0).unwrap_err().conflict, [1]);
}

#[test]
fn degenerate_drawings() {
    // Three points on a line: no direction to leave it, yet the triangle exists.
    let solved = solve(&triangle([20., 0.], 50.).0).unwrap().sketch;
    check(&solved, 1e-9);

    // Exactly flat triangle: a double solution.
    let solved = solve(&triangle([35., 5.], 70.).0).unwrap().sketch;
    check(&solved, 1e-9);

    // Everything drawn at the same place.
    let (mut d, sides) = Draw::rectangle([[0., 0.]; 3]);
    d.add(Length { line: sides[0], value: 40. });
    d.add(Length { line: sides[1], value: 25. });
    check(&solve(&d.0).unwrap().sketch, 1e-9);

    // Rounded numbers: near enough at 8 decimals, not at 3.
    for (y, ok) in [(7.07106781, true), (7.071, false)] {
        let mut d = Draw::new();
        let (a, b, o) = (d.at(10., 0.), d.at(y, y), d.at(0., 0.));
        d.arc(a, b, o, true);
        assert_eq!(solve(&d.0).is_ok(), ok);
    }

    // An arc that cannot be round.
    let mut d = Draw::new();
    let (a, b, c) = (d.at(0., 0.), d.at(10., 0.), d.at(4., 0.));
    d.arc(a, b, c, true);
    assert_eq!(solve(&d.0).unwrap_err().diagnostic.code, "E0306");

    // Nothing at all, then values that are not usable.
    assert_eq!(solve(&Draw::new().0).unwrap().freedom, 0);
    for bad in [f64::NAN, f64::INFINITY, 1e300] {
        let mut d = Draw::new();
        d.near(bad, 0.);
        assert_eq!(solve(&d.0).unwrap_err().diagnostic.code, "E0202");
        let mut d = triangle([30., 20.], bad);
        d.near(0., 0.);
        assert_eq!(solve(&d.0).unwrap_err().diagnostic.code, "E0202");
    }
}

#[test]
fn size_does_not_matter() {
    for scale in [1e-4, 1e4] {
        let mut d = triangle([30., 20.], 50.);
        d.0.points.iter_mut().for_each(|p| p.at = p.at.map(|v| v * scale));
        for c in &mut d.0.constraints {
            if let Distance { value, .. } = &mut c.kind {
                *value *= scale;
            }
        }
        let at = solve(&d.0).unwrap().sketch.points[2].at;
        assert!((at[0] / scale - 32.).hypot(at[1] / scale - 24.) < 1e-9, "{at:?}");
    }
}

/// A random drawing, and constraints that are true of it.
fn random_sketch(random: &mut Random) -> Draw {
    let mut d = Draw::new();
    let at = |r: &mut Random| [100. * r.unit(), 100. * r.unit()];
    let first = at(random);
    d.at(first[0], first[1]);
    for _ in 0..3 + random.below(10) {
        let [x, y] = at(random);
        d.near(x, y);
    }
    let (mut lines, mut rounds) = (vec![], vec![]);
    let points = d.0.points.len();
    for i in 1..points {
        let from = random.below(i);
        lines.push(d.line(from, i));
    }
    for _ in 0..random.below(5) {
        let center = random.below(points);
        let radius = 20. + 15. * random.unit();
        if random.unit() > 0. {
            rounds.push(d.circle(center, radius));
        } else {
            let o = d.0.points[center].at;
            let end = |d: &mut Draw, angle: f64| d.near(o[0] + radius * angle.cos(), o[1] + radius * angle.sin());
            let (a, b) = (end(&mut d, 1. + random.unit()), end(&mut d, 4. + random.unit()));
            rounds.push(d.arc(a, b, center, random.unit() > 0.));
        }
    }
    for _ in 0..random.below(3 * points) {
        let (a, b) = (random.below(points), random.below(points));
        let (l, m) = (lines[random.below(lines.len())], lines[random.below(lines.len())]);
        let kind = match random.below(4) {
            0 if a != b => Distance { a, b, value: 0. },
            1 => Length { line: l, value: 0. },
            2 => LineDistance { point: a, line: l, value: 0. },
            3 if !rounds.is_empty() => Radius { round: rounds[random.below(rounds.len())], value: 0. },
            _ if l != m => Angle { a: l, b: m, value: 0. },
            _ => continue,
        };
        // The error for a zero dimension is its true value.
        let measured = error(&d.0, kind);
        let kind = match kind {
            Distance { a, b, .. } => Distance { a, b, value: measured },
            Length { line, .. } => Length { line, value: measured },
            LineDistance { point, line, .. } if measured > 1. => LineDistance { point, line, value: measured },
            Radius { round, .. } => Radius { round, value: measured },
            Angle { a, b, .. } => {
                let ends = |c: usize| match d.0.curves[c].kind {
                    SketchCurveKind::Line { start, end } => [start, end],
                    _ => unreachable!(),
                };
                // Both directions leave the common point.
                let ([p, q], [r, s]) = (ends(a), ends(b));
                let ([p, q], [r, s]) = if q == r {
                    ([q, p], [r, s])
                } else if p == s {
                    ([p, q], [s, r])
                } else {
                    ([p, q], [r, s])
                };
                let at = |i: usize| d.0.points[i].at;
                let angle = |a: Point2, b: Point2| (b[1] - a[1]).atan2(b[0] - a[0]);
                let turn = (angle(at(r), at(s)) - angle(at(p), at(q))).to_degrees();
                let value = 180. - (turn.rem_euclid(360.) - 180.).abs();
                // Almost aligned lines may turn the other way in the rough drawing.
                if !(10. ..=170.).contains(&value) {
                    continue;
                }
                Angle { a, b, value }
            }
            _ => continue,
        };
        d.add(kind);
    }
    d
}

#[test]
fn random_sketches_are_solved() {
    let mut random = Random(2026);
    let (mut constraints, mut moved) = (0, 0.);
    for case in 0..500 {
        let truth = random_sketch(&mut random).0;
        let mut rough = truth.clone();
        for p in rough.points.iter_mut().filter(|p| !p.fixed) {
            p.at = p.at.map(|v| v + random.unit());
        }
        let solution = solve(&rough).unwrap_or_else(|e| panic!("case {case}: {}", e.diagnostic.message));
        check(&solution.sketch, 1e-8);
        let variables = 2 * (truth.points.len() - 1)
            + truth.curves.iter().filter(|c| matches!(c.kind, SketchCurveKind::Circle { .. })).count();
        assert!(solution.freedom <= variables);
        constraints += truth.constraints.len();
        for (a, b) in solution.sketch.points.iter().zip(&rough.points) {
            moved = f64::max(moved, (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]));
        }
    }
    println!("{constraints} constraints in 500 sketches, largest move {moved:.1} mm");
}

#[test]
fn random_contradictions_end_with_a_name() {
    let mut random = Random(7);
    let (mut solved, mut refused, mut longest) = (0, 0, Duration::ZERO);
    for _ in 0..150 {
        let mut sketch = random_sketch(&mut random).0;
        for c in &mut sketch.constraints {
            if let Distance { value, .. } | Length { value, .. } = &mut c.kind {
                *value *= 1. + 0.5 * random.unit();
            }
        }
        let clock = Instant::now();
        let result = solve(&sketch);
        longest = longest.max(clock.elapsed());
        match result {
            Ok(solution) => {
                solved += 1;
                check(&solution.sketch, 1e-8);
            }
            Err(e) => {
                refused += 1;
                assert!(!e.conflict.is_empty(), "{e:?}");
            }
        }
    }
    println!("{solved} solved, {refused} refused, longest answer {longest:?}");
    assert!(solved > 10 && refused > 10);
}
