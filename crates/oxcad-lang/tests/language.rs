use oxcad_lang::{load, load_with, parse, set_value};
use oxcad_model::*;

const BRACKET: &str = include_str!("../../../examples/equerre.part");
const BOX: &str = include_str!("../../../examples/box.part");
const LID: &str = include_str!("../../../examples/lid.part");
const SPOOL: &str = include_str!("../../../examples/spool_holder.part");

fn errors(text: &str) -> Vec<String> {
    load(text).unwrap_err().iter().map(|e| e.render("x.part", text)).collect()
}

#[test]
fn text_to_tree_to_text_is_identical() {
    for text in [BRACKET, BOX, LID, SPOOL] {
        let parsed = parse(text);
        assert_eq!(parsed.root.to_string(), text);
        assert_eq!(parsed.errors, []);
        assert_eq!(parse(&text.replace('\n', "\r\n")).root.to_string(), text.replace('\n', "\r\n"));
    }
}

#[test]
fn damaged_text_is_kept_too_and_never_panics() {
    for text in [BRACKET, BOX, LID, SPOOL] {
        let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        for (n, &i) in ends.iter().enumerate().step_by(11) {
            let next = ends.get(n + 1).copied().unwrap_or(text.len());
            for damaged in [
                text[..i].to_string(),
                format!("{}{}", &text[..i], &text[next..]),
                format!("{}é\"({}", &text[..i], &text[i..]),
            ] {
                assert_eq!(parse(&damaged).root.to_string(), damaged);
                if let Err(errors) = load(&damaged) {
                    assert!(!errors.is_empty(), "failure without a message: {damaged}");
                    errors.iter().for_each(|e| assert!(!e.render("x", &damaged).is_empty()));
                }
            }
        }
    }
    for deep in ["(", "[", "-", "a {\n", "f(", "1 + ", "2 * "] {
        let text = format!("part \"x\" {{ a: {}", deep.repeat(100_000));
        assert_eq!(parse(&text).root.to_string(), text);
    }
}

#[test]
fn bracket_document() {
    let part = load(BRACKET).unwrap();
    assert_eq!((part.name.as_str(), part.material.as_deref()), ("Bracket", Some("PETG")));
    assert_eq!(part.params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["t", "w", "leg", "inner_r"]);
    let names: Vec<_> = part.features.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["profile", "base", "inner_round", "outer_round", "leg_holes", "wall_holes", "soft_edges"]);
    let FeatureKind::Hole(hole) = &part.features[4].kind else { panic!() };
    let HolePositions::Points(at) = &hole.at else { panic!() };
    assert_eq!((hole.face.name.to_string().as_str(), at.len(), hole.diameter), ("base.side(c)", 2, 5.5));
    let FeatureKind::Chamfer { edges, .. } = &part.features[6].kind else { panic!() };
    assert_eq!(edges.len(), 2);
}

#[test]
fn precedence() {
    let part = load("part \"x\" { params { a = 10 - 2 - 3 * -(4 + 1) } }").unwrap();
    // ((10 - 2) - (3 * (-(4 + 1))))
    let ExprKind::Binary(BinaryOp::Sub, left, right) = &part.params[0].value.kind else { panic!() };
    assert!(matches!(left.kind, ExprKind::Binary(BinaryOp::Sub, ..)));
    let ExprKind::Binary(BinaryOp::Mul, _, neg) = &right.kind else { panic!() };
    assert!(matches!(&neg.kind, ExprKind::Neg(sum) if matches!(sum.kind, ExprKind::Binary(BinaryOp::Add, ..))));
}

#[test]
fn examples_are_read() {
    let read = |file: &str| if file == "box.part" { Ok(BOX.to_string()) } else { Err("no such file".to_string()) };
    for text in [BOX, LID, SPOOL] {
        load_with(text, &read).unwrap_or_else(|e| panic!("{e:#?}"));
    }
}

#[test]
fn unsupported_constructs_are_named_with_their_position() {
    let grid = "pattern grid { feature: usb_port }";
    let text = BOX.replace("    // USB cut-out", &format!("    {grid}\n    // USB cut-out"));
    assert_eq!(errors(&text), ["error E0103 at x.part:63:5: `pattern` is not supported yet"]);
}

#[test]
fn mistakes_have_a_position() {
    for (from, to, expected) in [
        ("radius: inner_r\n", "radius: \n", "E0101 at x.part:36:5: expected a value, found `}`"),
        ("radius: inner_r\n", "radus: inner_r\n", "E0104 at x.part:35:9: unknown field in `fillet`: `radus`"),
        ("t = 4 ", "t = 4 in", "E0103 at x.part:7:15: a unit after a number is not supported yet"),
        ("size: M5", "size: M7", "E0105 at x.part:48:15: unknown screw size `M7`"),
        ("line b to", "line a to", "E0106 at x.part:19:13: line `a` is defined twice"),
        ("extrude base", "extrude profile", "E0106 at x.part:27:5: `profile` is defined twice"),
        ("w = 30", "w = 30;", "E0101 at x.part:8:15: expected a field"),
        ("fit: clearance", "fit: loose", "E0105 at x.part:49:14: expected `clearance`, `tap` or `heat_insert`"),
    ] {
        let text = BRACKET.replacen(from, to, 1);
        assert_ne!(text, BRACKET);
        let errors = errors(&text);
        assert!(errors.iter().any(|e| e.contains(expected)), "missing {expected} in {errors:#?}");
    }
}

#[test]
fn set_value_changes_one_line() {
    let edited = set_value(BRACKET, "params", "leg", "70").unwrap();
    assert_eq!(edited, BRACKET.replace("leg = 50 ", "leg = 70 "));
    let edited = set_value(BRACKET, "outer_round", "radius", "inner_r + 1").unwrap();
    assert_eq!(edited, BRACKET.replace("inner_r + t", "inner_r + 1"));
    assert!(set_value(BRACKET, "params", "nope", "1").is_err());
    assert!(set_value(BRACKET, "params", "leg", "70 other = 3").is_err());
    assert!(set_value(BRACKET, "params", "leg", "70 }").is_err());
    assert!(set_value(BRACKET, "params", "leg", "").is_err());
}

#[test]
fn error_range_stops_at_the_value() {
    let text = "part \"x\" { params { a = \"b\" + 1  } }";
    let error = &load(text).unwrap_err()[0];
    assert_eq!(&text[error.span.clone()], "\"b\"");
    let text = BRACKET.replace("fit: clearance\n", "fit: a + b   // c\n");
    let error = &load(&text).unwrap_err()[0];
    assert_eq!(&text[error.span.clone()], "a + b");
}

#[test]
fn use_reads_the_parameters_of_another_part() {
    let other = "part \"Box\" { params { wall = 2 \n inner = 10 * wall } }";
    let text = "part \"Lid\" {\n use \"box.part\" as box\n params { gap = 0.5 \n l = box.inner - 2 * gap }\n}";
    let read = |file: &str| if file == "box.part" { Ok(other.to_string()) } else { Err("no such file".into()) };
    let part = load_with(text, &read).unwrap();
    let values = Values::new(&part.params).unwrap();
    let value = |name: &str| values.eval(&Expr { kind: ExprKind::Param(name.into()), span: 0..0 }).unwrap();
    assert_eq!((value("box.inner"), value("l")), (20., 19.));
    for (from, to, expected) in [
        ("box.part", "lost.part", "E0107 at x.part:2:2: cannot use `lost.part`: no such file"),
        ("as box", "box", "E0104 at x.part:2:2: write `use"),
        ("box.inner", "bax.inner", "E0201 at x.part:4:6: `bax.inner`: no part is named `bax` here"),
    ] {
        let text = text.replace(from, to);
        let errors = load_with(&text, &read).unwrap_err();
        assert!(errors.iter().any(|e| e.render("x.part", &text).contains(expected)), "{errors:#?}");
    }
    // The error of the other file says where it is.
    let broken = load_with(text, &|_| Ok("part \"Box\" { params { a = b } }".into())).unwrap_err();
    assert!(broken[0].message.contains("E0201 at box.part:1:27"), "{broken:#?}");
}

fn part(inside: &str) -> String {
    format!("part \"x\" {{\n{inside}\n}}")
}

#[test]
fn use_stays_in_the_folder_of_the_part() {
    let asked = std::cell::RefCell::new(Vec::new());
    let read = |file: &str| {
        asked.borrow_mut().push(file.to_string());
        Ok(part(if file == "sub/a.part" {
            "use \"./deep/b.part\" as b\n params { y = b.x }"
        } else {
            "params { x = 3 }"
        }))
    };
    let text = part("use \"sub/a.part\" as a\n use \"sub/deep/b.part\" as b\n params { z = a.y + b.x }");
    let loaded = load_with(&text, &read).unwrap();
    // Each file is read once, and what `a` reads in `b` stays its own business.
    assert_eq!(*asked.borrow(), ["sub/a.part", "sub/deep/b.part"]);
    assert_eq!(loaded.params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["a.y", "b.x", "z"]);
    for file in ["../a.part", "/etc/a.part", "sub/../../a.part", "C:/a.part", "..\\a.part", "a.txt", "", "sub//a.part"]
    {
        let text = part(&format!("use \"{file}\" as a"));
        let errors = load_with(&text, &|file| panic!("{file} was read")).unwrap_err();
        assert_eq!(errors[0].code, "E0107", "{file}: {errors:#?}");
    }
}

#[test]
fn parts_that_use_each_other() {
    let read = |file: &str| Ok(part(if file == "a.part" { "use \"b.part\" as b" } else { "use \"a.part\" as a" }));
    let errors = load_with(&part("params { x = 1 }\n use \"a.part\" as a"), &read).unwrap_err();
    assert_eq!(errors.len(), 1);
    let expected = "these parts use each other: a.part -> b.part -> a.part";
    assert_eq!((errors[0].code, errors[0].message.as_str()), ("E0108", expected));
    // An endless chain of different files ends too.
    let next = |file: &str| Ok(part(&format!("use \"{}x.part\" as a", file.trim_end_matches(".part"))));
    assert_eq!(load_with(&part("use \"x.part\" as a"), &next).unwrap_err()[0].code, "E0107");
}

#[test]
fn exported_positions() {
    let other = part(
        "params { r = 2 }
         sketch s { plane: XY \n circle c { center: (3, 4), diameter: r } \n rect q { center: (9, 9), size: (2, 4) } }
         extrude e { profile: s, distance: 5 }
         export spots = centers_of(e.end)
         export others = [(r, 0), (0, r + 1)]",
    );
    load(&other).unwrap();
    let hole = |at: &str| {
        part(&format!(
            "use \"o.part\" as o
             hole h {{ face: b.end, at: {at}, size: M3, fit: clearance, depth: through }}"
        ))
    };
    let positions = |at: &str| {
        let part = load_with(&hole(at), &|_| Ok(other.clone())).map_err(|e| e[0].clone())?;
        let FeatureKind::Hole(hole) = &part.features[0].kind else { panic!() };
        let HolePositions::Points(points) = &hole.at else { panic!() };
        let values = Values::new(&part.params).unwrap();
        Ok::<_, Diagnostic>(points.iter().map(|p| values.point(p).unwrap()).collect::<Vec<_>>())
    };
    assert_eq!(positions("o.others"), Ok(vec![[2., 0.], [0., 3.]]));
    for (found, expected) in positions("o.spots").unwrap().iter().flatten().zip([3., 4., 9., 9.]) {
        assert!((found - expected).abs() < 1e-9);
    }
    assert_eq!(positions("o.nope").unwrap_err().code, "E0201");
    assert_eq!(positions("[(o.spots, 1)]").unwrap_err().code, "E0105");
    for (from, to, code) in [
        ("e.end)", "e.side(c))", "E0405"),
        ("e.end)", "nope.end)", "E0405"),
        ("export others", "export r", "E0106"),
        ("export others", "export spots", "E0106"),
        ("export others", "export", "E0104"),
        ("export spots = centers_of(e.end)", "export spots = 4", "E0105"),
        ("params { r = 2 }", "params { export r = 2 }", "E0104"),
    ] {
        let errors = load(&other.replace(from, to)).unwrap_err();
        assert!(errors.iter().any(|e| e.code == code), "{to}: {errors:#?}");
    }
}

#[test]
fn a_link_does_not_leave_the_folder() {
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("links");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("project/sub")).unwrap();
    std::fs::write(root.join("secret.part"), "secret").unwrap();
    std::fs::write(root.join("project/sub/a.part"), "a").unwrap();
    std::os::unix::fs::symlink("../secret.part", root.join("project/link.part")).unwrap();
    let read = oxcad_lang::files_beside(&root.join("project/main.part"));
    assert_eq!(read("sub/a.part").as_deref(), Ok("a"));
    assert!(read("link.part").is_err() && read("lost.part").is_err() && read("sub").is_err());
}
