use oxcad_lang::{load, parse, set_value};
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
fn unsupported_constructs_are_named_with_their_position() {
    for (text, expected) in [
        (
            BOX,
            &[
                "error E0103 at x.part:17:9: `rect` is not supported yet",
                "error E0103 at x.part:30:5: `shell` is not supported yet",
                "error E0103 at x.part:49:9: `up_to` is not supported yet",
                "error E0103 at x.part:66:5: `cut` is not supported yet",
            ][..],
        ),
        (
            LID,
            &[
                "error E0103 at x.part:4:5: `use` is not supported yet",
                "error E0103 at x.part:14:9: `rect` is not supported yet",
            ],
        ),
        (
            SPOOL,
            &[
                "error E0103 at x.part:13:9: `rect` is not supported yet",
                "error E0103 at x.part:19:9: `circle` is not supported yet",
            ],
        ),
    ] {
        let errors = errors(text);
        assert!(errors.iter().all(|e| e.contains("E0103")), "{errors:#?}");
        for e in expected {
            assert!(errors.iter().any(|x| x == e), "missing {e} in {errors:#?}");
        }
    }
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
        ("fit: clearance", "fit: tap", "E0103 at x.part:49:14: `fit: tap` is not supported yet"),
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
