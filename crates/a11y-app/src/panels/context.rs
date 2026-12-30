//! Right-click context menu for the selection (canvas and layers).

use super::menus::{self, Action};
use crate::app::App;
use crate::widgets::menu::{popup_tree, MenuItem, TreeResult};
use a11y_doc::find::MatchCriteria;
use a11y_doc::NodeKind;
use egui::{Context, Id};

/// A menu entry: leaves run `act`; entries with `kids` open a submenu.
struct Entry {
    item: MenuItem,
    act: Option<Action>,
    kids: Vec<(MenuItem, Action)>,
}

fn leaf(item: MenuItem, act: Action) -> Entry {
    Entry { item, act: Some(act), kids: vec![] }
}

/// The "Select" submenu: structural selection and the "same ..." family.
fn select_submenu(has: bool) -> Entry {
    let same = |label: &str, c: MatchCriteria| (MenuItem::new(label).disabled(!has), Action::SelectSame(c));
    let mut kids = vec![
        (MenuItem::new("Select children").shortcut("Enter").disabled(!has), Action::SelectChildren),
        (MenuItem::new("Select parent").shortcut("Shift+Enter").disabled(!has), Action::SelectParent),
        (MenuItem::new("Select inverse").shortcut("Ctrl+Shift+A"), Action::SelectInverse),
        (MenuItem::new("Select matching layers").shortcut("Ctrl+Alt+A").disabled(!has).sep(), Action::SelectMatching),
    ];
    kids.extend([
        same("Select all with same fill", MatchCriteria::Fill),
        same("Select all with same stroke", MatchCriteria::Stroke),
        same("Select all with same effect", MatchCriteria::Effect),
        same("Select all with same font", MatchCriteria::Font),
        same("Select all with same instance", MatchCriteria::Instance),
    ]);
    Entry { item: MenuItem::new("Select").disabled(!has).sep(), act: None, kids }
}

/// Platform shortcut text: macOS symbols or Ctrl/Alt words.
fn key(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

/// Layers under the right-click point, topmost first (Figma's "Select layer" submenu).
fn layers_at(app: &App) -> Vec<a11y_doc::NodeId> {
    let Some(at) = app.ui.ctx_menu else { return vec![] };
    if !app.canvas_rect.contains(at) {
        return vec![];
    }
    let p = app.view.to_page(app.canvas_rect.min, at);
    fn rec(doc: &a11y_doc::Document, id: a11y_doc::NodeId, p: a11y_doc::Vec2, out: &mut Vec<a11y_doc::NodeId>) {
        let Some(n) = doc.get(id) else { return };
        for c in n.children.iter().rev() {
            let Some(k) = doc.get(*c) else { continue };
            if !k.visible || !crate::util::world_aabb(doc, *c).contains(p) {
                continue;
            }
            // children paint above their parent
            rec(doc, *c, p, out);
            out.push(*c);
        }
    }
    let mut out = Vec::new();
    rec(&app.doc, app.page, p, &mut out);
    out.truncate(12);
    out
}

/// Entries given the current selection, in Figma UI3's order: clipboard, select, order,
/// structure, auto layout and components, plugins, visibility, flips, page and delete.
fn entries(app: &App) -> Vec<Entry> {
    let has = !app.selection.is_empty();
    if !has && !app.is_board() && !app.is_deck() {
        return canvas_entries(app);
    }
    let ro = app.read_only();
    let one = match app.selection.as_slice() {
        [id] => app.doc.get(*id),
        _ => None,
    };
    let insts = app.selected_instances();
    let has_inst = !insts.is_empty();
    let kind_of = |f: fn(&NodeKind) -> bool| app.selection.iter().any(|id| app.doc.get(*id).is_some_and(|n| f(&n.kind)));
    let any_group = kind_of(|k| matches!(k, NodeKind::Group));
    let any_frame = kind_of(|k| matches!(k, NodeKind::Frame(_)));
    let any_section = kind_of(|k| matches!(k, NodeKind::Section));
    let is_text = one.is_some_and(|n| matches!(n.kind, NodeKind::Text(_)));
    let is_main = one.is_some_and(|n| matches!(n.kind, NodeKind::Component(_) | NodeKind::ComponentSet(_)));
    let has_al = one.and_then(|n| n.kind.frame_props()).is_some_and(|f| f.auto_layout.is_some());
    let can_create = app
        .selection
        .iter()
        .any(|id| app.doc.get(*id).is_some_and(|n| !matches!(n.kind, NodeKind::Component(_) | NodeKind::ComponentSet(_) | NodeKind::Page { .. })));
    let can_mark = app.selection.iter().any(|id| crate::dev::markable(app, *id));
    let has_status = app.selection.iter().any(|id| app.doc.get(*id).is_some_and(|n| n.dev.status.is_some()));
    let has_clip = app.clip.is_some();

    // ---- clipboard
    let mut copy_as: Vec<(MenuItem, Action)> = Vec::new();
    // Figma: "Copy as text" first, for anything holding text.
    let has_text = one.is_some_and(|n| !super::export::text_of(&app.doc, n.id).is_empty());
    if has_text {
        copy_as.push((MenuItem::new("Copy as text"), Action::CopyFormat(super::export::CopyKind::Text)));
    }
    for (kind, label) in super::export::COPY_ITEMS.iter() {
        let sc = if matches!(kind, super::export::CopyKind::Png) { key("⇧⌘C", "Ctrl+Shift+C") } else { "" };
        copy_as.push((MenuItem::new(*label).shortcut(sc).disabled(one.is_none()), Action::CopyFormat(*kind)));
    }
    if let Some(last) = copy_as.last_mut() {
        last.0 = last.0.clone().sep();
    }
    copy_as.push((MenuItem::new("Copy properties").shortcut(key("⌥⌘C", "Ctrl+Alt+C")).disabled(one.is_none()), Action::CopyProperties));
    copy_as.push((
        MenuItem::new("Paste properties").shortcut(key("⌥⌘V", "Ctrl+Alt+V")).disabled(ro || app.ui.copied_appearance.is_none()),
        Action::PasteProperties,
    ));
    let mut list = vec![
        leaf(MenuItem::new("Copy").shortcut(key("⌘C", "Ctrl+C")), Action::Copy),
        leaf(MenuItem::new("Paste here").disabled(ro || !has_clip), Action::PasteHere),
        leaf(MenuItem::new("Paste to replace").shortcut(key("⇧⌘R", "Ctrl+Shift+R")).disabled(ro || !has_clip || app.delete_blocked()), Action::PasteToReplace),
        Entry { item: MenuItem::new("Copy/Paste as").sep(), act: None, kids: copy_as },
    ];

    // ---- select
    let under: Vec<(MenuItem, Action)> = layers_at(app)
        .into_iter()
        .filter_map(|id| app.doc.get(id).map(|n| (MenuItem::new(n.name.clone()).checked(app.selection.contains(&id)), Action::SelectLayer(id))))
        .collect();
    if !under.is_empty() {
        list.push(Entry { item: MenuItem::new("Select layer"), act: None, kids: under });
    }
    list.push(select_submenu(has));

    // ---- order
    list.extend([
        leaf(MenuItem::new("Bring to front").shortcut("]").disabled(ro), Action::BringToFront),
        leaf(MenuItem::new("Bring forward").shortcut(key("⌘]", "Ctrl+]")).disabled(ro), Action::BringForward),
        leaf(MenuItem::new("Send backward").shortcut(key("⌘[", "Ctrl+[")).disabled(ro), Action::SendBackward),
        leaf(MenuItem::new("Send to back").shortcut("[").disabled(ro).sep(), Action::SendToBack),
    ]);

    // ---- structure
    list.push(leaf(MenuItem::new("Group selection").shortcut(key("⌘G", "Ctrl+G")).disabled(ro), Action::Group));
    list.push(leaf(MenuItem::new("Frame selection").shortcut(key("⌥⌘G", "Ctrl+Alt+G")).disabled(ro), Action::FrameSelection));
    if any_group || any_frame || any_section {
        let label = if any_group {
            "Ungroup"
        } else if any_section {
            "Remove section"
        } else {
            "Remove frame"
        };
        list.push(leaf(MenuItem::new(label).shortcut(key("⇧⌘G", "Ctrl+Shift+G")).disabled(ro), Action::Ungroup));
    }
    if !any_section {
        list.push(leaf(MenuItem::new("Flatten").shortcut(key("⌘E", "Ctrl+E")).disabled(ro), Action::Flatten));
        list.push(leaf(MenuItem::new("Outline stroke").shortcut(key("⌥⌘O", "Ctrl+Alt+O")).disabled(ro), Action::OutlineStroke));
        let mask = one.is_some_and(|n| n.is_mask);
        list.push(leaf(
            MenuItem::new(if mask { "Remove mask" } else { "Use as mask" }).shortcut(key("⌃⌘M", "Ctrl+Alt+M")).disabled(ro).sep(),
            Action::UseAsMask,
        ));
    } else if let Some(last) = list.last_mut() {
        last.item = last.item.clone().sep();
    }

    // ---- auto layout and components
    if !any_section && !is_text {
        let label = if has_al { "Remove auto layout" } else { "Add auto layout" };
        list.push(leaf(MenuItem::new(label).shortcut(if has_al { key("⌥⇧A", "Alt+Shift+A") } else { "Shift+A" }).disabled(ro), Action::AutoLayout));
    }
    if has_inst {
        list.push(leaf(MenuItem::new("Go to main component").shortcut(key("⌃⌥⌘K", "Ctrl+Alt+Shift+K")), Action::GoToMain));
        list.push(leaf(MenuItem::new("Push changes to main component").disabled(ro || insts.len() != 1), Action::PushToMain));
        list.push(leaf(MenuItem::new("Reset all changes").disabled(ro), Action::ResetInstance));
        list.push(leaf(MenuItem::new("Detach instance").shortcut(key("⌥⌘B", "Ctrl+Alt+B")).disabled(ro), Action::Detach));
    } else if is_main {
        if app.add_variant_source().is_some() {
            list.push(leaf(MenuItem::new("Add variant").disabled(ro), Action::AddVariant));
        }
        let any = one.is_some_and(|n| a11y_doc::usage_count(&app.doc, n.id) > 0);
        list.push(leaf(MenuItem::new("Select all instances").disabled(!any), Action::SelectInstances));
    } else {
        list.push(leaf(MenuItem::new("Create component").shortcut(key("⌥⌘K", "Ctrl+Alt+K")).disabled(ro || !can_create), Action::CreateComponent));
    }
    if app.selection.len() > 1 {
        list.push(leaf(MenuItem::new("Combine as variants").shortcut(key("⇧⌘K", "Ctrl+Shift+K")).disabled(ro), Action::CombineVariants));
    }
    if let Some((_, on)) = app.slot_target() {
        list.push(leaf(MenuItem::new(if on { "Remove slot" } else { "Convert to slot" }), Action::ToggleSlot));
    } else if app.can_wrap_in_slot() {
        list.push(leaf(MenuItem::new("Wrap in new slot"), Action::WrapInSlot));
    }
    if let Some(slot) = app.selected_slot() {
        let n = app.doc.get(slot);
        let has_kids = n.is_some_and(|n| !n.children.is_empty());
        let modified = n.is_some_and(|n| n.component.overrides.contains(&a11y_doc::OverrideField::SlotContent));
        list.push(leaf(MenuItem::new("Delete contents").disabled(!has_kids), Action::ClearSlot));
        list.push(leaf(MenuItem::new("Reset slot").disabled(!modified), Action::ResetSlot));
    }
    if let Some(last) = list.last_mut() {
        last.item = last.item.clone().sep();
    }

    // ---- motion (A11y) and plugins
    if any_frame {
        list.push(leaf(MenuItem::new("Open motion timeline"), Action::OpenMotion));
    }
    list.push(Entry { item: MenuItem::new("Plugins").sep(), act: None, kids: vec![(MenuItem::new("Manage plugins…"), Action::Plugins)] });

    // ---- visibility, lock, flips
    list.push(leaf(MenuItem::new("Show/Hide").shortcut(key("⇧⌘H", "Ctrl+Shift+H")).disabled(ro), Action::ShowHide));
    list.push(leaf(MenuItem::new("Lock/Unlock").shortcut(key("⇧⌘L", "Ctrl+Shift+L")).disabled(ro).sep(), Action::LockUnlock));
    if !any_section {
        list.push(leaf(MenuItem::new("Flip horizontal").shortcut("Shift+H").disabled(ro), Action::Flip(true)));
        list.push(leaf(MenuItem::new("Flip vertical").shortcut("Shift+V").disabled(ro).sep(), Action::Flip(false)));
    }

    // ---- images (A11y), page, dev, rename, delete
    list.push(Entry {
        item: MenuItem::new("AI image").sep(),
        act: None,
        kids: vec![
            (MenuItem::new("Generate image…").disabled(ro), Action::AiGenerate),
            (MenuItem::new("Edit image with AI…").disabled(ro || app.ai_editable().is_none()), Action::AiEdit),
        ],
    });
    let pages: Vec<(MenuItem, Action)> = app
        .doc
        .pages
        .iter()
        .copied()
        .filter(|id| *id != app.page)
        .filter_map(|id| app.doc.get(id).map(|page| (MenuItem::new(page.name.as_str()), Action::MoveToPage(id))))
        .collect();
    let can_move = !ro && !pages.is_empty();
    list.push(Entry { item: MenuItem::new("Move to page").disabled(!can_move), act: None, kids: pages });
    list.push(leaf(MenuItem::new("Mark as ready for dev").disabled(!can_mark), Action::MarkReadyForDev));
    if has_status {
        list.push(leaf(MenuItem::new("Mark as completed"), Action::MarkCompleted));
        list.push(leaf(MenuItem::new("Remove dev status"), Action::ClearDevStatus));
    }
    if let Some(last) = list.last_mut() {
        last.item = last.item.clone().sep();
    }
    if let Some(n) = one {
        list.push(leaf(MenuItem::new("Rename").shortcut(key("⌘R", "Ctrl+R")).disabled(!app.can_rename(n.id)), Action::RenameLayer));
    }
    list.push(leaf(MenuItem::new("Delete").shortcut(key("⌫", "Del")).disabled(ro || app.delete_blocked()), Action::Delete));
    list
}

fn canvas_entries(app: &App) -> Vec<Entry> {
    let sidebar = if cfg!(target_os = "macos") { "⌘\\" } else { "Ctrl+\\" };
    let actions = if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" };
    vec![
        leaf(MenuItem::new("Paste here").disabled(app.read_only()).sep(), Action::PasteHere),
        leaf(MenuItem::new("Show / Hide UI").shortcut(sidebar), Action::ToggleEditorUi),
        leaf(MenuItem::new("Show / Hide comments").shortcut("Shift+C").checked(!app.comments.pins_hidden).sep(), Action::ToggleCommentPins),
        leaf(MenuItem::new("Cursor chat").shortcut("/"), Action::CursorChat),
        leaf(MenuItem::new("Actions…").shortcut(actions), Action::OpenPalette),
        Entry { item: MenuItem::new("Plugins"), act: None, kids: vec![(MenuItem::new("Manage plugins…"), Action::Plugins)] },
        Entry {
            item: MenuItem::new("Widgets"),
            act: None,
            kids: vec![
                (MenuItem::new("Insert component…").disabled(app.read_only()), Action::QuickInsert),
                (MenuItem::new("Browse assets"), Action::BrowseAssets),
            ],
        },
    ]
}

/// The action behind an index path of the open menu.
fn resolve(entries: &[Entry], path: &[usize]) -> Option<Action> {
    let e = entries.get(*path.first()?)?;
    match path.get(1) {
        None => e.act,
        Some(k) => e.kids.get(*k).map(|k| k.1),
    }
}

pub fn show(app: &mut App, ctx: &Context) {
    let Some(at) = app.ui.ctx_menu else { return };
    let entries = entries(app);
    let list: Vec<MenuItem> = entries
        .iter()
        .map(|e| {
            let mut it = e.item.clone();
            it.children = e.kids.iter().map(|k| k.0.clone()).collect();
            it
        })
        .collect();
    match popup_tree(
        ctx,
        Id::new(if app.selection.is_empty() { "canvas-menu" } else { "selection-menu" }),
        at,
        if app.selection.is_empty() { 200. } else { 230. },
        &list,
        None,
    ) {
        TreeResult::Picked(path) => {
            app.ui.ctx_menu = None;
            if let Some(a) = resolve(&entries, &path) {
                if a == Action::PasteHere {
                    crate::clipboard::external::paste_at(app, None, Some(at));
                } else {
                    menus::run(app, ctx, a);
                }
            }
        }
        TreeResult::Closed => app.ui.ctx_menu = None,
        TreeResult::Open => {}
    }
}

#[cfg(test)]
pub fn labels(app: &App) -> Vec<String> {
    entries(app).into_iter().map(|e| e.item.label).collect()
}

/// Whether the menu entry `label` is shown disabled for the current selection (tests).
#[cfg(test)]
pub fn is_disabled(app: &App, label: &str) -> Option<bool> {
    entries(app).into_iter().find(|e| e.item.label == label).map(|e| e.item.disabled)
}

/// The draft stays local. Only a submitted message enters transient presence.
pub fn cursor_chat(app: &mut App, ctx: &Context) {
    use egui::Key;
    if app.ui.chat_message.as_ref().is_some_and(|(page, _, end, live)| *end <= app.now || *page != app.page || (*live && !app.collab.connected())) {
        app.ui.chat_message = None;
    }
    if app.ui.chat_input.is_none() && app.ui.chat_message.is_none() {
        return;
    }
    let canvas = app.canvas_rect;
    let pointer = ctx.pointer_hover_pos().filter(|p| canvas.contains(*p)).unwrap_or(canvas.center());
    let pos = egui::pos2((pointer.x + 12.).min(canvas.right() - 220.).max(canvas.left()), (pointer.y + 18.).min(canvas.bottom() - 44.).max(canvas.top()));
    let live = app.collab.connected();
    let Some(mut draft) = app.ui.chat_input.take() else {
        if let Some((_, message, end, _)) = &app.ui.chat_message {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((*end - app.now).max(0.)));
            egui::Area::new(Id::new("cursor-message")).order(egui::Order::Foreground).interactable(false).fixed_pos(pos).show(ctx, |ui| {
                ui.set_max_width(210.);
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(message.as_str());
                });
            });
        }
        return;
    };
    let cancel = ctx.input(|i| i.key_pressed(Key::Escape) || i.pointer.any_pressed());
    let enter = ctx.input(|i| i.key_pressed(Key::Enter));
    egui::Area::new(Id::new("cursor-input")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            let id = Id::new("cursor-draft");
            let field = ui.add(egui::TextEdit::singleline(&mut draft).id(id).desired_width(190.).char_limit(60).hint_text(if live {
                "Chat · Enter to send"
            } else {
                "Cursor chat · local preview"
            }));
            if cancel || enter {
                field.surrender_focus();
            } else {
                field.request_focus();
            }
        });
    });
    if cancel {
        return;
    }
    if enter {
        if !draft.trim().is_empty() {
            app.ui.chat_message = Some((app.page, draft.trim().into(), app.now + 5., live));
        }
    } else {
        app.ui.chat_input = Some(draft);
    }
}
