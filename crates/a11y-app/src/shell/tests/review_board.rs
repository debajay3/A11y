//! Fixes from the Figma review board (right side panel and components).

use super::*;
use a11y_doc::PaintKind;

fn ctrl_alt() -> Modifiers {
    Modifiers { alt: true, ctrl: true, command: true, ..Default::default() }
}

fn fill_hex(s: &Sim, id: NodeId) -> String {
    match &s.app().doc.get(id).unwrap().fills[0].kind {
        PaintKind::Solid(c) => c.to_hex(),
        k => panic!("not solid: {k:?}"),
    }
}

/// A layer with one solid fill, selected.
fn solid() -> (Sim, NodeId) {
    let mut s = Sim::new();
    let id = s
        .app()
        .doc
        .nodes
        .values()
        .filter(|n| matches!(n.kind, NodeKind::Rectangle) && n.fills.len() == 1 && matches!(n.fills[0].kind, PaintKind::Solid(_)))
        .map(|n| n.id)
        .next()
        .expect("a solid rectangle");
    s.shell.app.selection = vec![id];
    s.frame(vec![]);
    s.frame(vec![]);
    (s, id)
}

#[test]
fn short_hex_codes_expand_like_figma() {
    let (mut s, id) = solid();
    for (typed, want) in [("F", "FFFFFF"), ("3", "333333"), ("AB", "ABABAB"), ("0c8", "00CC88")] {
        s.click(s.rect_of("hex:false:0").center());
        s.type_text(typed);
        s.key(Key::Enter);
        s.frame(vec![]);
        assert_eq!(fill_hex(&s, id), want, "{typed}");
    }
}

#[test]
fn a_hex_code_applies_when_clicking_outside() {
    let (mut s, id) = solid();
    s.click(s.rect_of("hex:false:0").center());
    s.type_text("12AB34");
    // click empty canvas, far from any layer
    let away = s.screen(-5000.0, -5000.0);
    s.click(away);
    s.frame(vec![]);
    assert_eq!(fill_hex(&s, id), "12AB34");
}

/// An auto layout frame, selected.
fn auto_layout() -> (Sim, NodeId) {
    let mut s = Sim::new();
    let welcome = s.by_name("Welcome");
    let kids: Vec<_> = s.app().doc.get(welcome).unwrap().children.iter().take(2).copied().collect();
    s.shell.app.selection = kids.clone();
    s.shell.app.toggle_auto_layout();
    let g = s.app().doc.get(kids[0]).unwrap().parent.unwrap();
    s.shell.app.selection = vec![g];
    s.frame(vec![]);
    s.scroll_inspector_down();
    (s, g)
}

fn al(s: &Sim, id: NodeId) -> a11y_doc::AutoLayout {
    s.app().doc.get(id).unwrap().kind.frame_props().unwrap().auto_layout.unwrap()
}

#[test]
fn arrow_keys_step_number_fields() {
    let (mut s, g) = auto_layout();
    let r = s.field_rect("al-pv");
    s.click(r.center());
    s.key(Key::ArrowUp);
    s.key(Key::ArrowUp);
    assert_eq!(al(&s, g).padding[0], 2.0, "each Up adds 1 and applies at once");
    s.mods = Modifiers::SHIFT;
    s.key(Key::ArrowUp);
    s.mods = Modifiers::NONE;
    assert_eq!(al(&s, g).padding[0], 12.0, "Shift+Up adds 10");
    s.key(Key::ArrowDown);
    assert_eq!(al(&s, g).padding[0], 11.0);
    // the gap field too
    let before = al(&s, g).item_spacing;
    let r = s.field_rect("al-gap");
    s.click(r.center());
    s.key(Key::ArrowUp);
    assert_eq!(al(&s, g).item_spacing, before + 1.0);
}

#[test]
fn dragging_a_field_icon_scrubs_the_value() {
    let (mut s, g) = auto_layout();
    let r = s.field_rect("al-pv");
    let icon = egui::pos2(r.left() + 10.0, r.center().y);
    s.drag(icon, icon + egui::vec2(15.0, 0.0));
    assert_eq!(al(&s, g).padding[0], 15.0);
}

#[test]
fn double_clicking_an_alignment_dot_switches_to_space_between() {
    use a11y_doc::LayoutAlign;
    let (mut s, g) = auto_layout();
    let cell = s.rect_of("al-align:11").center();
    s.click(cell);
    assert_eq!((al(&s, g).primary_align, al(&s, g).counter_align), (LayoutAlign::Center, LayoutAlign::Center));
    s.t += 1.0;
    s.click(cell);
    s.click(cell);
    assert_eq!(al(&s, g).primary_align, LayoutAlign::SpaceBetween, "double-click spreads the items");
    assert_eq!(al(&s, g).counter_align, LayoutAlign::Center);
    s.t += 1.0;
    s.click(cell);
    s.click(cell);
    assert_eq!(al(&s, g).primary_align, LayoutAlign::Center, "and double-click again goes back");
}

#[test]
fn clicking_an_empty_section_header_adds_the_first_item() {
    let (mut s, id) = solid();
    s.shell.app.edit_nodes(&[id], |n| {
        n.fills.clear();
        n.effects.clear();
    });
    s.frame(vec![]);
    s.frame(vec![]);
    s.click(s.rect_of("title-row:Fill").center());
    assert_eq!(s.app().doc.get(id).unwrap().fills.len(), 1, "clicking the Fill label adds a fill");
    s.frame(vec![]);
    let strokes = s.app().doc.get(id).unwrap().stroke.paints.len();
    s.click(s.rect_of("title-row:Stroke").center());
    assert_eq!(s.app().doc.get(id).unwrap().stroke.paints.len(), strokes + 1);
    s.frame(vec![]);
    s.click(s.rect_of("title-row:Effects").center());
    assert_eq!(s.app().doc.get(id).unwrap().effects.len(), 1);
}

#[test]
fn a_layout_guide_can_be_hidden_and_shown() {
    let mut s = Sim::with(Options { select: Some("Card".into()), ..Default::default() });
    let id = s.by_name("Card");
    let grid = crate::panels::layoutguide::default_grid(1, a11y_doc::Color::rgba(255, 0, 0, 26));
    s.shell.app.edit_nodes(&[id], |n| {
        if let Some(f) = n.kind.frame_props_mut() {
            f.grids.push(grid.clone());
        }
    });
    s.scroll_inspector_down();
    let shown = |s: &Sim| s.app().doc.get(id).unwrap().kind.frame_props().unwrap().grids[0].visible();
    assert!(shown(&s));
    s.click(s.rect_of("lg-eye:0").center());
    assert!(!shown(&s), "the eye hides the guide");
    assert_eq!(s.app().doc.get(id).unwrap().kind.frame_props().unwrap().grids.len(), 1, "but keeps it");
    s.frame(vec![]);
    s.click(s.rect_of("lg-eye:0").center());
    assert!(shown(&s));
    // a hidden guide survives a save round trip, an old file's guide shows
    let mut g = grid.clone();
    g.set_visible(false);
    let json = serde_json::to_string(&g).unwrap();
    assert!(!serde_json::from_str::<a11y_doc::LayoutGrid>(&json).unwrap().visible());
    let old = serde_json::to_string(&grid).unwrap();
    assert!(!old.contains("visible"), "shown guides save as before");
    assert!(serde_json::from_str::<a11y_doc::LayoutGrid>(&old).unwrap().visible());
}

#[test]
fn the_colour_picker_moves_by_its_header() {
    let (mut s, _id) = solid();
    s.click(s.rect_of("sw:false:0").center());
    s.frame(vec![]);
    let before = s.rect_of("picker");
    let h = s.rect_of("picker-header");
    // grab the empty end of the header, between the tabs and the buttons
    let grab = egui::pos2(h.center().x + 20.0, h.center().y);
    s.drag(grab, grab + egui::vec2(-120.0, 60.0));
    s.frame(vec![]);
    let after = s.rect_of("picker");
    assert!(s.app().props.picker.is_some(), "dragging keeps it open");
    assert!((after.left() - (before.left() - 120.0)).abs() < 1.0 && (after.top() - (before.top() + 60.0)).abs() < 1.0, "{before:?} -> {after:?}");
}

#[test]
fn an_unused_component_property_shows_not_used() {
    use a11y_doc::{OverrideField, PropKind, PropValue};
    let mut s = Sim::with(Options { select: Some("Hero".into()), ..Default::default() });
    s.mods = ctrl_alt();
    s.key(Key::K);
    s.mods = Modifiers::NONE;
    let comp = s.app().selection[0];
    let name = s.shell.app.create_prop(comp, "Label", PropKind::Text, PropValue::Text("Hi".into()), None).unwrap();
    s.frame(vec![]);
    s.frame(vec![]);
    assert!(s.try_rect_of(&format!("propunused:{name}")).is_some(), "a property nothing uses is flagged");
    // bind a layer to it: the flag goes away
    let layer = s.app().doc.get(comp).unwrap().children.first().copied().unwrap_or(comp);
    s.shell.app.bind_prop(layer, OverrideField::Visible, Some(&name));
    s.ctx.data_mut(|d| d.remove::<egui::Rect>(egui::Id::new(("test-rect", format!("propunused:{name}")))));
    s.frame(vec![]);
    s.frame(vec![]);
    assert!(s.try_rect_of(&format!("propunused:{name}")).is_none(), "used now");
}

#[test]
fn an_icon_inside_a_component_applies_a_swap_property_from_appearance() {
    let mut s = Sim::new();
    let hero = s.by_name("Hero");
    s.shell.app.selection = vec![hero];
    s.shell.app.create_single_component();
    let icon = s.app().selection[0];
    let button = s.by_name("Primary button");
    s.shell.app.selection = vec![button];
    s.shell.app.create_single_component();
    let button = s.app().selection[0];
    let cmd = a11y_doc::create_instance(&mut s.shell.app.doc, icon, button, a11y_doc::Vec2::new(0.0, 0.0));
    let mut tx = crate::edit::Tx::new();
    tx.trusted = true;
    tx.cmd(&mut s.shell.app.doc, cmd).unwrap();
    s.shell.app.run_tx(tx);
    let inst = *s
        .app()
        .doc
        .get(button)
        .unwrap()
        .children
        .iter()
        .find(|c| matches!(s.app().doc.get(**c).unwrap().kind, NodeKind::Instance { .. }))
        .expect("the icon instance");
    s.shell.app.selection = vec![inst];
    s.frame(vec![]);
    s.frame(vec![]);
    let b = s.rect_of("apply-prop:component");
    // it sits in the Appearance header, next to the visibility property button
    let vis = s.rect_of("apply-prop:visibility");
    assert!((b.center().y - vis.center().y).abs() < 1.0 && b.right() < vis.left(), "{b:?} {vis:?}");
    assert!(s.try_rect_of("hdr:Apply instance swap property").is_none(), "no longer in the top header");
}

#[test]
fn one_frame_shows_a_plain_create_component_button() {
    let mut s = Sim::with(Options { select: Some("Hero".into()), ..Default::default() });
    s.frame(vec![]);
    assert!(s.try_rect_of("hdr:Create component").is_some());
    assert!(s.try_rect_of("hdr:Create component menu").is_none(), "no dropdown for a single layer");
    let hero = s.by_name("Hero");
    s.click(s.rect_of("hdr:Create component").center());
    assert!(matches!(s.app().doc.get(s.app().selection[0]).unwrap().kind, NodeKind::Component(_)));
    let _ = hero;
}

#[test]
fn combining_frames_names_the_set_and_variants_like_figma() {
    let mut s = Sim::new();
    let hero = s.by_name("Hero");
    let parent = s.app().doc.get(hero).unwrap().parent.unwrap();
    let sibling = *s.app().doc.get(parent).unwrap().children.iter().find(|c| **c != hero).unwrap();
    for (id, name) in [(hero, "Frame 4"), (sibling, "Frame 5")] {
        s.shell.app.edit_nodes(&[id], |n| n.name = name.into());
    }
    s.shell.app.selection = vec![hero, sibling];
    s.shell.app.combine_selection_as_variants();
    let set = s.app().selection[0];
    let d = &s.app().doc;
    assert!(d.get(set).unwrap().name.starts_with("Component "), "{}", d.get(set).unwrap().name);
    let names: Vec<String> = d.get(set).unwrap().children.iter().map(|c| d.get(*c).unwrap().name.clone()).collect();
    assert_eq!(names, ["Property 1=Frame 4", "Property 1=Frame 5"]);
    // the layers panel shows only the values
    assert_eq!(a11y_doc::variant_layer_label(&names[1]), "Frame 5");
}

#[test]
fn the_component_colour_adapts_to_the_canvas() {
    use crate::canvas::draw::adapt_component_color as adapt;
    use crate::theme::{CANVAS_COMPONENT, CANVAS_COMPONENT_ON_DARK, CANVAS_COMPONENT_ON_LIGHT};
    use egui::Color32;
    // ordinary canvases keep Figma's purple
    for bg in [Color32::from_rgb(0xF5, 0xF5, 0xF5), Color32::from_rgb(0x1E, 0x1E, 0x1E), Color32::WHITE] {
        assert_eq!(adapt(bg), CANVAS_COMPONENT, "{bg:?}");
    }
    // a mid-grey or purple canvas gets a lighter purple, a lavender one a darker purple
    assert_eq!(adapt(Color32::from_rgb(0x66, 0x66, 0x66)), CANVAS_COMPONENT_ON_DARK);
    assert_eq!(adapt(Color32::from_rgb(0x97, 0x47, 0xFF)), CANVAS_COMPONENT_ON_DARK);
    assert_eq!(adapt(Color32::from_rgb(0x5A, 0x1E, 0xA0)), CANVAS_COMPONENT_ON_DARK);
    assert_eq!(adapt(Color32::from_rgb(0xD0, 0xA8, 0xFF)), CANVAS_COMPONENT_ON_LIGHT);
    // and the selection colour follows the page
    let (mut s, id) = solid();
    let page = s.app().page;
    s.shell.app.edit_nodes(&[page], |n| n.kind = NodeKind::Page { background: a11y_doc::Color::rgb(0x97, 0x47, 0xFF) });
    s.shell.app.selection = vec![id];
    s.shell.app.create_single_component();
    let comp = s.app().selection[0];
    assert_eq!(crate::canvas::draw::sel_color(s.app(), comp), CANVAS_COMPONENT_ON_DARK);
}
