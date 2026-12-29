use crate::{edit::Edit, layout};
use a11y_doc::*;
pub fn apply_resize(doc: &mut Document, ed: &mut Edit, id: NodeId, size: Vec2, transform: Affine, relayout: bool) {
    let Some((old, old_transform)) = doc.get(id).map(|n| (n.size, n.transform)) else { return };
    let parent_al = doc.get(id).and_then(|n| n.parent).and_then(|p| doc.get(p)).and_then(|p| p.kind.frame_props()).is_some_and(|f| f.auto_layout.is_some());
    if let Some(n) = ed.node(doc, id) {
        n.size = size;
        n.transform = transform;
        let (dw, dh) = ((size.x - old.x).abs() > 0.01, (size.y - old.y).abs() > 0.01);
        if let NodeKind::Text(t) = &mut n.kind {
            // Figma: dragging the width of auto-width text wraps it (auto height); changing
            // the height fixes the box.
            t.auto_resize = match t.auto_resize {
                TextAutoResize::WidthAndHeight if dh => TextAutoResize::None,
                TextAutoResize::WidthAndHeight if dw => TextAutoResize::Height,
                TextAutoResize::Height if dh => TextAutoResize::None,
                other => other,
            };
        }
        // Figma: resizing by hand makes the axis Fixed, whether it hugged its content or
        // filled its auto-layout parent.
        if let Some(al) = n.kind.frame_props_mut().and_then(|f| f.auto_layout.as_mut()) {
            let primary_h = al.direction == LayoutDirection::Horizontal;
            for (changed, horizontal) in [(dw, true), (dh, false)] {
                if changed {
                    let target = if horizontal == primary_h { &mut al.primary_sizing } else { &mut al.counter_sizing };
                    if *target == Sizing::Hug {
                        *target = Sizing::Fixed;
                    }
                }
            }
        }
        if parent_al {
            if dw && n.layout_child.horizontal == Sizing::Fill {
                n.layout_child.horizontal = Sizing::Fixed;
            }
            if dh && n.layout_child.vertical == Sizing::Fill {
                n.layout_child.vertical = Sizing::Fixed;
            }
        }
    }
    // a table scales its columns and rows with it
    if matches!(doc.get(id).map(|n| &n.kind), Some(NodeKind::Table(_))) {
        crate::table::scale_table(doc, ed, id, size);
        if relayout {
            layout::relayout_up(doc, ed, id);
        }
        return;
    }
    // a section's content stays where it is on the board when the section grows or shrinks
    if matches!(doc.get(id).map(|n| &n.kind), Some(NodeKind::BoardSection(_))) {
        keep_children_in_place(doc, ed, id, old_transform);
    }
    if doc.get(id).map(|n| n.kind.is_container()).unwrap_or(false) {
        layout::apply_constraints(doc, ed, id, old, size);
        layout::layout_node(doc, ed, id);
    }
    if relayout {
        layout::relayout_up(doc, ed, id);
    }
}

/// After the box of `id` moved from `old` (its transform before the edit) to its current transform,
/// re-expresses the children so they keep their place on the board.
fn keep_children_in_place(doc: &mut Document, ed: &mut Edit, id: NodeId, old: Affine) {
    let Some(n) = doc.get(id) else { return };
    let Some(inv) = n.transform.invert() else { return };
    let delta = inv * old;
    if delta.tx.abs() < 1e-4 && delta.ty.abs() < 1e-4 && (delta.a - 1.0).abs() < 1e-5 && (delta.d - 1.0).abs() < 1e-5 {
        return;
    }
    for c in n.children.clone() {
        if let Some(k) = ed.node(doc, c) {
            k.transform = delta * k.transform;
        }
    }
}
