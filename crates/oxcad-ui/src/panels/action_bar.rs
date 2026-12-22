//! One thing at a time: the tools, or the settings of one function with ✔ and ✖ at the bottom.

use crate::app::{App, ERROR};
use crate::session::{Slot, Target};
use crate::words::{Names, dimension, typed_number};
use egui::{self, Align, Button, ComboBox, Grid, Id, Layout, Panel, ScrollArea, TextEdit};
use oxcad_model::{Constraint, ConstraintKind, EdgeQuery, FeatureKind, clearance_diameter};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    ui.add_space(4.);
    match app.session.editing.as_ref().map(|e| e.target.clone()) {
        Some(target) => settings(app, ui, &target),
        None => tools(app, ui),
    }
}

fn tools(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    ui.heading(lang.t("Outils", "Tools"));
    ui.separator();
    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
        if app.session.document.is_none()
            && ui.add_enabled(!app.file_window, Button::new(lang.t("Ouvrir une pièce…", "Open a part…"))).clicked()
        {
            app.ask_open(ui.ctx());
        }
        let can_export = app.session.is_up_to_date() && !app.file_window;
        if ui.add_enabled(can_export, Button::new(lang.t("Exporter en STL…", "Export as STL…"))).clicked() {
            app.ask_export(ui.ctx());
        }
    });
}

fn settings(app: &mut App, ui: &mut egui::Ui, target: &Target) {
    let lang = app.lang;
    let Some(names) = app.session.names() else { return };
    let waiting = app.session.question().is_some();
    if ui.add_enabled(!waiting, Button::new(lang.t("‹ Outils", "‹ Tools")).frame(false)).clicked() {
        app.commit_typing();
        app.session.accept();
        return;
    }
    ui.heading(match target {
        Target::Params => lang.t("Paramètres", "Parameters").to_string(),
        Target::Feature(name) => names.feature(lang, name),
    });
    ui.separator();
    let mut close = None;
    Panel::bottom("accept").resizable(false).show(ui, |ui| {
        ui.add_space(6.);
        ui.columns(2, |columns| {
            let size = [columns[0].available_width(), 30.];
            let accept = Button::new(format!("✔ {}", lang.t("Terminé", "Done")));
            if columns[0].add_enabled_ui(!waiting, |ui| ui.add_sized(size, accept)).inner.clicked() {
                close = Some(true);
            }
            let cancel = Button::new(format!("✖ {}", lang.t("Annuler", "Cancel")));
            let hint = lang.t("Revenir aux valeurs de départ", "Back to the values at the start");
            if columns[1].add_sized(size, cancel).on_hover_text(hint).clicked() {
                close = Some(false);
            }
        });
        ui.add_space(4.);
    });
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match target {
        Target::Params => {
            let params = app.session.part().map(|p| p.params.clone()).unwrap_or_default();
            for param in params {
                number(app, ui, &names, &names.param(lang, &param.name), Slot::Param(param.name));
            }
        }
        Target::Feature(name) => feature(app, ui, &names, name),
    });
    match close {
        Some(true) => {
            app.commit_typing();
            app.session.accept();
        }
        Some(false) => {
            app.typing = None;
            app.session.cancel();
        }
        None => {}
    }
}

fn feature(app: &mut App, ui: &mut egui::Ui, names: &Names, name: &str) {
    let lang = app.lang;
    let Some(kind) = app.session.feature(name).map(|f| f.kind.clone()) else { return };
    let field = |field| Slot::Field(name.to_string(), field);
    match &kind {
        FeatureKind::Sketch(sketch) => {
            row(ui, lang.t("Plan", "Plane"), &format!("{:?}", sketch.plane));
            row(ui, lang.t("Traits", "Lines"), &sketch.curves.len().to_string());
            let dimensions = sketch.constraints.iter().filter_map(|c| Some((c, dimension(&c.kind)?)));
            for (i, (constraint, (_, fr, en))) in dimensions.enumerate() {
                let label = format!("{} {} · {}", lang.t("Cote", "Dimension"), i + 1, lang.t(fr, en));
                number(app, ui, names, &label, Slot::Dimension(name.to_string(), constraint.name.clone()));
            }
            ui.weak(lang.t("Le dessin ne se modifie pas encore ici.", "The drawing cannot be changed here yet."));
        }
        FeatureKind::Extrude(extrude) => {
            row(ui, lang.t("Esquisse", "Sketch"), &names.feature(lang, &extrude.profile));
            number(app, ui, names, lang.t("Longueur", "Length"), field("distance"));
            let side = if extrude.symmetric {
                lang.t("Des deux côtés", "Both sides")
            } else {
                lang.t("D'un seul côté", "One side")
            };
            row(ui, lang.t("Sens", "Direction"), side);
        }
        FeatureKind::Fillet { edges, .. } => {
            number(app, ui, names, lang.t("Rayon", "Radius"), field("radius"));
            edge_list(app, ui, names, edges);
        }
        FeatureKind::Chamfer { edges, .. } => {
            number(app, ui, names, lang.t("Largeur", "Width"), field("distance"));
            edge_list(app, ui, names, edges);
        }
        FeatureKind::Hole(hole) => {
            ui.weak(lang.t("Face percée", "Drilled face"));
            ui.label(names.face(lang, &hole.face.name));
            ui.horizontal(|ui| {
                let label = ui.label(lang.t("Vis", "Screw"));
                let screw = ComboBox::from_id_salt("screw").selected_text(&hole.size).show_ui(ui, |ui| {
                    for size in
                        ["M2", "M3", "M4", "M5", "M6", "M8"].into_iter().filter(|s| clearance_diameter(s).is_some())
                    {
                        if ui.selectable_label(hole.size == size, size).clicked() {
                            app.session.set_hole_size(name, size);
                        }
                    }
                });
                screw.response.labelled_by(label.id);
                ui.weak(format!("Ø {} mm", lang.number(hole.diameter)));
            });
            ui.add_space(6.);
            ui.weak(lang.t("Distances depuis le milieu de la face", "Distances from the middle of the face"));
            for i in 0..hole.at.len() {
                ui.strong(format!("{} {}", lang.t("Trou", "Hole"), i + 1));
                let at = |axis| Slot::HoleAt(name.to_string(), i, axis);
                number(app, ui, names, lang.t("Le long", "Along"), at(0));
                number(app, ui, names, lang.t("En travers", "Across"), at(1));
            }
        }
    }
}

fn edge_list(app: &App, ui: &mut egui::Ui, names: &Names, edges: &[EdgeQuery]) {
    ui.add_space(6.);
    ui.weak(app.lang.t("Arêtes", "Edges"));
    for edge in edges {
        ui.label(names.edge(app.lang, &edge.kind));
    }
}

fn row(ui: &mut egui::Ui, label: &str, value: &str) {
    Grid::new(label).num_columns(2).min_col_width(110.).show(ui, |ui| {
        ui.label(label);
        ui.label(value);
    });
}

/// A length, or an angle of a sketch. It goes in the part with Enter or when the field is left.
fn number(app: &mut App, ui: &mut egui::Ui, names: &Names, label: &str, slot: Slot) {
    let lang = app.lang;
    let shown = app.shown(&slot);
    let mut text = match &app.typing {
        Some((typed, text)) if *typed == slot => text.clone(),
        _ => shown.clone().unwrap_or_else(|| "?".into()),
    };
    let question = app.session.question().filter(|q| q.slot == slot).cloned();
    if let Some(question) = &question {
        text = lang.number(question.value);
    }
    let angle = |c: &Constraint| matches!(c.kind, ConstraintKind::Angle { .. });
    let unit = match &slot {
        Slot::Dimension(sketch, name) => match app.session.feature(sketch).map(|f| &f.kind) {
            Some(FeatureKind::Sketch(s)) if s.constraints.iter().any(|c| c.name == *name && angle(c)) => "°",
            _ => "mm",
        },
        _ => "mm",
    };
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(unit);
            let wrong = typed_number(&text).is_none();
            let mut edit = TextEdit::singleline(&mut text).id(Id::unique(&slot)).desired_width(70.);
            if wrong {
                edit = edit.text_color(ERROR);
            }
            let field = ui.add_enabled(app.session.question().is_none(), edit);
            if field.changed() {
                app.typing = Some((slot.clone(), text));
            }
            if field.lost_focus() && app.typing.as_ref().is_some_and(|t| t.0 == slot) {
                app.commit_typing();
            }
            let name =
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(label).wrap()));
            field.labelled_by(name.inner.id);
        });
    });
    let Some(expr) = app.session.expr(&slot) else { return };
    let calculation = names.calculation(lang, expr);
    let linked = match &expr.kind {
        oxcad_model::ExprKind::Param(_) => Some(lang.t("Suit", "Follows")),
        oxcad_model::ExprKind::Binary(..) => Some(lang.t("Calculé", "Computed")),
        _ => None,
    };
    if let Some(linked) = linked {
        ui.weak(format!("{linked}{}{calculation}", lang.t(" : ", ": ")));
    }
    if let Some(question) = question {
        let value = lang.number(question.value);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                if let Some(param) = &question.param {
                    let param = names.param(lang, param);
                    let everywhere = match lang {
                        crate::words::Lang::Fr => format!("Changer « {param} » partout : {value} {unit}"),
                        crate::words::Lang::En => format!("Change “{param}” everywhere: {value} {unit}"),
                    };
                    if ui.add(Button::new(everywhere).wrap()).clicked() {
                        app.session.answer(true);
                    }
                }
                let here = format!("{value} {unit} {}", lang.t("ici seulement", "here only"));
                if ui.button(here).clicked() {
                    app.session.answer(false);
                }
                if ui.button(lang.t("Ne rien changer", "Change nothing")).clicked() {
                    app.session.back();
                }
            });
        });
    }
}
