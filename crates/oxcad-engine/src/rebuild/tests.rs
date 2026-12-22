//! The examples of the study, with the sketches that the language cannot write yet made by hand: everything else is
//! the text of `examples/`.

use super::*;
use std::f64::consts::{PI, TAU};

/// Stands for a sketch entry that [`rebuild`] gets from the test instead.
const DUMMY: &str = "path { \n start (0, 0) \n line a to (1, 0) \n line b to (0, 1) \n line c close \n }";

const SPOOL: &str = include_str!("../../../../examples/spool_holder.part");

fn replace(text: &str, changes: &[(&str, &str)]) -> String {
    changes.iter().fold(text.to_string(), |text, (from, to)| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text.replace(from, to)
    })
}

fn build_with(text: &str, contours: impl Fn(&str, &Values) -> Vec<Profile>) -> Result<Build, String> {
    let part = oxcad_lang::load(text).unwrap_or_else(|e| panic!("{e:#?}"));
    rebuild(&part, |feature, _, values| Ok(contours(&feature.name, values))).map_err(|e| e.render("x.part", text))
}

fn value(values: &Values, name: &str) -> f64 {
    values.eval(&Expr { kind: ExprKind::Param(name.into()), span: 0..0 }).unwrap()
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() < tolerance * expected.abs(), "{actual} instead of {expected}");
}

/// What the `rect` of the study should give, centred on `(x, y)`.
fn rounded_rect(frame: Frame, name: &str, [x, y]: Point2, [l, w]: Point2, r: f64) -> Profile {
    let (a, b) = (l / 2., w / 2.);
    let at = |u: f64, v: f64| [x + u, y + v];
    let corner = |n: usize, start, center| Segment::arc(format!("{name}.corner{n}"), start, center, PI / 2.);
    let line = |side: &str, start, end| Segment::line(format!("{name}.{side}"), start, end);
    let segments = vec![
        line("bottom", at(r - a, -b), at(a - r, -b)),
        corner(1, at(a - r, -b), at(a - r, r - b)),
        line("right", at(a, r - b), at(a, b - r)),
        corner(2, at(a, b - r), at(a - r, b - r)),
        line("top", at(a - r, b), at(r - a, b)),
        corner(3, at(r - a, b), at(r - a, b - r)),
        line("left", at(-a, b - r), at(-a, r - b)),
        corner(4, at(-a, r - b), at(r - a, r - b)),
    ];
    Profile { frame, segments }
}

fn rounded_area([l, w]: Point2, r: f64) -> f64 {
    l * w - (4. - PI) * r * r
}

fn circle(frame: Frame, name: &str, [x, y]: Point2, diameter: f64) -> Profile {
    Profile { frame, segments: vec![Segment::arc(name, [x + diameter / 2., y], [x, y], TAU)] }
}

/// `lower` is how deep the axle goes into the plate.
fn spool(text: &str, lower: f64) -> Result<Build, String> {
    let text = replace(
        text,
        &[
            ("rect r { center: (0, 0), size: (90, 60), corner_radius: 8 }", DUMMY),
            ("circle c { center: (0, axle_d / 2 + plate_t), diameter: axle_d }", DUMMY),
        ],
    );
    build_with(&text, |sketch, values| match sketch {
        "foot" => vec![rounded_rect(Plane::XY.into(), "r", [0., 0.], [90., 60.], 8.)],
        _ => {
            let d = value(values, "axle_d");
            vec![circle(Plane::XZ.into(), "c", [0., d / 2. + value(values, "plate_t") - lower], d)]
        }
    })
}

/// Everything but the fillet, by hand.
fn spool_volume(lower: f64) -> f64 {
    let (r, d) = (15f64, 15. - lower);
    let segment = r * r * (d / r).acos() - d * (r * r - d * d).sqrt();
    rounded_area([90., 60.], 8.) * 5. + PI * r * r * 70. - segment * 60.
}

#[test]
fn example_3_refuses_a_line_contact_then_builds() {
    let error = spool(SPOOL, 0.).err().unwrap();
    assert!(error.contains("error E0412 at x.part:") && error.contains("`axle` and body `plate` touch only"), "{error}");

    let without_fillet = SPOOL.split("    fillet axle_root").next().unwrap().to_string() + "}\n";
    let b = spool(&without_fillet, 2.).unwrap();
    close(b.report.volume, spool_volume(2.), 1e-6);
    assert_eq!((b.report.bodies.clone(), b.report.pieces), (vec!["plate".to_string()], 1));
    assert!(!b.report.to_string().contains("warning"));

    // At 2 mm, a fillet of 3 mm on the ends of the plate would just reach its bottom edge: there is no such fillet.
    let error = spool(SPOOL, 2.).err().unwrap();
    assert!(error.contains("error E0505 at x.part:") && error.contains("try a smaller radius"), "{error}");
    let b = spool(SPOOL, 1.).unwrap();
    // Area between the plate, the axle and the fillet arc, whose centre is at (x, 3), 15 + 3 from the axle centre.
    let x = f64::sqrt(18. * 18. - 11. * 11.);
    let turn = x.atan2(11.);
    let sunk = (225. * f64::acos(14. / 15.) - 14. * f64::sqrt(29.)) / 2.;
    let area = x * (14. + 3.) / 2. - 225. / 2. * turn + sunk - 9. / 2. * (PI - turn);
    // Two sides of 60 mm, and a little more around both ends of the plate.
    let added = (b.report.volume - spool_volume(1.)) / (2. * area * 60.);
    assert!(added > 1. && added < 1.1, "{added}");
}

#[test]
fn contours_of_a_sketch_must_be_apart() {
    let text = "part \"x\" {\n sketch s { \n plane: XY \n PATH \n }\n extrude e { profile: s, distance: 10 }\n}";
    let text = text.replace("PATH", DUMMY);
    let discs = |x: f64, d: f64| {
        build_with(&text, |_, _| {
            vec![circle(Plane::XY.into(), "a", [0., 0.], 10.), circle(Plane::XY.into(), "b", [x, 0.], d)]
        })
    };
    let b = discs(20., 4.).unwrap();
    close(b.report.volume, (25. + 4.) * PI * 10., 1e-9);
    assert_eq!((b.report.bodies.len(), b.report.pieces), (1, 2));
    assert!(b.report.to_string().contains("warning: not a single piece yet: 1 bodies (e), 2 separate solids"));
    for (x, d) in [(0., 4.), (5., 4.), (7., 4.)] {
        let error = discs(x, d).err().unwrap();
        assert!(error.contains("E0507"), "{error}");
    }
}
