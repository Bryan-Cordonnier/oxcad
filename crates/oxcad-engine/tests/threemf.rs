//! The 3MF file, read back from its bytes.

mod common;
use common::*;
use oxcad_engine::write_3mf;
use oxcad_model::Mesh;
use std::io::{Cursor, Read};

/// Values of an attribute on the lines that start with this tag.
fn attributes<'a>(xml: &'a str, tag: &str, name: &str) -> Vec<&'a str> {
    let start = format!(" {name}=\"");
    let lines = xml.lines().filter(|l| l.starts_with(&format!("<{tag} ")));
    lines.map(|l| l.split(&start).nth(1).unwrap().split('"').next().unwrap()).collect()
}

fn numbers<T: std::str::FromStr<Err: std::fmt::Debug> + Copy>(xml: &str, tag: &str, names: [&str; 3]) -> Vec<[T; 3]> {
    let columns = names.map(|n| attributes(xml, tag, n));
    (0..columns[0].len()).map(|i| [0, 1, 2].map(|c| columns[c][i].parse().unwrap())).collect()
}

#[test]
fn one_closed_object_per_body() {
    let text = part(
        &(block("plate", [0., 0., 40., 30.], 10., "")
            + "hole h { face: plate.end, at: [(20, 15)], size: M8, fit: clearance, depth: 5 }\n"
            + &block("far", [60.1, 0., 70., 30.], 10., "")),
    )
    .replace("part \"Test\"", "part \"Nuts & <bolts>\"");
    let b = try_build(&text).unwrap();
    let mut file = Cursor::new(Vec::new());
    write_3mf(&b, &mut file).unwrap();
    // Kept for a reader that shares no code with us.
    std::fs::write(concat!(env!("CARGO_TARGET_TMPDIR"), "/two_bodies.3mf"), file.get_ref()).unwrap();

    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut read = |name: &str| {
        let mut text = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut text).unwrap();
        text
    };
    assert!(read("[Content_Types].xml").contains("Extension=\"model\""));
    assert!(read("_rels/.rels").contains("Target=\"/3D/3dmodel.model\""));
    let xml = read("3D/3dmodel.model");
    assert!(xml.contains("unit=\"millimeter\"") && xml.contains("<metadata name=\"Title\">Nuts &amp; &lt;bolts&gt;<"));
    assert_eq!(attributes(&xml, "object", "name"), ["plate", "far"]);
    assert_eq!(attributes(&xml, "object", "id"), attributes(&xml, "item", "objectid"));
    let volumes = xml.split("<object ").skip(1).map(|object| {
        let mesh = Mesh {
            positions: numbers(object, "vertex", ["x", "y", "z"]),
            triangles: numbers(object, "triangle", ["v1", "v2", "v3"]),
            ..Mesh::default()
        };
        assert!(mesh.is_watertight());
        mesh.volume()
    });
    let volumes: Vec<_> = volumes.collect();
    let hole = std::f64::consts::PI * 4.5 * 4.5 * 5.;
    assert!((volumes[0] - (12_000. - hole)).abs() < 5., "{volumes:?}");
    assert!((volumes[1] - 2_970.).abs() < 0.01, "{volumes:?}");
}
