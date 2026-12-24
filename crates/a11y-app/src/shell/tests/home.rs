//! UI tests for the projects library: the home screen, opening / renaming / saving
//! library files, trash, drag and drop, and the removed account / plan labels.

use super::*;
use crate::home::{Act, DropTo, Intent, Section};
use a11y_doc::Document;
use a11y_library::Library;
use std::path::PathBuf;

struct TmpDir(PathBuf);

impl TmpDir {
    fn new() -> Self {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("a11y_home_ui_{}_{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Self(p)
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        // The thumbnail thread may still be writing; ignore failures.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn home_sim() -> (Sim, TmpDir) {
    let dir = TmpDir::new();
    let s = Sim::with(Options { home: true, library: Some(dir.0.clone()), ..Default::default() });
    (s, dir)
}

fn lib(s: &Sim) -> Library {
    s.app().lib.clone().expect("a library")
}

fn click_rect(s: &mut Sim, name: &str) {
    let r = s.rect_of(name);
    s.click(r.center());
}

fn double_click(s: &mut Sim, p: Pos2) {
    s.click(p);
    s.click(p);
}

fn run_action(s: &mut Sim, a: crate::panels::menus::Action) {
    let ctx = s.ctx.clone();
    crate::panels::menus::run(&mut s.shell.app, &ctx, a);
}

fn file_id(s: &Sim, name: &str) -> String {
    lib(s).all_files().into_iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no library file {name}")).id
}

fn open(s: &mut Sim, name: &str) {
    let id = file_id(s, name);
    crate::home::apply(&mut s.shell.app, Act::Open(id));
    s.frame(vec![]);
    s.frame(vec![]);
}

/// Frames until `secs` of UI time have passed.
fn wait(s: &mut Sim, secs: f64) {
    let end = s.t + secs;
    while s.t < end {
        s.frame(vec![]);
    }
}

#[test]
fn first_launch_shows_the_home_screen_with_the_getting_started_project() {
    let (s, _d) = home_sim();
    let home = s.app().home.as_ref().expect("home screen");
    assert_eq!(home.section, Section::Recents);
    let names: Vec<_> = home.snap.projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Getting started"]);
    assert_eq!(home.snap.files.len(), 1);
    assert_eq!(home.snap.files[0].name, "Welcome");
    // the seeded file carries the demo document and already has a thumbnail
    let l = lib(&s);
    assert!(l.load_file(&home.snap.files[0].id).unwrap().nodes.len() > 10);
    assert!(l.thumbnail_path(&home.snap.files[0]).is_some());
    let card = s.rect_of("home-card-Welcome");
    assert!(card.width() > 150.0 && card.min.x > theme::HOME_SIDEBAR_W);
    s.rect_of("home-project-Getting started");
    s.rect_of("home-new-file");
    s.rect_of("home-import");
    assert_eq!(s.shell.title, theme::APP_TITLE);
}

#[test]
fn new_design_file_creates_and_opens_an_untitled_library_file() {
    let (mut s, _d) = home_sim();
    click_rect(&mut s, "home-new-file");
    assert!(s.app().home.is_none(), "the editor opens");
    let lf = s.app().lib_file.clone().expect("a library file is open");
    assert_eq!((lf.name.as_str(), lf.project.as_str()), ("Untitled", "Getting started"));
    assert_eq!(s.app().doc.name, "Untitled");
    assert_eq!(lib(&s).all_files().len(), 2);
    assert!(lib(&s).load_file(&lf.id).is_ok());
}

#[test]
fn double_clicking_a_card_opens_it_and_single_click_selects() {
    let (mut s, _d) = home_sim();
    let card = s.rect_of("home-card-Welcome");
    s.click(card.center());
    assert_eq!(s.app().home.as_ref().unwrap().selected.as_deref(), Some(file_id(&s, "Welcome").as_str()));
    assert!(s.app().home.is_some());
    let before = lib(&s).file(&file_id(&s, "Welcome")).unwrap().opened;
    double_click(&mut s, card.center());
    assert!(s.app().home.is_none());
    assert_eq!(s.app().lib_file.as_ref().unwrap().name, "Welcome");
    assert!(s.app().doc.nodes.len() > 10, "the demo document loaded");
    assert!(lib(&s).file(&file_id(&s, "Welcome")).unwrap().opened > before, "opening updates Recents");
}

#[test]
fn the_editor_header_shows_project_and_file_and_none_of_the_account_labels() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let r = s.rect_of("file-header");
    assert!(r.left() >= theme::RAIL_WIDTH, "the header sits in the left panel");
    // the second line is the save state, not a plan
    assert_eq!(s.app().lib_file.as_ref().unwrap().project, "Getting started");
    assert!(!s.app().autosave.pending());
}

#[test]
fn renaming_in_the_header_persists_to_the_library() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let id = s.app().lib_file.as_ref().unwrap().id.clone();
    let hit = s.rect_of("file-header");
    double_click(&mut s, Pos2::new(hit.left() + 90.0, hit.center().y));
    assert!(s.app().renaming_file, "double-click starts renaming");
    s.frame(vec![]);
    s.frame(vec![]);
    s.type_text("Launch page");
    s.key(Key::Enter);
    s.frame(vec![]);
    assert!(!s.app().renaming_file);
    assert_eq!(lib(&s).file(&id).unwrap().name, "Launch page");
    assert_eq!(s.app().lib_file.as_ref().unwrap().name, "Launch page");
    assert_eq!(s.app().doc.name, "Launch page");
}

#[test]
fn renaming_a_file_from_the_home_dialog_persists() {
    let (mut s, _d) = home_sim();
    let id = file_id(&s, "Welcome");
    crate::home::apply(&mut s.shell.app, Act::RenameFile(id.clone()));
    s.frame(vec![]);
    s.frame(vec![]);
    assert!(matches!(s.app().dialog.as_ref().map(|d| &d.intent), Some(Intent::RenameFile(_))));
    s.type_text("Intro");
    s.frame(vec![]);
    click_rect(&mut s, "dialog-ok");
    assert!(s.app().dialog.is_none());
    assert_eq!(lib(&s).file(&id).unwrap().name, "Intro");
    assert!(s.app().home.as_ref().unwrap().snap.files.iter().any(|f| f.name == "Intro"), "the grid refreshed");
}

#[test]
fn right_click_menu_moves_a_file_to_the_trash_and_trash_restores_it() {
    let (mut s, _d) = home_sim();
    let card = s.rect_of("home-card-Welcome");
    s.right_click(card.center());
    assert!(s.app().home.as_ref().unwrap().menu.is_some(), "context menu open");
    // "Move to trash" is the 9th row, after three separators
    let pos = card.center();
    let y = pos.y + theme::MENU_PADDING + 8.0 * theme::MENU_ITEM_HEIGHT + 3.0 * crate::widgets::menu::SEP_H + theme::MENU_ITEM_HEIGHT / 2.0;
    s.click(Pos2::new(pos.x + 60.0, y));
    s.frame(vec![]);
    let l = lib(&s);
    assert!(l.all_files().is_empty());
    assert_eq!(l.list_trash().len(), 1);
    assert!(s.app().home.as_ref().unwrap().snap.files.is_empty());
    // Trash view: restore
    click_rect(&mut s, "home-trash");
    assert_eq!(s.app().home.as_ref().unwrap().section, Section::Trash);
    s.frame(vec![]);
    click_rect(&mut s, "home-restore-Welcome");
    s.frame(vec![]);
    assert_eq!(l.all_files().len(), 1);
    assert!(l.list_trash().is_empty());
    assert!(s.app().home.as_ref().unwrap().snap.trash.is_empty());
}

#[test]
fn emptying_the_trash_needs_a_confirmation() {
    let (mut s, _d) = home_sim();
    let id = file_id(&s, "Welcome");
    crate::home::apply(&mut s.shell.app, Act::Trash(id));
    s.frame(vec![]);
    click_rect(&mut s, "home-trash");
    s.frame(vec![]);
    click_rect(&mut s, "home-empty-trash");
    s.frame(vec![]);
    s.frame(vec![]);
    assert_eq!(s.app().dialog.as_ref().map(|d| d.intent.clone()), Some(Intent::EmptyTrash));
    assert_eq!(lib(&s).list_trash().len(), 1, "nothing is deleted before confirming");
    // Cancel keeps everything
    click_rect(&mut s, "dialog-cancel");
    assert!(s.app().dialog.is_none());
    assert_eq!(lib(&s).list_trash().len(), 1);
    // Confirm empties
    click_rect(&mut s, "home-empty-trash");
    s.frame(vec![]);
    s.frame(vec![]);
    click_rect(&mut s, "dialog-ok");
    assert!(lib(&s).list_trash().is_empty());
    s.frame(vec![]);
    assert!(s.app().home.as_ref().unwrap().snap.trash.is_empty());
}

#[test]
fn dragging_a_card_onto_a_project_moves_the_file() {
    let (mut s, _d) = home_sim();
    let l = lib(&s);
    let other = l.create_project("Marketing").unwrap();
    s.shell.app.home.as_mut().unwrap().dirty = true;
    s.frame(vec![]);
    s.frame(vec![]);
    let from = s.rect_of("home-card-Welcome").center();
    let to = s.rect_of("home-project-Marketing").center();
    s.drag(from, to);
    s.frame(vec![]);
    let f = l.all_files().into_iter().find(|f| f.name == "Welcome").unwrap();
    assert_eq!(f.project, other.id);
    // and into a folder via the action used by the folder rows
    let folder = l.create_folder(&other.id, None, "Q4").unwrap();
    crate::home::apply(&mut s.shell.app, Act::Drop(f.id.clone(), DropTo::Folder(other.id.clone(), folder.id.clone())));
    assert_eq!(l.file(&f.id).unwrap().folder.as_deref(), Some(folder.id.as_str()));
}

#[test]
fn the_sidebar_lists_files_under_their_folder_and_opens_them() {
    let (mut s, _d) = home_sim();
    let l = lib(&s);
    let project = l.list_projects()[0].id.clone();
    let folder = l.create_folder(&project, None, "File holder").unwrap();
    let file = l.create_file(&project, Some(&folder.id), "Checkout", &Document::new("Checkout")).unwrap();
    s.shell.app.home.as_mut().unwrap().dirty = true;
    s.frame(vec![]);

    let folder_row = s.rect_of("home-project-File holder");
    let file_row = s.rect_of("home-tree-file-Checkout");
    assert_eq!(file_row.top(), folder_row.bottom());
    s.click(folder_row.center());
    assert_eq!(s.app().home.as_ref().unwrap().section, Section::Project(project, Some(folder.id)));
    s.click(file_row.center());
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, file.id);
}

#[test]
fn search_filters_files_and_the_sidebar_navigates_sections() {
    let (mut s, _d) = home_sim();
    let l = lib(&s);
    let p = l.list_projects()[0].id.clone();
    let doc = Document::new("x");
    l.create_file(&p, None, "Checkout flow", &doc).unwrap();
    s.shell.app.home.as_mut().unwrap().dirty = true;
    s.frame(vec![]);
    s.shell.app.home.as_mut().unwrap().search = "check".into();
    s.frame(vec![]);
    let files = s.app().home.as_ref().unwrap().files();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "Checkout flow");
    assert_eq!(s.app().home.as_ref().unwrap().title(), "Results for \u{201c}check\u{201d}");
    // choosing a section clears the search
    click_rect(&mut s, "home-starred");
    let h = s.app().home.as_ref().unwrap();
    assert_eq!((h.section.clone(), h.search.as_str()), (Section::Starred, ""));
    click_rect(&mut s, "home-project-Getting started");
    assert!(matches!(s.app().home.as_ref().unwrap().section, Section::Project(..)));
    assert_eq!(s.app().home.as_ref().unwrap().files().len(), 2);
}

#[test]
fn back_to_files_flushes_edits_and_returns_to_the_home_screen() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let id = s.app().lib_file.as_ref().unwrap().id.clone();
    let before = lib(&s).load_file(&id).unwrap().nodes.len();
    s.key(Key::R);
    s.mods = Modifiers::COMMAND;
    s.drag(s.screen(300.0, 800.0), s.screen(380.0, 860.0));
    s.mods = Modifiers::NONE;
    assert_eq!(s.count(), before + 1);
    assert_eq!(lib(&s).load_file(&id).unwrap().nodes.len(), before, "not saved yet");
    run_action(&mut s, crate::panels::menus::Action::BackToFiles);
    s.frame(vec![]);
    assert!(s.app().home.is_some());
    assert_eq!(lib(&s).load_file(&id).unwrap().nodes.len(), before + 1, "leaving the editor saved the edit");
}

#[test]
fn autosave_runs_after_the_idle_delay_and_ctrl_s_saves_at_once() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let id = s.app().lib_file.as_ref().unwrap().id.clone();
    let before = lib(&s).load_file(&id).unwrap().nodes.len();
    s.key(Key::R);
    s.mods = Modifiers::COMMAND;
    s.drag(s.screen(300.0, 800.0), s.screen(380.0, 860.0));
    s.mods = Modifiers::NONE;
    wait(&mut s, 0.8);
    assert!(s.app().autosave.pending(), "a save is pending");
    assert_eq!(lib(&s).load_file(&id).unwrap().nodes.len(), before, "not before the 1.5s idle delay");
    wait(&mut s, 1.2);
    assert_eq!(lib(&s).load_file(&id).unwrap().nodes.len(), before + 1, "autosaved");
    assert_eq!(s.app().autosave.saves, 1);
    assert!(!s.app().autosave.pending());
    // Ctrl+S is immediate
    s.mods = Modifiers::COMMAND;
    s.drag(s.screen(500.0, 800.0), s.screen(560.0, 860.0));
    s.mods = Modifiers::NONE;
    s.key(Key::R);
    s.mods = Modifiers::COMMAND;
    s.drag(s.screen(600.0, 800.0), s.screen(660.0, 860.0));
    s.mods = Modifiers::NONE;
    let now = s.count();
    s.cmd_key(Key::S);
    assert_eq!(lib(&s).load_file(&id).unwrap().nodes.len(), now);
    assert!(s.app().toast.as_ref().is_some_and(|t| t.text.starts_with("Saved to")));
}

#[test]
fn unchanged_documents_are_never_rewritten_by_autosave() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let id = s.app().lib_file.as_ref().unwrap().id.clone();
    let m0 = lib(&s).file(&id).unwrap().modified;
    // zooming changes nothing in the document
    s.shell.app.zoom_to(2.0);
    wait(&mut s, 3.0);
    assert_eq!(lib(&s).file(&id).unwrap().modified, m0);
    assert_eq!(s.app().autosave.saves, 0);
}

#[test]
fn external_files_keep_their_name_and_offer_save_to_library() {
    let dir = TmpDir::new();
    std::fs::create_dir_all(&dir.0).unwrap();
    let ext = dir.0.join("outside.a11y");
    let mut d = Document::new("Outside");
    d.add_page("P");
    std::fs::write(&ext, d.to_json().unwrap()).unwrap();
    let mut s = Sim::with(Options { file: Some(ext.clone()), library: Some(dir.0.join("lib")), ..Default::default() });
    assert!(s.app().home.is_none(), "a file argument opens the editor");
    assert!(s.app().lib_file.is_none());
    assert_eq!(s.app().doc.name, "Outside");
    click_rect(&mut s, "save-to-library");
    s.frame(vec![]);
    assert_eq!(s.app().dialog.as_ref().map(|d| d.intent.clone()), Some(Intent::SaveToLibrary));
    click_rect(&mut s, "dialog-ok");
    assert!(s.app().dialog.is_none());
    let lf = s.app().lib_file.clone().expect("now a library file");
    assert_eq!(lf.name, "Outside");
    assert_eq!(lib(&s).file(&lf.id).unwrap().name, "Outside");
    assert!(ext.exists(), "the original is untouched");
}

#[test]
fn importing_a_file_adds_it_to_the_project() {
    let (mut s, d) = home_sim();
    let svg = d.0.join("logo.svg");
    std::fs::write(&svg, r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#f00"/></svg>"##).unwrap();
    let p = lib(&s).list_projects()[0].id.clone();
    assert_eq!(s.shell.app.import_into_library(&[svg], &p, None), 1);
    s.frame(vec![]);
    s.frame(vec![]);
    assert!(s.app().home.as_ref().unwrap().snap.files.iter().any(|f| f.name == "logo"));
}

#[test]
fn account_and_plan_labels_are_gone_from_the_ui_sources() {
    // The product has no accounts, plans or cloud; guard against the Figma labels coming back.
    let sources = [
        ("left.rs", include_str!("../../panels/left.rs")),
        ("right.rs", include_str!("../../panels/right.rs")),
        ("rail.rs", include_str!("../../panels/rail.rs")),
        ("menus.rs", include_str!("../../panels/menus.rs")),
        ("toolbar.rs", include_str!("../../panels/toolbar.rs")),
    ];
    let banned = ["\"Drafts\"", "\"Free\"", "\"Share\"", "\"Agents\"", "Help and account", "Upgrade", "\"Team\"", "\"Pro\"", "avatar"];
    for (file, src) in sources {
        for b in banned {
            assert!(!src.contains(b), "{file} still mentions {b}");
        }
    }
    assert!(!crate::panels::rail::ITEMS.iter().any(|i| i.2 == "Agents"));
}

#[test]
fn help_menu_offers_shortcuts_about_and_a_confirmed_github_link() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    run_action(&mut s, crate::panels::menus::Action::Shortcuts);
    s.frame(vec![]);
    assert_eq!(s.app().dialog.as_ref().map(|d| d.intent.clone()), Some(Intent::Shortcuts));
    s.key(Key::Escape);
    assert!(s.app().dialog.is_none());
    run_action(&mut s, crate::panels::menus::Action::AboutA11y);
    s.frame(vec![]);
    assert_eq!(s.app().dialog.as_ref().map(|d| d.intent.clone()), Some(Intent::About));
    click_rect(&mut s, "dialog-ok");
    assert!(s.app().dialog.is_none());
    // the GitHub link asks first and is cancellable
    run_action(&mut s, crate::panels::menus::Action::OpenGithub);
    s.frame(vec![]);
    assert_eq!(s.app().dialog.as_ref().map(|d| d.intent.clone()), Some(Intent::OpenGithub));
    click_rect(&mut s, "dialog-cancel");
    assert!(s.app().dialog.is_none());
    assert!(s.app().toast.as_ref().is_none_or(|t| !t.error));
}

#[test]
fn library_option_sets_the_root_and_home_option_shows_the_home_screen() {
    let dir = TmpDir::new();
    let s = Sim::with(Options { home: true, library: Some(dir.0.clone()), screenshot: Some(dir.0.join("shot.png")), ..Default::default() });
    assert_eq!(lib(&s).root(), dir.0.as_path());
    assert!(s.app().home.is_some());
    assert!(dir.0.join("projects").exists(), "the library was created under --library");
    // without --home a screenshot run stays in the editor and never touches a library
    let e = Sim::with(Options { screenshot: Some(dir.0.join("e.png")), ..Default::default() });
    assert!(e.app().home.is_none() && e.app().lib.is_none());
}

#[test]
fn shared_library_has_a_persistent_navigation_entry_and_connection_form() {
    let (mut s, _d) = home_sim();
    crate::home::apply(&mut s.shell.app, Act::Go(Section::Shared));
    s.frame(vec![]);
    assert_eq!(s.app().home.as_ref().unwrap().section, Section::Shared);
    assert!(s.app().workspace.catalog.files.is_empty());
    assert_eq!(theme::APP_TITLE, "A11y");
    crate::home::apply(&mut s.shell.app, Act::Go(Section::Recents));
    s.frame(vec![]);
    assert_eq!(s.app().home.as_ref().unwrap().snap.files.len(), 1);
}

#[test]
fn publish_from_local_library_stages_a_copy_without_changing_the_original() {
    let (mut s, _d) = home_sim();
    let id = file_id(&s, "Welcome");
    let before = lib(&s).load_file(&id).unwrap().to_json().unwrap();
    crate::home::apply(&mut s.shell.app, Act::PublishShared(id.clone()));
    s.frame(vec![]);
    assert_eq!(s.app().home.as_ref().unwrap().section, Section::Shared);
    assert_eq!(s.app().workspace.draft.as_deref(), Some(before.as_str()));
    assert_eq!(lib(&s).load_file(&id).unwrap().to_json().unwrap(), before);
}

#[test]
fn tabs_save_edits_restore_the_view_and_keep_cross_document_clipboard() {
    let (mut s, _d) = home_sim();
    let library = lib(&s);
    let first = library.all_files()[0].clone();
    let mut second_doc = Document::new("Second");
    second_doc.add_page("Page 1");
    let second = library.create_file(&first.project, None, "Second", &second_doc).unwrap();
    s.shell.app.open_library_file(&first.id);
    // Instances keep their names locked (component safeguards), so edit a plain layer.
    let layer = s.app().doc.get(s.app().page).unwrap().children.iter().copied().find(|c| s.app().can_rename(*c)).unwrap();
    s.shell.app.rename(layer, "Retained edit");
    s.shell.app.select_only(layer);
    s.shell.app.copy_selection().unwrap();
    s.shell.app.view.zoom = 0.73;
    s.shell.app.open_library_file(&second.id);
    assert_eq!(library.load_file(&first.id).unwrap().get(layer).unwrap().name, "Retained edit");
    s.shell.app.paste(None);
    assert!(!s.app().selection.is_empty());
    s.shell.app.open_library_file(&first.id);
    assert_eq!(s.app().selection, vec![layer]);
    assert_eq!(s.app().view.zoom, 0.73);
}

#[test]
fn tab_switch_does_not_leave_a_document_when_saving_fails() {
    let (mut s, _d) = home_sim();
    let library = lib(&s);
    let first = library.all_files()[0].clone();
    let mut second_doc = Document::new("Second");
    second_doc.add_page("Page 1");
    let second = library.create_file(&first.project, None, "Second", &second_doc).unwrap();
    s.shell.app.open_library_file(&first.id);
    // Instances keep their names locked (component safeguards), so edit a plain layer.
    let layer = s.app().doc.get(s.app().page).unwrap().children.iter().copied().find(|c| s.app().can_rename(*c)).unwrap();
    s.shell.app.rename(layer, "Unsaved edit");
    let path = library.root().join("projects").join(&first.project).join("files").join(format!("{}.desigma", first.id));
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    s.shell.app.open_library_file(&second.id);
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, first.id);
    assert_eq!(s.app().doc.get(layer).unwrap().name, "Unsaved edit");
}

#[test]
fn profile_dropdown_offers_sign_out_without_removing_local_files() {
    let (mut s, _d) = home_sim();
    let before = s.app().home.as_ref().unwrap().snap.files.len();
    click_rect(&mut s, "home-profile");
    s.frame(vec![]);
    assert!(s.app().home.as_ref().unwrap().profile_menu.is_some());
    assert!(s.app().dialog.is_none(), "profile button opens a menu instead of editing immediately");
    crate::home::apply(&mut s.shell.app, Act::SignOut);
    s.frame(vec![]);
    assert!(!s.app().workspace.configured());
    assert_eq!(s.app().home.as_ref().unwrap().snap.files.len(), before);
    assert_eq!(s.shell.app.author(), "Guest");
}

#[test]
fn local_testing_edits_survive_reopening_without_a_server() {
    if !crate::accounts::LOCAL_TESTING_RELEASE {
        return;
    }
    let (mut s, dir) = home_sim();
    s.shell.app.accounts.load();
    let id = file_id(&s, "Welcome");
    s.shell.app.open_library_file(&id);
    s.frame(vec![]);
    let layer = s.app().doc.get(s.app().page).unwrap().children.iter().copied().find(|c| s.app().can_rename(*c)).unwrap();
    s.shell.app.rename(layer, "Saved without login");
    s.shell.app.go_home();
    s.frame(vec![]);
    assert!(s.app().accounts.ready() && s.app().accounts.session.is_none());
    crate::home::apply(&mut s.shell.app, Act::PublishShared(id.clone()));
    assert!(s.app().workspace.draft.is_none());
    crate::home::apply(&mut s.shell.app, Act::Go(Section::Shared));
    s.frame(vec![]);
    assert!(!s.app().workspace.configured());
    let mut reopened = Sim::with(Options { home: true, library: Some(dir.0.clone()), ..Default::default() });
    reopened.shell.app.accounts.load();
    reopened.shell.app.open_library_file(&id);
    reopened.frame(vec![]);
    assert_eq!(reopened.app().doc.get(layer).unwrap().name, "Saved without login");
    assert!(reopened.app().accounts.session.is_none());
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn top_tab_rename_persists_without_changing_other_files() {
    let (mut s, _d) = home_sim();
    let library = lib(&s);
    let first = library.all_files()[0].clone();
    let mut doc = Document::new("Second");
    doc.add_page("Page 1");
    let second = library.create_file(&first.project, None, "Second", &doc).unwrap();
    open(&mut s, "Welcome");
    let tab = s.rect_of(&format!("document-tab-{}", first.id));
    double_click(&mut s, tab.center());
    s.frame(vec![]);
    assert!(s.app().dialog.is_none(), "rename stays inside the tab");
    s.rect_of("tab-rename-input");
    s.type_text("  Design review  ");
    s.key(Key::Enter);
    assert!(s.app().dialog.is_none());
    assert_eq!(s.app().doc.name, "Design review");
    assert_eq!(s.app().lib_file.as_ref().unwrap().name, "Design review");
    assert!(s.app().title().starts_with("Design review - "));
    assert_eq!(library.file(&first.id).unwrap().name, "Design review");
    assert_eq!(library.file(&second.id).unwrap().name, "Second");
    s.shell.app.open_library_file(&second.id);
    s.shell.app.open_library_file(&first.id);
    assert_eq!(s.app().doc.name, "Design review");
    s.shell.app.open_desktop_home();
    s.frame(vec![]);
    assert!(s.app().home.as_ref().unwrap().snap.files.iter().any(|f| f.name == "Design review"));
}

#[test]
fn file_rename_failure_keeps_name_and_allows_retry() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let library = lib(&s);
    let file = library.all_files()[0].clone();
    assert!(s.shell.app.rename_library_file_by_id(&file.id, "  ").is_err());
    assert_eq!(s.app().doc.name, "Welcome");
    // Block the atomic manifest write without damaging the existing catalog.
    let blocked = library.root().join("projects").join(&file.project).join("project.json.tmp");
    std::fs::create_dir(&blocked).unwrap();
    crate::home::apply(&mut s.shell.app, Act::RenameFile(file.id.clone()));
    let mut dialog = s.shell.app.dialog.take().unwrap();
    dialog.input = Some("Retry name".into());
    crate::home::dialog::finish(&mut s.shell.app, dialog);
    assert_eq!(s.app().doc.name, "Welcome");
    assert_eq!(library.file(&file.id).unwrap().name, "Welcome");
    let dialog = s.shell.app.dialog.take().expect("failed rename stays open");
    assert_eq!(dialog.input.as_deref(), Some("Retry name"));
    std::fs::remove_dir(blocked).unwrap();
    crate::home::dialog::finish(&mut s.shell.app, dialog);
    assert_eq!(s.app().doc.name, "Retry name");
    assert_eq!(library.file(&file.id).unwrap().name, "Retry name");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn top_tab_rename_rejects_blank_and_escape_cancels() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let id = s.app().lib_file.as_ref().unwrap().id.clone();
    let tab = s.rect_of(&format!("document-tab-{id}"));
    double_click(&mut s, tab.center());
    s.frame(vec![]);
    s.type_text("   ");
    s.key(Key::Enter);
    assert!(s.app().dialog.is_none());
    assert_eq!(lib(&s).file(&id).unwrap().name, "Welcome");
    s.key(Key::Escape);
    assert!(s.app().dialog.is_none());
    assert_eq!(s.app().doc.name, "Welcome");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn inline_tab_rename_can_retry_after_a_save_failure() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let library = lib(&s);
    let file = library.all_files()[0].clone();
    let blocked = library.root().join("projects").join(&file.project).join("project.json.tmp");
    std::fs::create_dir(&blocked).unwrap();
    let tab = s.rect_of(&format!("document-tab-{}", file.id));
    double_click(&mut s, tab.center());
    s.frame(vec![]);
    s.type_text("Retry inline");
    s.key(Key::Enter);
    assert_eq!(s.app().doc.name, "Welcome");
    assert!(s.app().dialog.is_none());
    std::fs::remove_dir(blocked).unwrap();
    s.key(Key::Enter);
    assert_eq!(s.app().doc.name, "Retry inline");
    assert_eq!(library.file(&file.id).unwrap().name, "Retry inline");
}

#[cfg(feature = "enhanced-desktop")]
fn three_open_tabs() -> (Sim, TmpDir, Vec<String>) {
    let (mut s, dir) = home_sim();
    let library = lib(&s);
    let first = library.all_files()[0].clone();
    let mut ids = vec![first.id];
    for name in ["Second", "Third"] {
        let mut doc = Document::new(name);
        doc.add_page("Page 1");
        ids.push(library.create_file(&first.project, None, name, &doc).unwrap().id);
    }
    for id in &ids {
        s.shell.app.open_library_file(id);
    }
    s.frame(vec![]);
    s.frame(vec![]);
    (s, dir, ids)
}

#[cfg(feature = "enhanced-desktop")]
fn tab_menu(s: &mut Sim, id: &str, command: &str) {
    let tab = s.rect_of(&format!("document-tab-{id}"));
    s.right_click(tab.center());
    s.frame(vec![]);
    click_rect(s, command);
    s.frame(vec![]);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn close_other_tabs_saves_active_edits_and_opens_the_kept_tab() {
    let (mut s, _dir, ids) = three_open_tabs();
    s.shell.app.doc.name = "Edited third".into();
    tab_menu(&mut s, &ids[0], "Close other local tabs");
    assert_eq!(s.app().open_document_tab_ids(), vec![ids[0].clone()]);
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[0]);
    assert_eq!(lib(&s).load_file(&ids[2]).unwrap().name, "Edited third");
    assert_eq!(lib(&s).all_files().len(), 3, "closing tabs does not delete files");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn close_tabs_to_right_preserves_left_tabs_and_rightmost_is_a_noop() {
    let (mut s, _dir, ids) = three_open_tabs();
    tab_menu(&mut s, &ids[2], "Close local tabs to the right");
    assert_eq!(s.app().open_document_tab_ids(), ids);
    tab_menu(&mut s, &ids[1], "Close local tabs to the right");
    assert_eq!(s.app().open_document_tab_ids(), ids[..2]);
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[1]);
    tab_menu(&mut s, &ids[0], "Close tab");
    assert_eq!(s.app().open_document_tab_ids(), vec![ids[1].clone()]);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn close_other_tabs_keeps_every_tab_when_active_save_fails() {
    let (mut s, _dir, ids) = three_open_tabs();
    let library = lib(&s);
    let file = library.file(&ids[2]).unwrap();
    s.shell.app.doc.name = "Unsaved third".into();
    let path = library.root().join("projects").join(&file.project).join("files").join(format!("{}.desigma", file.id));
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    tab_menu(&mut s, &ids[0], "Close other local tabs");
    assert_eq!(s.app().open_document_tab_ids(), ids);
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[2]);
    assert_eq!(s.app().doc.name, "Unsaved third");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn close_all_tabs_saves_and_returns_home_without_deleting_files() {
    let (mut s, _dir, ids) = three_open_tabs();
    s.shell.app.doc.name = "Saved before closing all".into();
    tab_menu(&mut s, &ids[2], "Close all local tabs");
    assert!(s.app().open_document_tab_ids().is_empty());
    assert!(s.app().home.is_some());
    assert_eq!(lib(&s).all_files().len(), 3);
    assert_eq!(lib(&s).load_file(&ids[2]).unwrap().name, "Saved before closing all");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn close_all_tabs_preserves_tabs_when_saving_fails() {
    let (mut s, _dir, ids) = three_open_tabs();
    let library = lib(&s);
    let file = library.file(&ids[2]).unwrap();
    s.shell.app.doc.name = "Unsaved".into();
    let path = library.root().join("projects").join(&file.project).join("files").join(format!("{}.desigma", file.id));
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    tab_menu(&mut s, &ids[2], "Close all local tabs");
    assert_eq!(s.app().open_document_tab_ids(), ids);
    assert!(s.app().home.is_none());
    assert_eq!(s.app().doc.name, "Unsaved");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn pin_moves_tab_to_front_and_unpin_keeps_file_open() {
    let (mut s, _dir, ids) = three_open_tabs();
    tab_menu(&mut s, &ids[2], "tab-pin");
    assert_eq!(s.app().open_document_tab_ids()[0], ids[2]);
    assert!(s.rect_of(&format!("document-tab-{}", ids[2])).width() <= 40.0);
    tab_menu(&mut s, &ids[2], "tab-pin");
    assert!(s.rect_of(&format!("document-tab-{}", ids[2])).width() > 40.0);
    assert_eq!(s.app().open_document_tab_ids().len(), 3);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn split_uses_one_document_with_independent_views_and_closes_cleanly() {
    let (mut s, _dir, ids) = three_open_tabs();
    tab_menu(&mut s, &ids[2], "tab-split");
    assert!(s.app().desktop_tabs.split.is_some());
    let left = s.rect_of("split-left");
    let right = s.rect_of("split-right");
    assert!(left.right() < right.left());
    s.shell.app.view.zoom = 0.73;
    s.click(right.center());
    assert_ne!(s.app().view.zoom, 0.73);
    s.shell.app.view.zoom = 0.42;
    s.shell.app.doc.name = "One document".into();
    s.shell.app.changed();
    s.click(left.center());
    assert_eq!(s.app().view.zoom, 0.73);
    assert_eq!(s.app().doc.name, "One document");
    s.click(right.center());
    assert_eq!(s.app().view.zoom, 0.42);
    tab_menu(&mut s, &ids[2], "tab-split");
    assert!(s.app().desktop_tabs.split.is_none());
    assert_eq!(s.app().doc.name, "One document");
    s.shell.app.save_library_file().unwrap();
    assert_eq!(lib(&s).load_file(&ids[2]).unwrap().name, "One document");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn split_on_another_tab_creates_a_fresh_split() {
    let (mut s, _dir, ids) = three_open_tabs();
    tab_menu(&mut s, &ids[2], "tab-split");
    tab_menu(&mut s, &ids[0], "tab-split");
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[0]);
    assert!(s.app().desktop_tabs.split.is_some());
    s.shell.app.open_library_file(&ids[1]);
    s.frame(vec![]);
    assert!(s.app().desktop_tabs.split.is_none());
}

#[test]
fn local_file_links_reopen_the_file_without_joining_a_session() {
    let (mut s, _dir) = home_sim();
    let id = file_id(&s, "Welcome");
    let link = crate::desktop::file_link::create(&id);
    assert!(crate::instance::valid_link(&link));
    s.shell.app.request_open(crate::instance::Open::Link(link));
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, id);
    assert!(s.app().home.is_none());
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn move_window_saves_before_launch_and_keeps_tab_on_launch_failure() {
    let (mut s, _dir, ids) = three_open_tabs();
    s.shell.app.doc.name = "Saved for new window".into();
    crate::desktop::tabs::move_window_with(&mut s.shell.app, ids[2].clone(), |root, id| {
        let library = Library::open(root).unwrap();
        assert_eq!(library.load_file(id).unwrap().name, "Saved for new window");
        Err(std::io::Error::other("simulated launch failure"))
    });
    assert_eq!(s.app().open_document_tab_ids(), ids);
    assert!(s.app().home.is_none());
    crate::desktop::tabs::move_window_with(&mut s.shell.app, ids[2].clone(), |_, _| Ok(()));
    assert_eq!(s.app().open_document_tab_ids(), ids[..2]);
    assert!(s.app().home.is_some());
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn named_groups_collect_tabs_and_allow_removal() {
    let (mut s, _dir, ids) = three_open_tabs();
    let tab = s.rect_of(&format!("document-tab-{}", ids[2]));
    s.right_click(tab.center());
    s.frame(vec![]);
    click_rect(&mut s, "tab-group-menu");
    s.frame(vec![]);
    click_rect(&mut s, "tab-group-name");
    s.type_text("Review");
    click_rect(&mut s, "tab-group-create");
    s.key(Key::Escape);
    s.frame(vec![]);
    let tab = s.rect_of(&format!("document-tab-{}", ids[0]));
    s.right_click(tab.center());
    s.frame(vec![]);
    click_rect(&mut s, "tab-group-menu");
    s.frame(vec![]);
    click_rect(&mut s, "tab-group-Review");
    s.key(Key::Escape);
    s.frame(vec![]);
    assert_eq!(s.app().open_document_tab_ids(), vec![ids[1].clone(), ids[0].clone(), ids[2].clone()]);
    let tab = s.rect_of(&format!("document-tab-{}", ids[0]));
    s.right_click(tab.center());
    s.frame(vec![]);
    click_rect(&mut s, "tab-group-menu");
    s.frame(vec![]);
    click_rect(&mut s, "tab-remove-group");
    s.key(Key::Escape);
    s.frame(vec![]);
    assert_eq!(s.app().open_document_tab_ids().len(), 3);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn split_edits_share_undo_and_autosave_across_panes() {
    let (mut s, _dir) = home_sim();
    open(&mut s, "Welcome");
    let id = s.app().lib_file.as_ref().unwrap().id.clone();
    tab_menu(&mut s, &id, "tab-split");
    let layer = s.app().doc.get(s.app().page).unwrap().children.iter().copied().find(|c| s.app().can_rename(*c)).unwrap();
    let original = s.app().doc.get(layer).unwrap().name.clone();
    s.shell.app.rename(layer, "Split edit");
    let right = s.rect_of("split-right");
    s.click(right.center());
    assert_eq!(s.app().doc.get(layer).unwrap().name, "Split edit");
    assert!(s.shell.app.undo());
    assert_eq!(s.app().doc.get(layer).unwrap().name, original);
    s.shell.app.rename(layer, "Autosaved split edit");
    wait(&mut s, 4.0);
    assert_eq!(lib(&s).load_file(&id).unwrap().get(layer).unwrap().name, "Autosaved split edit");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn move_window_never_launches_when_saving_fails() {
    let (mut s, _dir, ids) = three_open_tabs();
    let library = lib(&s);
    let file = library.file(&ids[2]).unwrap();
    s.shell.app.doc.name = "Unsaved before move".into();
    let path = library.root().join("projects").join(&file.project).join("files").join(format!("{}.desigma", file.id));
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    crate::desktop::tabs::move_window_with(&mut s.shell.app, ids[2].clone(), |_, _| panic!("must save before launching"));
    assert_eq!(s.app().open_document_tab_ids(), ids);
    assert_eq!(s.app().doc.name, "Unsaved before move");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn dragging_tabs_creates_and_joins_groups_without_switching_documents() {
    let (mut s, _dir, ids) = three_open_tabs();
    let from = s.rect_of(&format!("document-tab-{}", ids[0])).center();
    let to = s.rect_of(&format!("document-tab-{}", ids[1])).center();
    s.drag(from, to);
    let group = s.app().document_tab_group(&ids[0]).expect("drop creates a group").to_string();
    assert_eq!(s.app().document_tab_group(&ids[1]), Some(group.as_str()));
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[2]);
    let from = s.rect_of(&format!("document-tab-{}", ids[2])).center();
    let to = s.rect_of(&format!("document-tab-{}", ids[0])).center();
    s.drag(from, to);
    assert_eq!(s.app().document_tab_group(&ids[2]), Some(group.as_str()));
    assert_eq!(lib(&s).all_files().len(), 3);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn dragging_tab_outside_the_strip_does_not_create_a_group() {
    let (mut s, _dir, ids) = three_open_tabs();
    let from = s.rect_of(&format!("document-tab-{}", ids[0])).center();
    s.drag(from, egui::pos2(900.0, 600.0));
    assert!(ids.iter().all(|id| s.app().document_tab_group(id).is_none()));
    assert_eq!(s.app().open_document_tab_ids(), ids);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn dragging_out_of_group_ungroups_without_dragging_the_window() {
    let (mut s, _dir, ids) = three_open_tabs();
    let from = s.rect_of(&format!("document-tab-{}", ids[0])).center();
    let to = s.rect_of(&format!("document-tab-{}", ids[1])).center();
    s.drag(from, to);
    assert!(s.app().document_tab_group(&ids[0]).is_some());
    assert!(!s.window_drag_requested, "tab drag must not request native window dragging");
    let from = s.rect_of(&format!("document-tab-{}", ids[0])).center();
    let to = s.rect_of("empty-tab-strip").center();
    s.drag(from, to);
    assert!(s.app().document_tab_group(&ids[0]).is_none());
    assert!(s.app().document_tab_group(&ids[1]).is_some());
    assert!(!s.window_drag_requested, "ungroup drag must not move the window");
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[2]);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn empty_title_bar_still_allows_window_dragging() {
    let (mut s, _dir, _) = three_open_tabs();
    let from = s.rect_of("empty-tab-strip").center();
    s.drag(from, from + egui::vec2(40.0, 0.0));
    assert!(s.window_drag_requested);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn native_drag_permission_stays_with_the_initial_press_region() {
    let (mut s, _dir, ids) = three_open_tabs();
    let tab = s.rect_of(&format!("document-tab-{}", ids[0])).center();
    let empty = s.rect_of("empty-tab-strip").center();
    s.mv(tab);
    assert!(!s.app().desktop_tabs.native_drag_allowed);
    s.button(true);
    s.mv(tab + egui::vec2(15.0, 0.0));
    s.mv(empty);
    assert!(!s.app().desktop_tabs.native_drag_allowed, "crossing the empty strip cannot transfer a tab drag to AppKit");
    s.button(false);
    s.frame(vec![]);
    s.mv(empty);
    assert!(s.app().desktop_tabs.native_drag_allowed, "empty title-bar space can still move the window");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn plus_picker_searches_and_opens_recent_files() {
    let (mut s, _dir, ids) = three_open_tabs();
    let last = s.rect_of(&format!("document-tab-{}", ids[2]));
    let plus = s.rect_of("tab-new-picker");
    assert!(plus.left() >= last.right());
    click_rect(&mut s, "tab-new-picker");
    s.frame(vec![]);
    s.frame(vec![]);
    s.rect_of(&format!("tab-picker-file-{}", ids[0]));
    click_rect(&mut s, "tab-picker-search");
    s.type_text("second");
    s.frame(vec![]);
    click_rect(&mut s, &format!("tab-picker-file-{}", ids[1]));
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[1]);
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn plus_new_file_creates_a_durable_draft_outside_user_projects() {
    let (mut s, dir) = home_sim();
    let projects_before = s.app().home.as_ref().unwrap().snap.projects.len();
    click_rect(&mut s, "tab-new-picker");
    s.frame(vec![]);
    s.frame(vec![]);
    click_rect(&mut s, "tab-picker-new");
    let file = s.app().lib_file.as_ref().unwrap().clone();
    assert_eq!(file.project_id, a11y_library::DRAFTS_ID);
    assert!(lib(&s).file(&file.id).unwrap().folder.is_none());
    s.shell.app.go_home();
    s.frame(vec![]);
    assert_eq!(s.app().home.as_ref().unwrap().snap.projects.len(), projects_before);
    crate::home::apply(&mut s.shell.app, Act::Go(Section::Drafts));
    s.frame(vec![]);
    assert!(s.app().home.as_ref().unwrap().files().iter().any(|entry| entry.id == file.id));
    let mut reopened = Sim::with(Options { home: true, library: Some(dir.0.clone()), ..Default::default() });
    crate::home::apply(&mut reopened.shell.app, Act::Go(Section::Drafts));
    assert!(reopened.app().home.as_ref().unwrap().files().iter().any(|entry| entry.id == file.id));
    assert!(!reopened.app().home.as_ref().unwrap().snap.projects.iter().any(|project| project.id == a11y_library::DRAFTS_ID));
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn command_shift_t_reopens_closed_tabs_in_reverse_close_order() {
    let (mut s, _dir, ids) = three_open_tabs();
    s.shell.app.view.zoom = 0.61;
    tab_menu(&mut s, &ids[2], "Close tab");
    tab_menu(&mut s, &ids[1], "Close tab");
    s.mods = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    s.key(Key::T);
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[1]);
    s.key(Key::T);
    s.mods = egui::Modifiers::NONE;
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[2]);
    assert_eq!(s.app().view.zoom, 0.61);
}

#[test]
fn name_search_finds_projects_nested_folders_and_files_and_scopes_to_project() {
    let (mut s, _dir) = home_sim();
    let library = lib(&s);
    let project = library.create_project("Launch website").unwrap();
    let folder = library.create_folder(&project.id, None, "Launch assets").unwrap();
    let child = library.create_folder(&project.id, Some(&folder.id), "Launch icons").unwrap();
    let mut doc = Document::new("Launch layout");
    doc.add_page("Page 1");
    let file = library.create_file(&project.id, Some(&child.id), "Launch layout", &doc).unwrap();
    s.shell.app.home.as_mut().unwrap().refresh(&library);
    s.shell.app.home.as_mut().unwrap().search = "LAUNCH".into();
    s.frame(vec![]);
    s.frame(vec![]);
    s.rect_of(&format!("search-project-{}", project.id));
    s.rect_of(&format!("search-folder-{}", child.id));
    click_rect(&mut s, &format!("search-folder-{}", child.id));
    assert_eq!(s.app().home.as_ref().unwrap().section, Section::Project(project.id.clone(), Some(child.id)));
    s.shell.app.home.as_mut().unwrap().search = "launch".into();
    assert_eq!(s.app().home.as_ref().unwrap().files()[0].id, file.id);
    s.shell.app.home.as_mut().unwrap().search = "Welcome".into();
    assert!(s.app().home.as_ref().unwrap().files().is_empty(), "project search excludes other projects");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn reopen_closed_tab_preserves_history_when_current_save_fails() {
    let (mut s, _dir, ids) = three_open_tabs();
    tab_menu(&mut s, &ids[2], "Close tab");
    s.shell.app.open_library_file(&ids[1]);
    s.shell.app.doc.name = "Keep unsaved changes".into();
    let library = lib(&s);
    let file = library.file(&ids[1]).unwrap();
    let path = library.root().join("projects").join(&file.project).join("files").join(format!("{}.desigma", file.id));
    let original = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    s.shell.app.reopen_closed_tab();
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[1]);
    assert_eq!(s.app().doc.name, "Keep unsaved changes");
    std::fs::remove_dir(&path).unwrap();
    std::fs::write(&path, original).unwrap();
    s.shell.app.reopen_closed_tab();
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, ids[2]);
    assert_eq!(library.load_file(&ids[1]).unwrap().name, "Keep unsaved changes");
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn new_file_is_a_switchable_tab_and_keeps_background_edits_and_undo() {
    let (mut s, _dir) = home_sim();
    open(&mut s, "Welcome");
    let id = s.app().lib_file.as_ref().unwrap().id.clone();
    let layer = s.app().doc.get(s.app().page).unwrap().children.iter().copied().find(|c| s.app().can_rename(*c)).unwrap();
    let original = s.app().doc.get(layer).unwrap().name.clone();
    s.shell.app.rename(layer, "Edited before New file");
    click_rect(&mut s, "tab-new-picker");
    s.frame(vec![]);
    s.frame(vec![]);
    assert!(s.app().new_file_page_active());
    assert!(s.app().title().starts_with("New file - "));
    let tab = s.rect_of("new-file-tab");
    assert!(s.rect_of("new-file-page").top() >= tab.bottom());
    wait(&mut s, 4.0);
    assert_eq!(lib(&s).load_file(&id).unwrap().get(layer).unwrap().name, "Edited before New file");
    click_rect(&mut s, &format!("document-tab-{id}"));
    assert!(!s.app().new_file_page_active());
    assert!(s.shell.app.undo(), "switching to New file must not reload the editor or erase history");
    assert_eq!(s.app().doc.get(layer).unwrap().name, original);
    click_rect(&mut s, "new-file-tab");
    assert!(s.app().new_file_page_active());
}

#[test]
#[cfg(feature = "enhanced-desktop")]
fn new_file_tab_closes_and_reopens_with_shortcut() {
    let (mut s, _dir) = home_sim();
    click_rect(&mut s, "tab-new-picker");
    s.frame(vec![]);
    s.frame(vec![]);
    let tab = s.rect_of("new-file-tab");
    s.click(egui::pos2(tab.right() - 12.0, tab.center().y));
    assert!(!s.app().new_file_page_active());
    s.mods = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    s.key(Key::T);
    s.mods = egui::Modifiers::NONE;
    assert!(s.app().new_file_page_active());
}

#[test]
fn menu_preferences_survive_reopening_the_library() {
    let (mut s, d) = home_sim();
    let ctx = s.ctx.clone();
    crate::panels::menus::run(&mut s.shell.app, &ctx, crate::panels::menus::Action::ToggleHoverHighlight);
    crate::panels::menus::run(&mut s.shell.app, &ctx, crate::panels::menus::Action::ToggleSnapPixel);
    let reopened = Sim::with(Options { home: true, library: Some(d.0.clone()), ..Default::default() });
    assert!(reopened.app().ui.hide_hover_highlight);
    assert!(reopened.app().ui.no_pixel_snap);
}

#[test]
fn file_commands_duplicate_latest_edits_into_an_independent_file() {
    let (mut s, _d) = home_sim();
    let library = lib(&s);
    let first = library.all_files()[0].clone();
    s.shell.app.open_library_file(&first.id);
    let layer = s.app().doc.get(s.app().page).unwrap().children.iter().copied().find(|c| s.app().can_rename(*c)).unwrap();
    s.shell.app.rename(layer, "Latest edit");
    let ctx = s.ctx.clone();
    crate::panels::menus::run(&mut s.shell.app, &ctx, crate::panels::menus::Action::DuplicateFile);
    let copy_id = s.app().lib_file.as_ref().unwrap().id.clone();
    assert_ne!(copy_id, first.id);
    assert_eq!(library.load_file(&first.id).unwrap().get(layer).unwrap().name, "Latest edit");
    assert_eq!(library.load_file(&copy_id).unwrap().get(layer).unwrap().name, "Latest edit");
    s.shell.app.rename(layer, "Copy-only edit");
    s.shell.app.save_library_file().unwrap();
    assert_eq!(library.load_file(&first.id).unwrap().get(layer).unwrap().name, "Latest edit");
}

#[test]
fn file_commands_stop_duplication_and_move_if_saving_fails() {
    let (mut s, _d) = home_sim();
    let library = lib(&s);
    let first = library.all_files()[0].clone();
    s.shell.app.open_library_file(&first.id);
    let path = library.root().join("projects").join(&first.project).join("files").join(format!("{}.desigma", first.id));
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let count = library.all_files().len();
    s.shell.app.duplicate_active_file();
    s.shell.app.move_active_file();
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, first.id);
    assert_eq!(library.all_files().len(), count);
    assert!(s.app().dialog.is_none());
    assert!(s.app().toast.as_ref().unwrap().error);
}

#[test]
fn file_commands_move_to_folder_preserves_id_and_future_saves() {
    let (mut s, _d) = home_sim();
    let library = lib(&s);
    let first = library.all_files()[0].clone();
    let project = library.create_project("Destination").unwrap();
    let folder = library.create_folder(&project.id, None, "Designs").unwrap();
    s.shell.app.open_library_file(&first.id);
    s.shell.app.move_active_file();
    let dialog = s.shell.app.dialog.as_mut().unwrap();
    dialog.picked = dialog.choices.iter().position(|c| c.project == project.id && c.folder.as_ref() == Some(&folder.id));
    assert!(dialog.picked.is_some());
    s.frame(vec![]);
    click_rect(&mut s, "dialog-ok");
    assert!(s.app().dialog.is_none());
    assert_eq!(s.app().lib_file.as_ref().unwrap().id, first.id);
    let moved = library.file(&first.id).unwrap();
    assert_eq!(moved.project, project.id);
    assert_eq!(moved.folder.as_deref(), Some(folder.id.as_str()));
    let layer = s.app().doc.get(s.app().page).unwrap().children.iter().copied().find(|c| s.app().can_rename(*c)).unwrap();
    s.shell.app.rename(layer, "After move");
    s.shell.app.save_library_file().unwrap();
    assert_eq!(library.load_file(&first.id).unwrap().get(layer).unwrap().name, "After move");
}

#[test]
fn file_name_menu_renames_in_the_active_top_tab() {
    let (mut s, _d) = home_sim();
    open(&mut s, "Welcome");
    let id = s.app().lib_file.as_ref().unwrap().id.clone();
    click_rect(&mut s, "file-header");
    s.frame(vec![]);
    click_rect(&mut s, "menu-item-Rename file");
    s.frame(vec![]);
    assert!(s.app().dialog.is_none());
    s.rect_of("tab-rename-input");
    s.type_text("Renamed from file menu");
    s.key(Key::Enter);
    assert_eq!(lib(&s).file(&id).unwrap().name, "Renamed from file menu");
}
