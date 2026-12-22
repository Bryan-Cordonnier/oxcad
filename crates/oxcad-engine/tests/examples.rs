//! Examples 2 and 3 of the study, built from the files of `examples/`. Example 1 is in `bracket.rs`.

mod common;
use common::{assert_middle, has_face};
use oxcad_engine::{Build, build};
use oxcad_lang::load_with;
use oxcad_model::FaceRole;
use std::f64::consts::PI;

const BOX: &str = include_str!("../../../examples/box.part");
const LID: &str = include_str!("../../../examples/lid.part");
const SPOOL: &str = include_str!("../../../examples/spool_holder.part");

fn replace(text: &str, changes: &[(&str, &str)]) -> String {
    changes.iter().fold(text.to_string(), |text, (from, to)| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text.replace(from, to)
    })
}

/// `boxed` is the text of box.part.
fn build_beside(text: &str, boxed: &str) -> Result<Build, String> {
    let read = |file: &str| if file == "box.part" { Ok(boxed.to_string()) } else { Err("no such file".to_string()) };
    let part = load_with(text, &read).unwrap_or_else(|e| panic!("{e:#?}"));
    build(&part).map_err(|e| e.render("x.part", text))
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6 * expected.abs(), "{actual} instead of {expected}");
}

fn rounded_area(l: f64, w: f64, r: f64) -> f64 {
    l * w - (4. - PI) * r * r
}

fn spool(sink: f64, radius: &str) -> Result<Build, String> {
    let changes = [("sink = 1 ", &*format!("sink = {sink} ")), ("root_r = 3 ", &*format!("root_r = {radius} "))];
    build_beside(&replace(SPOOL, &changes), "")
}

/// Everything but the fillet, by hand.
fn spool_volume(sink: f64) -> f64 {
    let (r, d) = (15f64, 15. - sink);
    let segment = r * r * (d / r).acos() - d * (r * r - d * d).sqrt();
    rounded_area(90., 60., 8.) * 5. + PI * r * r * 70. - segment * 60.
}

#[test]
fn spool_holder() {
    let b = spool(1., "3").unwrap();
    assert_eq!((b.report.bodies.clone(), b.report.pieces), (vec!["plate".to_string()], 1));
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
fn spool_holder_refuses_a_line_contact() {
    let error = spool(0., "3").err().unwrap();
    assert!(
        error.contains("error E0412 at x.part:") && error.contains("`axle` and body `plate` touch only"),
        "{error}"
    );
}

/// The fillet also goes around the axle on both ends of the plate. There, 2 + 3 mm down is exactly its bottom edge: a
/// fillet of 3 mm would end on a line without any width. It is the shape that has no room, not the kernel that fails.
#[test]
fn a_fillet_too_large_tells_the_largest_one() {
    let error = spool(2., "3").err().unwrap();
    assert!(error.contains("error E0505 at x.part:"), "{error}");
    let fits = error.split("fits is about ").nth(1).unwrap_or_else(|| panic!("{error}")).split(' ').next().unwrap();
    let radius: f64 = fits.parse().unwrap();
    assert!((2.9..3.).contains(&radius), "{error}");
    let b = spool(2., fits).unwrap();
    assert!(b.report.volume > spool_volume(2.));
}

#[test]
fn box_keeps_its_volume_and_names_when_it_changes() {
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
        let b = build_beside(&text, "").unwrap();
        let cup =
            rounded_area(l + 2. * wall, w + 2. * wall, 4.) * (h + 2.) - rounded_area(l, w, 4. - wall) * (h + 2. - wall);
        let bosses = 4. * PI * (3.5 * 3.5 * h - 2. * 2. * 6.7);
        // The bosses start at `floor_t`, the shell leaves a floor of `wall`: they may go into it, or hang above.
        if wall == 2. {
            let hole = if early.is_empty() { 0. } else { PI * 2.25 * 2.25 * 2. };
            close(b.report.volume, cup + bosses - rounded_area(12., 7., 1.) * wall - hole);
        }
        assert_eq!(b.report.pieces, if wall < 2. { 5 } else { 1 });
        assert!(!b.face_names.iter().any(|n| n.role == FaceRole::Unnamed));
        for (name, at) in [
            ("shell_block.start", [0., 0., 0.]),
            ("shell_block.side(r.left)", [-l / 2. - wall, 0., (h + 2.) / 2.]),
            ("hollow.inside(shell_block.side(r.right))", [l / 2., 0., (h + 2. + wall) / 2.]),
            ("inserts.floor[1]", [l / 2. - 4., -(w / 2. - 4.), h + 2. - 6.7]),
            ("usb_port.side(u.top)", [0., -(w + wall) / 2., h / 2. + 3.5]),
        ] {
            assert_middle(&b, name, at);
        }
        assert!((0..4).all(|i| has_face(&b, &format!("bosses.side(s[{i}])"))));
    }
}

#[test]
fn lid_on_its_box() {
    for (boxed, l, w) in [(BOX.to_string(), 80., 50.), (BOX.replace("inner_l = 80", "inner_l = 100"), 100., 50.)] {
        let b = build_beside(LID, &boxed).unwrap();
        let lip = rounded_area(l - 0.4, w - 0.4, 2.) * 3. - rounded_area(l - 2.8, w - 2.8, 0.8) * 1.8;
        // Each screw goes through the plate and the floor of the lip, with a 45 degree cone from d 6.72 to 3.4.
        let (r, s, h) = (3.36, 1.7, 1.66);
        let screw = PI * s * s * 3.7 + PI * h / 3. * (r * r + r * s + s * s) - PI * s * s * h;
        close(b.report.volume, rounded_area(l + 4., w + 4., 4.) * 2.5 + lip - 4. * screw);
        assert_eq!((b.report.bodies.len(), b.report.pieces), (1, 1));
        // Above the inserts of the box, in the same order. Under the cone, 3.7 - 1.66 mm are left.
        for (i, [x, y]) in [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]].into_iter().enumerate() {
            let z = (-1.2 + 2.5 - 1.66) / 2.;
            assert_middle(&b, &format!("screws.bore[{i}]"), [x * (l / 2. - 4.), y * (w / 2. - 4.), z]);
        }
    }
}

/// Every face that a click can choose has a name that the text reads back as the same face. The small patches where
/// fillets meet have none: see CONTRACTS.md.
#[test]
fn names_of_faces_can_be_written() {
    for text in [BOX, LID, SPOOL, include_str!("../../../examples/equerre.part")] {
        let end = text.rfind('}').unwrap();
        let names = build_beside(text, BOX).unwrap().face_names;
        for name in names.into_iter().filter(|n| n.role != FaceRole::Unnamed) {
            let text = format!("{}shell z {{ open_faces: [{name}], thickness: 1 }}\n}}\n", &text[..end]);
            let read = |_: &str| Ok(BOX.to_string());
            let part = load_with(&text, &read).unwrap_or_else(|e| panic!("{name}: {e:#?}"));
            let oxcad_model::FeatureKind::Shell(shell) = &part.features.last().unwrap().kind else { panic!() };
            assert_eq!(shell.open_faces[0].name, name);
        }
    }
}
