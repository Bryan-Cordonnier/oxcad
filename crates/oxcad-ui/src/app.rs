//! State of the window and where each panel goes. To change the layout, change [`App::layout`].

use crate::camera::Camera;
use crate::creating::Creating;
use crate::panels::{action_bar, palette, top_bar, tree, viewport};
use crate::render;
use crate::scene::Hit;
use crate::session::{Session, Slot, Target, export_3mf, export_stl};
use crate::sketching::Sketching;
use crate::words::{Lang, typed_number};
use crate::{creating, sketching};
use egui::{self, Color32, Event, Key, KeyboardShortcut, Modifiers, Panel, Theme, Visuals};
use oxcad_model::FeatureKind;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

/// Last thing worth telling about files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    CannotOpen,
    CannotCreate,
    Exported(Format),
    CannotExport(Format),
    /// A new function is being set up: another part would drop it.
    Unfinished,
    /// A function that others use cannot be deleted: its internal name, then theirs.
    InUse(String, Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Stl,
    ThreeMf,
}

/// What comes back from the threads that show the file windows.
enum FileAnswer {
    Open(PathBuf),
    Export(Format, io::Result<()>),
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
    pub camera: Camera,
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
    /// A field of a new function had the keyboard at the last frame: egui takes it away before Escape gets here.
    in_field: bool,
    pub(crate) notice: Option<Notice>,
    pub(crate) file_window: bool,
    /// The user was told that closing now loses changes.
    pub(crate) close_warned: bool,
    /// What was typed in a field and is not a number, until the field is typed in again.
    pub(crate) rejected: Option<(Slot, String)>,
    /// The search for a tool, when open.
    pub(crate) palette: Option<palette::Palette>,
    /// Where new parts go, in `Oxcad/Sans titre/`.
    pub documents: PathBuf,
    /// When the file of the part was last compared with the window, in seconds of the clock of egui.
    pub disk_checked: f64,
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
            in_field: false,
            notice: None,
            file_window: false,
            close_warned: false,
            rejected: None,
            palette: None,
            documents: documents_folder(),
            disk_checked: 0.,
            answers: channel(),
        }
    }

    fn layout(&mut self, ui: &mut egui::Ui) {
        Panel::top("top").show(ui, |ui| top_bar::show(self, ui));
        Panel::left("tree").default_size(260.).min_size(200.).show(ui, |ui| tree::show(self, ui));
        Panel::right("actions").resizable(false).exact_size(300.).show(ui, |ui| action_bar::show(self, ui));
        egui::CentralPanel::no_frame().show(ui, |ui| viewport::show(self, ui));
        palette::show(self, ui.ctx());
    }

    /// Another part would drop the function being set up. Says so when there is one.
    fn is_unfinished(&mut self) -> bool {
        // Until its plane is chosen, a sketch has nothing to lose.
        let unfinished = self.creating.as_ref().is_some_and(|c| c.tool != creating::Tool::Sketch);
        if unfinished {
            self.notice = Some(Notice::Unfinished);
        }
        unfinished
    }

    pub fn open(&mut self, path: &Path) {
        if self.is_unfinished() {
            return;
        }
        self.commit_typing();
        // The warning about the unsaved part stays on the screen, with its two ways out.
        if !self.session.is_saved() || self.session.question().is_some() {
            return;
        }
        match self.session.open(path) {
            Ok(()) => {
                (self.sketching, self.creating) = (None, None);
                (self.notice, self.row, self.refused, self.rejected) = (None, None, None, None);
                (self.camera, self.fit) = (Camera::default(), true);
            }
            Err(_) => self.notice = Some(Notice::CannotOpen),
        }
    }

    /// A part without anything in it, in the folder of the parts without a project (decision of 20/12).
    pub fn new_part(&mut self) {
        if self.is_unfinished() {
            return;
        }
        self.commit_typing();
        if !self.session.is_saved() || self.session.question().is_some() {
            return;
        }
        match create_part(&self.documents.join("Oxcad").join("Sans titre")) {
            Ok(path) => self.open(&path),
            Err(_) => self.notice = Some(Notice::CannotCreate),
        }
    }

    /// Deletes a function that no other one uses.
    pub(crate) fn delete(&mut self, feature: &str) {
        self.commit_typing();
        if self.sketching.is_some() || self.creating.is_some() || self.session.question().is_some() {
            return;
        }
        let Some(text) = self.session.document.as_ref().map(|d| d.text().to_string()) else { return };
        let users = oxcad_lang::users(&text, feature);
        if !users.is_empty() {
            self.notice = Some(Notice::InUse(feature.to_string(), users));
            return;
        }
        let Ok(text) = oxcad_lang::remove(&text, &[feature]) else { return };
        self.session.accept();
        if self.session.apply(text).is_ok() {
            (self.notice, self.row, self.refused) = (None, None, None);
        }
    }

    /// Gives up the changes that could not be saved.
    pub(crate) fn reload(&mut self) {
        let Some(path) = self.session.document.as_ref().map(|d| d.path().to_path_buf()) else { return };
        match self.session.open(&path) {
            // Their faces and edges were chosen on the version given up.
            Ok(()) => (self.sketching, self.creating, self.typing) = (None, None, None),
            Err(_) => self.notice = Some(Notice::CannotOpen),
        }
    }

    /// Puts the number being typed in the part. Called when the field loses the focus, and before anything that
    /// depends on the values. Says whether nothing is left to correct on the drawing.
    pub(crate) fn commit_typing(&mut self) -> bool {
        if !sketching::keep_measure(self) {
            return false;
        }
        let Some((slot, text)) = self.typing.take() else { return true };
        // The field shows rounded values: only what the user changed counts.
        if Some(&text) != self.shown(&slot).as_ref() {
            match typed_number(&text) {
                Some(value) => {
                    (self.notice, self.rejected) = (None, None);
                    // Would be shown as 0.
                    let value = if self.lang.number(value) == "0" { 0. } else { value };
                    self.session.enter(slot, value);
                }
                None => {
                    sketching::not_a_number(self);
                    self.rejected = Some((slot, text));
                }
            }
        }
        true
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
        self.rejected = None;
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

    /// Nothing of a function being set up is in the part: there is nothing of it to undo.
    pub(crate) fn undo(&mut self) {
        if self.creating.is_none() {
            self.commit_typing();
            self.session.undo();
        }
    }

    pub(crate) fn redo(&mut self) {
        if self.creating.is_none() {
            self.commit_typing();
            self.session.redo();
        }
    }

    pub(crate) fn ask_open(&mut self, ctx: &egui::Context) {
        if self.is_unfinished() {
            return;
        }
        let title = self.lang.t("Ouvrir une pièce", "Open a part");
        let filter = self.lang.t("Pièce Oxcad", "Oxcad part");
        let mut dialog = rfd::FileDialog::new().set_title(title).add_filter(filter, &["part"]);
        if let Some(folder) = self.session.document.as_ref().and_then(|d| d.path().parent()) {
            dialog = dialog.set_directory(folder);
        }
        self.file_thread(ctx, move || dialog.pick_file().map_or(FileAnswer::Nothing, FileAnswer::Open));
    }

    pub(crate) fn ask_export(&mut self, ctx: &egui::Context, format: Format) {
        self.commit_typing();
        let (Some(scene), Some(document)) = (&self.session.scene, &self.session.document) else { return };
        if !self.session.can_export() {
            return;
        }
        let scene = scene.clone();
        let (kind, extension, title) = match format {
            Format::Stl => ("STL", "stl", self.lang.t("Exporter en STL", "Export as STL")),
            Format::ThreeMf => ("3MF", "3mf", self.lang.t("Exporter en 3MF", "Export as 3MF")),
        };
        let name = document.path().with_extension(extension);
        let mut dialog = rfd::FileDialog::new().set_title(title).add_filter(kind, &[extension]);
        if let (Some(folder), Some(file)) = (name.parent(), name.file_name()) {
            dialog = dialog.set_directory(folder).set_file_name(file.to_string_lossy());
        }
        self.file_thread(ctx, move || match dialog.save_file() {
            Some(path) => FileAnswer::Export(
                format,
                match format {
                    Format::Stl => export_stl(&scene, &path),
                    Format::ThreeMf => export_3mf(&scene, &path),
                },
            ),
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
                FileAnswer::Export(format, Ok(())) => self.notice = Some(Notice::Exported(format)),
                FileAnswer::Export(format, Err(_)) => self.notice = Some(Notice::CannotExport(format)),
                FileAnswer::Nothing => {}
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)));
        if pressed(Modifiers::COMMAND, Key::O) && !self.file_window {
            self.ask_open(ctx);
        }
        if pressed(Modifiers::COMMAND, Key::N) && !self.file_window {
            self.new_part();
        }
        // The palette takes the keys while it is open.
        if self.palette.is_some() {
            return palette::keys(self, ctx);
        }
        // The character, whatever key gives it on this keyboard.
        let slash = !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| {
                let typed = |e: &Event| matches!(e, Event::Text(t) if t == "/");
                let found = i.events.iter().any(typed);
                i.events.retain(|e| !typed(e));
                found
            });
        if pressed(Modifiers::COMMAND, Key::K) || slash {
            self.commit_typing();
            self.palette = Some(palette::Palette::default());
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            // In a field, Escape forgets what was typed there.
            if self.typing.take().is_none() && !self.in_field {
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
        if let Some(Target::Feature(feature)) = self.row.clone()
            && self.sketching.is_none()
            && pressed(Modifiers::NONE, Key::Delete)
        {
            self.delete(&feature);
        }
    }

    /// What the AI access, or anything else, writes in the file is taken, about once per second.
    fn watch_the_file(&mut self, ctx: &egui::Context) {
        const EVERY: f64 = 1.;
        if self.session.document.is_none() {
            return;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(EVERY));
        let now = ctx.input(|i| i.time);
        if now - self.disk_checked >= EVERY && self.creating.is_none() && self.typing.is_none() {
            self.disk_checked = now;
            if self.session.look_at_the_disk() {
                self.notice = None;
            }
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
        let volume = |s: &Session| s.scene.as_ref().is_some_and(|s| !s.mesh.triangles.is_empty());
        let had_volume = volume(&self.session);
        // The first volume of a new part is shown whole.
        self.fit |= self.session.poll()
            && !had_volume
            && volume(&self.session)
            && self.sketching.is_none()
            && self.creating.as_mut().is_none_or(|c| !std::mem::replace(&mut c.framed, true));
        self.watch_the_file(&ctx);
        self.check_close(&ctx);
        self.shortcuts(&ctx);
        self.layout(ui);
        self.in_field = self.creating.is_some() && ctx.text_edit_focused();
        creating::refresh(self);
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

/// The folder of documents of the user, as the desktop names it.
// shortcut: Linux only, ask the system when Oxcad is built for another one.
fn documents_folder() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let config = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    let folders = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let named = folders.lines().find_map(|l| l.trim().strip_prefix("XDG_DOCUMENTS_DIR="));
    match named.map(|v| v.trim_matches('"')) {
        Some(path) if path.starts_with('/') => path.into(),
        Some(path) => home.join(path.strip_prefix("$HOME/").unwrap_or("Documents")),
        None => home.join("Documents"),
    }
}

/// Writes `Pièce N.part`, never over a file that exists.
fn create_part(folder: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    for n in 1.. {
        let name = format!("Pièce {n}");
        let text = oxcad_lang::new_part(&name).map_err(|e| io::Error::other(e.message))?;
        let path = folder.join(format!("{name}.part"));
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                return match file.write_all(text.as_bytes()) {
                    Ok(()) => Ok(path),
                    // Nothing but an empty file.
                    Err(e) => fs::remove_file(&path).and(Err(e)),
                };
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!("the numbers never run out")
}
