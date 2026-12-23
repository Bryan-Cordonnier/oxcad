//! A simple part made from nothing, in the real window: each tool, ✔, ✖, undo, and what is refused.

mod common;

use common::{Window, is_internal};
use egui::{Event, Key, Modifiers, Pos2, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use oxcad_lang::{add_feature, load};
use oxcad_model::{FaceRole, FeatureKind, HolePositions};
use oxcad_ui::app::App;
use oxcad_ui::camera::Camera;
use oxcad_ui::creating::Tool;
use oxcad_ui::scene::{Hit, Scene};
use oxcad_ui::session::{export_3mf, export_stl};
use oxcad_ui::words::Lang;
use std::path::Path;
use std::{fs, io};

const DRAWN: &str = r#"part "Plaque" {
    sketch outline {
        plane: XY
        rect r { center: (0, 0), size: (60, 40) }
    }
}
"#;

const BLOCK: &str = r#"part "Bloc" {
    sketch outline {
        plane: XY
        rect r { center: (0, 0), size: (60, 40) }
    }
    extrude base { profile: outline, distance: 10 }
    sketch spot {
        plane: face(base.end)
        circle c { center: (0, 0), diameter: 10 }
    }
}
"#;

/// Where the middle of the part is shown: the middle of the view.
const MIDDLE: Pos2 = Pos2::new(590., 412.);

fn app(w: &Window) -> &App {
    w.harness.state()
}

fn disabled(w: &Window, label: &str) -> bool {
    w.button(label).accesskit_node().is_disabled()
}

fn says(w: &Window, text: &str) -> bool {
    w.words().iter().any(|t| t.contains(text))
}

fn click_at(w: &mut Window, at: Pos2) {
    w.harness.hover_at(at);
    w.harness.drag_at(at);
    w.harness.drop_at(at);
    w.settle();
}

/// Clicks here and there in the view until something happens.
fn click_until(w: &mut Window, done: impl Fn(&App) -> bool) -> Pos2 {
    for y in (180..660).step_by(7) {
        for x in (330..920).step_by(41) {
            let at = Pos2::new(x as f32, y as f32);
            click_at(w, at);
            if done(app(w)) {
                return at;
            }
        }
    }
    panic!("nothing found in the view");
}

fn edges(app: &App) -> usize {
    app.creating.as_ref().map_or(0, |c| c.edges.len())
}

/// A point of the view where the face made by the fillet is.
fn on_rounded_face(app: &App) -> Pos2 {
    let scene = app.session.scene.as_ref().unwrap();
    let rounded = |at: &Pos2| {
        let hit = scene.pick(&app.camera, (*at - MIDDLE).into());
        matches!(hit, Some(Hit::Face(f)) if matches!(scene.face_names[f].role, FaceRole::Blend(..)))
    };
    let mut all = (180..660).flat_map(|y| (240..940).map(move |x| Pos2::new(x as f32, y as f32)));
    all.find(rounded).expect("the rounded face is in the view")
}

fn expected(text: &str, keyword: &str, name: &str, fields: &[(&str, &str)]) -> String {
    add_feature(text, keyword, name, fields, None).unwrap()
}

/// No reference, internal name or code on the screen, in both languages.
fn check_words(w: &mut Window) {
    let part = app(w).session.part().cloned();
    for lang in [Lang::En, Lang::Fr] {
        w.harness.state_mut().lang = lang;
        w.settle();
        for word in w.words() {
            assert!(!is_internal(&word, part.as_ref()), "{lang:?}: {word:?}");
        }
    }
}

#[test]
fn an_extrusion() {
    let mut w = Window::new("extrude", DRAWN);
    assert!(disabled(&w, "Enlèvement") && disabled(&w, "Trous") && disabled(&w, "Congé"));
    assert!(disabled(&w, "Exporter en STL…"));
    w.click("Extrusion");
    let session = &app(&w).session;
    assert!(session.is_up_to_date() && !session.scene.as_ref().unwrap().mesh.triangles.is_empty());
    assert!(!session.can_export());
    assert_eq!(w.text(), DRAWN);
    assert!(says(&w, "Aperçu · 24 cm³") && !says(&w, "Enregistrée"), "{:?}", w.words());
    w.capture("60-extrude");
    check_words(&mut w);
    w.click("✖ Annuler");
    assert_eq!(w.text(), DRAWN);
    assert!(app(&w).creating.is_none() && app(&w).session.scene.as_ref().unwrap().mesh.triangles.is_empty());
    w.click("Extrusion");
    w.harness.key_press(Key::Escape);
    w.settle();
    assert!(app(&w).creating.is_none());
    assert_eq!(w.text(), DRAWN);

    w.harness.state_mut().camera.yaw += 0.3;
    let turned = app(&w).camera.yaw;
    w.click("Extrusion");
    assert_eq!(app(&w).camera.yaw, turned);
    // A click in a number and typing replaces it.
    let field = w.field("Longueur").rect().center();
    click_at(&mut w, field);
    w.harness.event(Event::Text("7".into()));
    w.settle();
    assert_eq!(w.field("Longueur").accesskit_node().value().as_deref(), Some("7"));
    for (typed, why) in [
        ("0", "Extrusion 1 : 0 mm : la cote doit être plus grande que 0."),
        ("200000", "200000 mm : c'est au plus 100000 mm."),
        ("abc", "« abc » n'est pas un nombre."),
        ("12 13", "« 12 13 » n'est pas un nombre."),
    ] {
        w.type_in("Longueur", typed);
        w.settle();
        assert!(disabled(&w, "✔ Ajouter"), "{typed}");
        assert!(says(&w, why), "{typed}: {:?}", w.words());
    }
    w.capture("61-not-a-number");
    w.type_in("Longueur", "-3");
    w.settle();
    w.capture("62-failing-preview");
    check_words(&mut w);
    w.type_in("Longueur", "4");
    w.settle();
    // Nothing of the new function is in the part: nothing to undo. (In a field, Ctrl+Z is about the typing.)
    w.harness.key_press(Key::Enter);
    w.settle();
    w.harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    w.settle();
    assert!(app(&w).creating.is_some() && disabled(&w, "Annuler"));
    w.click("✔ Ajouter");
    let added = expected(DRAWN, "extrude", "extrude1", &[("profile", "outline"), ("distance", "4")]);
    assert_eq!(w.text(), added);
    assert!(says(&w, "Enregistrée") && !says(&w, "Aperçu"), "{:?}", w.words());
    w.capture("63-extruded");
    w.click("Annuler");
    assert_eq!(w.text(), DRAWN);
    w.click("Rétablir");
    assert_eq!(w.text(), added);
}

#[test]
fn a_typed_value_that_is_not_a_number() {
    let mut w = Window::new("typed", BLOCK);
    w.double_click("Extrusion 1");
    w.type_in("Longueur", "abc");
    assert!(says(&w, "« abc » n'est pas un nombre."));
    w.harness.key_press(Key::Enter);
    w.settle();
    // The old value is back, and why is still said.
    assert!(says(&w, "« abc » n'est pas un nombre."), "{:?}", w.words());
    assert_eq!(w.text(), BLOCK);
    w.capture("64-rejected");
}

#[test]
fn a_cut() {
    let mut w = Window::new("cut", BLOCK);
    w.click("Enlèvement");
    w.capture("65-cut");
    check_words(&mut w);
    w.click("✖ Annuler");
    assert_eq!(w.text(), BLOCK);
    w.click("Enlèvement");
    w.click("✔ Ajouter");
    assert_eq!(w.text(), expected(BLOCK, "cut", "cut1", &[("profile", "spot"), ("depth", "5")]));
    w.click("Annuler");
    w.click("Enlèvement");
    w.harness.get_by_label("Traverse tout").click();
    w.settle();
    w.click("✔ Ajouter");
    assert_eq!(w.text(), expected(BLOCK, "cut", "cut1", &[("profile", "spot"), ("depth", "through")]));
}

#[test]
fn holes() {
    let mut w = Window::new("holes", BLOCK);
    w.click("Trous");
    assert!(disabled(&w, "✔ Ajouter"));
    click_at(&mut w, MIDDLE);
    click_at(&mut w, MIDDLE + vec2(50., 10.));
    let creating = app(&w).creating.as_ref().unwrap();
    assert_eq!(creating.holes.len(), 2, "{:?}", creating.holes);
    // Each hole is where it was clicked, on the top of the block.
    let [first, second] = [0, 1].map(|i| {
        let [x, y] = creating.holes[i].each_ref().map(|v| v.replace(',', ".").parse::<f32>().unwrap());
        let [x, y, _] = app(&w).camera.project([x, y, 10.]);
        vec2(x, y)
    });
    assert!(first.length() < 2. && (second - vec2(50., 10.)).length() < 2., "{first:?} {second:?}");
    w.capture("66-holes");
    check_words(&mut w);
    w.click("✖ Annuler");
    assert_eq!(w.text(), BLOCK);

    w.click("Trous");
    click_at(&mut w, MIDDLE);
    // Escape forgets the hole, then the face, then the tool.
    w.harness.key_press(Key::Escape);
    w.settle();
    assert!(app(&w).creating.as_ref().unwrap().holes.is_empty());
    click_at(&mut w, MIDDLE);
    w.type_in("Le long", "12,5");
    w.type_in("En travers", "-3");
    w.settle();
    w.harness.get_by_label("Tête fraisée").click();
    w.settle();
    w.capture("67-countersunk");
    w.click("✔ Ajouter");
    let fields = [
        ("face", "base.end"),
        ("at", "[(12.5, -3)]"),
        ("size", "M3"),
        ("fit", "clearance"),
        ("depth", "through"),
        ("head", "countersunk"),
    ];
    assert_eq!(w.text(), expected(BLOCK, "hole", "hole1", &fields));
    assert!(app(&w).session.is_up_to_date(), "{:?}", app(&w).session.build_error);
    w.capture("68-drilled");
    let part = load(&w.text()).unwrap();
    let FeatureKind::Hole(hole) = &part.features.last().unwrap().kind else { panic!() };
    assert!(matches!(&hole.at, HolePositions::Points(at) if at.len() == 1));
}

#[test]
fn a_fillet_and_a_chamfer() {
    let mut w = Window::new("fillet", BLOCK);
    w.click("Congé");
    let at = click_until(&mut w, |app| edges(app) == 1);
    assert!(app(&w).session.is_up_to_date(), "{:?}", app(&w).session.build_error);
    assert!(says(&w, "Arête entre"));
    w.capture("69-fillet");
    check_words(&mut w);
    // In the preview, a face stands where the edge was: clicking it takes the edge away.
    w.type_in("Rayon", "5");
    w.settle();
    let rounded = on_rounded_face(app(&w));
    click_at(&mut w, rounded);
    assert_eq!(edges(app(&w)), 0);
    click_at(&mut w, at);
    w.type_in("Rayon", "100");
    w.settle();
    assert!(disabled(&w, "✔ Ajouter"));
    assert!(says(&w, "c'est trop grand pour ces arêtes : au plus "), "{:?}", w.words());
    w.capture("70-too-large");
    check_words(&mut w);
    // The field, the edge, then the tool.
    for _ in 0..3 {
        assert!(app(&w).creating.is_some());
        w.harness.key_press(Key::Escape);
        w.settle();
    }
    assert!(app(&w).creating.is_none());
    assert_eq!(w.text(), BLOCK);

    w.click("Congé");
    click_until(&mut w, |app| edges(app) == 1);
    w.click("✔ Ajouter");
    assert!(w.text().contains("fillet fillet1") && w.text().contains("edge_between("), "{}", w.text());
    assert!(app(&w).session.is_up_to_date(), "{:?}", app(&w).session.build_error);
    w.click("Annuler");
    assert_eq!(w.text(), BLOCK);

    // What is chosen before the tool opens is used.
    w.click_until(|s| matches!(s, oxcad_ui::scene::Selection::Edge(_)));
    w.click("Chanfrein");
    assert_eq!(edges(app(&w)), 1);
    w.capture("71-chamfer");
    w.click("✔ Ajouter");
    assert!(w.text().contains("chamfer chamfer1"), "{}", w.text());
}

#[test]
fn a_new_sketch() {
    let mut w = Window::new("new-sketch", BLOCK);
    w.click("Nouvelle esquisse");
    w.capture("72-plane");
    check_words(&mut w);
    w.click("✖ Annuler");
    assert_eq!(w.text(), BLOCK);
    w.click("Nouvelle esquisse");
    w.click("Face (XZ)");
    let added = expected(BLOCK, "sketch", "sketch1", &[("plane", "XZ")]);
    assert_eq!(w.text(), added);
    assert_eq!(app(&w).sketching.as_ref().unwrap().sketch, "sketch1");
    // Undoing the sketch being drawn leaves it.
    w.click("Annuler");
    assert!(app(&w).sketching.is_none());
    assert_eq!(w.text(), BLOCK);

    w.click("Nouvelle esquisse");
    click_at(&mut w, MIDDLE);
    assert_eq!(w.text(), expected(BLOCK, "sketch", "sketch1", &[("plane", "face(base.side(r.bottom))")]));
}

#[test]
fn deleting() {
    let mut w = Window::new("delete", BLOCK);
    w.click("Esquisse 1");
    w.harness.key_press(Key::Delete);
    w.settle();
    assert_eq!(w.text(), BLOCK);
    assert!(says(&w, "Impossible de supprimer Esquisse 1 : utilisée par Extrusion 1."), "{:?}", w.words());
    w.capture("73-refused");
    check_words(&mut w);
    w.button("Esquisse 2").click_secondary();
    w.harness.run();
    w.click("Supprimer");
    assert!(!w.text().contains("spot") && w.text().contains("extrude base"), "{}", w.text());
    w.click("Annuler");
    assert_eq!(w.text(), BLOCK);
}

#[test]
fn searching() {
    let mut w = Window::new("search", BLOCK);
    w.harness.event(Event::Text("/".into()));
    w.settle();
    w.type_in("Chercher un outil", "conge");
    w.capture("74-search");
    check_words(&mut w);
    w.harness.key_press(Key::Enter);
    w.settle();
    assert_eq!(app(&w).creating.as_ref().unwrap().tool, Tool::Fillet);
    // From one tool straight to another, found in the second place.
    w.harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    w.settle();
    w.type_in("Chercher un outil", "en");
    w.harness.key_press(Key::Escape);
    w.settle();
    assert!(app(&w).creating.is_some() && !says(&w, "Chercher un outil"));
    w.harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    w.settle();
    w.type_in("Chercher un outil", "en");
    // "Enlèvement", then "Exporter en STL…".
    w.harness.key_press(Key::ArrowDown);
    w.harness.key_press(Key::ArrowUp);
    w.harness.key_press(Key::Enter);
    w.settle();
    assert_eq!(app(&w).creating.as_ref().unwrap().tool, Tool::Cut);
    assert_eq!(w.text(), BLOCK);
}

#[test]
fn a_new_part() {
    let mut w = Window::new("new-part", DRAWN);
    let documents = std::env::temp_dir().join(format!("oxcad-documents-{}", std::process::id()));
    let folder = documents.join("Oxcad").join("Sans titre");
    w.harness.state_mut().documents = documents.clone();
    w.harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    w.settle();
    let first = fs::read_to_string(folder.join("Pièce 1.part")).unwrap();
    assert!(load(&first).unwrap().features.is_empty());
    assert_eq!(app(&w).session.part().unwrap().name, "Pièce 1");
    assert!(disabled(&w, "Extrusion"));
    w.capture("75-new-part");
    check_words(&mut w);
    w.click("Fichier");
    w.harness.get_by_label_contains("Nouvelle pièce").click();
    w.settle();
    assert!(folder.join("Pièce 2.part").exists());
    assert_eq!(fs::read_to_string(folder.join("Pièce 1.part")).unwrap(), first);
    fs::remove_dir_all(documents).unwrap();
}

#[test]
fn exports() {
    let w = Window::new("export", BLOCK);
    assert!(!disabled(&w, "Exporter en STL…") && !disabled(&w, "Exporter en 3MF…"));
    let scene = app(&w).session.scene.clone().unwrap();
    type Export = fn(&Scene, &Path) -> io::Result<()>;
    let formats: [(&str, Export, &[u8]); 2] = [("stl", export_stl, b""), ("3mf", export_3mf, b"PK")];
    for (name, export, start) in formats {
        let path = w.part.with_extension(name);
        export(&scene, &path).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert!(bytes.len() > 200 && bytes.starts_with(start), "{name}");
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn the_file_changed_by_somebody_else_is_taken() {
    let mut w = Window::new("taken", BLOCK);
    let theirs = BLOCK.replace("distance: 10", "distance: 12");
    fs::write(&w.part, &theirs).unwrap();
    // More than a second of the window.
    w.harness.run_steps(70);
    w.settle();
    assert_eq!(app(&w).session.document.as_ref().unwrap().text(), theirs);
    w.click("Annuler");
    assert_eq!(w.text(), BLOCK);
}

/// From nothing to the files to print, as somebody who only has a mouse would do it; numbers are typed.
#[test]
fn a_part_from_nothing_to_the_export() {
    let mut w = Window::new("whole", DRAWN);
    let other = w.part.clone();
    let documents = std::env::temp_dir().join(format!("oxcad-whole-{}", std::process::id()));
    w.harness.state_mut().documents = documents.clone();
    w.click("Fichier");
    w.harness.get_by_label_contains("Nouvelle pièce").click();
    w.settle();
    w.part = documents.join("Oxcad").join("Sans titre").join("Pièce 1.part");
    fs::remove_file(other).unwrap();
    w.capture("80-new");

    w.click("Nouvelle esquisse");
    w.capture("81-plane");
    w.click("Dessus (XY)");
    w.click("Rectangle");
    w.click_sketch([-30., -20.]);
    w.click_sketch([30., 20.]);
    w.settle();
    w.capture("82-rectangle");
    w.click("‹ Esquisse 1");
    w.click("Cote");
    w.click_sketch([0., -20.]);
    w.type_number("50");
    assert!(w.text().contains(", 50)"), "{}", w.text());
    w.capture("83-dimension");
    w.click("✔ Terminer l'esquisse");

    // The view was straight at the sketch: it turns to show the thickness, then does not move with the settings.
    w.click("Extrusion");
    let usual = Camera::default();
    let view = |w: &Window| (app(w).camera.yaw, app(w).camera.pitch, app(w).camera.scale, app(w).camera.target);
    let before = view(&w);
    assert_eq!((before.0, before.1), (usual.yaw, usual.pitch));
    w.capture("84-extrusion");
    for length in ["", "20"] {
        w.type_in("Longueur", length);
        w.settle();
        assert_eq!(view(&w), before, "{length:?}");
    }
    w.click("✔ Ajouter");
    assert!(w.text().contains("extrude extrude1"), "{}", w.text());

    w.click("Trous");
    // The top face, far from its edges. The middle of the view is on a side.
    let [x, y, _] = app(&w).camera.project([0., 0., 20.]);
    click_at(&mut w, MIDDLE + vec2(x, y));
    let face = app(&w).creating.as_ref().unwrap().face.as_ref().map(ToString::to_string);
    assert_eq!(face.as_deref(), Some("extrude1.end"));
    w.capture("85-hole");
    w.click("✔ Ajouter");
    assert!(w.text().contains("hole hole1"), "{}", w.text());

    w.click("Congé");
    click_until(&mut w, |app| edges(app) == 1);
    assert!(app(&w).session.is_up_to_date(), "{:?}", app(&w).session.build_error);
    w.capture("86-fillet");
    w.click("✔ Ajouter");
    assert!(w.text().contains("fillet fillet1"), "{}", w.text());
    w.check_shown("the finished part");

    // The window of the system that asks where to save cannot be driven: the same writing, beside the part.
    assert!(!disabled(&w, "Exporter en STL…") && !disabled(&w, "Exporter en 3MF…"));
    w.capture("87-export");
    let scene = app(&w).session.scene.clone().unwrap();
    export_stl(&scene, &w.part.with_extension("stl")).unwrap();
    export_3mf(&scene, &w.part.with_extension("3mf")).unwrap();
    for extension in ["stl", "3mf"] {
        assert!(fs::metadata(w.part.with_extension(extension)).unwrap().len() > 200, "{extension}");
    }
    fs::remove_dir_all(documents).unwrap();
}
