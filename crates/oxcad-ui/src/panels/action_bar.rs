//! One thing at a time: the tools, or the settings of one function with ✔ and ✖ at the bottom.

use crate::app::{App, ERROR};
use crate::panels::palette::{self, Command};
use crate::panels::{creating_bar, sketch_bar};
use crate::session::{Slot, Target};
use crate::words::{Lang, Names, dimension, is_from_elsewhere, not_a_number, sketch_state, typed_number};
use egui::{self, Align, Button, ComboBox, Grid, Id, Layout, Panel, ScrollArea, TextEdit};
use oxcad_model::*;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    ui.add_space(4.);
    if app.sketching.is_some() {
        return sketch_bar::show(app, ui);
    }
    if app.creating.is_some() {
        return creating_bar::show(app, ui);
    }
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
        if ui.add(Button::new(lang.t("Chercher…", "Search…")).shortcut_text("/")).clicked() {
            app.palette = Some(palette::Palette::default());
        }
        let mut group = "";
        for entry in palette::commands(app) {
            // Parts are opened from the menu once there is one, and parameters from the tree.
            if matches!(entry.command, Command::Params)
                || app.session.document.is_some() && matches!(entry.command, Command::NewPart | Command::Open)
            {
                continue;
            }
            if entry.group != group {
                group = entry.group;
                ui.add_space(6.);
                ui.weak(group);
            }
            let button = ui.add_enabled(entry.blocked.is_none(), Button::new(entry.label));
            let button = button.on_hover_text(entry.hint);
            let button = match entry.blocked {
                Some(why) => button.on_disabled_hover_text(why),
                None => button,
            };
            if button.clicked() {
                palette::run(app, ui.ctx(), entry.command);
            }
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
                if is_from_elsewhere(&param.name) {
                    let value = app.shown(&Slot::Param(param.name.clone())).unwrap_or_default();
                    row(
                        ui,
                        &names.param(lang, &param.name),
                        &format!("{value} ({})", lang.t("autre pièce", "other part")),
                    );
                    continue;
                }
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
            ui.weak(lang.t("Plan", "Plane"));
            ui.label(plane(app, names, &sketch.plane));
            if !sketch.curves.is_empty() {
                row(ui, lang.t("Traits", "Lines"), &sketch.curves.len().to_string());
            }
            for (i, rect) in sketch.rects.iter().enumerate() {
                let [w, h] = rect.size.each_ref().map(|v| length(app, v));
                row(ui, &format!("{} {}", lang.t("Rectangle", "Rectangle"), i + 1), &format!("{w} x {h} mm"));
            }
            let dimensions = sketch.constraints.iter().filter_map(|c| Some((c, dimension(&c.kind)?)));
            for (i, (constraint, (_, fr, en))) in dimensions.enumerate() {
                let label = format!("{} {} · {}", lang.t("Cote", "Dimension"), i + 1, lang.t(fr, en));
                number(app, ui, names, &label, Slot::Dimension(name.to_string(), constraint.name.clone()));
            }
            if let Some(state) = app.session.sketch_report(name) {
                ui.label(sketch_state(lang, state));
            }
            ui.weak(lang.t("Le dessin ne se modifie pas encore ici.", "The drawing cannot be changed here yet."));
        }
        FeatureKind::Extrude(extrude) => {
            row(ui, lang.t("Esquisse", "Sketch"), &names.feature(lang, &extrude.profile));
            match &extrude.extent {
                Extent::Distance(_) => number(app, ui, names, lang.t("Longueur", "Length"), field("distance")),
                Extent::UpTo(face) => row(ui, lang.t("Jusqu'à", "Up to"), &names.face(lang, &face.name)),
            }
            row(ui, lang.t("Sens", "Direction"), direction(lang, extrude.direction));
        }
        FeatureKind::Cut(cut) => {
            row(ui, lang.t("Esquisse", "Sketch"), &names.feature(lang, &cut.profile.name));
            let depth = lang.t("Profondeur", "Depth");
            match cut.depth {
                CutDepth::Distance(_) => number(app, ui, names, depth, field("depth")),
                CutDepth::Through => row(ui, depth, lang.t("Traverse tout", "Through all")),
                CutDepth::ThroughNext => row(ui, depth, lang.t("Première paroi", "First wall")),
            }
            if !matches!(cut.depth, CutDepth::Through) {
                row(ui, lang.t("Sens", "Direction"), direction(lang, cut.direction));
            }
        }
        FeatureKind::Revolve(revolve) => {
            row(ui, lang.t("Esquisse", "Sketch"), &names.feature(lang, &revolve.profile.name));
            row(ui, lang.t("Axe", "Axis"), &format!("{:?}", revolve.axis));
            match revolve.angle {
                Some(_) => number(app, ui, names, lang.t("Angle", "Angle"), field("angle")),
                None => row(ui, lang.t("Angle", "Angle"), lang.t("Tour complet", "Full turn")),
            }
        }
        FeatureKind::Shell(shell) => {
            number(app, ui, names, lang.t("Épaisseur", "Thickness"), field("thickness"));
            if let Some(only) = &shell.only {
                row(ui, lang.t("Seulement", "Only"), &names.feature(lang, &only.name));
            }
            ui.weak(lang.t("Faces ouvertes", "Open faces"));
            for face in &shell.open_faces {
                ui.label(names.face(lang, &face.name));
            }
        }
        FeatureKind::Combine(combine) => {
            ui.weak(lang.t("Morceau gardé", "Kept body"));
            ui.label(names.body(lang, &combine.target.name));
            ui.weak(lang.t("Avec", "With"));
            for tool in &combine.tools {
                ui.label(names.body(lang, &tool.name));
            }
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
                    let sizes = ["M2", "M3", "M4", "M5", "M6", "M8"];
                    for size in sizes.into_iter().filter(|s| app.session.accepts_hole_size(name, s)).collect::<Vec<_>>()
                    {
                        if ui.selectable_label(hole.size == size, size).clicked() {
                            app.session.set_hole_size(name, size);
                        }
                    }
                });
                screw.response.labelled_by(label.id);
                ui.weak(format!("Ø {} mm", lang.number(hole.diameter)));
            });
            let depth = lang.t("Profondeur", "Depth");
            match &hole.depth {
                None => row(ui, depth, lang.t("Traverse tout", "Through all")),
                // Comes with the kind of hole, it is not written in the part.
                Some(Expr { kind: ExprKind::Number(value), span }) if !app.session.is_number_written_at(span) => {
                    row(ui, depth, &format!("{} mm", lang.number(*value)));
                }
                Some(_) => number(app, ui, names, depth, field("depth")),
            }
            ui.add_space(6.);
            match &hole.at {
                HolePositions::CentersOf(face) => {
                    ui.weak(lang.t("Au centre de chaque forme de", "At the centre of each shape of"));
                    ui.label(names.face(lang, &face.name));
                }
                HolePositions::Points(points) if points.iter().flatten().any(|v| is_from_other_part(app, v)) => {
                    ui.weak(lang.t("Positions reprises d'une autre pièce", "Positions taken from another part"));
                    for (i, [x, y]) in points.iter().enumerate() {
                        let at = format!("{} / {} mm", length(app, x), length(app, y));
                        row(ui, &format!("{} {}", lang.t("Trou", "Hole"), i + 1), &at);
                    }
                }
                HolePositions::Points(points) => {
                    ui.weak(match hole.face.name.role {
                        FaceRole::Side(_) => {
                            lang.t("Distances depuis le milieu de la face", "Distances from the middle of the face")
                        }
                        FaceRole::Start | FaceRole::End => lang
                            .t("Distances depuis l'origine de l'esquisse", "Distances from the origin of the sketch"),
                        _ => lang.t("Distances depuis l'origine de la pièce", "Distances from the origin of the part"),
                    });
                    for i in 0..points.len() {
                        ui.strong(format!("{} {}", lang.t("Trou", "Hole"), i + 1));
                        let at = |axis| Slot::HoleAt(name.to_string(), i, axis);
                        number(app, ui, names, lang.t("Le long", "Along"), at(0));
                        number(app, ui, names, lang.t("En travers", "Across"), at(1));
                    }
                }
            }
        }
    }
}

/// The language gives them as plain numbers, that are not written in this part.
fn is_from_other_part(app: &App, value: &Expr) -> bool {
    matches!(value.kind, ExprKind::Number(_)) && !app.session.is_number_written_at(&value.span)
}

fn length(app: &App, value: &Expr) -> String {
    app.session.eval(value).map_or("?".into(), |v| app.lang.number(v))
}

fn plane(app: &App, names: &Names, plane: &SketchPlane) -> String {
    let lang = app.lang;
    match plane {
        SketchPlane::Named(plane) => format!("{plane:?}"),
        SketchPlane::Face(face) => names.face(lang, &face.name),
        SketchPlane::Offset(from, distance) => {
            let from = self::plane(app, names, from);
            format!("{from}, {} {} mm", lang.t("décalé de", "moved by"), length(app, distance))
        }
    }
}

fn direction(lang: Lang, direction: Direction) -> &'static str {
    match direction {
        Direction::Symmetric => lang.t("Des deux côtés", "Both sides"),
        Direction::Forward => lang.t("D'un seul côté", "One side"),
        Direction::Backward => lang.t("De l'autre côté", "Other side"),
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
        Slot::Field(_, "angle") => "°",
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
                app.rejected = None;
            }
            if field.lost_focus() && app.typing.as_ref().is_some_and(|t| t.0 == slot) {
                app.commit_typing();
            }
            let name =
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(label).wrap()));
            field.labelled_by(name.inner.id);
        });
    });
    let typed = app.typing.iter().chain(&app.rejected).find(|t| t.0 == slot);
    if let Some((_, typed)) = typed.filter(|t| typed_number(&t.1).is_none()) {
        ui.colored_label(ERROR, not_a_number(lang, typed));
    }
    let Some(expr) = app.session.expr(&slot) else { return };
    let calculation = names.calculation(lang, expr);
    let linked = match &expr.kind {
        ExprKind::Param(_) => Some(lang.t("Suit", "Follows")),
        ExprKind::Binary(..) => Some(lang.t("Calculé", "Computed")),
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
                        Lang::Fr => format!("Changer « {param} » partout : {value} {unit}"),
                        Lang::En => format!("Change “{param}” everywhere: {value} {unit}"),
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
