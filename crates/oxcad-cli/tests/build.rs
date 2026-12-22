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

#[test]
fn a_lid_reads_its_box_and_gives_both_formats() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let (stl, threemf) = (dir.join("lid.stl"), dir.join("lid.3mf"));
    let lid = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lid.part");
    let run = |args: &[&Path]| {
        let out = Command::new(env!("CARGO_BIN_EXE_oxcad")).arg("build").args(args).output().unwrap();
        (out.status.code().unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    let [to_stl, to_3mf] = ["--stl", "--3mf"].map(Path::new);
    assert_eq!(run(&[to_3mf, &threemf, Path::new(lid), to_stl, &stl]), (0, String::new()));
    assert!(read_stl(&stl).is_watertight());
    assert!(fs::read(&threemf).unwrap().starts_with(b"PK"));
    for wrong in [
        &[Path::new(lid)][..],
        &[Path::new(lid), to_stl],
        &[to_stl, &stl],
        &[Path::new(lid), to_stl, &stl, to_stl, &stl],
    ] {
        assert_eq!(run(wrong).0, 2, "{wrong:?}");
    }
    // Never over a source.
    let source = dir.join("source.part");
    fs::write(&source, "kept").unwrap();
    let (code, error) = run(&[Path::new(lid), to_stl, &source]);
    assert!(code == 1 && error.contains("this is the name of a part"), "{error}");
    assert_eq!(fs::read_to_string(&source).unwrap(), "kept");
}

#[test]
fn check_reports_and_writes_nothing() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("check");
    fs::create_dir_all(&dir).unwrap();
    let part = dir.join("bracket.part");
    let check = || {
        let out = Command::new(env!("CARGO_BIN_EXE_oxcad")).arg("check").arg(&part).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
    };
    fs::copy(BRACKET, &part).unwrap();
    let (code, stdout, stderr) = check();
    assert!(code == 0 && stdout.starts_with("build ok: Bracket") && stderr.is_empty(), "{stderr}");
    fs::write(&part, "part \"P\" {\n  wobble w {}\n}\n").unwrap();
    let (code, stdout, stderr) = check();
    assert!(code == 1 && stdout.is_empty() && stderr.contains("bracket.part:2:3"), "{stderr}");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
}
