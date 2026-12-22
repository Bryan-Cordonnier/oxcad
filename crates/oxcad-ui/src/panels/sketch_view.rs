//! The sketch drawn over the 3D view, and the mouse in it. What a click means is in [`crate::sketching`].

use crate::app::{App, ERROR};
use crate::session::Slot;
use crate::sketching::{self, Along, Board, Drawing, Element, Gauge, Item, Place, Sketching, To, Tool};
use crate::words::{Lang, typed_number};
use egui::{
    self, Color32, FontId, Id, Key, Label, Painter, PointerButton, Pos2, Rect, Shape, Stroke, TextEdit, UiBuilder,
    Vec2, text::CCursorRange, text_edit::TextEditState, vec2,
};
use oxcad_model::*;
use std::collections::HashMap;

const SELECTED: Color32 = Color32::from_rgb(0xff, 0x9a, 0x3c);
const PREVIEW: Color32 = Color32::from_rgb(0x3f, 0xc3, 0x80);

struct Colors {
    /// Nothing can move it any more.
    defined: Color32,
    loose: Color32,
    faint: Color32,
    back: Color32,
}

impl Colors {
    fn new(ui: &egui::Ui) -> Self {
        let visuals = ui.visuals();
        let loose = if visuals.dark_mode { [0x62, 0xa8, 0xff] } else { [0x1c, 0x62, 0xd0] };
        Self {
            defined: visuals.text_color(),
            loose: Color32::from_rgb(loose[0], loose[1], loose[2]),
            faint: visuals.weak_text_color(),
            back: visuals.panel_fill,
        }
    }
}

/// Before the part is drawn: turns the view to face the sketch when it opens, and when everything must be shown.
pub fn prepare(app: &mut App, rect: Rect) {
    sketching::refresh(app);
    let Some(s) = &mut app.sketching else { return };
    let Some(frame) = s.frame else { return };
    if std::mem::take(&mut app.fit) {
        app.camera.face(&frame);
        let mut shown = Vec::new();
        if let Some(d) = &s.drawing {
            shown.extend((0..d.sketch.curves.len()).flat_map(|c| sketching::outline(&d.sketch, c)));
            shown.extend(d.sketch.points.iter().map(|p| p.at));
        }
        let mut points: Vec<_> = shown.into_iter().map(|[u, v]| frame.point(u, v, 0.)).collect();
        if points.is_empty() {
            points = app.session.scene.iter().flat_map(|s| &s.mesh.positions).map(|p| p.map(f64::from)).collect();
        }
        if points.is_empty() {
            points = [[-50., -50.], [50., 50.]].map(|[u, v]| frame.point(u, v, 0.)).to_vec();
        }
        // The numbers around the drawing need some room.
        let room = (rect.size() - vec2(120., 120.)).max(vec2(50., 50.));
        app.camera.fit(&points.iter().map(|p| p.map(|v| v as f32)).collect::<Vec<_>>(), room.into());
        // A lone point has no size.
        app.camera.scale = app.camera.scale.max(0.01);
    }
}

/// A drag of the left button from here turns the view: no tool, and nothing to pull.
pub fn is_empty(app: &App, at: Pos2) -> bool {
    let Some(Sketching { tool: None, drawing, board, .. }) = &app.sketching else { return false };
    let (Some(drawing), Some(board)) = (drawing, board) else { return true };
    board.plane(at.into()).is_none_or(|p| drawing.hit(p, board.reach()).is_none())
}

/// A number or a mark on the screen, for the clicks.
struct Spot {
    rect: Rect,
    item: Item,
    /// Where its number is written.
    slot: Option<Slot>,
}

pub fn show(app: &mut App, ui: &mut egui::Ui, rect: Rect, response: &egui::Response) {
    let Some(s) = &mut app.sketching else { return };
    s.board = s.frame.map(|frame| Board { frame, camera: app.camera, center: rect.center().into() });
    let Some(board) = s.board else { return };
    let painter = ui.painter_at(rect);
    let colors = Colors::new(ui);
    grid(&painter, &board, rect, &colors);
    let mut spots = Vec::new();
    // Of its own, so that the number of labels does not change the identity of what comes after.
    ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt("sketch"), |ui| {
        drawing(app, ui, &painter, &board, rect, &colors, &mut spots);
        mouse(app, ui, &painter, &board, response, &colors, &spots);
        field(app, ui, &board, rect, &spots);
    });
    if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Delete)) {
        sketching::delete(app);
    }
}

fn grid(painter: &Painter, board: &Board, rect: Rect, colors: &Colors) {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let Some(corners) = corners.map(|p| board.plane(p.into())).into_iter().collect::<Option<Vec<_>>>() else { return };
    let step = board.grid();
    let range = |axis: usize| {
        let all = corners.iter().map(|c| c[axis] / step);
        (all.clone().fold(f64::MAX, f64::min).floor(), all.fold(f64::MIN, f64::max).ceil())
    };
    let ranges = [range(0), range(1)];
    let at = |axis: usize, along: f64, across: f64| {
        Pos2::from(board.screen(if axis == 0 { [along * step, across * step] } else { [across * step, along * step] }))
    };
    for axis in [0, 1] {
        let ((low, high), across) = (ranges[axis], ranges[1 - axis]);
        // Seen from its edge, a grid is only a stain.
        if high - low > 300. {
            continue;
        }
        for i in low as i64..=high as i64 {
            let strength = if i % 5 == 0 { 0.28 } else { 0.12 };
            let stroke = Stroke::new(1., colors.faint.gamma_multiply(strength));
            painter.line_segment([at(axis, i as f64, across.0), at(axis, i as f64, across.1)], stroke);
        }
    }
    // The line where y is 0 is the x axis.
    for (axis, color) in [(1, Color32::from_rgb(0xc8, 0x50, 0x50)), (0, Color32::from_rgb(0x4c, 0xa0, 0x58))] {
        let across = ranges[1 - axis];
        painter.line_segment([at(axis, 0., across.0), at(axis, 0., across.1)], Stroke::new(1., color));
    }
    let origin = Pos2::from(board.screen([0., 0.]));
    painter.circle_stroke(origin, 5., Stroke::new(1.5, colors.faint));
}

fn drawing(
    app: &App,
    ui: &mut egui::Ui,
    painter: &Painter,
    board: &Board,
    rect: Rect,
    colors: &Colors,
    spots: &mut Vec<Spot>,
) {
    let Some(s) = &app.sketching else { return };
    let Some(d) = &s.drawing else { return };
    let sketch = match &s.element {
        Some(Element::Drag { sketch, .. }) => sketch,
        _ => &d.sketch,
    };
    let screen = |p: Point2| Pos2::from(board.screen(p));
    let conflict: Vec<usize> = d.conflict.iter().flat_map(|e| e.conflict.iter().copied()).collect();
    let started: Vec<&Item> = match &s.element {
        Some(Element::Measure { items, .. }) => items.iter().collect(),
        Some(Element::Relation(item)) => vec![item],
        _ => Vec::new(),
    };
    let color = |item: &Item, wrong: bool| match () {
        _ if s.selected.contains(item) || started.contains(&item) => SELECTED,
        _ if wrong => ERROR,
        _ if d.is_loose(item) => colors.loose,
        _ => colors.defined,
    };
    for (i, curve) in sketch.curves.iter().enumerate() {
        let wrong = conflict.iter().any(|c| curves_of(&sketch.constraints[*c].kind).contains(&i));
        let points: Vec<Pos2> = sketching::outline(sketch, i).into_iter().map(screen).collect();
        let stroke = Stroke::new(2., color(&Item::Curve(curve.name.clone()), wrong));
        if curve.construction {
            painter.extend(Shape::dashed_line(&points, stroke, 7., 5.));
        } else {
            // An edge around it, to be seen on a light face too.
            painter.add(Shape::line(points.clone(), Stroke::new(4., colors.back)));
            painter.add(Shape::line(points, stroke));
        }
    }
    for point in &sketch.points {
        let item = Item::Point(point.name.clone());
        painter.circle(screen(point.at), 3.5, color(&item, false), Stroke::new(1., colors.back));
    }

    // The middle of the drawing: the numbers go away from it.
    let bounds = Rect::from_points(&sketch.points.iter().map(|p| screen(p.at)).collect::<Vec<_>>());
    let mut dimension = |ui: &mut egui::Ui, gauge: Gauge, text: &str, item: Item, slot: Slot, wrong: bool| {
        let color = match color(&item, wrong) {
            plain if plain == colors.loose => colors.defined,
            told => told,
        };
        // Being typed: the field takes its place.
        let hidden = s.field.as_ref() == Some(&slot) && app.typing.as_ref().is_some_and(|t| t.0 == slot);
        let taken: Vec<Rect> = spots.iter().map(|s| s.rect).collect();
        let text = if hidden { "" } else { text };
        let label = number(ui, painter, board, bounds.center(), gauge, text, color, colors, &taken);
        if rect.contains_rect(label) {
            spots.push(Spot { rect: label, item, slot: Some(slot) });
        }
    };
    for (i, constraint) in sketch.constraints.iter().enumerate() {
        if let Some((gauge, value)) = sketching::gauge(sketch, &constraint.kind) {
            let slot = Slot::Dimension(s.sketch.clone(), constraint.name.clone());
            let text = number_text(app.lang, &gauge, value);
            dimension(ui, gauge, &text, Item::Constraint(constraint.name.clone()), slot, conflict.contains(&i));
        }
    }
    for (slot, gauge, value) in &d.shapes {
        let Slot::Shape(_, name, _) = slot else { continue };
        let own = |n: &String| n == name || n.split('.').next() == Some(name);
        let Some(curve) = sketch.curves.iter().map(|c| &c.name).find(|n| own(n)) else { continue };
        let text = number_text(app.lang, gauge, *value);
        dimension(ui, *gauge, &text, Item::Curve(curve.clone()), slot.clone(), false);
    }

    let mut ranks: HashMap<[i32; 2], f32> = HashMap::new();
    for (i, constraint) in sketch.constraints.iter().enumerate() {
        let item = Item::Constraint(constraint.name.clone());
        let color = match color(&item, conflict.contains(&i)) {
            plain if plain == colors.defined => colors.faint,
            told => told,
        };
        for (at, away) in mark_places(sketch, &constraint.kind, board, bounds.center()) {
            // Several marks on one line go side by side.
            let rank = ranks.entry([at.x as i32, at.y as i32]).or_default();
            let center = at + away * 13. + away.rot90() * (*rank * 16.);
            *rank += 1.;
            let place = Rect::from_center_size(center, vec2(14., 14.));
            painter.rect_filled(place, 3., colors.back.gamma_multiply(0.75));
            mark(painter, center, &constraint.kind, Stroke::new(1.4, color));
            spots.push(Spot { rect: place, item: item.clone(), slot: None });
        }
    }
}

fn number_text(lang: Lang, gauge: &Gauge, value: f64) -> String {
    let value = lang.number(value);
    match gauge {
        Gauge::Diameter(..) => format!("Ø {value}"),
        Gauge::Radius(..) => format!("R {value}"),
        Gauge::Angle(..) => format!("{value}°"),
        Gauge::Span(..) | Gauge::Foot(..) => value,
    }
}

/// Draws a dimension away from `middle` and from what is `taken`. Returns where its number is.
#[allow(clippy::too_many_arguments)] // one caller, everything is needed
fn number(
    ui: &mut egui::Ui,
    painter: &Painter,
    board: &Board,
    middle: Pos2,
    gauge: Gauge,
    text: &str,
    color: Color32,
    colors: &Colors,
    taken: &[Rect],
) -> Rect {
    let font = FontId::proportional(14.);
    let size = painter.layout_no_wrap(text.to_string(), font, color).size() + vec2(8., 4.);
    let mut found = figure(board, middle, gauge, 0.);
    for push in 0..12 {
        found = figure(board, middle, gauge, push as f32 * 12.);
        let label = Rect::from_center_size(found.1, size);
        if !taken.iter().any(|t| t.intersects(label)) {
            break;
        }
    }
    let (lines, at) = found;
    let stroke = Stroke::new(1., color.gamma_multiply(0.7));
    lines.into_iter().for_each(|line| _ = painter.add(Shape::line(line, stroke)));
    let label = Rect::from_center_size(at, size);
    if !text.is_empty() && painter.clip_rect().contains_rect(label) {
        painter.rect_filled(label, 3., colors.back);
        ui.put(label, Label::new(egui::RichText::new(text).size(14.).color(color)).selectable(false));
    }
    label
}

/// The lines of a dimension on the screen, and the middle of its number. `push`: further away.
fn figure(board: &Board, middle: Pos2, gauge: Gauge, push: f32) -> (Vec<Vec<Pos2>>, Pos2) {
    let screen = |p: Point2| Pos2::from(board.screen(p));
    match gauge {
        Gauge::Span(a, b) => {
            let (a, b) = (screen(a), screen(b));
            let mut away = (b - a).rot90().normalized();
            if away == Vec2::ZERO {
                away = vec2(0., -1.);
            }
            if away.dot(a + (b - a) / 2. - middle) < 0. {
                away = -away;
            }
            let far = away * (30. + push);
            let mut lines = vec![vec![a + away * 6., a + far + away * 4.], vec![b + away * 6., b + far + away * 4.]];
            lines.extend(arrows(a + far, b + far));
            (lines, a + far + (b - a) / 2.)
        }
        Gauge::Foot(p, foot, nearest) => {
            let (p, foot, nearest) = (screen(p), screen(foot), screen(nearest));
            let mut lines = arrows(p, foot);
            if foot.distance(nearest) > 1. {
                lines.push(vec![nearest, foot]);
            }
            let along = (foot - p).normalized();
            (lines, p + (foot - p) / 2. + along * push)
        }
        Gauge::Diameter(center, radius) => {
            let out = [radius / 2_f64.sqrt(), radius / 2_f64.sqrt()];
            let far = screen([center[0] + out[0], center[1] + out[1]]);
            let near = screen([center[0] - out[0], center[1] - out[1]]);
            let away = (far - near).normalized();
            let end = far + away * (24. + push);
            let mut lines = arrows(near, far);
            lines.push(vec![far, end]);
            (lines, end + away * 8.)
        }
        Gauge::Radius(center, on) => {
            let (center, on) = (screen(center), screen(on));
            let away = (on - center).normalized();
            let end = on + away * (22. + push);
            (vec![vec![center, end]], end + away * 8.)
        }
        Gauge::Angle(at, u, v) => {
            let corner = screen(at);
            let direction = |d: Point2| (screen([at[0] + d[0], at[1] + d[1]]) - corner).angle();
            let (from, to) = (direction(u), direction(v));
            let sweep = (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            let radius = 34. + push;
            let point = |t: f32, radius: f32| corner + Vec2::angled(from + sweep * t) * radius;
            let arc = (0..=24).map(|i| point(i as f32 / 24., radius)).collect();
            (vec![arc], point(0.5, radius + 18.))
        }
    }
}

/// A line with an arrow at both ends.
fn arrows(a: Pos2, b: Pos2) -> Vec<Vec<Pos2>> {
    let along = (b - a).normalized();
    let head = |tip: Pos2, back: Vec2| {
        let side = back.rot90() * 3.;
        vec![tip + back * 7. + side, tip, tip + back * 7. - side]
    };
    vec![vec![a, b], head(a, along), head(b, -along)]
}

fn curves_of(kind: &ConstraintKind<f64>) -> Vec<usize> {
    use ConstraintKind::*;
    match *kind {
        Horizontal { line } | Vertical { line } | Length { line, .. } => vec![line],
        Parallel { a, b } | Perpendicular { a, b } | Equal { a, b } | Tangent { a, b } | Concentric { a, b } => {
            vec![a, b]
        }
        Angle { a, b, .. } => vec![a, b],
        Radius { round, .. } | Diameter { round, .. } => vec![round],
        OnCurve { curve, .. } => vec![curve],
        Midpoint { line, .. } | LineDistance { line, .. } | Symmetric { line, .. } => vec![line],
        Coincident { .. } | Distance { .. } => vec![],
    }
}

/// Where the marks of a relation go, and which way is away from the line. A dimension has none.
fn mark_places(sketch: &Sketch<f64>, kind: &ConstraintKind<f64>, board: &Board, middle: Pos2) -> Vec<(Pos2, Vec2)> {
    use ConstraintKind::*;
    let screen = |p: Point2| Pos2::from(board.screen(p));
    let point = |p: usize| (screen(sketch.points[p].at), vec2(0.7, -0.7));
    let curve = |c: usize| {
        let at = screen(sketching::middle(sketch, c));
        let line = sketching::outline(sketch, c);
        let mut away = (screen(line[line.len() - 1]) - screen(line[0])).rot90().normalized();
        if away == Vec2::ZERO {
            away = (at - middle).normalized();
        }
        // On the inner side: the numbers are outside.
        if away.dot(at - middle) > 0. { (at, -away) } else { (at, away) }
    };
    match *kind {
        OnCurve { point: p, .. } | Midpoint { point: p, .. } => vec![point(p)],
        Coincident { a, .. } => vec![point(a)],
        Symmetric { a, b, .. } => vec![point(a), point(b)],
        Horizontal { .. }
        | Vertical { .. }
        | Parallel { .. }
        | Perpendicular { .. }
        | Equal { .. }
        | Tangent { .. }
        | Concentric { .. } => curves_of(kind).into_iter().map(curve).collect(),
        Distance { .. } | LineDistance { .. } | Length { .. } | Radius { .. } | Diameter { .. } | Angle { .. } => {
            vec![]
        }
    }
}

/// The sign of a relation, 10 points wide.
fn mark(painter: &Painter, at: Pos2, kind: &ConstraintKind<f64>, stroke: Stroke) {
    use ConstraintKind::*;
    let line = |a: [f32; 2], b: [f32; 2]| _ = painter.line_segment([at + a.into(), at + b.into()], stroke);
    match kind {
        Horizontal { .. } => line([-5., 0.], [5., 0.]),
        Vertical { .. } => line([0., -5.], [0., 5.]),
        Parallel { .. } => {
            line([-4., 4.], [0., -4.]);
            line([0., 4.], [4., -4.]);
        }
        Perpendicular { .. } => {
            line([-5., 4.], [5., 4.]);
            line([0., 4.], [0., -5.]);
        }
        Equal { .. } => {
            line([-4., -2.], [4., -2.]);
            line([-4., 2.], [4., 2.]);
        }
        Tangent { .. } => {
            painter.circle_stroke(at + vec2(0., 1.), 3.5, stroke);
            line([-5., -3.5], [5., -3.5]);
        }
        Concentric { .. } => {
            painter.circle_stroke(at, 4.5, stroke);
            painter.circle_stroke(at, 2., stroke);
        }
        Symmetric { .. } => {
            line([0., -5.], [0., 5.]);
            line([-5., -2.], [-5., 2.]);
            line([5., -2.], [5., 2.]);
        }
        _ => {
            line([-4., -4.], [4., 4.]);
            line([-4., 4.], [4., -4.]);
        }
    }
}

fn mark_name(kind: &ConstraintKind<f64>, lang: Lang) -> &'static str {
    use ConstraintKind::*;
    match kind {
        Horizontal { .. } => lang.t("Horizontal", "Horizontal"),
        Vertical { .. } => lang.t("Vertical", "Vertical"),
        Parallel { .. } => lang.t("Parallèle", "Parallel"),
        Perpendicular { .. } => lang.t("Perpendiculaire", "Perpendicular"),
        Equal { .. } => lang.t("Égal", "Equal"),
        Tangent { .. } => lang.t("Tangent", "Tangent"),
        Concentric { .. } => lang.t("Même centre", "Same center"),
        Midpoint { .. } => lang.t("Au milieu", "In the middle"),
        Symmetric { .. } => lang.t("Symétrique", "Symmetric"),
        Coincident { .. } => lang.t("Points réunis", "Points held together"),
        OnCurve { .. } => lang.t("Posé sur un trait", "Held on a line"),
        _ => lang.t("Cote : double-clic pour la changer", "Dimension: double-click to change it"),
    }
}

fn mouse(
    app: &mut App,
    ui: &mut egui::Ui,
    painter: &Painter,
    board: &Board,
    response: &egui::Response,
    colors: &Colors,
    spots: &[Spot],
) {
    let over = |p: Pos2| spots.iter().find(|s| s.rect.contains(p));
    let pointer = response.interact_pointer_pos();
    if response.drag_started_by(PointerButton::Primary)
        && let Some(at) = ui.input(|i| i.pointer.press_origin()).and_then(|p| board.plane(p.into()))
    {
        sketching::drag_start(app, at);
    }
    let dragging = |app: &App| matches!(&app.sketching, Some(Sketching { element: Some(Element::Drag { .. }), .. }));
    let was_dragging = dragging(app);
    if response.dragged_by(PointerButton::Primary)
        && let Some(at) = pointer.and_then(|p| board.plane(p.into()))
    {
        sketching::drag_to(app, at);
    }
    let drawing = app.sketching.as_ref().is_some_and(|s| s.tool.is_some());
    let released = response.drag_stopped_by(PointerButton::Primary);
    if released && was_dragging {
        sketching::drag_end(app);
    } else if response.clicked_by(PointerButton::Primary) || released && drawing {
        // A hand in a hurry moves while it clicks: with a tool, that is a click too.
        if let Some(p) = pointer
            && let Some(at) = board.plane(p.into())
        {
            let spot = over(p);
            let more = ui.input(|i| i.modifiers.command || i.modifiers.shift);
            sketching::click(app, at, spot.map(|s| s.item.clone()), more);
            if response.double_clicked_by(PointerButton::Primary)
                && !drawing
                && let Some(slot) = spot.and_then(|s| s.slot.clone())
            {
                sketching::open(app, slot);
            }
        }
        // What was clicked shows at the next frame.
        ui.ctx().request_repaint();
    }
    if let Some(p) = response.hover_pos()
        && !response.dragged_by(PointerButton::Middle)
        && !response.dragged_by(PointerButton::Secondary)
        && let Some(at) = board.plane(p.into())
        && let Some(words) = preview(app, painter, board, at, colors, over(p))
    {
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), response.id, egui::PopupAnchor::Pointer)
            .gap(14.)
            .show(|ui| ui.label(words));
    }
}

/// Shows what a click would do here, and says it.
fn preview(
    app: &App,
    painter: &Painter,
    board: &Board,
    at: Point2,
    colors: &Colors,
    spot: Option<&Spot>,
) -> Option<String> {
    let lang = app.lang;
    let s = app.sketching.as_ref()?;
    let d = s.drawing.as_ref()?;
    let (reach, grid) = (board.reach(), board.grid());
    let screen = |p: Point2| Pos2::from(board.screen(p));
    let stroke = Stroke::new(2., PREVIEW);
    let line = |points: Vec<Point2>| _ = painter.add(Shape::line(points.into_iter().map(screen).collect(), stroke));
    let light = |item: &Item| match item {
        Item::Point(name) => {
            if let Some(p) = d.point(name) {
                painter.circle_stroke(screen(d.sketch.points[p].at), 7., Stroke::new(2., SELECTED));
            }
        }
        Item::Curve(name) => {
            if let Some(c) = d.curve(name) {
                let points = sketching::outline(&d.sketch, c).into_iter().map(screen).collect();
                painter.add(Shape::line(points, Stroke::new(4., SELECTED.gamma_multiply(0.45))));
            }
        }
        Item::Constraint(_) => {
            if let Some(spot) = spot {
                painter.rect_stroke(spot.rect, 3., Stroke::new(1.5, SELECTED), egui::StrokeKind::Outside);
            }
        }
    };
    let tool = match s.tool {
        None | Some(Tool::Dimension | Tool::Relation(_)) => {
            if let Some(Element::Drag { .. }) = s.element {
                return None;
            }
            let item = spot.map(|s| s.item.clone()).or_else(|| d.hit(at, reach))?;
            light(&item);
            let Item::Constraint(name) = &item else { return None };
            let constraint = d.sketch.constraints.iter().find(|c| c.name == *name)?;
            return Some(mark_name(&constraint.kind, lang).into());
        }
        Some(tool) => tool,
    };
    let from = match (&s.element, tool) {
        (Some(Element::From { place, .. }), Tool::Line) => Some(place.at),
        _ => None,
    };
    let place = sketching::snap(d, at, from, reach, grid);
    let mm = |value: f64| lang.number((value * 100.).round() / 100.);
    let mut size = None;
    match (tool, &s.element) {
        (Tool::Line, Some(Element::From { place: from, .. })) => {
            line(vec![from.at, place.at]);
            size = Some(format!("{} mm", mm(sketching::distance(from.at, place.at))));
        }
        (Tool::Rectangle, Some(Element::From { place: from, .. })) => {
            let ([a, b], [x, y]) = (from.at, place.at);
            line(vec![[a, b], [x, b], [x, y], [a, y], [a, b]]);
            size = Some(format!("{} × {} mm", mm((x - a).abs()), mm((y - b).abs())));
        }
        (Tool::Circle, Some(Element::From { place: center, .. })) => {
            let radius = sketching::radius_to(center.at, at, grid);
            let [cx, cy] = center.at;
            let turn = |i: i32| f64::from(i).to_radians() * 5.;
            line((0..=72).map(|i| [cx + radius * turn(i).cos(), cy + radius * turn(i).sin()]).collect());
            return Some(format!("Ø {} mm", mm(2. * radius)));
        }
        (Tool::Arc, Some(Element::From { place: from, .. })) => line(vec![from.at, place.at]),
        (Tool::Arc, Some(Element::Arc(a, b))) => {
            let Some((center, ccw)) = sketching::arc_through(a.at, b.at, at) else {
                line(vec![a.at, b.at]);
                return None;
            };
            line(arc(a.at, b.at, center, ccw));
            return Some(format!("R {} mm", mm(sketching::distance(center, a.at))));
        }
        _ => {}
    }
    if let Some(Element::From { place, .. } | Element::Arc(place, _)) = &s.element {
        painter.circle_filled(screen(place.at), 4., PREVIEW);
    }
    snap_mark(painter, screen(place.at), &place, colors);
    let to = match (&place.to, place.along) {
        (To::Point(_), _) => Some(lang.t("Sur un point", "On a point")),
        (To::Origin, _) => Some(lang.t("Sur l'origine", "On the origin")),
        (To::Curve(_) | To::Shape, _) => Some(lang.t("Sur un trait", "On a line")),
        (To::Grid, Some(Along::Horizontal)) => Some(lang.t("Horizontal", "Horizontal")),
        (To::Grid, Some(Along::Vertical)) => Some(lang.t("Vertical", "Vertical")),
        (To::Grid, None) => None,
    };
    match (size, to) {
        (Some(size), Some(to)) => Some(format!("{size} · {to}")),
        (size, to) => size.or(to.map(String::from)),
    }
}

fn arc(a: Point2, b: Point2, center: Point2, ccw: bool) -> Vec<Point2> {
    use std::f64::consts::TAU;
    let angle = |p: Point2| (p[1] - center[1]).atan2(p[0] - center[0]);
    let radius = sketching::distance(center, a);
    let sweep = if ccw { (angle(b) - angle(a)).rem_euclid(TAU) } else { -(angle(a) - angle(b)).rem_euclid(TAU) };
    let point = |i: i32| {
        let turn = angle(a) + sweep * f64::from(i) / 72.;
        [center[0] + radius * turn.cos(), center[1] + radius * turn.sin()]
    };
    (0..=72).map(point).collect()
}

/// A ring on what holds the click, a small cross on the grid.
fn snap_mark(painter: &Painter, at: Pos2, place: &Place, colors: &Colors) {
    let stroke = Stroke::new(2., PREVIEW);
    if place.to == To::Grid {
        let color = Stroke::new(1.5, if place.along.is_some() { PREVIEW } else { colors.defined });
        painter.line_segment([at - vec2(5., 0.), at + vec2(5., 0.)], color);
        painter.line_segment([at - vec2(0., 5.), at + vec2(0., 5.)], color);
    } else {
        painter.circle_stroke(at, 7., stroke);
    }
}

/// The field where a number is typed, right on the drawing.
fn field(app: &mut App, ui: &mut egui::Ui, board: &Board, view: Rect, spots: &[Spot]) {
    let Some(s) = &mut app.sketching else { return };
    let measured = s.measured().zip(s.drawing.as_ref()).and_then(|(kind, d)| sketching::gauge(&d.sketch, &kind));
    let (at, unit) = if let Some((gauge, _)) = measured {
        let d: &Drawing = s.drawing.as_ref().expect("it is measured");
        let points: Vec<Pos2> = d.sketch.points.iter().map(|p| board.screen(p.at).into()).collect();
        let (lines, at) = figure(board, Rect::from_points(&points).center(), gauge, 0.);
        let painter = ui.painter_at(view);
        lines.into_iter().for_each(|line| _ = painter.add(Shape::line(line, Stroke::new(1.5, PREVIEW))));
        (at, if matches!(gauge, Gauge::Angle(..)) { "°" } else { "mm" })
    } else {
        // An existing number: `typing` is dropped by Escape, and by whatever puts it in the part.
        let open = s.field.clone().filter(|f| app.typing.as_ref().is_some_and(|t| t.0 == *f));
        let spot = open.as_ref().and_then(|slot| spots.iter().find(|s| s.slot.as_ref() == Some(slot)));
        let Some(spot) = spot else {
            s.field = None;
            return;
        };
        let angle = s.drawing.as_ref().is_some_and(|d| {
            let named = |c: &&Constraint<f64>| Item::Constraint(c.name.clone()) == spot.item;
            d.sketch.constraints.iter().find(named).is_some_and(|c| matches!(c.kind, ConstraintKind::Angle { .. }))
        });
        (spot.rect.center(), if angle { "°" } else { "mm" })
    };
    let size = vec2(104., 26.);
    let room = view.shrink2(size / 2. + vec2(4., 4.));
    // A window made very small has no room at all.
    let place = Rect::from_center_size(at.clamp(room.min, room.max.max(room.min)), size);
    ui.painter().rect_filled(place, 4., ui.visuals().panel_fill);
    ui.painter().rect_stroke(place, 4., Stroke::new(1.5, PREVIEW), egui::StrokeKind::Outside);
    let is_new = measured.is_some();
    let mut text = match (&s.element, &app.typing) {
        (Some(Element::Measure { text, .. }), _) if is_new => text.clone(),
        (_, Some((_, text))) => text.clone(),
        _ => return,
    };
    let wrong = typed_number(&text).is_none();
    let mut edit = TextEdit::singleline(&mut text).id(Id::unique("sketch value")).font(FontId::proportional(14.));
    if wrong {
        edit = edit.text_color(ERROR);
    }
    let (inside, after) = place.shrink(2.).split_left_right_at_x(place.right() - 30.);
    let field = ui.put(inside, edit);
    let unit = ui.put(after, Label::new(unit).selectable(false));
    let field = field.labelled_by(unit.id);
    if field.changed() {
        match &mut s.element {
            Some(Element::Measure { text: typed, .. }) if is_new => *typed = text.clone(),
            _ => _ = app.typing.as_mut().map(|t| t.1 = text.clone()),
        }
    }
    // Another number may be typed meanwhile, in the bar.
    let opens = !field.lost_focus() && ui.memory(|m| m.focused().is_none());
    if opens {
        field.request_focus();
    }
    // Typing replaces the number shown, also after the second click of a double-click.
    if opens || field.double_clicked() {
        let mut state = TextEditState::load(ui.ctx(), field.id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::select_all_str(&text)));
        state.store(ui.ctx(), field.id);
    }
    if field.lost_focus() {
        if !is_new {
            app.commit_typing();
        } else if ui.input(|i| i.key_pressed(Key::Enter)) {
            sketching::enter_measure(app);
        }
    }
}
