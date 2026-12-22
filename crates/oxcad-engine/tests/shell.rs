//! `shell`: hollow a body, or one extrusion of it.

mod common;
use common::*;

/// 40 x 30 x 20 = 24 000.
fn bin(more: &str) -> String {
    block("bin", [0., 0., 40., 30.], 20., "") + more
}

const HOLLOW: &str = "shell h { open_faces: [bin.end], thickness: 2 }\n";

#[test]
fn an_open_box() {
    let b = built(&bin(HOLLOW));
    close(b.report.volume, 24_000. - 36. * 26. * 18.);
    assert_middle(&b, "bin.start", [20., 15., 0.]);
    assert_middle(&b, "bin.end", [20., 15., 20.]); // the rim
    assert_middle(&b, "bin.side(left)", [0., 15., 10.]);
    assert_middle(&b, "h.inside(bin.start)", [20., 15., 2.]);
    assert_middle(&b, "h.inside(bin.side(left))", [2., 15., 11.]);
    assert_eq!(b.face_names.len(), 11);
    let both = "shell h { open_faces: [bin.end, bin.side(right)], thickness: 2 }\n";
    close(built(&bin(both)).report.volume, 24_000. - 38. * 26. * 18.);
}

#[test]
fn what_is_built_on_a_shell_finds_its_faces() {
    // A post on the floor stopping at the rim, and a hole in the floor seen from inside.
    let post = rect("s", "XY", [10., 10., 15., 15.]) + "extrude post { profile: s, up_to: bin.end }\n";
    let hole = "hole drain { face: h.inside(bin.start), at: [(30, 15)], size: M3, fit: clearance, depth: through }\n";
    let b = built(&bin(&(HOLLOW.to_string() + &post + hole)));
    let shell = 24_000. - 36. * 26. * 18.;
    close(b.report.volume, shell + 25. * 18. - std::f64::consts::PI * 1.7 * 1.7 * 2.);
    assert_middle(&b, "post.end", [12.5, 12.5, 20.]);
    assert_middle(&b, "drain.bore[0]", [30., 15., 1.]);
    let round = "fillet r { edges: edge_between(h.inside(bin.start), h.inside(bin.side(left))), radius: 1 }\n";
    let b = built(&bin(&(HOLLOW.to_string() + round)));
    close(b.report.volume, shell + (1. - std::f64::consts::PI / 4.) * 26.);
}

#[test]
fn only_one_extrusion_of_a_body() {
    // The lid of the study: a lip under a plate, hollowed alone. Its own 2 mm floor stays against the plate.
    let lip = rect("s", "XY", [5., 5., 35., 25.]) + "extrude lip { profile: s, distance: 6, direction: reverse }\n";
    let hollow = "shell h { open_faces: [lip.start], thickness: 2, only_bodies_of: lip }\n";
    let b = built(&bin(&(lip.clone() + hollow)));
    close(b.report.volume, 24_000. + 30. * 20. * 6. - 26. * 16. * 4.);
    assert_middle(&b, "h.inside(lip.end)", [20., 15., -2.]);
    assert_middle(&b, "bin.end", [20., 15., 20.]);
    assert_middle(&b, "lip.start", [20., 15., -6.]);
    let unknown = "shell h { open_faces: [lip.start], thickness: 2, only_bodies_of: nope }\n";
    fails(&bin(&(lip + unknown)), "E0201", "nope");
}

#[test]
fn impossible_shells() {
    let with = |face: &str, t: &str| bin(&format!("shell h {{ open_faces: [{face}], thickness: {t} }}\n"));
    assert!(fails(&with("bin.end", "15"), "E0506", "15").contains("hint: the largest that fits is about "));
    fails(&with("bin.end", "100"), "E0506", "100");
    fails(&with("bin.end", "0"), "E0203", "0");
    fails(&with("bin.side(nope)", "2"), "E0401", "bin.side(nope)");
    fails(HOLLOW, "E0503", "shell h");
    let split = rect("s", "XY", [10., -1., 20., 31.]) + "cut c { profile: s, depth: through }\n";
    let text = bin(&(split + "shell h { open_faces: [bin.side(left)], thickness: 2 }\n"));
    fails(&text, "E0506", "shell h");
}
