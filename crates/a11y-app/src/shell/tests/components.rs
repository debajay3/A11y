//! UI tests for components and instances.

use super::*;
use crate::app::RailItem;
use a11y_doc::{OverrideField, PropValue};

fn center(app: &App, id: NodeId) -> DV {
    crate::util::rect_center(&crate::util::world_aabb(&app.doc, id))
}

fn ctrl_alt() -> Modifiers {
    Modifiers { alt: true, ctrl: true, command: true, ..Default::default() }
}

fn child_of(d: &a11y_doc::Document, parent: NodeId, name: &str) -> NodeId {
    *d.get(parent).unwrap().children.iter().find(|c| d.get(**c).unwrap().name == name).unwrap_or_else(|| panic!("no child {name}"))
}

#[test]
fn ctrl_alt_k_makes_a_component_and_wraps_shapes() {
    let mut s = Sim::with(Options { select: Some("Hero".into()), ..Default::default() });
    let hero = s.by_name("Hero");
    s.mods = ctrl_alt();
    s.key(Key::K);
    s.mods = Modifiers::NONE;
    let comp = s.app().selection[0];
    assert_ne!(comp, hero);
    assert!(matches!(s.app().doc.get(comp).unwrap().kind, NodeKind::Component(_)));
    assert_eq!(s.app().doc.get(hero).unwrap().parent, Some(comp));
    s.cmd_key(Key::Z);
    assert!(s.app().doc.get(comp).is_none());
    assert_eq!(s.app().doc.get(hero).unwrap().parent, Some(s.by_name("Welcome")));
}

#[test]
fn ctrl_alt_k_converts_a_frame_in_place() {
    let mut s = Sim::with(Options { select: Some("Card".into()), ..Default::default() });
    let card = s.by_name("Card");
    s.mods = ctrl_alt();
    s.key(Key::K);
    s.mods = Modifiers::NONE;
    assert!(matches!(s.app().doc.get(card).unwrap().kind, NodeKind::Component(_)));
    assert_eq!(s.app().selection, vec![card]);
}

#[test]
fn ctrl_alt_b_detaches_an_instance() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let inst = s.by_name("Get started");
    assert!(matches!(s.app().doc.get(inst).unwrap().kind, NodeKind::Instance { .. }));
    s.mods = ctrl_alt();
    s.key(Key::B);
    s.mods = Modifiers::NONE;
    let n = s.app().doc.get(inst).unwrap();
    assert!(matches!(n.kind, NodeKind::Frame(_)));
    assert!(n.component.is_empty());
    s.cmd_key(Key::Z);
    assert!(matches!(s.app().doc.get(inst).unwrap().kind, NodeKind::Instance { .. }));
}

#[test]
fn editing_the_main_component_updates_instances_in_one_undo_step() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let inst = s.by_name("Learn more");
    let main_bg = child_of(&s.app().doc, main, "Bg");
    let inst_bg = child_of(&s.app().doc, inst, "Bg");
    let main_label = child_of(&s.app().doc, main, "Label");
    let inst_label = child_of(&s.app().doc, inst, "Label");

    // The second button overrides its Bg fill, so only the label opacity follows.
    let red = vec![a11y_doc::Paint::solid(Color::rgb(255, 0, 0))];
    let inst_fill = s.app().doc.get(inst_bg).unwrap().fills.clone();
    s.shell.app.edit_nodes(&[main_bg, main_label], |n| {
        if n.name == "Bg" {
            n.fills = red.clone();
        } else {
            n.opacity = 0.5;
        }
    });
    assert_eq!(s.app().doc.get(inst_label).unwrap().opacity, 0.5);
    assert_eq!(s.app().doc.get(inst_bg).unwrap().fills, inst_fill, "overridden fill is kept");
    let first = s.by_name("Get started");
    assert_eq!(s.app().doc.get(child_of(&s.app().doc, first, "Bg")).unwrap().fills, red, "plain instance follows");
    s.cmd_key(Key::Z);
    assert_eq!(s.app().doc.get(inst_label).unwrap().opacity, 1.0);
    assert_ne!(s.app().doc.get(child_of(&s.app().doc, first, "Bg")).unwrap().fills, red);
    assert!(s.app().doc.get(main_label).unwrap().opacity == 1.0);
}

#[test]
fn instances_refuse_style_edits_and_keep_the_source_design() {
    let mut s = Sim::new();
    let inst = s.by_name("Get started");
    let bg = child_of(&s.app().doc, inst, "Bg");
    let before = s.app().doc.get(bg).unwrap().clone();
    s.shell.app.edit_nodes(&[bg], |n| {
        n.opacity = 0.4;
        n.fills = vec![a11y_doc::Paint::solid(Color::rgb(255, 0, 0))];
    });
    let n = s.app().doc.get(bg).unwrap();
    assert_eq!((n.opacity, &n.fills), (before.opacity, &before.fills));
    assert!(n.component.overrides.is_empty());
    assert_eq!(toast(&s), Some(crate::ops::PROPERTY_LOCKED));
    // The instance itself: no fill or radius change either, but it can move and resize.
    s.shell.app.toast = None;
    let fills = s.app().doc.get(inst).unwrap().fills.clone();
    s.shell.app.edit_nodes(&[inst], |n| n.fills = vec![a11y_doc::Paint::solid(Color::rgb(0, 0, 255))]);
    assert_eq!(s.app().doc.get(inst).unwrap().fills, fills);
    s.shell.app.toast = None;
    s.shell.app.edit_nodes(&[inst], |n| n.transform.tx += 10.0);
    assert!(s.app().toast.is_none());
    assert!(!s.app().doc.get(inst).unwrap().component.overrides.contains(&OverrideField::Transform));
    // Source edits still reach the instance.
    let main = s.by_name("Primary button");
    let main_bg = child_of(&s.app().doc, main, "Bg");
    s.shell.app.edit_nodes(&[main_bg], |n| n.opacity = 0.9);
    assert_eq!(s.app().doc.get(bg).unwrap().opacity, 0.9);
}

#[test]
fn instance_text_content_stays_editable() {
    let mut s = Sim::new();
    let inst = s.by_name("Get started");
    let label = child_of(&s.app().doc, inst, "Label");
    s.shell.app.edit_nodes(&[label], |n| {
        if let NodeKind::Text(t) = &mut n.kind {
            t.content = "Continue".into();
        }
    });
    let n = s.app().doc.get(label).unwrap();
    assert!(matches!(&n.kind, NodeKind::Text(t) if t.content == "Continue"));
    assert!(n.component.overrides.contains(&OverrideField::Characters));
    assert!(s.app().toast.is_none());
}

#[test]
fn layers_cannot_be_added_or_reordered_inside_an_instance() {
    let mut s = Sim::new();
    let inst = s.by_name("Get started");
    let bg = child_of(&s.app().doc, inst, "Bg");
    let kids = s.app().doc.get(inst).unwrap().children.clone();
    let n0 = s.count();
    // Duplicating an inner layer would insert into the instance: refused as a whole.
    s.shell.app.selection = vec![bg];
    s.shell.app.duplicate_selection();
    assert_eq!(s.count(), n0);
    assert_eq!(s.app().doc.get(inst).unwrap().children, kids);
    assert_eq!(toast(&s), Some(crate::ops::INNER_LAYER_LOCKED));
}

/// Adds a frame "Slot" holding a rectangle "Default" to the "Primary button" main component,
/// marks it as a slot from the context-menu action, and returns (instance, slot copy).
fn button_with_slot(s: &mut Sim) -> (NodeId, NodeId) {
    let main = s.by_name("Primary button");
    {
        let d = &mut s.shell.app.doc;
        let id = d.alloc_id();
        let mut fr = a11y_doc::Node::frame(id, a11y_doc::Rect::new(0.0, 0.0, 40.0, 20.0));
        fr.name = "Slot".into();
        let slot = d.insert(main, fr).unwrap();
        let id = d.alloc_id();
        let mut r = a11y_doc::Node::rectangle(id, a11y_doc::Rect::new(0.0, 0.0, 8.0, 8.0));
        r.name = "Default".into();
        d.insert(slot, r).unwrap();
    }
    let c = a11y_doc::sync_instances(&mut s.shell.app.doc, main);
    c.apply(&mut s.shell.app.doc).unwrap();
    let slot = child_of(&s.app().doc, main, "Slot");
    s.shell.app.selection = vec![slot];
    assert_eq!(crate::panels::context::is_disabled(s.app(), "Convert to slot"), Some(false));
    s.shell.app.toggle_slot();
    assert!(s.app().doc.get(slot).unwrap().component.slot);
    let inst = s.by_name("Get started");
    let copy = child_of(&s.app().doc, inst, "Slot");
    assert!(s.app().doc.get(copy).unwrap().component.slot);
    (inst, copy)
}

#[test]
fn slot_content_is_free_in_an_instance() {
    let mut s = Sim::new();
    let (_inst, copy) = button_with_slot(&mut s);
    assert_eq!(toast(&s), Some("Converted to slot"));
    // Slot conversion opens settings. Delete must not reach the canvas until dismissed.
    assert!(s.app().ui.comp_dialog.is_some());
    s.shell.app.selection = vec![child_of(&s.app().doc, copy, "Default")];
    s.key(Key::Delete);
    assert_eq!(s.app().doc.get(copy).unwrap().children.len(), 1);
    s.shell.app.ui.comp_dialog = None;
    s.frame(vec![]);
    s.shell.app.toast = None;
    let default = child_of(&s.app().doc, copy, "Default");
    // Restyle, duplicate and delete slot content: all allowed, no toast.
    s.shell.app.edit_nodes(&[default], |n| n.opacity = 0.3);
    assert_eq!(s.app().doc.get(default).unwrap().opacity, 0.3);
    s.shell.app.selection = vec![default];
    s.shell.app.duplicate_selection();
    assert_eq!(s.app().doc.get(copy).unwrap().children.len(), 2);
    assert!(s.app().doc.get(copy).unwrap().component.overrides.contains(&OverrideField::SlotContent));
    s.shell.app.selection = vec![default];
    assert_eq!(crate::panels::context::is_disabled(s.app(), "Delete"), Some(false));
    s.key(Key::Delete);
    assert!(s.app().doc.get(default).is_none());
    assert_eq!(s.app().doc.get(copy).unwrap().children.len(), 1);
    assert_eq!(toast(&s), None);
    // A source edit does not bring the deleted default back.
    let main = s.by_name("Primary button");
    let main_bg = child_of(&s.app().doc, main, "Bg");
    s.shell.app.edit_nodes(&[main_bg], |n| n.opacity = 0.8);
    assert_eq!(s.app().doc.get(copy).unwrap().children.len(), 1);
    // The slot frame itself stays protected.
    s.shell.app.selection = vec![copy];
    assert_eq!(crate::panels::context::is_disabled(s.app(), "Delete"), Some(true));
}

fn toast(s: &Sim) -> Option<&str> {
    s.app().toast.as_ref().map(|t| t.text.as_str())
}

#[test]
fn layers_inside_an_instance_are_neither_deleted_nor_hidden() {
    let mut s = Sim::new();
    let inst = s.by_name("Get started");
    let bg = child_of(&s.app().doc, inst, "Bg");
    s.shell.app.selection = vec![bg];
    let n0 = s.count();
    s.key(Key::Delete);
    assert_eq!(s.count(), n0);
    let n = s.app().doc.get(bg).unwrap();
    assert!(n.visible);
    assert!(!n.component.overrides.contains(&OverrideField::Visible));
    assert_eq!(toast(&s), Some(crate::ops::INNER_LAYER_LOCKED));

    // The layers-panel eye and Show / Hide are refused the same way.
    s.shell.app.toast = None;
    s.shell.app.toggle_visible(bg);
    assert!(s.app().doc.get(bg).unwrap().visible);
    assert_eq!(toast(&s), Some(crate::ops::INNER_LAYER_LOCKED));
}

#[test]
fn deleting_an_instance_with_an_inner_layer_selected_removes_only_the_instance() {
    let mut s = Sim::new();
    let inst = s.by_name("Get started");
    let other = s.by_name("Learn more");
    let bg = child_of(&s.app().doc, other, "Bg");
    s.shell.app.selection = vec![inst, bg];
    s.key(Key::Delete);
    assert!(s.app().doc.get(inst).is_none());
    assert!(s.app().doc.get(bg).unwrap().visible);
}

#[test]
fn a_main_component_in_use_cannot_be_deleted() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    assert!(!a11y_doc::instances_of(&s.app().doc, main).is_empty());
    s.shell.app.selection = vec![main];
    let n0 = s.count();
    s.key(Key::Delete);
    assert_eq!(s.count(), n0);
    assert!(s.app().doc.get(main).is_some());
    assert_eq!(toast(&s), Some(crate::ops::MAIN_IN_USE));
    assert!(s.app().toast.as_ref().unwrap().error);
}

#[test]
fn delete_is_disabled_in_the_context_menu_for_protected_selections() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let inst = s.by_name("Get started");
    let bg = child_of(&s.app().doc, inst, "Bg");
    let disabled = |s: &Sim| crate::panels::context::is_disabled(s.app(), "Delete");
    s.shell.app.selection = vec![bg];
    assert_eq!(disabled(&s), Some(true));
    s.shell.app.selection = vec![main];
    assert_eq!(disabled(&s), Some(true));
    // A whole instance can still be deleted.
    s.shell.app.selection = vec![inst];
    assert_eq!(disabled(&s), Some(false));
}

/// Turns "Primary button" and a fresh copy of it into a component set; returns (set, used variant).
fn button_set(s: &mut Sim) -> (NodeId, NodeId) {
    let main = s.by_name("Primary button");
    s.shell.app.selection = vec![main];
    s.shell.app.duplicate_selection();
    let copy = s.shell.app.selection[0];
    s.shell.app.selection = vec![main, copy];
    s.shell.app.combine_selection_as_variants();
    (s.app().selection[0], main)
}

#[test]
fn a_used_variant_and_its_set_cannot_be_deleted() {
    let mut s = Sim::new();
    let (set, variant) = button_set(&mut s);
    let n0 = s.count();
    s.shell.app.selection = vec![variant];
    s.key(Key::Delete);
    assert_eq!(s.count(), n0);
    assert_eq!(toast(&s), Some(crate::ops::VARIANT_IN_USE));
    s.shell.app.selection = vec![set];
    s.key(Key::Delete);
    assert_eq!(s.count(), n0);
    assert!(s.app().doc.get(set).is_some());
    assert_eq!(toast(&s), Some(crate::ops::SET_IN_USE));
}

#[test]
fn an_unused_variant_can_be_deleted() {
    let mut s = Sim::new();
    let (set, variant) = button_set(&mut s);
    let unused = *s.app().doc.get(set).unwrap().children.iter().find(|c| **c != variant).unwrap();
    assert!(a11y_doc::instances_of(&s.app().doc, unused).is_empty());
    s.shell.app.selection = vec![unused];
    s.key(Key::Delete);
    assert!(s.app().doc.get(unused).is_none());
}

#[test]
fn an_icon_used_only_inside_other_components_names_itself() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let page = s.app().page;
    // A small icon component, placed only inside the button's main component.
    let icon = {
        let d = &mut s.shell.app.doc;
        let id = d.alloc_id();
        let mut n = a11y_doc::Node::frame(id, a11y_doc::Rect::new(0.0, 0.0, 16.0, 16.0));
        n.name = "Icon / Star".into();
        d.insert(page, n).unwrap()
    };
    let c = a11y_doc::create_component(&mut s.shell.app.doc, icon);
    c.apply(&mut s.shell.app.doc).unwrap();
    let c = a11y_doc::create_instance(&mut s.shell.app.doc, icon, main, a11y_doc::Vec2::new(0.0, 0.0));
    c.apply(&mut s.shell.app.doc).unwrap();
    let c = a11y_doc::sync_instances(&mut s.shell.app.doc, main);
    c.apply(&mut s.shell.app.doc).unwrap();
    s.shell.app.selection = vec![icon];
    s.key(Key::Delete);
    assert!(s.app().doc.get(icon).is_some());
    assert_eq!(toast(&s), Some(crate::ops::ICON_IN_USE));
}

#[test]
fn a_main_component_deleted_with_all_its_instances_goes() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let mut sel = vec![main];
    sel.extend(a11y_doc::instances_of(&s.app().doc, main).into_iter().filter(|i| a11y_doc::instance_root_of(&s.app().doc, *i) == Some(*i)));
    assert!(a11y_doc::components_in_use(&s.app().doc, &sel).is_empty());
    s.shell.app.selection = sel;
    s.key(Key::Delete);
    assert!(s.app().doc.get(main).is_none());
    s.cmd_key(Key::Z);
    assert!(s.app().doc.get(main).is_some());
}

#[test]
fn inspector_toggle_changes_the_boolean_property() {
    let mut s = Sim::with(Options { select: Some("Learn more".into()), ..Default::default() });
    let inst = s.by_name("Learn more");
    let icon = child_of(&s.app().doc, inst, "Icon");
    assert!(!s.app().doc.get(icon).unwrap().visible);
    let r = s.rect_of("toggle:prop:Show icon");
    s.click(r.left_center() + Vec2::new(10.0, 0.0));
    assert!(s.app().doc.get(icon).unwrap().visible, "toggle turns the icon on");
    assert_eq!(s.app().doc.get(inst).unwrap().component.values["Show icon"], PropValue::Bool(true));
    s.cmd_key(Key::Z);
    assert!(!s.app().doc.get(icon).unwrap().visible);
}

#[test]
fn inspector_text_property_relabels_the_instance() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let inst = s.by_name("Get started");
    let label = child_of(&s.app().doc, inst, "Label");
    let r = s.rect_of("prop:Label");
    s.click(r.center());
    s.frame(vec![Event::Key { key: Key::A, physical_key: Some(Key::A), pressed: true, repeat: false, modifiers: Modifiers::COMMAND }]);
    s.type_text("Go");
    s.key(Key::Enter);
    s.frame(vec![]);
    match &s.app().doc.get(label).unwrap().kind {
        NodeKind::Text(t) => assert_eq!(t.content, "Go"),
        k => panic!("{k:?}"),
    }
}

#[test]
fn instance_header_swaps_and_goes_to_main() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let inst = s.by_name("Get started");
    let main = s.by_name("Primary button");
    let go = s.rect_of("hdr:Go to main component");
    s.click(go.center());
    assert_eq!(s.app().selection, vec![main]);
    assert_eq!(s.app().doc.page_of(main), Some(s.app().page));
    assert_eq!(s.app().doc.get(s.app().page).unwrap().name, "Components");
    let _ = inst;
}

#[test]
fn component_selected_shows_property_definitions_and_adds_one() {
    let mut s = Sim::with(Options { select: Some("Primary button".into()), ..Default::default() });
    let main = s.by_name("Primary button");
    assert_eq!(s.app().doc.get(main).unwrap().component.props.len(), 2);
    let plus = s.rect_of("prop-add");
    s.click(plus.center());
    assert!(s.app().ui.prop_menu.is_some());
    // Figma's menu: "Create new property" (header), Variant, Boolean, ...
    let at = plus.left_bottom() + Vec2::new(-180.0, 2.0);
    s.click(at + Vec2::new(40.0, theme::MENU_PADDING + theme::MENU_ITEM_HEIGHT * 2.5));
    // "Create component property" dialog: name it, then Create property.
    assert!(s.app().ui.comp_dialog.is_some(), "the create dialog opens");
    s.frame(vec![]);
    s.click(s.rect_of("prop-form-create").center());
    let props = &s.app().doc.get(main).unwrap().component.props;
    assert_eq!(props.len(), 3);
    assert_eq!(props[2].kind, a11y_doc::PropKind::Boolean);
    // Delete it again through its minus button.
    let name = props[2].name.clone();
    s.mv(s.rect_of(&format!("propdef:{name}")).center());
    s.frame(vec![]);
    let del = s.rect_of(&format!("propdel:{name}"));
    s.click(del.center());
    assert_eq!(s.app().doc.get(main).unwrap().component.props.len(), 2);
}

#[test]
fn binding_a_layer_to_a_property_from_its_inspector() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let bg = child_of(&s.app().doc, main, "Bg");
    s.shell.app.selection = vec![bg];
    s.frame(vec![]);
    s.frame(vec![]);
    // Appearance's "Apply variable/property" control: Component properties (header), Show icon.
    let dd = s.rect_of("apply-prop:visibility");
    s.click(dd.center());
    let at = dd.left_bottom() + Vec2::new(-180.0, 2.0);
    s.click(at + Vec2::new(40.0, theme::MENU_PADDING + theme::MENU_ITEM_HEIGHT * 1.5));
    assert_eq!(s.app().doc.get(bg).unwrap().component.bindings.get(&OverrideField::Visible).map(String::as_str), Some("Show icon"));
}

#[test]
fn assets_panel_lists_components_and_drag_places_an_instance() {
    let mut s = Sim::new();
    s.shell.app.ui.rail = Some(RailItem::Assets);
    s.frame(vec![]);
    s.frame(vec![]);
    let row = s.rect_of("asset:Primary button");
    let main = s.by_name("Primary button");
    let before = a11y_doc::instances_of(&s.app().doc, main).len();
    let target = s.screen(300.0, 820.0);
    s.drag(row.center(), target);
    let insts = a11y_doc::instances_of(&s.app().doc, main);
    assert_eq!(insts.len(), before + 1);
    let new = *insts.iter().find(|i| s.app().selection == vec![**i]).expect("new instance selected");
    let n = s.app().doc.get(new).unwrap();
    assert_eq!(n.parent, Some(s.app().page));
    let c = center(s.app(), new);
    assert!((c.x - 300.0).abs() < 6.0 && (c.y - 820.0).abs() < 6.0, "centred on the drop point: {c:?}");
    assert_eq!(n.children.len(), 3);
    s.cmd_key(Key::Z);
    assert_eq!(a11y_doc::instances_of(&s.app().doc, main).len(), before);
}

#[test]
fn assets_search_filters_rows() {
    let mut s = Sim::new();
    s.shell.app.ui.rail = Some(RailItem::Assets);
    s.shell.app.assets.query = "zzz".into();
    s.frame(vec![]);
    s.frame(vec![]);
    let entries = s.shell.app.local_components();
    assert!(!entries.is_empty());
    assert!(crate::panels::assets::filtered(&entries, "zzz").is_empty());
    assert_eq!(crate::panels::assets::filtered(&entries, "PRIMARY").len(), 1);
    assert_eq!(crate::panels::assets::filtered(&entries, "components").len(), 1, "matches the page name");
}

#[test]
fn alt_drag_duplicate_of_an_instance_stays_an_instance() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let inst = s.by_name("Get started");
    let main = s.by_name("Primary button");
    let c = center(s.app(), inst);
    s.mods = Modifiers::ALT;
    let a = s.screen(c.x, c.y);
    s.drag(a, a + Vec2::new(0.0, 90.0));
    s.mods = Modifiers::NONE;
    let insts = a11y_doc::instances_of(&s.app().doc, main);
    assert_eq!(insts.len(), 3, "the copy is a third instance");
    let copy = *insts.iter().find(|i| **i != inst && s.app().selection == vec![**i]).expect("copy selected");
    let n = s.app().doc.get(copy).unwrap();
    assert_eq!(n.component.source, Some(main));
    assert!(n.children.iter().all(|k| s.app().doc.get(*k).unwrap().component.source.is_some()));
    // The copy keeps following the main component.
    let main_bg = child_of(&s.app().doc, main, "Bg");
    s.shell.app.edit_nodes(&[main_bg], |n| n.opacity = 0.3);
    assert_eq!(s.app().doc.get(child_of(&s.app().doc, copy, "Bg")).unwrap().opacity, 0.3);
}

#[test]
fn context_menu_detaches_and_combines() {
    let mut s = Sim::new();
    let inst = s.by_name("Get started");
    let c = center(s.app(), inst);
    let p = s.screen(c.x, c.y - 10.0);
    s.right_click(p);
    assert_eq!(s.app().selection, vec![inst]);
    let at = s.app().ui.ctx_menu.expect("menu opens at the pointer");
    let labels = crate::panels::context::labels(s.app());
    let idx = labels.iter().position(|l| l == "Detach instance").unwrap();
    // Figma: an instance offers its own actions instead of "Create component".
    assert!(labels.contains(&"Go to main component".to_string()) && !labels.contains(&"Create component".to_string()));
    assert!(labels.contains(&"Paste to replace".to_string()) && labels.contains(&"Bring forward".to_string()));
    let _ = (at, idx);
    // the menu may shift to stay on screen: click the row where it was drawn
    let row = s.rect_of("menu-item-Detach instance");
    s.click(row.center());
    assert!(s.app().ui.ctx_menu.is_none());
    assert!(matches!(s.app().doc.get(inst).unwrap().kind, NodeKind::Frame(_)));
}

#[test]
fn combine_selection_builds_a_component_set() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let first = s.app().doc.get(main).unwrap().clone();
    s.shell.app.selection = vec![main];
    s.shell.app.duplicate_selection();
    let copy = s.shell.app.selection[0];
    assert_ne!(copy, main);
    s.shell.app.selection = vec![main, copy];
    s.shell.app.combine_selection_as_variants();
    let set = s.app().selection[0];
    let n = s.app().doc.get(set).unwrap();
    assert!(matches!(n.kind, NodeKind::ComponentSet(_)));
    assert_eq!(n.children.len(), 2);
    assert_eq!(s.app().doc.get(main).unwrap().parent, Some(set));
    assert!(s.app().doc.get(main).unwrap().name.contains('='));
    let _ = first;
    s.cmd_key(Key::Z);
    assert!(s.app().doc.get(set).is_none());
}

/// Adds a frame "Inner" (with a rectangle "Dot") inside the top-level "Welcome" frame.
fn nested_card(s: &mut Sim) -> (NodeId, NodeId) {
    let welcome = s.by_name("Welcome");
    let d = &mut s.shell.app.doc;
    let id = d.alloc_id();
    let mut f = a11y_doc::Node::frame(id, a11y_doc::Rect::new(24.0, 420.0, 200.0, 100.0));
    f.name = "Inner".into();
    let inner = d.insert(welcome, f).unwrap();
    let id = d.alloc_id();
    let mut r = a11y_doc::Node::rectangle(id, a11y_doc::Rect::new(10.0, 10.0, 40.0, 40.0));
    r.name = "Dot".into();
    let dot = d.insert(inner, r).unwrap();
    (inner, dot)
}

#[test]
fn clicks_select_layer_by_layer_like_figma() {
    let mut s = Sim::new();
    let (inner, dot) = nested_card(&mut s);
    // Welcome is at (120, 120): Dot covers (154, 550) to (194, 590) on the page.
    let on_dot = s.screen(170.0, 570.0);
    let welcome = s.by_name("Welcome");
    s.click(on_dot);
    assert_eq!(s.app().selection, vec![welcome], "a click picks the top-level frame first, never the frame inside it");
    s.click(on_dot);
    s.click(on_dot);
    assert_eq!(s.app().selection, vec![inner], "a double-click goes one level in");
    s.t += 1.0; // a pause, so the next two clicks are a fresh double-click
    s.click(on_dot);
    s.click(on_dot);
    assert_eq!(s.app().selection, vec![dot], "and one more level");
    // Once inside, a sibling of the selection is one click away.
    s.shell.app.selection = vec![inner];
    let hero = s.by_name("Hero");
    let on_hero = s.screen(300.0, 180.0);
    s.click(on_hero);
    assert_eq!(s.app().selection, vec![hero]);
}

#[test]
fn variants_are_added_from_the_canvas_plus_and_edited_as_current_variant() {
    let mut s = Sim::new();
    let (set, variant) = button_set(&mut s);
    s.shell.app.selection = vec![variant];
    assert_eq!(crate::panels::context::is_disabled(s.app(), "Add variant"), Some(false));
    let before = s.app().doc.get(set).unwrap().children.len();
    let (r, from) = crate::canvas::draw::add_variant_button(s.app(), s.app().canvas_rect).expect("+ under the set");
    assert_eq!(from, variant);
    s.click(r.center());
    let kids = s.app().doc.get(set).unwrap().children.clone();
    assert_eq!(kids.len(), before + 1);
    let new = *kids.last().unwrap();
    assert_eq!(s.app().selection, vec![new], "the new variant is selected");
    assert!(a11y_doc::variant_conflicts(&s.app().doc, new).is_empty());
    // Current variant: give the new variant the original's values and the conflict is flagged.
    let theirs = a11y_doc::parse_variant_name(&s.app().doc.get(variant).unwrap().name);
    for (k, v) in &theirs {
        s.shell.app.set_variant_value_of(new, k, v);
    }
    assert!(a11y_doc::variant_conflicts(&s.app().doc, new).contains(&variant));
    s.cmd_key(Key::Z);
    assert!(a11y_doc::variant_conflicts(&s.app().doc, new).is_empty(), "renaming is one undo step per edit");
}

#[test]
fn header_create_component_split_button_works_for_several_frames() {
    let mut s = Sim::with(Options { select: Some("Hero".into()), ..Default::default() });
    let hero = s.by_name("Hero");
    let parent = s.app().doc.get(hero).unwrap().parent.unwrap();
    let sibling = *s.app().doc.get(parent).unwrap().children.iter().find(|c| **c != hero).expect("a sibling");
    s.shell.app.selection = vec![hero, sibling];
    s.frame(vec![]);
    // The main half creates one component around both layers, in one undo step.
    s.click(s.rect_of("hdr:Create component").center());
    let comp = s.app().selection[0];
    assert!(matches!(s.app().doc.get(comp).unwrap().kind, NodeKind::Component(_)));
    assert_eq!(s.app().doc.get(hero).unwrap().parent, Some(comp));
    assert_eq!(s.app().doc.get(sibling).unwrap().parent, Some(comp));
    s.cmd_key(Key::Z);
    assert_eq!(s.app().doc.get(hero).unwrap().parent, Some(parent));
    assert!(s.app().doc.get(comp).is_none());
    // The chevron opens the three options; "Create multiple components" makes one each.
    s.shell.app.selection = vec![hero, sibling];
    s.frame(vec![]);
    s.click(s.rect_of("hdr:Create component menu").center());
    s.frame(vec![]);
    assert!(s.ctx.data(|d| d.get_temp::<bool>(egui::Id::new("hdr-create-component-menu"))).unwrap_or(false), "menu opens");
    s.shell.app.create_component();
    for id in [hero, sibling] {
        let c = s.app().doc.get(id).unwrap();
        let own = matches!(c.kind, NodeKind::Component(_)) || c.parent.is_some_and(|p| p != parent);
        assert!(own, "each layer becomes its own component");
    }
}

#[test]
fn component_configuration_saves_description_and_link_on_close() {
    let mut s = Sim::with(Options { select: Some("Primary button".into()), ..Default::default() });
    let main = s.by_name("Primary button");
    s.click(s.rect_of("hdr:Component configuration").center());
    assert!(s.app().ui.comp_dialog.is_some());
    s.frame(vec![]);
    s.click(s.rect_of("config-description").center());
    s.type_text("Use for the main action");
    s.click(s.rect_of("config-link").center());
    s.type_text("https://example.com/button");
    s.key(Key::Escape);
    s.frame(vec![]);
    assert!(s.app().ui.comp_dialog.is_none());
    let c = &s.app().doc.get(main).unwrap().component;
    assert_eq!(c.description, "Use for the main action");
    assert_eq!(c.doc_link, "https://example.com/button");
    // Instances show it under their header.
    let inst = s.by_name("Get started");
    assert_eq!(a11y_doc::component_description(&s.app().doc, inst).as_deref(), Some("Use for the main action"));
}

#[test]
fn multi_edit_variants_toggles_with_q_and_repeats_edits() {
    let mut s = Sim::new();
    let (set, variant) = button_set(&mut s);
    let other = *s.app().doc.get(set).unwrap().children.iter().find(|c| **c != variant).unwrap();
    let bg = child_of(&s.app().doc, variant, "Bg");
    let other_bg = child_of(&s.app().doc, other, "Bg");
    let page = s.app().doc.page_of(set).unwrap();
    s.shell.app.switch_page(page);
    s.shell.app.selection = vec![bg];
    s.frame(vec![]);
    // Off by default: only this variant changes.
    s.shell.app.edit_nodes(&[bg], |n| n.opacity = 0.4);
    assert_eq!(s.app().doc.get(other_bg).unwrap().opacity, 1.0);
    s.key(Key::Q);
    assert!(s.app().ui.multi_edit);
    s.frame(vec![]);
    assert!(s.rect_of("pill:multi").width() > 0.0, "the Multi-editing pill shows");
    s.shell.app.edit_nodes(&[bg], |n| n.opacity = 0.7);
    assert_eq!(s.app().doc.get(other_bg).unwrap().opacity, 0.7);
    s.key(Key::Q);
    assert!(!s.app().ui.multi_edit);
    // Q does nothing outside a component set.
    s.shell.app.selection.clear();
    s.key(Key::Q);
    assert!(!s.app().ui.multi_edit);
}

#[test]
fn go_to_main_shortcut_and_return_to_instance() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let inst = s.by_name("Get started");
    let main = s.by_name("Primary button");
    let page = s.app().page;
    s.mods = Modifiers { alt: true, ctrl: true, command: true, shift: true, ..Default::default() };
    s.key(Key::K);
    s.mods = Modifiers::NONE;
    assert_eq!(s.app().selection, vec![main]);
    s.frame(vec![]);
    s.click(s.rect_of("pill:return").center());
    assert_eq!(s.app().selection, vec![inst]);
    assert_eq!(s.app().page, page);
    assert!(s.app().ui.return_to.is_none());
}

#[test]
fn quick_insert_finds_and_inserts_a_component() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let before = a11y_doc::instances_of(&s.app().doc, main).len();
    s.mods = Modifiers { shift: true, ..Default::default() };
    s.key(Key::I);
    s.mods = Modifiers::NONE;
    assert!(s.app().ui.quick_insert.is_some());
    s.frame(vec![]);
    s.type_text("primary");
    s.frame(vec![]);
    s.click(s.rect_of("quick-insert-insert").center());
    assert!(s.app().ui.quick_insert.is_none());
    let insts = a11y_doc::instances_of(&s.app().doc, main);
    assert_eq!(insts.len(), before + 1);
    assert!(insts.contains(&s.app().selection[0]));
}

#[test]
fn wrap_in_new_slot_then_clear_and_reset_in_an_instance() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let bg = child_of(&s.app().doc, main, "Bg");
    s.shell.app.selection = vec![bg];
    assert!(s.app().can_wrap_in_slot());
    s.shell.app.wrap_in_new_slot();
    let slot = s.app().doc.get(bg).unwrap().parent.unwrap();
    assert!(s.app().doc.get(slot).unwrap().component.slot);
    assert!(s.app().doc.get(main).unwrap().component.props.iter().any(|p| matches!(p.kind, a11y_doc::PropKind::Slot(_))));
    assert!(s.app().ui.comp_dialog.is_some(), "the slot settings open");
    s.shell.app.ui.comp_dialog = None;
    let inst = s.by_name("Get started");
    let copy = *s.app().doc.get(inst).unwrap().children.iter().find(|c| s.app().doc.get(**c).unwrap().component.slot).expect("slot copy");
    s.shell.app.selection = vec![copy];
    s.shell.app.clear_slot(copy);
    assert!(s.app().doc.get(copy).unwrap().children.is_empty());
    assert!(s.app().doc.get(copy).unwrap().component.overrides.contains(&OverrideField::SlotContent));
    s.shell.app.reset_slot(copy);
    assert_eq!(s.app().doc.get(copy).unwrap().children.len(), 1);
}

#[test]
fn text_property_is_created_from_the_text_layer_control() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let label = child_of(&s.app().doc, main, "Label");
    s.shell.app.bind_prop(label, OverrideField::Characters, None);
    s.shell.app.selection = vec![label];
    s.frame(vec![]);
    s.frame(vec![]);
    let dd = s.rect_of("apply-prop:text");
    s.click(dd.center());
    // Component properties (header), Label, then Create property… after the separator.
    let at = dd.left_bottom() + Vec2::new(-180.0, 2.0);
    s.click(at + Vec2::new(40.0, theme::MENU_PADDING + theme::MENU_ITEM_HEIGHT * 2.5 + crate::widgets::menu::SEP_H));
    assert!(s.app().ui.comp_dialog.is_some());
    s.frame(vec![]);
    s.click(s.rect_of("prop-form-create").center());
    let bound = s.app().doc.get(label).unwrap().component.bindings.get(&OverrideField::Characters).cloned().expect("bound");
    assert!(s.app().doc.get(main).unwrap().component.props.iter().any(|p| p.name == bound && p.kind == a11y_doc::PropKind::Text));
}

#[test]
fn several_main_components_offer_combine_as_variants() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    s.shell.app.selection = vec![main];
    // Duplicating a main places an instance; detach it and make it a second main.
    s.shell.app.duplicate_selection();
    s.shell.app.detach_selection();
    s.shell.app.create_component();
    let copy = s.shell.app.selection[0];
    assert!(matches!(s.app().doc.get(copy).unwrap().kind, NodeKind::Component(_)));
    s.shell.app.selection = vec![main, copy];
    s.frame(vec![]);
    s.click(s.rect_of("combine-as-variants").center());
    assert!(a11y_doc::set_of_variant(&s.app().doc, main).is_some());
}

#[test]
fn one_click_add_variant_on_a_lone_component_makes_the_set_and_a_variant() {
    let mut s = Sim::with(Options { select: Some("Primary button".into()), ..Default::default() });
    let main = s.by_name("Primary button");
    assert!(a11y_doc::set_of_variant(&s.app().doc, main).is_none());
    s.click(s.rect_of("hdr:Add variant").center());
    let set = a11y_doc::set_of_variant(&s.app().doc, main).expect("a set around the component");
    assert_eq!(a11y_doc::components_of(&s.app().doc, set).len(), 2);
    let new = s.app().selection[0];
    assert_ne!(new, main);
    assert_eq!(a11y_doc::set_of_variant(&s.app().doc, new), Some(set));
    // One undo step removes both.
    s.cmd_key(Key::Z);
    assert!(a11y_doc::set_of_variant(&s.app().doc, main).is_none());
}

#[test]
fn instances_can_be_resized_from_the_panel() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let inst = s.by_name("Get started");
    let r = s.field_rect("w");
    s.click(r.center());
    s.cmd_key(Key::A);
    s.type_text("240");
    s.key(Key::Enter);
    assert_eq!(s.app().doc.get(inst).unwrap().size.x, 240.0);
}

#[test]
fn push_changes_to_main_and_reset_a_single_property() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let inst = s.by_name("Get started");
    let main = s.by_name("Primary button");
    // A property value changed on the instance gets a reset arrow.
    s.shell.app.set_instance_prop(inst, "Show icon", Some(PropValue::Bool(false)));
    s.frame(vec![]);
    s.click(s.rect_of("prop-reset:Show icon").center());
    assert!(!s.app().doc.get(inst).unwrap().component.values.contains_key("Show icon"));
    // Override the instance's background fill, then push it to the main.
    let bg = *s.app().doc.get(inst).unwrap().children.iter().find(|c| s.app().doc.get(**c).unwrap().name == "Bg").unwrap();
    let red = vec![Paint::solid(Color::rgb(255, 0, 0))];
    // (Instances lock styles, so set the override as an older file would carry it.)
    {
        let n = s.shell.app.doc.get_mut(bg).unwrap();
        n.fills = red.clone();
        n.component.overrides.insert(OverrideField::Fills);
    }
    let main_bg = child_of(&s.app().doc, main, "Bg");
    assert_ne!(s.app().doc.get(main_bg).unwrap().fills, red);
    s.shell.app.push_changes_to_main(inst);
    assert_eq!(s.app().doc.get(main_bg).unwrap().fills, red);
    assert!(s.app().doc.get(bg).unwrap().component.overrides.is_empty());
}

#[test]
fn simplify_all_instances_hides_inner_layers() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let inst = s.by_name("Get started");
    s.shell.app.layers.expanded.insert(inst);
    let page = s.app().doc.page_of(inst).unwrap();
    s.shell.app.switch_page(page);
    let rows = |s: &Sim| {
        crate::panels::layers::flatten(&s.app().doc, s.app().page, &s.app().layers.expanded).iter().any(|r| s.app().doc.get(r.id).unwrap().parent == Some(inst))
    };
    s.shell.app.layers.expanded.insert(inst);
    assert!(rows(&s));
    s.shell.app.set_simplify_instances(main, true);
    assert!(!rows(&s));
}

#[test]
fn asset_details_preview_inserts_linked_instance_and_undoes() {
    let mut s = Sim::new();
    s.shell.app.ui.rail = Some(RailItem::Assets);
    s.frame(vec![]);
    s.frame(vec![]);
    let main = s.by_name("Primary button");
    let count = a11y_doc::instances_of(&s.app().doc, main).len();
    s.click(s.rect_of("asset:Primary button").center());
    s.frame(vec![]);
    s.frame(vec![]);
    assert!(s.rect_of("asset-detail-preview").width() > 200.);
    s.click(s.rect_of("asset-detail-insert").center());
    let after = a11y_doc::instances_of(&s.app().doc, main);
    assert_eq!(after.len(), count + 1);
    assert!(after.contains(&s.app().selection[0]));
    s.cmd_key(Key::Z);
    assert_eq!(a11y_doc::instances_of(&s.app().doc, main).len(), count);
}

#[test]
fn mac_control_option_command_k_navigates_instead_of_creating() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let main = s.by_name("Primary button");
    let count = s.app().doc.nodes.len();
    s.mods = Modifiers { mac_cmd: true, command: true, ctrl: true, alt: true, ..Default::default() };
    s.key(Key::K);
    assert_eq!(s.app().selection, vec![main]);
    assert_eq!(s.app().doc.nodes.len(), count);
}

#[test]
fn quick_insert_reaches_beyond_eight_results() {
    let mut s = Sim::new();
    let page = s.app().page;
    for j in 0..14 {
        let d = &mut s.shell.app.doc;
        let id = d.alloc_id();
        let mut node = a11y_doc::Node::frame(id, a11y_doc::Rect::new(0., 0., 36., 36.));
        node.name = format!("Audit {j:02}");
        d.insert(page, node).unwrap();
        let cmd = a11y_doc::create_component(d, id);
        cmd.apply(d).unwrap();
    }
    s.shell.app.ui.quick_insert = Some("Audit".to_owned());
    s.frame(vec![]);
    s.frame(vec![]);
    for _ in 0..12 {
        s.key(Key::ArrowDown);
    }
    let row = s.rect_of("quick-insert:Audit 12");
    assert!(row.bottom() < s.rect_of("quick-insert-insert").top());
    s.key(Key::Enter);
    assert_eq!(a11y_doc::instance_component(s.app().doc.get(s.app().selection[0]).unwrap()), Some(s.by_name("Audit 12")));
}

#[test]
fn swap_keyboard_reaches_hidden_rows_and_undo_restores_source() {
    let mut s = Sim::with(Options { select: Some("Get started".into()), ..Default::default() });
    let inst = s.by_name("Get started");
    let original = s.by_name("Primary button");
    let page = s.app().page;
    for j in 0..14 {
        let d = &mut s.shell.app.doc;
        let id = d.alloc_id();
        let mut node = a11y_doc::Node::frame(id, a11y_doc::Rect::new(0., 0., 36., 36.));
        node.name = format!("Audit {j:02}");
        d.insert(page, node).unwrap();
        a11y_doc::create_component(d, id).apply(d).unwrap();
    }
    let target = s.by_name("Audit 12");
    crate::panels::comp_dialogs::open_swap(&mut s.shell.app, Rect::ZERO, inst, None);
    s.frame(vec![]);
    s.frame(vec![]);
    s.type_text("Aud");
    s.type_text("it");
    for _ in 0..12 {
        s.key(Key::ArrowDown);
    }
    let r = s.rect_of("swap:Audit 12");
    assert!(r.top() > s.rect_of("swap-search").bottom());
    s.key(Key::Enter);
    assert_eq!(s.app().main_of(inst), Some(target));
    s.cmd_key(Key::Z);
    assert_eq!(s.app().main_of(inst), Some(original));
}

#[test]
fn asset_preview_drag_places_one_instance() {
    let mut s = Sim::new();
    s.shell.app.ui.rail = Some(RailItem::Assets);
    s.frame(vec![]);
    s.frame(vec![]);
    let main = s.by_name("Primary button");
    let before = a11y_doc::instances_of(&s.app().doc, main).len();
    s.click(s.rect_of("asset:Primary button").center());
    s.frame(vec![]);
    s.frame(vec![]);
    s.drag(s.rect_of("asset-detail-preview").center(), s.screen(300., 820.));
    assert_eq!(a11y_doc::instances_of(&s.app().doc, main).len(), before + 1);
}

#[test]
fn instance_rename_is_blocked_until_detach() {
    let mut s = Sim::new();
    let inst = s.by_name("Get started");
    let bg = child_of(&s.app().doc, inst, "Bg");
    assert!(s.app().can_rename(s.by_name("Primary button")));
    for id in [inst, bg] {
        let original = s.app().doc.get(id).unwrap().name.clone();
        inspect_layers(&mut s, &[id]);
        assert_eq!(crate::panels::context::is_disabled(s.app(), "Rename"), Some(true));
        let name = s.rect_of(&format!("layer-name-{}", id.0)).center();
        s.click(name);
        s.click(name);
        assert!(s.app().layers.renaming.is_none());
        s.cmd_key(Key::R);
        assert!(s.app().layers.renaming.is_none());
        s.key(Key::F2);
        assert!(s.app().layers.renaming.is_none());
        s.click(s.rect_of("inspector-layer-name").center());
        if id == inst {
            assert!(s.app().ui.comp_dialog.is_some());
            s.key(Key::Escape);
        } else {
            assert!(!s.ctx.egui_wants_keyboard_input());
        }
        s.shell.app.rename(id, "Invalid");
        assert_eq!(s.app().doc.get(id).unwrap().name, original);
    }
    inspect_layers(&mut s, &[inst]);
    s.mods = ctrl_alt();
    s.key(Key::B);
    s.mods = Modifiers::NONE;
    assert!(s.app().can_rename(inst));
    s.shell.app.rename(inst, "Detached");
    assert_eq!(s.app().doc.get(inst).unwrap().name, "Detached");
    s.cmd_key(Key::Z);
    s.cmd_key(Key::Z);
    assert!(!s.app().can_rename(inst));
}
#[test]
fn instance_rename_blocks_slot_frames_and_bulk_edits() {
    let mut s = Sim::new();
    let (inst, slot) = button_with_slot(&mut s);
    s.shell.app.ui.comp_dialog = None;
    let child = child_of(&s.app().doc, slot, "Default");
    for id in [inst, slot, child] {
        assert!(!s.app().can_rename(id));
    }
    let app = &mut s.shell.app;
    app.find.open = true;
    app.find.query = "Get started".into();
    app.find.replacement = "New name".into();
    app.find_replace_all();
    assert_eq!(app.doc.get(inst).unwrap().name, "Get started");
}

#[test]
fn component_frame_rename_syncs_to_instance_and_undo() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let inst = s.by_name("Get started");
    let d = &mut s.shell.app.doc;
    let frame = d.alloc_id();
    let mut node = a11y_doc::Node::frame(frame, a11y_doc::Rect::new(0., 0., 48., 32.));
    node.name = "Inner frame".into();
    d.insert(main, node).unwrap();
    let cmd = a11y_doc::sync_instances(d, main);
    cmd.apply(d).unwrap();
    let copy = child_of(&s.app().doc, inst, "Inner frame");
    let page = s.app().doc.page_of(main).unwrap();
    s.shell.app.switch_page(page);
    inspect_layers(&mut s, &[frame]);
    s.cmd_key(Key::R);
    s.frame(vec![]);
    s.type_text("Content");
    s.key(Key::Enter);
    for id in [frame, copy] {
        assert_eq!(s.app().doc.get(id).unwrap().name, "Content");
    }
    assert!(!s.app().can_rename(copy));
    s.cmd_key(Key::Z);
    for id in [frame, copy] {
        assert_eq!(s.app().doc.get(id).unwrap().name, "Inner frame");
    }
}

#[test]
fn duplicating_a_main_component_places_an_instance_of_it() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let mains = s.app().doc.nodes.values().filter(|n| matches!(n.kind, NodeKind::Component(_))).count();
    s.shell.app.selection = vec![main];
    s.shell.app.duplicate_selection();
    let copy = s.shell.app.selection[0];
    assert_ne!(copy, main);
    assert!(matches!(s.app().doc.get(copy).unwrap().kind, NodeKind::Instance { component: Some(c), .. } if c == main));
    assert_eq!(s.app().doc.nodes.values().filter(|n| matches!(n.kind, NodeKind::Component(_))).count(), mains, "no second main");
    assert!(s.shell.app.undo());
    assert!(s.app().doc.get(copy).is_none());
}

#[test]
fn copy_paste_of_a_main_component_places_an_instance_of_it() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    s.shell.app.selection = vec![main];
    let text = s.shell.app.copy_selection().unwrap();
    s.shell.app.paste(Some(&text));
    let copy = s.shell.app.selection[0];
    assert!(matches!(s.app().doc.get(copy).unwrap().kind, NodeKind::Instance { component: Some(c), .. } if c == main));
}

#[test]
fn duplicating_a_variant_places_an_instance_next_to_its_set() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    s.shell.app.selection = vec![main];
    s.shell.app.add_variant_from(main);
    let set = a11y_doc::set_of_variant(&s.app().doc, main).expect("set");
    let before = s.app().doc.get(set).unwrap().children.len();
    let at = s.app().doc.world_transform(main);
    s.shell.app.selection = vec![main];
    s.shell.app.duplicate_selection();
    let copy = s.shell.app.selection[0];
    assert!(matches!(s.app().doc.get(copy).unwrap().kind, NodeKind::Instance { component: Some(c), .. } if c == main));
    assert_eq!(s.app().doc.get(copy).unwrap().parent, s.app().doc.get(set).unwrap().parent, "outside the set");
    assert_eq!(s.app().doc.get(set).unwrap().children.len(), before, "no new variant");
    let w = s.app().doc.world_transform(copy);
    assert!((w.tx - at.tx).abs() <= crate::theme::PASTE_OFFSET + 0.5 && (w.ty - at.ty).abs() <= crate::theme::PASTE_OFFSET + 0.5, "stays where the variant is");
}

#[test]
fn renaming_a_variant_layer_with_a_new_key_adds_a_property_to_the_set() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    s.shell.app.selection = vec![main];
    s.shell.app.add_variant_from(main);
    let set = a11y_doc::set_of_variant(&s.app().doc, main).expect("set");
    let name = s.app().doc.get(main).unwrap().name.clone();
    s.shell.app.rename(main, &format!("{name}, Type=Primary"));
    assert_eq!(s.app().doc.get(main).unwrap().name, format!("{name}, Type=Primary"));
    assert!(s.app().doc.get(set).unwrap().component.props.iter().any(|d| d.name == "Type"));
    for v in s.app().doc.get(set).unwrap().children.clone() {
        assert!(s.app().doc.get(v).unwrap().name.ends_with("Type=Primary"), "every variant gets the new property");
    }
    assert!(s.shell.app.undo());
    assert_eq!(s.app().doc.get(main).unwrap().name, name);
    assert!(!s.app().doc.get(set).unwrap().component.props.iter().any(|d| d.name == "Type"));
}

/// "Wrap": a new main component holding an instance of "Primary button"; plus one Wrap
/// instance on the page. Returns (button main, wrap main, nested button in main, wrap instance).
fn nested_wrap(s: &mut Sim) -> (NodeId, NodeId, NodeId, NodeId) {
    let button = s.by_name("Primary button");
    let page = s.app().page;
    let d = &mut s.shell.app.doc;
    let id = d.alloc_id();
    let mut f = a11y_doc::Node::frame(id, a11y_doc::Rect::new(2000.0, 2000.0, 240.0, 100.0));
    f.name = "Wrap".into();
    let wrap = d.insert(page, f).unwrap();
    let cmd = a11y_doc::create_instance(d, button, wrap, a11y_doc::Vec2::new(20.0, 20.0));
    cmd.apply(d).unwrap();
    let nested = *d.get(wrap).unwrap().children.last().unwrap();
    s.shell.app.selection = vec![wrap];
    s.shell.app.create_component();
    let wrap = s.app().selection[0];
    assert!(matches!(s.app().doc.get(wrap).unwrap().kind, NodeKind::Component(_)));
    let inst = s.shell.app.insert_instance(wrap, a11y_doc::Vec2::new(3000.0, 3000.0)).expect("wrap instance");
    (button, wrap, nested, inst)
}

fn nested_copy(s: &Sim, inst: NodeId) -> NodeId {
    *s.app()
        .doc
        .get(inst)
        .unwrap()
        .children
        .iter()
        .find(|c| matches!(s.app().doc.get(**c).unwrap().kind, NodeKind::Instance { .. }))
        .expect("nested instance copy")
}

#[test]
fn nested_instances_follow_their_main_through_both_levels() {
    let mut s = Sim::new();
    let (button, _wrap, nested, inst) = nested_wrap(&mut s);
    let bg_main = child_of(&s.app().doc, button, "Bg");
    let red = a11y_doc::Paint::solid(a11y_doc::Color::rgb(255, 0, 0));
    s.shell.app.edit_nodes(&[bg_main], |n| n.fills = vec![red.clone()]);
    let copy = nested_copy(&s, inst);
    for holder in [nested, copy] {
        let bg = child_of(&s.app().doc, holder, "Bg");
        assert_eq!(s.app().doc.get(bg).unwrap().fills, vec![red.clone()], "button main edit reaches nested copies");
    }
}

#[test]
fn nested_instance_text_override_in_an_outer_instance_survives_main_edits() {
    let mut s = Sim::new();
    let (button, wrap, _nested, inst) = nested_wrap(&mut s);
    let copy = nested_copy(&s, inst);
    s.shell.app.set_instance_prop(copy, "Label", Some(PropValue::Text("Nested label".into())));
    let label = child_of(&s.app().doc, copy, "Label");
    let text = |s: &Sim| match &s.app().doc.get(label).unwrap().kind {
        NodeKind::Text(t) => t.content.clone(),
        _ => String::new(),
    };
    assert_eq!(text(&s), "Nested label");
    // Edits to both mains keep the override.
    let bg_main = child_of(&s.app().doc, button, "Bg");
    s.shell.app.edit_nodes(&[bg_main], |n| n.opacity = 0.5);
    s.shell.app.edit_nodes(&[wrap], |n| n.opacity = 0.9);
    assert_eq!(text(&s), "Nested label");
}

#[test]
fn nested_instance_can_be_swapped_inside_an_outer_instance() {
    let mut s = Sim::new();
    let (_button, wrap, _nested, inst) = nested_wrap(&mut s);
    // A second component to swap to.
    let page = s.app().page;
    let d = &mut s.shell.app.doc;
    let id = d.alloc_id();
    let mut f = a11y_doc::Node::frame(id, a11y_doc::Rect::new(4000.0, 0.0, 80.0, 40.0));
    f.name = "Chip".into();
    let chip = d.insert(page, f).unwrap();
    s.shell.app.selection = vec![chip];
    s.shell.app.create_component();
    let chip = s.app().selection[0];
    let copy = nested_copy(&s, inst);
    s.shell.app.swap_instance(copy, chip);
    let copy = nested_copy(&s, inst);
    assert_eq!(a11y_doc::instance_component(s.app().doc.get(copy).unwrap()), Some(chip), "swap applies inside the outer instance");
    // and survives an edit of the outer main
    s.shell.app.edit_nodes(&[wrap], |n| n.opacity = 0.8);
    let copy = nested_copy(&s, inst);
    assert_eq!(a11y_doc::instance_component(s.app().doc.get(copy).unwrap()), Some(chip));
}

#[test]
fn exposed_nested_properties_edit_the_nested_instance_from_the_outer_one() {
    let mut s = Sim::new();
    let (_button, wrap, nested, inst) = nested_wrap(&mut s);
    s.shell.app.set_exposed(wrap, &[nested]);
    let copies = a11y_doc::exposed_copies(&s.app().doc, inst);
    assert_eq!(copies.len(), 1, "the outer instance lists the exposed nested instance");
    s.shell.app.set_instance_prop(copies[0], "Show icon", Some(PropValue::Bool(false)));
    let icon = child_of(&s.app().doc, copies[0], "Icon");
    assert!(!s.app().doc.get(icon).unwrap().visible);
}

#[test]
fn selecting_a_nested_instance_inside_an_instance_shows_its_properties() {
    let mut s = Sim::new();
    let (_button, _wrap, _nested, inst) = nested_wrap(&mut s);
    let copy = nested_copy(&s, inst);
    s.shell.app.selection = vec![copy];
    s.frame(vec![]);
    s.frame(vec![]);
    assert!(s.try_rect_of("hdr:Go to main component").is_some() || s.try_rect_of("swap-instance").is_some(), "instance header for the nested instance");
}

#[test]
fn component_sets_hug_their_variants_when_one_moves_or_grows() {
    let mut s = Sim::new();
    let (set, variant) = button_set(&mut s);
    let pad = a11y_engine::edit::SET_PADDING;
    let bounds = |s: &Sim| {
        let d = &s.app().doc;
        let kids = d.get(set).unwrap().children.clone();
        let x0 = kids.iter().map(|c| d.get(*c).unwrap().transform.tx).fold(f32::MAX, f32::min);
        let y0 = kids.iter().map(|c| d.get(*c).unwrap().transform.ty).fold(f32::MAX, f32::min);
        let x1 = kids.iter().map(|c| d.get(*c).unwrap().transform.tx + d.get(*c).unwrap().size.x).fold(f32::MIN, f32::max);
        let y1 = kids.iter().map(|c| d.get(*c).unwrap().transform.ty + d.get(*c).unwrap().size.y).fold(f32::MIN, f32::max);
        (x0, y0, x1, y1, d.get(set).unwrap().size)
    };
    let hugs = |s: &Sim| {
        let (x0, y0, x1, y1, size) = bounds(s);
        (x0 - pad).abs() < 0.5 && (y0 - pad).abs() < 0.5 && (size.x - (x1 + pad)).abs() < 0.5 && (size.y - (y1 + pad)).abs() < 0.5
    };
    // Move a variant far right, then past the left edge, then make it taller.
    let on_screen = |s: &Sim| s.app().doc.world_transform(variant).tx;
    s.shell.app.edit_nodes(&[variant], |n| n.transform.tx += 400.0);
    assert!(hugs(&s), "grows to the right");
    let target = on_screen(&s) - 900.0;
    s.shell.app.edit_nodes(&[variant], |n| n.transform.tx -= 900.0);
    assert!(hugs(&s), "moves its left edge");
    assert!((on_screen(&s) - target).abs() < 0.5, "the variant stays where it was put");
    s.shell.app.edit_nodes(&[variant], |n| n.size.y += 200.0);
    assert!(hugs(&s), "grows down");
    // One undo puts the move back, set size included.
    assert!(s.shell.app.undo());
    assert!(hugs(&s));
}

#[test]
fn renaming_property_1_in_a_variant_layer_renames_it_for_the_set() {
    let mut s = Sim::new();
    let page = s.app().page;
    let mut ids = Vec::new();
    for (i, name) in ["Frame 2", "Frame 3"].into_iter().enumerate() {
        let d = &mut s.shell.app.doc;
        let id = d.alloc_id();
        let mut f = a11y_doc::Node::frame(id, a11y_doc::Rect::new(3000.0 + i as f32 * 120.0, 3000.0, 74.0, 106.0));
        f.name = name.into();
        ids.push(d.insert(page, f).unwrap());
    }
    s.shell.app.selection = ids.clone();
    s.shell.app.combine_selection_as_variants();
    let set = s.app().selection[0];
    let v3 =
        s.app().doc.get(set).unwrap().children.iter().copied().find(|c| s.app().doc.get(*c).unwrap().name == "Property 1=Frame 3").expect("Property 1=Frame 3");
    s.shell.app.rename(v3, "ischecked=false");
    let variant_props: Vec<String> =
        s.app().doc.get(set).unwrap().component.props.iter().filter(|d| matches!(d.kind, a11y_doc::PropKind::Variant { .. })).map(|d| d.name.clone()).collect();
    assert_eq!(variant_props, vec!["ischecked".to_string()], "Property 1 is renamed, not joined by a second property");
    let mut names: Vec<String> = s.app().doc.get(set).unwrap().children.iter().map(|c| s.app().doc.get(*c).unwrap().name.clone()).collect();
    names.sort();
    assert_eq!(names, vec!["ischecked=Frame 2".to_string(), "ischecked=false".to_string()]);
}

#[test]
fn a_blocked_delete_offers_to_show_the_instances() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let uses = a11y_doc::instances_of(&s.app().doc, main);
    assert!(!uses.is_empty());
    s.shell.app.selection = vec![main];
    s.shell.app.delete_selection();
    assert!(s.app().doc.get(main).is_some(), "the used main stays");
    let action = s.app().toast.as_ref().and_then(|t| t.action);
    assert_eq!(action, Some(crate::app::ToastAction::ShowInstances(main)));
    // The toast button lists the instances like search results and shows the first.
    s.frame(vec![]);
    s.click(s.rect_of("toast-action").center());
    assert_eq!(s.app().find.instances_of, Some(main));
    assert_eq!(s.app().find.results.len(), uses.len());
    assert_eq!(s.app().selection.len(), 1);
    assert!(uses.contains(&s.app().selection[0]));
}

#[test]
fn select_instances_walks_through_pages_and_works_from_the_panel_and_menu() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    // Put one more instance on a second page.
    let page2 = s.shell.app.doc.alloc_id();
    let mut p = a11y_doc::Node::new(page2, NodeKind::Page { background: a11y_doc::Color::WHITE });
    p.name = "Second".into();
    s.shell.app.doc.nodes.insert(page2, p);
    s.shell.app.doc.pages.push(page2);
    let cmd = a11y_doc::create_instance(&mut s.shell.app.doc, main, page2, a11y_doc::Vec2::new(0.0, 0.0));
    cmd.apply(&mut s.shell.app.doc).unwrap();
    let pages = s.app().instances_by_page(main);
    assert!(pages.len() >= 2);
    let first_page = s.app().page;
    s.shell.app.select_instances_of(main);
    let p1 = s.app().page;
    assert!(s.app().selection.iter().all(|i| s.app().doc.page_of(*i) == Some(p1)));
    // Asked again: the next page with instances.
    s.shell.app.select_instances_of(main);
    assert_ne!(s.app().page, p1);
    assert!(s.app().selection.iter().all(|i| s.app().doc.page_of(*i) == Some(s.app().page)));
    // From the component panel: the protection note's link.
    s.shell.app.go_to_main_component(main);
    s.frame(vec![]);
    s.frame(vec![]);
    s.click(s.rect_of("select-instances").center());
    assert!(s.app().selection.iter().all(|i| a11y_doc::instance_component(s.app().doc.get(*i).unwrap()) == Some(main)));
    // From the right-click menu.
    s.shell.app.go_to_main_component(main);
    assert_eq!(crate::panels::context::is_disabled(s.app(), "Select all instances"), Some(false));
    let _ = first_page;
}

#[test]
fn deleting_a_page_cannot_orphan_instances_on_other_pages() {
    let mut s = Sim::new();
    let source = s.shell.app.add_page().unwrap();
    let main = s.shell.app.doc.alloc_id();
    let frame = a11y_doc::Node::frame(main, a11y_doc::Rect::new(0.0, 0.0, 120.0, 40.0));
    s.shell.app.doc.insert(source, frame).unwrap();
    s.shell.app.select_only(main);
    s.shell.app.create_component();
    let destination = s.shell.app.add_page().unwrap();
    let instance = s.shell.app.insert_instance(main, DV::ZERO).unwrap();
    assert_eq!(s.app().main_of(instance), Some(main));
    assert!(!a11y_doc::components_in_use(&s.app().doc, &[source]).is_empty());
    let deleted = s.shell.app.delete_page(source);
    assert!(s.app().doc.get(main).is_some(), "page deletion removed a main still used by a surviving instance");
    assert!(!deleted);
    assert_eq!(s.app().page, destination);
    assert_eq!(s.app().main_of(instance), Some(main));
    assert!(s.shell.app.delete_page(destination));
    assert!(s.app().doc.get(instance).is_none());
}

#[test]
fn blocked_cut_cannot_duplicate_a_used_main_on_paste() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    s.shell.app.select_only(main);
    let count = |s: &Sim| s.app().doc.nodes.values().filter(|n| matches!(n.kind, NodeKind::Component(_))).count();
    let before = count(&s);
    let clip = s.shell.app.cut_selection();
    assert!(s.app().doc.get(main).is_some());
    s.shell.app.selection.clear();
    s.shell.app.paste(clip.as_deref());
    assert_eq!(count(&s), before, "blocked cut incorrectly pastes a second independent main");
}

#[test]
fn create_component_names_count_up_and_instances_nest() {
    let mut s = Sim::new();
    // automatic names become "Component N", one above the highest in the file
    let a = s.by_name("Welcome");
    s.shell.app.doc.nodes.get_mut(&a).unwrap().name = "Frame 7".into();
    let first = s.app().next_component_name();
    s.shell.app.selection = vec![a];
    s.shell.app.create_single_component();
    let ca = s.app().selection[0];
    assert_eq!(s.app().doc.get(ca).unwrap().name, first);
    let n: u32 = first.trim_start_matches("Component ").parse().unwrap();
    assert_eq!(s.app().next_component_name(), format!("Component {}", n + 1));
    // a typed name is kept
    let hero = s.by_name("Hero");
    s.shell.app.selection = vec![hero];
    s.shell.app.create_single_component();
    let ch = s.app().selection[0];
    assert_eq!(s.app().doc.get(ch).unwrap().name, "Hero");
    // Figma: an instance is wrapped in the new component and stays an instance (nested)
    let inst = s.by_name("Get started");
    s.shell.app.selection = vec![inst];
    s.shell.app.create_single_component();
    let wrap = s.app().selection[0];
    assert!(matches!(s.app().doc.get(wrap).unwrap().kind, NodeKind::Component(_)));
    assert!(matches!(s.app().doc.get(inst).unwrap().kind, NodeKind::Instance { .. }), "still an instance");
    assert_eq!(s.app().doc.get(inst).unwrap().parent, Some(wrap));
}

#[test]
fn auto_layout_fill_hug_fixed_follow_figma() {
    use a11y_doc::{LayoutDirection, Sizing};
    let mut s = Sim::new();
    let welcome = s.by_name("Welcome");
    let kids: Vec<_> = s.app().doc.get(welcome).unwrap().children.iter().take(2).copied().collect();
    assert_eq!(kids.len(), 2);
    s.shell.app.selection = kids.clone();
    s.shell.app.toggle_auto_layout();
    let g = s.app().doc.get(kids[0]).unwrap().parent.unwrap();
    let al = |s: &Sim| s.app().doc.get(g).unwrap().kind.frame_props().unwrap().auto_layout.unwrap();
    let horizontal_primary = al(&s).direction == LayoutDirection::Horizontal;
    let hsizing = |s: &Sim| if horizontal_primary { al(s).primary_sizing } else { al(s).counter_sizing };
    let vsizing = |s: &Sim| if horizontal_primary { al(s).counter_sizing } else { al(s).primary_sizing };
    assert_eq!(hsizing(&s), Sizing::Hug);
    // a child filling the width turns the hugging parent Fixed on that axis
    crate::panels::properties::set_sizing(&mut s.shell.app, &[kids[0]], true, Sizing::Fill);
    assert_eq!(s.app().doc.get(kids[0]).unwrap().layout_child.horizontal, Sizing::Fill);
    assert_eq!(hsizing(&s), Sizing::Fixed);
    // hugging again turns that Fill child Fixed
    crate::panels::properties::set_sizing(&mut s.shell.app, &[g], true, Sizing::Hug);
    assert_eq!(hsizing(&s), Sizing::Hug);
    assert_eq!(s.app().doc.get(kids[0]).unwrap().layout_child.horizontal, Sizing::Fixed);
    // resizing a hugging frame by hand makes it Fixed
    assert_eq!(vsizing(&s), Sizing::Hug);
    let (size, t) = {
        let n = s.app().doc.get(g).unwrap();
        (n.size, n.transform)
    };
    let mut tx = crate::edit::Tx::new();
    crate::ops::apply_resize(&mut s.shell.app.doc, &mut tx.ed, g, a11y_doc::Vec2::new(size.x, size.y + 40.0), t, true);
    s.shell.app.run_tx(tx);
    assert_eq!(vsizing(&s), Sizing::Fixed);
    assert_eq!(hsizing(&s), Sizing::Hug, "the other axis keeps hugging");
}

#[test]
fn switching_a_variant_reflows_its_auto_layout_parent() {
    let mut s = Sim::new();
    let (set, primary) = button_set(&mut s);
    let other = *s.app().doc.get(set).unwrap().children.iter().find(|c| **c != primary).unwrap();
    // the other variant is "Secondary" and wider
    s.shell.app.set_variant_value_of(other, "Property 1", "Secondary");
    let w0 = s.app().doc.get(primary).unwrap().size.x;
    s.shell.app.doc.nodes.get_mut(&other).unwrap().size.x = w0 + 80.0;
    let inst = s.by_name("Get started");
    let parent = s.app().doc.get(inst).unwrap().parent.unwrap();
    let sib = *s.app().doc.get(parent).unwrap().children.iter().find(|c| **c != inst).unwrap();
    s.shell.app.selection = vec![inst, sib];
    s.shell.app.toggle_auto_layout();
    let row = s.app().doc.get(inst).unwrap().parent.unwrap();
    if let Some(al) = s.shell.app.doc.nodes.get_mut(&row).unwrap().kind.frame_props_mut().and_then(|f| f.auto_layout.as_mut()) {
        al.direction = a11y_doc::LayoutDirection::Horizontal;
    }
    s.shell.app.edit_nodes(&[row], |_| {});
    // the row is itself a main component (a nav bar holding the button), as in the report
    s.shell.app.selection = vec![row];
    s.shell.app.create_single_component();
    let defs = a11y_doc::prop_defs(&s.app().doc, primary);
    let def = defs.iter().find(|d| matches!(d.kind, a11y_doc::PropKind::Variant { .. })).expect("variant property").clone();
    let a11y_doc::PropKind::Variant { options } = &def.kind else { unreachable!() };
    let other_name = s.app().doc.get(other).unwrap().name.clone();
    let other_value = a11y_doc::parse_variant_name(&other_name).into_iter().find(|(k, _)| *k == def.name).map(|(_, v)| v).unwrap_or_else(|| options[1].clone());
    s.shell.app.set_instance_prop(inst, &def.name, Some(a11y_doc::PropValue::Variant(other_value)));
    let doc = &s.app().doc;
    let n = doc.get(inst).unwrap();
    assert!((n.size.x - (w0 + 80.0)).abs() < 0.5, "the instance took the wider variant's width: {}", n.size.x);
    // siblings sit after it, not under it
    let order = &doc.get(row).unwrap().children;
    let (a, b) = (order[0], order[1]);
    let (na, nb) = (doc.get(a).unwrap(), doc.get(b).unwrap());
    assert!(nb.transform.tx >= na.transform.tx + na.size.x - 0.5, "{} + {} > {}", na.transform.tx, na.size.x, nb.transform.tx);
}

#[test]
fn switching_a_nested_variant_inside_an_instance_reflows() {
    let mut s = Sim::new();
    let (set, primary) = button_set(&mut s);
    let other = *s.app().doc.get(set).unwrap().children.iter().find(|c| **c != primary).unwrap();
    s.shell.app.set_variant_value_of(other, "Property 1", "Secondary");
    let w0 = s.app().doc.get(primary).unwrap().size.x;
    s.shell.app.doc.nodes.get_mut(&other).unwrap().size.x = w0 + 80.0;
    let inst = s.by_name("Get started");
    let parent = s.app().doc.get(inst).unwrap().parent.unwrap();
    let sib = *s.app().doc.get(parent).unwrap().children.iter().find(|c| **c != inst).unwrap();
    s.shell.app.selection = vec![inst, sib];
    s.shell.app.toggle_auto_layout();
    let row = s.app().doc.get(inst).unwrap().parent.unwrap();
    if let Some(al) = s.shell.app.doc.nodes.get_mut(&row).unwrap().kind.frame_props_mut().and_then(|f| f.auto_layout.as_mut()) {
        al.direction = a11y_doc::LayoutDirection::Horizontal;
    }
    s.shell.app.edit_nodes(&[row], |_| {});
    s.shell.app.selection = vec![row];
    s.shell.app.create_single_component();
    let nav = s.app().selection[0];
    // an instance of the nav bar; switch the button inside it
    let at = a11y_doc::Vec2::new(0.0, 2000.0);
    let outer = s.shell.app.insert_instance(nav, at).unwrap();
    let nested = *s
        .app()
        .doc
        .get(outer)
        .unwrap()
        .children
        .iter()
        .find(|c| matches!(s.app().doc.get(**c).unwrap().kind, NodeKind::Instance { .. }))
        .expect("nested button");
    s.shell.app.set_instance_prop(nested, "Property 1", Some(a11y_doc::PropValue::Variant("Secondary".into())));
    let doc = &s.app().doc;
    let n = doc.get(nested).unwrap();
    assert!((n.size.x - (w0 + 80.0)).abs() < 0.5, "nested instance took the wider variant: {}", n.size.x);
    let order = &doc.get(outer).unwrap().children;
    let (na, nb) = (doc.get(order[0]).unwrap(), doc.get(order[1]).unwrap());
    assert!(nb.transform.tx >= na.transform.tx + na.size.x - 0.5, "{} + {} > {}", na.transform.tx, na.size.x, nb.transform.tx);
    let outer_w = doc.get(outer).unwrap().size.x;
    assert!(outer_w >= na.size.x + nb.size.x - 0.5, "the hugging outer instance grows: {outer_w}");
}

#[test]
fn locating_instances_works_like_search_results() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let n = s.app().instances_by_page(main).iter().map(|(_, l)| l.len()).sum::<usize>();
    assert!(n >= 1);
    s.shell.app.locate_instances(main);
    assert!(s.app().find.open && s.app().find.instances_of == Some(main));
    assert_eq!(s.app().find.results.len(), n);
    assert_eq!(s.app().find.current, Some(0));
    let first = s.app().find.results[0].node;
    assert_eq!(s.app().selection, vec![first], "the first instance is selected and shown");
    s.frame(vec![]);
    // stepping wraps through the list like search results
    // a locate-only panel: no replace row, no search options, no scope chip
    s.shell.app.find.show_replace = true;
    s.frame(vec![]);
    assert!(s.try_rect_of("find:search").is_some(), "the panel is drawn");
    assert!(s.try_rect_of("find:replace").is_none() && s.try_rect_of("find:scope").is_none());
    s.shell.app.find_step(1);
    assert_eq!(s.app().find.current, Some(if n > 1 { 1 } else { 0 }));
    s.shell.app.close_find();
    assert!(s.app().find.instances_of.is_none());
}

#[test]
fn editing_a_main_keeps_nested_instances_in_their_auto_layout_place() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let inst = s.by_name("Get started");
    let parent = s.app().doc.get(inst).unwrap().parent.unwrap();
    let sib = *s.app().doc.get(parent).unwrap().children.iter().find(|c| **c != inst).unwrap();
    s.shell.app.selection = vec![sib, inst];
    s.shell.app.toggle_auto_layout();
    let row = s.app().doc.get(inst).unwrap().parent.unwrap();
    if let Some(al) = s.shell.app.doc.nodes.get_mut(&row).unwrap().kind.frame_props_mut().and_then(|f| f.auto_layout.as_mut()) {
        al.direction = a11y_doc::LayoutDirection::Horizontal;
        al.padding = [32.0; 4];
    }
    // the button first, its sibling after it (like the nav's texts)
    {
        let kids = &mut s.shell.app.doc.nodes.get_mut(&row).unwrap().children;
        kids.sort_by_key(|c| if *c == inst { 0 } else { 1 });
    }
    s.shell.app.edit_nodes(&[row], |_| {});
    s.shell.app.selection = vec![row];
    s.shell.app.create_single_component();
    let nav = s.app().selection[0];
    let outer = s.shell.app.insert_instance(nav, a11y_doc::Vec2::new(0.0, 2000.0)).unwrap();
    let pos = |s: &Sim, root: NodeId| -> Vec<(f32, f32)> {
        s.app()
            .doc
            .get(root)
            .unwrap()
            .children
            .iter()
            .map(|c| {
                let n = s.app().doc.get(*c).unwrap();
                (n.transform.tx, n.size.x)
            })
            .collect()
    };
    let before_main = pos(&s, nav);
    let before_outer = pos(&s, outer);
    // edit the button's main component (a fill, then its size)
    s.shell.app.edit_nodes(&[main], |n| n.opacity = 0.9);
    assert_eq!(pos(&s, nav), before_main, "main nav keeps its layout");
    assert_eq!(pos(&s, outer), before_outer, "nav instance keeps its layout");
    let (sz, t) = {
        let n = s.app().doc.get(main).unwrap();
        (n.size, n.transform)
    };
    let mut tx = crate::edit::Tx::new();
    crate::ops::apply_resize(&mut s.shell.app.doc, &mut tx.ed, main, a11y_doc::Vec2::new(sz.x + 40.0, sz.y), t, true);
    s.shell.app.run_tx(tx);
    for root in [nav, outer] {
        let mut p = pos(&s, root);
        p.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for w in p.windows(2) {
            assert!(w[1].0 >= w[0].0 + w[0].1 - 0.5, "no overlap after the main grows: {p:?}");
        }
    }
}

#[test]
fn a_nested_instance_keeps_its_own_place_when_its_main_changes() {
    let mut s = Sim::new();
    let main = s.by_name("Primary button");
    let inst = s.by_name("Get started");
    let parent = s.app().doc.get(inst).unwrap().parent.unwrap();
    let sib = *s.app().doc.get(parent).unwrap().children.iter().find(|c| **c != inst).unwrap();
    s.shell.app.selection = vec![sib, inst];
    s.shell.app.toggle_auto_layout();
    let row = s.app().doc.get(inst).unwrap().parent.unwrap();
    s.shell.app.selection = vec![row];
    s.shell.app.create_single_component();
    let nav = s.app().selection[0];
    let outer = s.shell.app.insert_instance(nav, a11y_doc::Vec2::new(0.0, 2000.0)).unwrap();
    // the main sits "absolute" in its own parent; its instances must not inherit that
    s.shell.app.edit_nodes(&[main], |n| {
        n.layout_child.absolute = true;
        n.opacity = 0.8;
    });
    assert!(!s.app().doc.get(inst).unwrap().layout_child.absolute, "the instance in the nav stays in the flow");
    let nested = *s.app().doc.get(outer).unwrap().children.iter().find(|c| matches!(s.app().doc.get(**c).unwrap().kind, NodeKind::Instance { .. })).unwrap();
    assert!(!s.app().doc.get(nested).unwrap().layout_child.absolute, "and in the nav instance too");
    assert_eq!(s.app().doc.get(inst).unwrap().opacity, 0.8, "the real change still syncs");
}

#[test]
fn an_icon_used_inside_another_component_cannot_be_deleted() {
    let mut s = Sim::new();
    // an icon component of its own
    let hero = s.by_name("Hero");
    s.shell.app.selection = vec![hero];
    s.shell.app.create_single_component();
    let icon = s.app().selection[0];
    // used only inside another main component (next to its text)
    let button = s.by_name("Primary button");
    let cmd = a11y_doc::create_instance(&mut s.shell.app.doc, icon, button, a11y_doc::Vec2::new(0.0, 0.0));
    let mut tx = crate::edit::Tx::new();
    tx.trusted = true;
    tx.cmd(&mut s.shell.app.doc, cmd).unwrap();
    s.shell.app.run_tx(tx);
    assert!(a11y_doc::usage_count(&s.app().doc, icon) > 0);
    s.shell.app.selection = vec![icon];
    s.shell.app.delete_selection();
    assert!(s.app().doc.get(icon).is_some(), "the icon stays");
    let t = s.app().toast.as_ref().expect("a toast explains why");
    assert!(t.text.contains("used"), "{}", t.text);
    assert_eq!(t.action, Some(crate::app::ToastAction::ShowInstances(icon)), "with a CTA to locate the instances");
    // the CTA lists them like search results
    s.frame(vec![]);
    s.click(s.rect_of("toast-action").center());
    assert_eq!(s.app().find.instances_of, Some(icon));
    assert!(!s.app().find.results.is_empty());
}

#[test]
fn a_frame_drawn_over_frames_takes_them_in() {
    let mut s = Sim::new();
    let welcome = s.by_name("Welcome");
    let bb = crate::util::world_aabb(&s.app().doc, welcome);
    let world_before = s.app().doc.world_transform(welcome);
    // draw a bigger frame, starting inside Welcome and reaching past it on every side
    s.shell.app.tool = crate::canvas::tools::Tool::Frame;
    let a = s.screen(bb.x + 2.0, bb.y + 2.0);
    let a2 = s.screen(bb.x - 40.0, bb.y - 40.0);
    let b = s.screen(bb.x + bb.w + 40.0, bb.y + bb.h + 40.0);
    let _ = a;
    s.drag(a2, b);
    let f = s.app().selection[0];
    assert!(matches!(s.app().doc.get(f).unwrap().kind, NodeKind::Frame(_)));
    assert_eq!(s.app().doc.get(welcome).unwrap().parent, Some(f), "the covered frame moved inside the new one");
    let after = s.app().doc.world_transform(welcome);
    assert!((after.tx - world_before.tx).abs() < 0.01 && (after.ty - world_before.ty).abs() < 0.01, "and stayed where it was");
    // one undo puts it back
    s.cmd_key(Key::Z);
    assert_ne!(s.app().doc.get(welcome).unwrap().parent, Some(f));
}

#[test]
fn adding_auto_layout_keeps_no_padding() {
    let mut s = Sim::new();
    let welcome = s.by_name("Welcome");
    let kids: Vec<_> = s.app().doc.get(welcome).unwrap().children.iter().take(2).copied().collect();
    s.shell.app.selection = kids.clone();
    s.shell.app.toggle_auto_layout();
    let g = s.app().doc.get(kids[0]).unwrap().parent.unwrap();
    assert_eq!(s.app().doc.get(g).unwrap().kind.frame_props().unwrap().auto_layout.unwrap().padding, [0.0; 4]);
}

#[test]
fn layers_inside_a_main_component_select_in_purple() {
    let mut s = Sim::with(Options { select: Some("Hero".into()), ..Default::default() });
    let hero = s.by_name("Hero");
    assert_eq!(crate::canvas::draw::sel_color(s.app(), hero), crate::theme::CANVAS_SELECTION);
    s.mods = ctrl_alt();
    s.key(Key::K);
    s.mods = Modifiers::NONE;
    // Hero now sits inside the main component: its outline, handles and size badge turn purple
    assert_eq!(crate::canvas::draw::sel_color(s.app(), hero), crate::theme::CANVAS_COMPONENT);
}
