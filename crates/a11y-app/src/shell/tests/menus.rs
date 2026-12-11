//! UI tests for the main menu, toolbar dropdowns and the command palette.

use super::*;
use crate::canvas::tools::Tool;
use crate::panels::toolbar;

fn open_main(s: &mut Sim) {
    s.click(Pos2::new(28.0, 24.0));
    assert_eq!(s.app().ui.menu, Some(MenuKind::Main));
}

fn open_edit(s: &mut Sim) {
    open_main(s);
    let edit = s.rect_of("menu-item-Edit");
    s.mv(edit.center());
    s.frame(vec![]);
}

fn pick(s: &mut Sim, label: &str) {
    let row = s.rect_of(&format!("menu-item-{label}"));
    s.mv(row.center());
    s.click(row.center());
}

#[test]
fn hovering_opens_a_submenu_and_clicking_a_leaf_runs_it() {
    let mut s = Sim::new();
    open_edit(&mut s);
    assert!(s.app().selection.is_empty());
    pick(&mut s, "Select all");
    assert_eq!(s.app().ui.menu, None);
    assert!(!s.app().selection.is_empty(), "Select all ran");
}

#[test]
fn keyboard_navigates_submenus() {
    let mut s = Sim::new();
    open_main(&mut s);
    for _ in 0..4 {
        s.key(Key::ArrowDown);
    }
    // Select all is reached after Paste (which can read external clipboard content).
    s.key(Key::ArrowRight);
    if cfg!(feature = "enhanced-desktop") {
        s.key(Key::ArrowDown);
    }
    s.key(Key::Enter);
    assert_eq!(s.app().ui.menu, None);
    assert!(!s.app().selection.is_empty(), "keyboard navigation reaches Select all");
}

#[test]
fn escape_closes_submenu_then_menu() {
    let mut s = Sim::new();
    open_main(&mut s);
    for _ in 0..3 {
        s.key(Key::ArrowDown);
    }
    s.key(Key::ArrowRight);
    s.key(Key::Escape);
    assert_eq!(s.app().ui.menu, Some(MenuKind::Main), "first Escape only closes the submenu");
    s.key(Key::Escape);
    assert_eq!(s.app().ui.menu, None);
    // Left closes a submenu too.
    open_main(&mut s);
    for _ in 0..3 {
        s.key(Key::ArrowDown);
    }
    s.key(Key::ArrowRight);
    s.key(Key::ArrowLeft);
    assert_eq!(s.app().ui.menu, Some(MenuKind::Main));
}

#[test]
fn shape_dropdown_picks_a_tool_and_remembers_it() {
    let mut s = Sim::new();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 1088.0));
    let chev = toolbar::chevron_rect(screen, 2);
    s.click(chev.center());
    assert_eq!(s.app().ui.menu, Some(MenuKind::ToolGroup(2)));
    let h = theme::MENU_PADDING * 2.0 + 7.0 * theme::MENU_ITEM_HEIGHT;
    let pos = toolbar::tool_menu_pos(screen, 2, h);
    // 232px wide panel, opening above the bar.
    assert_eq!(pos.y + h, toolbar::toolbar_rect(screen).top() + theme::TOOL_MENU_OVERLAP);
    s.click(Pos2::new(pos.x + 100.0, pos.y + theme::MENU_PADDING + 3.0 * theme::MENU_ITEM_HEIGHT + 12.0));
    assert_eq!(s.app().tool, Tool::Ellipse);
    assert_eq!(s.app().group_pick[2], 3);
    assert_eq!(s.app().ui.menu, None);
}

#[test]
fn ctrl_k_opens_the_palette_and_enter_runs_the_filtered_command() {
    let mut s = Sim::new();
    s.cmd_key(Key::K);
    assert_eq!(s.app().ui.menu, Some(MenuKind::Palette));
    s.frame(vec![]);
    s.type_text("ellip");
    s.frame(vec![]);
    s.key(Key::Enter);
    assert_eq!(s.app().ui.menu, None);
    assert_eq!(s.app().tool, Tool::Ellipse);
}

#[test]
fn escape_closes_the_palette() {
    let mut s = Sim::new();
    s.cmd_key(Key::K);
    s.frame(vec![]);
    s.key(Key::Escape);
    assert_eq!(s.app().ui.menu, None);
}

#[test]
fn file_rail_restores_layers_instead_of_opening_the_file_menu() {
    let mut s = Sim::new();
    s.shell.app.ui.left_collapsed = true;
    s.shell.app.ui.rail = Some(crate::app::RailItem::Assets);
    s.click(Pos2::new(28.0, 84.0));
    assert!(s.app().ui.menu.is_none());
    assert!(s.app().ui.rail.is_none());
    assert!(!s.app().ui.left_collapsed);
    assert!(!crate::panels::rail::ITEMS.iter().any(|(_, _, label, _)| *label == "Tools"));
}

#[test]
fn caption_close_asks_before_discarding_unsaved_edits() {
    let mut s = Sim::new();
    let id = s.by_name("Card");
    s.shell.app.selection = vec![id];
    s.shell.app.delete_selection();
    let ctx = s.ctx.clone();
    s.shell.app.request_quit(&ctx);
    s.frame(vec![]);
    assert!(s.app().pending_quit);
    let cancel = s.rect_of("unsaved-cancel");
    s.click(cancel.center());
    assert!(!s.app().pending_quit);
    assert!(!s.app().quit_ready);
    assert!(s.app().edits_unsaved());
}

#[test]
fn edit_cut_is_undoable_and_populates_clipboard() {
    let mut s = Sim::new();
    let id = s.by_name("Card");
    s.shell.app.selection = vec![id];
    open_edit(&mut s);
    pick(&mut s, "Cut");
    assert!(s.app().doc.get(id).is_none());
    assert!(s.app().clip.as_ref().unwrap().cut);
    open_edit(&mut s);
    pick(&mut s, "Undo");
    assert!(s.app().doc.get(id).is_some());
    open_edit(&mut s);
    pick(&mut s, "Redo");
    assert!(s.app().doc.get(id).is_none());
}

#[test]
fn edit_deselect_preserves_document_and_disabled_cut_does_nothing() {
    let mut s = Sim::new();
    let id = s.by_name("Card");
    s.shell.app.selection = vec![id];
    open_edit(&mut s);
    pick(&mut s, "Deselect all");
    assert!(s.app().selection.is_empty());
    assert!(s.app().doc.get(id).is_some());
    open_edit(&mut s);
    pick(&mut s, "Cut");
    assert_eq!(s.app().ui.menu, Some(MenuKind::Main));
    assert!(s.app().clip.is_none());
    assert!(s.app().doc.get(id).is_some());
}

fn open_view(s: &mut Sim) {
    open_main(s);
    let view = s.rect_of("menu-item-View");
    s.mv(view.center());
    s.frame(vec![]);
}

#[test]
fn view_hide_ui_expands_canvas_and_restores_panel_preferences() {
    let mut s = Sim::new();
    let id = s.by_name("Card");
    s.shell.app.selection = vec![id];
    s.shell.app.ui.left_collapsed = true;
    s.frame(vec![]);
    let before = s.app().canvas_rect;
    let zoom = s.app().view.zoom;
    let undo = s.app().hist.can_undo();
    open_view(&mut s);
    pick(&mut s, "Show UI");
    s.frame(vec![]);
    assert!(s.app().ui.hide_editor_ui);
    assert!(s.app().canvas_rect.width() > before.width());
    assert_eq!(s.app().canvas_rect.left(), 0.0);
    assert_eq!(s.app().canvas_rect.right(), 1600.0);
    assert_eq!(s.app().selection, vec![id]);
    assert_eq!(s.app().view.zoom, zoom);
    assert_eq!(s.app().hist.can_undo(), undo);
    let restore = s.rect_of("restore-editor-ui");
    s.click(restore.center());
    s.frame(vec![]);
    assert!(!s.app().ui.hide_editor_ui);
    assert!(s.app().ui.left_collapsed, "restoring UI keeps the sidebar preference");
    assert_eq!(s.app().canvas_rect, before);
}

#[test]
fn view_shortcut_toggles_all_ui_without_changing_sidebar_state() {
    let mut s = Sim::new();
    let before = s.app().canvas_rect;
    s.cmd_key(Key::Backslash);
    assert!(s.app().ui.hide_editor_ui);
    assert!(!s.app().ui.left_collapsed);
    s.cmd_key(Key::Backslash);
    assert!(!s.app().ui.hide_editor_ui);
    assert_eq!(s.app().canvas_rect, before);
}

#[test]
fn view_zoom_presets_keep_the_canvas_centre_and_do_not_edit_document() {
    let mut s = Sim::new();
    let centre = s.app().view.to_page(s.app().canvas_rect.min, s.app().canvas_rect.center());
    let undo = s.app().hist.can_undo();
    for (label, zoom) in [("Zoom to 50%", 0.5), ("Zoom to 200%", 2.0), ("Zoom to 100%", 1.0)] {
        open_view(&mut s);
        pick(&mut s, label);
        assert_eq!(s.app().view.zoom, zoom);
        let after = s.app().view.to_page(s.app().canvas_rect.min, s.app().canvas_rect.center());
        assert!((after.x - centre.x).abs() < 0.01 && (after.y - centre.y).abs() < 0.01);
        assert_eq!(s.app().hist.can_undo(), undo);
    }
}

#[test]
fn focus_mode_restores_board_deck_and_motion_layouts_without_document_changes() {
    for options in [
        Options { fixture: Some("board-empty".into()), ..Default::default() },
        Options { fixture: Some("deck".into()), ..Default::default() },
        Options { motion: true, ..Default::default() },
    ] {
        let mut s = Sim::with(options);
        let before = s.app().canvas_rect;
        let doc = s.app().doc.to_json().unwrap();
        s.cmd_key(Key::Backslash);
        assert!(s.app().ui.hide_editor_ui);
        assert_eq!(s.app().canvas_rect.right(), 1600.0);
        assert_eq!(s.app().canvas_rect.bottom(), 1088.0);
        s.cmd_key(Key::Backslash);
        assert_eq!(s.app().canvas_rect, before);
        assert_eq!(s.app().doc.to_json().unwrap(), doc);
    }
}

fn open_section(s: &mut Sim, name: &str) {
    open_main(s);
    let row = s.rect_of(&format!("menu-item-{name}"));
    s.mv(row.center());
    s.frame(vec![]);
}

#[test]
fn libraries_main_menu_opens_the_existing_library_manager() {
    let mut s = Sim::new();
    open_main(&mut s);
    pick(&mut s, "Libraries…");
    assert!(s.app().libs.open);
    assert!(s.app().ui.menu.is_none());
}

#[test]
fn widgets_menu_selects_each_supported_board_tool() {
    for tool in [Tool::Sticky, Tool::Table, Tool::Code, Tool::BoardShape, Tool::Connector, Tool::Stamp] {
        let mut s = Sim::with(Options { fixture: Some("board-empty".into()), ..Default::default() });
        open_section(&mut s, "Widgets");
        pick(&mut s, tool.label());
        assert_eq!(s.app().tool, tool);
        assert!(s.app().ui.menu.is_none());
    }
    let mut s = Sim::new();
    open_section(&mut s, "Widgets");
    pick(&mut s, "Sticky note");
    assert_eq!(s.app().tool, Tool::Move, "board-only tools cannot activate in a design file");
    assert!(s.app().ui.menu.is_some());
}

#[test]
fn preferences_toggle_hover_and_snapping_without_editing_the_file() {
    let mut s = Sim::new();
    let before = s.app().doc.to_json().unwrap();
    open_section(&mut s, "Preferences");
    pick(&mut s, "Highlight layers on hover");
    assert!(s.app().ui.hide_hover_highlight);
    open_section(&mut s, "Preferences");
    pick(&mut s, "Snap to pixel grid");
    assert!(s.app().ui.no_pixel_snap);
    assert_eq!(s.app().doc.to_json().unwrap(), before);
}

#[test]
fn object_and_arrange_commands_are_single_undo_steps() {
    for (section, label) in [
        ("Object", "Use as mask"),
        ("Object", "Show / hide selection"),
        ("Object", "Lock / unlock selection"),
        ("Arrange", "Flip horizontal"),
        ("Arrange", "Flip vertical"),
        ("Arrange", "Rotate 90° clockwise"),
        ("Arrange", "Rotate 90° counterclockwise"),
    ] {
        let mut s = Sim::new();
        let id = s.by_name("Card");
        s.shell.app.selection = vec![id];
        let before = s.app().doc.to_json().unwrap();
        open_section(&mut s, section);
        pick(&mut s, label);
        assert_ne!(s.app().doc.to_json().unwrap(), before, "{label} should edit the selected layer");
        s.shell.app.undo();
        assert_eq!(s.app().doc.to_json().unwrap(), before, "{label} should undo completely");
    }
}

#[test]
fn strikethrough_on_multiple_text_layers_undoes_in_one_step() {
    let mut s = Sim::new();
    let ids: Vec<_> = s.app().doc.nodes.values().filter(|n| matches!(n.kind, NodeKind::Text(_))).take(2).map(|n| n.id).collect();
    assert_eq!(ids.len(), 2);
    s.shell.app.selection = ids.clone();
    let before = s.app().doc.to_json().unwrap();
    open_section(&mut s, "Text");
    pick(&mut s, "Strikethrough");
    for id in ids {
        assert_eq!(s.app().doc.get(id).unwrap().kind.any_text().unwrap().style.decoration, a11y_doc::TextDecoration::Strikethrough);
    }
    s.shell.app.undo();
    assert_eq!(s.app().doc.to_json().unwrap(), before);
}

#[test]
fn alignment_shortcuts_match_menu_commands_and_image_shortcut_is_distinct() {
    use crate::ops::Align;
    use crate::panels::menus::{self, Action};
    for (key, align) in
        [(Key::A, Align::Left), (Key::H, Align::HCenter), (Key::D, Align::Right), (Key::W, Align::Top), (Key::V, Align::VCenter), (Key::S, Align::Bottom)]
    {
        let mut s = Sim::new();
        let id = s.by_name("Card");
        s.shell.app.selection = vec![id];
        let before = s.app().doc.to_json().unwrap();
        let ctx = s.ctx.clone();
        menus::run(&mut s.shell.app, &ctx, Action::Align(align));
        let expected = s.app().doc.to_json().unwrap();
        s.shell.app.undo();
        assert_eq!(s.app().doc.to_json().unwrap(), before);
        s.mods = Modifiers::ALT;
        s.key(key);
        assert_eq!(s.app().doc.to_json().unwrap(), expected);
    }
    let mut s = Sim::new();
    s.mods = Modifiers::COMMAND | Modifiers::SHIFT;
    s.key(Key::I);
    assert_eq!(s.app().tool, Tool::Image);
}

#[test]
fn distribution_menu_uses_the_requested_axis_and_undoes() {
    for horizontal in [true, false] {
        let mut doc = a11y_doc::Document::new("Distribution");
        let page = doc.add_page("Page 1");
        let mut ids = Vec::new();
        for (x, y) in [(0.0, 0.0), (20.0, 60.0), (100.0, 200.0)] {
            let mut n = a11y_doc::Node::new(doc.alloc_id(), NodeKind::Rectangle);
            n.size = DV::new(10.0, 10.0);
            n.transform = a11y_doc::Affine::translate(x, y);
            ids.push(doc.insert(page, n).unwrap());
        }
        let mut s = Sim::new();
        s.shell.app.replace_document(doc, None);
        s.shell.app.selection = ids.clone();
        s.frame(vec![]);
        let before = s.app().doc.to_json().unwrap();
        open_section(&mut s, "Arrange");
        let submenu = s.rect_of("menu-item-Align and distribute");
        s.mv(submenu.center());
        s.frame(vec![]);
        pick(&mut s, if horizontal { "Distribute horizontally" } else { "Distribute vertically" });
        let middle = s.app().doc.get(ids[1]).unwrap().transform;
        assert!((middle.tx - if horizontal { 50.0 } else { 20.0 }).abs() < 0.01);
        assert!((middle.ty - if horizontal { 60.0 } else { 100.0 }).abs() < 0.01);
        s.shell.app.undo();
        assert_eq!(s.app().doc.to_json().unwrap(), before);
    }
}
