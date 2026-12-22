use oxcad_lang::{load, parse};
use oxcad_model::*;

/// Both ways to write a sketch, in the same one.
const MIXED: &str = r#"part "Plate" {
    params { w = 40, r = 5 }
    sketch s {
        plane: XY
        path {
            start (0, 0)
            line a to (w, 0)
            arc b to (w, 2 * r) center (w, r) ccw   // half a turn
            line c to (0, 2 * r)
            arc d close center (0, r) ccw
        }
        circle bore { center: (w, r), diameter: 3 }
        // Drawn with the mouse
        point p near (3, 4.5)
        point o at (0, 0)
        point q near (-3, 30)
        construction line axis from o to q
        arc e from p to q center o cw
        circle f center p radius near (r / 2)
        constrain {
            up: vertical(axis)
            touch: tangent(f, a)
            far: distance(p, b.center, w - 2)
            same: coincident(q, d)
        }
    }
}
"#;

fn sketch(text: &str) -> Sketch {
    let part = load(text).unwrap_or_else(|e| panic!("{e:#?}"));
    let FeatureKind::Sketch(sketch) = part.features[0].kind.clone() else { panic!() };
    sketch
}

#[test]
fn both_writings_are_read() {
    let s = sketch(MIXED);
    let points: Vec<_> = s.points.iter().map(|p| (p.name.as_str(), p.fixed)).collect();
    let expected = [
        ("p", false),
        ("o", true),
        ("q", false),
        ("a.start", true),
        ("a.end", true),
        ("b.end", true),
        ("b.center", true),
        ("c.end", true),
        ("d.center", true),
        ("bore.center", true),
    ];
    assert_eq!(points, expected);
    let curves: Vec<_> = s.curves.iter().map(|c| (c.name.as_str(), c.construction)).collect();
    let names = ["a", "b", "c", "d", "bore", "axis", "e", "f"];
    assert_eq!(curves, names.map(|n| (n, n == "axis")));
    assert_eq!(s.curves[1].kind, SketchCurveKind::Arc { start: 4, end: 5, center: 6, ccw: true });
    assert_eq!(s.curves[3].kind, SketchCurveKind::Arc { start: 7, end: 3, center: 8, ccw: true });
    assert_eq!(s.curves[6].kind, SketchCurveKind::Arc { start: 0, end: 2, center: 1, ccw: false });
    let names: Vec<_> = s.constraints.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["up", "touch", "far", "same"]);
    assert_eq!(s.constraints[1].kind, ConstraintKind::Tangent { a: 7, b: 0 });
    assert!(matches!(s.constraints[2].kind, ConstraintKind::Distance { a: 0, b: 6, .. }));
    assert_eq!(s.constraints[3].kind, ConstraintKind::OnCurve { point: 2, curve: 3 });
    assert_eq!(&MIXED[s.constraints[2].span.clone()], "far: distance(p, b.center, w - 2)");
}

#[test]
fn every_constraint_is_read() {
    let calls = [
        "coincident(p, q)",
        "coincident(k, p)",
        "horizontal(l)",
        "vertical(l)",
        "parallel(l, m)",
        "perpendicular(l, m)",
        "equal(l, m)",
        "equal(k, g)",
        "tangent(l, k)",
        "tangent(g, l)",
        "tangent(k, g)",
        "concentric(k, g)",
        "midpoint(p, l)",
        "symmetric(p, q, m)",
        "distance(p, l.end, 4)",
        "distance(p, m, 4)",
        "length(l, 4)",
        "radius(g, 4)",
        "diameter(k, 4)",
        "angle(l, m, 30)",
    ];
    let lines: String = calls.iter().enumerate().map(|(i, c)| format!("n{i}: {c}\n")).collect();
    let text = format!(
        "part \"x\" {{ sketch s {{ plane: XY
        constrain {{ {lines} }}
        point p near (0, 0)\n point q near (9, 0)\n point o near (5, 5)
        line l from p to q\n line m from q to o\n circle k center o radius near 2\n arc g from p to q center o ccw }} }}"
    );
    assert_eq!(sketch(&text).constraints.len(), calls.len());
}

#[test]
fn text_is_kept_to_the_byte_even_damaged() {
    for text in [MIXED.to_string(), MIXED.replace('\n', "\r\n")] {
        let parsed = parse(&text);
        assert_eq!((parsed.root.to_string(), parsed.errors), (text, vec![]));
    }
    for i in (0..MIXED.len()).step_by(3).filter(|i| MIXED.is_char_boundary(*i)) {
        for damaged in [MIXED[..i].to_string(), format!("{}{}", &MIXED[..i], &MIXED[(i + 7).min(MIXED.len())..])] {
            assert_eq!(parse(&damaged).root.to_string(), damaged);
            if let Err(errors) = load(&damaged) {
                assert!(!errors.is_empty(), "failure without a message: {damaged}");
            }
        }
    }
}

#[test]
fn mistakes_have_a_position() {
    for (from, to, expected) in [
        ("tangent(f, a)", "tangent(axis, a)", "E0105 at x.part:22:20: expected tangent(curve, curve), with at least"),
        ("tangent(f, a)", "tangent(f, z)", "E0201 at x.part:22:31: there is no point or curve `z`"),
        ("b.center", "a.center", "E0201 at x.part:23:30: there is no point or curve `a.center`"),
        ("vertical(axis)", "upright(axis)", "E0104 at x.part:21:13: unknown constraint `upright`"),
        ("vertical(axis)", "axis", "E0104 at x.part:21:13: expected `name: constraint(...)`"),
        ("distance(p, b.center, w - 2)", "distance(p, b.center)", "E0105 at x.part:23:18: expected distance("),
        ("from o to q", "from o to k", "E0201 at x.part:17:9: there is no point `k`"),
        ("from o to q", "from o", "E0104 at x.part:17:9: expected `line name from point to point`"),
        ("point q", "point a", "E0106 at x.part:7:13: line `a` is defined twice"),
        ("up: ", "far: ", "E0106 at x.part:23:13: constraint `far` is defined twice"),
        ("circle bore {", "circle a {", "E0106 at x.part:12:9: circle `a` is defined twice"),
        ("center (w, r) ccw", "center (w, r)", "E0104 at x.part:8:13: expected `start (x, y)` first"),
        ("line c to (0, 2 * r)", "line c close", "E0301 at x.part:10:13: `close` must be on the last line"),
        ("diameter: 3", "radius: 3", "E0104 at x.part:12:9: `circle` needs a field `diameter`"),
        ("diameter: 3", "diameter: 3, depth: 2", "E0104 at x.part:12:52: unknown field in `circle`: `depth`"),
    ] {
        let text = MIXED.replacen(from, to, 1);
        assert_ne!(text, MIXED);
        let errors: Vec<_> = load(&text).unwrap_err().iter().map(|e| e.render("x.part", &text)).collect();
        assert!(errors.iter().any(|e| e.contains(expected)), "missing {expected} in {errors:#?}");
    }
}

#[test]
fn mistakes_in_rect_repeat_and_planes() {
    const TEXT: &str = "part \"x\" { sketch s {
        plane: offset(face(base.end), 2)
        rect r { center: (0, 0), size: (4, 2), corner_radius: 1 }
        repeat grid {
            item circle c { center: (0, 0), diameter: 1 }
            at: [(5, 0), (9, 0)]
        }
    } }";
    let s = sketch(TEXT);
    assert!(matches!(&s.plane, SketchPlane::Offset(on, _) if matches!(**on, SketchPlane::Face(_))));
    assert_eq!((s.rects.len(), s.curves.len(), s.curves[1].name.as_str()), (1, 2, "c[1]"));
    for (from, to, expected) in [
        ("offset(face(base.end), 2)", "offset(XY)", "E0105 at x.part:2:16: expected the plane `XY`"),
        ("offset(face(base.end), 2)", "base.end", "E0105 at x.part:2:16: expected the plane `XY`"),
        ("size: (4, 2)", "size: 4", "E0105 at x.part:3:40: expected a point `(x, y)`"),
        ("corner_radius", "radius", "E0104 at x.part:3:48: unknown field in `rect`: `radius`"),
        ("item circle c", "circle c", "E0104 at x.part:4:9: `repeat` needs one `item circle name"),
        ("diameter: 1", "diameter: 1, depth: 3", "E0104 at x.part:5:58: unknown field in `circle`: `depth`"),
        ("at: [(5, 0), (9, 0)]", "", "E0104 at x.part:4:9: `repeat` needs a field `at`"),
        ("at: [(5, 0), (9, 0)]", "at: []", "E0105 at x.part:6:17: expected a list"),
        ("repeat grid", "rect r { center: (9, 9), size: (1, 1) }\n repeat grid", "E0106 at x.part:4:9: rect `r`"),
        ("repeat grid", "constrain { k: distance(r.top, r.left, 3) }\n repeat grid", "E0103 at x.part:4:33: `r.top`"),
    ] {
        let text = TEXT.replacen(from, to, 1);
        assert_ne!(text, TEXT);
        let errors: Vec<_> = load(&text).unwrap_err().iter().map(|e| e.render("x.part", &text)).collect();
        assert_eq!(errors.iter().filter(|e| e.contains(expected)).count(), 1, "{expected} once in {errors:#?}");
    }
}
