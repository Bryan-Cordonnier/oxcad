//! `rect`, `repeat`, and sketches on offset planes and faces.

mod common;
use common::*;
use std::f64::consts::PI;

fn sketch(name: &str, plane: &str, inside: &str) -> String {
    format!("sketch {name} {{\n plane: {plane}\n {inside}\n}}\n")
}

fn plate(rect: &str) -> String {
    sketch("s", "XY", &format!("rect r {{ {rect} }}")) + "extrude p { profile: s, distance: 10 }\n"
}

#[test]
fn corners_of_a_rectangle() {
    let area = |r: f64| 40. * 20. - (4. - PI) * r * r;
    for (radius, r, faces) in [
        ("", 0., 4),
        (", corner_radius: 0", 0., 4),
        (", corner_radius: 0.1 + 0.2 - 0.3", 0., 4),
        (", corner_radius: 3", 3., 8),
        // The short sides disappear, then all of them.
        (", corner_radius: 10", 10., 6),
    ] {
        let b = built(&plate(&format!("center: (5, -3), size: (40, 20){radius}")));
        close(b.report.volume, area(r) * 10.);
        assert_eq!(b.report.faces, faces + 2, "{radius}");
        assert_middle(&b, "p.side(r.bottom)", [5., -13., 5.]);
        assert_eq!(has_face(&b, "p.side(r.left)"), r < 10.);
        assert_eq!(has_face(&b, "p.side(r.corner1)"), r > 0.);
        if r > 0. {
            assert_middle(&b, "p.side(r.corner1)", [25. - r / 2., -13. + r / 2., 5.]);
        }
    }
    close(built(&plate("center: (0, 0), size: (20, 20), corner_radius: 10")).report.volume, PI * 1000.);
}

#[test]
fn sizes_that_make_no_rectangle() {
    for (rect, at) in [
        ("center: (0, 0), size: (0, 20)", "0"),
        ("center: (0, 0), size: (40, 5 - 25)", "5 - 25"),
        ("center: (0, 0), size: (40, 20), corner_radius: 10.1", "10.1"),
        ("center: (0, 0), size: (40, 20), corner_radius: -1", "-1"),
    ] {
        fails(&plate(rect), "E0203", at);
    }
    fails(&plate("center: (0, 0), size: (40, 20 / 0)"), "E0202", "20 / 0");
}

#[test]
fn offset_planes() {
    // Along the normal of the plane: +Z, -Y and +X.
    for (plane, at) in [
        ("offset(XY, 5)", [0., 0., 7.]),
        ("offset(XY, -5)", [0., 0., -3.]),
        ("offset(XZ, 5)", [0., -7., 0.]),
        ("offset(YZ, 5)", [7., 0., 0.]),
        ("offset(offset(XY, 5), 2 * 3)", [0., 0., 13.]),
    ] {
        let text = sketch("s", plane, "circle c { center: (0, 0), diameter: 8 }");
        let b = built(&(text + "extrude e { profile: s, distance: 4 }\n"));
        close(b.report.volume, PI * 64.);
        let [low, high] = b.report.bounds;
        for i in 0..3 {
            assert!(((low[i] + high[i]) / 2. - at[i]).abs() < 1e-6, "{plane}: {low:?} {high:?}");
        }
    }
}

/// Upright and seen from outside on each side of a box, measured from the origin of the part.
#[test]
fn sketches_on_faces() {
    let base = block("base", [-20., -15., 20., 15.], 10., "");
    for (face, at) in [
        ("base.end", [3., 2., 12.]),
        ("base.start", [3., -2., -2.]),
        ("base.side(bottom)", [3., -17., 2.]),
        ("base.side(right)", [22., 3., 2.]),
        ("base.side(top)", [-3., 17., 2.]),
        ("base.side(left)", [-22., -3., 2.]),
    ] {
        let peg = sketch("s", &format!("face({face})"), "circle c { center: (3, 2), diameter: 2 }");
        let b = built(&(base.clone() + &peg + "extrude peg { profile: s, distance: 2 }\n"));
        close(b.report.volume, 12_000. + 2. * PI);
        assert_middle(&b, "peg.end", at);
        // The same sketch cuts into the matter.
        let b = built(&(base.clone() + &peg + "cut peg { profile: s, depth: 2 }\n"));
        close(b.report.volume, 12_000. - 2. * PI);
    }
    // Above a face, and on a slanted one.
    let above = sketch("s", "offset(face(base.end), 5)", "circle c { center: (3, 2), diameter: 2 }");
    let b = built(&(base.clone() + &above + "extrude peg { profile: s, distance: 2 }\n"));
    assert_middle(&b, "peg.end", [3., 2., 17.]);
    let slope = "chamfer c { edges: edge_between(base.end, base.side(right)), distance: 6 }\n";
    // The plane x + z = 24 is nearest to the origin at x = z = 12; down it by 5 sqrt(2) is x = 17, z = 7.
    let hole = sketch(
        "s",
        "face(c.face(edge_between(base.end, base.side(right))))",
        "circle c { center: (0, -7.0710678), diameter: 2 }",
    );
    let b = built(&(base.clone() + slope + &hole + "cut h { profile: s, depth: 2 }\n"));
    close(b.report.volume, 12_000. - 18. * 30. - 2. * PI);
    assert_middle(&b, "h.start", [17. - 2f64.sqrt(), 0., 7. - 2f64.sqrt()]);

    let on =
        |face: &str| base.clone() + &sketch("s", &format!("face({face})"), "circle c { center: (0, 0), diameter: 2 }");
    fails(&on("base.side(nope)"), "E0401", "base.side(nope)");
    fails(&sketch("s", "face(base.end)", "circle c { center: (0, 0), diameter: 2 }"), "E0401", "base.end");
    let round =
        sketch("s0", "XY", "circle c { center: (0, 0), diameter: 9 }") + "extrude pin { profile: s0, distance: 9 }\n";
    fails(
        &(round + &sketch("s", "face(pin.side(c))", "circle c { center: (0, 0), diameter: 2 }")),
        "E0405",
        "pin.side(c)",
    );
}

#[test]
fn repeated_shapes_have_their_own_faces() {
    let pegs = sketch(
        "s",
        "XY",
        "repeat row { item rect a { center: (0, 1), size: (4, 2) } \n at: [(0, 0), (10, 0), (20, 5)] }
         repeat dots { item circle b { center: (0, 0), diameter: 2 } \n at: [(-10, 0), (-20, 0)] }",
    ) + "extrude peg { profile: s, distance: 5 }\n";
    let b = built(&pegs);
    close(b.report.volume, 3. * 40. + 2. * PI * 5.);
    assert_eq!((b.report.pieces, b.report.faces), (5, 3 * 6 + 2 * 3));
    assert_middle(&b, "peg.side(a[2].top)", [20., 7., 2.5]);
    assert_middle(&b, "peg.side(b[1])", [-20., 0., 2.5]);
    // Named in the text.
    let b = built(&(pegs + "fillet f { edges: edge_between(peg.side(a[1].left), peg.side(a[1].top)), radius: 1 }\n"));
    close(b.report.volume, 3. * 40. + 2. * PI * 5. - (1. - PI / 4.) * 5.);
    assert_middle(&b, "f.face(edge_between(peg.side(a[1].left), peg.side(a[1].top)))", [8.5, 1.5, 2.5]);
}
