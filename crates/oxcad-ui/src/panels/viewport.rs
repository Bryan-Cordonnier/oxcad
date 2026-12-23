//! The 3D view: turn, move, zoom, point at faces and edges. The state of the part is written over it.

use crate::app::{App, ERROR, Format, Notice};
use crate::creating;
use crate::document::SaveError;
use crate::panels::sketch_view;
use crate::render;
use crate::scene::{Hit, Scene, Selection};
use crate::session::Target;
use crate::words::{self, Lang};
use egui::{self, Align, Frame, Layout, PointerButton, Pos2, Sense, UiBuilder};
use oxcad_model::FeatureKind::{Extrude, Hole, Revolve, Shell, Sketch};
use oxcad_model::density;
use std::sync::Arc;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let at = |p: Pos2| <[f32; 2]>::from(p - rect.center());
    let mut hover = None;
    sketch_view::prepare(app, rect);
    let scene = app.session.scene.clone();
    if let Some(scene) = &scene {
        if app.sketching.is_none() && std::mem::take(&mut app.fit) {
            app.camera.fit(&scene.mesh.positions, rect.size().into());
            // An empty part has nothing to fit: a few centimetres across.
            if scene.mesh.positions.is_empty() {
                app.camera.scale = 0.2;
            }
        }
        navigate(app, ui, &response, scene, at);
        if !response.dragged() {
            hover = response.hover_pos().and_then(|p| scene.pick(&app.camera, at(p)));
        }
        if app.sketching.is_some() {
            // The whole view is a drawing board: neither picking nor choosing.
            hover = None;
        } else if app.creating.is_some() {
            if response.clicked()
                && let (Some(hit), Some(p)) = (hover, response.interact_pointer_pos())
            {
                creating::clicked(app, scene, hit, at(p));
            }
        } else if response.clicked() {
            app.session.selection = hover.and_then(|hit| scene.select(hit));
            app.refused = hover.filter(|_| app.session.selection.is_none());
        }
        if response.double_clicked()
            && app.sketching.is_none()
            && app.creating.is_none()
            && let Some(Hit::Face(face)) = hover
        {
            // The function may be gone from the text since this rebuild.
            let feature = scene.face_names[face].feature.clone();
            if app.session.feature(&feature).is_some() {
                app.row = Some(Target::Feature(feature.clone()));
                app.edit(Target::Feature(feature));
            }
        }
    }
    let selected = scene.as_ref().map_or_else(Vec::new, |scene| match &app.creating {
        Some(creating) => creating.highlights(scene),
        None => app.session.selection.as_ref().and_then(|s| scene.find(s)).into_iter().collect(),
    });
    render::paint(ui, rect, scene.clone(), app.camera, app.dark, hover, selected);
    if let (Some(scene), Some(hit)) = (&scene, hover) {
        let name = hit_name(app.lang, scene, hit);
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), response.id, egui::PopupAnchor::Pointer)
            .gap(14.)
            .show(|ui| ui.label(name));
    }
    if app.sketching.is_some() {
        sketch_view::show(app, ui, rect, &response);
    }
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(10.)).layout(Layout::top_down(Align::LEFT)), |ui| {
        selection(app, ui, scene.as_deref());
    });
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(10.)).layout(Layout::bottom_up(Align::LEFT)), |ui| {
        status(app, ui, scene.as_deref());
    });
}

/// Middle button, or left button from beside the part: turn. Right button, or Ctrl with the middle one: move.
fn navigate(
    app: &mut App,
    ui: &egui::Ui,
    response: &egui::Response,
    scene: &Arc<Scene>,
    at: impl Fn(Pos2) -> [f32; 2],
) {
    if response.drag_started_by(PointerButton::Primary) {
        let start = ui.input(|i| i.pointer.press_origin());
        app.turning = start.is_some_and(|p| match app.sketching {
            Some(_) => sketch_view::is_empty(app, p),
            None => scene.pick(&app.camera, at(p)).is_none(),
        });
    }
    let delta = response.drag_delta();
    let middle = response.dragged_by(PointerButton::Middle);
    if response.dragged_by(PointerButton::Secondary) || middle && ui.input(|i| i.modifiers.command) {
        app.camera.pan(delta.x, delta.y);
    } else if middle || response.dragged_by(PointerButton::Primary) && app.turning {
        app.camera.orbit(delta.x, delta.y, scene.center());
    }
    if let Some(p) = response.hover_pos() {
        const PER_POINT: f32 = 0.004;
        let factor = ui.input(|i| (i.smooth_scroll_delta().y * PER_POINT).exp() * i.zoom_delta());
        if factor != 1. {
            app.camera.zoom(factor, at(p));
        }
    }
}

fn hit_name(lang: Lang, scene: &Scene, hit: Hit) -> String {
    match hit {
        Hit::Face(face) => scene.names.face(lang, &scene.face_names[face]),
        Hit::Edge(edge) => match &scene.edge_queries[edge] {
            Some(query) => scene.names.edge(lang, query),
            None => lang.t("Arête", "Edge").into(),
        },
    }
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    Frame::popup(ui.style()).shadow(egui::Shadow::NONE).show(ui, add);
}

fn selection(app: &mut App, ui: &mut egui::Ui, scene: Option<&Scene>) {
    let lang = app.lang;
    let Some(scene) = scene else { return };
    if ui.button(lang.t("Tout voir", "Show all")).on_hover_text("F").clicked() {
        app.fit = true;
    }
    if let Some(selection) = &app.session.selection {
        card(ui, |ui| {
            ui.strong(match selection {
                Selection::Face(face) => scene.names.face(lang, face),
                Selection::Edge(edge) => scene.names.edge(lang, edge),
            });
        });
    } else if app.refused.is_some() {
        card(ui, |ui| {
            ui.label(lang.t(
                "Impossible de choisir ici : Oxcad ne saurait pas la retrouver à coup sûr après un changement.",
                "This cannot be chosen: Oxcad could not find it again for sure after a change.",
            ));
        });
    }
}

/// From bottom to top, in the cards too.
fn status(app: &mut App, ui: &mut egui::Ui, scene: Option<&Scene>) {
    let lang = app.lang;
    let Some(document) = &app.session.document else {
        let hint =
            lang.t("Nouvelle pièce : Ctrl+N. Ouvrir une pièce : Ctrl+O.", "New part: Ctrl+N. Open a part: Ctrl+O.");
        card(ui, |ui| _ = ui.label(hint));
        return notice(app, ui);
    };
    let error = app.session.build_error.as_ref().and_then(|e| {
        let (text, part) = app.session.shown()?;
        Some(words::error(lang, text, part.ok(), e))
    });
    let saved = document.is_saved();
    // What is shown is not in the part yet.
    let preview = app.creating.is_some() && app.session.shown().is_some_and(|s| s.0 != document.text());
    card(ui, |ui| match (error, scene) {
        (Some(error), scene) => {
            // While a sketch was drawn, the volume of the functions after it was not there.
            if scene.is_some_and(|s| !s.mesh.triangles.is_empty()) {
                ui.weak(lang.t("La vue montre la dernière pièce valide.", "The view shows the last valid part."));
            }
            ui.colored_label(ERROR, capital(&error));
        }
        _ if app.session.is_rebuilding() => _ = ui.label(lang.t("Reconstruction…", "Rebuilding…")),
        (None, Some(scene)) => {
            if scene.mesh.triangles.is_empty() {
                ui.label(lang.t("Pas encore de volume.", "No volume yet."));
                return;
            }
            let volume = scene.report.volume / 1000.;
            let title = if preview {
                lang.t("Aperçu", "Preview")
            } else {
                lang.t("✔ Pièce reconstruite", "✔ Part rebuilt")
            };
            let mut text = format!("{title} · {} cm³", lang.short_number(volume));
            if let Some(density) = scene.report.material.as_deref().and_then(density) {
                text += &format!(" · {} g", lang.short_number(volume * density));
            }
            if saved && !preview {
                text += lang.t(" · Enregistrée", " · Saved");
            }
            if scene.report.pieces > 1 {
                ui.colored_label(ERROR, separate(lang, scene.report.pieces));
            }
            ui.label(text);
        }
        (None, None) => {}
    });
    if let Some(error) = app.session.save_error {
        card(ui, |ui| unsaved(app, ui, error));
    }
    notice(app, ui);
}

fn separate(lang: Lang, pieces: usize) -> String {
    match lang {
        Lang::Fr => format!("La pièce est en {pieces} morceaux séparés."),
        Lang::En => format!("The part is in {pieces} separate pieces."),
    }
}

/// From bottom to top.
fn unsaved(app: &mut App, ui: &mut egui::Ui, error: SaveError) {
    let lang = app.lang;
    let text = match error {
        SaveError::ChangedElsewhere => lang.t(
            "Pas enregistré : le fichier a été modifié en dehors de cette fenêtre.",
            "Not saved: the file was changed outside this window.",
        ),
        SaveError::Disk => lang.t(
            "Pas enregistré : impossible d'écrire le fichier (disque plein ou protégé ?).",
            "Not saved: the file cannot be written (disk full or protected?).",
        ),
    };
    ui.horizontal(|ui| {
        if ui.button(lang.t("Enregistrer ma version", "Save my version")).clicked() {
            app.session.save(true);
        }
        if ui.button(lang.t("Reprendre le fichier du disque", "Take the file from the disk")).clicked() {
            app.reload();
        }
    });
    if app.close_warned {
        ui.strong(lang.t(
            "Fermez encore une fois pour quitter en perdant vos changements.",
            "Close once more to quit and lose your changes.",
        ));
    }
    ui.colored_label(ERROR, text);
}

fn notice(app: &App, ui: &mut egui::Ui) {
    let lang = app.lang;
    let format = |f: &Format| match f {
        Format::Stl => "STL",
        Format::ThreeMf => "3MF",
    };
    let (color, text) = match &app.notice {
        None => return,
        Some(Notice::Exported(f)) => {
            (None, format!("✔ {} {}", lang.t("Fichier enregistré :", "File saved:"), format(f)))
        }
        Some(Notice::CannotOpen) => {
            (Some(ERROR), lang.t("Impossible d'ouvrir ce fichier.", "This file cannot be opened.").into())
        }
        Some(Notice::CannotCreate) => (
            Some(ERROR),
            lang.t("Impossible de créer la pièce dans Documents.", "The part cannot be created in Documents.").into(),
        ),
        Some(Notice::CannotExport(f)) => (
            Some(ERROR),
            format!("{} {}", lang.t("Impossible d'écrire ici le fichier", "Cannot write here the file"), format(f)),
        ),
        Some(Notice::Unfinished) => (Some(ERROR), lang.t(creating::UNFINISHED.0, creating::UNFINISHED.1).into()),
        Some(Notice::InUse(feature, users)) => {
            let Some(names) = app.session.names() else { return };
            let used = match app.session.feature(feature).map(|f| &f.kind) {
                Some(Sketch(_) | Extrude(_) | Revolve(_) | Shell(_)) => "utilisée",
                Some(Hole(_)) => "utilisés",
                _ => "utilisé",
            };
            let users: Vec<String> = users
                .iter()
                .map(|u| match app.session.feature(u) {
                    Some(_) => names.feature(lang, u),
                    // Not a function: positions that other parts read.
                    None => lang.t("des positions exportées", "exported positions").into(),
                })
                .collect();
            let feature = names.feature(lang, feature);
            let users = users.join(", ");
            let text = match lang {
                Lang::Fr => format!("Impossible de supprimer {feature} : {used} par {users}."),
                Lang::En => format!("{feature} cannot be deleted: used by {users}."),
            };
            (Some(ERROR), text)
        }
    };
    card(ui, |ui| _ = ui.colored_label(color.unwrap_or(ui.visuals().text_color()), text));
}

pub(super) fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}
