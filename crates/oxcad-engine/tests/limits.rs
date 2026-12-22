//! Extreme sizes, empty parts, and what several bodies share: a clear error or a correct part, never a crash.

mod common;
use common::*;
use oxcad_engine::write_3mf;
use std::io::Cursor;

fn cube(size: &str) -> String {
    format!(
        "sketch s {{\n plane: XY\n rect r {{ center: (0, 0), size: ({size}, {size}) }}\n}}\n\
         extrude cube {{ profile: s, distance: {size} }}\n"
    )
}

fn zeros(n: usize) -> String {
    "0".repeat(n)
}

#[test]
fn from_tiny_to_huge() {
    for size in [
        format!("0.{}1", zeros(200)),
        format!("0.{}1", zeros(8)),
        format!("0.{}1", zeros(6)),
        format!("0.{}1", zeros(5)),
        "0.001".to_string(),
        "0.1".to_string(),
        "100000".to_string(),
        format!("1{}", zeros(7)),
        format!("1{}", zeros(12)),
        format!("1{}", zeros(50)),
        format!("1{}", zeros(120)),
        "9".repeat(400),
    ] {
        let more = [
            String::new(),
            format!("hole h {{ face: cube.end, at: [(0, 0)], size: M3, fit: clearance, depth: {size} }}\n"),
            "hole h { face: cube.end, at: [(0, 0)], size: M3, fit: clearance, depth: through }\n".into(),
            format!("fillet f {{ edges: cube.edges(end), radius: {size} / 10 }}\n"),
            format!("fillet f {{ edges: cube.edges(end), radius: {size} }}\n"),
            format!("shell f {{ open_faces: [cube.end], thickness: {size} / 10 }}\n"),
        ];
        for more in more {
            let label = format!("{} {}", &size[..size.len().min(12)], &more[..more.len().min(12)]);
            let start = std::time::Instant::now();
            match try_build(&part(&(cube(&size) + &more))) {
                Ok(b) => {
                    println!("{label}: ok {:e} {:?}", b.report.volume, start.elapsed());
                    if more.is_empty() {
                        let expected = size.parse::<f64>().unwrap().powi(3);
                        assert!((b.report.volume / expected - 1.).abs() < 1e-6, "{label}: {}", b.report.volume);
                        assert!((b.mesh.volume() / expected - 1.).abs() < 1e-3, "{label}: {}", b.mesh.volume());
                    }
                }
                Err(e) => {
                    println!("{label}: {} {:?}", e.lines().next().unwrap(), start.elapsed());
                    // A simple cube is only refused for its size, in words that say so.
                    let known = ["E0203", "E0202", "E0302", "E0303"].iter().any(|code| e.contains(code));
                    assert!(!more.is_empty() || known, "{label}: {e}");
                }
            }
            assert!(start.elapsed().as_secs() < 20, "{label}");
        }
    }
}

#[test]
fn too_far_away() {
    let hole = |at: &str, depth: &str| {
        cube("9") + &format!("hole h {{ face: cube.end, at: [{at}], size: M3, fit: clearance, depth: {depth} }}\n")
    };
    fails(&hole("(0, 0)", "1000000"), "E0203", "1000000");
    fails(&hole("(0, 1000000)", "1"), "E0203", "1000000");
    let away = "sketch t {\n plane: offset(XY, 0 - 1000000)\n circle c { center: (0, 0), diameter: 1 }\n}\n";
    fails(away, "E0203", "0 - 1000000");
    fails("sketch t {\n plane: XY\n circle c { center: (1000000, 0), diameter: 1 }\n}\n", "E0203", "sketch t");
}

#[test]
fn parts_without_volume() {
    for text in ["", "params { a = 1 }", "sketch s { plane: XY \n circle c { center: (0, 0), diameter: 1 } }"] {
        let b = built(text);
        assert!(b.shape.is_none() && b.bodies.is_empty() && b.mesh.triangles.is_empty());
        assert_eq!((b.report.volume, b.report.pieces), (0., 0));
        assert!(b.report.to_string().contains("no volume yet"), "{}", b.report);
    }
}

/// A small cut in a large body: 0.08 mm3 out of a cubic metre.
#[test]
fn a_small_cut_in_a_large_body() {
    let hole = "sketch t {\n plane: face(cube.end)\n rect q { center: (0, 0), size: (0.4, 0.4) }\n}\n\
                cut slot { profile: t, depth: 0.5 }\n";
    let b = built(&(cube("1000") + hole));
    assert!(has_face(&b, "slot.start"));
}

/// One cut through two bodies leaves faces of the same name on both.
#[test]
fn a_face_on_two_bodies_is_ambiguous() {
    let two = block("a", [0., 0., 20., 20.], 10., ", body: new") + &block("b", [30., 0., 50., 20.], 10., ", body: new");
    let groove = rect("s", "XZ", [-1., 6., 51., 11.]) + "cut g { profile: s, depth: 10 }\n";
    let text = two + &groove;
    built(&text);
    let hole = "hole h { face: g.side(bottom), at: [(-15, 0)], size: M3, fit: clearance, depth: 2 }\n";
    let error = fails(&(text.clone() + hole), "E0402", "g.side(bottom)");
    assert!(error.contains("a, b"), "{error}");
    // Each edge is on a single body, whichever of its faces is written first.
    for body in ["a", "b"] {
        let edge = format!("edge_between(g.side(bottom), {body}.side(left))");
        let b = built(&(text.clone() + &format!("fillet f {{ edges: {edge}, radius: 1 }}\n")));
        assert_eq!(b.face_names.iter().filter(|n| n.feature == "f").count(), 1);
    }
    // A sketch only needs the plane, the same on both.
    let peg = "sketch p {\n plane: face(g.side(bottom))\n circle c { center: (5, 5), diameter: 2 }\n}\n\
               extrude peg { profile: p, distance: 1 }\n";
    built(&(text + peg));
}

#[test]
fn the_3mf_stays_readable_whatever_the_name() {
    let text = part(&cube("5")).replace("\"Test\"", "\"a\u{1}b\u{b}c\"");
    let mut file = Cursor::new(Vec::new());
    write_3mf(&try_build(&text).unwrap(), &mut file).unwrap();
    let mut xml = String::new();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    std::io::Read::read_to_string(&mut zip.by_name("3D/3dmodel.model").unwrap(), &mut xml).unwrap();
    assert!(!xml.chars().any(|c| c.is_control() && c != '\n'), "control characters are forbidden in XML");
}

/// Windows editors may start a file with this invisible mark.
#[test]
fn a_byte_order_mark_is_ignored() {
    try_build(&format!("\u{feff}{}", part(&cube("5")))).unwrap();
}
