//! Left panel: file header, pages list and the layers tree.

use super::{clipped, layers, scrollbar, wheel_scroll};
use crate::app::{App, MenuKind};
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::menu::{popup_menu, MenuItem, MenuResult};
use crate::widgets::{self, field};
use egui::{Align2, Pos2, Rect, Sense, Ui, Vec2};

pub fn show(app: &mut App, ui: &mut Ui, rect: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, theme::BG);
    widgets::vline(&p, rect.right() - theme::BORDER_WIDTH, rect.top(), rect.bottom(), theme::BORDER);
    let inner = Rect::from_min_max(rect.min, Pos2::new(rect.right() - theme::BORDER_WIDTH, rect.bottom()));
    let x0 = inner.left();
    let mut y = inner.top();

    // ---- header: "<Project> / <File name>", then the save state
    file_header(app, ui, inner, y);
    let tb = Rect::from_min_size(
        Pos2::new(inner.right() - theme::LEFT_SIDEBAR_BTN_RIGHT_PAD - theme::PANEL_ACTION_BUTTON, y + theme::LEFT_ACTION_Y),
        Vec2::splat(theme::PANEL_ACTION_BUTTON),
    );
    if widgets::icon_button(ui, tb, "sidebar", Icon::Sidebar, false, "Hide sidebar").clicked() {
        app.ui.left_collapsed = true;
    }
    y += theme::LEFT_HEADER_HEIGHT;
    widgets::hline(&p, x0, inner.right(), y - 1.0, theme::BORDER);

    if app.ui.rail == Some(crate::app::RailItem::Assets) {
        super::assets::show(app, ui, Rect::from_min_max(Pos2::new(x0, y), inner.max));
        return;
    }

    // A collapsed Layers section yields its space to Pages, unless Find or Dev owns it.
    let pages_fill = app.layers.layers_collapsed && !app.ui.dev_mode && !app.find.open;
    let layers_bottom_y = inner.bottom() - theme::LAYER_HEADER_HEIGHT;

    // ---- pages
    let tr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner.width(), theme::PANEL_TITLE_ROW_HEIGHT));
    section_toggle(ui, tr, "Pages", &mut app.layers.pages_collapsed, 64.0);
    let plus = Rect::from_min_size(
        Pos2::new(tr.right() - theme::PANEL_ACTION_RIGHT_PAD - theme::PANEL_ACTION_BUTTON, tr.top() + 8.0),
        Vec2::splat(theme::PANEL_ACTION_BUTTON),
    );
    if ui.add_enabled_ui(!app.read_only(), |ui| widgets::icon_button(ui, plus, "page-add", Icon::Plus, false, "Add page")).inner.clicked() {
        app.layers.pages_collapsed = false;
        app.layers.page_query.clear();
        app.add_page();
    }
    let search = plus.translate(Vec2::new(-theme::PAGES_SEARCH_DX, 0.0));
    widgets::record(ui, "page-search", search);
    let search_clicked = widgets::icon_button(ui, search, "page-search", Icon::Search, app.layers.page_search_open, "Search pages").clicked();
    if search_clicked {
        app.layers.pages_collapsed = false;
        app.layers.page_search_open = !app.layers.page_search_open;
        app.layers.page_query.clear();
        app.layers.page_scroll = 0.0;
    }
    y += theme::PANEL_TITLE_ROW_HEIGHT;

    if !app.layers.pages_collapsed {
        if app.layers.page_search_open {
            let rect = Rect::from_min_size(Pos2::new(x0 + 8.0, y + 4.0), Vec2::new(inner.width() - 16.0, 28.0));
            let response =
                ui.put(rect, egui::TextEdit::singleline(&mut app.layers.page_query).font(egui::FontId::proportional(13.0)).hint_text("Search pages"));
            widgets::record(ui, "page-search-input", response.rect);
            if search_clicked {
                response.request_focus();
            }
            if response.changed() {
                app.layers.page_scroll = 0.0;
            }
            if (response.has_focus() || response.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                app.layers.page_search_open = false;
                app.layers.page_query.clear();
                response.surrender_focus();
            }
            y += 36.0;
        }
        let n = visible_pages(app).len();
        let visible = n.clamp(1, theme::PAGES_MAX_VISIBLE_ROWS);
        let list_h = if pages_fill { (layers_bottom_y - y - 8.0).max(0.0) } else { visible as f32 * theme::PAGE_ROW_HEIGHT };
        let list = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner.width(), list_h));
        widgets::record(ui, "pages-list", list);
        pages_list(app, ui, list);
        y += list_h + 8.0;
    }
    if pages_fill {
        y = layers_bottom_y.max(y);
    }
    widgets::hline(&p, x0, inner.right(), y - 1.0, theme::BORDER);

    // ---- find and replace takes the place of the layers
    if app.find.open {
        crate::find::panel::show(app, ui, Rect::from_min_max(Pos2::new(x0, y), inner.max));
        return;
    }

    // ---- layers
    let lt = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner.width(), theme::LAYER_HEADER_HEIGHT));
    let dev_list = app.ui.dev_mode && app.dev.left_tab == crate::dev::LeftTab::ReadyForDev;
    if app.ui.dev_mode {
        crate::dev::list::tabs(app, ui, lt);
    } else {
        section_toggle(ui, lt, "Layers", &mut app.layers.layers_collapsed, 40.0);
    }
    if dev_list {
        let below = Rect::from_min_max(Pos2::new(x0, y + theme::LAYER_HEADER_HEIGHT), inner.max);
        crate::dev::list::show(app, ui, below);
        return;
    }
    let fb = Rect::from_min_size(
        Pos2::new(lt.right() - theme::PANEL_ACTION_RIGHT_PAD - theme::PANEL_ACTION_BUTTON, lt.top() + 8.0),
        Vec2::splat(theme::PANEL_ACTION_BUTTON),
    );
    let collapse = fb;
    let fb = fb.translate(Vec2::new(-theme::PANEL_ACTION_BUTTON - 4., 0.));
    if widgets::icon_button(ui, collapse, "layers-collapse", Icon::ChevronsDownUp, false, "Collapse all layers").clicked() {
        app.layers.expanded.clear();
        app.layers.scroll = 0.;
        if app.layers.filter_open {
            app.close_layer_filter();
        }
    }
    widgets::record(ui, "layers-collapse", collapse);
    if widgets::icon_button(ui, fb, "layers-search", Icon::StrokeSettings, app.layers.filter_open, "Filter layers by name").clicked() {
        app.layers.layers_collapsed = false;
        if app.layers.filter_open {
            app.close_layer_filter();
        } else {
            app.open_layer_filter();
        }
    }
    widgets::record(ui, "layers-search", fb);
    y += theme::LAYER_HEADER_HEIGHT;
    if app.layers.layers_collapsed && !app.ui.dev_mode {
        return;
    }
    if app.layers.filter_open {
        let row = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner.width(), 32.0));
        crate::find::filter::show_field(app, ui, row);
        widgets::record(ui, "layers-filter", row);
        y += 32.0;
    }
    let region = Rect::from_min_max(Pos2::new(x0, y), inner.max);
    layers::show(app, ui, region);
}

fn section_toggle(ui: &mut Ui, row: Rect, title: &str, collapsed: &mut bool, actions_width: f32) {
    let hit = Rect::from_min_max(row.min, Pos2::new(row.right() - actions_width, row.bottom()));
    let response = ui.interact(hit, ui.id().with(("section-toggle", title)), Sense::click());
    widgets::record(ui, &format!("section-toggle-{title}"), hit);
    if response.clicked() {
        *collapsed = !*collapsed;
        ui.ctx().request_repaint();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, !*collapsed, title));
    let p = ui.painter();
    if response.hovered() {
        p.rect_filled(hit, 0.0, theme::BG_HOVER);
    }
    icons::paint(p, if *collapsed { Icon::ChevronRight } else { Icon::ChevronDown }, Pos2::new(row.left() + 16.0, row.center().y), 12.0, theme::ICON_SECONDARY);
    p.text(Pos2::new(row.left() + 32.0, row.center().y), Align2::LEFT_CENTER, crate::i18n::tr(title), theme::font_body_strong(), theme::TEXT);
}

fn visible_pages(app: &App) -> Vec<a11y_doc::NodeId> {
    let query = app.layers.page_query.trim().to_lowercase();
    app.doc.pages.iter().copied().filter(|id| query.is_empty() || app.doc.get(*id).is_some_and(|n| n.name.to_lowercase().contains(&query))).collect()
}

fn pages_list(app: &mut App, ui: &mut Ui, list: Rect) {
    let pages = visible_pages(app);
    let n = pages.len();
    let content_h = n as f32 * theme::PAGE_ROW_HEIGHT;
    let mut scroll = app.layers.page_scroll;
    wheel_scroll(ui, list, &mut scroll, content_h);
    app.layers.page_scroll = scroll;
    if pages.is_empty() {
        ui.painter().text(list.center(), Align2::CENTER_CENTER, "No matching pages", egui::FontId::proportional(13.0), theme::TEXT_SECONDARY);
    }
    clipped(ui, list, |ui| {
        let p = ui.painter().clone();
        for (i, pid) in pages.iter().enumerate() {
            let top = list.top() + i as f32 * theme::PAGE_ROW_HEIGHT - scroll;
            let row = Rect::from_min_size(
                Pos2::new(list.left() + theme::PAGE_ROW_INSET, top),
                Vec2::new(list.width() - theme::PAGE_ROW_INSET * 2.0, theme::PAGE_ROW_HEIGHT),
            );
            if row.bottom() < list.top() || row.top() > list.bottom() {
                continue;
            }
            widgets::record(ui, &format!("page-row-{}", pid.0), row);
            let selected = *pid == app.page;
            let name = app.doc.get(*pid).map(|n| n.name.clone()).unwrap_or_default();
            if app.layers.renaming_page == Some(*pid) && !app.read_only() {
                let id = ui.id().with(("page-rename", pid.0));
                let txt_rect = Rect::from_min_max(row.min + Vec2::new(theme::PAGE_ROW_TEXT_PAD, 0.0), row.max);
                p.rect_filled(row, 0.0, theme::BG_SECONDARY);
                if !app.layers.rename_started {
                    ui.memory_mut(|m| m.request_focus(id));
                    app.layers.rename_started = true;
                    app.layers.rename_seen = false;
                }
                let res = field::edit_text(ui, txt_rect, id, &name, theme::font_body(), theme::TEXT, 0.0);
                let focused = ui.memory(|m| m.has_focus(id));
                if focused {
                    app.layers.rename_seen = true;
                }
                if let Some(new_name) = res {
                    if !new_name.trim().is_empty() {
                        app.rename(*pid, new_name.trim());
                    }
                }
                if !focused && app.layers.rename_seen {
                    app.layers.renaming_page = None;
                    app.layers.rename_started = false;
                    app.layers.rename_seen = false;
                }
                continue;
            }
            let r = ui.interact(row, ui.id().with(("page", pid.0)), Sense::click_and_drag());
            if r.secondary_clicked() {
                let at = ui.input(|i| i.pointer.interact_pos()).unwrap_or(row.left_bottom());
                app.layers.page_menu = Some((*pid, at));
            }
            if r.drag_started() && !app.read_only() && app.layers.page_query.trim().is_empty() {
                app.layers.page_drag = Some(*pid);
            }
            if selected {
                p.rect_filled(row, 0.0, theme::BG_SECONDARY);
            } else if r.hovered() && app.layers.page_drag.is_none() {
                p.rect_filled(row, 0.0, theme::BG_HOVER);
            }
            let font = if selected { theme::font_body_strong() } else { theme::font_body() };
            let shown = widgets::elide(&p, &name, &font, row.width() - theme::PAGE_ROW_TEXT_PAD * 2.0);
            p.text(Pos2::new(row.left() + theme::PAGE_ROW_TEXT_PAD, row.center().y), Align2::LEFT_CENTER, shown, font, theme::TEXT);
            if r.double_clicked() && !app.read_only() {
                app.layers.renaming_page = Some(*pid);
                app.layers.rename_started = false;
            } else if r.clicked() && !selected {
                app.switch_page(*pid);
            }
        }
    });
    scrollbar(ui, list, scroll, content_h);
    page_drag(app, ui, list, scroll);
    page_menu(app, ui);
}

/// Drag-to-reorder: shows the insertion line and moves the page on release.
fn page_drag(app: &mut App, ui: &mut Ui, list: Rect, scroll: f32) {
    let Some(dragged) = app.layers.page_drag else { return };
    let n = app.doc.pages.len();
    let (ptr, released) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_released()));
    app.layers.page_drop = None;
    if let Some(pos) = ptr.filter(|p| list.contains(*p)) {
        let slot = ((pos.y - list.top() + scroll) / theme::PAGE_ROW_HEIGHT).round().clamp(0.0, n as f32) as usize;
        app.layers.page_drop = Some(slot);
        let y = list.top() + slot as f32 * theme::PAGE_ROW_HEIGHT - scroll;
        let line = Rect::from_min_max(
            Pos2::new(list.left() + theme::PAGE_ROW_INSET, y - theme::LAYER_DROP_THICKNESS / 2.0),
            Pos2::new(list.right() - theme::PAGE_ROW_INSET, y + theme::LAYER_DROP_THICKNESS / 2.0),
        );
        ui.painter().with_clip_rect(list).rect_filled(line, 0.0, theme::DROP_INDICATOR);
    }
    if released {
        if let (Some(slot), Some(from)) = (app.layers.page_drop.filter(|_| !app.read_only()), app.doc.pages.iter().position(|p| *p == dragged)) {
            app.move_page(dragged, if slot > from { slot - 1 } else { slot });
        }
        app.layers.page_drag = None;
        app.layers.page_drop = None;
    }
}

/// Page row commands, including explicit reordering and read-only states.
fn page_menu(app: &mut App, ui: &mut Ui) {
    let Some((pid, at)) = app.layers.page_menu else { return };
    if !app.doc.pages.contains(&pid) {
        app.layers.page_menu = None;
        return;
    }
    let read_only = app.read_only();
    let position = app.doc.pages.iter().position(|p| *p == pid).unwrap_or(0);
    let items = [
        MenuItem::new("Rename").disabled(read_only),
        MenuItem::new("Duplicate").disabled(read_only),
        MenuItem::new("Delete").disabled(read_only || app.doc.pages.len() <= 1).sep(),
        MenuItem::new("Move up").disabled(read_only || position == 0),
        MenuItem::new("Move down").disabled(read_only || position + 1 == app.doc.pages.len()),
    ];
    match popup_menu(ui.ctx(), egui::Id::new("page-menu"), at, theme::PAGE_MENU_WIDTH, &items, None) {
        MenuResult::Picked(i) => {
            app.layers.page_menu = None;
            match i {
                0 => {
                    app.layers.renaming_page = Some(pid);
                    app.layers.rename_started = false;
                }
                1 => {
                    app.duplicate_page(pid);
                }
                3 => app.move_page(pid, position.saturating_sub(1)),
                4 => app.move_page(pid, position + 1),
                _ => {
                    app.delete_page(pid);
                }
            }
        }
        MenuResult::Closed => app.layers.page_menu = None,
        MenuResult::Open => {}
    }
}

/// Max width of the file-name row (the sidebar button and the menu chevron take the rest).
const HEADER_NAME_W: f32 = theme::LEFT_PANEL_WIDTH - 16.0 - 36.0 - 24.0;

/// File header: "<Project> / <File name>" for library files (double-click renames), the
/// plain name otherwise, and a second line with the save state or "Save to library".
fn file_header(app: &mut App, ui: &mut Ui, inner: Rect, y: f32) {
    let p = ui.painter().clone();
    let x0 = inner.left() + theme::PANEL_PADDING_X;
    let cy = y + theme::LEFT_FILE_NAME_Y + 8.0;
    let name = if app.doc.name.is_empty() { "Untitled".to_string() } else { app.doc.name.clone() };
    let strong = theme::font_large_strong();
    let regular = theme::font_body();
    let slash_w = widgets::text_width(&p, " / ", &regular);
    // Project prefix (library files only), elided so the file name keeps most of the row.
    let prefix = app.lib_file.as_ref().map(|f| widgets::elide(&p, &f.project, &regular, HEADER_NAME_W * 0.45));
    let prefix_w = prefix.as_ref().map(|t| widgets::text_width(&p, t, &regular) + slash_w).unwrap_or(0.0);
    let shown = widgets::elide(&p, &name, &strong, HEADER_NAME_W - prefix_w);
    let name_x = x0 + prefix_w;
    let name_w = widgets::text_width(&p, &shown, &strong);
    let name_rect = Rect::from_min_size(Pos2::new(name_x, cy - 10.0), Vec2::new(name_w.max(8.0), 20.0));
    let hit = Rect::from_min_max(Pos2::new(inner.left() + 8.0, y + 8.0), Pos2::new(name_rect.right() + 28.0, y + 32.0));
    widgets::record(ui, "file-header", hit);

    if app.renaming_file && app.lib_file.is_some() {
        let id = ui.id().with("header-rename");
        let seen_id = id.with("seen");
        let first = !ui.data(|d| d.get_temp::<bool>(seen_id).unwrap_or(false));
        if first {
            ui.memory_mut(|m| m.request_focus(id));
            ui.data_mut(|d| d.insert_temp(seen_id, true));
        }
        let field_rect = Rect::from_min_max(Pos2::new(name_x - 4.0, y + 10.0), Pos2::new(inner.left() + 8.0 + HEADER_NAME_W + 16.0, y + 30.0));
        p.rect_filled(field_rect, theme::cr(theme::RADIUS_MEDIUM), theme::BG_SECONDARY);
        if let Some(t) = &prefix {
            p.text(Pos2::new(x0, cy), Align2::LEFT_CENTER, format!("{t} / "), regular.clone(), theme::TEXT_SECONDARY);
        }
        let res = field::edit_text(ui, field_rect.shrink2(Vec2::new(4.0, 0.0)), id, &name, strong.clone(), theme::TEXT, 0.0);
        if let Some(new_name) = res {
            app.rename_library_file(&new_name);
        }
        let focused = ui.memory(|m| m.has_focus(id));
        if !focused && !first {
            app.renaming_file = false;
            ui.data_mut(|d| d.remove_temp::<bool>(seen_id));
        }
    } else {
        let hr = ui.interact(hit, ui.id().with("file-name"), Sense::click());
        if hr.hovered() {
            p.rect_filled(hit, theme::cr(theme::RADIUS_MEDIUM), theme::BG_HOVER);
        }
        if let Some(t) = &prefix {
            p.text(Pos2::new(x0, cy), Align2::LEFT_CENTER, format!("{t} / "), regular.clone(), theme::TEXT_SECONDARY);
        }
        p.text(Pos2::new(name_x, cy), Align2::LEFT_CENTER, &shown, strong, theme::TEXT);
        icons::paint(&p, Icon::ChevronDown, Pos2::new(name_rect.right() + 10.0, cy), 12.0, theme::ICON_SECONDARY);
        if hr.double_clicked() && app.lib_file.is_some() {
            app.renaming_file = true;
            app.ui.menu = None;
        } else if hr.clicked() {
            app.ui.menu = if app.ui.menu == Some(MenuKind::FileName) { None } else { Some(MenuKind::FileName) };
            app.ui.menu_anchor = Some(hit);
        }
    }

    // Second line: save state for library files, otherwise a way into the library.
    let sub_y = y + theme::LEFT_SUBLABEL_Y + 8.0;
    if app.lib_file.is_some() {
        let text = if app.autosave.pending() { "Saving\u{2026}" } else { "All changes saved" };
        p.text(Pos2::new(x0, sub_y), Align2::LEFT_CENTER, text, theme::font_body(), theme::TEXT_SECONDARY);
    } else if app.lib.is_some() {
        let label = "Save to library";
        let w = widgets::text_width(&p, label, &theme::font_body());
        let lr = Rect::from_min_size(Pos2::new(x0 - 2.0, sub_y - 9.0), Vec2::new(w + 4.0, 18.0));
        let resp = ui.interact(lr, ui.id().with("save-to-library"), Sense::click());
        let col = if resp.hovered() { theme::ICON_SELECTED } else { theme::TEXT_BRAND };
        p.text(Pos2::new(x0, sub_y), Align2::LEFT_CENTER, label, theme::font_body(), col);
        widgets::record(ui, "save-to-library", lr);
        if resp.clicked() {
            app.begin_save_to_library();
        }
    }
}
