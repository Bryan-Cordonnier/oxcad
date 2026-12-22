//! Holes on flat faces.

mod common;
use common::*;
use std::f64::consts::PI;

fn hole(face: &str, at: &str, more: &str) -> String {
    format!("hole h {{ face: {face}, at: {at}, {more} }}\n")
}

/// 40 x 30 x 10 = 12 000, z from 0 to 10.
fn plate() -> String {
    block("plate", [0., 0., 40., 30.], 10., "")
}

fn disc(d: f64) -> f64 {
    PI * d * d / 4.
}

#[test]
fn diameters_of_the_tables() {
    for (size, fit, diameter) in [
        ("M2", "clearance", 2.4),
        ("M3", "clearance", 3.4),
        ("M4", "clearance", 4.5),
        ("M5", "clearance", 5.5),
        ("M6", "clearance", 6.6),
        ("M8", "clearance", 9.0),
        ("M3", "tap", 2.5),
        ("M8", "tap", 6.8),
        ("M3", "heat_insert", 4.0),
    ] {
        let b =
            built(&(plate() + &hole("plate.end", "[(20, 15)]", &format!("size: {size}, fit: {fit}, depth: through"))));
        close(b.report.volume, 12_000. - disc(diameter) * 10.);
    }
}

#[test]
fn blind_holes_and_their_floor() {
    let b = built(&(plate() + &hole("plate.end", "[(10, 5), (30, 25)]", "size: M5, fit: tap, depth: 6")));
    close(b.report.volume, 12_000. - 2. * disc(4.2) * 6.);
    // On an end, positions are those of the sketch.
    assert_middle(&b, "h.bore[0]", [10., 5., 7.]);
    assert_middle(&b, "h.floor[1]", [30., 25., 4.]);
    // Inserts have their own depth.
    let b = built(&(plate() + &hole("plate.start", "[(10, 5)]", "size: M3, fit: heat_insert")));
    close(b.report.volume, 12_000. - disc(4.) * 6.7);
    assert_middle(&b, "h.floor[0]", [10., 5., 6.7]);
    let error =
        fails(&(plate() + &hole("plate.end", "[(10, 5), (90, 5)]", "size: M5, fit: tap, depth: 6")), "E0502", "90, 5");
    assert!(error.contains("hole 2 removes no material"), "{error}");
    fails(&(plate() + &hole("plate.end", "[(10, 5)]", "size: M5, fit: tap, depth: 0")), "E0203", "0");
}

#[test]
fn holes_on_other_flat_faces() {
    let screw = "size: M4, fit: clearance, depth: 3";
    let removed = disc(4.5) * 3.;
    // A slanted face made by a chamfer: 10 x 10 off the edge along Y at x = 40, z = 10.
    let chamfer = "chamfer c { edges: edge_between(plate.end, plate.side(right)), distance: 8 }\n";
    let slanted = "c.face(edge_between(plate.side(right), plate.end))"; // either order
    // The point of the plane x + z = 42 nearest to the origin is x = z = 21, off the plate. The middle of the chamfer
    // is at x = 36, z = 6: 15 further on both axes, downwards.
    let b = built(&(plate() + chamfer + &hole(slanted, "[(15, -21.2)]", screw)));
    close(b.report.volume, 12_000. - 32. * 30. - removed);
    let error = plate() + chamfer + &hole(slanted, "[(15, 40)]", screw);
    fails(&error, "E0502", "15, 40");
    // The bottom of a pocket, in the axes of the sketch of the cut.
    let pocket =
        plate() + &rect("s", "XY", [5., 5., 25., 25.]) + "cut p { profile: s, depth: 5, direction: reverse }\n";
    let b = built(&(pocket + &hole("p.end", "[(15, 10)]", screw)));
    close(b.report.volume, 12_000. - 2_000. - removed);
    assert_middle(&b, "h.floor[0]", [15., 10., 8.]);
    // The flat top of a revolution: X and Y from the axis.
    let ring = rect("s", "XZ", [10., 0., 20., 5.]) + "revolve ring { profile: s, axis: Z }\n";
    let b = built(&(ring.clone() + &hole("ring.side(top)", "[(0, 15), (-15, 0)]", screw)));
    close(b.report.volume, PI * 1_500. - 2. * removed);
    assert_middle(&b, "h.floor[0]", [0., 15., 2.]);
    assert_middle(&b, "h.floor[1]", [-15., 0., 2.]);
    fails(&(ring + &hole("ring.side(right)", "[(0, 0)]", screw)), "E0405", "ring.side(right)");
}

#[test]
fn a_face_cut_in_two_still_takes_holes() {
    let groove = rect("s", "XY", [18., -1., 22., 31.]) + "cut g { profile: s, depth: 4, direction: reverse }\n";
    // The groove opens the bottom; `plate.start` is now two faces of the same plane.
    let b = built(&(plate() + &groove + &hole("plate.start", "[(5, 5), (35, 5)]", "size: M3, fit: tap, depth: 2")));
    close(b.report.volume, 12_000. - 4. * 30. * 4. - 2. * disc(2.5) * 2.);
}

#[test]
fn centers_and_countersinks() {
    let post = block("post", [10., 10., 30., 20.], 16., "");
    let b = built(&(plate() + &post + &hole("post.end", "centers_of(post.end)", "size: M3, fit: heat_insert")));
    assert_middle(&b, "h.floor[0]", [20., 15., 9.3]);
    let bad = plate() + &post + &hole("post.end", "centers_of(post.side(left))", "size: M3, fit: heat_insert");
    fails(&bad, "E0405", "post.side(left)");

    let flat_head = |at: &str| hole("plate.end", at, "size: M3, fit: clearance, depth: through, head: countersunk");
    let b = built(&(plate() + &flat_head("[(10, 5), (30, 25)]")));
    // Cone from d 6.72 to d 3.4 at 45 degrees, so 1.66 deep, around the hole.
    let (r, s, h) = (3.36, 1.7, 1.66);
    let cone = PI * h / 3. * (r * r + r * s + s * s) - PI * s * s * h;
    close(b.report.volume, 12_000. - 2. * (disc(3.4) * 10. + cone));
    let head = "h.face(edge_between(h.bore[1], plate.end))";
    assert_middle(&b, head, [30., 25., 10. - h / 2.]);
    // Too close to the edge of the plate for the head, not for the hole.
    fails(&(plate() + &flat_head("[(2, 15)]")), "E0505", "hole h");
}

/// The place of a click, in the numbers of `at`.
#[test]
fn hole_frames_are_the_axes_of_the_positions() {
    let text = block("b", [-20., -10., 20., 10.], 10., "");
    let whole = built(&text);
    for (face, frame) in whole.face_names.iter().zip(&whole.hole_frames) {
        let hole = format!("hole h {{ face: {face}, at: [(3, 1)], size: M3, fit: clearance, depth: 2 }}\n");
        let drilled = built(&(text.clone() + &hole));
        let expected = frame.unwrap().point(3., 1., -2.);
        assert_middle(&drilled, "h.floor[0]", expected);
    }
}
