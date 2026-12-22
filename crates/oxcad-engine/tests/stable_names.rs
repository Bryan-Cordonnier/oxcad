//! Stability battery: whatever changes before a feature, a name designates the same face, or the build fails.

mod common;
use common::*;

/// `early` and `middle` are features that the rest of the text does not mention.
fn text(l: f64, w: f64, h: f64, early: &str, middle: &str) -> String {
    let mut text = format!("params {{\n l = {l}\n w = {w}\n h = {h}\n}}\n");
    text += &(rect("s1", "XY", ["0", "0", "l", "w"]) + "extrude base { profile: s1, distance: h }\n" + early);
    text += &(rect("s2", "XY", ["5", "5", "15", "15"]) + "extrude post { profile: s2, distance: h + 10 }\n");
    text += &rect("s3", "XY", ["l / 2", "5", "l / 2 + 8", "w - 5"]);
    text += "cut pocket { profile: s3, depth: h / 2, direction: reverse }\n";
    text += middle;
    text += "hole pin { face: base.side(left), at: [(0, 0)], size: M3, fit: clearance, depth: 4 }\n";
    text += &(rect("s4", "XZ", ["0", "h - 2", "4", "h + 6"]) + "revolve knob { profile: s4, axis: Z }\n");
    text += "chamfer soft { edges: edge_between(post.end, post.side(left)), distance: 1 }\n";
    text += &rect("s5", "XY", ["-10", "w - 10", "3", "w - 5"]);
    text += "extrude tab { profile: s5, distance: 3, body: new }\n";
    text += "combine all { op: union, target: base, tools: [tab] }\n";
    text += "fillet root { edges: edge_between(tab.end, base.side(left)), radius: 1 }\n";
    text
}

const EARLY: [&str; 4] = [
    "",
    "hole first { face: base.end, at: [(l - 8, w - 8)], size: M4, fit: clearance, depth: through }\n",
    "chamfer first { edges: edge_between(base.start, base.side(top)), distance: 1 }\n",
    "sketch s0 { \n plane: XY \n path { \n start (l, w - 10) \n line a to (l + 5, w - 10) \n line b to (l + 5, w) \n \
     line c to (l, w) \n line d close \n } \n }\n extrude first { profile: s0, distance: h }\n",
];
const MIDDLE: [&str; 3] = [
    "",
    "fillet corner { edges: edge_between(base.side(bottom), base.side(right)), radius: 3 }\n",
    "shell thin { open_faces: [post.end], thickness: 2, only_bodies_of: post }\n",
];

#[test]
fn names_follow_their_face() {
    let sizes = [
        (60., 40., 20.),
        (48., 40., 20.),
        (72., 40., 20.),
        (60., 32., 20.),
        (60., 48., 20.),
        (60., 40., 16.),
        (60., 40., 24.),
    ];
    for (l, w, h) in sizes {
        for early in EARLY {
            for middle in MIDDLE {
                let b = built(&text(l, w, h, early, middle));
                assert_eq!(b.report.pieces, 1);
                assert!(!b.face_names.iter().any(|n| n.to_string().ends_with("unnamed")), "{early}{middle}");
                for (name, at) in [
                    ("base.start", [l / 2., w / 2., 0.]),
                    ("post.side(right)", [15., 10., h + 5.]),
                    ("pocket.end", [l / 2. + 4., w / 2., h / 2.]),
                    ("pocket.side(left)", [l / 2., w / 2., h / 4.]),
                    ("pin.bore[0]", [2., w / 2., h / 2.]),
                    ("pin.floor[0]", [4., w / 2., h / 2.]),
                    ("knob.side(top)", [0., 0., h + 6.]),
                    ("soft.face(edge_between(post.end, post.side(left)))", [5.5, 10., h + 9.5]),
                    ("tab.side(left)", [-10., w - 7.5, 1.5]),
                    ("root.face(edge_between(base.side(left), tab.end))", [-0.5, w - 7.5, 3.5]),
                ] {
                    // The early chamfer trims this face.
                    if name == "base.start" && early.starts_with("chamfer") {
                        continue;
                    }
                    assert_middle(&b, name, at);
                }
            }
        }
    }
}

#[test]
fn a_name_never_moves_to_another_face() {
    let base = block("base", [0., 0., 40., 30.], 10., "");
    let chamfer = "chamfer c { edges: edge_between(base.end, base.side(left)), distance: 1 }\n";
    let between = "edge_between(base.end, base.side(left))";
    built(&(base.clone() + chamfer));
    // The face is gone: cut away entirely.
    let gone = rect("s", "XY", [-1., -1., 5., 31.]) + "cut away { profile: s, depth: through }\n";
    fails(&(base.clone() + &gone + chamfer), "E0401", between);
    // The face is in two parts.
    let split = rect("s", "XY", [-1., 10., 5., 20.]) + "cut notch { profile: s, depth: through }\n";
    let error = fails(&(base.clone() + &split + chamfer), "E0402", between);
    assert!(error.contains("`base.side(left)` was split into 2 faces"), "{error}");
    // The feature that made it is gone.
    let error = fails(
        &(base + "chamfer c { edges: edge_between(old.end, base.end), distance: 1 }"),
        "E0401",
        "edge_between(old.end, base.end)",
    );
    assert!(error.contains("no face comes from `old`"), "{error}");
}
