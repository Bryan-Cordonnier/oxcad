//! The real window, drawn without a screen by a software Vulkan. Pictures go to `$CARGO_TARGET_DIR/captures`.

use egui::{Key, Modifiers, PointerButton, Pos2, Role, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, Node};
use oxcad_model::FeatureKind;
use oxcad_ui::app::App;
use oxcad_ui::scene::Selection;
use oxcad_ui::session::Target;
use oxcad_ui::words::Lang;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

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
const SIZE: [f32; 2] = [1280., 800.];

struct Window {
    harness: Harness<'static, App>,
    part: PathBuf,
}

impl Window {
    fn new(test: &str, text: &str) -> Self {
        let part = std::env::temp_dir().join(format!("oxcad-window-{test}-{}.part", std::process::id()));
        fs::write(&part, text).unwrap();
        let harness = Harness::builder()
            .with_size(SIZE)
            .with_step_dt(0.02)
            .with_max_steps(200)
            .wgpu()
            .build_eframe(|cc| App::new(cc));
        let mut window = Self { harness, part };
        window.harness.state_mut().open(&window.part);
        window.settle();
        window
    }

    /// Runs until the rebuild is over and shown.
    fn settle(&mut self) {
        for _ in 0..2000 {
            self.harness.step();
            if !self.harness.state().session.is_rebuilding() {
                self.harness.run();
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the rebuild never ends");
    }

    fn capture(&mut self, name: &str) {
        let folder = PathBuf::from(std::env::var_os("CARGO_TARGET_DIR").unwrap_or("target".into())).join("captures");
        fs::create_dir_all(&folder).unwrap();
        self.harness.render().unwrap().save(folder.join(format!("{name}.png"))).unwrap();
    }

    fn button<'a>(&'a self, label: &'a str) -> Node<'a> {
        self.harness.get_by_role_and_label(Role::Button, label)
    }

    fn field<'a>(&'a self, label: &'a str) -> Node<'a> {
        self.harness.get_by_role_and_label(Role::TextInput, label)
    }

    fn click(&mut self, label: &str) {
        self.button(label).click();
        self.settle();
    }

    fn double_click(&mut self, label: &str) {
        // Long enough for the clicks before not to make it a triple one.
        self.harness.run_steps(40);
        self.button(label).click();
        self.button(label).click();
        self.settle();
    }

    /// Types over the whole field, without Enter.
    fn type_in(&mut self, label: &str, text: &str) {
        self.field(label).click();
        self.harness.run();
        self.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        self.harness.run();
        self.field(label).type_text(text);
        self.harness.run();
    }

    fn text(&self) -> String {
        fs::read_to_string(&self.part).unwrap()
    }

    /// Everything a person or a screen reader can read.
    fn words(&self) -> Vec<String> {
        self.harness
            .root()
            .children_recursive()
            .flat_map(|n| [n.accesskit_node().label(), n.accesskit_node().value()])
            .flatten()
            .collect()
    }

    fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
        use egui::Event;
        let press = |pos, pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        self.harness.event(Event::PointerMoved(from));
        self.harness.event(press(from, true));
        self.harness.event(Event::PointerMoved(from + (to - from) / 2.));
        self.harness.event(Event::PointerMoved(to));
        self.harness.event(press(to, false));
        self.harness.run();
    }

    /// Clicks here and there until this kind of thing is chosen.
    fn click_until(&mut self, wanted: fn(&Selection) -> bool) -> Pos2 {
        for y in (150..700).step_by(23) {
            for x in (300..960).step_by(23) {
                let pos = Pos2::new(x as f32, y as f32);
                self.harness.hover_at(pos);
                self.harness.drag_at(pos);
                self.harness.drop_at(pos);
                self.harness.run();
                if self.harness.state().session.selection.as_ref().is_some_and(wanted) {
                    return pos;
                }
            }
        }
        panic!("nothing found in the view");
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.part);
    }
}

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

/// Decision of 21/12: no code, reference or internal name on the screen.
#[test]
fn nothing_internal_on_the_screen() {
    let internal = |word: &str, text: &str| {
        let part = oxcad_lang::load(text);
        let mut names: Vec<String> = Vec::new();
        for p in part.iter() {
            names.extend(p.params.iter().map(|x| x.name.clone()));
            for f in &p.features {
                names.push(f.name.clone());
                if let FeatureKind::Sketch(s) = &f.kind {
                    let inside = s.points.iter().map(|x| &x.name).chain(s.curves.iter().map(|x| &x.name));
                    let inside = inside.chain(s.constraints.iter().map(|x| &x.name));
                    // One letter is also a French word: "a", "c".
                    names.extend(inside.filter(|n| n.len() > 1).cloned());
                }
            }
        }
        // Comments are the words of the user, `Profile` or `Width` in them is no leak: compare exact words.
        let leak = word.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| names.iter().any(|n| n == w));
        leak || ["_", "`", "E0", "side(", "edge_between", ".part", "{", ";"].iter().any(|c| word.contains(c))
    };
    let wrong_radius = BRACKET.replace("inner_r = 6", "inner_r = 60");
    let wrong_hole = BRACKET.replacen("(0, -8)", "(90, -8)", 1);
    let wrong_calculation = BRACKET.replace("leg = 50", "leg = 50 / 0");
    let box_part = include_str!("../../../examples/box.part");
    let cases = [
        BRACKET,
        PLATE,
        &PLATE.replace("length(bottom, 40)", "length(bottom, 0)"),
        &wrong_radius,
        &wrong_hole,
        &wrong_calculation,
        box_part,
        "part \"P\" { x",
    ];
    for (i, text) in cases.into_iter().enumerate() {
        let mut w = Window::new(&format!("words-{i}"), text);
        let features = w.harness.state().session.part().map(|p| p.features.clone()).unwrap_or_default();
        let targets = features.into_iter().map(|f| Target::Feature(f.name)).chain([Target::Params]);
        for target in targets {
            for lang in [Lang::Fr, Lang::En] {
                let app = w.harness.state_mut();
                app.lang = lang;
                app.session.edit(target.clone());
                w.harness.run();
                let words = w.words();
                assert!(words.len() > 8, "{words:?}");
                for word in &words {
                    assert!(!internal(word, text), "case {i}, {target:?}, {lang:?}: {word:?}");
                }
            }
        }
        w.capture(&format!("1{i}-words"));
    }
    // Every face and edge, in words too.
    let w = Window::new("faces", BRACKET);
    let scene = w.harness.state().session.scene.clone().unwrap();
    for lang in [Lang::Fr, Lang::En] {
        let faces = scene.face_names.iter().map(|f| scene.names.face(lang, f));
        let edges = scene.edge_queries.iter().flatten().map(|e| scene.names.edge(lang, e));
        for word in faces.chain(edges) {
            assert!(!internal(&word, BRACKET), "{word:?}");
        }
    }
}
