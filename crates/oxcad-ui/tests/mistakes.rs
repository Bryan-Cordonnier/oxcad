//! What a beginner does wrong, and what goes wrong around the window: nothing is lost, and the reason told is the
//! true one.

mod common;

use common::{PLATE, SIZE, Window};
use egui::{Key, Pos2, ViewportEvent, ViewportId, vec2};
use oxcad_model::{ConstraintKind, Frame, Point2, SketchCurveKind};
use oxcad_ui::app::App;
use oxcad_ui::creating::{self, Fit, Tool};
use oxcad_ui::scene::{Hit, Selection};
use oxcad_ui::sketching::{self, Element};
use oxcad_ui::words::Lang;
use std::fs;
use std::time::{Duration, Instant};

const EMPTY: &str = "part \"New\" {\n    sketch sketch1 { plane: XY }\n}\n";
const BLOCK: &str = r#"part "Block" {
    sketch sketch1 {
        plane: XY
        rect r { center: (0, 0), size: (80, 50) }
    }
    extrude extrude1 { profile: sketch1, distance: 20 }
}
"#;
/// A slanted side, a pocket, a bevel and a rounded edge.
const FACES: &str = r#"part "Faces" {
    sketch outline {
        plane: XY
        path {
            start (-30, -20)
            line front to (30, -20)
            line right to (30, 20)
            line slant to (0, 35)
            line rear to (-30, 20)
            line left close
        }
    }
    extrude base { profile: outline, distance: 20 }
    sketch pocket {
        plane: face(base.end)
        rect r { center: (-8, 0), size: (24, 20) }
    }
    cut pit { profile: pocket, depth: 8 }
    chamfer bevel { edges: edge_between(base.side(right), base.end), distance: 5 }
    fillet soft { edges: edge_between(base.side(left), base.end), radius: 3 }
}
"#;
/// The middle of the view.
const MIDDLE: Pos2 = Pos2::new(590., 412.);

fn open(test: &str, text: &str) -> Window {
    let mut w = Window::new(test, text);
    w.double_click("Esquisse 1");
    assert!(app(&w).sketching.as_ref().unwrap().board.is_some(), "the view faces the sketch");
    w
}

fn app(w: &Window) -> &App {
    w.harness.state()
}

fn has(w: &Window, words: &str) -> bool {
    w.words().iter().any(|t| t.contains(words))
}

fn says(w: &Window, words: &str) {
    assert!(has(w, words), "{words}: {:?}", w.words());
}

fn escape(w: &mut Window, times: usize) {
    for _ in 0..times {
        w.harness.key_press(Key::Escape);
        w.harness.run();
    }
}

/// Rests the mouse on a button, long enough for its explanation.
fn rest_on(w: &mut Window, label: &str) {
    w.button(label).hover();
    w.harness.run_steps(60);
}

fn text(w: &Window) -> String {
    app(w).session.document.as_ref().unwrap().text().to_string()
}

fn middle(w: &Window, curve: usize) -> Point2 {
    sketching::middle(&app(w).sketching.as_ref().unwrap().drawing.as_ref().unwrap().sketch, curve)
}

fn check_part(w: &mut Window) {
    w.settle();
    let part = oxcad_lang::load(&w.text()).unwrap_or_else(|e| panic!("{e:?}\n{}", w.text()));
    oxcad_engine::build(&part).unwrap_or_else(|e| panic!("{e:?}\n{}", w.text()));
    w.check_shown("drawing");
}

fn volume(w: &Window) -> f64 {
    app(w).session.scene.as_ref().unwrap().report.volume
}

fn undo_all(w: &mut Window) {
    while app(w).session.document.as_ref().unwrap().can_undo() {
        w.harness.state_mut().session.undo();
        w.harness.run();
    }
    w.settle();
}

/// A number being typed on the drawing needs room: without it, the window crashed.
#[test]
fn a_window_made_tiny() {
    let mut w = open("tiny", PLATE);
    w.click("Cote");
    w.click_sketch([20., 0.]);
    for size in [[1000_f32, 640.], [900., 600.], [660., 480.], [500., 300.], [200., 120.], [40., 40.]] {
        w.harness.set_size(size.into());
        w.harness.run();
        w.capture(&format!("hunt-size-{}", size[0]));
    }
    w.harness.set_size(SIZE.into());
    w.harness.run();
    let element = &app(&w).sketching.as_ref().unwrap().element;
    assert!(matches!(element, Some(Element::Measure { .. })), "{element:?}");
    escape(&mut w, 3);
    w.settle();
    w.click("Extrusion");
    for size in [[900_f32, 600.], [200., 120.], [40., 40.]] {
        w.harness.set_size(size.into());
        w.settle();
    }
    w.harness.set_size(SIZE.into());
    w.settle();
    assert_eq!(w.text(), PLATE);
}

#[test]
fn a_file_that_disappears_takes_nothing_with_it() {
    let mut w = open("gone", PLATE);
    fs::remove_file(&w.part).unwrap();
    w.click("Cercle");
    w.click_sketch([45., 20.]);
    w.click_sketch([47., 20.]);
    w.settle();
    assert!(app(&w).session.save_error.is_some() && text(&w).contains("circle c1"), "{}", text(&w));
    w.capture("hunt-gone");
    w.click("Reprendre le fichier du disque");
    says(&w, "Impossible d'ouvrir");
    assert!(text(&w).contains("circle c1"), "{}", text(&w));
    w.click("Enregistrer ma version");
    assert!(w.text().contains("circle c1"));
    if app(&w).sketching.is_some() {
        w.click("✔ Terminer l'esquisse");
    }
    let session = &app(&w).session;
    assert!(session.can_export(), "the whole part is shown again: {:?}", session.build_error);
}

#[test]
fn closing_on_unsaved_work_is_told_once() {
    let mut w = open("close", PLATE);
    let close = |w: &mut Window| {
        w.harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
        w.harness.step();
        w.harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.clear();
        w.harness.run();
    };
    // A dimension typed and not entered yet.
    w.click("Cote");
    w.click_sketch(middle(&w, 2));
    w.field("mm").type_text("48");
    w.harness.run();
    escape(&mut w, 1);
    fs::remove_file(&w.part).unwrap();
    w.click("‹ Esquisse 1");
    w.click("Cercle");
    w.click_sketch([45., 20.]);
    w.click_sketch([47., 20.]);
    assert!(!has(&w, "Fermez encore une fois"));
    close(&mut w);
    says(&w, "Fermez encore une fois");
    w.click("Enregistrer ma version");
    assert!(!has(&w, "Fermez encore une fois"));
}

/// Closed at once, while the part rebuilds.
#[test]
fn closing_during_a_rebuild() {
    let mut w = open("closing", PLATE);
    w.open_number("40");
    w.field("mm").type_text("44");
    w.harness.step();
    w.harness.key_press(Key::Enter);
    w.harness.step();
    let path = w.part.clone();
    let kept = path.with_extension("kept");
    fs::hard_link(&path, &kept).unwrap();
    drop(w);
    let text = fs::read_to_string(&kept).unwrap();
    fs::remove_file(kept).unwrap();
    assert_eq!(text, PLATE.replace("(bottom, 40)", "(bottom, 44)"));
}

/// The reason was always "greater than 0".
#[test]
fn too_far_is_said_so() {
    let mut w = open("far", EMPTY);
    w.harness.state_mut().camera.scale = 1000.;
    w.harness.run();
    w.click("Ligne");
    w.click_sketch([0., 0.]);
    w.click_sketch([200000., 0.]);
    w.settle();
    w.capture("hunt-far");
    says(&w, "100000 mm");
    assert!(!has(&w, "plus grande que 0"), "{:?}", w.words());
    assert_eq!(w.text(), EMPTY);
    drop(w);

    let mut w = open("far-rect", BLOCK);
    w.open_number("80");
    w.type_number("300000");
    says(&w, "100000 mm");
    assert!(!has(&w, "plus grande que 0"), "{:?}", w.words());
    assert_eq!(w.text(), BLOCK);
    drop(w);

    let round = BLOCK.replace("rect r { center: (0, 0), size: (80, 50) }", "circle c { center: (0, 0), diameter: 10 }");
    let mut w = open("far-round", &round);
    w.open_number("Ø 10");
    w.type_number("1000000000");
    assert_eq!(w.text(), round);
    says(&w, "100000 mm");
}

/// Shown as 0, so it is 0.
#[test]
fn too_small_to_be_shown() {
    let mut w = open("small", PLATE);
    w.open_number("40");
    w.type_number("0,00001");
    assert_eq!(w.text(), PLATE);
    says(&w, "plus grande que 0");
}

#[test]
fn a_dimension_typed_then_a_click_elsewhere() {
    let mut w = open("typed-dimension", EMPTY);
    w.click("Ligne");
    w.click_sketch([0., 0.]);
    w.click_sketch([40., 0.]);
    escape(&mut w, 2);
    w.click("Cote");
    w.click_sketch([20., 0.]);
    w.field("mm").type_text("50");
    w.harness.run();
    w.click("✔ Terminer l'esquisse");
    assert!(w.text().contains(", 50)"), "{}", w.text());
    assert!(app(&w).sketching.is_none());

    // What cannot be is told, and stays there to be corrected.
    let before = w.text();
    w.double_click("Esquisse 1");
    w.click("Cote");
    w.click_sketch([25., 0.]);
    w.field("mm").type_text("0");
    w.harness.run();
    w.click("✔ Terminer l'esquisse");
    says(&w, "plus grande que 0");
    assert_eq!(w.text(), before);
    escape(&mut w, 1);
    // Only looked at: nothing is written.
    w.click_sketch([25., 0.]);
    w.click("✔ Terminer l'esquisse");
    assert!(app(&w).sketching.is_none());
    assert_eq!(w.text(), before);
}

/// The new dimension kept the keyboard: what was typed in the bar went in it.
#[test]
fn a_number_of_the_bar_while_a_dimension_is_set_up() {
    let mut w = open("two-fields", PLATE);
    w.click("Cote");
    w.click_sketch([20., 0.]);
    w.type_in("Cote 1 · Longueur", "55");
    w.harness.key_press(Key::Enter);
    w.settle();
    assert_eq!(w.text(), PLATE.replace("(bottom, 40)", "(bottom, 55)"));
}

#[test]
fn why_a_button_is_grey() {
    let broken = BLOCK.replace(
        "distance: 20 }\n",
        "distance: 20 }\n    fillet fillet1 { edges: edge_between(extrude1.side(r.right), extrude1.end), radius: 100 }\n",
    );
    let mut w = Window::new("grey-export", &broken);
    rest_on(&mut w, "Exporter en STL…");
    assert!(!has(&w, "pas encore de volume"), "{:?}", w.words());
    says(&w, "Corrigez d'abord l'erreur de la pièce.");
    drop(w);

    let mut w = Window::new("grey-add", BLOCK);
    w.click("Extrusion");
    w.type_in("Longueur", "0");
    w.settle();
    rest_on(&mut w, "✔ Ajouter");
    assert!(!has(&w, "ne sont pas complets"), "{:?}", w.words());
    drop(w);

    // Closed, but its lines cross; the second one in two equal halves.
    for corner in [20., 30.] {
        let mut w = open("grey-crossed", EMPTY);
        w.click("Ligne");
        for p in [[0., 0.], [40., 30.], [40., 0.], [0., corner], [0., 0.]] {
            w.click_sketch(p);
        }
        w.settle();
        escape(&mut w, 1);
        w.capture("hunt-crossed");
        says(&w, "ne forment pas un contour simple");
        w.click("✔ Terminer l'esquisse");
        rest_on(&mut w, "Extrusion");
        w.capture("hunt-crossed-extrude");
        assert!(!has(&w, "Dessinez d'abord une esquisse fermée."), "{:?}", w.words());
        says(&w, "la raison y est écrite");
    }
}

#[test]
fn escape_in_a_field_of_a_new_function() {
    let mut w = Window::new("escape-field", BLOCK);
    w.click("Trous");
    w.click_at(MIDDLE);
    w.settle();
    let holes = |w: &Window| app(w).creating.as_ref().unwrap().holes.clone();
    let before = holes(&w);
    assert_eq!(before.len(), 1);
    for typed in ["12,5", "abc"] {
        w.type_in("Le long", typed);
        assert_eq!(holes(&w)[0][0], typed);
        escape(&mut w, 1);
        assert_eq!(holes(&w), before);
    }
    escape(&mut w, 1);
    assert!(holes(&w).is_empty());
    w.click("✖ Annuler");
    w.click("Extrusion");
    w.type_in("Longueur", "50");
    escape(&mut w, 1);
    assert_eq!(app(&w).creating.as_ref().expect("still set up").size, "10");
    escape(&mut w, 1);
    assert!(app(&w).creating.is_none());
}

#[test]
fn another_part_waits_for_the_new_function() {
    let mut w = Window::new("unfinished", BLOCK);
    let documents = std::env::temp_dir().join(format!("oxcad-unfinished-{}", std::process::id()));
    w.harness.state_mut().documents = documents.clone();
    let (own, other) = (w.part.clone(), w.part.with_extension("other.part"));
    fs::write(&other, PLATE).unwrap();
    w.click("Extrusion");
    w.harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::N);
    w.settle();
    let is_new = documents.exists();
    let _ = fs::remove_dir_all(&documents);
    assert!(!is_new && app(&w).creating.is_some());
    says(&w, "Ajoutez ou annulez d'abord la fonction en cours.");
    w.harness.state_mut().open(&other);
    w.settle();
    assert!(app(&w).creating.is_some());
    assert_eq!(app(&w).session.document.as_ref().unwrap().path(), own);
    w.click("✖ Annuler");
    assert!(!has(&w, "Ajoutez ou annulez"), "{:?}", w.words());
    w.harness.state_mut().open(&other);
    w.settle();
    assert_eq!(text(&w), PLATE);
    fs::remove_file(other).unwrap();
}

#[test]
fn a_used_function_in_the_right_gender() {
    let bevel = "face(bevel.face(edge_between(base.side(right), base.end)))";
    let used = FACES.trim_end().strip_suffix('}').unwrap().to_string();
    let mut w = Window::new("gender", &format!("{used}    sketch on_bevel {{ plane: {bevel} }}\n}}\n"));
    assert!(app(&w).session.is_up_to_date(), "{:?}", app(&w).session.build_error);
    w.click("Chanfrein 1");
    w.harness.key_press(Key::Delete);
    w.settle();
    says(&w, "Impossible de supprimer Chanfrein 1 : utilisé par Esquisse 3.");
}

#[test]
fn relations_with_the_mouse() {
    let mut w = open("relations-2", EMPTY);
    w.click("Ligne");
    for line in [[[-40., -20.], [0., -18.]], [[-40., 0.], [10., 5.]]] {
        w.click_sketch(line[0]);
        w.click_sketch(line[1]);
        escape(&mut w, 1);
    }
    escape(&mut w, 1);
    w.click("Cercle");
    for [center, edge] in [[[30., -20.], [36., -20.]], [[30., 20.], [39., 20.]]] {
        w.click_sketch(center);
        w.click_sketch(edge);
    }
    escape(&mut w, 1);
    let kind = |w: &Window| w.sketch().constraints.last().unwrap().kind.clone();
    let solved = |w: &Window| app(w).sketching.as_ref().unwrap().drawing.as_ref().unwrap().sketch.clone();
    let line = |w: &Window, c: usize| {
        let s = solved(w);
        let SketchCurveKind::Line { start, end } = s.curves[c].kind else { panic!() };
        [s.points[start].at, s.points[end].at]
    };
    let direction = |w: &Window, c: usize| {
        let [a, b] = line(w, c);
        let length = sketching::distance(a, b);
        ([(b[0] - a[0]) / length, (b[1] - a[1]) / length], length)
    };
    let circle = |w: &Window, c: usize| {
        let s = solved(w);
        let SketchCurveKind::Circle { center, radius, .. } = s.curves[c].kind else { panic!() };
        (s.points[center].at, radius)
    };

    w.click("Parallèle");
    w.click_sketch(middle(&w, 0));
    w.click_sketch(middle(&w, 1));
    check_part(&mut w);
    assert!(matches!(kind(&w), ConstraintKind::Parallel { .. }));
    let (u, v) = (direction(&w, 0).0, direction(&w, 1).0);
    assert!((u[0] * v[1] - u[1] * v[0]).abs() < 1e-9);

    w.click("Égal");
    w.click_sketch(middle(&w, 0));
    w.click_sketch(middle(&w, 1));
    check_part(&mut w);
    assert!((direction(&w, 0).1 - direction(&w, 1).1).abs() < 1e-6);
    w.click_sketch(middle(&w, 2));
    w.click_sketch(middle(&w, 3));
    check_part(&mut w);
    assert!((circle(&w, 2).1 - circle(&w, 3).1).abs() < 1e-6);
    // A line and a circle are never equal.
    let before = w.text();
    w.click_sketch(middle(&w, 0));
    w.click_sketch(middle(&w, 3));
    says(&w, "ne va pas avec ces traits");
    assert_eq!(w.text(), before);
    w.capture("hunt-relations");

    w.click("Tangent");
    w.click_sketch(middle(&w, 1));
    w.click_sketch(middle(&w, 3));
    check_part(&mut w);
    assert!(matches!(kind(&w), ConstraintKind::Tangent { .. }), "{}", w.text());
    let ([a, _], (u, _), (center, radius)) = (line(&w, 1), direction(&w, 1), circle(&w, 3));
    let away = u[0] * (center[1] - a[1]) - u[1] * (center[0] - a[0]);
    assert!((away.abs() - radius).abs() < 1e-6, "{away} {radius}");
    w.capture("hunt-tangent");
    // Two circles.
    w.click_sketch(middle(&w, 2));
    w.click_sketch(middle(&w, 3));
    check_part(&mut w);
    let ((c, r), (d, s)) = (circle(&w, 2), circle(&w, 3));
    let apart = sketching::distance(c, d);
    assert!((apart - r - s).abs() < 1e-6 || (apart - (r - s).abs()).abs() < 1e-6, "{apart} {r} {s}");
    let last = w.text();
    w.click("Annuler");
    assert_ne!(w.text(), last);
    drop(w);

    // An arc that goes on from a line.
    let mut w = open("tangent-arc", EMPTY);
    w.click("Ligne");
    w.click_sketch([-40., 0.]);
    w.click_sketch([0., 2.]);
    escape(&mut w, 2);
    w.click("Arc");
    for p in [[0., 2.], [20., 22.], [16., 6.]] {
        w.click_sketch(p);
    }
    escape(&mut w, 1);
    assert_eq!(w.sketch().points.len(), 4, "they share a point: {}", w.text());
    w.click("Tangent");
    w.click_sketch(middle(&w, 0));
    w.click_sketch(middle(&w, 1));
    check_part(&mut w);
    let s = solved(&w);
    let SketchCurveKind::Arc { center, .. } = s.curves[1].kind else { panic!() };
    let ([_, end], (u, _), center) = (line(&w, 0), direction(&w, 0), s.points[center].at);
    let cosine = (u[0] * (center[0] - end[0]) + u[1] * (center[1] - end[1])) / sketching::distance(center, end);
    assert!(cosine.abs() < 1e-6, "{cosine}");
    w.capture("hunt-tangent-arc");
}

/// Turns the view so that this point of a face is the first thing under the middle of the view.
fn look_at(w: &mut Window, face: usize, point: [f32; 3], normal: [f64; 3]) -> bool {
    let scene = app(w).session.scene.clone().unwrap();
    let [x, y, z] = normal.map(|v| v as f32);
    let yaw = if x.hypot(y) < 1e-6 { 0.4 } else { y.atan2(x) };
    for pitch in [z.asin() * 0.95, 0.9, -0.9] {
        let camera = &mut w.harness.state_mut().camera;
        (camera.yaw, camera.pitch, camera.target, camera.scale) = (yaw, pitch, point, 0.12);
        if scene.pick_face(camera, [0., 0.]) == Some(face) {
            w.harness.run();
            return true;
        }
    }
    false
}

/// On every flat face, whatever its frame: a hole and a sketch are where they are clicked, an extrusion adds matter
/// and a cut removes some.
#[test]
fn every_flat_face() {
    let mut w = Window::new("faces", FACES);
    assert!(app(&w).session.is_up_to_date(), "{:?}", app(&w).session.build_error);
    w.capture("hunt-faces");
    let scene = app(&w).session.scene.clone().unwrap();
    let whole = volume(&w);
    let mut done = 0;
    for (face, name) in scene.face_names.iter().enumerate() {
        let name = name.to_string();
        let Some(Frame { normal, .. }) = scene.hole_frames[face] else { continue };
        if scene.select(Hit::Face(face)).is_none() {
            continue;
        }
        // The middle of its largest triangle.
        let corners = |t: usize| scene.mesh.triangles[t].map(|i| scene.mesh.positions[i as usize]);
        let area = |t: &usize| {
            let [a, b, c] = corners(*t);
            let [u, v] = [b, c].map(|p| [p[0] - a[0], p[1] - a[1], p[2] - a[2]]);
            let cross = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            cross.iter().map(|c| c * c).sum::<f32>()
        };
        let own = (0..scene.mesh.triangles.len()).filter(|t| scene.mesh.triangle_faces[*t] as usize == face);
        let largest = own.max_by(|a, b| area(a).total_cmp(&area(b))).unwrap();
        let [a, b, c] = corners(largest);
        let point: [f32; 3] = std::array::from_fn(|i| (a[i] + b[i] + c[i]) / 3.);

        // A hole.
        creating::start(w.harness.state_mut(), Tool::Hole);
        w.settle();
        assert!(look_at(&mut w, face, point, normal), "{name} is never seen");
        w.click_at(MIDDLE);
        let creating = w.harness.state_mut().creating.as_mut().unwrap();
        assert_eq!(creating.holes.len(), 1, "{name}: {:?}", creating.refusal);
        (creating.through, creating.size, creating.fit) = (false, "2".into(), Fit::Tap);
        w.harness.run();
        w.settle();
        assert!(creating::can_add(app(&w)), "{name}: {:?}", app(&w).session.build_error);
        w.click("✔ Ajouter");
        let drilled = app(&w).session.scene.clone().unwrap();
        assert!(drilled.report.volume < whole, "{name}");
        let bore = drilled.face_names.iter().position(|n| n.to_string() == "hole1.bore[0]").unwrap();
        let rims = drilled.mesh.triangles.iter().zip(&drilled.mesh.triangle_faces).filter(|t| *t.1 as usize == bore);
        let rims = rims.flat_map(|t| t.0.map(|i| drilled.mesh.positions[i as usize]));
        let depth = |p: &[f32; 3]| (0..3).map(|i| (p[i] - point[i]) * normal[i] as f32).sum::<f32>();
        let rim: Vec<_> = rims.filter(|p| depth(p).abs() < 1e-2).collect();
        assert!(!rim.is_empty(), "{name}");
        for i in 0..3 {
            let low = rim.iter().map(|p| p[i]).fold(f32::MAX, f32::min);
            let high = rim.iter().map(|p| p[i]).fold(f32::MIN, f32::max);
            assert!(((low + high) / 2. - point[i]).abs() < 0.3, "{name}: {low} {high} {point:?}");
        }
        undo_all(&mut w);
        assert_eq!(w.text(), FACES, "{name}");

        // A sketch: a circle drawn there.
        creating::start(w.harness.state_mut(), Tool::Sketch);
        w.settle();
        assert!(look_at(&mut w, face, point, normal), "{name} is never seen");
        w.click_at(MIDDLE);
        w.settle();
        let frame = app(&w).sketching.as_ref().unwrap_or_else(|| panic!("{name}")).frame.unwrap();
        let on = |axis: [f64; 3]| (0..3).map(|i| (f64::from(point[i]) - frame.origin[i]) * axis[i]).sum::<f64>();
        let at = [on(frame.x), on(frame.y)];
        w.click("Cercle");
        w.harness.state_mut().camera.scale = 0.05;
        w.harness.state_mut().camera.target = point;
        w.harness.run();
        w.click_sketch(at);
        w.click_sketch([at[0] + 1.2, at[1]]);
        w.settle();
        let s = app(&w).sketching.as_ref().unwrap().drawing.as_ref().unwrap().sketch.clone();
        let SketchCurveKind::Circle { center, radius, .. } = s.curves[0].kind else { panic!() };
        let [u, v] = s.points[center].at;
        let center = frame.point(u, v, 0.);
        assert!((0..3).all(|i| (center[i] - f64::from(point[i])).abs() < 0.8), "{name}: {center:?} {point:?}");
        w.click("✔ Terminer l'esquisse");
        let disc = std::f64::consts::PI * radius * radius;
        for (tool, direction, size, change) in [
            (Tool::Extrude, 0, "1", 1.),
            (Tool::Extrude, 2, "2", 1.),
            (Tool::Cut, 0, "1", -1.),
            (Tool::Cut, 2, "2", -1.),
        ] {
            creating::start(w.harness.state_mut(), tool);
            let creating = w.harness.state_mut().creating.as_mut().unwrap();
            assert_eq!(creating.sketch, "sketch1", "the sketch just drawn");
            (creating.direction, creating.size) = (direction, size.into());
            w.harness.run();
            w.settle();
            let error = &app(&w).session.build_error;
            assert!(error.is_none(), "{name}, {tool:?} {direction}: {error:?}");
            let changed = volume(&w) - whole;
            assert!((changed / (change * disc) - 1.).abs() < 1e-3, "{name}, {tool:?} {direction}: {changed} {disc}");
            w.click("✖ Annuler");
        }
        // Away from the matter: said.
        creating::start(w.harness.state_mut(), Tool::Cut);
        w.harness.state_mut().creating.as_mut().unwrap().direction = 1;
        w.harness.run();
        w.settle();
        if !name.starts_with("pit") {
            says(&w, "à côté de la matière");
        }
        w.click("✖ Annuler");
        undo_all(&mut w);
        assert_eq!(w.text(), FACES, "{name}");
        done += 1;
    }
    println!("{done} faces");
    assert!(done >= 12, "{done}");
}

/// Two clicks at the same place, from the closest view to the furthest, and with a sketch seen from its edge.
#[test]
fn clicks_anywhere_never_break_the_part() {
    let mut w = open("anywhere", EMPTY);
    for scale in [1e-4, 1e-2, 1., 1e3] {
        for tool in 0..5 {
            sketching::choose(w.harness.state_mut(), tool);
            let camera = &mut w.harness.state_mut().camera;
            (camera.scale, camera.target) = (scale, [0.; 3]);
            w.harness.run();
            for at in [[500_f32, 400.], [500., 400.], [560., 430.], [560., 430.], [600., 350.], [600., 350.]] {
                w.click_at(at.into());
            }
            w.settle();
            let error = &app(&w).session.build_error;
            assert!(error.is_none(), "{scale} {tool}: {error:?}\n{}", w.text());
            oxcad_lang::load(&w.text()).unwrap();
            w.check_shown("drawing");
        }
        undo_all(&mut w);
        assert_eq!(w.text(), EMPTY);
    }
    for tool in 0..5 {
        sketching::choose(w.harness.state_mut(), tool);
        let camera = &mut w.harness.state_mut().camera;
        (camera.scale, camera.yaw, camera.pitch) = (0.2, 0.3, 0.);
        w.harness.run();
        for at in [[500_f32, 400.], [560., 430.], [600., 350.]] {
            w.click_at(at.into());
        }
        assert_eq!(w.text(), EMPTY);
    }
}

#[test]
fn a_large_drawing_stays_quick() {
    let mut w = open("large", EMPTY);
    w.click("Rectangle");
    let mut slowest = Duration::ZERO;
    for i in 0..25 {
        let (x, y) = (-55. + 22. * f64::from(i % 5), -55. + 22. * f64::from(i / 5));
        w.click_sketch([x, y]);
        let start = Instant::now();
        w.click_sketch([x + 15., y + 15.]);
        slowest = slowest.max(start.elapsed());
    }
    w.settle();
    assert_eq!(w.sketch().curves.len(), 100);
    escape(&mut w, 1);
    w.click("Cote");
    w.click_sketch(middle(&w, 0));
    w.type_number("16");
    let before = w.text();
    w.click_sketch(middle(&w, 2));
    let start = Instant::now();
    w.type_number("17");
    let refused = start.elapsed();
    says(&w, "se contredisent");
    assert_eq!(w.text(), before);
    println!("slowest rectangle {slowest:?}, refusal {refused:?}");
    w.capture("hunt-large");
    // Without optimisation, several times slower than the program.
    assert!(slowest < Duration::from_secs(5) && refused < Duration::from_secs(10), "{slowest:?} {refused:?}");
}

/// Every byte comes back after ✖ and after Undo.
#[test]
fn bytes_come_back() {
    let text = "\u{feff}// Pièce à moi\r\npart \"Équerre\" {\r\n\tsketch s1 {  // dessin été\r\n\t\tplane: XY\r\n\r\n\
                \t\trect r { center: (0, 0), size: (80, 50) } // ça\r\n\t}\r\n\r\n\
                \textrude e1 { profile: s1, distance: 20 }\r\n\t// fin\r\n}\r\n";
    let mut w = open("bytes", text);
    w.click("Cercle");
    w.click_sketch([0., 0.]);
    w.click_sketch([10., 0.]);
    w.settle();
    escape(&mut w, 1);
    let drawn = w.text();
    assert_ne!(drawn, text);
    w.click_sketch([10., 0.]);
    w.harness.key_press(Key::Delete);
    w.settle();
    assert!(!w.text().contains("circle"), "{}", w.text());
    w.click("Annuler");
    assert_eq!(w.text(), drawn);
    w.click("✔ Terminer l'esquisse");
    w.click("Extrusion");
    w.click("✖ Annuler");
    assert_eq!(w.text(), drawn);
    w.click("Nouvelle esquisse");
    w.click("Dessus (XY)");
    w.click("Rectangle");
    w.click_sketch([-5., -5.]);
    w.click_sketch([5., 5.]);
    let last = w.text();
    undo_all(&mut w);
    assert_eq!(w.text(), text);
    assert!(app(&w).sketching.is_none());
    while app(&w).session.document.as_ref().unwrap().can_redo() {
        w.click("Rétablir");
    }
    assert_eq!(w.text(), last);
}

#[test]
fn one_outline_in_the_other() {
    let mut w = open("inside", EMPTY);
    w.click("Rectangle");
    w.click_sketch([-30., -20.]);
    w.click_sketch([30., 20.]);
    escape(&mut w, 1);
    w.click("Cercle");
    w.click_sketch([0., 0.]);
    w.click_sketch([10., 0.]);
    escape(&mut w, 1);
    says(&w, "Le contour est fermé");
    w.click("✔ Terminer l'esquisse");
    w.click("Extrusion");
    let expected = 10. * (2400. - 100. * std::f64::consts::PI);
    assert!((volume(&w) / expected - 1.).abs() < 1e-6, "{} {expected}", volume(&w));
    w.click("✖ Annuler");
    // Over the side of the rectangle: refused, and said.
    w.double_click("Esquisse 1");
    w.click("Rectangle");
    w.click_sketch([20., 5.]);
    w.click_sketch([45., 15.]);
    escape(&mut w, 1);
    w.capture("hunt-overlap");
    says(&w, "contour simple");
}

/// The extremes of a new function are answered, and not by a freeze.
#[test]
fn extreme_lengths() {
    let mut w = Window::new("extremes", BLOCK);
    w.click("Extrusion");
    for typed in ["100000", "0,001", "0,00001", "1e-300", "1e300", "1.000,5", "+7", "5 mm", "-0"] {
        w.type_in("Longueur", typed);
        let start = Instant::now();
        w.settle();
        let shown: Vec<_> = w.words().into_iter().filter(|t| t.contains(" mm") || t.contains("cm³")).collect();
        println!("{typed:?}: {:?} {shown:?} {:?}", start.elapsed(), app(&w).session.build_error);
        w.check_shown(typed);
    }
    w.click("✖ Annuler");
    assert_eq!(w.text(), BLOCK);
}

/// A sketch changed under what was built on it.
#[test]
fn a_line_used_by_an_edge_is_removed() {
    let mut w = open("used-line", EMPTY);
    w.click("Rectangle");
    w.click_sketch([-30., -20.]);
    w.click_sketch([30., 20.]);
    w.click("✔ Terminer l'esquisse");
    w.click("Extrusion");
    w.click("✔ Ajouter");
    w.click_until(|s| matches!(s, Selection::Edge(_)));
    w.click("Congé");
    w.click("✔ Ajouter");
    let before = w.text();
    w.double_click("Esquisse 1");
    for line in 0..2 {
        w.click_sketch(middle(&w, 0));
        w.harness.key_press(Key::Delete);
        w.settle();
        println!("{line}: {}", w.text());
    }
    w.click("✔ Terminer l'esquisse");
    w.capture("hunt-used-line");
    w.check_shown("a part that no longer builds");
    says(&w, "pas fermé");
    says(&w, "La vue montre la dernière pièce valide.");
    assert!(volume(&w) > 0.);
    for button in ["Extrusion", "Congé", "Exporter en STL…"] {
        rest_on(&mut w, button);
        says(&w, "Corrigez d'abord l'erreur de la pièce.");
    }
    w.click("Annuler");
    w.click("Annuler");
    assert_eq!(w.text(), before);
    assert!(app(&w).session.can_export());
}

/// In the light theme and in English, large and small.
#[test]
fn light_and_english() {
    let mut w = open("light", EMPTY);
    w.click("Thème clair");
    w.click("English");
    assert_eq!(app(&w).lang, Lang::En);
    w.click("Line");
    w.click_sketch([-40., -20.]);
    w.harness.hover_at(w.on_sketch([10., -20.]));
    w.harness.run();
    w.capture("hunt-light-line");
    escape(&mut w, 1);
    w.click("‹ Sketch 1");
    w.click("Rectangle");
    w.click_sketch([-40., -20.]);
    w.click_sketch([40., 20.]);
    w.click("‹ Sketch 1");
    w.click("Dimension");
    w.click_sketch([0., -20.]);
    w.capture("hunt-light-dimension");
    w.type_number("70");
    w.check_shown("light");
    escape(&mut w, 1);
    w.harness.set_size(vec2(900., 600.));
    w.harness.run();
    w.capture("hunt-light-small");
    w.click("✔ Finish the sketch");
    w.click("Extrusion");
    w.capture("hunt-light-extrude-small");
    w.click("✔ Add");
    w.click("Holes");
    w.click_at(Pos2::new(430., 310.));
    w.settle();
    w.capture("hunt-light-holes-small");
    w.check_shown("light holes");
    w.click("✖ Cancel");
    w.click("Français");
    w.click("Trous");
    w.click_at(Pos2::new(430., 310.));
    w.click_at(Pos2::new(400., 320.));
    w.settle();
    w.capture("hunt-french-holes-small");
}

/// Written by hand, or by an AI: its lines only hold together.
#[test]
fn lines_of_a_path_are_removed() {
    let mut w = Window::new("path", FACES);
    w.double_click("Esquisse 1");
    for step in 0..6 {
        let Some(drawing) = &app(&w).sketching.as_ref().unwrap().drawing else { panic!("{step}: {}", w.text()) };
        if drawing.sketch.curves.is_empty() {
            break;
        }
        w.click_sketch(middle(&w, 0));
        w.harness.key_press(Key::Delete);
        w.settle();
        println!("{step}: {:?}\n{}", sketching::note_words(app(&w)), w.text());
        assert!(!has(&w, "abîmé"), "{:?}", w.words());
        w.check_shown("a path");
    }
    undo_all(&mut w);
    assert_eq!(w.text(), FACES);
}

/// A real part, saved with a dimension of 10 km: it opens, says which one is wrong, and is mended with the mouse.
#[test]
fn a_dimension_far_too_large_in_the_file() {
    let good = fs::read_to_string("../../examples/box.part").unwrap();
    let text = good.replace("inner_l = 80", "inner_l = 10000000");
    assert_ne!(good, text);
    let start = Instant::now();
    let mut w = Window::new("box", &text);
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
    w.capture("hunt-box");
    println!("{:?}", w.words());
    says(&w, "10000000 mm");
    says(&w, "100000 mm");
    w.check_shown("too large");
    // Looking at the drawing does not hang either.
    w.double_click("Esquisse 1");
    w.capture("hunt-box-sketch");
    w.check_shown("the drawing of a part too large");
    escape(&mut w, 1);
    assert!(app(&w).sketching.is_none());
    w.double_click("Paramètres (7)");
    w.capture("hunt-box-parameters");
    w.type_in("Paramètre 1", "80");
    w.harness.key_press(Key::Enter);
    w.settle();
    w.capture("hunt-box-mended");
    assert_eq!(w.text(), good);
    assert!(app(&w).session.can_export(), "{:?}", app(&w).session.build_error);
}
