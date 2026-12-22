use oxcad_lang::*;
use oxcad_model::Part;

const BRACKET: &str = include_str!("../../../examples/equerre.part");
const BOX: &str = include_str!("../../../examples/box.part");
const LID: &str = include_str!("../../../examples/lid.part");
const SPOOL: &str = include_str!("../../../examples/spool_holder.part");
/// Everything on one line, the least space possible.
const TIGHT: &str = r#"part "T" {sketch s {plane: XY, circle c {center: (0, 0), diameter: 5} constrain {}} extrude e {profile: s, distance: 5}, hole h {face: e.end, at: [(0, 0)], size: M3, fit: tap, depth: 2}}"#;
/// Tabs, trailing commas, comments everywhere, blocks closed on the same line.
const LOOSE: &str = "// top\npart \"L\" { // part\n\n\tsketch s { // s\n\t\t// plane\n\t\tplane: XY, // XY\n\t\tpoint a at (0, 0), point b near (9, 0)\n\n\t\t// a line\n\t\tline l from a to b // l\n\t\t// end of s\n\t}\n\textrude e { profile: s\n\t\tdistance: 5 }\n\t// hole\n\thole h {\n\t\tface: e.end\n\t\tat: [\n\t\t\t(0, 0), // one\n\t\t\t(1, 1) // two\n\t\t\t// end\n\t\t]\n\t\tsize: M3, fit: tap // tap\n\t\tdepth: 2,\n\n\t} // h\n\t// end of the part\n\n}\n// after";

fn part(text: &str) -> Part {
    let read = |file: &str| if file == "box.part" { Ok(BOX.to_string()) } else { Err("no".into()) };
    load_with(text, &read).unwrap_or_else(|e| panic!("{}\n{text}", e[0].render("x.part", text)))
}

/// Each text as written, with Windows line ends, with the mark at the start.
fn texts() -> Vec<String> {
    let all = [BRACKET, BOX, LID, SPOOL, TIGHT, LOOSE];
    let variants = |t: &str| [t.to_string(), t.replace('\n', "\r\n"), format!("\u{feff}{t}")];
    all.into_iter().flat_map(variants).collect()
}

fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

#[test]
fn what_is_added_then_removed_leaves_no_trace() {
    for text in texts() {
        let names: Vec<_> = part(&text).features.into_iter().map(|f| f.name).collect();
        for after in names.iter().map(|n| Some(n.as_str())).chain([None]) {
            let added = add_feature(&text, "sketch", "new", &[("plane", "XY")], after).unwrap();
            part(&added);
            assert_eq!(remove(&added, &["new"]).unwrap(), text, "after {after:?}: {added}");
        }
        for name in &names {
            let added = set_field(&text, name, "extra", Some("5 + a")).unwrap();
            assert!(added.contains("extra: 5 + a"));
            assert_eq!(set_field(&added, name, "extra", None).unwrap(), text, "{added}");
        }
    }
}

#[test]
fn many_random_changes_can_all_be_taken_back() {
    let mut random = Random(7);
    for text in texts() {
        let features = part(&text).features;
        let sketches: Vec<_> =
            features.iter().filter(|f| oxcad_lang::add_to_sketch(&text, &f.name, &[], &[]).is_ok()).collect();
        let lists: Vec<_> = features.iter().filter(|f| set_value(&text, &f.name, "at[0].x", "0").is_ok()).collect();
        for _ in 0..12 {
            let mut now = text.clone();
            let (mut added, mut items) = (Vec::new(), Vec::new());
            for _ in 0..12 {
                match random.below(4) {
                    0 => {
                        let all = part(&now).features;
                        let after = &all[random.below(all.len())].name;
                        let name = fresh_name(&now, None, "sketch");
                        let after = Some(after.as_str()).filter(|_| random.below(3) > 0);
                        now = add_feature(&now, "sketch", &name, &[("plane", "offset(XY, 2)")], after).unwrap();
                        added.push(name);
                    }
                    1 | 2 => {
                        let sketch = &sketches[random.below(sketches.len())].name;
                        let p = fresh_name(&now, Some(sketch), "p");
                        now = add_to_sketch(&now, sketch, &[format!("point {p} near (1, 2)")], &[]).unwrap();
                        let q = fresh_name(&now, Some(sketch), "p");
                        now = add_to_sketch(&now, sketch, &[format!("point {q} near (3, 2)")], &[]).unwrap();
                        let (l, d) = (fresh_name(&now, Some(sketch), "l"), fresh_name(&now, Some(sketch), "d"));
                        let line = format!("line {l} from {p} to {q}");
                        now = add_to_sketch(&now, sketch, &[line], &[(d, format!("length({l}, 2)"))]).unwrap();
                        // Its points and its dimension go with it.
                        added.push(format!("{sketch}.{l}"));
                    }
                    _ if lists.is_empty() => {}
                    _ => {
                        let list = &lists[random.below(lists.len())].name;
                        now = add_item(&now, list, "at", "(7, 7)").unwrap();
                        items.push(list);
                    }
                }
                part(&now);
            }
            for list in items {
                let count = (0..).take_while(|i| set_value(&now, list, &format!("at[{i}]"), "0").is_ok()).count();
                now = remove_item(&now, list, "at", count - 1).unwrap();
                part(&now);
            }
            while !added.is_empty() {
                let name = added.swap_remove(random.below(added.len()));
                now = remove(&now, &[&name]).unwrap();
                part(&now);
            }
            assert_eq!(now, text);
        }
    }
}

#[test]
fn removing_never_breaks_the_syntax() {
    for text in texts() {
        for feature in part(&text).features {
            let without = remove(&text, &[&feature.name]).unwrap();
            assert!(!users(&without, &feature.name).contains(&feature.name));
            assert_eq!(remove(&without, &[&feature.name]).unwrap_err().code, "E0104");
        }
    }
}

#[test]
fn a_new_part_can_be_filled() {
    let text = new_part("Équerre d'été").unwrap();
    assert_eq!(text, "part \"Équerre d'été\" {\n    units: mm\n}\n");
    assert_eq!(part(&text).name, "Équerre d'été");
    assert_eq!(part(&new_part(" 1/2\" {\n// a ").unwrap()).name, "1/2' { // a");
    assert!(new_part(" \n").is_err());

    let sketch = fresh_name(&text, None, "sketch");
    let text = add_feature(&text, "sketch", &sketch, &[("plane", "XY")], None).unwrap();
    let points = strings(&["point p1 near (0, 0)", "point p2 near (9, 0)", "line l1 from p1 to p2"]);
    let text = add_to_sketch(&text, &sketch, &points, &pairs(&[("d1", "length(l1, 10)")])).unwrap();
    let text = add_to_sketch(&text, &sketch, &strings(&["circle c1 center p1 radius near 3"]), &[]).unwrap();
    let text = add_feature(&text, "extrude", "extrude1", &[("profile", &sketch), ("distance", "5")], None).unwrap();
    part(&text);
    assert_eq!(
        text,
        r#"part "Équerre d'été" {
    units: mm

    sketch sketch1 {
        plane: XY
        point p1 near (0, 0)
        point p2 near (9, 0)
        line l1 from p1 to p2
        circle c1 center p1 radius near 3
        constrain {
            d1: length(l1, 10)
        }
    }

    extrude extrude1 {
        profile: sketch1
        distance: 5
    }
}
"#
    );
}

#[test]
fn values_are_reached_by_their_address() {
    let sketch = "part \"P\" { sketch s {
        plane: XY
        point radius near (1, 2)
        point b at (3, 4)
        construction circle c center b radius near 5
        path { start (0, 0), line u to (6, 7), line v close }
        rect r { center: (0, 0), size: (8, 9) }
        repeat g { item circle i { center: (0, 0), diameter: 10 }, at: [(11, 12), (13, 14)] }
    } }";
    for (block, name, old) in [
        ("s.radius", "near", "(1, 2)"),
        ("s.radius", "near.x", "1"),
        ("s.b", "at.y", "4"),
        ("s.c", "radius", "5"),
        ("s.u", "to.y", "7"),
        ("s.r", "size.y", "9"),
        ("s.i", "diameter", "10"),
        ("s.g", "at[1]", "(13, 14)"),
        ("s.g", "at[1].x", "13"),
    ] {
        let new = if old.starts_with('(') { "(77, 78)" } else { "77" };
        let edited = set_value(sketch, block, name, new).unwrap();
        assert_eq!(edited, sketch.replacen(old, new, 1), "{block} {name}");
        part(&edited);
    }
    for (block, name) in [
        ("s.b", "near"),
        ("s.b", "at.z"),
        ("s.b", "at[0]"),
        ("s.g", "at[2]"),
        ("s.g", "at.x"),
        ("s.g", "at[1"),
        ("s.g", "at[1].x.x"),
        ("s.nope", "at"),
        ("nope.b", "at"),
        ("s", "b"),
    ] {
        assert_eq!(set_value(sketch, block, name, "7").unwrap_err().code, "E0104", "{block} {name}");
    }
    assert!(set_value(sketch, "s.c", "radius", "b / 2").is_err(), "`radius near` takes a number or parentheses");
    assert!(BOX.contains("size: M3") && set_value(BOX, "inserts", "size.x", "7").is_err());
}

#[test]
fn nothing_else_can_be_smuggled_in() {
    let bad = ["", " ", "6 }", "5, other: 3", "5 other: 3", "5\n", "(1,\n 2)", "5 // c", "[1] ]", "a b", "5,", "5 mm"];
    for value in bad {
        assert!(set_value(BRACKET, "params", "leg", value).is_err(), "{value}");
        assert!(set_value(BRACKET, "leg_holes", "at[0].x", value).is_err(), "{value}");
        assert!(set_field(BRACKET, "leg_holes", "head", Some(value)).is_err(), "{value}");
        assert!(add_item(BRACKET, "leg_holes", "at", value).is_err(), "{value}");
        assert!(add_feature(BRACKET, "extrude", "x", &[("distance", value)], None).is_err(), "{value}");
        assert!(add_to_sketch(BRACKET, "profile", &[], &pairs(&[("c", value)])).is_err(), "{value}");
        // `a b` has the form of a line: `load` says what is wrong with it.
        assert!(value == "a b" || add_to_sketch(BRACKET, "profile", &strings(&[value]), &[]).is_err(), "{value}");
    }
    for name in ["", "a b", "é", "a.b", "a {", "1a", "a\n", "a: 1, b", "\"a\""] {
        assert!(add_feature(BRACKET, "extrude", name, &[], None).is_err(), "{name}");
        assert!(add_feature(BRACKET, name, "x", &[], None).is_err(), "{name}");
        assert!(add_feature(BRACKET, "extrude", "x", &[(name, "1")], None).is_err(), "{name}");
        assert!(set_field(BRACKET, "leg_holes", name, Some("1")).is_err(), "{name}");
        assert!(add_to_sketch(BRACKET, "profile", &[], &pairs(&[(name, "horizontal(a)")])).is_err(), "{name}");
    }
    for entry in [
        "point a near (1, 1), point b near (2, 2)",
        "point a near (1, 1)\npoint b near (2, 2)",
        "point a near (1, 1) // c",
        "point a near (1, 1) }",
        "plane: XZ",
        "constrain { a: horizontal(l) }",
    ] {
        assert!(add_to_sketch(BRACKET, "profile", &strings(&[entry]), &[]).is_err(), "{entry}");
    }
    assert!(add_to_sketch(BRACKET, "base", &strings(&["point p near (1, 1)"]), &[]).is_err(), "not a sketch");
    assert!(add_feature(BRACKET, "extrude", "x", &[], Some("nope")).is_err());
}

#[test]
fn fields_and_parameters_come_and_go() {
    let edited = set_field(LID, "top", "body", Some("auto")).unwrap();
    assert_eq!(edited, LID.replace("distance: t }", "distance: t, body: auto }"));
    assert_eq!(set_field(LID, "lip", "body", None).unwrap(), LID.replace("lip_h, body: auto", "lip_h"));
    assert_eq!(set_field(LID, "top", "distance", Some("7")).unwrap(), LID.replace("distance: t }", "distance: 7 }"));
    assert_eq!(set_field(LID, "top", "angle", None).unwrap(), LID);
    let param = set_field(BRACKET, "params", "depth", Some("t * 2")).unwrap();
    assert!(param.contains("// inner fillet radius\n        depth = t * 2\n    }"), "{param}");
    assert_eq!(set_field(&param, "params", "depth", None).unwrap(), BRACKET);
    assert_eq!(set_field(BRACKET, "nope", "a", None).unwrap_err().code, "E0104");
}

#[test]
fn list_items_keep_their_comments() {
    let list = |at: &str| format!("part \"P\" {{\n  hole h {{\n    at: [{at}]\n  }}\n}}\n");
    for (before, index, after) in [
        ("a, b, c", 0, "b, c"),
        ("a, b, c", 1, "a, c"),
        ("a, b, c", 2, "a, b"),
        ("a, b,", 1, "a,"),
        ("\n  a,\n  b,\n  c\n", 0, "\n  b,\n  c\n"),
        ("\n  a,\n  b,\n  c\n", 1, "\n  a,\n  c\n"),
        ("\n  a, // 1\n  b, // 2\n  c // 3\n", 0, "\n  b, // 2\n  c // 3\n"),
        ("\n  a, // 1\n  b, // 2\n  c // 3\n", 1, "\n  a, // 1\n  c // 3\n"),
        ("\n  a, // 1\n  b, // 2\n  c // 3\n", 2, "\n  a, // 1\n  b // 2\n"),
        ("a, // 1\n  b", 1, "a // 1\n  "),
        ("a\n  , b\n  , c", 1, "a\n  , c"),
    ] {
        assert_eq!(remove_item(&list(before), "h", "at", index).unwrap(), list(after), "{before} {index}");
    }
    assert_eq!(add_item(&list(""), "h", "at", "a").unwrap(), list("a"));
    let two_lines = add_item(BOX, "grid", "at", "(0, 0)");
    assert_eq!(two_lines.unwrap_err().code, "E0104", "`grid` is in a sketch");
    let added = add_item(BOX, "boss_spots.grid", "at", "(0, 0)").unwrap();
    assert!(added.contains("(inner_w / 2 - 4)),\n                 (0, 0)]"), "{added}");
    assert_eq!(remove_item(&added, "boss_spots.grid", "at", 4).unwrap(), BOX);
    assert!(remove_item(&list("a"), "h", "at", 0).is_err(), "the last one stays");
    assert!(remove_item(&list("a, b"), "h", "at", 2).is_err());
    assert_eq!(add_item(BOX, "inserts", "at", "(0, 0)").unwrap_err().code, "E0105", "centers_of is no list");
}

const DRAWN: &str = r#"part "D" {
    params { p2 = 4 }
    sketch s {
        plane: XY
        point o at (0, 0)
        point p1 near (9, 0)
        point p2 near (9, 9)
        // up
        line l1 from o to p1
        line l2 from p1 to p2 // right

        point m near (4, 4)
        construction arc a from p1 to p2 center m ccw
        repeat g { item circle i { center: (0, 0), diameter: 1 }, at: [(1, 1)] }
        constrain {
            // level
            c1: horizontal(l1)
            c2: distance(l1.start, p1, p2)
        }
        constrain { c3: coincident(m, l2), c4: concentric(i[0], a) }
    }
}
"#;

#[test]
fn in_a_sketch_what_cannot_stay_goes_too() {
    let without = |names: &[&str], lines: &[&str]| {
        let expected = lines.iter().fold(DRAWN.to_string(), |text, line| {
            assert!(text.contains(line), "{line}");
            text.replacen(line, "", 1)
        });
        assert_eq!(remove(DRAWN, names).unwrap(), expected, "{names:?}");
    };
    let constrain =
        "        constrain {\n            // level\n            c1: horizontal(l1)\n            c2: distance(l1.start, p1, p2)\n        }\n";
    let l1 = "        // up\n        line l1 from o to p1\n";
    let l2 = "        line l2 from p1 to p2 // right\n";
    let arc = "        construction arc a from p1 to p2 center m ccw\n";
    let last = "        constrain { c3: coincident(m, l2), c4: concentric(i[0], a) }\n";
    // `o` is exact and `p1` is used elsewhere. The `p2` of `c2` is the parameter.
    without(&["s.l1"], &[l1, constrain]);
    without(&["s.c1"], &["            // level\n            c1: horizontal(l1)\n"]);
    without(&["s.c1", "s.c2"], &[constrain]);
    // `m` still holds `c3`.
    without(&["s.a"], &[arc, ", c4: concentric(i[0], a)"]);
    without(&["s.l2"], &[l2, "c3: coincident(m, l2), "]);
    without(&["s.l2", "s.a"], &["        point p2 near (9, 9)\n", l2, "        point m near (4, 4)\n", arc, last]);
    let grid = "        repeat g { item circle i { center: (0, 0), diameter: 1 }, at: [(1, 1)] }\n";
    without(&["s.g"], &[grid, ", c4: concentric(i[0], a)"]);
    without(&["s.i"], &[grid, ", c4: concentric(i[0], a)"]);
    for names in [&["s.nope"][..], &["nope"], &["params"], &["s.l1", "s.nope"], &["s.l1.start"]] {
        assert_eq!(remove(DRAWN, names).unwrap_err().code, "E0104");
    }
    let everything = remove(DRAWN, &["s.o", "s.p1", "s.p2", "s.m", "s.g"]).unwrap();
    assert!(everything.contains("plane: XY\n    }"), "{everything}");
}

#[test]
fn the_users_of_a_feature_are_all_found() {
    let text = r#"part "U" {
        params { base = 5 }
        sketch s { plane: XY rect base { center: (0, 0), size: (base, 9) } }
        extrude base { profile: s, distance: base, body: new "slab" }
        sketch on { plane: offset(face(base.end), 5), point p at (0, 0), constrain { a: horizontal(base) } }
        extrude other { profile: on, up_to: base.side(base.top), body: slab }
        extrude free { profile: on, distance: base, body: new "x" }
        fillet f1 { edges: free.edges(end) + edge_between(free.end, free.inside(base.start)), radius: 1 }
        fillet f2 { edges: edge_between(f1.face(edge_between(base.end, free.end)), free.end), radius: 1 }
        fillet f3 { edges: intersection_edges(base), radius: base }
        hole h1 { face: free.side(base.top), at: centers_of(base.end) }
        shell sh { open_faces: [free.end, h1.bore[0]], only_bodies_of: base }
        combine c1 { op: union, target: slab, tools: [x] }
        combine c2 { op: union, target: x, tools: [free, slab] }
        export spots = centers_of(base.end)
        cut k { profile: base, depth: through }
    }"#;
    let expected = ["on", "other", "f1", "f2", "f3", "h1", "sh", "c1", "c2", "spots", "k"];
    assert_eq!(users(text, "base"), expected);
    assert_eq!(users(text, "h1"), ["sh"]);
    assert_eq!(users(text, "s"), ["base"]);
    assert_eq!(users(text, "nope"), [""; 0]);
    assert_eq!(users(SPOOL, "plate"), ["merge_axle"]);
    assert_eq!(users(BOX, "bosses"), ["inserts", "insert_positions"]);
    assert_eq!(users(LID, "top"), ["lip_outline", "screws"]);
}

#[test]
fn fresh_names_are_free() {
    let text = r#"part "F" {
        use "box.part" as n1
        params { n2 = 5 }
        sketch n3 { plane: XY, point p1 at (0, 0), path { start (0, 0), line p2 to (1, 1) }
            repeat p3 { item rect p4 { center: (0, 0) }, at: [(0, 0)] }
            construction circle p5 { center: (0, 0) }
            constrain { p6: horizontal(p2) } }
        extrude n4 { body: new "n5" }
        export n6 = [(0, 0)]
    }"#;
    assert_eq!(fresh_name(text, None, "n"), "n7");
    assert_eq!(fresh_name(text, Some("n3"), "p"), "p7");
    assert_eq!(fresh_name(text, Some("n3"), "n"), "n1");
    assert_eq!(fresh_name(text, None, "p"), "p1");
}
