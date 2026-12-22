//! The action bar while a sketch is drawn: its tools, or one of them. The numbers of the sketch can always be changed
//! from here, but while something is drawn.

use crate::app::{App, ERROR};
use crate::panels::action_bar::{number, plane};
use crate::panels::viewport::capital;
use crate::sketching::{self, Element, FINISH, RELATIONS, Relation, TOOLS, Tool};
use crate::words::{self, Lang, sketch_state};
use egui::{self, Align, Button, Layout, Panel, ScrollArea};
use oxcad_engine::SketchReport;
use oxcad_model::FeatureKind;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    let Some(names) = app.session.names() else { return };
    let Some(s) = &app.sketching else { return };
    let (tool, sketch) = (s.tool, s.sketch.clone());
    let title = names.feature(lang, &sketch);
    let waiting = app.session.question().is_some();
    let up = match tool {
        Some(_) => format!("‹ {title}"),
        None => lang.t("‹ Outils", "‹ Tools").to_string(),
    };
    if ui.add_enabled(!waiting, Button::new(up).frame(false)).clicked() {
        match tool {
            Some(_) => sketching::set_tool(app, None),
            None => sketching::finish(app),
        }
        return;
    }
    let (fr, en) = match tool {
        Some(Tool::Relation(_)) => ("Relations", "Relations"),
        Some(tool) => tool.name(),
        None => ("", ""),
    };
    ui.heading(if tool.is_some() { lang.t(fr, en).to_string() } else { title });
    ui.separator();
    let mut finish = false;
    Panel::bottom("finish").resizable(false).show(ui, |ui| {
        ui.add_space(6.);
        let size = [ui.available_width(), 30.];
        ui.add_enabled_ui(!waiting, |ui| {
            finish = ui.add_sized(size, Button::new(format!("✔ {}", lang.t(FINISH.0, FINISH.1)))).clicked();
        });
        ui.add_space(4.);
    });
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_enabled_ui(!waiting, |ui| match tool {
            None => tools(app, ui),
            Some(tool) => {
                if let Tool::Relation(_) = tool {
                    relations(app, ui, Some(tool));
                }
                ui.label(hint(app, tool));
            }
        });
        if let Some(note) = sketching::note_words(app) {
            ui.colored_label(ERROR, capital(&note));
        }
        ui.add_space(4.);
        if matches!(tool, None | Some(Tool::Dimension)) {
            for (slot, label) in sketching::numbers(app) {
                number(app, ui, &names, &label, slot);
            }
        }
        if tool.is_none() {
            ui.add_space(4.);
            state(app, ui);
            ui.add_space(4.);
            if let Some(FeatureKind::Sketch(written)) = app.session.feature(&sketch).map(|f| &f.kind) {
                ui.weak(lang.t("Plan", "Plane"));
                ui.label(plane(app, &names, &written.plane));
            }
        }
    });
    if finish {
        sketching::finish(app);
    }
}

fn tools(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
        for tool in TOOLS {
            let (fr, en) = tool.name();
            if ui.button(lang.t(fr, en)).clicked() {
                sketching::set_tool(app, Some(tool));
            }
        }
    });
    ui.add_space(4.);
    ui.weak(lang.t("Relations", "Relations"));
    relations(app, ui, None);
    if app.sketching.as_ref().is_some_and(|s| !s.selected.is_empty()) {
        ui.add_space(4.);
        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
            let remove = Button::new(lang.t("Supprimer la sélection", "Delete the selection"));
            if ui.add(remove).on_hover_text(lang.t("Suppr", "Delete")).clicked() {
                sketching::delete(app);
            }
        });
    }
}

fn relations(app: &mut App, ui: &mut egui::Ui, current: Option<Tool>) {
    let lang = app.lang;
    ui.columns(2, |columns| {
        for (i, relation) in RELATIONS.into_iter().enumerate() {
            let (tool, (fr, en)) = (Tool::Relation(relation), relation.name());
            let ui = &mut columns[i % 2];
            let size = [ui.available_width(), 22.];
            if ui.add_sized(size, Button::new(lang.t(fr, en)).selected(current == Some(tool))).clicked() {
                sketching::set_tool(app, Some(tool));
            }
        }
    });
}

/// What to do now, one step at a time.
fn hint(app: &App, tool: Tool) -> &'static str {
    let lang = app.lang;
    let element = app.sketching.as_ref().and_then(|s| s.element.as_ref());
    match (tool, element) {
        (Tool::Line, None) => lang.t("Cliquez le départ du trait.", "Click where the line starts."),
        (Tool::Line, _) => lang.t(
            "Cliquez la fin du trait. Les traits s'enchaînent ; revenez au premier point pour fermer, ou Échap pour arrêter.",
            "Click where the line ends. Lines follow each other; come back to the first point to close, or Escape to stop.",
        ),
        (Tool::Rectangle, None) => lang.t("Cliquez un coin.", "Click a corner."),
        (Tool::Rectangle, _) => lang.t("Cliquez le coin opposé.", "Click the opposite corner."),
        (Tool::Circle, None) => lang.t("Cliquez le centre.", "Click the center."),
        (Tool::Circle, _) => lang.t("Écartez la souris et cliquez pour la taille.", "Move away and click for the size."),
        (Tool::Arc, None) => lang.t("Cliquez le départ de l'arc.", "Click where the arc starts."),
        (Tool::Arc, Some(Element::Arc(..))) => {
            lang.t("Cliquez un point de l'arc pour le courber.", "Click a point of the arc to bend it.")
        }
        (Tool::Arc, _) => lang.t("Cliquez la fin de l'arc.", "Click where the arc ends."),
        (Tool::Dimension, None) => lang.t(
            "Cliquez un trait, un cercle ou un arc, ou bien deux points.",
            "Click a line, a circle or an arc, or two points.",
        ),
        (Tool::Dimension, Some(_)) if app.sketching.as_ref().is_some_and(|s| s.measured().is_some()) => lang.t(
            "Tapez la valeur puis Entrée. Ou cliquez un autre trait ou un point pour mesurer entre les deux.",
            "Type the value then Enter. Or click another line or a point to measure between both.",
        ),
        (Tool::Dimension, _) => lang.t("Cliquez un autre point, ou un trait.", "Click another point, or a line."),
        (Tool::Relation(Relation::Horizontal | Relation::Vertical), _) => lang.t("Cliquez un trait.", "Click a line."),
        (Tool::Relation(_), None) => lang.t("Cliquez le premier trait.", "Click the first line."),
        (Tool::Relation(_), _) => lang.t("Cliquez le deuxième trait.", "Click the second line."),
    }
}

/// What is missing before a function can use the sketch.
fn state(app: &App, ui: &mut egui::Ui) {
    let lang: Lang = app.lang;
    let Some(s) = &app.sketching else { return };
    let Some(d) = &s.drawing else {
        if let (Some(error), Some((text, part))) = (&s.wrong, app.session.shown()) {
            ui.colored_label(ERROR, capital(&words::error(lang, text, part.ok(), error)));
        }
        return;
    };
    if let Some(error) = &d.conflict {
        ui.colored_label(ERROR, capital(words::reason(lang, error.diagnostic.code)));
        ui.label(lang.t(
            "En rouge : ce qui se contredit. Changez une de ces cotes ou enlevez-la.",
            "In red: what contradicts itself. Change one of these dimensions or remove it.",
        ));
        return;
    }
    if d.is_empty() {
        ui.weak(lang.t("Rien de dessiné : choisissez un outil.", "Nothing drawn: choose a tool."));
        return;
    }
    let redundant = d.redundant.iter().map(|c| d.sketch.constraints[*c].name.clone()).collect();
    let report = SketchReport { freedom: d.freedom, redundant, conflict: Vec::new(), unfinished: None };
    ui.label(sketch_state(lang, &report));
    if d.freedom > 0 {
        ui.weak(lang.t("En bleu : ce qui peut encore bouger.", "In blue: what can still move."));
    }
    match &d.open {
        _ if d.sketch.curves.is_empty() => {}
        Some(error) => _ = ui.label(capital(words::reason(lang, error.code))),
        None => _ = ui.label(lang.t("✔ Le contour est fermé.", "✔ The outline is closed.")),
    }
}
