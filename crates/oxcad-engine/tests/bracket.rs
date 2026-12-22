use oxcad_engine::{Build, build};
use oxcad_lang::{load, set_value};
use oxcad_model::Diagnostic;
use std::f64::consts::PI;

const BRACKET: &str = include_str!("../../../examples/equerre.part");

fn rebuild(text: &str) -> Result<Build, Diagnostic> {
    build(&load(text).unwrap())
}

fn fails(text: &str) -> String {
    let error = rebuild(text).err().expect("the build should fail");
    error.render("equerre.part", text)
}

/// Volume of the bracket worked out by hand: thickness 4, width 30, inner radius 6, outer 10, 0.6 chamfers.
fn volume_by_hand(leg: f64) -> f64 {
    let (t, w, r, d, c) = (4., 30., 6., 5.5, 0.6);
    let quarter = 1. - PI / 4.; // what a unit fillet adds to, or removes from, a square corner
    let area = t * (2. * leg - t) + quarter * (r * r - (r + t) * (r + t));
    let perimeter = 4. * leg - (2. - PI / 2.) * (r + (r + t));
    // Integral of perimeter * s - 4 s^2 over the chamfer height: the 4 sharp corners of the profile overlap,
    // the convex and the concave arc cancel out.
    let chamfer = perimeter * c * c / 2. - 4. * c * c * c / 3.;
    area * w - 4. * PI * (d / 2.) * (d / 2.) * t - 2. * chamfer
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() < tolerance * expected, "{actual} instead of {expected}");
}

#[test]
fn volume_size_and_mesh() {
    let b = rebuild(BRACKET).unwrap();
    close(volume_by_hand(50.), 10_658.9, 1e-5);
    close(b.report.volume, volume_by_hand(50.), 1e-6);
    let [low, high] = b.report.bounds;
    for (actual, expected) in low.iter().chain(&high).zip([0., -15., 0., 50., 15., 50.]) {
        assert!((actual - expected).abs() < 1e-3, "{low:?} {high:?}");
    }
    assert!(b.mesh.is_watertight());
    close(b.mesh.volume(), b.report.volume, 1e-3);
}

#[test]
fn every_face_has_its_stable_name() {
    let b = rebuild(BRACKET).unwrap();
    let mut names: Vec<_> = b.face_names.iter().map(|n| n.to_string()).collect();
    names.sort();
    assert_eq!(names.len(), 30, "{names:#?}");
    for expected in [
        "base.start",
        "base.end",
        "base.side(a)",
        "base.side(f)",
        "inner_round.face(edge_between(base.side(c), base.side(d)))",
        "leg_holes.bore[0]",
        "leg_holes.bore[1]",
        "wall_holes.bore[1]",
    ] {
        assert_eq!(names.iter().filter(|n| *n == expected).count(), 1, "{expected} in {names:#?}");
    }
    assert!(!names.iter().any(|n| n.ends_with("unnamed")), "{names:#?}");
    assert_eq!(names.iter().filter(|n| n.starts_with("soft_edges.")).count(), 16);
}

/// The names must be on the right faces, not only exist.
#[test]
fn named_faces_are_where_they_should_be() {
    for leg in [50., 70.] {
        let b = rebuild(&set_value(BRACKET, "params", "leg", &leg.to_string()).unwrap()).unwrap();
        // Middle of the bounding box of a face.
        let middle = |name: &str| {
            let face = b.face_names.iter().position(|n| n.to_string() == name).unwrap() as u32;
            let points: Vec<_> = (0..b.mesh.triangles.len())
                .filter(|t| b.mesh.triangle_faces[*t] == face)
                .flat_map(|t| b.mesh.triangles[t])
                .map(|p| b.mesh.positions[p as usize])
                .collect();
            [0, 1, 2].map(|i| {
                let values = points.iter().map(|p| p[i]);
                (values.clone().fold(f32::MAX, f32::min) + values.fold(f32::MIN, f32::max)) / 2.
            })
        };
        let hole = 4. + (leg - 4.) / 2.;
        for (name, expected) in [
            ("base.start", [None, Some(15.), None]),
            ("base.end", [None, Some(-15.), None]),
            ("base.side(a)", [None, Some(0.), Some(0.)]),
            ("base.side(b)", [Some(leg), Some(0.), Some(2.)]),
            ("base.side(f)", [Some(0.), Some(0.), None]),
            // The sketch normal of XZ is -Y: v = -8 is at y = 8.
            ("leg_holes.bore[0]", [Some(hole), Some(8.), Some(2.)]),
            ("leg_holes.bore[1]", [Some(hole), Some(-8.), Some(2.)]),
            ("wall_holes.bore[0]", [Some(2.), Some(8.), Some(hole)]),
        ] {
            let actual = middle(name);
            for (a, e) in actual.iter().zip(expected) {
                assert!(e.is_none_or(|e| (*a as f64 - e).abs() < 0.02), "{name}: {actual:?} instead of {expected:?}");
            }
        }
    }
}

#[test]
fn changed_dimension_rebuilds() {
    let text = set_value(BRACKET, "params", "leg", "70").unwrap();
    let b = rebuild(&text).unwrap();
    close(b.report.volume, volume_by_hand(70.), 1e-6);
    assert!((b.report.bounds[1][0] - 70.).abs() < 1e-3);
    assert!(b.mesh.is_watertight());
}

#[test]
fn radius_too_large_is_a_clear_error() {
    let text = set_value(BRACKET, "inner_round", "radius", "60").unwrap();
    let error = fails(&text);
    assert!(error.starts_with("error E0505 at equerre.part:35:17: a radius of 60 mm does not fit"), "{error}");
    assert!(error.contains("hint: the largest radius that fits is about 45.99 mm"), "{error}");
    assert_eq!(build(&load(&text).unwrap()).err().unwrap().limit, Some(45.99));
}

#[test]
fn engine_errors_have_a_position() {
    for (from, to, expected) in [
        ("distance: w", "distance: width", "E0201 at equerre.part:29:19: unknown parameter `width`"),
        ("distance: w", "distance: w / 0", "E0202 at equerre.part:29:19"),
        ("distance: w", "distance: -w", "E0203 at equerre.part:29:19"),
        ("profile: profile", "profile: other", "E0201 at equerre.part:28:18"),
        ("line f close", "line f to (0, 1)", "E0301 at equerre.part:23:13: the path is open"),
        ("line b to (leg, t)", "line b to (leg, 0)", "E0302 at equerre.part:19:13"),
        ("face: base.side(c)", "face: base.side(z)", "E0401 at equerre.part:46:15: there is no face `base.side(z)`"),
        ("base.side(c), base.side(d)", "base.side(c), base.side(f)", "E0403 at equerre.part:34:16"),
        ("at: [(0, -8)", "at: [(500, -8)", "E0502 at equerre.part:47:15: hole 1 removes no material"),
        ("face: base.side(c)", "face: base.end", "E0502 at equerre.part:47:15: hole 1 removes no material"),
    ] {
        let text = BRACKET.replacen(from, to, 1);
        assert_ne!(text, BRACKET);
        let error = fails(&text);
        assert!(error.contains(expected), "missing {expected} in {error}");
    }
}

/// What the interface needs to draw and pick edges.
#[test]
fn edges_can_be_drawn_picked_and_written() {
    let b = rebuild(BRACKET).unwrap();
    assert_eq!(b.edges.len(), b.mesh.edge_lines.len());
    let on_face = |point: u32, face: usize| {
        (0..b.mesh.triangles.len())
            .any(|t| b.mesh.triangle_faces[t] as usize == face && b.mesh.triangles[t].contains(&point))
    };
    let mut queries = Vec::new();
    for (edge, line) in b.mesh.edge_lines.iter().enumerate() {
        assert!(line.len() >= 2);
        let [f, g] = b.edges[edge];
        assert!(line.iter().all(|p| on_face(*p, f) && on_face(*p, g)), "edge {edge} is not on its two faces");
        assert_eq!(b.edge_query(edge).is_none(), f == g, "only seams have no query here");
        queries.extend(b.edge_query(edge).map(|q| q.to_string()));
    }
    // One seam per hole.
    assert_eq!(b.edges.len() - queries.len(), 4);
    for expected in ["edge_between(base.side(a), base.side(b))", "edge_between(base.side(c), leg_holes.bore[0])"] {
        assert_eq!(queries.iter().filter(|q| *q == expected).count(), 1, "{expected} in {queries:#?}");
    }
    // The query can be pasted in the text: this edge is picked, then chamfered.
    let text = BRACKET.replace("base.edges(start) + base.edges(end)", "edge_between(base.side(a), base.side(b))");
    close(rebuild(&text).unwrap().report.volume, 10_727.83 - 0.18 * 30., 1e-5);
}
