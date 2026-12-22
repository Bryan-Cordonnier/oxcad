//! The examples of the study, with the sketches that the language cannot write yet made by hand: everything else is
//! the text of `examples/`.

use super::*;
use std::f64::consts::{PI, TAU};

/// Stands for a sketch entry that [`rebuild`] gets from the test instead.
const DUMMY: &str = "path { \n start (0, 0) \n line a to (1, 0) \n line b to (0, 1) \n line c close \n }";

const BOX: &str = include_str!("../../../../examples/box.part");
const LID: &str = include_str!("../../../../examples/lid.part");
const SPOOL: &str = include_str!("../../../../examples/spool_holder.part");

fn replace(text: &str, changes: &[(&str, &str)]) -> String {
    changes.iter().fold(text.to_string(), |text, (from, to)| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text.replace(from, to)
    })
}

fn build_with(text: &str, contours: impl Fn(&str, &Values) -> Vec<Profile>) -> Result<Build, String> {
    let read = |file: &str| if file == "box.part" { Ok(box_text(BOX)) } else { Err("no such file".to_string()) };
    let part = oxcad_lang::load_with(text, &read).unwrap_or_else(|e| panic!("{e:#?}"));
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
    assert!(
        error.contains("error E0412 at x.part:") && error.contains("`axle` and body `plate` touch only"),
        "{error}"
    );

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

/// From one mark to the end of the block it opens, which has no block inside.
fn entry(text: &str, mark: &str) -> String {
    let rest = &text[text.find(mark).unwrap()..];
    rest[..=rest.find('}').unwrap()].to_string()
}

fn box_text(text: &str) -> String {
    let grid = &text[text.find("repeat grid {").unwrap()..];
    let grid = &grid[..grid.find("]\n        }").unwrap() + "]\n        }".len()];
    replace(
        text,
        &[
            (&entry(text, "rect r {"), DUMMY),
            (grid, DUMMY),
            (&entry(text, "rect u {"), DUMMY),
            ("offset(XY, floor_t)", "XY"),
            ("face(shell_block.side(r.bottom))", "XZ"),
        ],
    )
}

const SIGNS: [[f64; 2]; 4] = [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]];

fn build_box(text: &str) -> Result<Build, String> {
    build_with(&box_text(text), |sketch, values| {
        let v = |name| value(values, name);
        let (l, w) = (v("inner_l"), v("inner_w"));
        let floor = Frame { origin: [0., 0., v("floor_t")], ..Plane::XY.into() };
        match sketch {
            "outline" => {
                let size = [l + 2. * v("wall"), w + 2. * v("wall")];
                vec![rounded_rect(Plane::XY.into(), "r", [0., 0.], size, v("corner_r"))]
            }
            "boss_spots" => (0..4)
                .map(|i| {
                    let at = [SIGNS[i][0] * (l / 2. - 4.), SIGNS[i][1] * (w / 2. - 4.)];
                    circle(floor, &format!("s[{i}]"), at, v("boss_d"))
                })
                .collect(),
            _ => {
                // On the front wall, heights from the bottom of the box.
                let front = Frame { origin: [0., -w / 2. - v("wall"), 0.], ..Plane::XZ.into() };
                vec![rounded_rect(front, "u", [0., v("inner_h") / 2.], [12., 7.], 1.)]
            }
        }
    })
}

/// Middle of the bounding box of the single face with this name.
fn middle(b: &Build, name: &str) -> [f64; 3] {
    let faces: Vec<_> = (0..b.face_names.len()).filter(|f| b.face_names[*f].to_string() == name).collect();
    let [face] = faces[..] else { panic!("{} faces are named {name}", faces.len()) };
    let triangles = (0..b.mesh.triangles.len()).filter(|t| b.mesh.triangle_faces[*t] as usize == face);
    let points: Vec<_> = triangles.flat_map(|t| b.mesh.triangles[t]).map(|p| b.mesh.positions[p as usize]).collect();
    [0, 1, 2].map(|i| {
        let values = points.iter().map(|p| f64::from(p[i]));
        (values.clone().fold(f64::MAX, f64::min) + values.fold(f64::MIN, f64::max)) / 2.
    })
}

#[test]
fn example_2_box_keeps_its_volume_and_names_when_it_changes() {
    for (l, w, h, wall, early) in [
        (80., 50., 30., 2., ""),
        (96., 50., 30., 2., ""),
        (64., 60., 30., 2., ""),
        (80., 40., 24., 2.4, ""),
        (80., 50., 36., 1.6, ""),
        // A hole through the block before it is hollowed.
        (
            80.,
            50.,
            30.,
            2.,
            "hole early { face: shell_block.end, at: [(0, 0)], size: M4, fit: clearance, depth: through }\n",
        ),
    ] {
        let text = replace(
            BOX,
            &[
                ("inner_l = 80", &format!("inner_l = {l}")),
                ("inner_w = 50", &format!("inner_w = {w}")),
                ("inner_h = 30", &format!("inner_h = {h}")),
                ("    wall = 2\n", &format!("    wall = {wall}\n")),
                ("    // Corner bosses", &format!("{early}    // Corner bosses")),
            ],
        );
        let b = build_box(&text).unwrap();
        let cup = rounded_area([l + 2. * wall, w + 2. * wall], 4.) * (h + 2.)
            - rounded_area([l, w], 4. - wall) * (h + 2. - wall);
        let bosses = 4. * PI * (3.5 * 3.5 * h - 2. * 2. * 6.);
        // The bosses start at `floor_t`, the shell leaves a floor of `wall`: they may go into it, or hang above.
        if wall == 2. {
            let hole = if early.is_empty() { 0. } else { PI * 2.25 * 2.25 * 2. };
            close(b.report.volume, cup + bosses - rounded_area([12., 7.], 1.) * wall - hole, 1e-6);
        }
        assert_eq!(b.report.pieces, if wall < 2. { 5 } else { 1 });
        assert!(!b.face_names.iter().any(|n| n.role == FaceRole::Unnamed));
        for (name, at) in [
            ("shell_block.start", [0., 0., 0.]),
            ("shell_block.side(r.left)", [-l / 2. - wall, 0., (h + 2.) / 2.]),
            ("hollow.inside(shell_block.side(r.right))", [l / 2., 0., (h + 2. + wall) / 2.]),
            ("bosses.side(s[3])", [l / 2. - 4., w / 2. - 4., 0.]),
            ("inserts.floor[1]", [l / 2. - 4., -(w / 2. - 4.), h + 2. - 6.]),
            ("usb_port.side(u.top)", [0., -(w + wall) / 2., h / 2. + 3.5]),
        ] {
            let found = middle(&b, name);
            let axes = if name.starts_with("bosses") { 2 } else { 3 };
            assert!((0..axes).all(|i| (found[i] - at[i]).abs() < 0.01), "{name}: {found:?} instead of {at:?}");
        }
    }
}

#[test]
fn example_2_lid() {
    let text = replace(
        LID,
        &[
            (&entry(LID, "rect p {"), DUMMY),
            (&entry(LID, "rect l {"), DUMMY),
            ("face(top.start)", "XY"),
            (
                "box.insert_positions ",
                "[(4 - box.inner_l / 2, 4 - box.inner_w / 2), (box.inner_l / 2 - 4, 4 - box.inner_w / 2),
                  (4 - box.inner_l / 2, box.inner_w / 2 - 4), (box.inner_l / 2 - 4, box.inner_w / 2 - 4)] ",
            ),
        ],
    );
    // Under the plate, looking down.
    let below = Frame { origin: [0.; 3], x: [1., 0., 0.], y: [0., -1., 0.], normal: [0., 0., -1.] };
    let b = build_with(&text, |sketch, values| match sketch {
        "plate" => vec![rounded_rect(Plane::XY.into(), "p", [0., 0.], [84., 54.], value(values, "box.corner_r"))],
        _ => vec![rounded_rect(below, "l", [0., 0.], [79.6, 49.6], 2.)],
    })
    .unwrap();
    let lip = rounded_area([79.6, 49.6], 2.) * 3. - rounded_area([77.2, 47.2], 0.8) * 1.8;
    // Each screw goes through the plate and the floor of the lip, with a 45 degree cone from d 6.72 to 3.4.
    let (r, s, h) = (3.36, 1.7, 1.66);
    let screw = PI * s * s * 3.7 + PI * h / 3. * (r * r + r * s + s * s) - PI * s * s * h;
    close(b.report.volume, rounded_area([84., 54.], 4.) * 2.5 + lip - 4. * screw, 1e-6);
    assert_eq!((b.report.bodies.len(), b.report.pieces), (1, 1));
    let bore = middle(&b, "screws.bore[3]");
    assert!((bore[0] - 36.).abs() < 0.01 && (bore[1] - 21.).abs() < 0.01, "{bore:?}");
}
