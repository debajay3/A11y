//! Typography section of the inspector. Edits the selected character range
//! while a text session is open (splitting and merging runs), otherwise every
//! selected text layer. Properties that differ over the range show "Mixed".

use super::properties::Pane;
use super::properties::{open_picker, row_end, PickTarget};
use super::var_bind;
use crate::app::App;
use crate::canvas::textsession as ts;
use crate::layout;
use crate::richtext::{self, ListKind, Summary};
use crate::theme;
use crate::widgets::field::{self, Prefix};
use crate::widgets::menu::dropdown;
use crate::widgets::{self};
use a11y_doc::*;
use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

const WEIGHTS: [(&str, u16); 9] = [
    ("Thin", 100),
    ("Extra Light", 200),
    ("Light", 300),
    ("Regular", 400),
    ("Medium", 500),
    ("Semi Bold", 600),
    ("Bold", 700),
    ("Extra Bold", 800),
    ("Black", 900),
];

/// Combines two summaries: properties that differ become mixed.
pub fn combine(a: &Summary, b: &Summary) -> Summary {
    fn m<T: PartialEq + Clone>(x: &Option<T>, y: &Option<T>) -> Option<T> {
        if x == y {
            x.clone()
        } else {
            None
        }
    }
    Summary {
        family: m(&a.family, &b.family),
        weight: m(&a.weight, &b.weight),
        italic: m(&a.italic, &b.italic),
        size: m(&a.size, &b.size),
        line_height: m(&a.line_height, &b.line_height),
        letter_spacing: m(&a.letter_spacing, &b.letter_spacing),
        fills: m(&a.fills, &b.fills),
        decoration: m(&a.decoration, &b.decoration),
        case: m(&a.case, &b.case),
        features: m(&a.features, &b.features),
    }
}

/// Summary over whole text layers (not editing).
pub fn nodes_summary(app: &App, sel: &[NodeId]) -> Option<Summary> {
    sel.iter()
        .filter_map(|id| match app.doc.get(*id).map(|n| &n.kind) {
            Some(NodeKind::Text(t)) => Some(richtext::summary(t, 0..t.content.len())),
            _ => None,
        })
        .reduce(|a, b| combine(&a, &b))
}

fn editing(app: &App, sel: &[NodeId]) -> bool {
    app.canvas.text.as_ref().is_some_and(|s| sel.contains(&s.id))
}

/// Applies `f` to the character range being edited, or to every selected text layer.
pub fn set_style(app: &mut App, sel: &[NodeId], f: impl Fn(&mut TextStyle)) {
    if editing(app, sel) {
        ts::style_selection_as(app, &f, crate::textedit::EditKind::Style);
        return;
    }
    app.edit_nodes(sel, |n| {
        if let NodeKind::Text(t) = &mut n.kind {
            richtext::apply_all(t, &f);
            n.size = layout::fit_text(t, n.size);
        }
    });
}

/// Applies `f` to the base style only (paragraph level fields such as alignment).
fn set_base(app: &mut App, sel: &[NodeId], f: impl Fn(&mut TextStyle)) {
    if editing(app, sel) {
        ts::base_style(app, &f);
        return;
    }
    app.edit_nodes(sel, |n| {
        if let NodeKind::Text(t) = &mut n.kind {
            f(&mut t.style);
            n.size = layout::fit_text(t, n.size);
        }
    });
}

fn weight_name(w: u16) -> &'static str {
    WEIGHTS.iter().min_by_key(|x| (x.1 as i32 - w as i32).abs()).map(|x| x.0).unwrap_or("Regular")
}

fn solid_of(fills: &[Paint]) -> Option<(Color, f32)> {
    fills.iter().find(|p| p.visible).and_then(|p| match &p.kind {
        PaintKind::Solid(c) => Some((*c, p.opacity)),
        _ => None,
    })
}

pub(super) fn section(app: &mut App, ui: &mut Ui, pane: &mut Pane, sel: &[NodeId], t: &TextProps) {
    let in_session = editing(app, sel);
    let sum = if in_session { ts::session_summary(app) } else { nodes_summary(app, sel) };
    let Some(sum) = sum else { return };
    use crate::icons::Icon;
    use crate::widgets::menu::{menu_button, popup_menu, MenuItem, MenuResult};

    // ---- header: text styles (4 dots), as in Figma
    let sb = pane.rect(theme::SECTION_TRAILING_X, -theme::SECTION_TITLE_HEIGHT + 8.0, theme::PANEL_ACTION_BUTTON, theme::PANEL_ACTION_BUTTON);
    let styles_id = ui.id().with("typo-styles");
    let styles_open = ui.data(|d| d.get_temp::<bool>(styles_id)).unwrap_or(false);
    widgets::record(ui, "typo-styles", sb);
    if widgets::icon_button(ui, sb, "typo-styles", Icon::Styles, styles_open, "Apply text style").clicked() {
        ui.data_mut(|d| d.insert_temp(styles_id, !styles_open));
    }
    if styles_open {
        let entries: Vec<(String, String)> =
            crate::styles::style_entries(&app.doc, true).into_iter().map(|e| (e.key.clone(), app.doc.style_name(&e.key).to_string())).collect();
        let items: Vec<MenuItem> = if entries.is_empty() {
            vec![MenuItem::new("No text styles").disabled(true)]
        } else {
            entries.iter().map(|(_, n)| MenuItem::new(n.clone())).collect()
        };
        match popup_menu(ui.ctx(), styles_id.with("menu"), Pos2::new(sb.right() - 168.0, sb.bottom() + 4.0), 168.0, &items, Some(sb)) {
            MenuResult::Picked(i) => {
                ui.data_mut(|d| d.insert_temp(styles_id, false));
                if let Some((key, _)) = entries.get(i) {
                    app.apply_style(sel, key);
                }
            }
            MenuResult::Closed => {
                ui.data_mut(|d| d.insert_temp(styles_id, false));
            }
            MenuResult::Open => {}
        }
    }

    // ---- family (full width)
    let fam_label = sum.family.clone().unwrap_or_else(|| "Mixed".to_string());
    if let Some(f) = family_picker(ui, pane.full(0.0), &fam_label) {
        set_style(app, sel, |s| s.font_family = f.clone());
        app.fonts.load_for(&app.doc);
    }
    pane.y += theme::FIELD_HEIGHT + 8.0;

    // ---- weight + size (the size has a presets menu, like Figma's combo box)
    let names: Vec<String> = WEIGHTS.iter().map(|w| w.0.to_string()).collect();
    let cur = sum.weight.map(weight_name).unwrap_or("Mixed");
    if let Some(i) = dropdown(ui, pane.col(0, 0.0), "font-weight", cur, &names) {
        let w = WEIGHTS[i].1;
        set_style(app, sel, |s| s.font_weight = w);
        app.fonts.load_for(&app.doc);
    }
    let col1 = pane.col(1, 0.0);
    ui.painter().rect_filled(col1, theme::cr(theme::RADIUS_MEDIUM), theme::BG_SECONDARY);
    let fs_r = Rect::from_min_max(col1.min, Pos2::new(col1.right() - 24.0, col1.bottom()));
    if let Some(v) = var_bind::numeric(app, ui, fs_r, sel, &["fontSize"], |ui| field::num_field(ui, fs_r, "font-size", Prefix::None, sum.size, "")) {
        let v = v.max(1.0);
        set_style(app, sel, |s| s.font_size = v);
    }
    const SIZES: [f32; 14] = [10., 11., 12., 13., 14., 16., 20., 24., 32., 36., 40., 48., 64., 96.];
    let size_items: Vec<MenuItem> = SIZES.iter().map(|v| MenuItem::new(format!("{v}"))).collect();
    let chev = Rect::from_min_max(Pos2::new(col1.right() - 24.0, col1.top()), col1.max);
    if let Some(i) = menu_button(ui, chev, "font-size-presets", Icon::ChevronDown, &size_items) {
        let v = SIZES[i];
        set_style(app, sel, |s| s.font_size = v);
    }
    pane.y += theme::FIELD_HEIGHT + 8.0;

    // ---- captioned Line height + Letter spacing
    caption_pair(ui, pane, "Line height", Some("Letter spacing"));
    // Shown the way it is stored, as Figma does: a percentage stays "130%", pixels stay pixels.
    let pct = matches!(sum.line_height, Some(LineHeight::Percent(_)));
    let lh = match sum.line_height {
        Some(LineHeight::Percent(p)) => Some((p * 10.0).round() / 10.0),
        Some(l) => Some(
            richtext::line_height_px(l, sum.size.unwrap_or(t.style.font_size))
                .unwrap_or_else(|| ((sum.size.unwrap_or(t.style.font_size) * 1.21) * 10.0).round() / 10.0),
        ),
        None => None,
    };
    if let Some(v) = field::num_field(ui, pane.col(0, 0.0), "line-height", Prefix::Icon(Icon::LineHeight), lh, if pct { "%" } else { "" }) {
        let v = v.max(1.0);
        set_style(app, sel, |s| s.line_height = if pct { LineHeight::Percent(v) } else { LineHeight::Pixels(v) });
    }
    if let Some(v) = field::num_field(ui, pane.col(1, 0.0), "letter-spacing", Prefix::Icon(Icon::LetterSpacing), sum.letter_spacing, "") {
        set_style(app, sel, |s| s.letter_spacing = v);
    }
    row_end(pane);

    // ---- Alignment: horizontal and vertical (paragraph level: always the base style), then
    // the type settings button, as in Figma.
    caption_pair(ui, pane, "Alignment", None);
    let seg_w = theme::FIELD_WIDTH_HALF / 3.0;
    let cur = match t.style.align_h {
        TextAlignH::Left | TextAlignH::Justified => 0,
        TextAlignH::Center => 1,
        TextAlignH::Right => 2,
    };
    if let Some(i) =
        super::properties::segmented_w(ui, pane, theme::SECTION_CONTENT_X, seg_w, "text-align", &[Icon::TextLeft, Icon::TextCenter, Icon::TextRight], Some(cur))
    {
        let a = [TextAlignH::Left, TextAlignH::Center, TextAlignH::Right][i];
        set_base(app, sel, |s| s.align_h = a);
    }
    let cur_v = match t.style.align_v {
        TextAlignV::Top => 0,
        TextAlignV::Center => 1,
        TextAlignV::Bottom => 2,
    };
    if let Some(i) =
        super::properties::segmented_w(ui, pane, theme::FIELD_COL_X[1], seg_w, "text-valign", &[Icon::TextTop, Icon::TextMiddle, Icon::TextBottom], Some(cur_v))
    {
        let a = [TextAlignV::Top, TextAlignV::Center, TextAlignV::Bottom][i];
        set_base(app, sel, |s| s.align_v = a);
    }
    let tb = pane.rect(theme::SECTION_TRAILING_X, 0.0, theme::PANEL_ACTION_BUTTON, theme::PANEL_ACTION_BUTTON);
    let details_open = app.props.pop.as_ref().is_some_and(|p| p.kind == super::effects::PopKind::TextDetails);
    widgets::record(ui, "type-details", tb);
    if widgets::icon_button(ui, tb, "type-details", Icon::AlSettings, details_open, "Type settings").clicked() {
        app.props.pop = (!details_open).then(|| super::effects::PopState { kind: super::effects::PopKind::TextDetails, anchor: tb, ids: sel.to_vec() });
    }
    row_end(pane);
}

/// Small grey captions over the two field columns ("Line height" / "Letter spacing").
fn caption_pair(ui: &Ui, pane: &mut Pane, left: &str, right: Option<&str>) {
    let font = theme::font_small_medium();
    let y = pane.rect(0.0, 0.0, 1.0, theme::SUBLABEL_HEIGHT).center().y;
    let x0 = pane.rect(theme::FIELD_COL_X[0], 0.0, 1.0, 1.0).left();
    ui.painter().text(Pos2::new(x0, y), Align2::LEFT_CENTER, crate::i18n::tr(left), font.clone(), theme::TEXT_SECONDARY);
    if let Some(r) = right {
        let x1 = pane.rect(theme::FIELD_COL_X[1], 0.0, 1.0, 1.0).left();
        ui.painter().text(Pos2::new(x1, y), Align2::LEFT_CENTER, crate::i18n::tr(r), font, theme::TEXT_SECONDARY);
    }
    pane.y += theme::SUBLABEL_HEIGHT + 4.0;
}

/// The Fill section of text layers: the text colour (`TextStyle::fills`, per character range
/// while a text session has a selection) with the variable bind button.
pub(super) fn fill_section(app: &mut App, ui: &mut Ui, pane: &mut Pane, sel: &[NodeId]) {
    let sum = if editing(app, sel) { ts::session_summary(app) } else { nodes_summary(app, sel) };
    if let Some(sum) = sum {
        color_row(app, ui, pane, sel, &sum);
    }
}

/// "+" in the text Fill header: gives text without a visible colour a black one.
pub(super) fn add_fill(app: &mut App, sel: &[NodeId]) {
    set_style(app, sel, |st| {
        if !st.fills.iter().any(|p| p.visible) {
            st.fills.insert(0, Paint::solid(Color::rgba(0, 0, 0, 255)));
        }
    });
}

/// The text colour row, drawn like every other paint row (Figma): one rounded field with the
/// swatch, hex | opacity %, then the eye and minus buttons.
fn color_row(app: &mut App, ui: &mut Ui, pane: &mut Pane, sel: &[NodeId], sum: &Summary) {
    use super::properties::{PAINT_DIVIDER_X, PAINT_GROUP_W};
    pane.y += 4.0;
    let g = pane.rect(theme::SWATCH_ROW_X, 0.0, PAINT_GROUP_W, theme::FIELD_HEIGHT);
    let sw = Rect::from_min_size(Pos2::new(g.left() + 4.0, g.center().y - theme::SWATCH_SIZE / 2.0), Vec2::splat(theme::SWATCH_SIZE));
    let hex_r =
        Rect::from_min_max(Pos2::new(g.left() + theme::FIELD_PREFIX_X + theme::FIELD_PREFIX_ICON, g.top()), Pos2::new(g.left() + PAINT_DIVIDER_X, g.bottom()));
    let op_r = Rect::from_min_max(Pos2::new(g.left() + PAINT_DIVIDER_X + 1.0, g.top()), Pos2::new(g.right() - 16.0, g.bottom()));
    let eye_r = pane.rect(theme::RIGHT_NAME_ACTION_X[1] - 1.0 + 4.0, 0.0, theme::PANEL_ACTION_BUTTON, theme::PANEL_ACTION_BUTTON);
    let minus_r = pane.rect(theme::SECTION_TRAILING_X, 0.0, theme::PANEL_ACTION_BUTTON, theme::PANEL_ACTION_BUTTON);
    ui.painter().rect_filled(g, theme::cr(theme::RADIUS_MEDIUM), theme::BG_SECONDARY);
    let font = theme::font_body();
    let solid = sum.fills.as_deref().and_then(solid_of);
    let mut shown = false;
    match (&sum.fills, solid) {
        (Some(_), Some((c, op))) => {
            shown = true;
            let col = {
                let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                Color32::from_rgba_unmultiplied(f(c.r), f(c.g), f(c.b), f(c.a * op))
            };
            widgets::swatch(ui.painter(), sw, col);
            widgets::record(ui, "text-sw", sw);
            widgets::record(ui, "text-hex", hex_r);
            let swr = ui.interact(sw.expand(2.0), ui.id().with("typo-sw"), Sense::click());
            // A variable binds the whole layer's colour (key `fills/0`, as the renderer resolves it).
            let field_r = Rect::from_min_max(hex_r.min, Pos2::new(g.right(), hex_r.bottom()));
            let bound = var_bind::pill_field(app, ui, field_r, sel, &["fills/0"]);
            if swr.clicked() && !bound {
                open_picker(app, PickTarget::TextFill, col, sw, sel.to_vec());
            }
            if !bound {
                widgets::vline(ui.painter(), g.left() + PAINT_DIVIDER_X, g.top(), g.bottom(), theme::BG);
                if let Some(s) = field::edit_text(ui, hex_r, ui.id().with("text-hex"), &c.to_hex(), font.clone(), theme::TEXT, 0.0) {
                    if let Some(nc) = Color::from_hex_input(&s) {
                        set_style(app, sel, |st| set_solid(st, Color { a: c.a, ..nc }, None));
                    }
                }
                // Not offered while a character range is being edited: bindings are per layer.
                if !editing(app, sel) {
                    var_bind::hover_button(app, ui, hex_r, sel, &["fills/0"], VariableKind::Color);
                }
                let pct = format!("{}", (op * 100.0).round() as i32);
                if let Some(s) = field::edit_text(ui, op_r, ui.id().with("text-op"), &pct, font.clone(), theme::TEXT, 8.0) {
                    if let Some(v) = field::parse_number(&s) {
                        let o = (v / 100.0).clamp(0.0, 1.0);
                        set_style(app, sel, |st| set_solid(st, c, Some(o)));
                    }
                }
                let pct_x = g.right() - 8.0 - widgets::text_width(ui.painter(), "%", &font);
                widgets::text_on_baseline(ui.painter(), pct_x, widgets::centered_baseline(g, &font), "%", font.clone(), theme::TEXT_SECONDARY);
            }
        }
        (None, _) => {
            widgets::swatch(ui.painter(), sw, Color32::TRANSPARENT);
            widgets::field_text(ui.painter(), hex_r, 0.0, 4.0, "Mixed", font.clone(), theme::TEXT);
        }
        _ => {
            widgets::swatch(ui.painter(), sw, Color32::TRANSPARENT);
            widgets::field_text(ui.painter(), hex_r, 0.0, 4.0, "Gradient / image", font.clone(), theme::TEXT);
        }
    }
    if shown {
        if widgets::icon_button(ui, eye_r, "text-fill-eye", crate::icons::Icon::Eye, false, "Hide fill").clicked() {
            set_style(app, sel, |st| {
                if let Some(p) = st.fills.iter_mut().find(|p| p.visible) {
                    p.visible = false;
                }
            });
        }
        if widgets::icon_button(ui, minus_r, "text-fill-minus", crate::icons::Icon::Minus, false, "Remove fill").clicked() {
            set_style(app, sel, |st| {
                if let Some(i) = st.fills.iter().position(|p| p.visible) {
                    st.fills.remove(i);
                }
            });
        }
    }
    pane.y += theme::FIELD_HEIGHT + 8.0;
}

/// Sets the first fill to a solid colour (keeping other paints), optionally changing its opacity.
pub fn set_solid(st: &mut TextStyle, c: Color, opacity: Option<f32>) {
    match st.fills.iter_mut().find(|p| p.visible) {
        Some(p) => {
            p.kind = PaintKind::Solid(c);
            if let Some(o) = opacity {
                p.opacity = o;
            }
        }
        None => {
            let mut p = Paint::solid(c);
            if let Some(o) = opacity {
                p.opacity = o;
            }
            st.fills.push(p);
        }
    }
}

// ------------------------------------------------------------------ font family picker
fn family_picker(ui: &mut Ui, rect: Rect, label: &str) -> Option<String> {
    let id = ui.id().with("font-family");
    #[cfg(test)]
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("field-rect", format!("{:?}", "font-family"))), rect));
    let open_id = id.with("open");
    let open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let r = ui.interact(rect, id, Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, theme::cr(theme::RADIUS_MEDIUM), theme::BG_SECONDARY);
    if r.hovered() || open {
        p.rect_stroke(rect, theme::cr(theme::RADIUS_MEDIUM), Stroke::new(1.0, if open { theme::BORDER_SELECTED } else { theme::BORDER }), StrokeKind::Inside);
    }
    let font = theme::font_body();
    let shown = widgets::elide(p, label, &font, rect.width() - 28.0);
    p.text(Pos2::new(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, shown, font, theme::TEXT);
    crate::icons::paint(p, crate::icons::Icon::ChevronDown, Pos2::new(rect.right() - 12.0, rect.center().y), 12.0, theme::ICON_SECONDARY);
    if r.clicked() {
        ui.data_mut(|d| {
            d.insert_temp(open_id, !open);
            d.insert_temp(id.with("q"), String::new());
        });
    }
    if !open {
        return None;
    }
    let ctx = ui.ctx().clone();
    let mut picked = None;
    let mut close = false;
    let pos = Pos2::new(rect.left() - 4.0, rect.bottom() + 2.0);
    let w = rect.width() + 8.0;
    let area = egui::Area::new(id.with("popup")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
        let panel = Rect::from_min_size(pos, Vec2::new(w, 296.0));
        ui.allocate_exact_size(panel.size(), Sense::hover());
        widgets::menu_panel(ui.painter(), panel, theme::MENU_RADIUS);
        let search = Rect::from_min_size(panel.min + Vec2::new(8.0, 8.0), Vec2::new(w - 16.0, theme::FIELD_HEIGHT));
        let mut q = ui.data(|d| d.get_temp::<String>(id.with("q"))).unwrap_or_default();
        let qid = id.with("q-edit");
        field::field_bg(ui, search, qid);
        let te = egui::TextEdit::singleline(&mut q)
            .id(qid)
            .frame(egui::Frame::NONE)
            .hint_text("Search fonts")
            .font(theme::font_body())
            .text_color(theme::TEXT)
            .margin(egui::Margin::symmetric(8, 0))
            .vertical_align(egui::Align::Center)
            .desired_width(search.width());
        let resp = ui.put(search, te);
        if !resp.has_focus() && !ui.data(|d| d.get_temp::<bool>(id.with("focused"))).unwrap_or(false) {
            resp.request_focus();
            ui.data_mut(|d| d.insert_temp(id.with("focused"), true));
        }
        ui.data_mut(|d| d.insert_temp(id.with("q"), q.clone()));
        let families = families_cached(&ctx);
        let needle = q.to_lowercase();
        let list: Vec<&String> = families.iter().filter(|f| needle.is_empty() || f.to_lowercase().contains(&needle)).collect();
        let body = Rect::from_min_max(panel.min + Vec2::new(0.0, 8.0 + theme::FIELD_HEIGHT + 4.0), panel.max - Vec2::new(0.0, 8.0));
        let row_h = theme::MENU_ITEM_HEIGHT;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
        child.set_clip_rect(body);
        if resp.has_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(f) = list.first() {
                picked = Some((*f).clone());
            }
        }
        egui::ScrollArea::vertical().max_height(body.height()).auto_shrink([false, false]).show_rows(&mut child, row_h, list.len(), |ui, range| {
            for i in range {
                let (row, rr) = ui.allocate_exact_size(Vec2::new(body.width(), row_h), Sense::click());
                let cur = list[i].eq_ignore_ascii_case(label);
                if rr.hovered() {
                    ui.painter().rect_filled(row.shrink2(Vec2::new(theme::MENU_PILL_INSET, 0.0)), theme::cr(theme::MENU_PILL_RADIUS), theme::BG_MENU_SELECTED);
                }
                if cur {
                    crate::icons::paint(
                        ui.painter(),
                        crate::icons::Icon::Check,
                        Pos2::new(row.left() + 20.0, row.center().y),
                        theme::MENU_ICON_SIZE,
                        theme::TEXT,
                    );
                }
                ui.painter().text(Pos2::new(row.left() + 36.0, row.center().y), Align2::LEFT_CENTER, list[i], theme::font_menu(), theme::TEXT);
                if rr.clicked() {
                    picked = Some(list[i].clone());
                }
            }
        });
        if list.is_empty() {
            ui.painter().text(body.left_top() + Vec2::new(16.0, 12.0), Align2::LEFT_CENTER, "No matching fonts", theme::font_menu(), theme::TEXT_SECONDARY);
        }
        panel
    });
    let (pressed, ptr, esc) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos(), i.key_pressed(egui::Key::Escape)));
    if esc || (pressed && ptr.is_some_and(|p| !area.response.rect.contains(p) && !rect.contains(p))) || picked.is_some() {
        close = true;
    }
    if close {
        ui.data_mut(|d| {
            d.insert_temp(open_id, false);
            d.insert_temp(id.with("focused"), false);
        });
    }
    picked
}

/// Installed families, cached per font generation.
fn families_cached(ctx: &egui::Context) -> std::sync::Arc<Vec<String>> {
    let key = egui::Id::new("typo-families");
    let gen = a11y_render::font_generation();
    if let Some((g, v)) = ctx.data(|d| d.get_temp::<(usize, std::sync::Arc<Vec<String>>)>(key)) {
        if g == gen {
            return v;
        }
    }
    let v = std::sync::Arc::new(a11y_render::available_families());
    ctx.data_mut(|d| d.insert_temp(key, (gen, v.clone())));
    v
}

// ------------------------------------------------------------------ type settings: Details
const DETAILS_W: f32 = 312.0;
const DETAIL_LABEL_X: f32 = 16.0;
const DETAIL_CONTROL_X: f32 = 152.0;
const DETAIL_CONTROL_W: f32 = 144.0;
const SET_CHIP_W: f32 = 32.0;
const SET_CHIP_GAP: f32 = 2.0;
const SETS_PER_ROW: usize = 8;

/// Segmented control with text labels inside `rect` (items share its width).
fn seg_rect(ui: &mut Ui, rect: Rect, key: &str, labels: &[&str], selected: Option<usize>) -> Option<usize> {
    let mut out = None;
    let n = labels.len();
    let w = rect.width() / n as f32;
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(rect.left() + i as f32 * w, rect.top()), Vec2::new(w, rect.height()));
        let radius = match (i == 0, i + 1 == n) {
            (true, true) => theme::cr(theme::RADIUS_MEDIUM),
            (true, false) => theme::cr_each(theme::RADIUS_MEDIUM, 0, 0, theme::RADIUS_MEDIUM),
            (false, true) => theme::cr_each(0, theme::RADIUS_MEDIUM, theme::RADIUS_MEDIUM, 0),
            _ => theme::cr(0),
        };
        let resp = ui.interact(r, ui.id().with(("segr", key, i)), Sense::click());
        let sel = selected == Some(i);
        let bg = if sel {
            theme::BG_TERTIARY
        } else if resp.hovered() {
            theme::BG_TERTIARY.gamma_multiply(0.6)
        } else {
            theme::BG_SECONDARY
        };
        ui.painter().rect_filled(r, radius, bg);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, theme::font_body_strong(), if sel { theme::ICON } else { theme::ICON_SECONDARY });
        if i > 0 {
            widgets::vline(ui.painter(), r.left(), r.top(), r.bottom(), theme::BG);
        }
        if resp.clicked() {
            out = Some(i);
        }
    }
    out
}

/// A labelled row of the Details popover (32px pitch). `dim` greys the label (feature missing in the font).
fn detail_row(ui: &mut Ui, body: Rect, y: f32, label: &str, dim: bool, control: impl FnOnce(&mut Ui, Rect)) {
    let line = Rect::from_min_size(Pos2::new(body.left(), body.top() + 8.0 + y), Vec2::new(body.width(), 24.0));
    let font = theme::font_body();
    let color = if dim { theme::TEXT_TERTIARY } else { theme::TEXT_SECONDARY };
    widgets::text_on_baseline(ui.painter(), body.left() + DETAIL_LABEL_X, widgets::centered_baseline(line, &font), label, font, color);
    control(ui, Rect::from_min_size(Pos2::new(body.left() + DETAIL_CONTROL_X, line.top()), Vec2::new(DETAIL_CONTROL_W, 24.0)));
}

/// OpenType feature tags of the face a style resolves to, cached per font generation.
fn features_cached(ctx: &egui::Context, family: &str, weight: u16, italic: bool) -> std::sync::Arc<Vec<String>> {
    let key = egui::Id::new(("typo-features", family, weight, italic));
    let gen = a11y_render::font_generation();
    if let Some((g, v)) = ctx.data(|d| d.get_temp::<(usize, std::sync::Arc<Vec<String>>)>(key)) {
        if g == gen {
            return v;
        }
    }
    let v = std::sync::Arc::new(a11y_render::font_features(family, weight, italic));
    ctx.data_mut(|d| d.insert_temp(key, (gen, v.clone())));
    v
}

/// Applies `f` to the text properties (paragraph settings, lists, direction) of the edited text or of every selected layer.
pub fn set_text_props(app: &mut App, sel: &[NodeId], f: impl Fn(&mut TextProps)) {
    if editing(app, sel) {
        ts::edit_text_props(app, &f);
        return;
    }
    app.edit_nodes(sel, |n| {
        if let NodeKind::Text(t) = &mut n.kind {
            f(t);
            n.size = layout::fit_text(t, n.size);
        }
    });
}

/// Sets (`Some`) or removes (`None`) OpenType features on the edited range / selected layers.
fn set_features(app: &mut App, sel: &[NodeId], changes: Vec<(&str, Option<u32>)>) {
    let changes: Vec<(String, Option<u32>)> = changes.into_iter().map(|(t, v)| (t.to_string(), v)).collect();
    set_style(app, sel, move |s| {
        for (tag, v) in &changes {
            richtext::set_feature(&mut s.features, tag, *v);
        }
    });
}

/// Rows of the Details popover for a font with `sets` stylistic sets.
fn details_rows(sets: usize) -> f32 {
    let chips = if sets == 0 { 0 } else { 1 + sets.div_ceil(SETS_PER_ROW) };
    (4 + 7 + chips + 7) as f32 + 0.25
}

/// The Details popover of the type settings: number styles, fractions, ligatures, stylistic sets and paragraph settings.
pub(super) fn details_popover(app: &mut App, ui: &mut Ui, region: Rect, st: &super::effects::PopState) {
    let ctx = ui.ctx().clone();
    let ids = st.ids.clone();
    let Some(t) = ids.first().and_then(|id| match app.doc.get(*id).map(|n| &n.kind) {
        Some(NodeKind::Text(t)) => Some(t.clone()),
        _ => None,
    }) else {
        app.props.pop = None;
        return;
    };
    let sum = if editing(app, &ids) { ts::session_summary(app) } else { nodes_summary(app, &ids) };
    let Some(sum) = sum else {
        app.props.pop = None;
        return;
    };
    let feats = sum.features.clone().unwrap_or_default();
    let family = sum.family.clone().unwrap_or_else(|| t.style.font_family.clone());
    let available = features_cached(&ctx, &family, sum.weight.unwrap_or(t.style.font_weight), sum.italic.unwrap_or(t.style.italic));
    let has = |tag: &str| available.is_empty() || available.iter().any(|f| f == tag);
    let sets: Vec<u32> = (1..=20u32).filter(|i| available.iter().any(|f| *f == format!("ss{i:02}"))).collect();
    let height = widgets::popover::HEADER_H + 8.0 + details_rows(sets.len()) * widgets::popover::ROW_H + 8.0;
    let val = |tag: &str| richtext::feature_value(&feats, tag);
    let pop = widgets::popover::show(&ctx, egui::Id::new("inspector-popover"), st.anchor, region, DETAILS_W, height, "Type settings", |ui, body| {
        let y = std::cell::Cell::new(0.0f32);
        let next = || {
            let v = y.get();
            y.set(v + widgets::popover::ROW_H);
            v
        };

        // ---- style: decoration, letter case, italic and lists (Figma keeps these here)
        let decos = ["None", "Underline", "Strikethrough"];
        let cur = match sum.decoration {
            Some(TextDecoration::Underline) => 1,
            Some(TextDecoration::Strikethrough) => 2,
            _ => 0,
        };
        detail_row(ui, body, next(), "Decoration", false, |ui, r| {
            let items = decos.map(String::from);
            if let Some(i) = dropdown(ui, r, "det-deco", decos[cur], &items) {
                let d = [TextDecoration::None, TextDecoration::Underline, TextDecoration::Strikethrough][i];
                set_style(app, &ids, |s| s.decoration = d);
            }
        });
        let cases = ["As typed", "Uppercase", "Lowercase", "Title case"];
        let cur = match sum.case {
            Some(TextCase::Upper) => 1,
            Some(TextCase::Lower) => 2,
            Some(TextCase::Title) => 3,
            _ => 0,
        };
        detail_row(ui, body, next(), "Letter case", false, |ui, r| {
            let items = cases.map(String::from);
            if let Some(i) = dropdown(ui, r, "det-case", cases[cur], &items) {
                let c = [TextCase::Original, TextCase::Upper, TextCase::Lower, TextCase::Title][i];
                set_style(app, &ids, |s| s.case = c);
            }
        });
        let styles = ["Normal", "Italic"];
        let cur = usize::from(sum.italic.unwrap_or(false));
        detail_row(ui, body, next(), "Style", false, |ui, r| {
            let items = styles.map(String::from);
            if let Some(i) = dropdown(ui, r, "det-italic", styles[cur], &items) {
                set_style(app, &ids, |s| s.italic = i == 1);
                app.fonts.load_for(&app.doc);
            }
        });
        let lists = ["None", "Bulleted", "Numbered"];
        let cur = match richtext::list_kind_in(&t, 0..t.content.len()) {
            Some(ListKind::Bullet) => 1,
            Some(_) => 2,
            None => 0,
        };
        detail_row(ui, body, next(), "List", false, |ui, r| {
            let items = lists.map(String::from);
            if let Some(i) = dropdown(ui, r, "det-list", lists[cur], &items) {
                if i != cur {
                    // the command toggles: switching kinds or turning the current one off
                    let kind = match (i, cur) {
                        (1, _) => ListKind::Bullet,
                        (2, _) => ListKind::Numbered,
                        (_, 1) => ListKind::Bullet,
                        _ => ListKind::Numbered,
                    };
                    ts::text_command(app, ts::TextCmd::List(kind));
                }
            }
        });

        // ---- numbers
        let spacing = ["Default", "Tabular", "Proportional"];
        let cur = if val("tnum") == Some(1) {
            1
        } else if val("pnum") == Some(1) {
            2
        } else {
            0
        };
        detail_row(ui, body, next(), "Number spacing", !has("tnum"), |ui, r| {
            let items = spacing.map(String::from);
            if let Some(i) = dropdown(ui, r, "det-spacing", spacing[cur], &items) {
                let (tn, pn) = match i {
                    1 => (Some(1), None),
                    2 => (None, Some(1)),
                    _ => (None, None),
                };
                set_features(app, &ids, vec![("tnum", tn), ("pnum", pn)]);
            }
        });
        let figures = ["Default", "Lining", "Oldstyle"];
        let cur = if val("lnum") == Some(1) {
            1
        } else if val("onum") == Some(1) {
            2
        } else {
            0
        };
        detail_row(ui, body, next(), "Number style", !has("lnum") && !has("onum"), |ui, r| {
            let items = figures.map(String::from);
            if let Some(i) = dropdown(ui, r, "det-figures", figures[cur], &items) {
                let (l, o) = match i {
                    1 => (Some(1), None),
                    2 => (None, Some(1)),
                    _ => (None, None),
                };
                set_features(app, &ids, vec![("lnum", l), ("onum", o)]);
            }
        });
        for (label, tag, key) in [("Fractions", "frac", "det-frac"), ("Slashed zero", "zero", "det-zero"), ("Case sensitive forms", "case", "det-case")] {
            detail_row(ui, body, next(), label, !has(tag), |ui, r| {
                widgets::record(ui, key, r);
                if let Some(on) = widgets::popover::check(ui, r, key, val(tag) == Some(1)) {
                    set_features(app, &ids, vec![(tag, on.then_some(1))]);
                }
            });
        }
        // ligatures and contextual alternates are on unless switched off
        for (label, tag, key) in [("Ligatures", "liga", "det-liga"), ("Contextual alternates", "calt", "det-calt")] {
            detail_row(ui, body, next(), label, !has(tag), |ui, r| {
                widgets::record(ui, key, r);
                if let Some(on) = widgets::popover::check(ui, r, key, val(tag) != Some(0)) {
                    set_features(app, &ids, vec![(tag, (!on).then_some(0))]);
                }
            });
        }

        // ---- stylistic sets (only those the font has)
        if !sets.is_empty() {
            let top = next();
            detail_row(ui, body, top, "Stylistic sets", false, |_, _| {});
            for (row, chunk) in sets.chunks(SETS_PER_ROW).enumerate() {
                let line_y = next();
                for (i, set) in chunk.iter().enumerate() {
                    let tag = format!("ss{set:02}");
                    let on = val(&tag) == Some(1);
                    let x = body.left() + DETAIL_LABEL_X + i as f32 * (SET_CHIP_W + SET_CHIP_GAP);
                    let r = Rect::from_min_size(Pos2::new(x, body.top() + 8.0 + line_y), Vec2::new(SET_CHIP_W, 24.0));
                    widgets::record(ui, &format!("det-ss-{set}"), r);
                    let resp = ui.interact(r, ui.id().with(("det-ss", row, i)), Sense::click());
                    let bg = if on {
                        theme::BG_BRAND
                    } else if resp.hovered() {
                        theme::BG_TERTIARY
                    } else {
                        theme::BG_SECONDARY
                    };
                    ui.painter().rect_filled(r, theme::cr(theme::RADIUS_MEDIUM), bg);
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        format!("{set}"),
                        theme::font_body(),
                        if on { Color32::WHITE } else { theme::TEXT_SECONDARY },
                    );
                    resp.clone().on_hover_text(format!("Stylistic set {set}"));
                    if resp.clicked() {
                        set_features(app, &ids, vec![(tag.as_str(), (!on).then_some(1))]);
                    }
                }
            }
        }

        // ---- paragraph
        let sep = body.top() + 8.0 + y.get() - 4.0;
        widgets::hline(ui.painter(), body.left(), body.right(), sep, theme::BORDER);
        y.set(y.get() + 8.0);
        let p = t.paragraph.clone();
        detail_row(ui, body, next(), "Paragraph indent", false, |ui, r| {
            if let Some(v) = field::num_field(ui, r, "det-indent", Prefix::None, Some(p.indent), "") {
                set_text_props(app, &ids, |t| t.paragraph.indent = v.max(0.0));
            }
        });
        detail_row(ui, body, next(), "Paragraph spacing", false, |ui, r| {
            if let Some(v) = field::num_field(ui, r, "det-pspacing", Prefix::None, Some(t.style.paragraph_spacing), "") {
                set_base(app, &ids, |s| s.paragraph_spacing = v.max(0.0));
            }
        });
        detail_row(ui, body, next(), "List spacing", false, |ui, r| {
            if let Some(v) = field::num_field(ui, r, "det-lspacing", Prefix::None, Some(p.list_spacing), "") {
                set_text_props(app, &ids, |t| t.paragraph.list_spacing = v.max(0.0));
            }
        });
        detail_row(ui, body, next(), "Hanging punctuation", false, |ui, r| {
            widgets::record(ui, "det-hangp", r);
            if let Some(on) = widgets::popover::check(ui, r, "det-hangp", p.hanging_punctuation) {
                set_text_props(app, &ids, |t| t.paragraph.hanging_punctuation = on);
            }
        });
        detail_row(ui, body, next(), "Hanging lists", false, |ui, r| {
            if let Some(on) = widgets::popover::check(ui, r, "det-hangl", p.hanging_list) {
                set_text_props(app, &ids, |t| t.paragraph.hanging_list = on);
            }
        });
        detail_row(ui, body, next(), "Vertical trim", false, |ui, r| {
            let items = ["Standard", "Cap height"].map(String::from);
            let cur = if p.leading_trim == LeadingTrim::CapHeight { 1 } else { 0 };
            if let Some(i) = dropdown(ui, r, "det-trim", &items[cur], &items) {
                set_text_props(app, &ids, |t| t.paragraph.leading_trim = if i == 1 { LeadingTrim::CapHeight } else { LeadingTrim::None });
            }
        });
        detail_row(ui, body, next(), "Text direction", false, |ui, r| {
            let cur = match t.direction {
                TextDirection::Auto => 0,
                TextDirection::Ltr => 1,
                TextDirection::Rtl => 2,
            };
            widgets::record(ui, "det-dir", r);
            if let Some(i) = seg_rect(ui, r, "det-dir", &["Auto", "LTR", "RTL"], Some(cur)) {
                let d = [TextDirection::Auto, TextDirection::Ltr, TextDirection::Rtl][i];
                set_text_props(app, &ids, |t| t.direction = d);
            }
        });
    });
    if pop {
        app.props.pop = None;
    }
}
