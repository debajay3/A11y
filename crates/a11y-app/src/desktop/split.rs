//! Two views of one document: edits, history and saving have a single owner.
use crate::{
    app::{App, View},
    canvas::{self, CanvasState, Interaction},
    theme,
};
use egui::{Rect, Sense, Ui, Vec2};

pub(crate) struct Split {
    session: String,
    other_view: View,
    other_canvas: CanvasState,
    right_active: bool,
    ratio: f32,
}

impl Split {
    pub(crate) fn new(app: &App) -> Self {
        let mut other_canvas = CanvasState::default();
        other_canvas.gpu.pref = app.canvas.gpu.pref;
        Self { session: app.document_session.clone(), other_view: app.view, other_canvas, right_active: false, ratio: 0.5 }
    }
    fn swap(&mut self, app: &mut App) {
        std::mem::swap(&mut self.other_view, &mut app.view);
        std::mem::swap(&mut self.other_canvas, &mut app.canvas);
    }
}

pub(crate) fn show(app: &mut App, ui: &mut Ui, rect: Rect) {
    let Some(mut split) = app.desktop_tabs.split.take() else {
        canvas::show(app, ui, rect);
        return;
    };
    if split.session != app.document_session || app.is_board() || app.is_deck() || app.motion.enabled {
        canvas::show(app, ui, rect);
        return;
    }
    let x = rect.left() + rect.width() * split.ratio;
    let divider = Rect::from_min_max(egui::pos2(x - 3.0, rect.top()), egui::pos2(x + 3.0, rect.bottom()));
    let handle = ui.interact(divider, ui.id().with("split-divider"), Sense::drag());
    if handle.dragged() {
        if let Some(pointer) = handle.interact_pointer_pos() {
            split.ratio = ((pointer.x - rect.left()) / rect.width()).clamp(0.25, 0.75);
        }
    }
    handle.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let left = Rect::from_min_max(rect.min, divider.left_bottom());
    let right = Rect::from_min_max(divider.right_top(), rect.max);
    crate::widgets::record(ui, "split-left", left);
    crate::widgets::record(ui, "split-right", right);
    split.other_canvas.dirty |= app.canvas.dirty;
    app.canvas.dirty |= split.other_canvas.dirty;
    let idle = matches!(app.canvas.inter, Interaction::None) && app.canvas.text.is_none() && app.canvas.pen.is_none() && app.canvas.vedit.is_none();
    if idle && ui.input(|i| i.pointer.any_pressed()) {
        if let Some(point) = ui.input(|i| i.pointer.interact_pos()) {
            let activate_right = right.contains(point);
            if (left.contains(point) || activate_right) && activate_right != split.right_active {
                split.swap(app);
                split.right_active = activate_right;
            }
        }
    }
    let (active, inactive) = if split.right_active { (right, left) } else { (left, right) };
    let changed = app.canvas.dirty;
    ui.push_id(if split.right_active { "split-right" } else { "split-left" }, |ui| {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(active));
        child.set_clip_rect(active.intersect(ui.clip_rect()));
        canvas::show(app, &mut child, active);
    });
    let changed = changed || app.canvas.dirty;
    split.swap(app);
    app.canvas.dirty |= changed;
    app.canvas_rect = inactive;
    let mut preview = ui.new_child(egui::UiBuilder::new().max_rect(inactive));
    preview.set_clip_rect(inactive.intersect(ui.clip_rect()));
    canvas::tiles::paint(app, &mut preview, inactive);
    split.swap(app);
    app.canvas_rect = active;
    ui.painter().rect_filled(divider, 0.0, theme::BG_SECONDARY);
    ui.painter().line_segment([active.left_top(), active.right_top()], egui::Stroke::new(2.0, theme::BG_BRAND));
    let close_rect = Rect::from_min_size(egui::pos2(rect.right() - 30.0, rect.top() + 6.0), Vec2::splat(24.0));
    let close = ui.put(close_rect, egui::Button::new("×"));
    crate::widgets::record(ui, "close-split", close_rect);
    if !close.on_hover_text("Separate tabs").clicked() {
        app.desktop_tabs.split = Some(split);
    }
}
