//! Drawing a sketch with the mouse, in the real window.

mod common;

use common::{PLATE, Window};
use egui::{Key, PointerButton, vec2};
use oxcad_model::{ConstraintKind, SketchCurveKind};
use oxcad_ui::session::Target;
use oxcad_ui::sketching::{self, Element};
use oxcad_ui::words::Lang;

const EMPTY: &str = "part \"New\" {\n    sketch sketch1 { plane: XY }\n}\n";
const BLOCK: &str = r#"part "Block" {
    sketch sketch1 {
        plane: XY
        rect r { center: (0, 0), size: (80, 50) }
    }
    extrude extrude1 { profile: sketch1, distance: 20 }
    sketch sketch2 { plane: face(extrude1.side(r.bottom)) }
}
"#;

fn open(test: &str, text: &str, sketch: &str) -> Window {
    let mut w = Window::new(test, text);
    w.double_click(sketch);
    assert!(w.harness.state().sketching.as_ref().unwrap().board.is_some(), "the view faces the sketch");
    w
}

/// What is on the disk loads and builds, and the open drawing is the one of the rebuild.
fn check_part(w: &mut Window) {
    w.settle();
    let text = w.text();
    let part = oxcad_lang::load(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    let build = oxcad_engine::build(&part).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    let s = w.harness.state().sketching.as_ref().unwrap();
    let built = build.sketches.iter().find(|b| b.name == s.sketch).unwrap();
    let drawn = &s.drawing.as_ref().unwrap().sketch;
    for (a, b) in built.sketch.points.iter().zip(&drawn.points) {
        assert!(sketching::distance(a.at, b.at) < 1e-6, "{a:?} {b:?}");
    }
    w.check_shown("drawing");
}

fn freedom(w: &Window) -> usize {
    w.harness.state().sketching.as_ref().unwrap().drawing.as_ref().unwrap().freedom
}

fn is_closed(w: &Window) -> bool {
    w.harness.state().sketching.as_ref().unwrap().drawing.as_ref().unwrap().open.is_none()
}

fn says(w: &Window, words: &str) {
    assert!(w.words().iter().any(|t| t.contains(words)), "{words}: {:?}", w.words());
}

#[test]
fn a_closed_outline_with_its_dimensions() {
    let mut w = open("outline", EMPTY, "Esquisse 1");
    w.capture("60-empty-sketch");
    w.click("Ligne");
    // Faster than any rebuild.
    for p in [[0., 0.], [40., 0.], [40., 25.], [0., 25.]] {
        w.click_sketch(p);
    }
    assert!(!is_closed(&w));
    w.harness.hover_at(w.on_sketch([0., 10.]));
    w.harness.run();
    w.capture("61-next-line");
    w.click_sketch([0., 0.]);
    assert!(w.harness.state().sketching.as_ref().unwrap().element.is_none(), "the chain ends on its first point");
    check_part(&mut w);
    let sketch = w.sketch();
    assert_eq!((sketch.points.len(), sketch.curves.len(), sketch.constraints.len()), (4, 4, 4));
    assert!(is_closed(&w));
    assert_eq!(freedom(&w), 2);

    w.harness.key_press(Key::Escape);
    w.harness.run();
    w.click("Cote");
    w.click_sketch([20., 0.]);
    w.capture("62-dimension-field");
    w.type_number("50");
    w.click_sketch([50., 12.]);
    w.type_number("30");
    check_part(&mut w);
    assert_eq!(freedom(&w), 0);
    w.harness.key_press(Key::Escape);
    w.harness.run();
    says(&w, "Il ne manque aucune cote.");
    says(&w, "Le contour est fermé.");
    w.capture("63-defined");

    // Too much, wrong or impossible: refused with the true reason, and the part does not change.
    let before = w.text();
    w.click("Cote");
    w.click_sketch([25., 30.]);
    w.type_number("60");
    says(&w, "se contredisent");
    w.capture("64-refused");
    w.harness.key_press(Key::Escape);
    for (typed, reason) in [
        ("0", "0 mm : la cote doit être plus grande que 0."),
        ("-4", "-4 mm : la cote doit être plus grande que 0."),
        ("200000", "200000 mm : c'est au plus 100000 mm."),
        ("abc", "pas un nombre"),
    ] {
        w.open_number("50");
        w.type_number(typed);
        says(&w, reason);
        assert_eq!(w.text(), before, "{typed}");
    }
    w.open_number("50");
    w.type_number("45");
    assert_ne!(w.text(), before);
    w.click("Annuler");
    assert_eq!(w.text(), before);

    // Escape goes up: the tool, then the sketch.
    w.harness.key_press(Key::Escape);
    w.harness.run();
    assert!(w.harness.state().sketching.as_ref().unwrap().tool.is_none());
    w.harness.key_press(Key::Escape);
    w.harness.run();
    assert!(w.harness.state().sketching.is_none());
}

#[test]
fn a_rectangle_a_circle_and_an_arc() {
    let mut w = open("shapes", EMPTY, "Esquisse 1");
    w.click("Rectangle");
    w.click_sketch([-40., -20.]);
    w.click_sketch([0., 20.]);
    check_part(&mut w);
    assert_eq!((freedom(&w), is_closed(&w)), (4, true));
    w.click("‹ Esquisse 1");
    w.click("Cercle");
    w.click_sketch([-20., 0.]);
    w.harness.hover_at(w.on_sketch([-10., 0.]));
    w.harness.run();
    w.capture("65-circle");
    w.click_sketch([-10., 0.]);
    check_part(&mut w);
    let with_circle = w.text();
    w.click("‹ Esquisse 1");
    w.click("Arc");
    w.click_sketch([15., 0.]);
    w.click_sketch([35., 0.]);
    w.click_sketch([25., 10.]);
    check_part(&mut w);
    assert!(!is_closed(&w));
    let arc = w.sketch().curves.last().unwrap().kind.clone();
    assert!(matches!(arc, SketchCurveKind::Arc { ccw: true, .. }), "{arc:?}");

    w.click("‹ Esquisse 1");
    w.click("Cote");
    w.click_sketch([-20., 10.]);
    w.type_number("12");
    w.click_sketch([25., 10.]);
    w.type_number("11");
    check_part(&mut w);
    let kinds: Vec<_> = w.sketch().constraints.into_iter().map(|c| c.kind).collect();
    assert!(kinds.iter().any(|k| matches!(k, ConstraintKind::Diameter { .. })));
    assert!(kinds.iter().any(|k| matches!(k, ConstraintKind::Radius { .. })));
    w.click("‹ Esquisse 1");
    w.capture("66-shapes");

    // Chosen, then removed with all that holds on to it; undo brings the same bytes back.
    let before = w.text();
    w.click_sketch([-20., 6.]);
    assert_eq!(w.harness.state().sketching.as_ref().unwrap().selected.len(), 1);
    w.capture("67-chosen");
    w.harness.key_press(Key::Delete);
    w.harness.run();
    check_part(&mut w);
    assert!(!w.sketch().curves.iter().any(|c| matches!(c.kind, SketchCurveKind::Circle { .. })));
    w.click("Annuler");
    assert_eq!(w.text(), before);
    for _ in 0..3 {
        w.click("Annuler");
    }
    assert_eq!(w.text(), with_circle, "one step for each element");
}

#[test]
fn pulling_a_point() {
    let mut w = open("pull", EMPTY, "Esquisse 1");
    w.click("Rectangle");
    w.click_sketch([0., 0.]);
    w.click_sketch([40., 25.]);
    w.settle();
    w.harness.key_press(Key::Escape);
    w.harness.run();
    let before = w.text();
    let (from, to) = (w.on_sketch([40., 25.]), w.on_sketch([30., 45.]));
    w.drag(from, to, PointerButton::Primary);
    check_part(&mut w);
    let points = &w.harness.state().sketching.as_ref().unwrap().drawing.as_ref().unwrap().sketch.points;
    assert!(points.iter().any(|p| sketching::distance(p.at, [30., 45.]) < 0.5), "{points:?}");
    assert_eq!(freedom(&w), 2, "it is still a rectangle");
    w.capture("68-pulled");
    w.click("Annuler");
    assert_eq!(w.text(), before, "one step");

    // The origin does not move, and says why. The view does not turn either.
    let origin = w.on_sketch([0., 0.]);
    w.drag(origin, origin + vec2(60., -40.), PointerButton::Primary);
    assert_eq!(w.text(), before);
    says(&w, "position exacte");
    assert_eq!(w.on_sketch([0., 0.]), origin);
    // From an empty place, the view turns as it does elsewhere.
    let far = w.on_sketch([40., 25.]);
    let beside = w.on_sketch([-15., -15.]);
    w.drag(beside, beside + vec2(40., 30.), PointerButton::Primary);
    assert_ne!(w.on_sketch([40., 25.]), far);
    w.capture("69-turned");
    // A tool draws from there, and `F` looks straight at the sketch again.
    w.click("Cercle");
    w.click_sketch([20., 10.]);
    w.click_sketch([25., 10.]);
    check_part(&mut w);
    assert_eq!(w.sketch().curves.len(), 5);
    w.harness.key_press(Key::F);
    w.harness.run();
    let (a, b) = (w.on_sketch([0., 0.]), w.on_sketch([40., 0.]));
    assert!((a.y - b.y).abs() < 0.1 && b.x > a.x);
}

#[test]
fn relations_between_lines() {
    let mut w = open("relations", EMPTY, "Esquisse 1");
    w.click("Ligne");
    for p in [[-40., -20.], [10., -15.], [15., 25.]] {
        w.click_sketch(p);
    }
    w.harness.key_press(Key::Escape);
    w.harness.key_press(Key::Escape);
    w.harness.run();
    w.click("Horizontal");
    w.click_sketch([-15., -17.5]);
    w.click("Perpendiculaire");
    w.click_sketch([-15., -17.5]);
    w.click_sketch([12.5, 5.]);
    check_part(&mut w);
    let kinds: Vec<_> = w.sketch().constraints.into_iter().map(|c| c.kind).collect();
    assert!(
        matches!(kinds[..], [ConstraintKind::Horizontal { .. }, ConstraintKind::Perpendicular { .. }]),
        "{kinds:?}"
    );
    // Said already.
    let before = w.text();
    w.click("Vertical");
    w.click_sketch([12.5, 5.]);
    assert_eq!(w.text(), before);
    says(&w, "l'impose déjà");
    w.capture("70-relations");
}

#[test]
fn on_a_face_and_unfinished() {
    let mut w = open("face", BLOCK, "Esquisse 2");
    w.capture("71-on-a-face");
    w.click("Ligne");
    for p in [[-20., 4.], [20., 4.], [20., 14.]] {
        w.click_sketch(p);
    }
    check_part(&mut w);
    let text = w.text();
    assert_eq!((w.sketch().curves.len(), is_closed(&w)), (2, false));
    drop(w);

    let mut w = open("face-again", &text, "Esquisse 2");
    says(&w, "Le contour n'est pas fermé.");
    w.capture("72-unfinished-again");
    w.click("Ligne");
    w.click_sketch([20., 14.]);
    w.click_sketch([-20., 4.]);
    w.harness.key_press(Key::Escape);
    w.harness.run();
    check_part(&mut w);
    assert_eq!((w.sketch().points.len(), is_closed(&w)), (3, true));
    w.click("‹ Esquisse 2");
    w.click("✔ Terminer l'esquisse");
    assert!(w.harness.state().session.can_export());
}

/// What was written by hand is shown too, and its numbers can be changed on the drawing.
#[test]
fn a_sketch_that_exists() {
    let mut w = open("exists", PLATE, "Esquisse 1");
    w.capture("73-exists");
    w.open_number("40");
    w.capture("74-number-open");
    w.type_number("55");
    assert_eq!(w.text(), PLATE.replace("(bottom, 40)", "(bottom, 55)"));
    // Escape forgets what is typed, and stays in the sketch.
    w.open_number("55");
    w.harness.key_press(Key::Escape);
    w.harness.run();
    assert!(w.harness.state().sketching.is_some());
    assert_eq!(w.text(), PLATE.replace("(bottom, 40)", "(bottom, 55)"));
    // Against the others: refused, with the reason.
    let before = w.text();
    w.type_in("Cote 1 · Longueur", "200000");
    w.harness.key_press(Key::Enter);
    w.settle();
    assert_eq!(w.text(), before);
    assert!(sketching::note_words(w.harness.state()).is_some());

    // One window at a time.
    drop(w);

    let mut w = open("exact", BLOCK, "Esquisse 1");
    w.capture("75-exact");
    w.open_number("80");
    w.type_number("70");
    assert_eq!(w.text(), BLOCK.replace("(80, 50)", "(70, 50)"));
}

#[test]
fn nothing_internal_while_drawing() {
    let mut w = open("words", PLATE, "Esquisse 1");
    for lang in [Lang::Fr, Lang::En] {
        w.harness.state_mut().lang = lang;
        for tool in 0..sketching::tools(w.harness.state()).len() - 1 {
            sketching::choose(w.harness.state_mut(), tool);
            w.harness.run();
            w.check_shown(&format!("tool {tool}"));
            // Halfway through, over a line.
            w.click_sketch([20., 0.]);
            w.check_shown(&format!("tool {tool}, started"));
        }
        sketching::choose(w.harness.state_mut(), 0);
        w.click_sketch([45., 20.]);
        let started = &w.harness.state().sketching.as_ref().unwrap().element;
        assert!(matches!(started, Some(Element::From { .. })));
        w.harness.key_press(Key::Escape);
        w.harness.key_press(Key::Escape);
        w.harness.run();
    }
    w.click("Light theme");
    w.capture("76-light");
    let last = sketching::tools(w.harness.state()).len() - 1;
    sketching::choose(w.harness.state_mut(), last);
    assert!(w.harness.state().sketching.is_none());
    // The other functions still open their settings.
    w.double_click("Extrusion 1");
    assert_eq!(w.harness.state().session.editing.as_ref().unwrap().target, Target::Feature("base_block".into()));
}
