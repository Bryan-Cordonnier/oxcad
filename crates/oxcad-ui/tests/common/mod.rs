//! The real window, drawn without a screen by a software Vulkan. Pictures go to `$CARGO_TARGET_DIR/captures`.
#![allow(dead_code)] // each test file uses its own part of this

use egui::{Key, Modifiers, PointerButton, Pos2, Role};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, Node};
use oxcad_model::{FeatureKind, Part};
use oxcad_ui::app::App;
use oxcad_ui::scene::Selection;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub const SIZE: [f32; 2] = [1280., 800.];

/// The Vulkan loader crashes when a thread opens a window while another one draws. The program only has one window.
static ONE_WINDOW: Mutex<()> = Mutex::new(());

pub struct Window {
    pub harness: Harness<'static, App>,
    pub part: PathBuf,
    /// Last: released once the window is closed.
    _alone: MutexGuard<'static, ()>,
}

impl Window {
    pub fn new(test: &str, text: &str) -> Self {
        let part = std::env::temp_dir().join(format!("oxcad-window-{test}-{}.part", std::process::id()));
        fs::write(&part, text).unwrap();
        Self::open(part)
    }

    /// Closing deletes the file.
    pub fn open(part: PathBuf) -> Self {
        let alone = ONE_WINDOW.lock().unwrap_or_else(PoisonError::into_inner);
        let harness = Harness::builder()
            .with_size(SIZE)
            .with_step_dt(0.02)
            .with_max_steps(200)
            .wgpu()
            .build_eframe(|cc| App::new(cc));
        let mut window = Self { harness, part, _alone: alone };
        window.harness.state_mut().open(&window.part);
        window.settle();
        window
    }

    /// Runs until the rebuild is over and shown.
    pub fn settle(&mut self) {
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

    pub fn capture(&mut self, name: &str) {
        let folder = PathBuf::from(std::env::var_os("CARGO_TARGET_DIR").unwrap_or("target".into())).join("captures");
        fs::create_dir_all(&folder).unwrap();
        self.harness.render().unwrap().save(folder.join(format!("{name}.png"))).unwrap();
    }

    pub fn button<'a>(&'a self, label: &'a str) -> Node<'a> {
        self.harness.get_by_role_and_label(Role::Button, label)
    }

    pub fn field<'a>(&'a self, label: &'a str) -> Node<'a> {
        self.harness.get_by_role_and_label(Role::TextInput, label)
    }

    pub fn click(&mut self, label: &str) {
        self.button(label).click();
        self.settle();
    }

    pub fn double_click(&mut self, label: &str) {
        // Long enough for the clicks before not to make it a triple one.
        self.harness.run_steps(40);
        self.button(label).click();
        self.button(label).click();
        self.settle();
    }

    /// Types over the whole field, without Enter.
    pub fn type_in(&mut self, label: &str, text: &str) {
        self.field(label).click();
        self.harness.run();
        self.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        self.harness.run();
        self.field(label).type_text(text);
        self.harness.run();
    }

    pub fn text(&self) -> String {
        fs::read_to_string(&self.part).unwrap()
    }

    /// Everything a person or a screen reader can read.
    pub fn words(&self) -> Vec<String> {
        self.harness
            .root()
            .children_recursive()
            .flat_map(|n| [n.accesskit_node().label(), n.accesskit_node().value()])
            .flatten()
            .collect()
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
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
    pub fn click_until(&mut self, wanted: fn(&Selection) -> bool) -> Pos2 {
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

/// Decision of 21/12: no code, reference or internal name on the screen. `part` is `None` when it cannot be read.
pub fn is_internal(word: &str, part: Option<&Part>) -> bool {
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
