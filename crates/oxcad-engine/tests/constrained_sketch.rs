use oxcad_engine::{Build, build, write_stl};
use oxcad_lang::{load, set_value};
use oxcad_model::Diagnostic;
use std::f64::consts::PI;

/// A plate with one rounded corner, drawn roughly.
const PLATE: &str = r#"part "Plate" {
    params {
        w = 50
        h = 30
        r = 10
    }
    sketch s {
        plane: XY
        point o at (0, 0)
        point p1 near (38, 1)
        point p2 near (52, 11)
        point p3 near (49, 33)
        point p4 near (-1, 29)
        point c near (41, 12)
        line bottom from o to p1
        arc corner from p1 to p2 center c ccw
        line right from p2 to p3
        line top from p3 to p4
        line left from p4 to o
        constrain {
            flat: horizontal(bottom)
            upright: vertical(right)
            flat_top: horizontal(top)
            back: vertical(left)
            smooth1: tangent(bottom, corner)
            smooth2: tangent(corner, right)
            round: radius(corner, r)
            width: length(top, w)
            height: distance(p4, bottom, h)
        }
    }
    extrude base { profile: s, distance: 4 }
    fillet edge { edges: edge_between(base.side(top), base.side(left)), radius: 3 }
}
"#;

fn rebuild(text: &str) -> Result<Build, Diagnostic> {
    build(&load(text).unwrap_or_else(|e| panic!("{e:#?}")))
}

fn fails(text: &str) -> String {
    rebuild(text).err().expect("the build should fail").render("x.part", text)
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6 * expected, "{actual} instead of {expected}");
}

#[test]
fn constrained_plate_to_stl() {
    for w in [50., 80.] {
        let b = rebuild(&set_value(PLATE, "params", "w", &w.to_string()).unwrap()).unwrap();
        let cut = (1. - PI / 4.) * (100. + 9.);
        close(b.report.volume, 4. * (w * 30. - cut));
        assert!((b.report.bounds[1][0] - w).abs() < 1e-3 && (b.report.bounds[1][1] - 30.).abs() < 1e-3);
        assert!(b.face_names.iter().any(|n| n.to_string() == "base.side(corner)"));
        let mut stl = Vec::new();
        write_stl(&b.mesh, &mut stl).unwrap();
        assert_eq!(stl.len(), 84 + 50 * b.mesh.triangles.len());
        assert!(b.mesh.is_watertight());
    }
}

#[test]
fn exact_arcs_and_circle() {
    let part = |sketch: &str| {
        format!("part \"x\" {{ sketch s {{ plane: XZ\n{sketch} }}\n extrude e {{ profile: s, distance: 2 }} }}")
    };
    let slot = "path { start (0, 0)\n line a to (40, 0)\n arc b to (40, 10) center (40, 5) ccw\n line k to (0, 10)
                arc d close center (0, 5) ccw }";
    close(rebuild(&part(slot)).unwrap().report.volume, 2. * (400. + 25. * PI));
    let disc = "circle c { center: (3, 4), diameter: 10 }";
    close(rebuild(&part(disc)).unwrap().report.volume, 2. * 25. * PI);
    let hole = part(&format!("circle c {{ center: (20, 5), diameter: 4 }}\n{slot}"));
    close(rebuild(&hole).unwrap().report.volume, 2. * (400. + 25. * PI - 4. * PI));
    let two = rebuild(&part(&format!("{disc}\n circle k {{ center: (30, 4), diameter: 1 }}"))).unwrap();
    close(two.report.volume, 2. * 25.25 * PI);
    assert_eq!((two.report.bodies.len(), two.report.pieces), (1, 2));
    assert!(fails(&part("point p at (0, 0)")).contains("E0303"));
}

#[test]
fn sketch_errors_have_a_position() {
    for (from, to, expected) in [
        ("w)\n", "w)\n            other: length(top, w + 1)\n", "E0307 at x.part:29:13: these constraints contradict"),
        ("r = 10", "r = 0", "E0203 at x.part:27:35: this dimension must be greater than 0, it is 0"),
        ("line left from p4 to o", "construction line left from p4 to o", "E0301 at x.part:18:9: the path is open"),
        ("horizontal(bottom)", "angle(bottom, right, 200)", "E0203 at x.part:21:40: an angle must be less than 180"),
    ] {
        let text = PLATE.replacen(from, to, 1);
        assert_ne!(text, PLATE);
        let error = fails(&text);
        assert!(error.contains(expected), "missing {expected} in {error}");
    }
}

#[test]
fn the_report_says_how_well_a_sketch_is_defined() {
    let sketch = |text: &str| rebuild(text).unwrap().report.features[0].clone();
    let whole = sketch(PLATE).sketch.unwrap();
    assert_eq!((whole.freedom, whole.redundant.len()), (0, 0));
    // Without its width, the plate can still stretch.
    let loose = PLATE.replace("            width: length(top, w)\n", "");
    assert_eq!(sketch(&loose).sketch.unwrap().freedom, 1);
    assert!(rebuild(&loose).unwrap().report.to_string().contains("1 degree(s) of freedom left"));
    // The height is given twice, and agrees.
    let twice = PLATE.replace("            width:", "            again: distance(p4, o, h)\n            width:");
    let found = sketch(&twice).sketch.unwrap();
    assert_eq!((found.freedom, found.redundant.len()), (0, 1));
    assert!(rebuild(&twice).unwrap().report.to_string().contains(&format!("in excess: {}", found.redundant[0])));
    // Exact positions leave nothing free, and only sketches are concerned.
    let b = rebuild(include_str!("../../../examples/equerre.part")).unwrap();
    assert!(b.report.to_string().contains("closed, 6 segments, fully defined"), "{}", b.report);
    assert!(b.report.features[1].sketch.is_none());
}

/// A part being drawn: only the feature that uses an unfinished sketch fails.
#[test]
fn an_unfinished_sketch_is_shown() {
    let part = |more: &str| {
        format!(
            "part \"x\" {{ sketch s {{ plane: offset(XY, 3)\n point a at (0, 0)\n point b near (10, 1)\n \
             line l from a to b\n constrain {{ flat: horizontal(l) {more} }} }} sketch empty {{ plane: XZ }} }}"
        )
    };
    let b = rebuild(&part("")).unwrap();
    let [s, empty] = &b.sketches[..] else { panic!() };
    assert_eq!((s.name.as_str(), s.frame.origin, empty.sketch.points.len()), ("s", [0., 0., 3.], 0));
    assert!(s.sketch.points[1].at[1].abs() < 1e-9, "solved");
    let report = b.report.features[0].sketch.as_ref().unwrap();
    assert_eq!((report.freedom, report.unfinished.as_ref().unwrap().code), (1, "E0301"));

    let b = rebuild(&part("\n w: length(l, 5)\n x: length(l, 6)")).unwrap();
    let report = b.report.features[0].sketch.as_ref().unwrap();
    assert!(report.conflict.contains(&"x".to_string()), "{report:?}");
    assert_eq!(b.sketches[0].sketch.points[1].at, [10., 1.], "as written");
}
