//! What Pier does with keys, clicks and what the user has written, checked on the whole window drawn off screen.

use super::PierApp;
use super::preview::{harness_app, sample_tab};
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pier::pi::process::parse_line;
use pier::workspace::Tab;
use std::cell::RefCell;
use std::rc::Rc;

/// Pier's window with the app at hand. `setup`: what it starts from.
fn window(size: [f32; 2], setup: impl FnOnce(&mut PierApp)) -> (Harness<'static>, Rc<RefCell<PierApp>>) {
    harness_app(Harness::builder(), 1.0, size.into(), true, |_| {}, setup)
}

/// A conversation Pi is ready in.
fn ready_tab() -> Tab {
    let mut tab = Tab::offline("C:/work/blog");
    let line = r#"{"type":"extension_ui_request","id":"s","method":"setStatus","statusKey":"pier-supervision","statusText":"Supervised"}"#;
    tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    tab
}

fn press(h: &mut Harness<'_>, modifiers: Modifiers, key: Key) {
    h.key_press_modifiers(modifiers, key);
    h.run_steps(3);
}

pub(super) fn click_at<S>(h: &mut Harness<'_, S>, pos: egui::Pos2) {
    click_with(h, pos, egui::PointerButton::Primary);
}

pub(super) fn click_with<S>(h: &mut Harness<'_, S>, pos: egui::Pos2, button: egui::PointerButton) {
    h.hover_at(pos);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
}

fn type_in(h: &mut Harness<'_>, id: egui::Id, text: &str) {
    h.ctx.memory_mut(|m| m.request_focus(id));
    h.run_steps(2);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
}

/// Removes a conversation's temporary folder, once no git reads it: Windows keeps the folder a program runs in.
fn remove(folder: &std::path::Path) {
    while super::git_view::reading(folder) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

fn new_box() -> egui::Id {
    egui::Id::NULL.with("new conversation text")
}

#[test]
fn a_conversation_found_by_its_words_opens_on_them_once_loaded() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab()]);
    let id = app.borrow().ws.tabs[0].id;
    super::search::open_with(&h.ctx, id, "zebra", 0);
    h.run_steps(5);
    let entries: Vec<_> = (0..60)
        .map(|n| {
            let parent = if n == 0 { "none".to_owned() } else { format!("m{}", n - 1) };
            let text = if n == 5 || n == 50 { format!("zebra {n}") } else { format!("line {n}\n\nmore\n\nmore") };
            serde_json::json!({"type": "message", "id": format!("m{n}"), "parentId": parent, "message": {"role": "user", "content": text}})
        })
        .collect();
    let data = serde_json::json!({"entries": entries, "leafId": "m59"});
    let line = serde_json::json!({"type": "response", "command": "get_entries", "success": true, "data": data}).to_string();
    app.borrow_mut().ws.tabs[0].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    h.run_steps(60);
    let at = h.get_by_label("zebra 5").rect();
    assert!(at.top() > 0.0 && at.bottom() < 700.0, "in sight: {at:?}");
}

#[test]
fn shift_enter_makes_a_line_and_enter_sends() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab()]);
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    type_in(&mut h, editor, "one");
    press(&mut h, Modifiers::SHIFT, Key::Enter);
    assert_eq!(app.borrow().ws.tabs[0].input, "one\n");
    let said = |app: &Rc<RefCell<PierApp>>| app.borrow().ws.tabs[0].t.entries().len();
    let before = said(&app);
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(said(&app) > before, "Enter sends (an offline tab says it cannot)");
}

#[test]
fn the_setting_that_sends_with_ctrl_enter_holds_on_both_boxes() {
    let (mut h, app) = window([1000.0, 700.0], |app| {
        app.settings.send_with_ctrl_enter = true;
        app.ws.tabs = vec![ready_tab()];
        app.open_new_page(Some("C:/work/blog".into()));
    });
    type_in(&mut h, new_box(), "one");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(app.borrow().new_page.as_ref().map(|p| p.text.clone()).as_deref(), Some("one\n"));
    app.borrow_mut().uncover();
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    type_in(&mut h, editor, "two");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(app.borrow().ws.tabs[0].input, "two\n");
}

#[test]
fn a_message_written_on_the_new_page_is_never_lost() {
    let (mut h, app) = window([1200.0, 800.0], |app| {
        app.ws.tabs = vec![ready_tab(), sample_tab(false)];
        app.open_new_page(Some("C:/work/api".into()));
    });
    let text = |app: &Rc<RefCell<PierApp>>| app.borrow().new_page.as_ref().map(|p| p.text.clone());
    type_in(&mut h, new_box(), "a long first message");
    // Escape in a menu closes the menu.
    h.get_by_label("Supervised").click();
    h.run_steps(3);
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(text(&app).as_deref(), Some("a long first message"), "Escape was for the menu");
    // Another conversation, then back; and asked for again from where it already is.
    press(&mut h, Modifiers::COMMAND, Key::Num1);
    assert!(app.borrow().new_page.is_none());
    app.borrow_mut().keep_page();
    let kept = app.borrow().ws.left.page().map(|p| (p.text.clone(), p.folder.clone()));
    assert_eq!(kept, Some(("a long first message".into(), Some("C:/work/api".into()))), "there again if Pier stops");
    assert!(app.borrow().unsent().is_empty(), "so closing Pier does not ask");
    press(&mut h, Modifiers::COMMAND, Key::T);
    press(&mut h, Modifiers::COMMAND, Key::T);
    assert_eq!(text(&app).as_deref(), Some("a long first message"));
    let folder = app.borrow().new_page.as_ref().and_then(|p| p.folder.clone());
    assert_eq!(folder, Some("C:/work/api".into()), "its folder too");
}

#[test]
fn a_file_added_before_the_folder_changes_is_named_from_the_folder_it_starts_in() {
    let attached = pier::attach::Attached::whole(std::path::Path::new(r"C:\work\blog\src\main.rs"), false);
    assert_eq!(attached.within(std::path::Path::new(r"C:\work\blog")).name, "src/main.rs");
    assert_eq!(attached.within(std::path::Path::new(r"C:\work\api")).name, r"C:\work\blog\src\main.rs");
    let folder = pier::attach::Attached::whole(std::path::Path::new(r"C:\work\blog\docs"), true);
    assert_eq!(folder.within(std::path::Path::new(r"C:\work\blog")).name, "docs/");
}

#[test]
fn closing_a_conversation_with_an_unsent_message_asks() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab()]);
    app.borrow_mut().ws.tabs[0].input = "not sent".into();
    press(&mut h, Modifiers::COMMAND, Key::W);
    assert_eq!(app.borrow().ws.tabs.len(), 1);
    assert!(h.query_by_label_contains("have not sent is lost").is_some());
    h.get_by_label("Close without sending").click();
    h.run_steps(3);
    assert!(app.borrow().ws.tabs.is_empty());
}

/// Escape, a click outside and Cancel lose nothing; Enter answers none of them but Delete.
#[test]
fn the_questions_that_protect_work_are_left_without_losing_any() {
    let folder = std::env::temp_dir().join(format!("pier-questions-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("notes.md");
    std::fs::write(&file, "as saved").unwrap();
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![Tab::offline(&folder.to_string_lossy())]);
    app.borrow_mut().ws.tabs[0].input = "not sent".into();
    super::files_view::request_line(&h.ctx, file.clone(), Some(1));
    h.run_steps(5);
    let text = h.get_all_by_value("as saved").last().unwrap().rect().center();
    click_at(&mut h, text);
    h.event(egui::Event::Text("changed ".into()));
    h.run_steps(2);
    assert!(app.borrow().files[0].dirty());

    type Ask = fn(&mut PierApp, &egui::Context);
    let close_tab: Ask = |app, ctx| app.close_tab(ctx, 0);
    let close_file: Ask = |app, _| app.close_file(0, true);
    let quit: Ask = |app, _| app.quit_ask = true;
    let delete: Ask = |app, _| app.history.deleting = Some(("C:/not/there.jsonl".into(), "Old talk".into()));
    for (ask, title, cancel) in [
        (close_tab, "Close \"", "Keep it"),
        (close_file, "Save the changes to \"notes.md\"?", "Cancel"),
        (quit, "Save the changes to \"notes.md\" before closing Pier?", "Cancel"),
        (delete, "Delete \"Old talk\"?", "Cancel"),
    ] {
        for way in ["Escape", "outside", "cancel", "Enter"] {
            ask(&mut app.borrow_mut(), &h.ctx);
            h.run_steps(3);
            assert!(h.query_by_label_contains(title).is_some(), "{title} is asked");
            match way {
                "Escape" => press(&mut h, Modifiers::NONE, Key::Escape),
                "outside" => click_at(&mut h, egui::pos2(980.0, 680.0)),
                "cancel" => h.get_by_label(cancel).click(),
                _ => press(&mut h, Modifiers::NONE, Key::Enter),
            }
            h.run_steps(3);
            let deletes = way == "Enter" && title.starts_with("Delete");
            assert_eq!(h.query_by_label_contains(title).is_some(), way == "Enter" && !deletes, "{title} after {way}");
            let mut app = app.borrow_mut();
            assert_eq!(app.history.delete_error.is_some(), deletes, "{title} after {way}: that file cannot be deleted");
            assert!(app.ws.tabs.len() == 1 && app.files[0].dirty() && !app.quitting, "{title} after {way}");
            app.closing_file = None;
            app.quit_ask = false;
            h.ctx.data_mut(|d| d.remove::<u64>(super::closing_id()));
        }
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "as saved");
    // In a pane beside the conversation, Ctrl+W is for the file one types in.
    app.borrow_mut().open_in_pane(super::panes::file_id(&file), super::panes::Zone::Right);
    app.borrow_mut().ws.tabs[0].input.clear();
    h.run_steps(5);
    h.ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with(("file_editor", &file))));
    h.run_steps(2);
    press(&mut h, Modifiers::COMMAND, Key::W);
    assert!(app.borrow().ws.tabs.len() == 1 && h.query_by_label_contains("Save the changes to").is_some());
    remove(&folder);
}

#[test]
fn closing_pier_while_pi_works_is_asked_about_and_so_is_signing_out() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![sample_tab(true), ready_tab()]);
    // What the window's × does.
    let close = |h: &mut Harness<'_>, app: &Rc<RefCell<PierApp>>| {
        let asks = app.borrow().loses(&h.ctx);
        app.borrow_mut().quit_ask = asks;
        h.run_steps(3);
    };
    close(&mut h, &app);
    assert!(h.query_by_label_contains("Pi is still working").is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(!app.borrow().quit_ask && !app.borrow().quitting);
    close(&mut h, &app);
    h.get_by_label("Stop and close").click();
    h.run_steps(3);
    assert!(app.borrow().quitting);
    // Pi is done before the answer: closed, as asked.
    app.borrow_mut().quitting = false;
    app.borrow_mut().quit_ask = true;
    app.borrow_mut().ws.tabs.remove(0);
    h.run_steps(3);
    assert!(app.borrow().quitting && !app.borrow().quit_ask);
    // Nothing at work: closed with no question.
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab()]);
    close(&mut h, &app);
    assert!(!app.borrow().quit_ask);

    let account = pier::forge::Account {
        forge: pier::forge::Forge::GitHub,
        host: "example.test".into(),
        user: "someone".into(),
        active: true,
        broken: false,
        name: String::new(),
    };
    super::settings_page::open_at(&h.ctx, "accounts");
    h.run_steps(3);
    h.ctx.data_mut(|d| d.insert_temp(super::accounts_page::leaving_id(), account));
    h.run_steps(3);
    assert!(h.query_by_label("Sign out \"someone\" of example.test?").is_some());
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.query_by_label("Sign out \"someone\" of example.test?").is_none());
}

#[test]
fn the_changes_page_has_its_own_escape_and_ctrl_w_and_shows_approvals() {
    let (mut h, app) = window([1200.0, 800.0], |app| {
        app.ws.tabs = vec![sample_tab(true)];
        app.review = Some(app.ws.tabs[0].id);
    });
    assert!(h.query_by_label("Back to the conversation").is_some(), "the Changes page shows");
    assert!(h.query_all_by_label_contains("Allow").count() > 0, "the approval waiting is not hidden by it");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(app.borrow().review.is_none());
    let running = |app: &Rc<RefCell<PierApp>>| app.borrow().ws.tabs[0].t.state().is_running();
    assert!(running(&app), "the run goes on");
    let id = app.borrow().ws.tabs[0].id;
    app.borrow_mut().review = Some(id);
    press(&mut h, Modifiers::COMMAND, Key::W);
    assert!(app.borrow().review.is_none() && app.borrow().ws.tabs.len() == 1);
}

#[test]
#[cfg(windows)]
fn a_program_is_shown_in_its_folder_and_not_run() {
    use std::path::Path;
    assert!(["a.exe", "b.BAT", "c.lnk", "d.hta"].iter().all(|f| super::runs(Path::new(f))));
    assert!(!super::runs(Path::new("notes.txt")));
}

#[test]
fn a_command_is_never_cut_where_it_is_allowed() {
    let command = "git push origin main --force && git clean -fdx C:/work";
    let line =
        serde_json::json!({"type": "extension_ui_request", "id": "a", "method": "confirm", "title": "Allow bash?", "message": command});
    let mut tab = ready_tab();
    tab.t.apply_event(&parse_line(line.to_string().as_bytes()).unwrap().unwrap());
    let (h, _app) = window([420.0, 700.0], |app| app.ws.tabs = vec![tab]);
    assert!(h.query_by_label(command).is_some(), "a line of its own when the title has no room");
}

#[test]
fn a_list_hidden_in_a_wide_window_stays_hidden_in_a_narrow_one() {
    let (mut h, app) = window([1200.0, 800.0], |app| app.ws.tabs = vec![ready_tab()]);
    app.borrow_mut().toggle_sidebar();
    h.run_steps(2);
    assert!(!app.borrow().sidebar_shown());
    h.set_size(egui::vec2(640.0, 800.0));
    h.run_steps(3);
    assert!(!app.borrow().sidebar_shown(), "narrow: only when asked for");
    app.borrow_mut().toggle_sidebar();
    h.set_size(egui::vec2(1200.0, 800.0));
    h.run_steps(3);
    assert!(!app.borrow().sidebar_shown(), "wide again: still hidden");
}

#[test]
fn the_arrows_move_a_slider_and_leave_the_keyboard_on_it() {
    let value = Rc::new(RefCell::new(5_u8));
    let shown = Rc::clone(&value);
    let mut h = Harness::builder().with_size([400.0, 100.0]).build_ui(move |ui| {
        ui.horizontal(|ui| {
            super::style::slider(ui, &mut shown.borrow_mut(), 0..=10, "Intensity");
            let _ = ui.button("Next");
        });
    });
    h.get_by_label("Intensity").focus();
    h.run_steps(2);
    for _ in 0..2 {
        h.key_press(Key::ArrowRight);
        h.run_steps(2);
    }
    assert_eq!(*value.borrow(), 7);
}

#[test]
fn enter_in_a_filtered_menu_takes_the_row_tab_went_to() {
    let picked = Rc::new(RefCell::new(None));
    let taken = Rc::clone(&picked);
    let mut h = Harness::builder().with_size([400.0, 400.0]).build_ui(move |ui| {
        if !super::style::fonts_ready(ui) {
            return;
        }
        let mut filter = super::menu::Filter::show(ui, egui::Id::NULL.with("test filter"), "Search");
        let (lit, entered) = filter.rows(ui, 3, None);
        for (n, name) in ["one", "two", "three"].into_iter().enumerate() {
            if super::menu::Item::new(name).lit(n == lit).show(ui).clicked() || entered == Some(n) {
                *taken.borrow_mut() = Some(name);
            }
        }
    });
    h.run_steps(3);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(picked.borrow_mut().take(), Some("one"), "from the field: the lit row");
    for _ in 0..2 {
        h.key_press(Key::Tab);
        h.run_steps(2);
    }
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(*picked.borrow(), Some("two"));
}

#[test]
fn a_file_beside_the_conversation_can_be_seen_in_a_narrow_window() {
    let file = std::env::temp_dir().join(format!("pier-narrow-{}.txt", std::process::id()));
    std::fs::write(&file, "some words").unwrap();
    let id = super::panes::file_id(&file);
    let (mut h, app) = window([520.0, 700.0], |app| {
        app.ws.tabs = vec![ready_tab()];
        let folder = std::env::temp_dir();
        app.files.push(super::files_view::FilePage::open(file.clone(), folder, None));
        app.open_in_pane(id, super::panes::Zone::Right);
    });
    let words = |h: &Harness<'_>| h.query_all_by_value("some words").count() > 0;
    assert!(words(&h), "the pane just asked for");
    app.borrow_mut().lone = None;
    h.run_steps(3);
    assert!(!words(&h), "the conversation again");
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn an_approval_brings_its_conversation_back_in_a_narrow_window() {
    let file = std::env::temp_dir().join(format!("pier-narrow-ask-{}.txt", std::process::id()));
    std::fs::write(&file, "some words").unwrap();
    let id = super::panes::file_id(&file);
    let (mut h, app) = window([520.0, 700.0], |app| {
        app.ws.tabs = vec![ready_tab(), sample_tab(true)];
        app.files.push(super::files_view::FilePage::open(file.clone(), std::env::temp_dir(), None));
        app.open_in_pane(id, super::panes::Zone::Right);
        app.show_lone(id);
    });
    assert!(h.query_all_by_value("some words").count() > 0, "the file alone");
    {
        let mut app = app.borrow_mut();
        app.ws.tabs.remove(0);
        app.panes = None;
        app.open_in_pane(id, super::panes::Zone::Right);
        app.show_lone(id);
    }
    h.run_steps(3);
    assert_eq!(h.query_all_by_value("some words").count(), 0);
    assert!(h.query_all_by_label_contains("Deny").count() > 0, "the question can be answered");
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn the_keyboard_in_another_panes_editor_makes_its_conversation_the_active_one() {
    let (mut h, app) = window([1600.0, 900.0], |app| {
        app.ws.tabs = vec![ready_tab(), ready_tab()];
        let second = app.ws.tabs[1].id;
        app.open_in_pane(second, super::panes::Zone::Right);
        app.ws.active = 0;
    });
    let editor = |i: usize| super::composer::editor_id(app.borrow().ws.tabs[i].id);
    let (first, second) = (editor(0), editor(1));
    h.ctx.memory_mut(|m| m.request_focus(first));
    h.run_steps(3);
    assert_eq!(app.borrow().ws.active, 0);
    for _ in 0..40 {
        h.key_press(Key::Tab);
        h.run_steps(3);
        let typed_in = h.ctx.memory(|m| m.focused());
        if typed_in == Some(second) {
            assert_eq!(app.borrow().ws.active, 1);
            return;
        }
        assert_eq!(app.borrow().ws.active, 0, "not before its editor has the keyboard");
    }
    panic!("Tab never reached the other editor");
}

#[test]
fn the_line_between_two_panes_stops_where_a_message_box_would_not_fit() {
    let (mut h, app) = window([1700.0, 700.0], |app| {
        app.ws.tabs = vec![ready_tab(), ready_tab()];
        let second = app.ws.tabs[1].id;
        app.open_in_pane(second, super::panes::Zone::Right);
    });
    h.run_steps(30);
    let editor = |h: &Harness<'_>, i: usize| h.ctx.read_response(super::composer::editor_id(app.borrow().ws.tabs[i].id)).unwrap().rect;
    let (before, line) = (editor(&h, 0), (editor(&h, 0).right() + editor(&h, 1).left()) / 2.0);
    h.drag_at(egui::pos2(line, 300.0));
    h.run_steps(2);
    h.hover_at(egui::pos2(before.left(), 300.0));
    h.run_steps(2);
    h.drop_at(egui::pos2(before.left(), 300.0));
    h.run_steps(4);
    // A pane's least, 340 points, less the box's margins.
    let after = editor(&h, 0).width();
    assert!(before.width() > 400.0 && (265.0..275.0).contains(&after), "{after}");
}

#[test]
fn a_messages_buttons_stay_in_a_narrow_window() {
    let mut tab = ready_tab();
    let long = "word ".repeat(80);
    let line = serde_json::json!({"type": "message_start", "message": {"role": "user", "content": long}});
    tab.t.apply_event(&parse_line(line.to_string().as_bytes()).unwrap().unwrap());
    let (mut h, _app) = window([420.0, 700.0], |app| app.ws.tabs = vec![tab]);
    let bubble = h.query_all_by_label_contains("word word").last().unwrap().rect();
    h.event(egui::Event::PointerMoved(bubble.center()));
    h.run_steps(4);
    let button = h.get_by_label_contains("Fork from here").rect();
    assert!(button.left() >= 0.0 && button.right() <= bubble.left(), "{button:?} beside {bubble:?}");
}

#[test]
fn an_approvals_buttons_stay_in_the_narrowest_pane() {
    let mut tab = sample_tab(true);
    let mut h = Harness::builder().with_size([340.0, 500.0]).build_ui(move |ui| {
        if !super::style::fonts_ready(ui) {
            return;
        }
        super::approvals::show(&mut tab, ui, false);
    });
    h.run_steps(5);
    for label in ["Deny", "Always", "Allow"] {
        let r = h.get_all_by_label_contains(label).next().unwrap().rect();
        assert!(r.left() >= 24.0 && r.right() <= 316.0, "{label} {r:?}");
    }
}

#[test]
fn a_request_that_waits_shows_over_the_settings() {
    let (mut h, app) = window([1000.0, 700.0], |app| {
        app.ws.tabs = vec![ready_tab(), sample_tab(true)];
        app.settings_open = true;
    });
    h.get_by_label("Go to it").click();
    h.run_steps(3);
    assert!(!app.borrow().settings_open && app.borrow().ws.active == 1);
    assert!(h.query_all_by_label_contains("Allow").count() > 0);
}

#[test]
fn files_written_at_once_each_have_their_own_diff() {
    let mut tab = ready_tab();
    let call = |id: &str, path: &str| {
        format!(
            r#"{{"type":"toolcall_start","contentIndex":{id},"id":"w{id}","toolName":"write"}}|{{"type":"toolcall_end","contentIndex":{id},"toolCall":{{"id":"w{id}","name":"write","arguments":{{"path":"{path}"}}}}}}"#
        )
    };
    let updates = [call("1", "a.txt"), call("2", "b.txt"), call("3", "long.txt")].join("|");
    let updates = updates.split('|').map(|e| format!(r#"{{"type":"message_update","assistantMessageEvent":{e}}}"#));
    let ended = [("1", "@@ -0,0 +1 @@\\n+a"), ("2", "@@ -1 +1,2 @@\\n b\\n+c\\n+d"), ("3", "")].map(|(id, patch)| {
        format!(
            r#"{{"type":"tool_execution_end","toolCallId":"w{id}","toolName":"write","isError":false,"result":{{"details":{{"patch":"{patch}"}}}}}}"#
        )
    });
    for line in updates.chain(ended) {
        tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    }
    let touched = super::info::touched(&tab.folder, tab.t.entries());
    let said: Vec<_> = touched.iter().map(|f| (f.path.as_str(), f.new, f.added, f.diffs.len())).collect();
    assert_eq!(said, [("a.txt", true, 1, 1), ("b.txt", false, 2, 1), ("long.txt", false, 0, 0)]);
}

#[test]
fn an_extensions_question_is_answered_in_its_card() {
    let ask = |tab: &mut Tab, fields: &str| {
        let line = format!(r#"{{"type":"extension_ui_request",{fields}}}"#);
        tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    };
    let (mut h, app) = window([1000.0, 700.0], |app| {
        let mut tab = ready_tab();
        ask(&mut tab, r#""id":"q1","method":"select","title":"Which database?","options":["SQLite","Postgres"]"#);
        ask(&mut tab, r#""id":"q2","method":"input","title":"Its name?""#);
        app.ws.tabs = vec![tab];
    });
    let armed = std::time::Duration::from_millis(450);
    std::thread::sleep(armed);
    h.run_steps(2);
    press(&mut h, Modifiers::ALT, Key::Y);
    assert_eq!(app.borrow().ws.tabs[0].t.approvals().len(), 2, "the key that allows answers no question");
    h.get_by_label("Postgres").click();
    h.run_steps(3);
    assert_eq!(app.borrow().ws.tabs[0].t.approvals()[0].id, "q2");
    std::thread::sleep(armed);
    type_in(&mut h, egui::Id::NULL.with(("answer", "q2")), "notes");
    h.get_by_label("Send").click();
    h.run_steps(3);
    assert!(app.borrow().ws.tabs[0].t.approvals().is_empty());
}

#[test]
fn the_spending_limits_card_shows_both_choices_whole_and_no_skip() {
    let (mut h, app) = window([1000.0, 700.0], |app| {
        let mut tab = ready_tab();
        let ask = r#"{"type":"extension_ui_request","id":"q","method":"select","title":"This conversation has cost $5.02. Your limit is $5.00.","options":["Go on, up to $10.02","Stop here"]}"#;
        tab.t.apply_event(&parse_line(ask.as_bytes()).unwrap().unwrap());
        app.ws.tabs = vec![tab];
    });
    std::thread::sleep(std::time::Duration::from_millis(450));
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("Skip").count(), 0, "it would stop Pi without saying so");
    // Where the eye sees it, not only somewhere in the tree: nothing past the card's end takes the pointer.
    let stop = h.get_by_label("Stop here").rect();
    let at = egui::pos2(stop.center().x, stop.bottom() - 3.0);
    h.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
    assert!(app.borrow().ws.tabs[0].t.approvals().is_empty());
}

#[test]
fn a_clicked_notification_shows_its_conversation() {
    let (h, app) = window([1000.0, 700.0], |app| {
        app.ws.tabs = vec![ready_tab(), sample_tab(true)];
        app.settings_open = true;
    });
    let mut app = app.borrow_mut();
    app.notifier.about = Some(app.ws.tabs[1].id);
    app.ws.tabs.swap(0, 1); // moved since: found by its id, not by its place
    app.ws.active = 1;
    app.come_forward(&h.ctx);
    assert!(app.ws.active == 0 && !app.settings_open);
    app.ws.active = 1;
    app.notifier.about = Some(u64::MAX);
    app.come_forward(&h.ctx);
    assert_eq!(app.ws.active, 1, "closed meanwhile: Pier comes forward as it is");
}

#[test]
fn a_run_that_ends_behind_the_settings_is_unread() {
    let (h, app) = window([1000.0, 700.0], |app| {
        app.ws.tabs = vec![super::preview::working_tab(false)];
        app.settings_open = true;
    });
    let mut app = app.borrow_mut();
    app.call_attention(&h.ctx);
    app.ws.tabs[0].t.apply_event(&parse_line(br#"{"type":"agent_settled"}"#).unwrap().unwrap());
    app.call_attention(&h.ctx);
    assert!(app.ws.tabs[0].unread);
}

#[test]
fn a_limit_and_a_delay_take_a_value_of_ones_own() {
    let (mut h, app) = window([1000.0, 1300.0], |app| app.settings_open = true);
    let mut set = |page: &'static str, menu: &str, written: &str| {
        h.ctx.data_mut(|d| d.insert_temp(super::settings_page::page_id(), page));
        h.run_steps(20); // the page comes in
        let button = h.get_all_by_role_and_label(egui::accesskit::Role::ComboBox, menu).next().unwrap().rect().center();
        click_at(&mut h, button);
        h.run_steps(3);
        h.get_all_by_role(egui::accesskit::Role::TextInput).last().unwrap().focus();
        h.run_steps(1);
        h.event(egui::Event::Text(written.into()));
        h.run_steps(2);
        press(&mut h, Modifiers::NONE, Key::Enter);
        h.run_steps(3);
        let s = &app.borrow().settings;
        (s.auto_deny_secs, s.conversation_limit, s.day_limit)
    };
    assert_eq!(set("spending", "No limit", "7,5"), (0, 7.5, 0.0));
    assert_eq!(set("approvals", "Never", "5"), (300, 7.5, 0.0));
    assert_eq!(set("approvals", "5 min", "3 s"), (300, 7.5, 0.0), "too short to read a request: nothing changes");
}

#[test]
fn the_settings_search_finds_a_page_by_its_name() {
    let (mut h, _app) = window([1000.0, 700.0], |app| app.settings_open = true);
    h.run_steps(2);
    press(&mut h, Modifiers::NONE, Key::Slash);
    h.run_steps(2);
    h.event(egui::Event::Text("skills".into()));
    h.run_steps(3);
    h.get_all_by_label("Skills").last().unwrap().click(); // the menu on the left has it too
    h.run_steps(3);
    assert_eq!(h.ctx.data(|d| d.get_temp::<&'static str>(super::settings_page::page_id())), Some("skills"));
}

/// Pier's window with its animations, at 120 frames a second.
fn moving(size: [f32; 2], setup: impl FnOnce(&mut PierApp)) -> (Harness<'static>, Rc<RefCell<PierApp>>) {
    // The harness lands every scroll at once; a real window starts from egui's own style.
    let first = |ctx: &egui::Context| ctx.all_styles_mut(|s| s.scroll_animation = Default::default());
    let (mut h, app) = harness_app(Harness::builder().with_step_dt(1.0 / 120.0), 1.0, size.into(), true, first, setup);
    super::motion::still(false);
    // The harness turns egui's own off; `motion::refresh`, which only the real window calls, sets them so.
    h.ctx.all_styles_mut(|s| s.animation_time = super::motion::QUICK);
    h.run_steps(60);
    (h, app)
}

/// What `read` gives over the half second that follows: it goes one way, in many small steps, and Pier rests after.
fn glides(h: &mut Harness<'_>, what: &str, read: impl Fn(&Harness<'_>) -> f32) -> (f32, f32) {
    let mut seen = vec![read(h)];
    for _ in 0..60 {
        h.step();
        seen.push(read(h));
    }
    let (from, to) = (seen[0], seen[60]);
    let span = (to - from).abs();
    let steps: Vec<f32> = seen.windows(2).map(|w| (w[1] - w[0]) * (to - from).signum()).collect();
    assert!(span > 4.0, "{what}: it moves: {seen:?}");
    assert!(steps.iter().all(|s| *s > -0.6), "{what}: one way: {seen:?}");
    assert!(steps.iter().all(|s| *s < span * 0.35 + 1.0), "{what}: no jump: {seen:?}");
    // The gradient drifts and the scroll bar goes away later: slow frames, asked for ahead. A git read that ends in the
    // background asks for one at once, any time: a few more frames, and nothing asks any more.
    let rests = (0..10).any(|_| {
        let next = h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        h.step();
        next > std::time::Duration::from_millis(10)
    });
    assert!(rests, "{what}: at rest, no frame at once: {:?}", h.ctx.repaint_causes());
    (from, to)
}

#[test]
fn pi_at_work_costs_few_pictures_while_another_window_has_the_keyboard() {
    let (mut h, _app) = moving([1000.0, 700.0], |app| app.ws.tabs = vec![super::preview::working_tab(false)]);
    let wait = |h: &Harness<'_>| h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert_eq!(wait(&h), std::time::Duration::ZERO, "in Pier, the spinner turns at the screen's rate");
    h.input_mut().focused = false;
    h.run_steps(5);
    assert!(wait(&h) >= std::time::Duration::from_millis(30), "{:?}", h.ctx.repaint_causes());
    super::waker(&h.ctx)();
    h.step();
    assert!(wait(&h) >= std::time::Duration::from_millis(30), "nor does each word Pi sends draw one at once");
}

#[test]
fn a_list_lands_on_its_lit_row_at_once() {
    let (mut h, _app) = moving([1000.0, 700.0], |app| app.ws.tabs = (0..30).map(|_| ready_tab()).collect());
    super::palette::open(&h.ctx);
    h.run_steps(5);
    let place = |h: &Harness<'_>| h.get_by_label("Appearance").rect().top();
    let before = place(&h);
    for _ in 0..20 {
        press(&mut h, Modifiers::NONE, Key::ArrowDown);
    }
    let landed = place(&h);
    h.run_steps(40);
    assert!(landed < before - 100.0, "it follows the arrows");
    assert_eq!(place(&h), landed, "and does not run on behind them");
}

#[test]
fn ctrl_k_opens_the_palette_and_closes_it() {
    let (mut h, _app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab()]);
    press(&mut h, Modifiers::COMMAND, Key::K);
    assert!(super::palette::is_open(&h.ctx));
    press(&mut h, Modifiers::COMMAND, Key::K);
    assert!(!super::palette::is_open(&h.ctx));
}

#[test]
fn enter_in_the_model_menu_keeps_the_default_model_when_it_is_the_one_chosen() {
    let model = |id: &str| pier::pi::config::Listed {
        provider: "anthropic".into(),
        id: id.into(),
        context: "200K".into(),
        thinks: true,
        images: true,
    };
    super::catalog::show(vec![model("claude-haiku-4-5"), model("claude-sonnet-4-6")]);
    let (mut h, app) = window([1000.0, 700.0], |app| app.open_new_page(Some("C:/work/blog".into())));
    let mut pick = |keys: &[Key]| {
        let button = |n: &egui_kittest::Node<'_>| n.rect().top() > 200.0;
        let model = app.borrow().new_page.as_ref().unwrap().model.clone().map_or("Default model", |_| "claude-haiku-4-5");
        h.get_all_by_label(model).find(button).unwrap().click();
        h.run_steps(4);
        for key in keys {
            press(&mut h, Modifiers::NONE, *key);
        }
        app.borrow().new_page.as_ref().unwrap().model.clone()
    };
    assert_eq!(pick(&[Key::Enter]), None);
    assert_eq!(pick(&[Key::ArrowDown, Key::Enter]).as_deref(), Some("anthropic/claude-haiku-4-5"));
    assert_eq!(pick(&[Key::ArrowUp, Key::Enter]), None, "and the arrows go back up to it");
}

/// Turns the wheel over the conversation: `up` points toward its start.
fn wheel(h: &mut Harness<'_>, up: f32) {
    turn(h, up);
    h.run_steps(200); // until egui's smoothing has spent all of it
}

fn turn(h: &mut Harness<'_>, up: f32) {
    h.event(egui::Event::PointerMoved(egui::pos2(600.0, 200.0)));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, up),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
}

fn feed(app: &Rc<RefCell<PierApp>>, line: &str) {
    app.borrow_mut().ws.tabs[0].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
}

#[test]
fn a_run_that_ends_leaves_a_reader_who_scrolled_up_where_they_are() {
    let (mut h, app) = moving([1000.0, 420.0], |app| app.ws.tabs = vec![sample_tab(true)]);
    let id = app.borrow().ws.tabs[0].t.approvals()[0].id.clone();
    super::approvals::apply(&mut app.borrow_mut().ws.tabs[0], (id, super::approvals::Answer::Allow));
    h.run_steps(60);
    let read = |h: &Harness<'_>| h.get_all_by_label_contains("queue editor").next().map(|n| n.rect().top());
    wheel(&mut h, 100.0);
    let before = read(&h);
    for line in [r#"{"type":"tool_execution_end","toolCallId":"c4","toolName":"bash","isError":false}"#, r#"{"type":"agent_settled"}"#] {
        feed(&app, line);
    }
    for _ in 0..60 {
        h.step();
        assert_eq!(read(&h), before);
    }
}

/// A conversation much taller than the window: messages of one line to sixteen.
fn long_talk() -> (Harness<'static>, Rc<RefCell<PierApp>>) {
    moving([1000.0, 420.0], |app| {
        let mut tab = sample_tab(false);
        for n in 0..12 {
            let text = format!("Message {n}\n{}", "a long line of words ".repeat(n * 9));
            let line = serde_json::json!({"type": "message_start", "message": {"role": "user", "content": text}});
            tab.t.apply_event(&parse_line(line.to_string().as_bytes()).unwrap().unwrap());
        }
        app.ws.tabs = vec![tab];
    })
}

#[test]
fn keys_go_through_a_conversation_from_the_message_box() {
    let (mut h, app) = long_talk();
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    h.ctx.memory_mut(|m| m.request_focus(editor));
    h.run_steps(2);
    let top = |h: &Harness<'_>, n: usize| h.query_all_by_label_contains(&format!("Message {n}\n")).next().map(|m| m.rect().top());
    // From the end, message after message, each at the same place under the tabs though none was drawn before.
    let mut places = Vec::new();
    for n in (5..12).rev() {
        press(&mut h, Modifiers::ALT, Key::ArrowUp);
        places.push(top(&h, n).unwrap_or_else(|| panic!("message {n} is in sight")));
    }
    assert!(places.iter().all(|p| (p - places[0]).abs() < 1.0), "{places:?}");
    press(&mut h, Modifiers::ALT, Key::ArrowDown);
    assert!((top(&h, 6).unwrap() - places[0]).abs() < 1.0);
    // A page down, then one up: back where it was, at once.
    press(&mut h, Modifiers::NONE, Key::PageDown);
    assert!(top(&h, 6).is_none_or(|y| y < places[0] - 100.0));
    press(&mut h, Modifiers::NONE, Key::PageUp);
    assert!((top(&h, 6).unwrap() - places[0]).abs() < 1.0);
    // The project's check under the last answer: past the end, it shows too.
    let took = std::time::Duration::from_secs(1);
    let report = pier::workspace::check::Report { command: "npm test".into(), passed: Ok(false), said: "one\ntwo".into(), took };
    app.borrow_mut().ws.tabs[0].check = pier::workspace::check::Check::at(None, Some(report));
    for _ in 0..12 {
        press(&mut h, Modifiers::ALT, Key::ArrowDown);
    }
    assert!(h.query_by_label("Check again").is_some());
    let last = top(&h, 11).unwrap();
    feed(&app, r#"{"type":"message_start","message":{"role":"user","content":"and after it"}}"#);
    h.run_steps(10);
    assert!(top(&h, 11).is_none_or(|y| y < last - 20.0), "past the last one, the end is followed");
}

#[test]
fn the_dashes_beside_a_conversation_open_the_list_of_its_messages() {
    let (mut h, _app) = long_talk();
    let role = egui::accesskit::Role::ListItem;
    let row = |h: &Harness<'_>, n: usize| {
        h.query_by_role_and_label(role, &format!("Message {n}"))
            .map(|r| (r.rect(), r.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)))
    };
    let top = |h: &Harness<'_>, n: usize| h.query_all_by_label_contains(&format!("Message {n}\n")).next().map(|m| m.rect().top());
    let view = h.get_all_by_label_contains("Message 11\n").next().unwrap().rect();
    // Past the bubble's margin: the dashes, in the middle of the conversation, then the scroll bar.
    let (away, dashes, bar) = (egui::pos2(500.0, 170.0), egui::pos2(view.right() + 26.0, 170.0), egui::pos2(view.right() + 37.0, 170.0));
    h.hover_at(away);
    h.run_steps(30);
    h.hover_at(dashes);
    h.run_steps(3);
    h.hover_at(bar);
    h.run_steps(60);
    assert_eq!(row(&h, 11), None, "on its way to the scroll bar, the pointer opens nothing");
    h.hover_at(dashes);
    h.run_steps(60);
    assert!(row(&h, 11).expect("the list, on the message being read").1);
    // The last ones cannot come up to the top: the one chosen is still the one lit.
    for n in [10, 8] {
        let at = row(&h, n).unwrap().0.center();
        click_at(&mut h, at);
        h.run_steps(30);
        assert!(row(&h, n).unwrap().1 && !row(&h, 11).unwrap().1, "message {n}");
    }
    let place = top(&h, 8).expect("in sight");
    let six = row(&h, 6).unwrap().0.center();
    click_at(&mut h, six);
    h.run_steps(30);
    assert!((top(&h, 6).expect("in sight") - place).abs() < 1.0, "each at the top of the view");
    wheel(&mut h, -3000.0);
    assert_eq!(row(&h, 6), None, "the pointer gone, the list goes");
    h.hover_at(dashes);
    h.run_steps(60);
    assert!(row(&h, 11).unwrap().1, "scrolled to the end, the last one is lit again");
    // Left by a key instead: the one gone to is lit, not the one clicked before.
    let nine = row(&h, 9).unwrap().0.center();
    click_at(&mut h, nine);
    h.run_steps(30);
    press(&mut h, Modifiers::ALT, Key::ArrowUp);
    h.run_steps(30);
    assert!(row(&h, 8).unwrap().1 && !row(&h, 9).unwrap().1);
    // On the scroll bar beside it, the pointer has left the list.
    h.hover_at(egui::pos2(bar.x, row(&h, 8).unwrap().0.center().y));
    h.run_steps(60);
    assert_eq!(row(&h, 8), None);
}

#[test]
fn the_list_of_messages_grows_with_them_and_forgets_a_pointer_long_gone() {
    let talk = |n: usize| {
        let text = format!("Message {n}\n{}", "a long line of words ".repeat(60));
        serde_json::json!({"type": "message_start", "message": {"role": "user", "content": text}}).to_string()
    };
    let (mut h, app) = moving([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab(), ready_tab()]);
    (0..4).for_each(|n| feed(&app, &talk(n)));
    h.run_steps(60);
    let rows = |h: &Harness<'_>| h.query_all_by_role(egui::accesskit::Role::ListItem).filter(|r| r.rect().left() > 600.0).count();
    let away = egui::pos2(500.0, 200.0);
    let bubble = h.get_all_by_label_contains("Message 3\n").next().unwrap().rect();
    let dashes = egui::pos2(bubble.right() + 26.0, 316.0);
    let open = |h: &mut Harness<'_>| {
        h.hover_at(away);
        h.run_steps(60);
        assert_eq!(rows(h), 0);
        h.hover_at(dashes);
        h.run_steps(60);
        rows(h)
    };
    assert_eq!(open(&mut h), 4);
    h.hover_at(away);
    h.run_steps(60);
    (4..12).for_each(|n| feed(&app, &talk(n)));
    h.run_steps(60);
    assert_eq!(open(&mut h), 12, "all of them have room");
    // Another conversation meanwhile: back in this one, the list has to be asked for again.
    app.borrow_mut().ws.active = 1;
    h.run_steps(60);
    app.borrow_mut().ws.active = 0;
    h.run_steps(3);
    assert_eq!(rows(&h), 0);
}

#[test]
fn a_message_sent_from_higher_up_shows_with_its_answer() {
    let (mut h, app) = long_talk();
    wheel(&mut h, 3000.0);
    let last = |h: &Harness<'_>| h.query_all_by_label_contains("Pi is not running").count();
    assert_eq!(last(&h), 0);
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    type_in(&mut h, editor, "one more");
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(3);
    assert_eq!(last(&h), 1, "what an offline tab answers, at the end");
    let at = h.get_by_label_contains("Pi is not running").rect().bottom();
    feed(&app, r#"{"type":"message_start","message":{"role":"user","content":"and after it"}}"#);
    h.run_steps(10);
    assert!(h.get_by_label_contains("Pi is not running").rect().bottom() < at - 20.0, "the end is followed again");
}

#[test]
fn the_arrows_and_enter_take_a_command_and_a_whole_one_is_sent() {
    let (mut h, app) = window([1000.0, 700.0], |app| {
        let mut tab = ready_tab();
        let commands = br#"{"type":"response","command":"get_commands","success":true,"data":{"commands":[{"name":"review-all","source":"prompt"},{"name":"review","source":"prompt"}]}}"#;
        tab.t.apply_event(&parse_line(commands).unwrap().unwrap());
        app.ws.tabs = vec![tab];
    });
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    let input = || app.borrow().ws.tabs[0].input.clone();
    let said = || app.borrow().ws.tabs[0].t.entries().len();
    let before = said();
    type_in(&mut h, editor, "/re");
    press(&mut h, Modifiers::NONE, Key::ArrowDown);
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!((input().as_str(), said()), ("/review-all ", before), "the second one, not sent");
    app.borrow_mut().ws.tabs[0].input.clear();
    type_in(&mut h, editor, "/review");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(said() > before, "written in full, it is sent");
}

#[test]
fn escape_closes_the_list_of_commands_before_it_stops_pi() {
    let (mut h, app) = window([1000.0, 700.0], |app| {
        let mut tab = ready_tab();
        let commands =
            br#"{"type":"response","command":"get_commands","success":true,"data":{"commands":[{"name":"review","source":"prompt"}]}}"#;
        tab.t.apply_event(&parse_line(commands).unwrap().unwrap());
        tab.t.apply_event(&parse_line(br#"{"type":"agent_start"}"#).unwrap().unwrap());
        app.ws.tabs = vec![tab];
    });
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    let stopped = |h: &Harness<'_>| h.query_all_by_label_contains("Cannot send").count() > 0; // no Pi behind it
    assert!(app.borrow().ws.tabs[0].t.state().is_running());
    type_in(&mut h, editor, "/re");
    assert!(h.query_by_label("Pi commands").is_some());
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.query_by_label("Pi commands").is_none() && !stopped(&h), "the list closes, Pi goes on");
    h.event(egui::Event::Text("v".into()));
    h.run_steps(2);
    assert_eq!(app.borrow().ws.tabs[0].input, "/rev", "the message box still has the keyboard");
    assert!(h.query_by_label("Pi commands").is_some(), "typing on opens it again");
    press(&mut h, Modifiers::NONE, Key::Escape);
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(stopped(&h), "with no list, Escape stops Pi");
}

/// A conversation where Pi read `reads` files, then a step failed with `output`, then its answer.
fn failed_step(reads: usize, tool: &str, args: serde_json::Value, output: &str) -> pier::workspace::Tab {
    use serde_json::json;
    let mut tab = ready_tab();
    let answer =
        |kind: &str| json!({"type": "message_update", "assistantMessageEvent": {"type": kind, "contentIndex": 0, "delta": "It failed."}});
    let step = |id: &str, tool: &str, args: &serde_json::Value, failed: bool, output: &str| {
        let call = json!({"id": id, "name": tool, "arguments": args});
        [
            json!({"type": "message_update", "assistantMessageEvent": {"type": "toolcall_start", "contentIndex": 0, "id": id, "toolName": tool}}),
            json!({"type": "message_update", "assistantMessageEvent": {"type": "toolcall_end", "contentIndex": 0, "toolCall": call}}),
            json!({"type": "tool_execution_end", "toolCallId": id, "toolName": tool, "isError": failed, "result": {"content": [{"type": "text", "text": output}]}}),
        ]
    };
    let mut events =
        vec![json!({"type": "agent_start"}), json!({"type": "message_start", "message": {"role": "user", "content": "Do it."}})];
    events.extend((0..reads).flat_map(|n| step(&format!("r{n}"), "read", &json!({"path": format!("{n}.rs")}), false, "")));
    events.extend(step("c1", tool, &args, true, output));
    events.extend([answer("text_start"), answer("text_delta"), json!({"type": "agent_end"}), json!({"type": "agent_settled"})]);
    for event in events {
        tab.t.apply_event(&parse_line(event.to_string().as_bytes()).unwrap().unwrap());
    }
    tab
}

#[test]
fn a_failure_says_why_without_a_click_and_a_refusal_does_not() {
    for (output, shown) in [("error: no such file", true), ("The user refused this.", false)] {
        let args = serde_json::json!({"path": "a.rs", "edits": [{"oldText": "asked for", "newText": "b"}]});
        let (mut h, _app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![failed_step(0, "edit", args, output)]);
        let seen = |h: &Harness<'_>, text: &str| h.query_all_by_label_contains(text).count() > 0;
        run_head(&h).click();
        h.run_steps(5);
        assert!(seen(&h, "Edited a.rs"), "its name is said with its spaces");
        assert_eq!(seen(&h, output), shown, "{output}");
        assert!(!seen(&h, "asked for"), "what was asked is one click away");
        if shown {
            h.get_by_label("… Show all").click();
            h.run_steps(5);
            assert!(seen(&h, "asked for") && seen(&h, "Show less"));
        }
    }
}

#[test]
fn a_run_with_a_failure_unfolds_smoothly() {
    let output = (1..=30).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
    let tab = failed_step(9, "bash", serde_json::json!({"command": "cargo test"}), &output);
    let (mut h, _app) = moving([1300.0, 900.0], |app| app.ws.tabs = vec![tab]);
    let answer = |h: &Harness<'_>| h.get_by_label("It failed.").rect().top();
    for what in ["unfolds", "folds", "unfolds again"] {
        run_head(&h).click();
        glides(&mut h, what, answer);
    }
}

#[test]
fn show_changes_opens_the_diff_under_the_file_edited() {
    let (mut h, _app) = window([1200.0, 900.0], |app| app.ws.tabs = vec![sample_tab(false)]);
    assert!(h.query_by_label_contains("+## 2.0").is_none());
    h.get_by_label("Show changes").click();
    h.run_steps(30);
    let edited = h.query_all_by_label_contains("Edited").next().unwrap().rect();
    let diff = h.get_by_label_contains("+## 2.0").rect();
    assert!(diff.top() > edited.top() && diff.top() - edited.bottom() < 60.0, "{edited:?} then {diff:?}");
}

#[test]
fn ctrl_tab_gives_the_keyboard_to_the_conversation_shown() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab(), ready_tab()]);
    app.borrow_mut().ws.active = 0;
    press(&mut h, Modifiers::COMMAND, Key::Tab);
    h.event(egui::Event::Text("hello".into()));
    h.run_steps(2);
    let app = app.borrow();
    assert_eq!((app.ws.active, app.ws.tabs[1].input.as_str()), (1, "hello"));
}

#[test]
fn ctrl_shift_t_with_nothing_closed_does_nothing() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab()]);
    press(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::T);
    assert!(app.borrow().new_page.is_none(), "Ctrl+T, without Shift, opens it");
    assert_eq!(app.borrow().ws.tabs.len(), 1);
}

#[test]
fn the_first_ctrl_k_and_ctrl_f_take_what_is_typed() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![sample_tab(false)]);
    let id = app.borrow().ws.tabs[0].id;
    press(&mut h, Modifiers::COMMAND, Key::F);
    h.event(egui::Event::Text("release".into()));
    h.run_steps(2);
    assert_eq!(super::search::get(&h.ctx, id).query, "release");
    press(&mut h, Modifiers::NONE, Key::Escape);
    press(&mut h, Modifiers::COMMAND, Key::K);
    h.event(egui::Event::Text("nothing like it".into()));
    h.run_steps(2);
    assert!(h.query_by_label_contains("Search the messages for \"nothing like it\"").is_some());
}

#[test]
fn ctrl_k_does_what_is_typed() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![sample_tab(false), sample_tab(true)]);
    let run = |h: &mut Harness<'_>, text: &str| {
        press(h, Modifiers::COMMAND, Key::K);
        h.event(egui::Event::Text(text.into()));
        h.run_steps(3);
        let there = h.query_all_by_label_contains(text).count();
        press(h, Modifiers::NONE, Key::Enter);
        there
    };
    run(&mut h, "Find in this");
    let id = app.borrow().ws.tabs[0].id;
    assert!(super::search::get(&h.ctx, id).open);
    h.event(egui::Event::Text("release".into()));
    h.run_steps(2);
    assert_eq!(super::search::get(&h.ctx, id).query, "release", "its field has the keyboard");
    press(&mut h, Modifiers::NONE, Key::Escape);
    run(&mut h, "Show or hide the conv");
    assert!(!app.borrow().sidebar_shown());
    assert_eq!(run(&mut h, "Close this tab"), 1);
    assert_eq!(app.borrow().ws.tabs.len(), 1);
    assert_eq!(run(&mut h, "Close this tab"), 0, "not while Pi works in it");
    assert_eq!(app.borrow().ws.tabs.len(), 1);
}

/// The line of the first run's steps (the projects in the column on the left unfold too).
fn run_head<'h>(h: &'h Harness<'_>) -> egui_kittest::Node<'h> {
    h.get_all_by_role(egui::Role::DisclosureTriangle).find(|n| n.rect().left() > 300.0).unwrap()
}

#[test]
fn what_opens_and_closes_slides_the_rest_along() {
    let (mut h, app) = moving([1300.0, 900.0], |app| {
        let mut other = ready_tab();
        other.folder = "C:/work/api".into();
        app.ws.tabs = vec![sample_tab(false), other, ready_tab()];
    });
    // A run's steps, under the answer that follows them.
    let answer = |h: &Harness<'_>| h.get_all_by_label_contains("The notes are in").next().unwrap().rect().top();
    let head = |h: &Harness<'_>| run_head(h).rect().top();
    let gap = |h: &Harness<'_>| answer(h) - head(h);
    run_head(&h).click();
    let (closed, open) = glides(&mut h, "a run unfolds", gap);
    assert!(open > closed + 40.0, "{closed} {open}");
    run_head(&h).click();
    assert!((glides(&mut h, "a run folds", gap).1 - closed).abs() < 0.6);
    // The columns: the tabs, between them, follow.
    // The strip's tabs, not the right column's.
    let first = |h: &Harness<'_>| {
        let tabs = h.get_all_by_role(egui::Role::Tab).map(|n| n.rect()).filter(|r| r.top() < 44.0);
        tabs.min_by(|a, b| a.left().total_cmp(&b.left())).unwrap()
    };
    let first_tab = |h: &Harness<'_>| first(h).left();
    app.borrow_mut().toggle_sidebar();
    let (wide, narrow) = glides(&mut h, "the conversations go", first_tab);
    assert!(narrow < wide - 190.0);
    app.borrow_mut().toggle_sidebar();
    assert_eq!(glides(&mut h, "the conversations come back", first_tab).1, wide);
    // A tab closed: the active one, before it, takes its room.
    app.borrow_mut().ws.tabs.remove(1);
    glides(&mut h, "a tab closes", |h| first(h).right());
}

#[test]
fn a_run_that_ends_folds_into_its_line_without_a_jump() {
    let (mut h, app) = moving([1300.0, 1400.0], |app| app.ws.tabs = vec![sample_tab(true)]);
    let top = |h: &Harness<'_>, text: &str| h.get_all_by_label_contains(text).next().unwrap().rect().top();
    let id = app.borrow().ws.tabs[0].t.approvals()[0].id.clone();
    super::approvals::apply(&mut app.borrow_mut().ws.tabs[0], (id, super::approvals::Answer::Allow));
    h.run_steps(60);
    let open = top(&h, "The notes are in") - top(&h, "Thought");
    for line in [r#"{"type":"tool_execution_end","toolCallId":"c4","toolName":"bash","isError":false}"#, r#"{"type":"agent_settled"}"#] {
        app.borrow_mut().ws.tabs[0].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    }
    h.step();
    let (first, last) = glides(&mut h, "the steps fold", |h| top(h, "The notes are in") - top(h, "Thought once"));
    assert!((first - open).abs() < 40.0, "it starts from how it was: {open} {first}");
    assert!(last < 40.0, "the answer ends right under the run's line: {last}");
}

/// Pictures of what moves, a few frames of each, in target/ui-motion: to look at, not checked.
#[test]
#[ignore = "writes pictures"]
fn moving_frames() {
    let (mut h, app) = moving([1300.0, 800.0], |app| {
        let mut other = ready_tab();
        other.folder = "C:/work/api".into();
        app.ws.tabs = vec![sample_tab(false), other, sample_tab(true)];
    });
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-motion");
    std::fs::create_dir_all(&dir).unwrap();
    let film = |h: &mut Harness<'_>, name: &str| {
        for (k, frames) in [2, 3, 4, 6, 25].into_iter().enumerate() {
            h.run_steps(frames);
            h.render().expect("rendered off screen").save(dir.join(format!("{name}-{k}.png"))).expect("saved");
        }
    };
    run_head(&h).click();
    film(&mut h, "run");
    app.borrow_mut().toggle_sidebar();
    film(&mut h, "sidebar");
    app.borrow_mut().toggle_sidebar();
    h.run_steps(40);
    app.borrow_mut().show_tab(2);
    film(&mut h, "tab");
    let id = app.borrow().ws.tabs[2].t.approvals()[0].id.clone();
    super::approvals::apply(&mut app.borrow_mut().ws.tabs[2], (id, super::approvals::Answer::Deny));
    film(&mut h, "approval");
    app.borrow_mut().ws.tabs.remove(1);
    film(&mut h, "close");
    super::palette::open(&h.ctx);
    film(&mut h, "palette");
    press(&mut h, Modifiers::NONE, Key::Escape);
    app.borrow_mut().settings_open = true;
    film(&mut h, "settings");
    h.get_by_label("Models").click();
    film(&mut h, "page");
    h.get_by_label("Appearance").click();
    h.run_steps(40);
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Pier").click();
    film(&mut h, "list");
    press(&mut h, Modifiers::NONE, Key::Escape);
    film(&mut h, "list-closed");
}

#[test]
fn a_double_click_on_send_does_not_stop_pi() {
    let builder = Harness::builder().with_step_dt(1.0 / 60.0);
    let (mut h, app) = harness_app(
        builder,
        1.0,
        [1000.0, 700.0].into(),
        true,
        |_| {},
        |app| {
            let mut tab = super::preview::working_tab(false);
            tab.input = "and the docs".into();
            app.ws.tabs = vec![tab];
        },
    );
    let said = |app: &Rc<RefCell<PierApp>>| app.borrow().ws.tabs[0].t.entries().len();
    let at = h.get_by_label_contains("Send: Pi reads it").rect().center();
    let click = |h: &mut Harness<'_>| {
        h.hover_at(at);
        h.drag_at(at);
        h.drop_at(at);
        h.run_steps(1);
    };
    click(&mut h);
    assert_eq!(app.borrow().ws.tabs[0].input, "", "sent");
    let once = said(&app);
    // An offline tab says each command it cannot give: a Stop would add two.
    click(&mut h);
    assert_eq!(said(&app), once, "Stop took Send's place under the second click");
    h.run_steps(60);
    click(&mut h);
    assert!(said(&app) > once, "a click meant for Stop stops");
}

#[test]
fn a_narrow_message_box_still_offers_the_mode_and_the_model() {
    for width in [380.0, 560.0, 1000.0] {
        let (h, _) = window([width, 600.0], |app| app.ws.tabs = vec![super::preview::working_tab(false)]);
        assert!(h.query_by_label_contains("Supervised").is_some(), "the mode at {width}");
        assert!(h.query_by_label_contains("deepseek-v4.1-flash").is_some(), "the model at {width}");
    }
}

#[test]
fn a_field_in_a_menu_under_a_small_button_has_room_to_type() {
    let wide = Rc::new(std::cell::Cell::new(0.0));
    let seen = wide.clone();
    let mut h = Harness::builder().with_size([600.0, 300.0]).build_ui(move |ui| {
        if !super::style::fonts_ready(ui) {
            return;
        }
        super::menu::show(ui, egui::Button::new("main"), |ui| {
            super::menu::Item::new("main").chosen(true).show(ui);
            let field = super::menu::field(ui, &mut String::new(), "New branch", super::icons::PLUS, 80);
            seen.set(field.rect.width());
        });
    });
    h.run_steps(3);
    h.get_by_label("main").click();
    h.run_steps(6);
    assert!(wide.get() > 150.0, "{} points: the hint itself is cut", wide.get());
}

#[test]
fn a_theme_is_tried_while_its_list_is_open_and_escape_gives_the_old_one_back() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.settings_open = true);
    let first = app.borrow().settings.look;
    let next = super::style::LOOKS[1].0;
    let open = |h: &mut Harness<'static>| {
        h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Pier").click();
        h.run_steps(4);
        assert!(app.borrow().tried.is_none(), "opened on the current one: nothing to try yet");
        press(h, Modifiers::NONE, Key::ArrowDown);
        h.run_steps(3);
    };
    open(&mut h);
    assert_eq!(app.borrow().worn().look, next, "the window wears the lit one");
    assert_eq!(app.borrow().settings.look, first, "nothing is chosen, so nothing is saved");
    press(&mut h, Modifiers::NONE, Key::Escape);
    h.run_steps(3);
    assert!(app.borrow().tried.is_none() && app.borrow().settings_open, "the old one again, and the settings still there");
    open(&mut h);
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(3);
    assert_eq!(app.borrow().settings.look, next);
    assert!(app.borrow().tried.is_none());
}

#[test]
fn an_approval_shows_every_line_of_its_diff_even_one_that_looks_like_a_header() {
    let (h, _app) = window([1000.0, 700.0], |app| {
        let mut tab = ready_tab();
        // Two patches of one file, as Pier's extension sends for a very big one.
        let diff = "--- q.sql\n+++ q.sql\n@@ -1,2 +1,2 @@\n select 1;\n--- note\n+++ count\n--- q.sql\n+++ q.sql\n@@ -90 +90 @@\n-a\n+b\n";
        let message = serde_json::json!({ "pier": 1, "tool": "edit", "detail": "q.sql", "outside": [], "diff": diff, "risks": [] });
        let ask = serde_json::json!({ "type": "extension_ui_request", "id": "a", "method": "confirm", "title": "Allow edit?", "message": message.to_string() });
        tab.t.apply_event(&parse_line(ask.to_string().as_bytes()).unwrap().unwrap());
        app.ws.tabs = vec![tab];
    });
    assert!(h.query_by_label("--- note").is_some(), "a removed SQL comment");
    assert!(h.query_by_label("+++ count").is_some(), "an added line that starts with ++");
    assert!(h.query_by_label("+++ q.sql").is_none(), "the title names the file");
}

#[test]
fn a_file_named_with_a_line_opens_there_and_ctrl_f_looks_in_it() {
    let folder = std::env::temp_dir().join(format!("pier-file-line-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("notes.md");
    let text: String = (1..=300).map(|n| if n % 100 == 0 { "a hundred\n" } else { "a line\n" }).collect();
    std::fs::write(&file, &text).unwrap();
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![Tab::offline(&folder.to_string_lossy())]);
    super::files_view::request_line(&h.ctx, file, Some(150));
    h.run_steps(40);
    let top = |h: &Harness<'_>| h.get_by_value(&text).rect().top();
    let line = top(&h) + h.get_by_value(&text).rect().height() * 149.5 / 301.0;
    assert!((250.0..500.0).contains(&line), "line 150 is in the middle, not at {line}");
    press(&mut h, Modifiers::COMMAND, Key::F);
    h.event(egui::Event::Text("Hundred".into()));
    h.run_steps(40);
    assert!(h.query_by_label("1 / 3").is_some());
    let first = top(&h);
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(40);
    assert!(h.query_by_label("2 / 3").is_some());
    assert!(top(&h) < first, "down to the next one");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.query_by_label("2 / 3").is_none(), "Escape closes the search");
    assert!(app.borrow().file_shown.is_some(), "not the file with it");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(app.borrow().file_shown.is_none());
    remove(&folder);
}

#[test]
fn a_worktree_being_made_is_followed_whatever_is_in_front() {
    let (tx, rx) = std::sync::mpsc::channel();
    let (mut h, app) = window([1000.0, 700.0], |app| {
        app.ws.tabs = vec![ready_tab()];
        app.open_new_page(Some("C:/work/blog".into()));
        let page = app.new_page.as_mut().unwrap();
        (page.text, page.making) = ("fix the bug".into(), Some(("C:/work/blog".into(), rx)));
    });
    // The settings over the page: the page itself is not drawn.
    let (hidden_tx, hidden_rx) = std::sync::mpsc::channel();
    let (hidden, hidden_app) = window([1000.0, 700.0], |app| {
        app.settings_open = true;
        app.open_new_page(Some("C:/work/blog".into()));
        app.new_page.as_mut().unwrap().making = Some(("C:/work/blog".into(), hidden_rx));
    });
    hidden_tx.send(Err("The disk is full.".into())).unwrap();
    hidden_app.borrow_mut().start_made(&hidden.ctx);
    assert!(hidden_app.borrow().new_page.as_ref().is_some_and(|p| p.making.is_none() && p.problem.is_some()));

    press(&mut h, Modifiers::COMMAND, Key::Num1);
    app.borrow_mut().start_made(&h.ctx);
    assert!(app.borrow().kept_page.as_ref().is_some_and(|p| p.making.is_some()), "waited for, out of sight");
    // An error, as a copy that is there would start a real Pi: it waits on the page with the message.
    tx.send(Err("The disk is full.".into())).unwrap();
    app.borrow_mut().start_made(&h.ctx);
    let app = app.borrow();
    let page = app.kept_page.as_ref().unwrap();
    assert_eq!((page.text.as_str(), page.problem.as_deref()), ("fix the bug", Some("The disk is full.")));
    assert!(page.making.is_none() && app.new_page.is_none());
}

#[test]
fn a_message_kept_for_a_project_removed_goes_to_the_next_one() {
    let blog = std::env::temp_dir().join(format!("pier-next-project-{}", std::process::id()));
    let recent = blog.join("recent.json");
    pier::recent::remember(&recent, &blog, &[]).unwrap();
    let (_h, app) = window([1000.0, 700.0], |app| {
        app.ws = pier::workspace::Workspace::new(vec![], recent);
        app.ws.tabs = vec![ready_tab()];
        let folder = Some("C:/work/copy".into());
        app.kept_page = Some(super::new_page::NewPage { folder, text: "fix the bug".into(), ..Default::default() });
    });
    app.borrow_mut().remove_project(std::path::Path::new("C:/work/copy"));
    let app = app.borrow();
    let page = app.kept_page.as_ref().unwrap();
    assert_eq!((page.text.as_str(), page.folder.as_deref()), ("fix the bug", Some(blog.as_path())));
    std::fs::remove_dir_all(&blog).unwrap();
}

/// A conversation whose last answer is `text`.
pub(super) fn answered(text: &str) -> Tab {
    let mut tab = ready_tab();
    let end =
        serde_json::json!({"type": "message_update", "assistantMessageEvent": {"type": "text_end", "contentIndex": 0, "content": text}});
    for line in [
        r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"text_start","contentIndex":0}}"#,
        &end.to_string(),
    ] {
        tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    }
    tab
}

#[test]
fn a_click_on_a_local_link_opens_it_beside_the_conversation_and_another_link_asks() {
    let links = "[Open the app](http://localhost:5173)\n\n[Read more](https://a.dev/docs)";
    let (mut h, app) = window([1400.0, 800.0], |app| app.ws.tabs = vec![answered(links)]);
    let on = |h: &Harness<'_>, label: &str| h.get_by_label(label).rect().left_center() + egui::vec2(20.0, 0.0);
    let more = on(&h, "Read more");
    click_at(&mut h, more);
    assert!(app.borrow().browsers.pages.is_empty(), "one click does not leave this computer");
    click_with(&mut h, more, egui::PointerButton::Secondary);
    h.get_by_label("Copy address").click();
    h.step();
    let copied =
        h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == "https://a.dev/docs"));
    assert!(copied);
    h.run_steps(3);
    let local = on(&h, "Open the app");
    click_at(&mut h, local);
    let app = app.borrow();
    assert_eq!(app.browsers.pages.len(), 1);
    assert!(app.in_pane(app.browsers.pages[0].id), "beside the conversation");
}

#[test]
fn the_browser_pi_asks_for_waits_for_its_conversation_to_be_in_sight() {
    let mut driving = ready_tab();
    for line in [
        r#"{"type":"agent_start"}"#,
        r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"c1","toolName":"mcp__pier_browser__browser_navigate"}}"#,
    ] {
        driving.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    }
    assert!(super::browser::driving(&driving));
    let (mut h, app) = window([1400.0, 800.0], |app| {
        app.ws.tabs = vec![driving, ready_tab()];
        app.open_new_page(Some("C:/work/api".into()));
    });
    type_in(&mut h, new_box(), "one");
    app.borrow_mut().browser_for_pi();
    type_in(&mut h, new_box(), " two");
    let shown = |app: &Rc<RefCell<PierApp>>| app.borrow().in_pane(app.borrow().browsers.pages[0].id);
    assert_eq!(app.borrow().new_page.as_ref().map(|p| p.text.clone()).as_deref(), Some("one two"), "the page stays");
    press(&mut h, Modifiers::COMMAND, Key::Num2);
    assert!(!shown(&app), "another conversation");
    press(&mut h, Modifiers::COMMAND, Key::Num1);
    assert!(shown(&app), "beside the one that asked");
}

#[test]
fn the_browser_pi_asks_for_takes_no_conversation_out_of_sight() {
    let (_h, app) = window([1800.0, 1000.0], |app| {
        app.ws.tabs = (0..4).map(|_| ready_tab()).collect();
        let ids: Vec<u64> = app.ws.tabs.iter().map(|t| t.id).collect();
        app.panes = Some(super::panes::Preset::Four.build(&ids));
        let page = app.browsers.open("");
        app.browser_due = Some((ids[0], page));
    });
    let app = app.borrow();
    assert!(app.browser_due.is_none());
    assert!(app.ws.tabs.iter().all(|t| app.in_pane(t.id)), "four conversations are the most that fit");
}

#[test]
fn ctrl_l_goes_to_the_browsers_address() {
    let (mut h, app) = window([1400.0, 800.0], |app| {
        app.ws.tabs = vec![ready_tab()];
        let page = app.browsers.open("localhost:5173");
        app.show_browser(page);
    });
    let page = app.borrow().browsers.pages[0].id;
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    type_in(&mut h, editor, "words");
    super::palette::open(&h.ctx);
    h.run_steps(3);
    let search = h.ctx.memory(|m| m.focused());
    press(&mut h, Modifiers::COMMAND, Key::L);
    assert_eq!(h.ctx.memory(|m| m.focused()), search, "the search keeps the keyboard");
    press(&mut h, Modifiers::NONE, Key::Escape);
    press(&mut h, Modifiers::COMMAND, Key::L);
    assert_eq!(h.ctx.memory(|m| m.focused()), Some(super::browser::address_id(page)));
}

#[test]
fn a_page_is_named_in_the_message_and_the_words_go_on_after_it() {
    // Room for one pane only: the browser, then the message box in its place.
    let (mut h, app) = window([700.0, 800.0], |app| {
        app.ws.tabs = vec![ready_tab()];
        app.ws.tabs[0].input = "Two things.".into();
        let page = app.browsers.open("localhost:5173/about");
        app.show_browser(page);
    });
    h.get_by_label("Add this page to the message").click();
    h.run_steps(3);
    h.event(egui::Event::Text("the title is too low".into()));
    h.run_steps(2);
    let said = app.borrow().ws.tabs[0].input.clone();
    let words = said.strip_prefix("Two things.\nOn http://localhost:5173/about (").expect(&said);
    assert!(words.ends_with("): the title is too low"), "{said}");
}

#[test]
fn escape_in_a_menu_leaves_the_file_open() {
    let file = std::env::temp_dir().join(format!("pier-menu-escape-{}.txt", std::process::id()));
    std::fs::write(&file, "some words").unwrap();
    let (mut h, app) = window([1200.0, 800.0], |app| {
        app.ws.tabs = vec![ready_tab()];
        app.files.push(super::files_view::FilePage::open(file.clone(), std::env::temp_dir(), None));
        app.show_file(0);
    });
    let project = h.get_all_by_role(egui::Role::DisclosureTriangle).next().unwrap().rect().center();
    h.hover_at(project);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: project, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
    assert!(egui::Popup::is_any_open(&h.ctx));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert!(app.borrow().file_shown.is_some(), "the menu closes, not the file");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(app.borrow().file_shown.is_none());
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn keys_do_nothing_under_what_covers_the_window() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![sample_tab(true), ready_tab()]);
    std::thread::sleep(pier::session::transcript::ARM_DELAY); // the request can be answered
    let palette = |_: &mut PierApp, ctx: &egui::Context| super::palette::open(ctx);
    let question = |app: &mut PierApp, _: &egui::Context| app.history.deleting = Some(("C:/not/there.jsonl".into(), "Old talk".into()));
    let picture = |_: &mut PierApp, ctx: &egui::Context| {
        let image = pier::attach::Image::from_rgba(1, 1, &[255; 4]).unwrap();
        super::viewer::open(ctx, &image.content.data, "");
    };
    type Cover = fn(&mut PierApp, &egui::Context);
    let covers: [(&str, Cover); 3] = [("search", palette), ("question", question), ("picture", picture)];
    for (name, cover) in covers {
        for active in [0, 1] {
            app.borrow_mut().ws.active = active;
            cover(&mut app.borrow_mut(), &h.ctx);
            h.run_steps(3);
            assert!(super::style::covered(&h.ctx), "{name}");
            for (held, key) in
                [(Modifiers::ALT, Key::Y), (Modifiers::COMMAND, Key::W), (Modifiers::COMMAND, Key::T), (Modifiers::COMMAND, Key::F)]
            {
                press(&mut h, held, key);
            }
            let under = app.borrow().ws.tabs[active].id;
            assert!(app.borrow().ws.tabs.len() == 2 && app.borrow().new_page.is_none(), "{name}");
            assert_eq!(app.borrow().ws.tabs[0].t.approvals().len(), 1, "{name}: nothing is allowed out of sight");
            assert!(!super::search::get(&h.ctx, under).open, "{name}: what is typed goes on where it was");
            for _ in 0..6 {
                press(&mut h, Modifiers::NONE, Key::Tab);
                let on = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).map(|r| r.layer_id.order);
                assert!(on.is_none_or(|order| order == egui::Order::Foreground), "{name}: Tab stays on it");
            }
            press(&mut h, Modifiers::COMMAND, Key::K);
            assert!(!super::palette::is_open(&h.ctx), "{name}: Ctrl+K closes the search, or opens nothing over the rest");
            if name != "search" {
                press(&mut h, Modifiers::NONE, Key::Escape);
            }
            assert!(!super::style::covered(&h.ctx), "{name}");
        }
    }
    app.borrow_mut().ws.active = 0;
    press(&mut h, Modifiers::ALT, Key::Y);
    assert!(app.borrow().ws.tabs[0].t.approvals().is_empty());
}

#[test]
fn escape_in_a_menu_keeps_the_note_being_written() {
    let (mut h, _app) = window([1200.0, 800.0], |app| {
        app.ws.tabs = vec![sample_tab(false)];
        app.review = Some(app.ws.tabs[0].id);
    });
    let line = h.get_all_by_role(egui::Role::Button).find(|n| format!("{n:?}").contains("Line ")).unwrap().rect().center();
    click_at(&mut h, line);
    h.event(egui::Event::Text("why this one".into()));
    h.run_steps(2);
    assert!(h.query_by_label("Add to my message").is_some());
    let project = h.get_all_by_role(egui::Role::DisclosureTriangle).next().unwrap().rect().center();
    h.hover_at(project);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: project, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
    assert!(egui::Popup::is_any_open(&h.ctx));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert!(h.query_by_label("Add to my message").is_some(), "the menu closes, the note stays");
}

#[test]
fn tab_goes_only_to_what_the_keyboard_can_use() {
    let (mut h, _app) = window([1400.0, 900.0], |app| {
        app.ws.tabs = vec![ready_tab(), ready_tab()];
        app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, app.ws.tabs[1].id]));
    });
    let screen = h.ctx.content_rect();
    for _ in 0..80 {
        press(&mut h, Modifiers::NONE, Key::Tab);
        let on = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).map(|r| r.rect).unwrap();
        let strip = on.width() >= screen.width() - 40.0;
        let edge = !screen.shrink(10.5).intersects(on);
        assert!(!strip && !edge, "neither the strip that moves the window nor its edges: {on:?}");
    }
}

#[test]
fn the_search_left_with_nothing_chosen_gives_the_keyboard_back() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![ready_tab()]);
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    type_in(&mut h, editor, "one");
    for (modifiers, leave) in [(Modifiers::NONE, Key::Escape), (Modifiers::COMMAND, Key::K)] {
        press(&mut h, Modifiers::COMMAND, Key::K);
        assert_ne!(h.ctx.memory(|m| m.focused()), Some(editor));
        press(&mut h, modifiers, leave);
        h.event(egui::Event::Text(" more".into()));
        h.run_steps(2);
    }
    assert_eq!(app.borrow().ws.tabs[0].input, "one more more");
}

#[test]
fn the_button_after_an_add_ons_field_ends_at_the_edge_and_is_the_next_tab() {
    let (mut h, _app) = window([1200.0, 700.0], |_| {});
    super::settings_page::open_at(&h.ctx, "packages");
    h.run_steps(5);
    let hint = "npm:@scope/name, git:github.com/user/repo or a folder";
    let field = h.get_by(|n| n.placeholder().is_some_and(|p| p == hint));
    field.focus();
    h.run_steps(2);
    h.event(egui::Event::Text("npm:x".into()));
    h.run_steps(2);
    let button = h.get_by_role_and_label(egui::accesskit::Role::Button, "Install").rect();
    let edge = h.get_by_label_contains("Everywhere").rect().right();
    assert!((button.right() - edge).abs() < 1.0, "{button:?} against {edge}");
    press(&mut h, Modifiers::NONE, Key::Tab);
    assert!(h.get_by_role_and_label(egui::accesskit::Role::Button, "Install").is_focused());
}

/// It once took the room left under it in the window, often none: three lines at a time.
#[test]
fn an_opened_edit_shows_its_whole_diff() {
    let (mut h, _app) = window([1000.0, 700.0], |app| {
        let mut tab = super::preview::long_tab(5);
        for line in [r#"{"type":"agent_start"}"#, r#"{"type":"message_start","message":{"role":"user","content":"Edit it"}}"#] {
            tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
        }
        let lines: String = (1..=15).map(|i| format!("+line {i}\n")).collect();
        super::preview::edited(&mut tab, 0, "a.txt", &format!("@@ -0,0 +1,15 @@\n{lines}"));
        app.ws.tabs = vec![tab];
    });
    h.query_all_by_label_contains("Edited").last().unwrap().click();
    h.run_steps(60);
    h.get_by_label("+line 15");
}

/// What shows of Pi's answer that starts with "Midnight".
fn answer(h: &Harness<'_>) -> String {
    h.query_all_by_label_contains("Midnight")
        .filter_map(|n| n.accesskit_node().label().or(n.value()))
        .find(|s| s.starts_with("Midnight"))
        .unwrap_or_default()
}

fn stream(app: &Rc<RefCell<PierApp>>, event: &str) {
    let line = format!(r#"{{"type":"message_update","assistantMessageEvent":{event}}}"#);
    app.borrow_mut().ws.tabs[0].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
}

const PACKET: &str = "Midnight was the cause: the feed used the local time, and the test expected another one.";

#[test]
fn an_answer_flows_in_word_by_word() {
    let (mut h, app) = moving([1000.0, 700.0], |app| app.ws.tabs = vec![super::preview::working_tab(false)]);
    stream(&app, r#"{"type":"text_start","contentIndex":0}"#);
    stream(&app, &format!(r#"{{"type":"text_delta","contentIndex":0,"delta":"{PACKET}"}}"#));
    let mut seen = Vec::new();
    // `SHOW` at 120 frames a second.
    for _ in 0..26 {
        h.step();
        seen.push(answer(&h));
    }
    assert_eq!(seen[25], PACKET, "all there in a fifth of a second");
    for (a, b) in seen.iter().zip(&seen[1..]) {
        assert!(b.starts_with(a.trim_end()), "{a:?} then {b:?}");
        assert!(b.len() <= a.len() + 16, "a word or two at a time: {a:?} then {b:?}");
        let whole = b.trim_end();
        assert!(whole.is_empty() || whole == PACKET || PACKET[whole.len()..].starts_with(' '), "no half word: {b:?}");
    }
    seen.dedup();
    assert!(seen.len() > 8, "in many steps: {seen:?}");
    // Come back to a conversation Pi went on with: its text is there.
    app.borrow_mut().settings_open = true;
    h.run_steps(30);
    stream(&app, r#"{"type":"text_delta","contentIndex":0,"delta":" And this came while away."}"#);
    app.borrow_mut().settings_open = false;
    h.run_steps(2);
    assert!(answer(&h).ends_with("while away."), "{:?}", answer(&h));
}

/// It cut at the last space of what was due: a word already read went away with the next packet, and a text without spaces
/// (Chinese, a long address) stayed hidden for as long as Pi wrote.
#[test]
fn what_shows_of_an_answer_never_goes_away() {
    let (mut h, app) = moving([1000.0, 700.0], |app| app.ws.tabs = vec![super::preview::working_tab(false)]);
    stream(&app, r#"{"type":"text_start","contentIndex":0}"#);
    let mut send = |text: &str, frames: usize| {
        stream(&app, &format!(r#"{{"type":"text_delta","contentIndex":0,"delta":"{text}"}}"#));
        let mut shown = Vec::new();
        for _ in 0..frames {
            h.step();
            shown.push(answer(&h));
        }
        shown
    };
    let rest = send("Midnight was the cau", 40).pop().unwrap();
    assert_eq!(rest, "Midnight was the cau");
    let after = send("se of it", 40);
    assert!(after.iter().all(|s| s.starts_with(&rest)), "{after:?}");
    assert_eq!(after[39], "Midnight was the cause of it");
    let mut sent = after[39].clone() + " ";
    send(" ", 1);
    for _ in 0..60 {
        let shown = send("abcdé", 4).pop().unwrap();
        // A fifth of a second at this pace: 6 packets, and the longest word waited for.
        assert!(sent.len() <= shown.len() + 6 * 6 + 40, "{} shown of {}", shown.len(), sent.len());
        sent += "abcdé";
    }
}

#[test]
fn an_answer_is_there_at_once_without_animations() {
    let (mut h, app) = window([1000.0, 700.0], |app| app.ws.tabs = vec![super::preview::working_tab(false)]);
    stream(&app, r#"{"type":"text_start","contentIndex":0}"#);
    stream(&app, &format!(r#"{{"type":"text_delta","contentIndex":0,"delta":"{PACKET}"}}"#));
    h.step();
    assert_eq!(answer(&h), PACKET);
}

/// Pi's answer that starts with `text`, being written.
fn writing(size: [f32; 2], text: &str) -> (Harness<'static>, Rc<RefCell<PierApp>>) {
    let (mut h, app) = moving(size, |app| app.ws.tabs = vec![super::preview::working_tab(false)]);
    stream(&app, r#"{"type":"text_start","contentIndex":0}"#);
    write_more(&app, text);
    h.run_steps(60);
    (h, app)
}

fn write_more(app: &Rc<RefCell<PierApp>>, text: &str) {
    stream(app, &serde_json::json!({"type": "text_delta", "contentIndex": 0, "delta": text}).to_string());
}

/// An answer of 300 lines, being written.
fn long_answer() -> (Harness<'static>, Rc<RefCell<PierApp>>) {
    let lines: String = (0..300).map(|n| format!("- line {n} of it, {}\n", "some words ".repeat(n % 12))).collect();
    writing([1000.0, 700.0], &lines)
}

/// Each notch of the wheel up moves what is in sight by as much, whatever was not drawn on the way.
fn moves_with_the_wheel(h: &mut Harness<'_>, what: &str) {
    for _ in 0..12 {
        let before = lines_drawn(h);
        turn(h, 60.0);
        h.run_steps(40);
        let after = lines_drawn(h);
        let (n, y) = before.iter().find(|(n, _)| after.contains_key(n)).expect("a line still in sight");
        assert!((after[n] - y - 60.0).abs() < 0.6, "{what}: line {n} from {y} to {}", after[n]);
    }
}

/// Pressed at `from`, let go at `to`.
fn drag(h: &mut Harness<'_>, button: egui::PointerButton, from: egui::Pos2, to: egui::Pos2) {
    let press = |pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
    for event in [egui::Event::PointerMoved(from), press(from, true), egui::Event::PointerMoved(to), press(to, false)] {
        h.event(event);
        h.run_steps(2);
    }
}

fn copy(h: &mut Harness<'_>) -> Option<String> {
    h.event(egui::Event::Copy);
    h.step();
    h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

/// The top of each line of `long_answer` drawn, by its number.
fn lines_drawn(h: &Harness<'_>) -> std::collections::BTreeMap<usize, f32> {
    let number = |s: String| s.strip_prefix("line ")?.split(' ').next()?.parse().ok();
    h.query_all_by_label_contains(" of it,")
        .filter_map(|n| Some((number(n.accesskit_node().label().or(n.value())?)?, n.rect().top())))
        .collect()
}

/// Every block of an answer was laid out at every frame, those out of sight too: 300 lines being written cost more than
/// a frame at 240 Hz.
#[test]
fn only_what_is_in_sight_of_a_long_answer_is_drawn() {
    let (mut h, app) = long_answer();
    let end = lines_drawn(&h);
    assert!(end.contains_key(&299) && end.len() < 60, "{end:?}");
    wheel(&mut h, 900.0);
    let before = lines_drawn(&h);
    assert!(!before.contains_key(&299) && before.len() > 5, "{before:?}");
    // Pi goes on writing, below: nothing of what is being read moves.
    write_more(&app, "- line 300 of it, \n- line 301 of it, and more\n");
    h.run_steps(60);
    assert_eq!(lines_drawn(&h), before);
    // Back down by as much, and to its end: what was not drawn meanwhile kept its place.
    wheel(&mut h, -900.0);
    let back = lines_drawn(&h);
    assert!((back[&295] - end[&295]).abs() < 1.0, "{back:?} for {end:?}");
    wheel(&mut h, -900.0);
    assert!(lines_drawn(&h).contains_key(&301));
}

#[test]
fn text_selected_in_a_long_answer_stays_so_while_pi_writes_under_it() {
    let (mut h, app) = long_answer();
    let from = *lines_drawn(&h).iter().find(|(_, top)| **top > 250.0).unwrap().0;
    let at = |h: &Harness<'_>, n: usize| egui::pos2(400.0, lines_drawn(h)[&n] + 6.0);
    let (a, b) = (at(&h, from), at(&h, from + 4));
    drag(&mut h, egui::PointerButton::Primary, a, b);
    let text = copy(&mut h).expect("something is selected");
    assert!(text.contains(&format!("line {} of it", from + 2)), "{text}");
    let first = *lines_drawn(&h).keys().next().unwrap();
    for n in 0..3 {
        write_more(&app, &format!("- line {} of it, \n", 300 + n));
        for _ in 0..40 {
            h.step();
            assert!(lines_drawn(&h).len() < 60, "what is written draws nothing again above");
        }
    }
    assert!(*lines_drawn(&h).keys().next().unwrap() > first, "lines above went out of sight");
    assert_eq!(copy(&mut h).as_deref(), Some(&*text));
}

/// The heights kept are those of the text as it was drawn: at another width or in other fonts they are measured again.
#[test]
fn a_long_answer_scrolls_as_the_wheel_does_after_the_window_or_the_fonts_change() {
    let code = "let a = 1;\n".repeat(5);
    let text: String =
        (0..60).map(|n| format!("line {n} of it, {}\n\n```rust\n{code}```\n\n", "some words ".repeat(20 + n % 10))).collect();
    let (mut h, app) = writing([1400.0, 600.0], &text);
    moves_with_the_wheel(&mut h, "as it came");
    h.set_size(egui::vec2(1000.0, 600.0));
    h.run_steps(30);
    moves_with_the_wheel(&mut h, "narrower");
    wheel(&mut h, -9000.0);
    let mut fonts = super::style::fonts(&app.borrow().settings);
    for code in ["code", "Hack"] {
        if let Some(font) = fonts.font_data.get_mut(code) {
            std::sync::Arc::make_mut(font).tweak.scale = 1.4;
        }
    }
    super::style::set_fonts(&h.ctx, fonts);
    h.run_steps(30);
    moves_with_the_wheel(&mut h, "another code font");
}

/// Once in sight, the end stays where it is: neither guessed heights nor a gap counted twice move it a frame later.
#[test]
fn the_end_of_a_long_answer_comes_in_sight_at_its_place() {
    let (mut h, app) = writing([1000.0, 700.0], &"- a line\n".repeat(60));
    super::motion::still(true);
    let end = |h: &Harness<'_>| h.query_by_label_contains("The end").map(|n| n.rect().top()).filter(|y| *y < 700.0);
    let film = |h: &mut Harness<'_>| -> Vec<f32> {
        (0..40)
            .filter_map(|_| {
                h.step();
                end(h)
            })
            .collect()
    };
    let tall = "| a | b |\n|---|---|\n| some words | more of them |\n\n```\nlet a = 1;\n```\n\n# Title\n\n".repeat(20);
    write_more(&app, &format!("\n{tall}The end\n"));
    let came = film(&mut h);
    assert!(came.len() > 30 && came.iter().all(|y| (y - came[0]).abs() < 0.6), "{came:?}");
    wheel(&mut h, 900.0);
    assert_eq!(end(&h), None);
    turn(&mut h, -5000.0);
    let back = film(&mut h);
    assert!(back.len() > 30 && back.iter().all(|y| (y - came[0]).abs() < 0.6), "{back:?} for {}", came[0]);
}

#[test]
fn a_menu_and_cells_selected_in_an_answer_outlive_the_lines_written_under_them() {
    let text = format!("{}\n[the link](https://example.com)\n\n| a | b |\n|---|---|\n| one | two |\n", "- a line\n".repeat(60));
    let (mut h, app) = writing([1000.0, 700.0], &text);
    let at = |h: &Harness<'_>, label: &str| h.get_by_label(label).rect().left_center() + egui::vec2(12.0, 0.0);
    let (one, two) = (at(&h, "one"), at(&h, "two") + egui::vec2(20.0, 0.0));
    drag(&mut h, egui::PointerButton::Primary, one, two);
    let cells = copy(&mut h).expect("cells are selected");
    write_more(&app, &"\n- a line".repeat(40));
    h.run_steps(60);
    assert_eq!(copy(&mut h).as_ref(), Some(&cells));

    let (mut h, app) = writing([1000.0, 700.0], &text);
    let link = at(&h, "the link");
    drag(&mut h, egui::PointerButton::Secondary, link, link);
    h.get_by_label("Copy address");
    write_more(&app, &"\n- a line".repeat(40));
    h.run_steps(60);
    h.get_by_label("Copy address");
}

/// The words drawn over other words in the last frame.
fn overlaps(h: &Harness<'_>) -> Vec<String> {
    fn words(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| words(s, clip, out)),
            // A window over the page hides what is under it (a button over words does not: that is what is looked for).
            egui::Shape::Rect(r) if r.fill.a() == 255 && r.rect.height() > 200.0 => {
                out.retain(|(_, at)| !r.rect.intersect(clip).intersects(*at));
            }
            egui::Shape::Text(t) if t.opacity_factor > 0.0 && !t.galley.text().trim().is_empty() => {
                for row in &t.galley.rows {
                    // What shows of it: a title too long fades out.
                    let mut rect = egui::Rect::NOTHING;
                    row.visuals.mesh.vertices.iter().filter(|v| v.color.a() > 40).for_each(|v| rect.extend_with(v.pos));
                    let rect = rect.translate(row.pos.to_vec2() + t.pos.to_vec2()).intersect(clip);
                    let said: String = row.glyphs.iter().map(|g| g.chr).collect();
                    if rect.is_positive() && !said.trim().is_empty() {
                        out.push((said, rect));
                    }
                }
            }
            _ => {}
        }
    }
    let mut all = Vec::new();
    h.output().shapes.iter().for_each(|s| words(&s.shape, s.clip_rect, &mut all));
    let mut found = Vec::new();
    for (i, (a, at)) in all.iter().enumerate() {
        for (b, by) in &all[i + 1..] {
            let both = at.intersect(*by);
            if both.width() > 3.0 && both.height() > 6.0 && (a, at) != (b, by) {
                found.push(format!("{:?} over {:?} at {both:?}", b.trim(), a.trim()));
            }
        }
    }
    found
}

#[test]
fn words_are_never_drawn_over_others_in_a_narrow_window() {
    use super::files_view::FilePage;
    let folder = std::env::temp_dir().join(format!("pier-narrow-words-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("docs/a folder with a long name")).unwrap();
    let write = |name: &str| {
        let path = folder.join(name);
        std::fs::write(&path, "# Title\n\nsome words\n").unwrap();
        path
    };
    let text = write("hello2.txt");
    let notes = write("docs/a folder with a long name/notes of the last release, kept for later.md");
    type Setup = Box<dyn FnOnce(&mut PierApp)>;
    let file = |path: &std::path::Path| -> Setup {
        let (path, folder) = (path.to_owned(), folder.clone());
        Box::new(move |app| {
            app.ws.tabs = vec![Tab::offline(&folder.to_string_lossy())];
            app.files = vec![FilePage::open(path, folder, None)];
            app.show_file(0);
        })
    };
    pier::diag::memory_only();
    pier::diag::error(
        pier::diag::Source::Pier,
        "Git, Merge in C:/Users/someone/AppData/Local/pier/worktrees/shop/add-a-cart: files in the way",
    );
    let talks = || vec![super::preview::working_tab(true), sample_tab(true), sample_tab(false)];
    let mut screens: Vec<(String, Setup)> = vec![
        ("file".into(), file(&text)),
        ("Markdown file".into(), file(&notes)),
        ("conversation".into(), Box::new(move |app| app.ws.tabs = talks())),
        ("approval".into(), Box::new(|app| app.ws.tabs = vec![sample_tab(true)])),
        ("agents".into(), Box::new(|app| app.ws.tabs = vec![super::preview::agents_tab()])),
        ("failed".into(), Box::new(|app| app.ws.tabs = vec![super::preview::failed_tab()])),
        (
            "changes".into(),
            Box::new(|app| {
                app.ws.tabs = vec![sample_tab(false)];
                app.review = Some(app.ws.tabs[0].id);
            }),
        ),
        (
            "new page".into(),
            Box::new(|app| {
                app.ws.recent.push("C:/work/a-project-with-a-rather-long-name".into());
                app.open_new_page(None);
            }),
        ),
        (
            "two panes".into(),
            Box::new(|app| {
                app.ws.tabs = vec![sample_tab(false), super::preview::working_tab(false)];
                app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, app.ws.tabs[1].id]));
            }),
        ),
        (
            "two models compared".into(),
            Box::new(|app| {
                app.ws.tabs = vec![sample_tab(false), super::preview::working_tab(false)];
                let ids = [app.ws.tabs[0].id, app.ws.tabs[1].id];
                app.compared.push(super::compare::Pair { ids, copies: false });
            }),
        ),
        (
            "new page, two models".into(),
            Box::new(|app| {
                app.new_page = Some(super::new_page::NewPage {
                    folder: Some("C:/work/a-project-with-a-rather-long-name".into()),
                    model: Some("openrouter/deepseek/deepseek-v4.1-flash".into()),
                    against: Some((Some("anthropic/claude-haiku-5-5".into()), Some("xhigh".into()))),
                    ..Default::default()
                });
            }),
        ),
        (
            "browser".into(),
            Box::new(|app| {
                app.ws.tabs = vec![sample_tab(false)];
                let id = app.browsers.open("localhost:5173");
                app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, id]));
            }),
        ),
    ];
    screens.push((
        "a check that failed".into(),
        Box::new(|app| {
            let mut tab = sample_tab(false);
            let command = "npm run a-long-name-for-a-script -- --with --many --options".into();
            let took = std::time::Duration::from_secs(72);
            let report = pier::workspace::check::Report { command, passed: Ok(false), said: "1 failing".into(), took };
            tab.check = pier::workspace::check::Check::at(None, Some(report));
            app.ws.tabs = vec![tab];
        }),
    ));
    for (key, ..) in super::settings_page::PAGES {
        let setup: Setup = Box::new(|app| {
            app.settings_open = true;
            app.schedule.tasks = super::schedule_view::samples();
        });
        screens.push((format!("settings {key}"), setup));
    }
    screens.push(("a project".into(), Box::new(|app| app.settings_open = true)));
    screens.push(("palette".into(), Box::new(|app| app.ws.tabs = vec![sample_tab(false)])));
    let mut found = Vec::new();
    for (name, setup) in screens {
        let (mut h, _app) = window([1200.0, 900.0], setup);
        if let Some(key) = name.strip_prefix("settings ") {
            let key = super::settings_page::PAGES.iter().find(|p| p.0 == key).unwrap().0;
            h.ctx.data_mut(|d| d.insert_temp(super::settings_page::page_id(), key));
        }
        if name == "a project" {
            super::projects_page::edit(&h.ctx, &folder);
            h.ctx.data_mut(|d| d.insert_temp(super::settings_page::page_id(), "projects"));
        } else if name == "palette" {
            super::palette::open(&h.ctx);
        }
        // The smallest window is 640 points wide, 427 with the text at 150 %.
        for width in [1200.0, 1000.0, 820.0, 700.0, 580.0, 480.0, 427.0] {
            h.set_size(egui::vec2(width, 900.0));
            h.run_steps(4);
            found.extend(overlaps(&h).into_iter().map(|o| format!("{name}, {width}: {o}")));
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// Half typed, a command could do harm: it is the project's once saved.
#[test]
fn a_projects_check_is_kept_when_saved_and_not_before() {
    let folder = std::env::temp_dir().join(format!("pier-check-row-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("go.mod"), "").unwrap();
    let recent = folder.clone();
    let (mut h, app) = window([1200.0, 1100.0], move |app| {
        app.settings_open = true;
        app.ws.recent = vec![recent];
    });
    super::projects_page::edit(&h.ctx, &folder);
    h.ctx.data_mut(|d| d.insert_temp(super::settings_page::page_id(), "projects"));
    h.run_steps(4);
    let kept = || app.borrow().history.projects.as_ref()?.look(&folder)?.check.clone();
    let field = h.get_by(|n| n.placeholder().is_some_and(|p| p == "For example go test ./..."));
    field.focus();
    field.type_text("go vet ");
    h.run_steps(4);
    assert_eq!(kept(), None);
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(kept().as_deref(), Some("go vet"));
    let _ = std::fs::remove_dir_all(&folder);
}

/// Two conversations side by side, each with its + menu: the list of windows shows in the one it was asked in.
#[test]
fn the_windows_to_film_are_listed_in_either_of_two_panes() {
    for pane in 0..2 {
        let (mut h, _app) = window([1400.0, 820.0], |app| {
            app.ws.tabs = vec![sample_tab(false), sample_tab(false)];
            app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, app.ws.tabs[1].id]));
        });
        h.get_all_by_label("Add to the message").nth(pane).unwrap().click();
        h.run_steps(4);
        h.get_by_label_contains("Film a window…").click();
        h.run_steps(4);
        assert!(h.query_by_label_contains("Untitled - Paint").is_some(), "pane {pane}");
    }
}

/// A film's six pictures take several rows: read from the first one down, their times go up.
#[test]
fn a_sent_films_pictures_read_in_order_whatever_the_rows() {
    let times = [0.0, 1.47, 2.18, 3.33, 3.35, 5.0];
    for width in [600.0, 900.0, 1400.0] {
        let (mut h, _app) = window([width, 1100.0], |app| {
            let images = times.map(|at| {
                pier::attach::Image::from_film(8, 8, &[at as u8 * 20; 192], pier::film::Moment { title: "Snake".into(), at }).unwrap()
            });
            let text = format!("@src/main.rs @docs/ \n\nWhy? \n\n{}", pier::film::said(&images).unwrap());
            let mut content = vec![serde_json::json!({"type": "text", "text": text})];
            content.extend(images.map(|i| serde_json::json!({"type": "image", "data": i.content.data, "mimeType": "image/jpeg"})));
            let line = serde_json::json!({"type": "message_start", "message": {"role": "user", "content": content}}).to_string();
            let mut tab = sample_tab(false);
            tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
            app.ws.tabs = vec![tab];
        });
        h.run_steps(6);
        assert!(h.query_by_label_contains("from a film of the window").is_none(), "that line is for Pi");
        let at = times.map(|at| h.get_by_label(&format!("{at:.2} s")).rect().min);
        assert!(at.windows(2).all(|w| w[1].y > w[0].y + 1.0 || (w[1].y - w[0].y).abs() < 1.0 && w[1].x > w[0].x), "{width}: {at:?}");
    }
}

#[test]
fn what_broke_it_can_be_undone_or_given_to_pi_once() {
    use pier::find::{End, How, Progress, Search};
    let (mut h, app) = window([1200.0, 700.0], |app| {
        let points = [("a".to_owned(), "Add a login page".to_owned()), ("b".to_owned(), "Change the colours".to_owned())];
        let mut tab = ready_tab().with_points(&points);
        tab.input = "Hello.".into();
        let end = End::Broken { at: 0, files: vec![("login.js".into(), 3, 1)], said: "1 failing".into(), missing: vec![] };
        let how = How { command: "npm test".into(), look: false };
        tab.finding = Some(Search::at(how, points.into(), Progress { end: Some(end), ..Default::default() }).0);
        app.ws.tabs = vec![tab];
    });
    h.get_by_role_and_label(egui::accesskit::Role::Tab, "Restore").click();
    h.run_steps(4);
    assert!(h.query_by_label("Cancel").is_none());
    h.get_by_label("Go back…").click();
    h.run_steps(10);
    assert!(h.query_by_label("Cancel").is_some(), "the question before going back");
    for _ in 0..2 {
        h.get_by_label("Ask Pi to fix it").click();
        h.run_steps(4);
    }
    let said = app.borrow().ws.tabs[0].input.clone();
    assert!(said.starts_with("Hello.\n\n`npm test` worked before my message “Add a login page”"), "{said}");
    assert_eq!(said.matches("login.js").count(), 1, "{said}");
}

/// Steps until `done`, for what another thread reads.
#[track_caller]
fn wait(h: &mut Harness<'_>, done: impl Fn(&mut Harness<'_>) -> bool) {
    // By the clock: with every test at once, git takes seconds.
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 40 {
        h.run_steps(2);
        if done(h) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("it never came");
}

#[test]
fn a_document_opens_is_copied_from_and_follows_its_file() {
    let dir = std::env::temp_dir().join(format!("pier-document-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let make = |text: &str, to: &str| {
        std::fs::write(dir.join("from.md"), text).unwrap();
        pier::document::make(&dir.join("from.md"), &dir.join(to)).unwrap();
    };
    make("|Tea|Price|Sum|\n|-|-|-|\n|Mint|3|=B2*2|\n|Black|4|=B3*2|", "teas.xlsx");
    make("# Teas\n\nMint first.", "teas.docx");
    std::fs::write(dir.join("broken.pptx"), "no").unwrap();
    let open = |file: &str| {
        let page = super::files_view::FilePage::open(dir.join(file), dir.clone(), None);
        window([1200.0, 800.0], |app| {
            app.ws.tabs = vec![ready_tab()];
            app.files.push(page);
            app.show_file(0);
        })
    };
    let (mut h, _app) = open("teas.xlsx");
    wait(&mut h, |h| h.query_by_label_contains("Click a cell").is_some());
    let hint = h.get_by_label_contains("Click a cell").rect();
    // Under the letters and the first row, after the numbers.
    let mint = hint.left_bottom() + egui::vec2(60.0, 57.0);
    drag(&mut h, egui::PointerButton::Primary, mint, mint + egui::vec2(180.0, 22.0));
    assert_eq!(copy(&mut h).as_deref(), Some("Mint\t3\t6\nBlack\t4\t8"));
    // What is typed goes where the drag began, as in Excel.
    h.get_by_label("Mint");
    press(&mut h, Modifiers::NONE, Key::ArrowRight);
    press(&mut h, Modifiers::NONE, Key::ArrowRight);
    assert_eq!(copy(&mut h).as_deref(), Some("6"));
    press(&mut h, Modifiers::SHIFT, Key::ArrowLeft);
    assert_eq!(copy(&mut h).as_deref(), Some("3\t6"));
    // Pi makes it again: the new one takes its place by itself, the cells stay selected.
    make("|Tea|Price|Sum|\n|-|-|-|\n|Mint|5|=B2*2|", "teas.xlsx");
    wait(&mut h, |h| copy(h).as_deref() == Some("5\t10"));

    let (mut h, _app) = open("teas.docx");
    // Its page is WebView2's, in a window of its own that is not made here.
    wait(&mut h, |h| h.query_by_label("Save").is_some());
    h.get_by_label("Copy all the text").click();
    wait(&mut h, |h| h.query_by_label("Copied").is_some());
    let (mut h, _app) = open("broken.pptx");
    wait(&mut h, |h| h.query_by_label_contains("The file is damaged").is_some() || h.query_by_label_contains("of before 2007").is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A click Pi asks for in its browser, on `sites`.
pub(super) fn asked_on(tab: &mut Tab, id: &str, sites: &[&str]) {
    // SAFETY: Windows guards the environment itself. The user's own list is not for tests.
    unsafe { std::env::set_var("PIER_SITES", std::env::temp_dir().join("pier-no-sites.json")) };
    let message = serde_json::json!({ "pier": 1, "tool": "mcp__pier_browser__browser_click", "detail": "Add to cart (e12)", "outside": [], "risks": [], "sites": sites });
    let ask = serde_json::json!({ "type": "extension_ui_request", "id": id, "method": "confirm", "title": "Allow?", "message": message.to_string() });
    tab.t.apply_event(&parse_line(ask.to_string().as_bytes()).unwrap().unwrap());
}

#[test]
fn a_site_allowed_in_a_conversation_lets_the_next_gestures_pass() {
    let mut tab = ready_tab();
    asked_on(&mut tab, "a", &["shop.example"]);
    asked_on(&mut tab, "b", &["shop.example"]);
    asked_on(&mut tab, "c", &["shop.example", "bank.example"]);
    let (mut h, app) = window([1200.0, 800.0], |app| app.ws.tabs = vec![tab]);
    std::thread::sleep(std::time::Duration::from_millis(700)); // the buttons take no click at once
    h.run_steps(4);
    h.get_by_label("Allow site").click();
    h.run_steps(8);
    h.get_by_label("In this conversation").click();
    h.run_steps(8);
    let app = app.borrow();
    let waiting: Vec<&str> = app.ws.tabs[0].t.approvals().iter().map(|a| a.id.as_str()).collect();
    assert_eq!(waiting, ["c"], "the next on that site passed; one on another site too asks");
}

#[test]
fn what_waits_is_listed_under_the_rails_icon() {
    let (mut h, app) = window([1200.0, 800.0], |app| {
        let (mut asks, mut ended) = (ready_tab(), ready_tab());
        asked_on(&mut asks, "a", &["shop.example"]);
        ended.unread = true;
        app.ws.tabs = vec![ready_tab(), asks, ended];
        app.ws.active = 0;
    });
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Waiting for you").click();
    h.run_steps(8);
    assert!(h.query_by_label_contains("Pi has finished").is_some());
    h.get_all_by_label_contains("Click on shop.example").last().unwrap().click();
    h.run_steps(4);
    assert_eq!(app.borrow().ws.active, 1);
}

/// Two conversations compared, each in its copy of a project, the first one's having a file more. Gives the test's folder.
pub(super) fn compared(app: &mut PierApp, name: &str) -> std::path::PathBuf {
    use pier::git::git;
    // By the name git gives it: GitHub's temporary folder is a short one (`RUNNER~1`).
    let temp = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let temp = std::path::Path::new(temp.to_str().unwrap().trim_start_matches(r"\\?\"));
    let root = temp.join(format!("pier-compare-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let repo = root.join("shop");
    std::fs::create_dir_all(&repo).unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "p"], &["config", "user.email", "p@p"]] {
        git(&repo, args).unwrap();
    }
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    pier::git::commit_all(&repo, "first").unwrap();
    // As on a PC where Pier has logs: git gives this name back.
    std::fs::create_dir_all(root.join("Pier")).unwrap();
    let copies = pier::git::new_worktrees(&root.join("pier/worktrees"), &repo, "Add a cart", "main", 2).unwrap();
    std::fs::write(copies[0].join("cart.txt"), "cart\n").unwrap();
    std::fs::write(copies[1].join("other.txt"), "other\n").unwrap();
    app.ws.tabs = copies.iter().map(|c| Tab::offline(&c.to_string_lossy())).collect();
    for (tab, (model, cost, file)) in
        app.ws.tabs.iter_mut().zip([("claude-opus-5-5", 0.42, "cart.txt"), ("claude-haiku-5-5", 0.03, "other.txt")])
    {
        for line in [
            r#"{"type":"extension_ui_request","id":"s","method":"setStatus","statusKey":"pier-supervision","statusText":"Supervised"}"#
                .to_owned(),
            format!(
                r#"{{"type":"response","command":"get_state","success":true,"data":{{"model":{{"id":"{model}","provider":"anthropic"}}}}}}"#
            ),
            format!(r#"{{"type":"response","command":"get_session_stats","success":true,"data":{{"cost":{cost}}}}}"#),
            r#"{"type":"agent_start"}"#.into(),
            r#"{"type":"message_start","message":{"role":"user","content":"Add a cart"}}"#.into(),
            r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#.into(),
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"c","toolName":"write"}}"#
                .into(),
            format!(
                r#"{{"type":"message_update","assistantMessageEvent":{{"type":"toolcall_end","contentIndex":0,"toolCall":{{"id":"c","name":"write","arguments":{{"path":"{file}"}}}}}}}}"#
            ),
            format!(
                r#"{{"type":"tool_execution_end","toolCallId":"c","toolName":"write","isError":false,"result":{{"details":{{"patch":"--- {file}\n+++ {file}\n@@ -0,0 +1,1 @@\n+cart"}}}}}}"#
            ),
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_start","contentIndex":1}}"#.into(),
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_end","contentIndex":1,"content":"The cart is there."}}"#
                .into(),
            r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"stop"}}"#.into(),
            r#"{"type":"agent_settled"}"#.into(),
        ] {
            tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
        }
    }
    let ids = [app.ws.tabs[0].id, app.ws.tabs[1].id];
    app.compared.push(super::compare::Pair { ids, copies: true });
    app.panes = Some(super::panes::Preset::Columns.build(&ids));
    root
}

/// What was dictated goes where the caret is, apart from the words around, and nothing is sent.
#[test]
fn words_dictated_go_where_the_caret_is() {
    use pier::voice::{Talking, Voice};
    let (mut h, app) = window([1100.0, 700.0], |app| {
        let mut tab = ready_tab();
        tab.input = "Fix now.".into();
        app.ws.tabs = vec![tab];
    });
    h.run_steps(3);
    let editor = super::composer::editor_id(app.borrow().ws.tabs[0].id);
    h.ctx.memory_mut(|m| m.request_focus(editor));
    h.run_steps(2);
    press(&mut h, Modifiers::NONE, Key::Home);
    for _ in 0.."Fix".len() {
        press(&mut h, Modifiers::NONE, Key::ArrowRight);
    }
    app.borrow_mut().ws.tabs[0].preparing.voice = Some(Voice::Talking(Talking::by(|end, _, _| {
        while !end.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        Ok("l'été dernier".into())
    })));
    h.run_steps(3);
    assert_eq!(app.borrow().ws.tabs[0].input, "Fix now.", "still listening");
    h.get_by_label("Stop, and write it").click();
    wait(&mut h, |_| !app.borrow().ws.tabs[0].preparing.talking());
    assert_eq!(app.borrow().ws.tabs[0].input, "Fix l'été dernier now.");
    h.event(egui::Event::Text("!".into()));
    h.run_steps(2);
    assert_eq!(app.borrow().ws.tabs[0].input, "Fix l'été dernier! now.", "typing goes on after them");
    assert!(app.borrow().ws.tabs[0].t.entries().iter().all(|e| e.kind != pier::session::transcript::Kind::User), "not sent");

    // Escape gives one up; one whose box is no longer on screen ends by itself.
    let listen = || {
        Voice::Talking(Talking::by(|_, _, _| {
            loop {
                std::thread::park()
            }
        }))
    };
    app.borrow_mut().ws.tabs[0].preparing.voice = Some(listen());
    h.run_steps(2);
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(app.borrow().ws.tabs[0].preparing.voice.is_none());
    let mut preparing = pier::attach::Preparing::default();
    (preparing.voice, preparing.seen) = (Some(listen()), true);
    let listening = |p: &pier::attach::Preparing| matches!(&p.voice, Some(Voice::Talking(t)) if t.listening());
    preparing.hush_unseen();
    assert!(listening(&preparing), "seen at the last frame");
    preparing.hush_unseen();
    assert!(!listening(&preparing) && preparing.talking(), "not seen since: it ends, and is written");
}

/// With the setting, a pause sends what was dictated; a click still does not, nor does a new page without its folder.
#[test]
fn a_dictation_is_sent_on_a_pause_when_asked() {
    use pier::voice::{Talking, Voice};
    let heard = || Some(Voice::Talking(Talking::by(|_, _, _| Ok("fix the search".into()))));
    for (setting, click) in [(false, false), (true, true), (true, false)] {
        let sends = setting && !click;
        let (mut h, app) = window([1100.0, 700.0], |app| {
            app.settings.dictation_sends = setting;
            app.ws.tabs = vec![ready_tab()];
        });
        h.run_steps(3);
        let before = app.borrow().ws.tabs[0].t.entries().len();
        let dictate = |voice: &mut Option<Voice>| {
            *voice = heard();
            if let (Some(Voice::Talking(t)), true) = (voice, click) {
                t.finish();
            }
        };
        dictate(&mut app.borrow_mut().ws.tabs[0].preparing.voice);
        wait(&mut h, |_| !app.borrow().ws.tabs[0].preparing.talking());
        assert_eq!(app.borrow().ws.tabs[0].t.entries().len() > before, sends, "an offline tab says it cannot");

        // No folder yet: it stays there, to send once one is chosen.
        app.borrow_mut().open_new_page(None);
        app.borrow_mut().new_page.as_mut().unwrap().folder = None;
        dictate(&mut app.borrow_mut().new_page.as_mut().unwrap().preparing.voice);
        wait(&mut h, |_| !app.borrow().new_page.as_ref().unwrap().preparing.talking());
        h.run_steps(2);
        assert_eq!(app.borrow().new_page.as_ref().map(|p| p.text.clone()).as_deref(), Some("fix the search"));
    }
}

/// From Pi's start to the first message in sight, the page is never empty; one where nothing was sent is.
#[test]
fn a_new_conversation_says_it_is_on_its_way_until_its_message_shows() {
    use super::transcript_view::is_on_its_way;
    let apply = |tab: &mut Tab, line: &str| tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
    assert!(is_on_its_way(&Tab::offline("C:/work/blog")), "Pi starts");
    let mut tab = ready_tab();
    assert!(!is_on_its_way(&tab), "ready, nothing sent");
    tab.send_when_ready = true;
    assert!(is_on_its_way(&tab), "written on the new page, about to go");
    tab.send_when_ready = false;
    apply(&mut tab, r#"{"type":"agent_start"}"#);
    assert!(is_on_its_way(&tab), "Pi has it, and has not said it back");
    apply(&mut tab, r#"{"type":"message_start","message":{"role":"user","content":"test"}}"#);
    assert!(!is_on_its_way(&tab), "in sight");
}

/// A request written now and started later: kept as the page had it, then listed, paused and deleted in the settings.
#[test]
fn a_request_is_scheduled_paused_and_deleted() {
    use pier::schedule::{self, Every};
    let root = std::env::temp_dir().join(format!("pier-later-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("schedule.json");
    let (mut h, app) = window([1200.0, 860.0], |app| {
        app.schedule.file = Some(file.clone());
        app.new_page = Some(super::new_page::NewPage {
            folder: Some(root.clone()),
            text: "Look for new versions".into(),
            model: Some("a/b".into()),
            mode: Some("plan"),
            ..Default::default()
        });
    });
    h.run_steps(5);
    h.get_by_label("Do it later").click();
    h.run_steps(5);
    h.get_by_label("Every day").click();
    h.run_steps(5);
    h.get_by_label("Schedule").click();
    h.run_steps(5);
    let kept = schedule::load(&file).unwrap();
    let [task] = &kept[..] else { panic!("{kept:?}") };
    assert_eq!((task.text.as_str(), task.model.as_deref(), task.mode.as_deref()), ("Look for new versions", Some("a/b"), Some("plan")));
    assert!(task.every == Every::Day && task.next.unwrap() > schedule::now() && task.next.unwrap() % 1440 == 540);
    assert!(app.borrow().new_page.as_ref().unwrap().text.is_empty(), "the box is free again");
    // It waits for its hour: no conversation has started.
    assert!(app.borrow().ws.tabs.is_empty());

    wait(&mut h, |h| h.query_by_label_contains("Explain").is_some());
    let top = |label| h.get_by_label_contains(label).rect().top();
    assert!(top("1 scheduled request") < top("Explain"), "what comes later does not move it");
    h.get_by_label("1 scheduled request").click();
    wait(&mut h, |h| h.query_by_label("Pause").is_some());
    h.get_by_label("Pause").click();
    wait(&mut h, |h| h.query_by_label("Go on").is_some());
    assert!(schedule::load(&file).unwrap()[0].paused);
    h.get_by_label("Delete").click();
    wait(&mut h, |h| h.query_by_label_contains("Nothing scheduled").is_some());
    assert!(schedule::load(&file).unwrap().is_empty());

    // From a conversation: as it is set, its box free again, and nothing sent in it.
    {
        let mut app = app.borrow_mut();
        app.settings_open = false;
        app.new_page = None;
        let mut tab = ready_tab();
        tab.input = "Run the tests".into();
        app.ws.tabs = vec![tab];
    }
    h.run_steps(5);
    h.get_by_label("Do it later").click();
    h.run_steps(5);
    h.get_by_label("Schedule").click();
    h.run_steps(5);
    let kept = schedule::load(&file).unwrap();
    let app = app.borrow();
    let tab = &app.ws.tabs[0];
    assert_eq!((kept.len(), kept[0].text.as_str(), &kept[0].folder), (1, "Run the tests", &tab.folder));
    assert_eq!(kept[0].mode.as_deref(), Some("supervised"));
    assert!(tab.input.is_empty() && tab.t.entries().iter().all(|e| e.kind != pier::session::transcript::Kind::User));
    drop(app);
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

/// A long branch name in a narrow column is cut before the buttons, and the last commit is the folder's own, not a newer one of
/// another branch.
#[test]
fn a_long_branch_name_leaves_room_to_the_buttons() {
    use pier::git::git;
    let root = std::env::temp_dir().join(format!("pier-narrow-git-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    for args in [
        &["init", "-q", "-b", "pier/ajoute-une-ligne-test-a-la-fin"][..],
        &["config", "user.name", "a"],
        &["config", "user.email", "a@example.org"],
        &["commit", "--allow-empty", "-qm", "own"],
        &["checkout", "-qb", "other"],
        &["commit", "--allow-empty", "-qm", "newer, elsewhere"],
        &["checkout", "-q", "-"],
        &["remote", "add", "origin", "../nowhere"],
    ] {
        git(&root, args).unwrap();
    }
    let folder = root.to_string_lossy().into_owned();
    let (mut h, _app) = window([760.0, 700.0], |app| app.ws.tabs = vec![pier::workspace::Tab::offline(&folder)]);
    h.get_by_label("Show the right side").click();
    h.run_steps(5);
    h.get_by_label("Git").click();
    wait(&mut h, |h| h.query_by_label("Fetch").is_some());
    h.run_steps(5);
    let fetch = h.get_by_label("Fetch").rect();
    let on_its_row = h.query_all_by_label_contains("pier/ajoute").map(|n| n.rect()).filter(|r| r.y_range().contains(fetch.center().y));
    let name = on_its_row.min_by(|a, b| a.left().total_cmp(&b.left())).expect("the branch");
    assert!(name.width() > 20.0 && name.right() <= fetch.left(), "{name:?} {fetch:?}");
    assert!(h.query_by_label("not on a remote").is_none(), "no room for it: not there, rather than a lone \u{2026}");
    let (_, commit) = super::git_view::state(&h.ctx, &root).unwrap();
    assert_eq!(commit.as_deref(), Some("own"));
    drop(h);
    remove(&root);
}

/// The Git tab goes in the order of the work, and a commit of its history opens in the middle: a note on a line of it says
/// which commit, and Escape goes back.
#[test]
fn a_commit_opens_from_the_history() {
    use pier::git::git;
    let root = std::env::temp_dir().join(format!("pier-open-commit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "a"], &["config", "user.email", "a@example.org"]] {
        git(&root, args).unwrap();
    }
    std::fs::write(root.join("one.txt"), "first line\n").unwrap();
    pier::git::commit_all(&root, "Add one").unwrap();
    std::fs::write(root.join("two.txt"), "not committed\n").unwrap();
    let folder = root.to_string_lossy().into_owned();
    let (mut h, app) = window([1300.0, 900.0], |app| app.ws.tabs = vec![pier::workspace::Tab::offline(&folder)]);
    h.get_by_label("Git").click();
    wait(&mut h, |h| h.query_by_label("Add one").is_some());
    h.run_steps(5);
    let top = |label: &str| h.get_by_label(label).rect().top();
    assert!(top("two.txt") < top("Find mistakes") && top("Find mistakes") < top("Commit") && top("Commit") < top("Add one"));
    h.get_by_label("Add one").click();
    wait(&mut h, |h| h.query_by_label("one.txt").is_some());
    h.run_steps(20);
    let line = h.get_all_by_role(egui::Role::Button).find(|n| format!("{n:?}").contains("Line 1")).unwrap().rect().center();
    click_at(&mut h, line);
    h.event(egui::Event::Text("why this one".into()));
    h.run_steps(2);
    h.get_by_label("Add to my message").click();
    h.run_steps(5);
    let input = app.borrow().ws.tabs[0].input.clone();
    assert!(input.starts_with("In commit ") && input.ends_with(", one.txt:1 `first line`: why this one"), "{input}");
    press(&mut h, Modifiers::NONE, Key::Escape);
    h.run_steps(5);
    assert!(app.borrow().review.is_none() && app.borrow().commit.is_none());
    drop(h);
    remove(&root);
}

/// A review said beside the changes: each remark opens its line, and Pi gets them through the message box, to be read first.
#[test]
fn a_reviews_remarks_go_to_the_message_box() {
    let mut root = Default::default();
    let (mut h, app) = window([1300.0, 900.0], |app| root = compared(app, "review"));
    let copy = std::fs::canonicalize(root.join("pier/worktrees/shop/add-a-cart-2")).unwrap();
    app.borrow_mut().ws.tabs.remove(0);
    app.borrow_mut().ws.tabs[0].input = "And add a test.".into();
    h.run_steps(5);
    h.get_by_label("Git").click();
    wait(&mut h, |h| h.query_by_label("Find mistakes").is_some());
    let at = pier::git::read(&copy).unwrap().unwrap().root;
    let remark = pier::review::Remark { at: Some(("other.txt".into(), Some(1))), text: "It says nothing.".into() };
    let review = pier::review::Review { remarks: vec![remark], model: "a/b".into(), cost: 0.01, unread: vec![] };
    super::review_view::ended(&at, Ok(review));
    h.run_steps(5);
    h.get_by_label("Ask Pi to fix").click();
    h.run_steps(5);
    let input = app.borrow().ws.tabs[0].input.clone();
    assert!(input.starts_with("And add a test.\n\nA review") && input.contains("- other.txt:1: It says nothing."), "{input}");
    h.get_by_label("other.txt:1").click();
    h.run_steps(5);
    assert!(app.borrow().files.iter().any(|f| f.path.ends_with("other.txt")));
    super::review_view::forget(&at);
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_work_kept_goes_into_the_project_and_the_other_goes_away() {
    let mut root = Default::default();
    let (mut h, app) = window([1300.0, 800.0], |app| root = compared(app, "keep"));
    let (repo, trees) = (root.join("shop"), root.join("pier/worktrees/shop"));
    h.run_steps(5);
    assert!(app.borrow().ws.tabs[0].t.worked().as_millis() < 100, "the time stops with the run");
    // Both are the project's conversations: no project of their own, in the list or for a new conversation.
    let project = app.borrow().ws.folders();
    assert!(matches!(&project[..], [one] if pier::recent::same(one, &std::path::absolute(&repo).unwrap())), "{project:?}");
    assert_eq!(app.borrow().ws.tabs_of(&project[0]), [0, 1]);
    assert!(h.query_by_label("add-a-cart-2").is_none() && h.query_all_by_label("shop").next().is_some());
    // A message not sent yet in the other holds it back.
    app.borrow_mut().ws.tabs[1].input = "wait".into();
    h.run_steps(2);
    let keep = |h: &Harness<'_>| h.get_all_by_label("Keep this one").next().unwrap().rect().center();
    let at = keep(&h);
    click_at(&mut h, at);
    h.run_steps(20);
    assert!(h.query_by_label("Merge into main").is_none());
    app.borrow_mut().ws.tabs[1].input.clear();
    h.run_steps(2);
    let at = keep(&h);
    click_at(&mut h, at);
    wait(&mut h, |h| h.query_by_label("Merge into main").is_some());
    assert!(h.query_by_label_contains("Lost for good: 1 file not committed").is_some());

    // On another branch, it is not Pier's to delete: said, instead of a wait without end.
    pier::git::git(&trees.join("add-a-cart-2"), &["checkout", "-q", "-b", "mine"]).unwrap();
    wait(&mut h, |h| h.query_by_label_contains("is no longer on the branch Pier made").is_some());
    assert!(h.query_by_label("Merge into main").is_none());
    pier::git::git(&trees.join("add-a-cart-2"), &["checkout", "-q", "pier/add-a-cart-2"]).unwrap();
    wait(&mut h, |h| h.query_by_label("Merge into main").is_some());

    // The project's own changes in the way: both stay, with the reason.
    std::fs::write(repo.join("cart.txt"), "mine\n").unwrap();
    h.run_steps(20);
    h.get_by_label("Merge into main").click();
    wait(&mut h, |h| {
        app.borrow_mut().compare_goes_on(&h.ctx);
        app.borrow().keeping.is_none()
    });
    assert_eq!((app.borrow().ws.tabs.len(), trees.join("add-a-cart-2/other.txt").exists()), (2, true), "nothing lost");
    std::fs::remove_file(repo.join("cart.txt")).unwrap();

    wait(&mut h, |h| h.query_by_label("Merge into main").is_some_and(|b| !b.accesskit_node().is_disabled()));
    h.get_by_label("Merge into main").click();
    wait(&mut h, |h| {
        app.borrow_mut().compare_goes_on(&h.ctx);
        !trees.join("add-a-cart-2").exists()
    });
    assert_eq!(std::fs::read_to_string(repo.join("cart.txt")).unwrap().trim(), "cart");
    assert!(!repo.join("other.txt").exists() && trees.join("add-a-cart").exists());
    app.borrow_mut().compare_goes_on(&h.ctx);
    assert_eq!((app.borrow().ws.tabs.len(), app.borrow().compared.len()), (1, 0));
    drop(h);
    // Git may still read the copies.
    let gone = (0..50).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        std::fs::remove_dir_all(&root).is_ok()
    });
    assert!(gone);
}
