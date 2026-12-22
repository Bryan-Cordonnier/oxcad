//! The part, its material, its parameters, then its functions in order. Double-click opens the settings.

use crate::app::App;
use crate::session::Target;
use egui::{self, Button, Key, ScrollArea};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    ui.add_space(4.);
    let (Some(part), Some(names)) = (app.session.part(), app.session.names()) else {
        ui.weak(match &app.session.document {
            Some(_) => lang.t("Pièce illisible", "Unreadable part"),
            None => lang.t("Aucune pièce ouverte", "No open part"),
        });
        return;
    };
    ui.heading(&part.name);
    if let Some(material) = &part.material {
        ui.label(format!("{}{material}", lang.t("Matière : ", "Material: ")));
    }
    ui.separator();
    let mut rows = Vec::new();
    if !part.params.is_empty() {
        rows.push((Target::Params, format!("{} ({})", lang.t("Paramètres", "Parameters"), part.params.len())));
    }
    rows.extend(part.features.iter().map(|f| (Target::Feature(f.name.clone()), names.feature(lang, &f.name))));
    let mut open = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
            for (target, label) in rows {
                let current = app.session.editing.as_ref().map(|e| &e.target).or(app.row.as_ref());
                let row = ui
                    .add(Button::selectable(current == Some(&target), label))
                    .on_hover_text(lang.t("Double-clic : modifier", "Double-click: edit"));
                // The keyboard has no double-click.
                if row.double_clicked() || row.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    open = Some(target);
                } else if row.clicked() {
                    app.row = Some(target);
                }
            }
        });
    });
    if let Some(target) = open {
        app.row = Some(target.clone());
        app.edit(target);
    }
}
