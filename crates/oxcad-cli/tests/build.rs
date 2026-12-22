use oxcad_model::Mesh;
use std::{collections::HashMap, fs, path::Path, process::Command};

const BRACKET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/equerre.part");

fn oxcad(part: &Path, stl: &Path) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_oxcad")).arg("build").arg(part).arg("--stl").arg(stl).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.success(), text(out.stdout), text(out.stderr))
}

/// Reads a binary STL as another program would: triangles only, equal points merged.
fn read_stl(path: &Path) -> Mesh {
    let bytes = fs::read(path).unwrap();
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 84 + 50 * count);
    let mut mesh = Mesh::default();
    let mut seen = HashMap::new();
    for triangle in bytes[84..].as_chunks::<50>().0 {
        mesh.triangles.push([1, 2, 3].map(|corner| {
            let point = [0, 4, 8].map(|i| f32::from_le_bytes(triangle[corner * 12 + i..][..4].try_into().unwrap()));
            *seen.entry(point.map(f32::to_bits)).or_insert_with(|| {
                mesh.positions.push(point);
                mesh.positions.len() as u32 - 1
            })
        }));
    }
    mesh
}

#[test]
fn bracket_to_printable_stl() {
    let stl = Path::new(env!("CARGO_TARGET_TMPDIR")).join("equerre.stl");
    let (ok, stdout, stderr) = oxcad(Path::new(BRACKET), &stl);
    assert!(ok, "{stderr}");
    for line in [
        "build ok: Bracket",
        "volume: 10.66 cm3, mass 13.5 g (PETG 1.27 g/cm3, printed solid)",
        "size: 50.0 x 30.0 x 50.0 mm (X x Y x Z)",
        "  base         ok  30 mm, +11.52 cm3",
        "  soft_edges   ok  16 edge(s), 0.6 mm, -0.07 cm3",
    ] {
        assert!(stdout.lines().any(|l| l == line), "missing {line:?} in\n{stdout}");
    }
    let mesh = read_stl(&stl);
    assert!(mesh.is_watertight());
    // 10 658.88 mm3 is worked out by hand in oxcad-engine/tests/bracket.rs.
    assert!((mesh.volume() - 10_658.88).abs() < 10., "{}", mesh.volume());
}

#[test]
fn errors_go_to_stderr_and_write_nothing() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let (part, stl) = (dir.join("bad.part"), dir.join("bad.stl"));
    fs::write(&part, fs::read_to_string(BRACKET).unwrap().replace("inner_r = 6", "inner_r = 60")).unwrap();
    let (ok, stdout, stderr) = oxcad(&part, &stl);
    assert!(!ok && stdout.is_empty() && !stl.exists());
    assert!(stderr.contains("error E0505 at ") && stderr.contains("bad.part:35:17"), "{stderr}");
}
