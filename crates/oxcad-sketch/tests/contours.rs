mod common;

use common::*;
use oxcad_model::*;
use oxcad_sketch::regions;
use std::f64::consts::PI;

fn names(region: &Profile) -> Vec<&str> {
    region.segments.iter().map(|s| s.name.as_str()).collect()
}

fn square(d: &mut Draw, [x, y]: Point2, size: f64) -> Vec<usize> {
    let points = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|[u, v]| d.at(x + u * size, y + v * size));
    d.polygon(&points)
}

fn fails(d: &Draw) -> (&'static str, String) {
    let e = regions(&d.0, Plane::XY.into()).unwrap_err();
    (e.code, e.message)
}

#[test]
fn curves_in_any_order_and_direction() {
    let mut d = Draw::new();
    // A slot: two lines and two half circles, drawn mixed up.
    let [a, b, c, e] = [[0., 0.], [40., 0.], [40., 10.], [0., 10.]].map(|[x, y]| d.at(x, y));
    let (left, right) = (d.at(0., 5.), d.at(40., 5.));
    d.line(a, b);
    d.line(e, c);
    d.arc(a, e, left, false);
    d.arc(c, b, right, false);
    let found = regions(&d.0, Plane::XY.into()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(names(&found[0]), ["c0", "c3", "c1", "c2"]);
    assert!((signed_area(&found[0].segments) - (400. + PI * 25.)).abs() < 1e-9);
    for (i, s) in found[0].segments.iter().enumerate() {
        let next = found[0].segments[(i + 1) % 4].start;
        assert!((s.end[0] - next[0]).hypot(s.end[1] - next[1]) < 1e-9);
    }
}

#[test]
fn holes_and_islands() {
    let mut d = Draw::new();
    square(&mut d, [0., 0.], 100.);
    square(&mut d, [10., 10.], 60.);
    square(&mut d, [20., 20.], 30.);
    let center = d.at(85., 85.);
    d.circle(center, 5.);
    square(&mut d, [200., 0.], 10.);
    // Construction lines may cross anything.
    let (p, q) = (d.at(-10., -10.), d.at(300., 300.));
    let axis = d.line(p, q);
    d.0.curves[axis].construction = true;
    let found = regions(&d.0, Plane::XY.into()).unwrap();
    let areas: Vec<(f64, Vec<f64>)> = found
        .iter()
        .map(|r| (signed_area(&r.segments).round(), r.holes.iter().map(|h| signed_area(h).round()).collect()))
        .collect();
    assert_eq!(areas, [(10_000., vec![3_600., 79.]), (900., vec![]), (100., vec![])]);
}

#[test]
fn a_point_between_an_arc_and_its_chord() {
    // Three quarters of a disc, closed by a chord: the small circle is on the far side of the chord.
    for (x, holes) in [(-6., 1), (9.5, 0)] {
        let mut d = Draw::new();
        let (a, b, o) = (d.at(0., 10.), d.at(0., -10.), d.at(0., 0.));
        d.arc(a, b, o, true);
        d.line(b, a);
        let c = d.at(x, 0.);
        d.circle(c, 1.);
        let found = regions(&d.0, Plane::XY.into()).unwrap();
        assert_eq!(found[0].holes.len(), holes);
        assert_eq!(found.len(), 2 - holes);
    }
}

#[test]
fn open_and_ambiguous_contours() {
    let mut d = Draw::new();
    let points = [[0., 0.], [10., 0.], [10., 10.], [0., 9.]].map(|[x, y]| d.at(x, y));
    d.line(points[0], points[1]);
    d.line(points[1], points[2]);
    d.line(points[2], points[3]);
    let (code, message) = fails(&d);
    assert_eq!(code, "E0301");
    assert!(message.contains("nothing meets the end of `c2` at (0, 9)"), "{message}");

    d.line(points[3], points[0]);
    assert!(regions(&d.0, Plane::XY.into()).is_ok());
    d.line(points[0], points[2]);
    let (code, message) = fails(&d);
    assert_eq!(code, "E0304");
    assert!(message.ends_with("(10, 10): `c4`, `c1`, `c2`"), "{message}");
}

#[test]
fn crossings_and_contacts() {
    let bow_tie = |d: &mut Draw| {
        let p = [[0., 0.], [10., 10.], [10., 0.], [0., 20.]].map(|[x, y]| d.at(x, y));
        d.polygon(&p);
    };
    let circles = |second: Point2, radius: f64| {
        move |d: &mut Draw| {
            let (a, b) = (d.at(0., 0.), d.at(second[0], second[1]));
            d.circle(a, 10.);
            d.circle(b, radius);
        }
    };
    let on_square = |x: f64, radius: f64| {
        move |d: &mut Draw| {
            square(d, [0., 0.], 10.);
            let c = d.at(x, 5.);
            d.circle(c, radius);
        }
    };
    let side_by_side = |x: f64| {
        move |d: &mut Draw| {
            square(d, [0., 0.], 10.);
            square(d, [x, 5.], 10.);
        }
    };
    let folded_back = |d: &mut Draw| {
        let p = [[0., 0.], [10., 0.], [5., 0.], [5., 5.]].map(|[x, y]| d.at(x, y));
        d.polygon(&p);
    };
    type Drawing = Box<dyn Fn(&mut Draw)>;
    let cases: [(&str, bool, Drawing); 13] = [
        ("bow tie", true, Box::new(bow_tie)),
        ("circles crossing", true, Box::new(circles([15., 0.], 8.))),
        ("circles touching outside", true, Box::new(circles([15., 0.], 5.))),
        ("circles touching inside", true, Box::new(circles([5., 0.], 5.))),
        ("same circle twice", true, Box::new(circles([0., 0.], 10.))),
        ("circle in a circle", false, Box::new(circles([4., 0.], 5.))),
        ("circle around both sides", true, Box::new(on_square(5., 6.))),
        ("circle touching the sides", true, Box::new(on_square(5., 5.))),
        ("circle inside", false, Box::new(on_square(5., 4.))),
        ("squares overlapping", true, Box::new(side_by_side(5.))),
        ("squares sharing a part of a side", true, Box::new(side_by_side(10.))),
        ("squares apart", false, Box::new(side_by_side(11.))),
        ("line folded back on itself", true, Box::new(folded_back)),
    ];
    for (name, crosses, draw) in cases {
        let mut d = Draw::new();
        draw(&mut d);
        let result = regions(&d.0, Plane::XY.into());
        assert_eq!(result.as_ref().err().map(|e| e.code), crosses.then_some("E0305"), "{name}: {result:?}");
    }
}

#[test]
fn tangent_corners_are_not_crossings() {
    // A rounded corner of any size, whose curves only just leave each other.
    for radius in [0.01, 1., 100., 5000.] {
        let mut d = Draw::new();
        let r = radius;
        let p = [[-1., 0.], [0., 0.], [r, r], [r, r + 1.], [-1., r + 1.]].map(|[x, y]| d.at(x, y));
        let center = d.at(0., r);
        d.line(p[0], p[1]);
        d.arc(p[1], p[2], center, true);
        d.line(p[2], p[3]);
        d.line(p[3], p[4]);
        d.line(p[4], p[0]);
        let found = regions(&d.0, Plane::XY.into()).unwrap();
        assert!(
            (signed_area(&found[0].segments) - ((r + 1.) * (r + 1.) - r * r * (1. - PI / 4.))).abs() < 1e-6 * r.max(1.)
        );
    }
}

#[test]
fn curves_without_length_or_surface() {
    let mut d = Draw::new();
    let (a, b) = (d.at(1., 1.), d.at(1., 1.));
    d.line(a, b);
    assert_eq!(fails(&d).0, "E0302");
    let mut d = Draw::new();
    let (a, b) = (d.at(1., 1.), d.at(2., 1.));
    d.line(a, b);
    d.line(b, a);
    assert_eq!(fails(&d).0, "E0303");
    // Two equal halves that cross: no area either, but that is not what is wrong.
    let mut d = Draw::new();
    let [a, b, c, e] = [d.at(0., 0.), d.at(4., 3.), d.at(4., 0.), d.at(0., 3.)];
    for (from, to) in [(a, b), (b, c), (c, e), (e, a)] {
        d.line(from, to);
    }
    assert_eq!(fails(&d).0, "E0305");
    let mut d = Draw::new();
    let (a, o) = (d.at(1., 1.), d.at(2., 1.));
    d.arc(a, a, o, true);
    assert_eq!(fails(&d).0, "E0302");
    assert_eq!(regions(&Draw::new().0, Plane::XY.into()), Ok(vec![]));
}
