//! Thin bar: file, undo, redo, name of the part, language, theme.

use crate::app::{App, Format};
use crate::document::Document;
use crate::words::Lang;
use egui::{self, Align, Button, Layout};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let lang = app.lang;
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button(lang.t("Fichier", "File"), |ui| {
            if ui.add(Button::new(lang.t("Nouvelle pièce", "New part")).shortcut_text("Ctrl+N")).clicked() {
                app.new_part();
            }
            if ui.add_enabled(!app.file_window, Button::new(lang.t("Ouvrir une pièce…", "Open a part…"))).clicked()
            {
                app.ask_open(ui.ctx());
            }
            let can_export = app.session.can_export() && !app.file_window;
            if ui.add_enabled(can_export, Button::new(lang.t("Exporter en STL…", "Export as STL…"))).clicked() {
                app.ask_export(ui.ctx(), Format::Stl);
            }
            if ui.add_enabled(can_export, Button::new(lang.t("Exporter en 3MF…", "Export as 3MF…"))).clicked() {
                app.ask_export(ui.ctx(), Format::ThreeMf);
            }
        });
        let document = app.session.document.as_ref();
        // Nothing to undo in a function that is only shown.
        let document = document.filter(|_| app.creating.is_none());
        let (can_undo, can_redo) = (document.is_some_and(Document::can_undo), document.is_some_and(Document::can_redo));
        if ui.add_enabled(can_undo, Button::new(lang.t("Annuler", "Undo"))).on_hover_text("Ctrl+Z").clicked() {
            app.undo();
        }
        if ui.add_enabled(can_redo, Button::new(lang.t("Rétablir", "Redo"))).on_hover_text("Ctrl+Y").clicked() {
            app.redo();
        }
        ui.separator();
        if let Some(part) = app.session.part() {
            ui.strong(&part.name);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .button(if app.dark {
                    lang.t("Thème clair", "Light theme")
                } else {
                    lang.t("Thème sombre", "Dark theme")
                })
                .clicked()
            {
                app.dark = !app.dark;
            }
            if ui.button(lang.t("English", "Français")).clicked() {
                // What is being typed is compared with the value shown, which is written in the old language.
                app.commit_typing();
                app.lang = if lang == Lang::Fr { Lang::En } else { Lang::Fr };
            }
        });
    });
}
