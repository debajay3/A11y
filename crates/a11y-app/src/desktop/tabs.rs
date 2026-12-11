//! Open library documents in the current workspace and their in-window view state.

use crate::{
    app::{App, View},
    theme,
};
use a11y_doc::{Document, NodeId};
use egui::{Rect, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType};

pub(crate) const HEIGHT: f32 = 38.0;
const HOME_WIDTH: f32 = 42.0;
const MIN_TAB_WIDTH: f32 = 78.0;
const MAX_TAB_WIDTH: f32 = 116.0;

#[derive(Clone)]
struct Tab {
    id: String,
    name: String,
    view: Option<TabView>,
    shared: bool,
    pinned: bool,
    group: Option<String>,
}

#[derive(Clone)]
struct TabView {
    page: NodeId,
    selection: Vec<NodeId>,
    viewport: View,
    inspect: bool,
}

#[derive(Default)]
pub(crate) struct Tabs {
    pub(crate) shared: Option<ParkedSharedTab>,
    documents: Vec<Tab>,
    previews: crate::home::thumb::Textures,
    rename: Option<TabRename>,
    pub(crate) split: Option<super::split::Split>,
    pub(crate) native_drag_allowed: bool,
    closed: Vec<Tab>,
    picker: Option<FilePicker>,
    picker_active: bool,
}

#[derive(Default)]
struct FilePicker {
    query: String,
    focused: bool,
    covered_session: String,
}

struct TabDrag {
    id: String,
}

struct TabRename {
    id: String,
    text: String,
    focus: bool,
}

/// The joined editor continues to receive edits while a library file is on screen.
pub(crate) struct ParkedSharedTab {
    pub(crate) editor: Box<App>,
}

impl Drop for ParkedSharedTab {
    fn drop(&mut self) {
        self.editor.end_collab();
    }
}

impl App {
    pub(crate) fn rename_active_document_tab(&mut self) {
        if let Some(file) = self.lib_file.as_ref() {
            self.desktop_tabs.rename = Some(TabRename { id: file.id.clone(), text: file.name.clone(), focus: true });
        }
    }

    pub(crate) fn new_file_page_active(&self) -> bool {
        self.desktop_tabs.picker_active
    }

    #[cfg(test)]
    pub(crate) fn open_document_tab_ids(&self) -> Vec<String> {
        self.desktop_tabs.documents.iter().map(|tab| tab.id.clone()).collect()
    }

    #[cfg(test)]
    pub(crate) fn document_tab_group(&self, id: &str) -> Option<&str> {
        self.desktop_tabs.documents.iter().find(|tab| tab.id == id).and_then(|tab| tab.group.as_deref())
    }

    /// Persist the background editor before any action can discard it. Use the owning
    /// account's library, never the next account/workspace's storage.
    pub(crate) fn save_parked_shared_recovery(&mut self) -> Result<(), String> {
        let Some(tab) = self.desktop_tabs.shared.as_mut() else { return Ok(()) };
        let lib = self.lib.as_ref().ok_or("Cannot preserve the shared draft: the library is unavailable")?;
        crate::decks::ui::flush_notes(&mut tab.editor);
        let text = tab.editor.doc.to_json().map_err(|e| e.to_string())?;
        let id = uuid::Uuid::new_v4();
        let tmp = lib.root().join(format!(".shared-recovery-{id}.tmp"));
        let dest = lib.root().join(format!("recovery-shared-{id}.a11y"));
        (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, &dest)
        })()
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("Could not preserve the shared draft: {e}. Keep A11y open and try again.")
        })
    }

    pub(crate) fn can_park_shared_tab(&self) -> bool {
        cfg!(feature = "enhanced-desktop") && self.collab.is_guest() && self.lib_file.is_none() && self.desktop_tabs.shared.is_none()
    }

    pub(crate) fn park_shared_tab(&mut self) {
        crate::decks::ui::flush_notes(self);
        self.canvas.reset_interaction();
        let author = self.author();
        let doc = std::mem::replace(&mut self.doc, Document::new(""));
        let mut editor = Box::new(App::new(doc));
        editor.comments.author = Some(author);
        editor.now = self.now;
        self.swap_shared_view(&mut editor);
        self.desktop_tabs.shared = Some(ParkedSharedTab { editor });
    }

    pub(crate) fn restore_shared_editor(&mut self, mut tab: ParkedSharedTab) {
        self.save_close_version();
        let doc = std::mem::replace(&mut tab.editor.doc, Document::new(""));
        self.replace_document(doc, None);
        self.swap_shared_view(&mut tab.editor);
        self.sanitize();
        self.changed();
        self.ui.menu = None;
        self.ui.ctx_menu = None;
        self.toast = tab.editor.toast.take();
    }

    // Move the shared editor state without moving window-wide settings or the clipboard.
    fn swap_shared_view(&mut self, editor: &mut App) {
        use std::mem::swap;
        swap(&mut self.collab, &mut editor.collab);
        swap(&mut self.document_session, &mut editor.document_session);
        swap(&mut self.file_hash, &mut editor.file_hash);
        swap(&mut self.hist, &mut editor.hist);
        swap(&mut self.page, &mut editor.page);
        swap(&mut self.selection, &mut editor.selection);
        swap(&mut self.view, &mut editor.view);
        swap(&mut self.canvas, &mut editor.canvas);
        swap(&mut self.canvas_rect, &mut editor.canvas_rect);
        swap(&mut self.first_fit_done, &mut editor.first_fit_done);
        swap(&mut self.fonts, &mut editor.fonts);
        swap(&mut self.tool, &mut editor.tool);
        swap(&mut self.layers, &mut editor.layers);
        swap(&mut self.board, &mut editor.board);
        swap(&mut self.decks, &mut editor.decks);
        swap(&mut self.motion, &mut editor.motion);
        swap(&mut self.motion_ins, &mut editor.motion_ins);
        swap(&mut self.pasted_components, &mut editor.pasted_components);
        swap(&mut self.ui.dev_mode, &mut editor.ui.dev_mode);
    }

    pub(crate) fn remember_document_tab(&mut self) {
        if !cfg!(feature = "enhanced-desktop") {
            return;
        }
        let Some(file) = &self.lib_file else { return };
        if self.desktop_tabs.documents.iter().all(|tab| tab.id != file.id) {
            self.desktop_tabs.documents.push(Tab { id: file.id.clone(), name: file.name.clone(), view: None, shared: false, pinned: false, group: None });
        }
    }

    pub(crate) fn rename_document_tab(&mut self, id: &str, name: &str) {
        if let Some(tab) = self.desktop_tabs.documents.iter_mut().find(|tab| tab.id == id) {
            tab.name = name.to_owned();
        }
    }

    pub(crate) fn capture_tab_view(&mut self) {
        if self.home.is_some() {
            return;
        }
        let Some(file) = &self.lib_file else { return };
        if let Some(tab) = self.desktop_tabs.documents.iter_mut().find(|tab| tab.id == file.id) {
            tab.name.clone_from(&file.name);
            tab.view = Some(TabView { page: self.page, selection: self.selection.clone(), viewport: self.view, inspect: self.ui.dev_mode });
        }
    }

    pub(crate) fn restore_tab_view(&mut self, id: &str) {
        self.ui.dev_mode = false;
        let Some(state) = self.desktop_tabs.documents.iter().find(|tab| tab.id == id).and_then(|tab| tab.view.as_ref()) else {
            return;
        };
        if self.doc.pages.contains(&state.page) {
            self.page = state.page;
            self.selection = state.selection.iter().copied().filter(|id| self.doc.page_of(*id) == Some(state.page)).collect();
            self.view = state.viewport;
            self.first_fit_done = true;
        }
        self.ui.dev_mode = state.inspect;
    }
}

enum Action {
    Home,
    ResumeGuest,
    CloseGuest,
    Rename(String),
    CommitRename,
    CancelRename,
    Open(String),
    Close(String),
    CloseOthers(String),
    CloseRight(String),
    CloseAll,
    NewFileTab,
    CloseNewFileTab,
    Pin(String),
    CopyLink(String),
    Group(String, Option<String>),
    GroupDrop(String, String),
    MoveWindow(String),
    Split(String),
}

pub(crate) fn show(app: &mut App, ui: &mut Ui, rect: Rect) {
    if app.dialog.is_none() && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::T)) {
        app.reopen_closed_tab();
    }
    ui.painter().rect_filled(rect, 0.0, theme::BG_SECONDARY);
    let mut content = rect;
    if cfg!(target_os = "macos") && !ui.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
        content.min.x = rect.left() + 80.0;
    }
    if cfg!(windows) {
        content.max.x = rect.right() - 138.0;
        window_controls(app, ui, rect);
    }
    let mut bar = ui.new_child(UiBuilder::new().max_rect(content));
    if app.dialog.is_some() {
        bar.disable();
    }
    bar.set_clip_rect(content);
    let mut action = None;
    let home = app.home.is_some() && !app.desktop_tabs.picker_active;
    let active = app.lib_file.as_ref().filter(|_| app.home.is_none() && !app.desktop_tabs.picker_active);
    let guest_editor = if app.collab.is_guest() { Some(&*app) } else { app.desktop_tabs.shared.as_ref().map(|tab| tab.editor.as_ref()) };
    let guest = guest_editor.map(|editor| Tab {
        id: format!("guest:{}", editor.document_session),
        name: editor.doc.name.clone(),
        view: None,
        shared: true,
        pinned: false,
        group: None,
    });
    let guest_active = app.collab.is_guest() && app.home.is_none() && !app.desktop_tabs.picker_active;
    let active_id = active.map(|file| file.id.as_str()).or_else(|| guest.as_ref().filter(|_| guest_active).map(|tab| tab.id.as_str()));
    if app.desktop_tabs.rename.as_ref().is_some_and(|edit| Some(edit.id.as_str()) != active_id) {
        app.desktop_tabs.rename = None;
    }
    let reveal_key = ui.id().with("desktop-last-active-tab");
    let reveal = ui.data_mut(|data| {
        let previous = data.get_temp::<String>(reveal_key);
        let changed = previous.as_deref() != active_id;
        if changed {
            if let Some(id) = active_id {
                data.insert_temp(reveal_key, id.to_owned());
            } else {
                data.remove::<String>(reveal_key);
            }
        }
        changed
    });
    let home_rect = Rect::from_min_size(content.min, Vec2::new(HOME_WIDTH.min(content.width()), content.height()));
    if home_button(&mut bar, home_rect, home) && !home {
        action = Some(Action::Home);
    }

    let mut groups: Vec<_> = app.desktop_tabs.documents.iter().filter_map(|tab| tab.group.clone()).collect();
    groups.sort();
    groups.dedup();
    let launcher = app.desktop_tabs.picker.as_ref().map(|_| Tab {
        id: "new-file-launcher".into(),
        name: "New file".into(),
        view: None,
        shared: true,
        pinned: false,
        group: None,
    });
    let launcher_active = app.desktop_tabs.picker_active;
    let split_open = app.desktop_tabs.split.is_some();
    let split_allowed = !app.is_board() && !app.is_deck() && !app.motion.enabled;
    let strip_rect = Rect::from_min_max(home_rect.right_top(), egui::pos2((content.right() - HEIGHT).max(home_rect.right()), content.bottom()));
    let mut occupied_right = home_rect.right();
    let count = app.desktop_tabs.documents.len() + guest.iter().len() + launcher.iter().len();
    if count > 0 && strip_rect.width() > 0.0 {
        let width = (strip_rect.width() / count as f32).clamp(MIN_TAB_WIDTH, MAX_TAB_WIDTH);
        let mut strip = bar.new_child(UiBuilder::new().max_rect(strip_rect));
        strip.set_clip_rect(strip_rect);
        egui::ScrollArea::horizontal().id_salt("desktop-document-tabs").auto_shrink([false, true]).show(&mut strip, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let Tabs { documents, previews, rename, .. } = &mut app.desktop_tabs;
                let mut previous_group = None;
                for tab in documents {
                    if tab.group.is_some() && tab.group != previous_group {
                        let label = tab.group.as_deref().unwrap_or_default();
                        group_badge(ui, label);
                    }
                    previous_group.clone_from(&tab.group);
                    let current = active.filter(|file| file.id == tab.id);
                    let name = current.map_or(tab.name.as_str(), |file| file.name.as_str());
                    if let Some(edit) = rename.as_mut().filter(|edit| edit.id == tab.id) {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
                        occupied_right = occupied_right.max(rect.right());
                        tab_background(ui, rect, true, false);
                        let field_id = ui.id().with(("rename-document-tab", &tab.id));
                        let first = edit.focus;
                        if first {
                            ui.memory_mut(|memory| memory.request_focus(field_id));
                            edit.focus = false;
                        }
                        let escape = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                        let response =
                            ui.put(rect.shrink2(Vec2::new(4.0, 7.0)), egui::TextEdit::singleline(&mut edit.text).id(field_id).font(theme::font_body()));
                        crate::widgets::record(ui, "tab-rename-input", response.rect);
                        if first {
                            let mut state = egui::TextEdit::load_state(ui.ctx(), field_id).unwrap_or_default();
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(edit.text.chars().count()),
                            )));
                            state.store(ui.ctx(), field_id);
                        }
                        if escape {
                            response.surrender_focus();
                            action = Some(Action::CancelRename);
                        } else if response.lost_focus() {
                            action = Some(if ui.input(|input| input.key_pressed(egui::Key::Enter)) { Action::CommitRename } else { Action::CancelRename });
                        }
                        continue;
                    }
                    let (selected, closed, rename, rect, menu) = document_button(
                        ui,
                        tab,
                        name,
                        current.is_some(),
                        width,
                        &mut TabResources { library: app.lib.as_ref(), previews, groups: &groups, split_open, split_allowed },
                    );
                    occupied_right = occupied_right.max(rect.right());
                    if current.is_some() && reveal {
                        ui.scroll_to_rect(rect, None);
                    }
                    if menu.is_some() {
                        action = menu;
                    } else if closed {
                        action = Some(Action::Close(tab.id.clone()));
                    } else if rename {
                        action = Some(Action::Rename(tab.id.clone()));
                    } else if selected && current.is_none() {
                        action = Some(Action::Open(tab.id.clone()));
                    }
                }
                if let Some(tab) = &guest {
                    let (selected, closed, _, rect, _) = document_button(
                        ui,
                        tab,
                        &tab.name,
                        guest_active,
                        width,
                        &mut TabResources { library: None, previews, groups: &groups, split_open: false, split_allowed: false },
                    );
                    occupied_right = occupied_right.max(rect.right());
                    if guest_active && reveal {
                        ui.scroll_to_rect(rect, None);
                    }
                    if closed {
                        action = Some(Action::CloseGuest);
                    } else if selected && !guest_active {
                        action = Some(Action::ResumeGuest);
                    }
                }
                if let Some(tab) = &launcher {
                    let (selected, closed, _, rect, _) = document_button(
                        ui,
                        tab,
                        &tab.name,
                        launcher_active,
                        width,
                        &mut TabResources { library: None, previews, groups: &groups, split_open: false, split_allowed: false },
                    );
                    occupied_right = occupied_right.max(rect.right());
                    crate::widgets::record(ui, "new-file-tab", rect);
                    if closed {
                        action = Some(Action::CloseNewFileTab);
                    } else if selected {
                        action = Some(Action::NewFileTab);
                    }
                }
            });
        });
    }
    let plus_rect = Rect::from_min_size(egui::pos2(occupied_right.min(strip_rect.right()), content.top()), Vec2::new(HEIGHT, HEIGHT));
    let plus = bar.put(plus_rect, egui::Button::new(egui::RichText::new("+").size(22.0)).frame_when_inactive(false));
    crate::widgets::record(ui, "tab-new-picker", plus_rect);
    if plus.on_hover_text("Open a file or create a draft").clicked() {
        action = Some(Action::NewFileTab);
    }
    occupied_right = plus_rect.right();
    // Native window dragging belongs only to empty title-bar space. It must never
    // overlap tabs, their group labels, or an in-progress tab drag.
    let empty = Rect::from_min_max(egui::pos2(occupied_right.min(content.right()), content.top()), content.max);
    crate::widgets::record(ui, "empty-tab-strip", empty);
    // Latch ownership to the press origin, not the current pointer location: a
    // tab dragged across empty title-bar space must never turn into a window drag.
    app.desktop_tabs.native_drag_allowed = app.dialog.is_none()
        && !egui::DragAndDrop::has_payload_of_type::<TabDrag>(ui.ctx())
        && ui.input(|input| {
            let pointer = if input.pointer.any_down() { input.pointer.press_origin() } else { input.pointer.hover_pos() };
            pointer.is_some_and(|point| empty.contains(point))
        });
    if empty.width() > 0.0 && app.dialog.is_none() {
        let background = bar.interact(empty, ui.id().with("window-title-drag"), Sense::click_and_drag());
        if let Some(tab) = background.dnd_release_payload::<TabDrag>() {
            action = Some(Action::Group(tab.id.clone(), None));
        } else if !egui::DragAndDrop::has_payload_of_type::<TabDrag>(ui.ctx()) {
            if background.double_clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!ui.input(|i| i.viewport().maximized.unwrap_or(false))));
            } else if background.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        }
    }
    match action {
        Some(Action::NewFileTab) => {
            app.capture_tab_view();
            let picker = app.desktop_tabs.picker.get_or_insert_with(FilePicker::default);
            picker.focused = false;
            picker.covered_session = app.document_session.clone();
            app.desktop_tabs.picker_active = true;
        }
        Some(Action::CloseNewFileTab) => {
            app.desktop_tabs.closed.push(Tab { id: "new-file-launcher".into(), name: "New file".into(), view: None, shared: true, pinned: false, group: None });
            app.desktop_tabs.picker = None;
            app.desktop_tabs.picker_active = false;
        }
        Some(Action::Rename(id)) => {
            if let Some(file) = app.lib_file.as_ref().filter(|file| file.id == id) {
                app.desktop_tabs.rename = Some(TabRename { id, text: file.name.clone(), focus: true });
            }
        }
        Some(Action::CancelRename) => app.desktop_tabs.rename = None,
        Some(Action::CommitRename) => {
            if let Some(mut edit) = app.desktop_tabs.rename.take() {
                if let Err(error) = app.rename_library_file_by_id(&edit.id, &edit.text) {
                    app.show_toast(format!("Cannot rename: {error}"), true);
                    edit.focus = true;
                    app.desktop_tabs.rename = Some(edit);
                }
            }
        }
        Some(Action::Home) => {
            app.desktop_tabs.picker_active = false;
            app.open_desktop_home();
        }
        Some(Action::ResumeGuest) => {
            app.desktop_tabs.picker_active = false;
            app.resume_shared_tab();
        }
        Some(Action::CloseGuest) => app.close_shared_tab(),
        Some(Action::Open(id)) => {
            if app.home.is_some() || app.lib_file.as_ref().is_none_or(|file| file.id != id) {
                app.open_library_file(&id);
            }
            if app.home.is_none() && app.lib_file.as_ref().is_some_and(|file| file.id == id) {
                app.desktop_tabs.picker_active = false;
            }
            if app.home.is_none() && app.lib_file.as_ref().is_some_and(|file| file.id == id) {
                ui.memory_mut(|memory| {
                    if let Some(focused) = memory.focused() {
                        memory.surrender_focus(focused);
                    }
                });
            }
        }
        Some(Action::Close(id)) => close(app, id),
        Some(Action::CloseOthers(id)) => close_group(app, id, false),
        Some(Action::CloseRight(id)) => close_group(app, id, true),
        Some(Action::CloseAll) => close_all_local(app),
        Some(Action::Pin(id)) => {
            if let Some(tab) = app.desktop_tabs.documents.iter_mut().find(|tab| tab.id == id) {
                tab.pinned = !tab.pinned;
                if tab.pinned {
                    tab.group = None;
                }
            }
            sort_tabs(app);
        }
        Some(Action::Group(id, group)) => {
            if let Some(tab) = app.desktop_tabs.documents.iter_mut().find(|tab| tab.id == id) {
                tab.group = group;
                tab.pinned = false;
            }
            sort_tabs(app);
        }
        Some(Action::GroupDrop(source, target)) => group_drop(app, &source, &target),
        Some(Action::CopyLink(id)) => {
            ui.ctx().copy_text(super::file_link::create(&id));
            app.show_toast("Local file link copied — opens in this library", false);
        }
        Some(Action::MoveWindow(id)) => move_window(app, id),
        Some(Action::Split(id)) => {
            let same = app.home.is_none() && app.lib_file.as_ref().is_some_and(|file| file.id == id);
            let separate = same && app.desktop_tabs.split.is_some();
            if !same {
                app.open_library_file(&id);
            }
            if app.home.is_none() && app.lib_file.as_ref().is_some_and(|file| file.id == id) {
                if app.is_board() || app.is_deck() || app.motion.enabled {
                    app.show_toast("Split Tab is available for design files", true);
                } else {
                    app.desktop_tabs.split = if separate { None } else { Some(super::split::Split::new(app)) };
                }
            }
        }
        None => {}
    }
}

fn tab_background(ui: &Ui, rect: Rect, active: bool, hovered: bool) {
    let color = if active {
        theme::BG_MENU
    } else if hovered {
        theme::BG_SECONDARY
    } else {
        theme::BG_TERTIARY
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color);
    let divider_x = rect.right() - 0.5;
    painter.line_segment([egui::pos2(divider_x, rect.top()), egui::pos2(divider_x, rect.bottom())], Stroke::new(1.0, theme::BORDER_TRANSLUCENT));
}

fn group_badge(ui: &mut Ui, label: &str) {
    let font = egui::FontId::proportional(13.0);
    let width = (crate::widgets::text_width(ui.painter(), label, &font) + 32.0).clamp(72.0, 144.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::TAB_GROUP_BG);
    let text = crate::widgets::elide(ui.painter(), label, &font, rect.width() - 32.0);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font, theme::TEXT);
    response.on_hover_text(label);
}

struct TabResources<'a> {
    library: Option<&'a a11y_library::Library>,
    previews: &'a mut crate::home::thumb::Textures,
    groups: &'a [String],
    split_open: bool,
    split_allowed: bool,
}

fn document_button(
    ui: &mut Ui,
    tab: &Tab,
    name: &str,
    active: bool,
    width_limit: f32,
    resources: &mut TabResources<'_>,
) -> (bool, bool, bool, Rect, Option<Action>) {
    let library = resources.library;
    let font = egui::FontId::proportional(13.0);
    // Reserve the close-button width in both states so selection doesn't move other tabs.
    let width = if tab.pinned { 40.0 } else { (crate::widgets::text_width(ui.painter(), name, &font) + 64.0).ceil().clamp(MIN_TAB_WIDTH, width_limit) };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let show_close = !tab.pinned && (active || (tab.shared && ui.rect_contains_pointer(rect)));
    let mut label_rect = rect;
    if show_close {
        label_rect.max.x -= 24.0;
    }
    let response = ui.interact(label_rect, ui.id().with(("document-tab", &tab.id)), if tab.shared { Sense::click() } else { Sense::click_and_drag() });
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, name));
    let mut menu = None;
    if !tab.shared {
        let frame = egui::Frame::popup(ui.style())
            .fill(theme::BG_MENU)
            .stroke(Stroke::new(1.0, theme::BORDER_TRANSLUCENT))
            .corner_radius(theme::MENU_RADIUS)
            .inner_margin(8);
        egui::Popup::context_menu(&response).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            configure_tab_menu(ui);
            if tab_menu_item(ui, if tab.pinned { "Unpin" } else { "Pin" }, "tab-pin").clicked() {
                menu = Some(Action::Pin(tab.id.clone()));
                ui.close();
            }
            if tab_menu_item(ui, "Copy Link", "tab-copy-link").clicked() {
                menu = Some(Action::CopyLink(tab.id.clone()));
                ui.close();
            }
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            let group_menu = ui.menu_button(egui::RichText::new("Add to Tab Group").size(13.0), |ui| {
                configure_tab_menu(ui);
                for group in resources.groups {
                    if tab_menu_item(ui, group, &format!("tab-group-{group}")).clicked() {
                        menu = Some(Action::Group(tab.id.clone(), Some(group.clone())));
                        ui.close();
                    }
                }
                if !resources.groups.is_empty() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                let draft_id = ui.id().with("new-tab-group");
                let mut name = ui.data(|d| d.get_temp::<String>(draft_id)).unwrap_or_default();
                let field = ui.add_sized(
                    [ui.available_width(), 28.0],
                    egui::TextEdit::singleline(&mut name)
                        .hint_text("New group name")
                        .font(egui::FontId::proportional(13.0))
                        .margin(egui::Margin::symmetric(8, 4)),
                );
                crate::widgets::record(ui, "tab-group-name", field.rect);
                ui.data_mut(|d| d.insert_temp(draft_id, name.clone()));
                ui.add_space(4.0);
                let add = ui.add_enabled_ui(!name.trim().is_empty(), |ui| tab_menu_item(ui, "Create Group", "tab-group-create")).inner;
                if add.clicked() {
                    ui.data_mut(|data| data.remove::<String>(draft_id));
                    menu = Some(Action::Group(tab.id.clone(), Some(name.trim().to_string())));
                    ui.close();
                }
                if tab.group.is_some() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    if tab_menu_item(ui, "Remove from Group", "tab-remove-group").clicked() {
                        menu = Some(Action::Group(tab.id.clone(), None));
                        ui.close();
                    }
                }
            });
            crate::widgets::record(ui, "tab-group-menu", group_menu.response.rect);
            if menu.is_some() {
                ui.close();
            }
            if tab_menu_item(ui, "Move to New Window", "tab-move-window").clicked() {
                menu = Some(Action::MoveWindow(tab.id.clone()));
                ui.close();
            }
            if resources.split_allowed {
                let label = if active && resources.split_open { "Separate Tabs" } else { "Open in Split Tab" };
                if tab_menu_item(ui, label, "tab-split").clicked() {
                    menu = Some(Action::Split(tab.id.clone()));
                    ui.close();
                }
            }
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            if active {
                if tab_menu_item(ui, "Rename", "Rename").clicked() {
                    menu = Some(Action::Rename(tab.id.clone()));
                    ui.close();
                }
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            for (label, test_name, command) in [
                ("Close", "Close tab", Action::Close(tab.id.clone())),
                ("Close Other Local Tabs", "Close other local tabs", Action::CloseOthers(tab.id.clone())),
                ("Close All Local Tabs", "Close all local tabs", Action::CloseAll),
                ("Close Local Tabs to the Right", "Close local tabs to the right", Action::CloseRight(tab.id.clone())),
            ] {
                if tab_menu_item(ui, label, test_name).clicked() {
                    menu = Some(command);
                    ui.close();
                }
            }
        });
    }

    let hovered = response.hovered();
    if tab.group.is_some() {
        ui.painter().rect_filled(rect, 0.0, theme::TAB_GROUP_BG);
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(4.0, 7.0)),
            5.0,
            if active {
                theme::BG_BRAND_HOVER
            } else if hovered {
                theme::TAB_GROUP_TAB_HOVER
            } else {
                theme::TAB_GROUP_TAB
            },
        );
    } else {
        tab_background(ui, rect, active, hovered);
    }
    if !tab.shared {
        response.dnd_set_drag_payload(TabDrag { id: tab.id.clone() });
        if response.dnd_hover_payload::<TabDrag>().is_some_and(|drag| drag.id != tab.id) {
            ui.painter().rect_stroke(
                rect.shrink(2.0),
                4.0,
                Stroke::new(2.0, if tab.group.is_some() { theme::ICON_SELECTED } else { theme::BG_BRAND }),
                egui::StrokeKind::Inside,
            );
            ui.ctx().set_cursor_icon(egui::CursorIcon::Copy);
        }
        if let Some(drag) = response.dnd_release_payload::<TabDrag>().filter(|drag| drag.id != tab.id) {
            menu = Some(Action::GroupDrop(drag.id.clone(), tab.id.clone()));
        }
    }

    let color = if active || hovered || tab.group.is_some() { theme::TEXT } else { theme::TEXT_SECONDARY };
    let mut text_rect = label_rect.shrink2(Vec2::new(8.0, 0.0));
    if !tab.pinned {
        crate::icons::paint(ui.painter(), crate::icons::Icon::File, egui::pos2(text_rect.left() + 8.0, text_rect.center().y), 16.0, theme::ICON);
        text_rect.min.x += 24.0;
    }
    let title = if tab.pinned { name.chars().next().unwrap_or('•').to_string() } else { crate::widgets::elide(ui.painter(), name, &font, text_rect.width()) };
    ui.painter().with_clip_rect(text_rect).text(text_rect.left_center(), egui::Align2::LEFT_CENTER, &title, font, color);
    if response.has_focus() {
        ui.painter().rect_stroke(label_rect.shrink(1.0), theme::cr(theme::RADIUS_MEDIUM), Stroke::new(1.0, theme::ICON_SECONDARY), egui::StrokeKind::Inside);
    }
    crate::widgets::record(ui, &format!("document-tab-{}", tab.id), label_rect);
    let rename = active && !tab.shared && response.double_clicked();
    let open = response.clicked();
    let mut closed = false;
    if show_close {
        let close_rect = Rect::from_min_max(label_rect.right_top(), rect.right_bottom());
        let close = ui.interact(close_rect, ui.id().with(("close-document-tab", &tab.id)), Sense::click());
        close.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("Close {name}")));
        if close.hovered() {
            ui.painter().rect_filled(close_rect.shrink(2.0), theme::cr(theme::RADIUS_MEDIUM), theme::BG_TERTIARY);
        }
        ui.painter().text(close_rect.center(), egui::Align2::CENTER_CENTER, "×", theme::font_body(), theme::TEXT);
        closed = close.on_hover_text(format!("Close {name}")).clicked();
        if active && !tab.shared {
            response.on_hover_text(format!("{name}\nDouble-click to rename"));
        } else if title != name {
            response.on_hover_text(name);
        }
    } else if !open {
        response.on_hover_ui(|ui| {
            use crate::home::time::{edited, wall_ms};
            ui.set_width(240.0);
            let entry = library.and_then(|lib| lib.file(&tab.id).ok());
            let thumbnail = library.zip(entry.as_ref()).and_then(|(lib, entry)| {
                let mut budget = 1;
                resources.previews.get(ui.ctx(), lib, entry, &mut budget)
            });
            let (area, _) = ui.allocate_exact_size(Vec2::new(240.0, 135.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(area, 4.0, theme::BG_SECONDARY);
            if let Some((texture, size)) = thumbnail.filter(|(_, size)| size.x > 0.0 && size.y > 0.0) {
                let scale = (area.width() / size.x).min(area.height() / size.y);
                let image = Rect::from_center_size(area.center(), size * scale);
                painter.image(texture, image, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
            } else {
                painter.text(area.center(), egui::Align2::CENTER_CENTER, "No preview available", theme::font_body(), theme::TEXT_SECONDARY);
            }
            ui.label(name);
            if let Some(entry) = entry {
                ui.label(edited(wall_ms(), entry.modified));
            }
        });
    }
    (open, closed, rename, rect, menu)
}

/// Apply to each popup explicitly: submenus apply their own framework defaults.
fn configure_tab_menu(ui: &mut Ui) {
    ui.set_width(240.0);
    let style = ui.style_mut();
    style.spacing.item_spacing = Vec2::ZERO;
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.menu_margin = egui::Margin::same(8);
    style.override_font_id = Some(egui::FontId::proportional(13.0));
    style.visuals.menu_corner_radius = theme::cr(theme::MENU_RADIUS);
    style.visuals.window_fill = theme::BG_MENU;
    style.visuals.window_stroke = Stroke::new(1.0, theme::BORDER_TRANSLUCENT);
    style.visuals.widgets.hovered.weak_bg_fill = theme::BG_MENU_HOVER;
    style.visuals.widgets.hovered.bg_stroke = Stroke::NONE;
}

fn group_drop(app: &mut App, source: &str, target: &str) {
    if source == target || !app.desktop_tabs.documents.iter().any(|tab| tab.id == source) {
        return;
    }
    let Some(target_tab) = app.desktop_tabs.documents.iter().find(|tab| tab.id == target) else { return };
    let group = target_tab.group.clone().unwrap_or_else(|| {
        let mut number = 1;
        loop {
            let name = format!("Group {number}");
            if !app.desktop_tabs.documents.iter().any(|tab| tab.group.as_ref() == Some(&name)) {
                return name;
            }
            number += 1;
        }
    });
    for tab in &mut app.desktop_tabs.documents {
        if tab.id == source || tab.id == target {
            tab.group = Some(group.clone());
            tab.pinned = false;
        }
    }
    sort_tabs(app);
}

/// Use the editor typeface at a readable menu size and full-width hit targets.
fn tab_menu_item(ui: &mut Ui, label: &str, test_name: &str) -> egui::Response {
    let mut font = theme::font_body();
    font.size = 13.0;
    let response = ui.add(
        egui::Button::new(egui::RichText::new(label).font(font).color(theme::TEXT))
            .shortcut_text("")
            .frame_when_inactive(false)
            .corner_radius(theme::MENU_PILL_RADIUS)
            .min_size(Vec2::new(ui.available_width(), 28.0)),
    );
    crate::widgets::record(ui, test_name, response.rect);
    response
}

fn sort_tabs(app: &mut App) {
    app.desktop_tabs.documents.sort_by(|a, b| (!a.pinned, &a.group).cmp(&(!b.pinned, &b.group)));
}

fn move_window(app: &mut App, id: String) {
    move_window_with(app, id, |root, id| {
        std::process::Command::new(std::env::current_exe()?).arg("--library").arg(root).arg("--open-id").arg(id).spawn().map(|_| ())
    });
}

pub(crate) fn move_window_with(app: &mut App, id: String, launch: fn(&std::path::Path, &str) -> std::io::Result<()>) {
    let active = app.home.is_none() && app.lib_file.as_ref().is_some_and(|file| file.id == id);
    if active {
        let again = id.clone();
        if !app.leave_ok(move |app| move_window_with(app, again, launch)) {
            return;
        }
        if let Err(error) = app.write_library_file(true) {
            app.show_toast(error, true);
            return;
        }
    }
    let Some(lib) = app.lib.clone() else { return };
    match launch(lib.root(), &id) {
        Ok(_) => close(app, id),
        Err(error) => app.show_toast(format!("Cannot move to a new window: {error}"), true),
    }
}

fn close_all_local(app: &mut App) {
    if app.home.is_none() && app.lib_file.is_some() {
        if !app.leave_ok(close_all_local) {
            return;
        }
        app.go_home();
        if app.home.is_none() {
            return;
        }
    }
    let ids: Vec<_> = app.desktop_tabs.documents.iter().map(|tab| tab.id.clone()).collect();
    remember_closed(app, &ids);
    app.desktop_tabs.documents.clear();
}

fn home_button(ui: &mut Ui, rect: Rect, active: bool) -> bool {
    let response = ui.interact(rect, ui.id().with("desktop-home-tab"), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, "Home"));
    let painter = ui.painter();
    tab_background(ui, rect, active, response.hovered());
    let center = rect.center();
    let stroke = Stroke::new(1.4, if active || response.hovered() { theme::TEXT } else { theme::ICON_SECONDARY });
    let outline = [(-7.0, -1.0), (0.0, -7.0), (7.0, -1.0), (7.0, 7.0), (2.5, 7.0), (2.5, 2.0), (-2.5, 2.0), (-2.5, 7.0), (-7.0, 7.0), (-7.0, -1.0)];
    painter.add(egui::Shape::line(outline.into_iter().map(|(x, y)| center + Vec2::new(x, y)).collect(), stroke));
    response.on_hover_text("Home").clicked()
}

/// Background local tabs were saved when leaving them. Flush the active document
/// before removing any tabs, and keep the whole group intact if saving fails.
fn close_group(app: &mut App, keep: String, right_only: bool) {
    let Some(index) = app.desktop_tabs.documents.iter().position(|tab| tab.id == keep) else { return };
    let ids: Vec<_> =
        app.desktop_tabs.documents.iter().enumerate().filter(|(i, tab)| tab.id != keep && (!right_only || *i > index)).map(|(_, tab)| tab.id.clone()).collect();
    let closing_active = app.home.is_none() && app.lib_file.as_ref().is_some_and(|file| ids.contains(&file.id));
    if closing_active {
        let again = keep.clone();
        if !app.leave_ok(move |app| close_group(app, again, right_only)) {
            return;
        }
        app.go_home();
        if app.home.is_none() {
            return;
        }
    }
    remember_closed(app, &ids);
    app.desktop_tabs.documents.retain(|tab| !ids.contains(&tab.id));
    if closing_active {
        app.open_library_file(&keep);
    }
}

fn close(app: &mut App, id: String) {
    let active = app.home.is_none() && app.lib_file.as_ref().is_some_and(|file| file.id == id);
    if active {
        let again = id.clone();
        if !app.leave_ok(move |app| close(app, again)) {
            return;
        }
        app.go_home();
        if app.home.is_none() {
            return;
        }
    }
    remember_closed(app, std::slice::from_ref(&id));
    app.desktop_tabs.documents.retain(|tab| tab.id != id);
}

/// Windows caption buttons share the same row as the document tabs.
fn window_controls(app: &mut App, ui: &mut Ui, rect: Rect) {
    use egui::{Align2, Pos2, ViewportCommand};
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    for (index, label, glyph, command) in [
        (0, "Minimize", "−", ViewportCommand::Minimized(true)),
        (1, if maximized { "Restore" } else { "Maximize" }, if maximized { "❐" } else { "□" }, ViewportCommand::Maximized(!maximized)),
        (2, "Close window", "×", ViewportCommand::Close),
    ] {
        let button = Rect::from_min_size(Pos2::new(rect.right() - 138.0 + index as f32 * 46.0, rect.top()), Vec2::new(46.0, rect.height()));
        let response = ui.interact(button, ui.id().with(("caption", index)), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        if response.hovered() {
            ui.painter().rect_filled(button, 0.0, if index == 2 { egui::Color32::from_rgb(196, 43, 28) } else { theme::BG_TERTIARY });
        }
        ui.painter().text(button.center(), Align2::CENTER_CENTER, glyph, theme::font_large_strong(), theme::TEXT);
        if response.on_hover_text(label).clicked() {
            if index == 2 {
                app.request_quit(ui.ctx());
            } else {
                ui.ctx().send_viewport_cmd(command);
            }
        }
    }
}

/// Restore edge resizing when Windows' native title bar is replaced.
pub(crate) fn resize_edges(ctx: &egui::Context, rect: Rect) {
    use egui::{CursorIcon, ResizeDirection as D, ViewportCommand};
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
        return;
    }
    let Some(p) = ctx.pointer_hover_pos().filter(|p| rect.contains(*p)) else { return };
    let left = p.x - rect.left() < 6.0;
    let right = rect.right() - p.x < 6.0;
    let top = p.y - rect.top() < 6.0;
    let bottom = rect.bottom() - p.y < 6.0;
    let edge = match (left, right, top, bottom) {
        (true, _, true, _) => Some((D::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((D::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((D::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((D::SouthEast, CursorIcon::ResizeNwSe)),
        (true, _, _, _) => Some((D::West, CursorIcon::ResizeHorizontal)),
        (_, true, _, _) => Some((D::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((D::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((D::South, CursorIcon::ResizeVertical)),
        _ => None,
    };
    if let Some((direction, cursor)) = edge {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

fn remember_closed(app: &mut App, ids: &[String]) {
    app.desktop_tabs.closed.extend(app.desktop_tabs.documents.iter().filter(|tab| ids.contains(&tab.id)).cloned());
    let excess = app.desktop_tabs.closed.len().saturating_sub(50);
    app.desktop_tabs.closed.drain(..excess);
}

impl App {
    pub(crate) fn reopen_closed_tab(&mut self) {
        let Some(lib) = self.lib.clone() else { return };
        while let Some(tab) = self.desktop_tabs.closed.last().cloned() {
            if tab.id == "new-file-launcher" {
                self.desktop_tabs.closed.pop();
                self.desktop_tabs.picker = Some(FilePicker { covered_session: self.document_session.clone(), ..Default::default() });
                self.desktop_tabs.picker_active = true;
                return;
            }
            if lib.file(&tab.id).is_err() || self.desktop_tabs.documents.iter().any(|open| open.id == tab.id) {
                self.desktop_tabs.closed.pop();
                continue;
            }
            if !self.can_park_shared_tab() && !self.leave_ok(Self::reopen_closed_tab) {
                return;
            }
            self.open_library_file(&tab.id);
            if self.home.is_none() && self.lib_file.as_ref().is_some_and(|file| file.id == tab.id) {
                self.desktop_tabs.closed.pop();
                self.desktop_tabs.picker_active = false;
                if let Some(open) = self.desktop_tabs.documents.iter_mut().find(|open| open.id == tab.id) {
                    open.pinned = tab.pinned;
                    open.group = tab.group;
                    open.view = tab.view;
                }
                self.restore_tab_view(&tab.id);
                sort_tabs(self);
            }
            return;
        }
    }
}

/// The launcher occupies the normal content area, never a floating window.
pub(crate) fn show_new_file_page(app: &mut App, ui: &mut egui::Ui) -> bool {
    if !app.desktop_tabs.picker_active {
        return false;
    }
    let Some(mut picker) = app.desktop_tabs.picker.take() else {
        app.desktop_tabs.picker_active = false;
        return false;
    };
    let Some(lib) = app.lib.clone() else {
        app.desktop_tabs.picker_active = false;
        return false;
    };
    if app.home.is_none() && picker.covered_session != app.document_session {
        app.desktop_tabs.picker_active = false;
        app.desktop_tabs.picker = Some(picker);
        return false;
    }
    let ctx = ui.ctx().clone();
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, theme::BG_SECONDARY);
    crate::widgets::record(ui, "new-file-page", full);
    let width = (full.width() - 64.0).clamp(240.0, 880.0).min(full.width());
    let area =
        Rect::from_min_max(egui::pos2(full.center().x - width / 2.0, full.top() + 56.0), egui::pos2(full.center().x + width / 2.0, full.bottom() - 24.0));
    let mut body = ui.new_child(UiBuilder::new().max_rect(area));
    body.set_clip_rect(area.intersect(full));
    body.style_mut().override_font_id = Some(egui::FontId::proportional(13.0));
    body.spacing_mut().item_spacing = Vec2::new(8.0, 12.0);
    let mut picked = None;
    let mut create = None;
    egui::ScrollArea::vertical().id_salt("new-file-page-scroll").show(&mut body, |ui| {
        ui.horizontal_wrapped(|ui| {
            let button_width = ((ui.available_width() - 16.0) / 3.0).min(112.0);
            ui.add_space(((ui.available_width() - button_width * 3.0 - 16.0) / 2.0).max(0.0));
            for (label, kind, key) in [
                ("Design", a11y_doc::DocumentKind::Design, "tab-picker-new"),
                ("Board", a11y_doc::DocumentKind::Board, "tab-picker-board"),
                ("Slides", a11y_doc::DocumentKind::Deck, "tab-picker-slides"),
            ] {
                let button = ui.add(egui::Button::new(label).corner_radius(18).min_size(Vec2::new(button_width, 36.0)));
                let color = match kind {
                    a11y_doc::DocumentKind::Design => theme::BG_BRAND,
                    a11y_doc::DocumentKind::Board => theme::COMPONENT,
                    a11y_doc::DocumentKind::Deck => theme::DANGER,
                };
                let badge = Rect::from_center_size(egui::pos2(button.rect.left() + 18.0, button.rect.center().y), Vec2::splat(18.0));
                ui.painter().rect_filled(badge, 3.0, color);
                crate::icons::paint(ui.painter(), crate::icons::Icon::File, badge.center(), 12.0, theme::ICON);
                crate::widgets::record(ui, key, button.rect);
                if button.on_hover_text("Create in Drafts").clicked() {
                    create = Some(kind);
                }
            }
        });
        ui.add_space(12.0);
        let search = ui.add_sized(
            [ui.available_width(), 40.0],
            egui::TextEdit::singleline(&mut picker.query).hint_text("Search files by name").margin(egui::Margin { left: 36, right: 12, top: 8, bottom: 8 }),
        );
        crate::icons::paint(
            ui.painter(),
            crate::icons::Icon::Search,
            egui::pos2(search.rect.left() + 18.0, search.rect.center().y),
            16.0,
            theme::ICON_SECONDARY,
        );
        crate::widgets::record(ui, "tab-picker-search", search.rect);
        if !picker.focused {
            search.request_focus();
            picker.focused = true;
        }
        ui.add_space(8.0);
        let query = picker.query.trim().to_lowercase();
        ui.label(egui::RichText::new(if query.is_empty() { "Recents" } else { "Search results" }).size(15.0).strong());
        let mut files = lib.all_files();
        files.sort_by_key(|file| std::cmp::Reverse(file.opened));
        let mut count = 0;
        let mut budget = 2;
        for file in files.iter().filter(|file| if query.is_empty() { file.opened > 0 } else { file.name.to_lowercase().contains(&query) }) {
            count += 1;
            let (row, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::click());
            crate::widgets::record(ui, &format!("tab-picker-file-{}", file.id), row);
            if response.hovered() {
                ui.painter().rect_filled(row, 6.0, theme::BG_MENU_HOVER);
            }
            let thumb = Rect::from_min_size(row.min + Vec2::new(4.0, 4.0), Vec2::new(96.0, 56.0));
            ui.painter().rect_filled(thumb, 4.0, theme::BG);
            ui.painter().rect_stroke(thumb, 4.0, Stroke::new(1.0, theme::BORDER_TRANSLUCENT), egui::StrokeKind::Inside);
            if let Some((texture, size)) = app.desktop_tabs.previews.get(&ctx, &lib, file, &mut budget).filter(|(_, size)| size.x > 0.0 && size.y > 0.0) {
                let scale = (thumb.width() / size.x).min(thumb.height() / size.y);
                ui.painter().image(
                    texture,
                    Rect::from_center_size(thumb.center(), size * scale),
                    Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            let location =
                if file.project == a11y_library::DRAFTS_ID { "Drafts".into() } else { lib.project(&file.project).map(|p| p.name).unwrap_or_default() };
            let text_x = thumb.right() + 16.0;
            let timestamp_width = if row.width() > 600.0 { 160.0 } else { 0.0 };
            let font = egui::FontId::proportional(13.0);
            let title = crate::widgets::elide(ui.painter(), &file.name, &font, (row.right() - text_x - timestamp_width - 12.0).max(1.0));
            ui.painter().text(egui::pos2(text_x, row.center().y - 8.0), egui::Align2::LEFT_CENTER, title, font.clone(), theme::TEXT);
            let location = crate::widgets::elide(ui.painter(), &location, &font, (row.right() - text_x - timestamp_width - 12.0).max(1.0));
            ui.painter().text(egui::pos2(text_x, row.center().y + 12.0), egui::Align2::LEFT_CENTER, location, font.clone(), theme::TEXT_SECONDARY);
            if timestamp_width > 0.0 {
                let time = crate::home::time::relative(crate::home::time::wall_ms(), file.opened);
                ui.painter().text(egui::pos2(row.right() - 8.0, row.center().y), egui::Align2::RIGHT_CENTER, time, font, theme::TEXT_SECONDARY);
            }
            if response.clicked() {
                picked = Some(file.id.clone());
            }
        }
        if count == 0 {
            ui.label(if query.is_empty() { "No recently viewed files yet. Create a file above to get started." } else { "No matching files" });
        }
    });
    if let Some(kind) = create {
        let before = app.lib_file.as_ref().map(|file| file.id.clone());
        app.new_draft_of(kind);
        if app.lib_file.as_ref().map(|file| file.id.clone()) != before {
            app.desktop_tabs.picker_active = false;
        }
    } else if let Some(id) = picked {
        if app.home.is_some() || app.lib_file.as_ref().is_none_or(|file| file.id != id) {
            app.open_library_file(&id);
        }
        if app.home.is_none() && app.lib_file.as_ref().is_some_and(|file| file.id == id) {
            app.desktop_tabs.picker_active = false;
        }
    }
    app.desktop_tabs.picker = Some(picker);
    true
}
