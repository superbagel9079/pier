//! Pier's screens drawn off screen into PNG files, to look at the interface without driving the desktop:
//! `cargo test preview -- --ignored`, then open `target/ui-preview/*.png`.

use super::PierApp;
use eframe::egui;
use egui_kittest::Harness;
use pier::pi::process::parse_line;
use pier::workspace::{Tab, Workspace};

/// A conversation with every kind of entry: a question, thinking, tool calls (done, failed, running), a Markdown
/// answer with an edit's patch, a notice, a pending approval.
fn sample_tab(live: bool) -> Tab {
    let mut tab = Tab::offline("C:/work/blog");
    let feed = |tab: &mut Tab, line: &str| {
        let event = parse_line(line.as_bytes()).expect("a line").expect("an event");
        tab.t.apply_event(&event);
    };
    for line in [
        r#"{"type":"extension_ui_request","id":"s","method":"setStatus","statusKey":"pier-supervision","statusText":"Supervised"}"#,
        r#"{"type":"response","command":"get_state","success":true,"data":{"sessionFile":"a.jsonl","model":{"id":"deepseek-v4.1-flash","provider":"openrouter"},"thinkingLevel":"medium"}}"#,
        r#"{"type":"response","command":"get_session_stats","success":true,"data":{"cost":0.0421,"contextUsage":{"tokens":24000,"contextWindow":200000,"percent":12}}}"#,
        r#"{"type":"agent_start"}"#,
        r#"{"type":"message_start","message":{"role":"user","content":"Write the release notes for 2.0, from the changelog. Keep them short."}}"#,
        r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_start","contentIndex":0}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_delta","contentIndex":0,"delta":"The changelog lists three sections since 1.9; I will read it first."}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":1,"id":"c1","toolName":"read"}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":1,"toolCall":{"id":"c1","name":"read","arguments":{"path":"CHANGELOG.md"}}}}"#,
        r#"{"type":"tool_execution_end","toolCallId":"c1","toolName":"read","isError":false}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":2,"id":"c2","toolName":"bash"}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":2,"toolCall":{"id":"c2","name":"bash","arguments":{"command":"git log --oneline v1.9..HEAD"}}}}"#,
        r#"{"type":"tool_execution_end","toolCallId":"c2","toolName":"bash","isError":true}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":3,"id":"c3","toolName":"edit"}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":3,"toolCall":{"id":"c3","name":"edit","arguments":{"path":"RELEASE-NOTES.md"}}}}"#,
        r#"{"type":"tool_execution_end","toolCallId":"c3","toolName":"edit","isError":false,"result":{"details":{"patch":"--- RELEASE-NOTES.md\n+++ RELEASE-NOTES.md\n@@ -1,1 +1,2 @@\n # Release notes\n+## 2.0"}}}"#,
        r##"{"type":"message_update","assistantMessageEvent":{"type":"text_start","contentIndex":4}}"##,
        r##"{"type":"message_update","assistantMessageEvent":{"type":"text_end","contentIndex":4,"content":"The notes are in `RELEASE-NOTES.md`:\n\n- **New**: the Resume window and the queue editor.\n- **Changed**: checkpoints are shared by the tabs of a folder.\n- **Fixed**: a restore no longer deletes ignored files.\n\n```sh\ncargo test\n```"}}"##,
        r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"stop"}}"#,
        r#"{"type":"extension_ui_request","id":"n","method":"notify","message":"Context compacted."}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":5,"id":"c4","toolName":"bash"}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":5,"toolCall":{"id":"c4","name":"bash","arguments":{"command":"cargo test"}}}}"#,
        r#"{"type":"extension_ui_request","id":"a1","method":"confirm","title":"Allow bash?","message":"{\"pier\":1,\"tool\":\"bash\",\"detail\":\"cargo test\",\"outside\":[],\"outsideGuessed\":true,\"diff\":null,\"risks\":[],\"allowAs\":\"cargo test\"}","timeout":60000}"#,
    ] {
        // A finished run: Pi settled, nothing waits for an approval.
        if !live && line.contains("a1") {
            feed(&mut tab, r#"{"type":"tool_execution_end","toolCallId":"c4","toolName":"bash","isError":false}"#);
            feed(&mut tab, r#"{"type":"agent_settled"}"#);
            continue;
        }
        feed(&mut tab, line);
    }
    tab
}

/// Draws the window as `setup` leaves it, at `size`, in the dark or light theme, into `target/ui-preview/<name>.png`.
fn shoot(name: &str, size: egui::Vec2, dark: bool, setup: impl FnOnce(&mut PierApp)) {
    let recent = std::env::temp_dir().join("pier-preview-recent.json");
    // Not PierApp::new: that also prunes the real checkpoints.
    let mut app = PierApp {
        ws: Workspace::new(vec![], recent),
        history: Default::default(),
        sidebar_open: false,
        new_page: None,
        presets: Ok(vec![]),
        title: String::new(),
        awake: Default::default(),
        awake_failed: false,
        background_set: true,
        settings: Default::default(),
        settings_error: None,
        settings_open: false,
    };
    setup(&mut app);
    let settings = app.settings.clone();
    let mut harness = Harness::builder().with_size(size).build_ui(move |ui| {
        if ui.ctx().cumulative_pass_nr() == 0 {
            super::style::apply(ui.ctx(), &settings);
        }
        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        app.draw(ui);
    });
    harness.run_steps(4);
    let image = harness.render().expect("rendered off screen");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-preview");
    std::fs::create_dir_all(&dir).unwrap();
    image.save(dir.join(format!("{name}.png"))).expect("saved");
}

/// Three tabs, the sample one active.
fn tabs(live: bool) -> impl FnOnce(&mut PierApp) {
    move |app| {
        app.ws.tabs = vec![sample_tab(!live), Tab::offline("C:/work/api"), sample_tab(live)];
        app.ws.active = 2;
    }
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test preview -- --ignored"]
fn looks() {
    use pier::settings::{Corners, Look};
    for (look, name, corners) in [
        (Look::Pier, "pier", Corners::Square),
        (Look::Graphite, "graphite", Corners::Slight),
        (Look::Paper, "paper", Corners::Round),
        (Look::Midnight, "midnight", Corners::Round),
    ] {
        for (dark, theme) in [(true, "dark"), (false, "light")] {
            shoot(&format!("look-{name}-{theme}"), egui::vec2(1280.0, 800.0), dark, |app| {
                tabs(false)(app);
                app.settings.look = look;
                app.settings.corners = corners;
            });
        }
    }
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test preview -- --ignored"]
fn preview() {
    shoot("conversation-dark", egui::vec2(1200.0, 820.0), true, tabs(true));
    shoot("conversation-done", egui::vec2(1200.0, 820.0), true, tabs(false));
    shoot("conversation-light", egui::vec2(1200.0, 820.0), false, tabs(true));
    shoot("conversation-narrow", egui::vec2(640.0, 820.0), true, tabs(true));
    shoot("new-first-launch", egui::vec2(1200.0, 820.0), true, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    shoot("new-with-tabs", egui::vec2(1200.0, 820.0), false, |app| {
        tabs(true)(app);
        app.new_page = Some(Default::default());
    });
    shoot("settings", egui::vec2(1200.0, 1000.0), true, |app| {
        tabs(true)(app);
        app.settings_open = true;
    });
    shoot("settings-light", egui::vec2(900.0, 1000.0), false, |app| {
        tabs(true)(app);
        app.settings_open = true;
    });
}
