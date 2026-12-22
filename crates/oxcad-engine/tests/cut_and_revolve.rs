//! `cut`, `revolve` and `up_to`.

mod common;
use common::*;
use std::f64::consts::PI;

/// 40 x 30 x 10 = 12 000, z from 0 to 10.
fn plate() -> String {
    block("plate", [0., 0., 40., 30.], 10., "")
}

fn slot(sides: [f64; 4], more: &str) -> String {
    plate() + &rect("s", "XY", sides) + &format!("cut slot {{ profile: s, {more} }}\n")
}

const SLOT: [f64; 4] = [10., 5., 20., 15.];

#[test]
fn cut_depths_and_directions() {
    let b = built(&slot(SLOT, "depth: 4, direction: reverse"));
    close(b.report.volume, 11_600.);
    assert_middle(&b, "slot.side(left)", [10., 10., 2.]);
    assert_middle(&b, "slot.end", [15., 10., 4.]); // the bottom of the pocket
    assert!(!has_face(&b, "slot.start"));
    close(built(&slot(SLOT, "depth: 6, direction: symmetric")).report.volume, 11_700.);
    let b = built(&slot(SLOT, "depth: through"));
    close(b.report.volume, 11_000.);
    assert_middle(&b, "slot.side(right)", [20., 10., 5.]);
    // Against the sketch normal there is nothing under the plate.
    let error = fails(&slot(SLOT, "depth: 4"), "E0502", "cut slot");
    assert!(error.contains("hint: ") && error.contains("direction: reverse"), "{error}");
    fails(&slot([100., 0., 110., 10.], "depth: through"), "E0502", "cut slot");
    fails(&slot([-1., -1., 41., 31.], "depth: through"), "E0501", "cut slot"); // nothing left
    fails(&slot(SLOT, "depth: 0"), "E0203", "0");
    // From XZ, whose normal is -Y: a cut goes towards +Y, where the plate is.
    let front = plate() + &rect("s", "XZ", [10., 2., 20., 6.]) + "cut slot { profile: s, depth: 5 }\n";
    let b = built(&front);
    close(b.report.volume, 12_000. - 10. * 4. * 5.);
    assert_middle(&b, "slot.start", [15., 5., 4.]);
}

#[test]
fn cut_goes_through_every_body_and_may_leave_pieces() {
    let far = block("far", [60., 0., 70., 30.], 10., "");
    let groove = rect("s", "XY", [-1., 10., 100., 20.]) + "cut groove { profile: s, depth: through }\n";
    let b = built(&(plate() + &far + &groove));
    close(b.report.volume, 10_000.);
    assert_eq!((b.report.bodies.len(), b.report.pieces), (2, 4));
    assert!(b.report.to_string().contains("warning: not a single piece yet"));
}

#[test]
fn through_next_stops_after_the_first_wall() {
    // A tube along X, walls of 2 mm, cut from the front.
    let tube = rect("o", "YZ", [0., 0., 30., 20.])
        + "extrude bar { profile: o, distance: 40 }\n"
        + &rect("i", "YZ", [2., 2., 28., 18.])
        + "cut bore { profile: i, depth: through }\n"
        + &rect("w", "XZ", [10., 5., 20., 15.]);
    let volume = 40. * (600. - 26. * 16.);
    close(built(&(tube.clone() + "cut window { profile: w, depth: through_next }")).report.volume, volume - 200.);
    close(built(&(tube.clone() + "cut window { profile: w, depth: through }")).report.volume, volume - 400.);
    let away = tube + "cut window { profile: w, depth: through_next, direction: reverse }";
    fails(&away, "E0502", "cut window");
}

#[test]
fn up_to_a_face() {
    let post = |face: &str, plane: &str| {
        block("wall", [0., 0., 5., 30.], 25., "")
            + &rect("s", plane, [10., 0., 20., 10.])
            + &format!("extrude post {{ profile: s, up_to: {face}, body: new }}\n")
    };
    let b = built(&post("wall.end", "XY"));
    assert_middle(&b, "post.end", [15., 5., 25.]);
    close(b.report.volume, 125. * 30. + 2500.);
    fails(&post("wall.start", "XY"), "E0406", "wall.start");
    fails(&post("wall.side(left)", "XY"), "E0406", "wall.side(left)");
    fails(&post("wall.side(nope)", "XY"), "E0401", "wall.side(nope)");
    // XZ looks to -Y: the back of the wall is behind the sketch.
    let b = built(&post("wall.side(top)", "XZ"));
    assert_middle(&b, "post.start", [15., 30., 5.]);
}

#[test]
fn revolution() {
    let ring = |more: &str| rect("s", "XZ", [10., 0., 20., 5.]) + &format!("revolve ring {{ profile: s, {more} }}\n");
    let full = PI * 300. * 5.;
    let b = built(&ring("axis: Z"));
    close(b.report.volume, full);
    assert_middle(&b, "ring.side(top)", [0., 0., 5.]);
    assert!(!has_face(&b, "ring.start"));
    let b = built(&ring("axis: Z, angle: 90"));
    close(b.report.volume, full / 4.);
    // Counter-clockwise around +Z: from +X to +Y.
    assert_middle(&b, "ring.start", [15., 0., 2.5]);
    assert_middle(&b, "ring.end", [0., 15., 2.5]);
    // Around X the same rectangle is a disc of radius 5.
    close(built(&ring("axis: X")).report.volume, PI * 25. * 10.);
    fails(&ring("axis: Y"), "E0508", "Y");
    fails(&ring("axis: Z, angle: 361"), "E0203", "361");
    fails(&ring("axis: Z, angle: 0"), "E0203", "0");
    let across = rect("s", "XZ", [-5., 0., 20., 5.]) + "revolve bad { profile: s, axis: Z }";
    assert!(fails(&across, "E0501", "revolve bad").contains("the profile crosses the axis"));
    // Merged like an extrusion: a pin standing on a plate.
    let pin = plate() + &rect("s", "XZ", [0., 8., 5., 25.]) + "revolve pin { profile: s, axis: Z }\n";
    let b = built(&pin);
    // A quarter of the pin is above the plate corner; the other three quarters hang beside it, down to z = 8.
    close(b.report.volume, 12_000. + PI * 25. * (17. - 2. / 4.));
    assert_eq!(b.report.pieces, 1);
}
