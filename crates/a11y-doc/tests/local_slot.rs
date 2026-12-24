#[test]
fn local_editor_slot_can_be_opened() {
    let mut data = serde_json::to_value(a11y_doc::ComponentLink::default()).unwrap();
    data["slot"] = serde_json::json!({"min_children":0,"max_children":null,"stretch":false,"show_empty":true,"preferred_only":false,"preferred":[]});
    let link: a11y_doc::ComponentLink = serde_json::from_value(data).unwrap();
    assert!(link.slot);
}

#[test]
fn migrated_slot_keeps_settings_and_custom_contents_across_save() {
    use a11y_doc::*;
    let mut d = Document::new("slots");
    let page = d.add_page("Page");
    let main = d.alloc_id();
    d.insert(page, Node::frame(main, Rect::new(0., 0., 200., 200.))).unwrap();
    create_component(&mut d, main).apply(&mut d).unwrap();
    let frame = d.alloc_id();
    d.insert(main, Node::frame(frame, Rect::new(0., 0., 100., 100.))).unwrap();
    create_instance(&mut d, main, page, Vec2::ZERO).apply(&mut d).unwrap();
    let instance = d.get(page).unwrap().children[1];
    let copy = d.get(instance).unwrap().children[0];
    let child = d.alloc_id();
    d.insert(copy, Node::rectangle(child, Rect::new(0., 0., 10., 10.))).unwrap();
    let mut data = serde_json::to_value(&d).unwrap();
    for id in [frame, copy] {
        let mut link = serde_json::to_value(&d.get(id).unwrap().component).unwrap();
        link["slot"] = serde_json::json!({"min_children":1,"max_children":3,"stretch":true,"show_empty":true,"preferred_only":true,"preferred":[main]});
        link["slot_overridden"] = serde_json::json!(id == copy);
        data["nodes"][id.0.to_string()]["component"] = link;
    }
    let loaded = Document::from_json(&data.to_string()).unwrap();
    let saved = Document::from_json(&loaded.to_json().unwrap()).unwrap();
    assert_eq!(saved.get(main).unwrap().component.props.len(), 1);
    let PropKind::Slot(settings) = slot_prop_of(&saved, copy).unwrap().kind else { panic!() };
    assert_eq!((settings.min_layers, settings.max_layers), (Some(1), Some(3)));
    assert!(settings.fill_counter_axis && settings.preferred_only && !settings.empty_by_default);
    assert_eq!(settings.preferred, vec![main]);
    assert!(saved.get(copy).unwrap().component.overrides.contains(&OverrideField::SlotContent));
    assert_eq!(saved.get(copy).unwrap().children, vec![child]);
}
