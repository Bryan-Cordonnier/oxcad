mod common;

use common::*;
use oxcad_model::ConstraintKind::*;
use oxcad_sketch::{drag, solve};
use std::time::Instant;

#[test]
fn a_free_point_goes_where_it_is_pulled() {
    let (mut d, sides) = Draw::rectangle([[38., 1.], [41., 24.], [-1., 26.]]);
    let solved = solve(&d.0).unwrap().sketch;
    let pulled = drag(&solved, 2, [70., 55.]);
    check(&pulled, 1e-9);
    let at = pulled.points[2].at;
    assert!((at[0] - 70.).hypot(at[1] - 55.) < 0.01, "{at:?}");

    // The width is set: only the height follows.
    d.add(Length { line: sides[0], value: 40. });
    let pulled = drag(&solve(&d.0).unwrap().sketch, 2, [70., 55.]);
    check(&pulled, 1e-9);
    assert!((pulled.points[2].at[1] - 55.).abs() < 0.01, "{:?}", pulled.points[2].at);

    // Fully defined, or fixed: nothing moves, and nothing flips either.
    d.add(Length { line: sides[1], value: 25. });
    let solved = solve(&d.0).unwrap().sketch;
    let pulled = drag(&solved, 2, [-300., -200.]);
    (0..4).for_each(|p| assert_at(&pulled, p, solved.points[p].at));
    assert_eq!(drag(&solved, 0, [5., 5.]), solved);
    assert_eq!(drag(&solved, 2, [f64::NAN, 5.]), solved);
}

#[test]
fn a_crank_points_to_the_mouse() {
    let mut d = Draw::new();
    let (o, p) = (d.at(0., 0.), d.near(10., 0.));
    d.add(Distance { a: o, b: p, value: 10. });
    let mut sketch = d.0;
    for degrees in (0..=360).step_by(15) {
        let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
        sketch = drag(&sketch, p, [25. * cos, 25. * sin]);
        check(&sketch, 1e-9);
        let at = sketch.points[p].at;
        assert!((at[0] - 10. * cos).hypot(at[1] - 10. * sin) < 0.01, "{degrees}: {at:?}");
    }
}

/// 24 points and 24 lines in a staircase, a circle and its center: 50 entities. Run with `--release --nocapture` to
/// read the times.
#[test]
fn fifty_entities() {
    let mut d = Draw::new();
    let mut points = vec![d.at(0., 0.)];
    for i in 1..24_u32 {
        // Up the stairs in 11 steps, then back along the wall.
        let (x, y) = if i < 23 { (10 * i.div_ceil(2), 10 * (i / 2)) } else { (0, 110) };
        points.push(d.near(f64::from(x) + 0.3, f64::from(y) - 0.4));
    }
    let lines = d.polygon(&points);
    for (i, &line) in lines.iter().enumerate() {
        d.add(if i % 2 == 0 { Horizontal { line } } else { Vertical { line } });
    }
    for &line in &lines[..18] {
        d.add(Length { line, value: 10. });
    }
    let center = d.near(20., 60.);
    let circle = d.circle(center, 5.);
    d.add(Radius { round: circle, value: 6. });
    d.add(LineDistance { point: center, line: lines[23], value: 15. });
    assert_eq!(d.0.points.len() + d.0.curves.len(), 50);

    let clock = Instant::now();
    let solution = solve(&d.0).unwrap();
    println!("solve: {:?}, {} degrees of freedom", clock.elapsed(), solution.freedom);
    check(&solution.sketch, 1e-9);
    assert_eq!((solution.freedom, solution.redundant.len()), (46 + 3 - 24 - 18 - 2, 0));

    let mut sketch = solution.sketch;
    let mut times = Vec::new();
    for i in 0..200 {
        let [x, y] = sketch.points[21].at;
        let target = [x + 0.5 * (i as f64 / 20.).cos(), y + 0.5 * (i as f64 / 15.).sin()];
        let clock = Instant::now();
        sketch = drag(&sketch, 21, target);
        times.push(clock.elapsed());
        let at = sketch.points[21].at;
        assert!((at[0] - target[0]).hypot(at[1] - target[1]) < 0.01, "{at:?} instead of {target:?}");
        check(&sketch, 1e-9);
    }
    times.sort();
    println!("drag: median {:?}, worst {:?}", times[100], times[199]);

    d.add(Distance { a: 0, b: points[23], value: 50. });
    d.add(Distance { a: 0, b: points[23], value: 51. });
    let clock = Instant::now();
    let error = solve(&d.0).unwrap_err();
    println!("conflict named in {:?}: {}", clock.elapsed(), error.diagnostic.message);
}
