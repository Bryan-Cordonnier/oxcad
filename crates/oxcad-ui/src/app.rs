//! State of the window and where each panel goes. To change the layout, change [`App::layout`].

use crate::camera::Camera;
use crate::creating::Creating;
use crate::panels::{action_bar, top_bar, tree, viewport};
use crate::render;
use crate::{creating, sketching};
use crate::scene::Hit;
use crate::session::{Session, Slot, Target, export_stl};
use crate::sketching::Sketching;
use crate::words::{Lang, typed_number};
use egui::{self, Color32, Key, KeyboardShortcut, Modifiers, Panel, Theme, Visuals};
use oxcad_model::FeatureKind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

/// Last thing worth telling about files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    CannotOpen,
    Exported,
    CannotExport,
}

/// What comes back from the threads that show the file windows.
enum FileAnswer {
    Open(PathBuf),
    Export(std::io::Result<()>),
    Nothing,
}

pub struct App {
    pub session: Session,
    /// The sketch being drawn. At most one of this, `creating` and `session.editing` at a time.
    pub sketching: Option<Sketching>,
    /// The new function being set up.
    pub creating: Option<Creating>,
    pub lang: Lang,
    pub dark: bool,
    pub(crate) camera: Camera,
    /// Show the whole part as soon as it is there.
    pub(crate) fit: bool,
    /// A left drag that started beside the part turns the view.
    pub(crate) turning: bool,
    /// The user clicked a face or an edge that cannot be designated.
    pub(crate) refused: Option<Hit>,
    /// Row of the tree clicked last.
    pub(crate) row: Option<Target>,
    /// The number being typed, not yet in the part.
    pub(crate) typing: Option<(Slot, String)>,
    pub(crate) notice: Option<Notice>,
    pub(crate) file_window: bool,
    /// The user was told that closing now loses changes.
    pub(crate) close_warned: bool,
    answers: (Sender<FileAnswer>, Receiver<FileAnswer>),
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        if let Some(state) = &cc.wgpu_render_state {
            render::init(state);
        }
        cc.egui_ctx.set_visuals_of(Theme::Dark, visuals(true));
        cc.egui_ctx.set_visuals_of(Theme::Light, visuals(false));
        cc.egui_ctx.all_styles_mut(|style| style.spacing.item_spacing = egui::vec2(8., 6.));
        let ctx = cc.egui_ctx.clone();
        Self {
            session: Session::new(move || ctx.request_repaint()),
            sketching: None,
            creating: None,
            lang: Lang::Fr,
            dark: true,
            camera: Camera::default(),
            fit: false,
            turning: false,
            refused: None,
            row: None,
            typing: None,
            notice: None,
            file_window: false,
            close_warned: false,
            answers: channel(),
        }
    }

    fn layout(&mut self, ui: &mut egui::Ui) {
        Panel::top("top").show(ui, |ui| top_bar::show(self, ui));
        Panel::left("tree").default_size(260.).min_size(200.).show(ui, |ui| tree::show(self, ui));
        Panel::right("actions").resizable(false).exact_size(300.).show(ui, |ui| action_bar::show(self, ui));
        egui::CentralPanel::no_frame().show(ui, |ui| viewport::show(self, ui));
    }

    pub fn open(&mut self, path: &Path) {
        self.commit_typing();
        // The warning about the unsaved part stays on the screen, with its two ways out.
        if !self.session.is_saved() || self.session.question().is_some() {
            return;
        }
        match self.session.open(path) {
            Ok(()) => {
                (self.sketching, self.creating) = (None, None);
                (self.notice, self.row, self.refused) = (None, None, None);
                (self.camera, self.fit) = (Camera::default(), true);
            }
            Err(_) => self.notice = Some(Notice::CannotOpen),
        }
    }

    /// Gives up the changes that could not be saved.
    pub(crate) fn reload(&mut self) {
        self.typing = None;
        self.sketching = None;
        if let Some(path) = self.session.document.as_ref().map(|d| d.path().to_path_buf())
            && self.session.open(&path).is_err()
        {
            self.notice = Some(Notice::CannotOpen);
        }
    }

    /// Puts the number being typed in the part. Called when the field loses the focus, and before anything that
    /// depends on the values.
    pub(crate) fn commit_typing(&mut self) {
        let Some((slot, text)) = self.typing.take() else { return };
        // The field shows rounded values: only what the user changed counts.
        if Some(&text) != self.shown(&slot).as_ref()
        {
            match typed_number(&text) {
                Some(value) => {
                    self.notice = None;
                    self.session.enter(slot, value);
                }
                None => sketching::not_a_number(self),
            }
        }
    }

    /// The value of a slot as its field shows it.
    pub(crate) fn shown(&self, slot: &Slot) -> Option<String> {
        self.session.value(slot).map(|v| self.lang.number(v))
    }

    pub(crate) fn edit(&mut self, target: Target) {
        self.commit_typing();
        // One thing at a time.
        if self.sketching.is_some() || self.creating.is_some() {
            return;
        }
        if let Target::Feature(name) = &target
            && self.session.feature(name).is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)))
        {
            return sketching::start(self, name);
        }
        self.session.edit(target);
    }

    /// Escape: one level up.
    fn back(&mut self) {
        if self.sketching.is_some() {
            sketching::back(self);
        } else if self.creating.is_some() {
            creating::back(self);
        } else {
            self.session.back();
        }
        self.refused = None;
    }

    pub(crate) fn undo(&mut self) {
        self.commit_typing();
        self.session.undo();
    }

    pub(crate) fn redo(&mut self) {
        self.commit_typing();
        self.session.redo();
    }

    pub(crate) fn ask_open(&mut self, ctx: &egui::Context) {
        let title = self.lang.t("Ouvrir une pièce", "Open a part");
        let filter = self.lang.t("Pièce Oxcad", "Oxcad part");
        let mut dialog = rfd::FileDialog::new().set_title(title).add_filter(filter, &["part"]);
        if let Some(folder) = self.session.document.as_ref().and_then(|d| d.path().parent()) {
            dialog = dialog.set_directory(folder);
        }
        self.file_thread(ctx, move || dialog.pick_file().map_or(FileAnswer::Nothing, FileAnswer::Open));
    }

    pub(crate) fn ask_export(&mut self, ctx: &egui::Context) {
        self.commit_typing();
        let (Some(scene), Some(document)) = (&self.session.scene, &self.session.document) else { return };
        if !self.session.can_export() {
            return;
        }
        let scene = scene.clone();
        let name = document.path().with_extension("stl");
        let mut dialog = rfd::FileDialog::new()
            .set_title(self.lang.t("Exporter en STL", "Export as STL"))
            .add_filter("STL", &["stl"]);
        if let (Some(folder), Some(file)) = (name.parent(), name.file_name()) {
            dialog = dialog.set_directory(folder).set_file_name(file.to_string_lossy());
        }
        self.file_thread(ctx, move || match dialog.save_file() {
            Some(path) => FileAnswer::Export(export_stl(&scene, &path)),
            None => FileAnswer::Nothing,
        });
    }

    /// File windows wait for the user: never on the thread that draws.
    fn file_thread(&mut self, ctx: &egui::Context, work: impl FnOnce() -> FileAnswer + Send + 'static) {
        self.file_window = true;
        self.notice = None;
        let (answers, ctx) = (self.answers.0.clone(), ctx.clone());
        thread::spawn(move || {
            let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or(FileAnswer::Nothing);
            let _ = answers.send(answer);
            ctx.request_repaint();
        });
    }

    fn take_answers(&mut self) {
        while let Ok(answer) = self.answers.1.try_recv() {
            self.file_window = false;
            match answer {
                FileAnswer::Open(path) => self.open(&path),
                FileAnswer::Export(Ok(())) => self.notice = Some(Notice::Exported),
                FileAnswer::Export(Err(_)) => self.notice = Some(Notice::CannotExport),
                FileAnswer::Nothing => {}
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)));
        if pressed(Modifiers::COMMAND, Key::O) && !self.file_window {
            self.ask_open(ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            // In a field, Escape forgets what was typed there.
            if self.typing.take().is_none() {
                self.back();
            }
        }
        // A field being typed in has its own undo.
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            self.redo();
        } else if pressed(Modifiers::COMMAND, Key::Z) {
            self.undo();
        }
        if pressed(Modifiers::NONE, Key::F) {
            self.fit = true;
        }
    }

    /// Never closes on unsaved changes without saying so once.
    fn check_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            self.commit_typing();
            if !self.session.is_saved() && !self.close_warned {
                self.close_warned = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        self.close_warned &= !self.session.is_saved();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.set_theme(if self.dark { Theme::Dark } else { Theme::Light });
        self.take_answers();
        self.session.poll();
        self.check_close(&ctx);
        self.shortcuts(&ctx);
        self.layout(ui);
    }
}

pub(crate) const ERROR: Color32 = Color32::from_rgb(0xe0, 0x50, 0x50);

/// Colours of the mock-up.
fn visuals(dark: bool) -> Visuals {
    let hex = |c: u32| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
    let (mut v, panel, field, text, accent, line) = if dark {
        (Visuals::dark(), 0x22262c, 0x1b1e23, 0xe3e6ea, 0x2f6fd0, 0x3a404a)
    } else {
        (Visuals::light(), 0xf8f9fa, 0xffffff, 0x1f2329, 0x9cc3fb, 0xcfd4db)
    };
    v.panel_fill = hex(panel);
    v.window_fill = hex(panel);
    v.extreme_bg_color = hex(field);
    v.override_text_color = Some(hex(text));
    v.selection.bg_fill = hex(accent);
    v.widgets.noninteractive.bg_stroke.color = hex(line);
    v
}
