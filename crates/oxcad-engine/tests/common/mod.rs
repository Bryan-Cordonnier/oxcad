#![allow(dead_code)] // each test file uses its own part of this

use oxcad_engine::{Build, build};
use oxcad_lang::load;

pub fn part(blocks: &str) -> String {
    format!("part \"Test\" {{\n{blocks}\n}}\n")
}

/// A rectangle from (x0, y0) to (x1, y1), sides named bottom, right, top, left.
pub fn rect<T: std::fmt::Display>(name: &str, plane: &str, [x0, y0, x1, y1]: [T; 4]) -> String {
    format!(
        "sketch {name} {{\n plane: {plane}\n path {{\n start ({x0}, {y0})\n line bottom to ({x1}, {y0})\n \
         line right to ({x1}, {y1})\n line top to ({x0}, {y1})\n line left close\n }}\n}}\n"
    )
}

/// A box extruded from XY, z from 0 to `height`; `more` are other fields, each after a comma.
pub fn block(name: &str, sides: [f64; 4], height: f64, more: &str) -> String {
    rect(&format!("{name}_sketch"), "XY", sides)
        + &format!("extrude {name} {{ profile: {name}_sketch, distance: {height}{more} }}\n")
}

pub fn try_build(text: &str) -> Result<Build, String> {
    let part = load(text).unwrap_or_else(|e| panic!("{e:#?}\n{text}"));
    build(&part).map_err(|e| e.render("x.part", text))
}

pub fn built(blocks: &str) -> Build {
    try_build(&part(blocks)).unwrap_or_else(|e| panic!("{e}\n{blocks}"))
}

/// The error of a part, checked to be the one expected and to point at `at`.
pub fn fails(blocks: &str, code: &str, at: &str) -> String {
    let text = part(blocks);
    let error = build(&load(&text).unwrap_or_else(|e| panic!("{e:#?}\n{text}"))).err().expect("the build should fail");
    let message = error.render("x.part", &text);
    assert_eq!((error.code, &text[error.span.clone()]), (code, at), "{message}");
    message
}

pub fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6 * expected.abs().max(1.), "{actual} instead of {expected}");
}

pub fn has_face(b: &Build, name: &str) -> bool {
    b.face_names.iter().any(|n| n.to_string() == name)
}

/// Middle of the bounding box of the single face with this name.
pub fn middle(b: &Build, name: &str) -> [f64; 3] {
    let faces: Vec<_> = (0..b.face_names.len()).filter(|f| b.face_names[*f].to_string() == name).collect();
    let [face] = faces[..] else {
        let names: Vec<_> = b.face_names.iter().map(|n| n.to_string()).collect();
        panic!("{} faces are named {name} in {names:#?}", faces.len());
    };
    let triangles = (0..b.mesh.triangles.len()).filter(|t| b.mesh.triangle_faces[*t] as usize == face);
    let points: Vec<_> = triangles.flat_map(|t| b.mesh.triangles[t]).map(|p| b.mesh.positions[p as usize]).collect();
    [0, 1, 2].map(|i| {
        let values = points.iter().map(|p| f64::from(p[i]));
        (values.clone().fold(f64::MAX, f64::min) + values.fold(f64::MIN, f64::max)) / 2.
    })
}

pub fn assert_middle(b: &Build, name: &str, expected: [f64; 3]) {
    let actual = middle(b, name);
    let near = actual.iter().zip(expected).all(|(a, e)| (a - e).abs() < 0.02);
    assert!(near, "{name}: {actual:?} instead of {expected:?}");
}
