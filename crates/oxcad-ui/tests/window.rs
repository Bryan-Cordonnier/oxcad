//! What already exists in a part, seen and changed in the real window.

mod common;

use common::Window;
use egui::{Key, Modifiers, PointerButton, Pos2, vec2};
use oxcad_model::{FeatureKind, Part};
use oxcad_ui::scene::Selection;
use oxcad_ui::session::Target;
use oxcad_ui::words::Lang;
use std::fs;
use std::path::PathBuf;

const BRACKET: &str = include_str!("../../../examples/equerre.part");
/// A sketch with dimensions.
const PLATE: &str = r#"part "Plate" {
    params { h_out = 30 }
    sketch outline {
        plane: XY
        point origin at (0, 0)
        point p2 near (41, 1)
        point p3 near (39, 29)
        line bottom from origin to p2
        line right from p2 to p3
        line back from p3 to origin
        constrain {
            flat: horizontal(bottom)
            wide: length(bottom, 40)
            high: distance(p3, bottom, h_out)
            corner: angle(bottom, right, 90)
        }
    }
    extrude base_block { profile: outline, distance: 4 }
}
"#;
/// Every other kind of function. The quarter of a ring is a body of its own until the last one.
const SHAPES: &str = r#"part "Shapes" {
    params { h_box = 20 }
    sketch outline {
        plane: XY
        path {
            start (-30, -20)
            line front to (30, -20)
            line right to (30, 20)
            line back to (-30, 20)
            line left close
        }
    }
    extrude box_block { profile: outline, distance: h_box }
    shell hollow { open_faces: [box_block.end], thickness: 2 }
    sketch post_spot { plane: XY circle ring { center: (10, 0), diameter: 8 } }
    extrude post_up { profile: post_spot, up_to: box_block.end }
    sketch port_spot { plane: XZ circle disc { center: (0, 10), diameter: 6 } }
    cut port { profile: port_spot, depth: through }
    hole pin { face: box_block.side(left), at: [(12, 0)], size: M3, fit: tap, depth: 1.5 }
    hole insert_top { face: post_up.end, at: centers_of(post_up.end), size: M3, fit: heat_insert }
    sketch knob_half {
        plane: XZ
        path {
            start (20, -5)
            line low to (28, -5)
            line outer to (28, 0)
            line high to (20, 0)
            line inner close
        }
    }
    revolve knob { profile: knob_half, axis: Z, angle: 40, body: new "knob_body" }
    combine all_in { op: union, target: box_block, tools: [knob_body] }
    fillet root { edges: intersection_edges(all_in), radius: 0.5 }
}
"#;
#[test]
fn a_whole_edit() {
    let mut w = Window::new("edit", BRACKET);
    w.capture("01-part");

    // The number typed must not be lost when ✔ is clicked without Enter.
    w.double_click("Chanfrein 1");
    w.type_in("Largeur", "0,4");
    w.click("✔ Terminé");
    assert_eq!(w.text(), BRACKET.replace("distance: 0.6", "distance: 0.4"));
    assert!(w.harness.state().session.editing.is_none());
    w.click("Annuler");
    assert_eq!(w.text(), BRACKET);
    w.click("Rétablir");
    assert_ne!(w.text(), BRACKET);
    w.click("Annuler");

    w.double_click("Congé 1");
    w.type_in("Rayon", "5");
    w.harness.key_press(Key::Enter);
    w.settle();
    w.capture("02-question");
    w.click("Changer « Inner fillet radius » partout : 5 mm");
    assert_eq!(w.text(), BRACKET.replace("inner_r = 6 ", "inner_r = 5 "));
    w.click("✖ Annuler");
    assert_eq!(w.text(), BRACKET);

    w.double_click("Paramètres (4)");
    w.type_in("Inner fillet radius", "60");
    // Another function: the number typed counts too.
    w.double_click("Trous 1");
    assert_eq!(w.harness.state().session.editing.as_ref().unwrap().target, Target::Feature("leg_holes".into()));
    assert!(w.harness.state().session.build_error.is_some());
    w.capture("03-wrong-dimension");

    w.click("Thème clair");
    w.click("English");
    w.capture("04-light-english");
}

#[test]
fn turning_and_choosing() {
    let mut w = Window::new("view", BRACKET);
    let place = w.click_until(|s| matches!(s, Selection::Face(_)));
    w.capture("05-face");
    // From the part, a left drag does not turn: the same face stays under the cursor.
    let chosen = w.harness.state().session.selection.clone();
    w.drag(place, place + vec2(60., 20.), PointerButton::Primary);
    w.harness.state_mut().session.selection = None;
    w.harness.drag_at(place);
    w.harness.drop_at(place);
    w.harness.run();
    assert_eq!(w.harness.state().session.selection, chosen);

    w.click_until(|s| matches!(s, Selection::Edge(_)));
    w.capture("06-edge");
    w.drag(place, place + vec2(160., 50.), PointerButton::Middle);
    w.capture("07-turned");
    // Beside the part.
    let beside = Pos2::new(285., 400.);
    w.drag(beside, beside + vec2(-10., 90.), PointerButton::Primary);
    w.harness.hover_at(Pos2::new(700., 300.));
    w.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0., 8.),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    w.harness.run();
    w.capture("08-zoomed");
    w.harness.key_press(Key::F);
    w.harness.run();
    w.capture("09-show-all");
}

#[test]
fn a_dimension_of_a_sketch() {
    let mut w = Window::new("sketch", PLATE);
    w.double_click("Esquisse 1");
    w.type_in("Cote 1 · Longueur", "50");
    w.type_in("Cote 3 · Angle", "80");
    w.harness.key_press(Key::Enter);
    w.settle();
    assert_eq!(w.text(), PLATE.replace("(bottom, 40)", "(bottom, 50)").replace("right, 90", "right, 80"));
    assert!(w.harness.state().session.is_up_to_date());
    w.capture("21-sketch");
}

#[test]
fn the_other_functions() {
    let mut w = Window::new("shapes", SHAPES);
    let error = w.harness.state().session.build_error.clone();
    assert!(error.is_none(), "{error:?}");
    w.capture("22-shapes");
    for (function, field, value, before, after) in [
        ("Coque 1", "Épaisseur", "3", "thickness: 2", "thickness: 3"),
        ("Révolution 1", "Angle", "60", "angle: 40", "angle: 60"),
        ("Trous 1", "Profondeur", "1", "depth: 1.5", "depth: 1"),
    ] {
        w.double_click(function);
        w.type_in(field, value);
        w.harness.key_press(Key::Enter);
        w.settle();
        assert_eq!(w.text(), SHAPES.replace(before, after));
        w.click("✖ Annuler");
        assert_eq!(w.text(), SHAPES);
    }
    w.double_click("Trous 2");
    w.capture("23-insert");
    drop(w);

    let end = SHAPES.find("    combine").unwrap();
    let w = Window::new("pieces", &(SHAPES[..end].to_string() + "}\n"));
    assert!(w.words().iter().any(|t| t == "La pièce est en 2 morceaux séparés."), "{:?}", w.words());
}

/// What a sketch still needs is said without a technical word.
#[test]
fn missing_dimensions() {
    let missing = PLATE.replace("            wide: length(bottom, 40)\n", "");
    let extra = PLATE.replace("flat: horizontal(bottom)", "flat: horizontal(bottom)\n again: horizontal(bottom)");
    for (i, (text, words)) in [
        (PLATE, "Il ne manque aucune cote."),
        (&missing, "Il manque 1 cote."),
        (&extra, "Il ne manque aucune cote. 1 indication est en trop, sans gravité."),
    ]
    .into_iter()
    .enumerate()
    {
        let mut w = Window::new(&format!("missing-{i}"), text);
        w.double_click("Esquisse 1");
        assert!(w.words().iter().any(|t| t == words), "{:?}", w.words());
        w.capture(&format!("3{i}-missing"));
    }
}

#[test]
fn a_file_changed_elsewhere_asks() {
    let mut w = Window::new("elsewhere", BRACKET);
    let theirs = BRACKET.replace("w = 30", "w = 31");
    fs::write(&w.part, &theirs).unwrap();
    w.double_click("Chanfrein 1");
    w.type_in("Largeur", "0,4");
    w.click("✔ Terminé");
    assert_eq!(w.text(), theirs);
    w.capture("20-changed-elsewhere");
    w.click("Enregistrer ma version");
    assert_eq!(w.text(), BRACKET.replace("distance: 0.6", "distance: 0.4"));
}

/// Decision of 21/12: no code, reference or internal name on the screen. `part` is `None` when it cannot be read.
fn is_internal(word: &str, part: Option<&Part>) -> bool {
    let mut names: Vec<String> = Vec::new();
    if let Some(p) = part {
        names.extend(p.params.iter().map(|x| x.name.clone()));
        for f in &p.features {
            names.push(f.name.clone());
            if let FeatureKind::Sketch(s) = &f.kind {
                let inside = s.points.iter().map(|x| &x.name).chain(s.curves.iter().map(|x| &x.name));
                let inside = inside.chain(s.constraints.iter().map(|x| &x.name)).chain(s.rects.iter().map(|x| &x.name));
                // One letter is also a French word: "a", "c".
                names.extend(inside.filter(|n| n.len() > 1).cloned());
            }
        }
    }
    // Plain words of the window ("First wall") or of the comments of the examples, which are also names there.
    names.retain(|n| !["wall", "axle", "plate"].contains(&n.as_str()));
    // Comments are the words of the user, `Profile` or `Width` in them is no leak: compare exact words.
    let leak = word.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| names.iter().any(|n| n == w));
    leak || ["_", "`", "E0", "side(", "edge_between", ".part", "{", ";", "["].iter().any(|c| word.contains(c))
}

/// Opens the settings of everything, in both languages.
fn check_words(w: &mut Window) {
    let part = w.harness.state().session.part().cloned();
    let features = part.iter().flat_map(|p| &p.features).map(|f| Target::Feature(f.name.clone()));
    for target in features.chain([Target::Params]) {
        for lang in [Lang::Fr, Lang::En] {
            let app = w.harness.state_mut();
            app.lang = lang;
            app.session.edit(target.clone());
            w.harness.run();
            let words = w.words();
            assert!(words.len() > 8, "{words:?}");
            for word in &words {
                assert!(!is_internal(word, part.as_ref()), "{:?}, {target:?}, {lang:?}: {word:?}", w.part);
            }
        }
    }
    // Every face and edge, in words too.
    let Some(scene) = w.harness.state().session.scene.clone() else { return };
    for lang in [Lang::Fr, Lang::En] {
        let faces = scene.face_names.iter().map(|f| scene.names.face(lang, f));
        let edges = scene.edge_queries.iter().flatten().map(|e| scene.names.edge(lang, e));
        for word in faces.chain(edges) {
            assert!(!is_internal(&word, part.as_ref()), "{:?}: {word:?}", w.part);
        }
    }
}

#[test]
fn nothing_internal_on_the_screen() {
    let cases = [
        BRACKET,
        PLATE,
        SHAPES,
        &PLATE.replace("length(bottom, 40)", "length(bottom, 0)"),
        &BRACKET.replace("inner_r = 6", "inner_r = 60"),
        &BRACKET.replacen("(0, -8)", "(90, -8)", 1),
        &BRACKET.replace("leg = 50", "leg = 50 / 0"),
        "part \"P\" { x",
    ];
    for (i, text) in cases.into_iter().enumerate() {
        let mut w = Window::new(&format!("words-{i}"), text);
        check_words(&mut w);
        w.capture(&format!("1{i}-words"));
    }
}

#[test]
fn the_examples_open() {
    let examples = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"));
    let folder = std::env::temp_dir().join(format!("oxcad-examples-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    for (i, name) in ["equerre", "box", "lid", "spool_holder"].into_iter().enumerate() {
        // The lid reads the box beside it.
        for file in ["box.part".to_string(), format!("{name}.part")] {
            fs::copy(examples.join(&file), folder.join(&file)).unwrap();
        }
        let mut w = Window::open(folder.join(format!("{name}.part")));
        let session = &w.harness.state().session;
        assert!(session.is_up_to_date(), "{name}: {:?}", session.build_error);
        assert_eq!(session.scene.as_ref().unwrap().report.pieces, 1, "{name}");
        w.capture(&format!("5{i}-{name}"));
        check_words(&mut w);
        let last = w.harness.state().session.part().unwrap().features.last().unwrap().name.clone();
        w.harness.state_mut().lang = Lang::Fr;
        w.harness.state_mut().session.edit(Target::Feature(last));
        w.harness.run();
        w.capture(&format!("5{i}-{name}-settings"));
        assert_eq!(w.text(), fs::read_to_string(examples.join(format!("{name}.part"))).unwrap());
    }
    fs::remove_dir_all(&folder).unwrap();
}
