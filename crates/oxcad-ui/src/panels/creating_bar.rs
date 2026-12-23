//! The action bar while a new function is set up: its settings, with ✔ and ✖ at the bottom.

use crate::app::{App, ERROR};
use crate::creating::{self, Creating, Fit, Refusal, SCREWS, Tool};
use crate::words::{Lang, Names, not_a_number, typed_number};
use egui::{
    self, Align, Button, ComboBox, Key, Layout, Panel, ScrollArea, TextEdit, text::CCursorRange,
    text_edit::TextEditState,
};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    let Some(tool) = app.creating.as_ref().map(|c| c.tool) else { return };
    if ui.add(Button::new(lang.t("‹ Outils", "‹ Tools")).frame(false)).clicked() {
        creating::cancel(app);
        return;
    }
    let (fr, en) = tool.label();
    ui.heading(lang.t(fr, en));
    ui.separator();
    let ready = creating::can_add(app);
    let mut close = None;
    Panel::bottom("create").resizable(false).show(ui, |ui| {
        ui.add_space(6.);
        let cancel = format!("✖ {}", lang.t("Annuler", "Cancel"));
        // A sketch is written as soon as its plane is chosen.
        if tool == Tool::Sketch {
            if ui.add_sized([ui.available_width(), 30.], Button::new(cancel)).clicked() {
                close = Some(false);
            }
        } else {
            ui.columns(2, |columns| {
                let size = [columns[0].available_width(), 30.];
                let add = Button::new(format!("✔ {}", lang.t("Ajouter", "Add")));
                let why = creating::not_ready(app);
                let add = columns[0].add_enabled_ui(ready, |ui| ui.add_sized(size, add)).inner;
                if add.on_disabled_hover_text(lang.t(why.0, why.1)).clicked() {
                    close = Some(true);
                }
                if columns[1].add_sized(size, Button::new(cancel)).clicked() {
                    close = Some(false);
                }
            });
        }
        ui.add_space(4.);
    });
    let mut plane = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        // Taken out so that the settings can be changed while the part is read.
        let Some(mut creating) = app.creating.take() else { return };
        match tool {
            Tool::Sketch => plane = choose_plane(ui, lang, &mut creating),
            Tool::Extrude | Tool::Cut => sweep(app, ui, &mut creating),
            Tool::Hole => holes(ui, lang, &mut creating),
            Tool::Fillet | Tool::Chamfer => edges(ui, lang, &mut creating),
        }
        if let Some(refusal) = creating.refusal {
            ui.add_space(6.);
            ui.colored_label(ERROR, why_not(lang, refusal));
        }
        app.creating = Some(creating);
    });
    match close {
        Some(true) => creating::add(app),
        Some(false) => creating::cancel(app),
        None => {
            if let Some(plane) = plane {
                creating::new_sketch(app, plane);
            }
        }
    }
}

fn why_not(lang: Lang, refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::NotFlat => lang.t("Choisissez une face plate.", "Choose a flat face."),
        Refusal::NotAnEdge => {
            lang.t("Cliquez une arête : le trait entre deux faces.", "Click an edge: the line between two faces.")
        }
        Refusal::OtherFace => lang.t(
            "Les trous sont sur une seule face. Retirez-les pour en changer.",
            "The holes are on a single face. Remove them to change it.",
        ),
        Refusal::Unsure => lang.t(
            "Impossible de choisir ici : Oxcad ne saurait pas la retrouver à coup sûr après un changement.",
            "This cannot be chosen: Oxcad could not find it again for sure after a change.",
        ),
    }
}

/// The field that clicks in the view fill, lit while they do.
fn pick_field(ui: &mut egui::Ui, creating: &mut Creating, text: &str) {
    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
        if ui.add(Button::selectable(creating.picking, text).frame_when_inactive(true).wrap()).clicked() {
            creating.picking = !creating.picking;
        }
    });
}

fn choose_plane(ui: &mut egui::Ui, lang: Lang, creating: &mut Creating) -> Option<&'static str> {
    ui.label(lang.t("Sur quel plan dessiner ?", "Draw on which plane?"));
    let mut chosen = None;
    ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
        for (plane, fr, en) in
            [("XY", "Dessus (XY)", "Top (XY)"), ("XZ", "Face (XZ)", "Front (XZ)"), ("YZ", "Droite (YZ)", "Right (YZ)")]
        {
            if ui.button(lang.t(fr, en)).clicked() {
                chosen = Some(plane);
            }
        }
    });
    if !creating.base.mesh.triangles.is_empty() {
        ui.add_space(6.);
        pick_field(ui, creating, lang.t("Ou cliquez une face plate", "Or click a flat face"));
    }
    chosen
}

/// Extrusion and cut.
fn sweep(app: &App, ui: &mut egui::Ui, creating: &mut Creating) {
    let lang = app.lang;
    let (Some(part), Some(names)) = (app.session.part(), app.session.names()) else { return };
    let sketches = creating::sketches(part, &creating.base);
    sketch_choice(ui, lang, &names, creating, sketches);
    ui.add_space(6.);
    if creating.tool == Tool::Extrude {
        field(ui, lang, lang.t("Longueur", "Length"), &mut creating.size);
    } else {
        ui.checkbox(&mut creating.through, lang.t("Traverse tout", "Through all"));
        if creating.through {
            return;
        }
        field(ui, lang, lang.t("Profondeur", "Depth"), &mut creating.size);
    }
    ui.add_space(6.);
    ui.weak(lang.t("Sens", "Direction"));
    for (i, (fr, en)) in
        [("D'un côté", "One side"), ("De l'autre côté", "Other side"), ("Des deux côtés", "Both sides")]
            .into_iter()
            .enumerate()
    {
        ui.radio_value(&mut creating.direction, i, lang.t(fr, en));
    }
}

fn sketch_choice(ui: &mut egui::Ui, lang: Lang, names: &Names, creating: &mut Creating, sketches: Vec<(String, bool)>) {
    ui.horizontal(|ui| {
        let label = ui.label(lang.t("Esquisse", "Sketch"));
        let chosen = names.feature(lang, &creating.sketch);
        let combo = ComboBox::from_id_salt("sketch").selected_text(chosen).show_ui(ui, |ui| {
            for (name, used) in sketches {
                let mut text = names.feature(lang, &name);
                if used {
                    text += lang.t(" (déjà utilisée)", " (already used)");
                }
                ui.selectable_value(&mut creating.sketch, name, text);
            }
        });
        combo.response.labelled_by(label.id);
    });
}

fn holes(ui: &mut egui::Ui, lang: Lang, creating: &mut Creating) {
    let face = match &creating.face {
        Some(face) => creating.base.names.face(lang, face),
        None => lang.t("Cliquez la face à percer", "Click the face to drill").into(),
    };
    ui.weak(lang.t("Face percée", "Drilled face"));
    pick_field(ui, creating, &face);
    if creating.face.is_some() {
        ui.weak(lang.t("Chaque clic sur la face ajoute un trou.", "Each click on the face adds a hole."));
    }
    let mut removed = None;
    for (i, [u, v]) in creating.holes.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.strong(format!("{} {}", lang.t("Trou", "Hole"), i + 1));
            let remove = lang.t("Retirer", "Remove");
            if ui.small_button(remove).clicked() {
                removed = Some(i);
            }
        });
        field(ui, lang, lang.t("Le long", "Along"), u);
        field(ui, lang, lang.t("En travers", "Across"), v);
    }
    if let Some(i) = removed {
        creating.holes.remove(i);
    }
    ui.add_space(6.);
    ui.horizontal(|ui| {
        let label = ui.label(lang.t("Vis", "Screw"));
        let combo = ComboBox::from_id_salt("screw").selected_text(creating.screw).show_ui(ui, |ui| {
            for screw in SCREWS {
                ui.selectable_value(&mut creating.screw, screw, screw);
            }
        });
        combo.response.labelled_by(label.id);
    });
    if creating.fit.diameter(creating.screw).is_none() {
        creating.fit = Fit::Clearance;
    }
    ui.horizontal_wrapped(|ui| {
        for fit in [Fit::Clearance, Fit::Tap, Fit::Insert] {
            if fit.diameter(creating.screw).is_some() {
                let (fr, en) = fit.label();
                ui.radio_value(&mut creating.fit, fit, lang.t(fr, en));
            }
        }
    });
    if let Some(diameter) = creating.fit.diameter(creating.screw) {
        ui.weak(format!("Ø {} mm", lang.number(diameter)));
    }
    if creating.fit == Fit::Insert {
        ui.weak(lang.t("Profondeur prévue pour l'insert.", "Depth made for the insert."));
    } else {
        ui.checkbox(&mut creating.through, lang.t("Traverse tout", "Through all"));
        if !creating.through {
            field(ui, lang, lang.t("Profondeur", "Depth"), &mut creating.size);
        }
    }
    if creating.countersinks() {
        ui.checkbox(&mut creating.countersunk, lang.t("Tête fraisée", "Countersunk head"));
    }
}

fn edges(ui: &mut egui::Ui, lang: Lang, creating: &mut Creating) {
    ui.weak(lang.t("Arêtes", "Edges"));
    let count = match creating.edges.len() {
        0 => lang.t("Cliquez des arêtes dans la vue", "Click edges in the view").to_string(),
        1 => lang.t("1 arête choisie", "1 edge chosen").to_string(),
        n => format!("{n} {}", lang.t("arêtes choisies", "edges chosen")),
    };
    pick_field(ui, creating, &count);
    let mut removed = None;
    for (i, edge) in creating.edges.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("✖").on_hover_text(lang.t("Retirer", "Remove")).clicked() {
                    removed = Some(i);
                }
                let name = creating.base.names.edge(lang, edge);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(name).wrap()));
            });
        });
    }
    if let Some(i) = removed {
        creating.edges.remove(i);
    }
    ui.add_space(6.);
    let label = if creating.tool == Tool::Fillet { lang.t("Rayon", "Radius") } else { lang.t("Largeur", "Width") };
    field(ui, lang, label, &mut creating.size);
}

/// Typing replaces the number shown, when the field is entered.
pub(super) fn select_whole(ui: &egui::Ui, field: &egui::Response, text: &str) {
    if field.gained_focus() || field.double_clicked() {
        let mut state = TextEditState::load(ui.ctx(), field.id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::select_all_str(text)));
        state.store(ui.ctx(), field.id);
    }
}

/// A dimension of the new function.
fn field(ui: &mut egui::Ui, lang: Lang, label: &str, text: &mut String) {
    let wrong = typed_number(text).is_none();
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label("mm");
            let shown = text.clone();
            let mut edit = TextEdit::singleline(text).desired_width(70.);
            if wrong {
                edit = edit.text_color(ERROR);
            }
            let field = ui.add(edit);
            select_whole(ui, &field, text);
            // Escape puts back what was there when the field was entered.
            if field.gained_focus() {
                ui.data_mut(|d| d.insert_temp(field.id, shown));
            } else if field.lost_focus()
                && ui.input(|i| i.key_pressed(Key::Escape))
                && let Some(before) = ui.data(|d| d.get_temp(field.id))
            {
                *text = before;
            }
            let name = ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(label));
            field.labelled_by(name.inner.id);
        });
    });
    if wrong {
        ui.colored_label(ERROR, not_a_number(lang, text));
    }
}
