//! A nested instance made with the scale tool (`uniformScaleFactor`) keeps its
//! scale when an instance override or property swaps it to another component.
//! Hand-written kiwi-shaped JSON; nothing here comes from a real file.

use a11y_doc::*;
use a11y_fig::import_fig_node_changes;
use serde_json::{json, Value};

fn g(s: u64, l: u64) -> Value {
    json!({"sessionID": s, "localID": l})
}

fn node(id: (u64, u64), parent: (u64, u64), pos: &str, ty: &str, name: &str, extra: Value) -> Value {
    let mut v = json!({
        "guid": g(id.0, id.1), "parentIndex": {"guid": g(parent.0, parent.1), "position": pos},
        "type": ty, "name": name, "phase": "CREATED", "visible": true, "opacity": 1.0,
        "size": {"x": 20.0, "y": 20.0},
        "transform": {"m00": 1.0, "m01": 0.0, "m02": 0.0, "m10": 0.0, "m11": 1.0, "m12": 0.0}
    });
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn glyph(id: (u64, u64), parent: (u64, u64), name: &str) -> Value {
    node(
        id,
        parent,
        "a",
        "ROUNDED_RECTANGLE",
        name,
        json!({"size": {"x": 10.0, "y": 10.0}, "transform": {"m00": 1.0, "m01": 0.0, "m02": 4.0, "m10": 0.0, "m11": 1.0, "m12": 4.0}}),
    )
}

fn fixture() -> Value {
    // "Card" nests "Icon A" scaled 2x; "Card 1" swaps that slot to "Icon B".
    json!([
        node((0, 0), (0, 0), "!", "DOCUMENT", "Document", json!({})),
        node((0, 1), (0, 0), "a", "CANVAS", "Page", json!({})),
        node((5, 1), (0, 1), "a", "SYMBOL", "Icon A", json!({})),
        glyph((5, 11), (5, 1), "Glyph"),
        node((5, 2), (0, 1), "b", "SYMBOL", "Icon B", json!({})),
        glyph((5, 21), (5, 2), "Dot"),
        node((5, 3), (0, 1), "c", "SYMBOL", "Card", json!({"size": {"x": 100.0, "y": 40.0}})),
        node(
            (5, 4),
            (5, 3),
            "a",
            "INSTANCE",
            "slot",
            json!({"size": {"x": 40.0, "y": 40.0}, "symbolData": {"symbolID": g(5, 1), "uniformScaleFactor": 2.0, "symbolOverrides": []}}),
        ),
        node(
            (1, 1),
            (0, 1),
            "d",
            "INSTANCE",
            "Card 1",
            json!({"size": {"x": 100.0, "y": 40.0}, "symbolData": {"symbolID": g(5, 3), "symbolOverrides": [
                {"guidPath": {"guids": [g(5, 4)]}, "overriddenSymbolID": g(5, 2)}]}}),
        ),
        node((1, 2), (0, 1), "e", "INSTANCE", "Card 2", json!({"size": {"x": 100.0, "y": 40.0}, "symbolData": {"symbolID": g(5, 3)}})),
    ])
}

fn find<'a>(doc: &'a Document, name: &str) -> &'a Node {
    doc.nodes.values().find(|n| n.name == name).unwrap_or_else(|| panic!("no node {name}"))
}

fn child<'a>(doc: &'a Document, n: &Node, name: &str) -> &'a Node {
    n.children.iter().map(|c| doc.get(*c).unwrap()).find(|c| c.name == name).unwrap_or_else(|| panic!("{} has no child {name}", n.name))
}

#[test]
fn swapped_nested_instance_keeps_its_scale() {
    let doc = import_fig_node_changes(&fixture(), "t").unwrap();
    // Unswapped: the slot shows Icon A at 2x.
    let glyph = child(&doc, child(&doc, find(&doc, "Card 2"), "slot"), "Glyph");
    assert_eq!(glyph.size, Vec2::new(20.0, 20.0));
    // Swapped to Icon B: still 2x.
    let dot = child(&doc, child(&doc, find(&doc, "Card 1"), "slot"), "Dot");
    assert_eq!(dot.size, Vec2::new(20.0, 20.0), "the swap rebuilt the slot without its scale");
    assert_eq!(dot.transform.apply(Vec2::new(0.0, 0.0)), Vec2::new(8.0, 8.0));
}

#[test]
fn imported_component_slot_keeps_its_editable_children() {
    for (ty, extra) in [("SLOT", json!({})), ("FRAME", json!({"isSlot": true, "resizeToFit": true}))] {
        let doc = import_fig_node_changes(
            &json!([
                node((0, 0), (0, 0), "a", "DOCUMENT", "Document", json!({})),
                node((0, 1), (0, 0), "a", "CANVAS", "Page", json!({})),
                node((1, 1), (0, 1), "a", "INSTANCE", "Description", json!({})),
                node((1, 2), (1, 1), "a", ty, "Items", {
                    let mut layout = extra;
                    layout["stackMode"] = json!("VERTICAL");
                    layout["stackSpacing"] = json!(7.0);
                    layout["frameMaskDisabled"] = json!(true);
                    layout
                }),
                node((1, 3), (1, 2), "a", "TEXT", "Note", json!({"textData": {"characters": "Custom note"}})),
            ]),
            "Slot fixture",
        )
        .unwrap();
        let slot = child(&doc, find(&doc, "Description"), "Items");
        let frame = slot.kind.frame_props().unwrap();
        assert!(!frame.clips_content);
        assert_eq!(frame.auto_layout.unwrap().item_spacing, 7.0);
        let note = child(&doc, slot, "Note");
        assert_eq!(note.kind.any_text().unwrap().content, "Custom note");
    }
}

#[test]
fn nested_assignment_changes_only_the_addressed_instance() {
    let mut changes = fixture();
    let rows = changes.as_array_mut().unwrap();
    let label = g(7, 1);
    rows[2]["componentPropDefs"] = json!([{"id": label, "type": "TEXT", "name": "Label"}]);
    rows[3]["type"] = json!("TEXT");
    rows[3]["textData"] = json!({"characters": "Default"});
    rows[3]["componentPropRefs"] = json!([{"defID": label, "componentPropNodeField": "TEXT_DATA"}]);
    rows[8]["symbolData"]["symbolOverrides"] = json!([{
        "guidPath": {"guids": [g(5, 4)]},
        "componentPropAssignments": [{"defID": label, "value": {"textValue": {"characters": "Custom note"}}}]
    }]);
    let doc = import_fig_node_changes(&changes, "Nested notes").unwrap();
    for (name, expected) in [("Card 1", "Custom note"), ("Card 2", "Default")] {
        let nested = child(&doc, find(&doc, name), "slot");
        assert_eq!(child(&doc, nested, "Glyph").kind.any_text().unwrap().content, expected);
    }
}

#[test]
fn cropped_image_keeps_its_source_window_through_round_trip() {
    let mut changes = fixture();
    changes[3]["fillPaints"] = json!([{
        "type": "IMAGE", "image": {"hash": "card"}, "imageScaleMode": "STRETCH",
        "transform": {"m00": 0.5, "m01": 0.0, "m02": 0.25, "m10": 0.0, "m11": 1.0, "m12": 0.0}
    }]);
    let doc = import_fig_node_changes(&changes, "Cropped screenshot").unwrap();
    let json = a11y_fig::export_rest_json(&doc).to_string();
    let reopened = a11y_fig::import_rest_json(&json).unwrap();
    for doc in [&doc, &reopened] {
        let glyph = child(doc, find(doc, "Icon A"), "Glyph");
        let PaintKind::Image { scale_mode, .. } = &glyph.fills[0].kind else { panic!("missing image") };
        let transform = scale_mode.image_to_local(Vec2::new(100.0, 100.0), Vec2::new(400.0, 100.0)).unwrap();
        assert_eq!(transform.apply(Vec2::new(100.0, 0.0)), Vec2::new(0.0, 0.0));
        assert_eq!(transform.apply(Vec2::new(300.0, 100.0)), Vec2::new(100.0, 100.0));
    }
}

#[test]
fn detached_slot_uses_assigned_children_at_their_resolved_size() {
    let prop = g(7, 1);
    let assignment = |id| json!([{"defID":prop, "value":{}, "varValue":{"value":{"slotContentIdValue":{"guid":g(4,id)}}}}]);
    let changes = json!([
        node((0, 0), (0, 0), "!", "DOCUMENT", "Doc", json!({})),
        node((0, 1), (0, 0), "a", "CANVAS", "Page", json!({})),
        node((1, 1), (0, 1), "a", "SYMBOL", "Description", json!({"componentPropDefs":[{"id":prop,"name":"Items","type":"SLOT"}]})),
        node((1, 2), (1, 1), "a", "FRAME", "Items", json!({"componentPropRefs":[{"componentPropNodeField":"SLOT_CONTENT_ID","defID":prop}]})),
        node((1, 3), (1, 2), "a", "TEXT", "Template", json!({})),
        node(
            (2, 1),
            (0, 1),
            "b",
            "INSTANCE",
            "Custom",
            json!({"symbolData":{"symbolID":g(1,1),"uniformScaleFactor":0.5},"componentPropAssignments":assignment(1)})
        ),
        node((2, 2), (0, 1), "c", "INSTANCE", "Empty", json!({"symbolData":{"symbolID":g(1,1)},"componentPropAssignments":assignment(2)})),
        node((2, 3), (0, 1), "d", "INSTANCE", "Unresolved", json!({"symbolData":{"symbolID":g(1,1)},"componentPropAssignments":assignment(99)})),
        node((4, 1), (0, 1), "e", "FRAME", "Assigned", json!({"isSlotContent":true,"size":{"x":55.0,"y":12.0},"stackMode":"VERTICAL"})),
        node((4, 2), (0, 1), "f", "FRAME", "Empty content", json!({"isSlotContent":true})),
        node((4, 3), (4, 1), "a", "INSTANCE", "Item", json!({"symbolData":{"symbolID":g(5,1)}})),
        node((5, 1), (0, 1), "g", "SYMBOL", "Item component", json!({})),
        node((5, 2), (5, 1), "a", "TEXT", "Heading", json!({"textData":{"characters":"Custom heading"}}))
    ]);
    let doc = import_fig_node_changes(&changes, "Slots").unwrap();
    let items = |name| child(&doc, find(&doc, name), "Items");
    let custom = items("Custom");
    assert_eq!(custom.children.len(), 1);
    assert_eq!(custom.size, Vec2::new(55.0, 12.0));
    let heading = child(&doc, child(&doc, custom, "Item"), "Heading");
    assert_eq!(heading.kind.any_text().unwrap().content, "Custom heading");
    assert!(items("Empty").children.is_empty());
    child(&doc, items("Unresolved"), "Template");
    child(&doc, items("Description"), "Template");
}
