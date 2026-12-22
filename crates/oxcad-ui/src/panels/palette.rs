//! Every tool in one list, shown in the action bar and searched with `/` or Ctrl+K.

use crate::app::{App, Format};
use crate::creating::{self, Tool};
use crate::session::Target;
use crate::sketching;
use egui::{self, Align, Align2, Button, Id, Key, Layout, Modifiers, TextEdit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    NewPart,
    Open,
    Tool(Tool),
    Export(Format),
    Params,
    /// A tool of the sketch being drawn.
    Sketch(usize),
}

pub struct Entry {
    pub command: Command,
    pub group: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    /// Why it cannot be used now.
    pub blocked: Option<&'static str>,
}

#[derive(Default)]
pub struct Palette {
    query: String,
    selected: usize,
}

pub fn commands(app: &App) -> Vec<Entry> {
    let lang = app.lang;
    let entry = |command, group, label, hint, blocked| Entry { command, group, label, hint, blocked };
    if app.sketching.is_some() {
        let group = lang.t("Esquisse", "Sketch");
        let tools = sketching::tools(app).into_iter().enumerate();
        return tools.map(|(i, (fr, en))| entry(Command::Sketch(i), group, lang.t(fr, en), "", None)).collect();
    }
    let mut all = Vec::new();
    for tool in Tool::ALL {
        let group = match tool {
            Tool::Sketch => lang.t("Esquisse", "Sketch"),
            _ => lang.t("Fonctions", "Features"),
        };
        let ((fr, en), hint) = (tool.label(), tool.hint());
        let blocked = creating::blocked(app, tool).map(|(fr, en)| lang.t(fr, en));
        all.push(entry(Command::Tool(tool), group, lang.t(fr, en), lang.t(hint.0, hint.1), blocked));
    }
    let export = lang.t("Exporter", "Export");
    let busy = lang.t("Une fenêtre de fichier est déjà ouverte.", "A file window is already open.");
    let busy = app.file_window.then_some(busy);
    let blocked = busy.or_else(|| {
        // A tool that needs a volume waits for the same things.
        let why = creating::blocked(app, Tool::Fillet).unwrap_or((
            "Ajoutez ou annulez d'abord la fonction en cours.",
            "Add or cancel the current function first.",
        ));
        (!app.session.can_export()).then_some(lang.t(why.0, why.1))
    });
    for (format, fr, en, hint) in [
        (Format::Stl, "Exporter en STL…", "Export as STL…", lang.t("Pour imprimer", "To print")),
        (
            Format::ThreeMf,
            "Exporter en 3MF…",
            "Export as 3MF…",
            lang.t("Pour imprimer, chaque morceau gardé", "To print, each body kept"),
        ),
    ] {
        all.push(entry(Command::Export(format), export, lang.t(fr, en), hint, blocked));
    }
    let file = lang.t("Fichier", "File");
    if app.session.part().is_some_and(|p| !p.params.is_empty()) {
        all.push(entry(Command::Params, file, lang.t("Paramètres", "Parameters"), "", None));
    }
    all.push(entry(Command::NewPart, file, lang.t("Nouvelle pièce", "New part"), "Ctrl+N", None));
    all.push(entry(Command::Open, file, lang.t("Ouvrir une pièce…", "Open a part…"), "Ctrl+O", busy));
    all
}

pub fn run(app: &mut App, ctx: &egui::Context, command: Command) {
    match command {
        Command::NewPart => app.new_part(),
        Command::Open => app.ask_open(ctx),
        Command::Tool(tool) => creating::start(app, tool),
        Command::Export(format) => app.ask_export(ctx, format),
        Command::Params => {
            creating::cancel(app);
            app.edit(Target::Params);
        }
        Command::Sketch(tool) => sketching::choose(app, tool),
    }
}

/// Lower case without accents: "Congé" is found by "conge".
fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn found(app: &App, query: &str) -> Vec<Entry> {
    let query = plain(query.trim());
    commands(app).into_iter().filter(|e| plain(e.label).contains(&query)).collect()
}

/// Arrows, Enter and Escape, taken before the field sees them.
pub fn keys(app: &mut App, ctx: &egui::Context) {
    let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let Some(palette) = &app.palette else { return };
    let entries = found(app, &palette.query);
    let mut selected = palette.selected.min(entries.len().saturating_sub(1));
    if pressed(Key::ArrowDown) && selected + 1 < entries.len() {
        selected += 1;
    }
    if pressed(Key::ArrowUp) {
        selected = selected.saturating_sub(1);
    }
    if pressed(Key::Escape) {
        app.palette = None;
    } else if pressed(Key::Enter) {
        if let Some(entry) = entries.get(selected).filter(|e| e.blocked.is_none()) {
            app.palette = None;
            run(app, ctx, entry.command);
        }
    } else if let Some(palette) = &mut app.palette {
        palette.selected = selected;
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let lang = app.lang;
    let Some(mut palette) = app.palette.take() else { return };
    let mut chosen = None;
    let mut open = true;
    egui::Window::new("search").title_bar(false).resizable(false).anchor(Align2::CENTER_TOP, [0., 60.]).show(
        ctx,
        |ui| {
            ui.set_width(320.);
            let label = ui.label(lang.t("Chercher un outil", "Search for a tool"));
            let id = Id::unique("search");
            ui.memory_mut(|m| m.request_focus(id));
            let field = ui.add(TextEdit::singleline(&mut palette.query).id(id).desired_width(f32::INFINITY));
            if field.labelled_by(label.id).changed() {
                palette.selected = 0;
            }
            let entries = found(app, &palette.query);
            if entries.is_empty() {
                ui.weak(lang.t("Aucun outil de ce nom.", "No tool has this name."));
            }
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                for (i, entry) in entries.iter().enumerate() {
                    let button = Button::selectable(i == palette.selected, entry.label);
                    let button = ui.add_enabled(entry.blocked.is_none(), button);
                    let button = match entry.blocked {
                        Some(why) => button.on_disabled_hover_text(why),
                        None => button,
                    };
                    if button.clicked() {
                        chosen = Some(entry.command);
                        open = false;
                    }
                }
            });
        },
    );
    if open {
        app.palette = Some(palette);
    }
    if let Some(command) = chosen {
        run(app, ctx, command);
    }
}
