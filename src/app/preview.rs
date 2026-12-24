//! Pier's screens drawn off screen into PNG files, to look at the interface without driving the desktop:
//! `cargo test --bin pier preview -- --ignored`, then open `target/ui-preview/*.png`.

use super::PierApp;
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pier::pi::process::parse_line;
use pier::workspace::{Tab, Workspace};
use std::sync::Mutex;

/// The tests that render take turns: two DirectX 12 devices made at once crashed the test process
/// (STATUS_ACCESS_VIOLATION) on a laptop with NVIDIA and Intel Arc GPUs; each test alone passed.
static GPU: Mutex<()> = Mutex::new(());

fn gpu() -> std::sync::MutexGuard<'static, ()> {
    // A test that failed while holding it must not fail the others.
    GPU.lock().unwrap_or_else(|e| e.into_inner())
}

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
        r##"{"type":"message_update","assistantMessageEvent":{"type":"text_end","contentIndex":4,"content":"The notes are in `RELEASE-NOTES.md`:\n\n- **New**: the Resume window and the queue editor.\n- **Changed**: checkpoints are shared by the tabs of a folder.\n- **Fixed**: a restore no longer deletes ignored files.\n\n```sh\ncargo test\n```\n\nDone ✓ the file is saved 📝"}}"##,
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

/// A conversation where Pi called three agents in parallel: one done, one running, one failed.
fn agents_tab() -> Tab {
    agents_tab_in("C:/work/blog")
}

fn agents_tab_in(folder: &str) -> Tab {
    let mut tab = Tab::offline(folder);
    let call = r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":0,"toolCall":{"id":"s1","name":"subagent","arguments":{"tasks":[]}}}}"#;
    let results = r#"[
        {"agent":"scout","task":"Find every place that reads the config file.","status":"completed","exitCode":0,"model":"anthropic/claude-haiku-4-5","usage":{"cost":0.012,"contextTokens":8200,"turns":3},
         "messages":[{"role":"assistant","content":[{"type":"text","text":"Four files read it: src/config.rs, src/main.rs, src/server.rs and tests/config.rs."}]}]},
        {"agent":"worker","task":"Move the config reading into one function.","status":"running","exitCode":null,"model":"openrouter/deepseek-v4.1-flash","usage":{"cost":0.031,"contextTokens":21000,"turns":5},
         "messages":[{"role":"assistant","content":[{"type":"toolCall","name":"edit","arguments":{"path":"src/config.rs"}}]}]},
        {"agent":"reviewer","task":"Review the change.","status":"failed","exitCode":1,"errorMessage":"No API key for provider: openai","usage":{}}
    ]"#;
    let update = format!(
        r#"{{"type":"tool_execution_update","toolCallId":"s1","toolName":"subagent","partialResult":{{"details":{{"mode":"parallel","isError":false,"results":{}}}}}}}"#,
        results.replace('\n', "")
    );
    for line in [
        r#"{"type":"agent_start"}"#,
        r#"{"type":"message_start","message":{"role":"user","content":"Clean up how the config is read, and have it reviewed."}}"#,
        r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"s1","toolName":"subagent"}}"#,
        call,
        &update,
    ] {
        let event = parse_line(line.as_bytes()).expect("a line").expect("an event");
        tab.t.apply_event(&event);
    }
    tab
}

/// A parallel call whose worker is done in a worktree of its own (a real repository in a temp folder, with changes).
fn agents_worktree_tab(root: &std::path::Path) -> Tab {
    use pier::git::git;
    let _ = std::fs::remove_dir_all(root);
    let repo = root.join("blog");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "p"], &["config", "user.email", "p@p"]] {
        git(&repo, args).unwrap();
    }
    std::fs::write(repo.join("src/config.rs"), "pub fn read() -> String {\n    std::fs::read_to_string(\"blog.toml\").unwrap()\n}\n")
        .unwrap();
    git(&repo, &["add", "-A"]).unwrap();
    git(&repo, &["commit", "-q", "-m", "first"]).unwrap();
    let base = git(&repo, &["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    let wt = root.join("worktrees/worker-m1");
    git(&repo, &["worktree", "add", "-q", "-b", "pier/worker-m1", &wt.to_string_lossy(), &base]).unwrap();
    std::fs::write(
        wt.join("src/config.rs"),
        "/// The blog's settings, read once.\npub fn read() -> Result<String, std::io::Error> {\n    std::fs::read_to_string(\"blog.toml\")\n}\n",
    )
    .unwrap();
    std::fs::write(wt.join("src/settings.rs"), "pub struct Settings;\n").unwrap();
    let path = |p: &std::path::Path| p.to_string_lossy().replace('\\', "/");
    let mut tab = Tab::offline(&repo.to_string_lossy());
    let results = format!(
        r#"[{{"agent":"scout","task":"Find every place that reads the config file.","status":"completed","exitCode":0,"model":"anthropic/claude-haiku-4-5","usage":{{"cost":0.012}},"messages":[{{"role":"assistant","content":[{{"type":"text","text":"Two files read it."}}]}}]}},
           {{"agent":"worker","task":"Move the config reading into one function.","status":"completed","exitCode":0,"model":"anthropic/claude-sonnet-4-5","usage":{{"cost":0.041,"turns":6}},"messages":[{{"role":"assistant","content":[{{"type":"text","text":"Done: one function, errors returned."}}]}}],
            "worktree":{{"path":"{}","branch":"pier/worker-m1","base":"{base}","repo":"{}"}}}}]"#,
        path(&wt),
        path(&repo)
    );
    let update = format!(
        r#"{{"type":"tool_execution_update","toolCallId":"s1","toolName":"subagent","partialResult":{{"details":{{"mode":"parallel","isError":false,"results":{}}}}}}}"#,
        results.replace('\n', "")
    );
    for line in [
        r#"{"type":"agent_start"}"#,
        r#"{"type":"message_start","message":{"role":"user","content":"Clean up how the config is read."}}"#,
        r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"s1","toolName":"subagent"}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":0,"toolCall":{"id":"s1","name":"subagent","arguments":{"tasks":[]}}}}"#,
        &update,
    ] {
        let event = parse_line(line.as_bytes()).expect("a line").expect("an event");
        tab.t.apply_event(&event);
    }
    tab
}

/// The conversation of a run that failed at once: an extension's notice and statuses (with emoji and em dashes), a
/// short message, the provider's error as raw JSON.
fn failed_tab() -> Tab {
    let mut tab = Tab::offline("C:/work/test");
    for line in [
        r#"{"type":"extension_ui_request","id":"s","method":"setStatus","statusKey":"pier-supervision","statusText":"Supervised"}"#,
        "{\"type\":\"extension_ui_request\",\"id\":\"p\",\"method\":\"setStatus\",\"statusKey\":\"pruner\",\"statusText\":\"\u{2702}\u{fe0f} OFF (Agentic auto)\"}",
        "{\"type\":\"extension_ui_request\",\"id\":\"t\",\"method\":\"setStatus\",\"statusKey\":\"timer\",\"statusText\":\"[\u{23f0} \u{2014}]\"}",
        "{\"type\":\"extension_ui_request\",\"id\":\"c\",\"method\":\"setStatus\",\"statusKey\":\"cost\",\"statusText\":\"\u{1f4b5} $0.0000\"}",
        "{\"type\":\"extension_ui_request\",\"id\":\"n\",\"method\":\"notify\",\"message\":\"pruner loaded \u{2014} pruning OFF | model: default\"}",
        r#"{"type":"agent_start"}"#,
        r#"{"type":"message_start","message":{"role":"user","content":"test"}}"#,
        r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"error","errorMessage":"401: {\"message\":\"API key expired.\",\"code\":401,\"metadata\":{\"headers\":{\"WWW-Authenticate\":\"Bearer error=\\\"invalid_token\\\", error_description=\\\"API key expired\\\"\"}}}"}}"#,
        r#"{"type":"agent_settled"}"#,
    ] {
        let event = parse_line(line.as_bytes()).expect("a line").expect("an event");
        tab.t.apply_event(&event);
    }
    tab
}

#[test]
fn a_right_click_on_a_tab_renames_its_conversation() {
    let mut h = harness(egui::vec2(1200.0, 820.0), true, |_| {}, |app| app.ws.tabs = vec![failed_tab()]);
    h.get_by_role_and_label(egui::accesskit::Role::Tab, "test").click_secondary();
    h.run_steps(2);
    h.get_by_label("Rename").click();
    h.run_steps(2);
    h.get_by_label("Save").click();
    h.run_steps(2);
    // An offline tab has no Pi to take the name: its refusal shows the name was sent.
    assert!(h.query_by_label_contains("no Pi process").is_some());
}

/// Draws the window as `setup` leaves it, at `size`, in the dark or light theme, into `target/ui-preview/<name>.png`.
fn shoot(name: &str, size: egui::Vec2, dark: bool, setup: impl FnOnce(&mut PierApp)) {
    shoot_on(name, size, dark, |_| {}, setup);
}

/// As `shoot`, `first` run on the context before the first frame (a settings page, the search open).
fn shoot_on(name: &str, size: egui::Vec2, dark: bool, first: impl Fn(&egui::Context), setup: impl FnOnce(&mut PierApp)) {
    save(&mut harness(size, dark, first, setup), name);
}

/// Pier in an off-screen window, its first frames drawn.
fn harness<'a>(size: egui::Vec2, dark: bool, first: impl Fn(&egui::Context) + 'a, setup: impl FnOnce(&mut PierApp)) -> Harness<'a> {
    harness_at(1.0, size, dark, first, setup)
}

/// As `harness`, at `ppp` pixels a point (125 %, 150 %…).
fn harness_at<'a>(
    ppp: f32,
    size: egui::Vec2,
    dark: bool,
    first: impl Fn(&egui::Context) + 'a,
    setup: impl FnOnce(&mut PierApp),
) -> Harness<'a> {
    harness_with(Harness::builder(), ppp, size, dark, first, setup)
}

/// As `harness_at`, drawn by `builder`'s renderer (the window's own pipeline: `dwrite::tests::as_on_screen`).
pub(super) fn harness_with<'a>(
    builder: egui_kittest::HarnessBuilder,
    ppp: f32,
    size: egui::Vec2,
    dark: bool,
    first: impl Fn(&egui::Context) + 'a,
    setup: impl FnOnce(&mut PierApp),
) -> Harness<'a> {
    // Each shot as its animations end.
    super::motion::still();
    let recent = std::env::temp_dir().join("pier-preview-recent.json");
    // Not PierApp::new: that also prunes the real checkpoints.
    // The projects' order and folds too: never the user's own file.
    let mut history = super::sidebar::History::default();
    let projects = std::env::temp_dir().join(format!("pier-preview-projects-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&projects);
    history.projects = Some(pier::projects::Projects::load(projects));
    let mut app = PierApp {
        ws: Workspace::new(vec![], recent),
        history,
        sidebar_open: false,
        new_page: None,
        presets: Ok(vec![]),
        title: String::new(),
        awake: Default::default(),
        awake_failed: false,
        background_set: true,
        settings: Default::default(),
        settings_error: None,
        settings_unsaved: None,
        settings_failed: None,
        settings_open: false,
        see_through: false,
        notifier: Default::default(),
        files: Vec::new(),
        file_shown: None,
        closing_file: None,
        quit_ask: false,
        quitting: false,
        file_tab: None,
        review: None,
        panes: None,
        pane_focus: 0,
        lift: None,
        browsers: Default::default(),
    };
    setup(&mut app);
    let settings = app.settings.clone();
    let mut harness = builder.with_size(size).with_pixels_per_point(ppp).build_ui(move |ui| {
        if ui.ctx().cumulative_pass_nr() == 0 {
            first(ui.ctx());
            super::style::apply(ui.ctx(), &settings);
        }
        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        app.draw(ui);
    });
    harness.run_steps(4);
    harness
}

fn save(harness: &mut Harness<'_>, name: &str) {
    let image = harness.render().expect("rendered off screen");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-preview");
    std::fs::create_dir_all(&dir).unwrap();
    image.save(dir.join(format!("{name}.png"))).expect("saved");
}

/// A small wallpaper: a sky from blue to orange, a sun, dark hills.
fn sunset() -> image::RgbaImage {
    let (w, h) = (480, 300);
    image::RgbaImage::from_fn(w, h, |x, y| {
        let (x, y) = (x as f32 / w as f32, y as f32 / h as f32);
        let hill = 0.68 + 0.08 * (x * 7.0).sin() + 0.05 * (x * 13.0 + 1.0).cos();
        if y > hill {
            image::Rgba([24, 52, 40, 255])
        } else {
            let sun = (-(((x - 0.7) / 0.08).powi(2) + ((y - 0.55) / 0.08).powi(2))).exp();
            let sky = |a: f32, b: f32| a + (b - a) * y;
            let c = |base: f32, lit: f32| (base + (lit - base) * sun).clamp(0.0, 255.0) as u8;
            image::Rgba([c(sky(40.0, 240.0), 255.0), c(sky(90.0, 140.0), 220.0), c(sky(200.0, 90.0), 120.0), 255])
        }
    })
}

/// Settings shown on the page `key`.
fn page(key: &'static str) -> impl Fn(&egui::Context) {
    move |ctx| {
        ctx.data_mut(|d| {
            d.insert_temp(super::settings_page::page_id(), key);
        })
    }
}

/// Three tabs, the sample one active.
fn tabs(live: bool) -> impl FnOnce(&mut PierApp) {
    move |app| {
        app.ws.tabs = vec![sample_tab(!live), Tab::offline("C:/work/api"), sample_tab(live)];
        app.ws.active = 2;
    }
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn looks() {
    use pier::settings::{Corners, Look};
    let _gpu = gpu();
    for (look, name, corners) in [
        (Look::Pier, "pier", Corners::Square),
        (Look::Graphite, "graphite", Corners::Slight),
        (Look::Paper, "paper", Corners::Round),
        (Look::Midnight, "midnight", Corners::Round),
        (Look::Nord, "nord", Corners::Slight),
        (Look::Catppuccin, "catppuccin", Corners::Round),
        (Look::Gruvbox, "gruvbox", Corners::Slight),
        (Look::TokyoNight, "tokyo-night", Corners::Round),
        (Look::RosePine, "rose-pine", Corners::Round),
        (Look::Everforest, "everforest", Corners::Slight),
        (Look::Solarized, "solarized", Corners::Square),
        (Look::Github, "github", Corners::Slight),
        (Look::Dracula, "dracula", Corners::Round),
        (Look::OneDark, "one", Corners::Slight),
        (Look::Kanagawa, "kanagawa", Corners::Round),
        (Look::Ayu, "ayu", Corners::Slight),
        (Look::Monokai, "monokai", Corners::Slight),
        (Look::Flexoki, "flexoki", Corners::Square),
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
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview() {
    let _gpu = gpu();
    shoot("conversation-dark", egui::vec2(1200.0, 820.0), true, tabs(true));
    shoot("conversation-done", egui::vec2(1200.0, 820.0), true, tabs(false));
    // A finished run unfolded, one command opened: its steps as they read.
    let mut steps = harness(egui::vec2(1200.0, 820.0), true, |_| {}, tabs(false));
    steps.get_by_label_contains("Thought once").click();
    // Until the list has settled (it sticks to the bottom as it grows), or the next click lands on another line.
    steps.run_steps(10);
    steps.get_by_label_contains("1 sentence").click();
    steps.run_steps(3);
    save(&mut steps, "steps-open");
    // pier-interface's captures' size, to set the two side by side.
    shoot("compare-conversation", egui::vec2(1456.0, 916.0), true, tabs(false));
    shoot("compare-new", egui::vec2(1456.0, 916.0), true, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    shoot_on("compare-settings", egui::vec2(1456.0, 916.0), true, page("conversations"), |app| app.settings_open = true);
    shoot_on("compare-palette", egui::vec2(1456.0, 916.0), true, super::palette::open, tabs(false));
    shoot("conversation-light", egui::vec2(1200.0, 820.0), false, tabs(true));
    // The inspector's Changes tab, beside the conversation that edited a file.
    shoot_on("inspector-changes", egui::vec2(1200.0, 820.0), true, super::info::choose_changes, tabs(true));
    // The Changes page of the conversation that edited a file.
    shoot("review-page", egui::vec2(1200.0, 820.0), true, |app| {
        tabs(true)(app);
        let tab = app.ws.tabs.iter().find(|t| super::info::touched(t.t.entries()).iter().any(|f| !f.diffs.is_empty()));
        app.review = tab.map(|t| t.id);
        if let Some(i) = app.ws.tabs.iter().position(|t| Some(t.id) == app.review) {
            app.ws.active = i;
        }
    });
    shoot("conversation-narrow", egui::vec2(640.0, 820.0), true, tabs(true));
    shoot("new-first-launch", egui::vec2(1200.0, 820.0), true, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    shoot("new-with-tabs", egui::vec2(1200.0, 820.0), false, |app| {
        tabs(true)(app);
        app.new_page = Some(Default::default());
    });
    // The presets' menu under its row (as presets.json has them on this PC).
    let mut presets = harness(egui::vec2(1200.0, 820.0), true, |_| {}, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    presets.get_by_label("Start from a preset").click();
    presets.run_steps(4);
    save(&mut presets, "new-presets");
    // The model to start with: Pi's models under their providers.
    let listed = |provider: &str, id: &str, context: &str, thinks: bool| pier::pi::config::Listed {
        provider: provider.into(),
        id: id.into(),
        context: context.into(),
        thinks,
        images: thinks,
    };
    super::catalog::show(vec![
        listed("anthropic", "claude-haiku-4-5", "200K", true),
        listed("anthropic", "claude-sonnet-4-6", "1M", true),
        listed("openrouter", "deepseek/deepseek-v4.1-flash", "128K", false),
        listed("openrouter", "qwen/qwen3-coder", "256K", false),
    ]);
    let mut model = harness(egui::vec2(1200.0, 820.0), true, |_| {}, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    model.get_by_label("Default model").click();
    model.run_steps(4);
    save(&mut model, "new-model-menu");
    // A first message under the pointer: lit.
    let mut idea = harness(egui::vec2(1200.0, 820.0), true, |_| {}, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    idea.get_by_label("Find a failing test and fix it").hover();
    idea.run_steps(4);
    save(&mut idea, "new-idea-hover");
    // The projects unfolded: their conversations at the column's edge, under quiet headings.
    shoot("sidebar-open", egui::vec2(1200.0, 820.0), true, |app| {
        tabs(true)(app);
        let folders: Vec<_> = app.ws.tabs.iter().map(|t| t.folder.clone()).collect();
        let projects = app.history.projects.as_mut().expect("given by the harness");
        for folder in &folders {
            projects.set_open(folder, true);
        }
    });
    // A very wide window: the run's line, the approval and the message box stay in the reading column.
    shoot("wide-running", egui::vec2(2000.0, 900.0), true, |app| {
        tabs(true)(app);
        app.sidebar_open = true;
    });
    // The list folded: the projects with conversations open, under the rail's buttons.
    shoot("rail-folded", egui::vec2(1000.0, 600.0), true, |app| {
        tabs(true)(app);
        app.sidebar_open = true;
        app.ws.recent.push("C:/work/notes".into());
    });
    shoot("settings", egui::vec2(1200.0, 1000.0), true, |app| {
        tabs(true)(app);
        app.settings_open = true;
    });
    shoot("settings-light", egui::vec2(900.0, 1000.0), false, |app| {
        tabs(true)(app);
        app.settings_open = true;
    });
    shoot_on("settings-appearance", egui::vec2(1200.0, 1500.0), true, page("appearance"), |app| app.settings_open = true);
    // The projects, one project's own page, and what Pi is told everywhere.
    shoot_on("settings-projects", egui::vec2(1200.0, 700.0), true, page("projects"), |app| {
        tabs(true)(app);
        app.settings_open = true;
    });
    shoot_on(
        "settings-project",
        egui::vec2(1200.0, 1150.0),
        true,
        |ctx| {
            super::projects_page::edit(ctx, std::path::Path::new("C:/work/blog"));
            page("projects")(ctx);
        },
        |app| {
            tabs(true)(app);
            app.settings_open = true;
        },
    );
    // Narrow: nothing may reach past the right margin.
    shoot_on(
        "settings-project-narrow",
        egui::vec2(820.0, 1150.0),
        true,
        |ctx| {
            super::projects_page::edit(ctx, std::path::Path::new("C:/work/blog"));
            page("projects")(ctx);
        },
        |app| {
            tabs(true)(app);
            app.settings_open = true;
        },
    );
    shoot_on("settings-everywhere-narrow", egui::vec2(820.0, 800.0), true, page("everywhere"), |app| app.settings_open = true);
    shoot_on("settings-everywhere", egui::vec2(1200.0, 800.0), true, page("everywhere"), |app| app.settings_open = true);
    shoot_on("settings-appearance-light", egui::vec2(1200.0, 1500.0), false, page("appearance"), |app| {
        app.settings_open = true;
        app.settings.look = pier::settings::Look::Nord;
        app.settings.accent = Some([240, 111, 168]);
        app.settings.gradient = pier::settings::Gradient::Mesh;
        app.settings.gradient_colors = Some([[155, 123, 255], [76, 141, 255]]);
    });
    shoot_on("settings-appearance-tokyo", egui::vec2(1200.0, 1100.0), true, page("appearance"), |app| {
        app.settings_open = true;
        app.settings.look = pier::settings::Look::TokyoNight;
    });
    shoot("conversation-solarized", egui::vec2(1200.0, 820.0), true, |app| {
        tabs(false)(app);
        app.settings.look = pier::settings::Look::Solarized;
    });
    shoot("conversation-failed", egui::vec2(1200.0, 820.0), true, |app| {
        app.ws.tabs = vec![failed_tab()];
        app.settings.look = pier::settings::Look::TokyoNight;
        app.settings.gradient = pier::settings::Gradient::Linear;
    });
    // Long titles fade out in the list and the tabs; the extensions' statuses on the right.
    shoot("long-titles", egui::vec2(1200.0, 820.0), true, |app| {
        let mut long = sample_tab(false);
        let line = r#"{"type":"session_info_changed","name":"Rewrite the release notes from the changelog and the merged pull requests"}"#;
        long.t.apply_event(&parse_line(line.as_bytes()).expect("a line").expect("an event"));
        app.ws.tabs = vec![failed_tab(), long];
        app.ws.active = 0;
        app.settings.look = pier::settings::Look::TokyoNight;
    });
    shoot("gradient-not-around", egui::vec2(1200.0, 820.0), true, |app| {
        tabs(false)(app);
        app.settings.gradient = pier::settings::Gradient::Glow;
        app.settings.gradient_intensity = 40;
        app.settings.gradient_around = false;
    });
    // A vivid gradient with and without dithering: the bands between its shades, then none.
    for (name, dither) in [("gradient-banded", false), ("gradient-dithered", true)] {
        shoot(name, egui::vec2(1200.0, 820.0), true, move |app| {
            app.settings.gradient = pier::settings::Gradient::Glow;
            app.settings.gradient_intensity = 60;
            app.settings.dither = dither;
        });
    }
    // The picture backdrop, a made-up wallpaper (a sunset over hills), under the dark and the light theme.
    for (name, dark) in [("backdrop-picture-dark", true), ("backdrop-picture-light", false)] {
        let wallpaper = |ctx: &egui::Context| super::picture::show(ctx, sunset());
        shoot_on(name, egui::vec2(1200.0, 820.0), dark, wallpaper, |app| {
            tabs(false)(app);
            app.settings.backdrop = pier::settings::Backdrop::Picture;
            app.settings.gradient_intensity = 30;
        });
    }
    // A dropdown open: its menu as wide as its button.
    let mut open = harness(egui::vec2(1200.0, 700.0), true, page("approvals"), |app| app.settings_open = true);
    open.get_by_label("1 min").click();
    open.run_steps(3);
    save(&mut open, "dropdown-open");
    // Pier's menus open: options that say what they do (Material), the permission mode with its help and action.
    // In Square and in Round corners: the menu, its rows and the segmented controls follow the setting.
    for (name, corners) in [("menu-material", pier::settings::Corners::Square), ("menu-material-round", pier::settings::Corners::Round)] {
        let mut material = harness(egui::vec2(1200.0, 2600.0), true, page("appearance"), move |app| {
            app.settings_open = true;
            app.settings.corners = corners;
        });
        // Material's, a menu's button; Hover help has a "Solid" of its own, above it.
        material.get_all_by_label("Solid").last().expect("Material's").click();
        material.run_steps(3);
        save(&mut material, name);
    }
    let mut mode = harness(egui::vec2(1200.0, 820.0), true, |_| {}, tabs(true));
    mode.get_all_by_label("Supervised").last().expect("the mode picker").click();
    mode.run_steps(3);
    save(&mut mode, "menu-mode");
    // The folder picker: marks, paths, the action with its keys; past eight folders, a filter, here with "pi" typed.
    for (name, count, typed) in [("menu-folder-empty", 0, ""), ("menu-folder", 3, ""), ("menu-folder-filter", 11, "pi")] {
        let mut folders = harness(
            egui::vec2(1200.0, 820.0),
            true,
            |_| {},
            move |app| {
                let names = ["blog", "pier", "pi-mono", "dotfiles", "notes", "api", "pi-skills", "site", "infra", "scripts", "website"];
                app.ws.recent = names.iter().take(count).map(|n| std::path::PathBuf::from(format!("C:/work/{n}"))).collect();
            },
        );
        // The picker under the page's title (the sidebar and the page's list have a "blog" too).
        let at = egui::pos2(350.0, 273.0);
        folders.hover_at(at);
        for pressed in [true, false] {
            folders.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        folders.run_steps(3);
        if !typed.is_empty() {
            folders.event(egui::Event::Text(typed.to_owned()));
            folders.run_steps(3);
        }
        save(&mut folders, name);
    }
    // Hover help: beside a rail icon with its keys, under a button with its key, at the pointer along a row.
    for (name, at) in [("tip-rail", egui::pos2(30.0, 28.0)), ("tip-allow", egui::pos2(370.0, 610.0)), ("tip-row", egui::pos2(150.0, 66.0))]
    {
        let mut hovered = harness(egui::vec2(1200.0, 820.0), true, |_| {}, tabs(true));
        hovered.hover_at(at);
        hovered.run_steps(40);
        save(&mut hovered, name);
    }
    // The same help in coloured themes: it takes each theme's colours.
    for (name, look, dark) in [
        ("tip-github", pier::settings::Look::Github, true),
        ("tip-tokyo", pier::settings::Look::TokyoNight, true),
        ("tip-gruvbox", pier::settings::Look::Gruvbox, true),
        ("tip-solarized-light", pier::settings::Look::Solarized, false),
    ] {
        let mut hovered = harness(
            egui::vec2(1200.0, 820.0),
            dark,
            |_| {},
            |app| {
                tabs(true)(app);
                app.settings.look = look;
            },
        );
        hovered.hover_at(egui::pos2(30.0, 28.0));
        hovered.run_steps(40);
        save(&mut hovered, name);
    }
    // Appearance with Clear chosen: its own row shows (opacity).
    shoot_on("settings-appearance-glass", egui::vec2(1200.0, 1900.0), true, page("appearance"), |app| {
        app.settings_open = true;
        app.settings.material = pier::settings::Material::Clear;
    });
    // Appearance with the picture backdrop: its rows only, none of the gradient's.
    let wallpaper = |ctx: &egui::Context| {
        page("appearance")(ctx);
        super::picture::show(ctx, sunset());
    };
    shoot_on("settings-appearance-picture", egui::vec2(1200.0, 1500.0), true, wallpaper, |app| {
        app.settings_open = true;
        app.settings.backdrop = pier::settings::Backdrop::Picture;
    });
    // Settings scrolled half way: the page fades out at both edges, with no scrollbar.
    let mut scrolled = harness(egui::vec2(1200.0, 700.0), true, page("appearance"), |app| app.settings_open = true);
    scrolled.hover_at(egui::pos2(700.0, 400.0));
    scrolled.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -420.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    scrolled.run_steps(30);
    save(&mut scrolled, "settings-scrolled");
    // Right-click on a conversation: Rename, its field in the menu.
    let mut menu = harness(egui::vec2(1200.0, 820.0), true, |_| {}, tabs(false));
    let title = "Write the release notes for 2.0, from the changelog. Keep them short.";
    menu.get_all_by_role_and_label(egui::accesskit::Role::Tab, title).last().expect("the tab").click_secondary();
    menu.run_steps(2);
    save(&mut menu, "rename-menu");
    menu.get_by_label("Rename").click();
    menu.run_steps(3);
    save(&mut menu, "rename-field");
    // The pointer over your message: Fork from here under it.
    let mut fork = harness(egui::vec2(1200.0, 820.0), true, |_| {}, tabs(false));
    // The bubble is drawn last, after the list and the tabs that show the same words.
    fork.get_all_by_label_contains("Keep them short.").last().expect("the message").hover();
    fork.run_steps(3);
    save(&mut fork, "fork-under-message");
    for name in ["conversations", "notifications", "models", "approvals", "restore", "advanced"] {
        shoot_on(&format!("settings-{name}"), egui::vec2(1200.0, 700.0), true, page(name), |app| app.settings_open = true);
    }
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_short_settings() {
    let _gpu = gpu();
    // A short window: the wheel over the pages scrolls them.
    let mut short = harness(egui::vec2(900.0, 420.0), true, page("appearance"), |app| app.settings_open = true);
    short.hover_at(egui::pos2(100.0, 300.0));
    short.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -400.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    short.run_steps(30);
    save(&mut short, "settings-short-scrolled");
    // The switches at 150 %: the knob as far from the top as from the bottom.
    for (ppp, name) in [(1.25, "settings-125"), (1.5, "settings-150")] {
        let mut scaled = harness_at(ppp, egui::vec2(900.0, 600.0), true, page("notifications"), |app| app.settings_open = true);
        save(&mut scaled, name);
    }
    // Icons at 90 % text (0.9 pixels a point): the settings' pages and the conversation's chrome.
    let mut icons = harness_at(0.9, egui::vec2(1100.0, 640.0), true, page("appearance"), |app| app.settings_open = true);
    save(&mut icons, "icons-90");
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_custom_models() {
    let _gpu = gpu();
    // Pi's folder of its own, with one local server: the user's real models.json is not read or changed.
    let dir = std::env::temp_dir().join("pier-preview-agent");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(
        dir.join("models.json"),
        r#"{"providers":{"ollama":{"name":"Ollama","baseUrl":"http://localhost:11434/v1","api":"openai-completions","apiKey":"ollama","models":[{"id":"qwen2.5-coder:7b"},{"id":"llama3.2:3b"}]}}}"#,
    );
    // SAFETY: an ignored test run alone; nothing else reads the environment meanwhile.
    unsafe { std::env::set_var("PI_CODING_AGENT_DIR", &dir) };
    let models = |ctx: &egui::Context| {
        page("models")(ctx);
        ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("preview_scroll_models"), true));
    };
    shoot_on("settings-models-custom", egui::vec2(1200.0, 1400.0), true, models, |app| app.settings_open = true);
    super::settings_page::preview_custom_form();
    shoot_on("settings-models-form", egui::vec2(1200.0, 1700.0), true, models, |app| app.settings_open = true);
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_roles() {
    let _gpu = gpu();
    // Pi's folder and Pier's roles of their own: the user's real files are not read or changed.
    let dir = std::env::temp_dir().join("pier-preview-roles");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("auth.json"), r#"{"anthropic":{"type":"api_key","key":"x"},"anthropic~work":{"type":"oauth"}}"#);
    let _ = std::fs::write(
        dir.join("roles.json"),
        r#"{"accounts":[{"id":"anthropic~work","base":"anthropic","name":"Anthropic (work)"},{"id":"openai~personal","base":"openai","name":"OpenAI (personal)"}],
            "roles":{"orchestrator":["anthropic/claude-sonnet-4-5","anthropic~work/claude-sonnet-4-5"],"vision":["google/gemini-3-pro"],"worker":["anthropic~work/claude-haiku-4-5","openai~personal/gpt-5.6-sol","google/gemini-3-pro"]}}"#,
    );
    // SAFETY: an ignored test run alone; nothing else reads the environment meanwhile.
    unsafe {
        std::env::set_var("PI_CODING_AGENT_DIR", &dir);
        std::env::set_var("PIER_ROLES", dir.join("roles.json"));
    }
    shoot_on("settings-models-roles", egui::vec2(1200.0, 1500.0), true, page("models"), |app| app.settings_open = true);
}

/// The tab the search preview looks in.
static SEARCHED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A small project on disk, for the Files view and an open file.
fn sample_project() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("pier-preview-project");
    let _ = std::fs::create_dir_all(dir.join("src"));
    let _ = std::fs::create_dir_all(dir.join("docs"));
    let _ = std::fs::write(
        dir.join("README.md"),
        "# Blog\n\nA small blog, built with **Pier**.\n\n## Run\n\n```sh\ncargo run\n```\n\n- Write posts in `posts/`\n- Publish with `make deploy`\n\n> Drafts are not published.\n\nThe worker wrote it in `C:/Users/me/AppData/Local/Pier/worktrees/test-agents-e54351c7/worker-mxnw02ki0/posts/a-first-post-with-a-long-name.md`, then `make deploy` ran.\n\n| File | Branch | Worktree |\n|---|---|---|\n| `hello2.txt` | `pier/worker-mxnw02ki0` | `C:/Users/me/AppData/Local/Pier/worktrees/test-agents-e54351c7/worker-mxnw02ki0` |\n| `hello3.txt` | `pier/worker-mxnw02qn1` | `C:/Users/me/AppData/Local/Pier/worktrees/test-agents-e54351c7/worker-mxnw02qn1` |\n",
    );
    let _ = std::fs::write(
        dir.join("src/main.rs"),
        "use std::fs;\n\n/// Reads the posts and prints their titles.\nfn main() {\n    let posts = fs::read_dir(\"posts\").expect(\"a posts folder\");\n    for post in posts.flatten() {\n        println!(\"{}\", post.file_name().to_string_lossy()); // the title\n    }\n    let count = 42;\n}\n",
    );
    let _ = std::fs::write(
        dir.join("src/feed.py"),
        "def feed(posts):\n    \"\"\"The RSS feed.\"\"\"\n    return [p.title for p in posts if p.published]\n",
    );
    let _ = std::fs::write(dir.join("docs/notes.txt"), "Some notes.\n");
    let _ = std::fs::write(dir.join("docs/empty.txt"), "");
    let _ = std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"blog\"\nversion = \"0.1.0\"\n");
    dir
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_features() {
    let _gpu = gpu();
    // The agents Pi called: a card in the conversation, a section in Details.
    shoot("agents", egui::vec2(1400.0, 820.0), true, |app| {
        app.ws.tabs = vec![agents_tab()];
        app.ws.active = 0;
    });
    // A worker done in its own worktree: its changes, Merge, Changes, Discard; then its diff unfolded.
    let root = std::env::temp_dir().join(format!("pier-preview-worktree-{}", std::process::id()));
    let mut h = harness(
        egui::vec2(1400.0, 860.0),
        true,
        |_| {},
        |app| {
            app.ws.tabs = vec![agents_worktree_tab(&root)];
            app.ws.active = 0;
        },
    );
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        h.run_steps(2);
    }
    save(&mut h, "agents-worktree");
    h.get_all_by_label("Changes").next().expect("a Changes button").click();
    h.run_steps(4);
    save(&mut h, "agents-worktree-diff");
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
    // Two conversations side by side.
    shoot("split-narrow", egui::vec2(1100.0, 820.0), true, |app| {
        tabs(true)(app);
        app.ws.active = 2;
        app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[2].id, app.ws.tabs[0].id]));
    });
    shoot("split", egui::vec2(1400.0, 820.0), true, |app| {
        tabs(true)(app);
        app.ws.active = 2;
        app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[2].id, app.ws.tabs[0].id]));
    });
    // Three panes: one large, two stacked.
    shoot("panes-three", egui::vec2(1500.0, 860.0), true, |app| {
        tabs(true)(app);
        app.ws.active = 2;
        let ids: Vec<u64> = app.ws.tabs.iter().map(|t| t.id).collect();
        app.panes = Some(super::panes::Preset::OneAndTwo.build(&[ids[2], ids[0], ids[1]]));
    });
    // Ctrl+F on a word of the conversation.
    shoot_on(
        "search",
        egui::vec2(1200.0, 820.0),
        true,
        |ctx| super::search::open_with(ctx, SEARCHED.load(std::sync::atomic::Ordering::Relaxed), "release"),
        |app| {
            tabs(false)(app);
            app.ws.active = 0;
            SEARCHED.store(app.ws.tabs[0].id, std::sync::atomic::Ordering::Relaxed);
        },
    );
    let project = sample_project();
    let in_project = |app: &mut PierApp| app.ws.tabs = vec![Tab::offline(&sample_project().to_string_lossy())];
    // The project's files in the right column, src unfolded.
    let mut tree = harness(egui::vec2(1300.0, 820.0), true, |_| {}, in_project);
    tree.get_by_label("Files").click();
    tree.run_steps(4);
    save(&mut tree, "files-tree");
    // Pier's own repository in the Git view: its branch, changes, branches and history as a tree.
    let mut git = harness(egui::vec2(1300.0, 1000.0), true, |_| {}, |app| app.ws.tabs = vec![Tab::offline(env!("CARGO_MANIFEST_DIR"))]);
    git.get_by_label("Git").click();
    for _ in 0..30 {
        git.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    save(&mut git, "git-view");
    // The same, while Pi waits on a GitHub sign-in: the code to enter, on top.
    pier::forge::show_for_preview(Some(pier::forge::SignIn {
        forge: pier::forge::Forge::GitHub,
        host: "github.com".into(),
        phase: pier::forge::Phase::Code { code: "4F2A-9C1D".into(), url: "https://github.com/login/device".into() },
        asked_by_pi: Some("clone acme/shop, a private repository".into()),
        started: std::time::Instant::now(),
    }));
    git.run_steps(4);
    save(&mut git, "git-sign-in");
    pier::forge::show_for_preview(None);
    // A repository just started (no commit, no remote): the chip's menu and the Git view say why there is no Push.
    let fresh = std::env::temp_dir().join("pier-preview-fresh-repo");
    let _ = std::fs::create_dir_all(&fresh);
    let _ = pier::git::git(&fresh, &["init", "-b", "master"]);
    let fresh_tab = fresh.to_string_lossy().into_owned();
    let mut menu = harness(egui::vec2(1300.0, 700.0), true, |_| {}, move |app| app.ws.tabs = vec![Tab::offline(&fresh_tab)]);
    menu.get_by_label("Git").click();
    for _ in 0..20 {
        menu.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    menu.get_all_by_label("master").last().expect("the chip").click();
    menu.run_steps(4);
    save(&mut menu, "git-chip-fresh");
    // A Markdown file rendered, and a Rust file's source.
    let readme = project.join("README.md");
    shoot_on(
        "file-markdown",
        egui::vec2(1300.0, 820.0),
        true,
        move |ctx| super::files_view::request(ctx, readme.clone(), None),
        in_project,
    );
    let main = project.join("src").join("main.rs");
    shoot_on("file-source", egui::vec2(1300.0, 820.0), true, move |ctx| super::files_view::request(ctx, main.clone(), None), in_project);
    // Two files open, each its own tab; the Rust one asked for twice, shown once.
    let (readme, main) = (project.join("README.md"), project.join("src").join("main.rs"));
    let mut two = harness(egui::vec2(1300.0, 820.0), true, |_| {}, in_project);
    super::files_view::request(&two.ctx, readme, None);
    two.run_steps(2);
    super::files_view::request(&two.ctx, main.clone(), None);
    two.run_steps(2);
    super::files_view::request(&two.ctx, main, None);
    two.run_steps(2);
    two.run_steps(3);
    save(&mut two, "file-tabs");
    // A file beside the conversation, in its own pane.
    let main = project.join("src").join("main.rs");
    shoot("file-beside", egui::vec2(1400.0, 820.0), true, |app| {
        in_project(app);
        app.files.push(super::files_view::FilePage::open(main.clone(), sample_project(), None));
        let ids = [app.ws.tabs[0].id, super::panes::file_id(&main)];
        app.panes = Some(super::panes::Preset::Columns.build(&ids));
    });
    // A browser beside the conversation (its page is a window of its own: only the bar shows here).
    shoot("browser-beside", egui::vec2(1400.0, 820.0), true, |app| {
        in_project(app);
        let id = app.browsers.open(&egui::Context::default(), "localhost:5173");
        app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, id]));
    });
    // The help of a pane's head, under its title.
    let mut head = harness(
        egui::vec2(1400.0, 820.0),
        true,
        |_| {},
        |app| {
            in_project(app);
            let id = app.browsers.open(&egui::Context::default(), "localhost:5173");
            app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, id]));
        },
    );
    head.hover_at(egui::pos2(712.0, 68.0));
    head.run_steps(40);
    save(&mut head, "tip-pane-head");
    // The same, narrow: the bar keeps the address, the page stays in its pane.
    shoot("browser-narrow", egui::vec2(900.0, 700.0), true, |app| {
        in_project(app);
        let id = app.browsers.open(&egui::Context::default(), "localhost:5173");
        app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, id]));
    });
    let empty = project.join("docs").join("empty.txt");
    shoot_on("file-empty", egui::vec2(1300.0, 820.0), true, move |ctx| super::files_view::request(ctx, empty.clone(), None), in_project);
    let readme = project.join("README.md");
    shoot_on(
        "file-markdown-source",
        egui::vec2(1300.0, 820.0),
        true,
        move |ctx| super::files_view::request(ctx, readme.clone(), Some(super::files_view::Mode::Source)),
        in_project,
    );
    // Settings › MCP servers: the registry's servers as cards, then one's sheet before it is installed.
    let servers = || {
        let entry = |id: &str, title: &str, description: &str, package: bool| pier::addons::McpEntry {
            id: id.into(),
            title: title.into(),
            description: description.into(),
            website: Some("https://example.com".into()),
            repository: None,
            icon: None,
            remote: (!package).then(|| "https://example.com/mcp".into()),
            package: package.then(|| ("npm".into(), format!("@example/{title}-mcp").to_lowercase(), "1.0.0".into())),
            env: if package {
                vec![pier::addons::EnvVar {
                    name: "API_KEY".into(),
                    description: "Your key, from the service's settings.".into(),
                    required: true,
                    secret: true,
                }]
            } else {
                Vec::new()
            },
        };
        vec![
            entry(
                "io.github.upstash/context7",
                "Context7",
                "Up-to-date documentation and code examples for any library, straight from the source.",
                true,
            ),
            entry("com.notion/mcp", "Notion", "Search, read and edit your Notion pages and databases.", false),
            entry("io.github.github/github-mcp-server", "GitHub", "Issues, pull requests and code search on your repositories.", false),
            entry("com.example/postgres", "Postgres", "Read-only queries and the schema of a PostgreSQL database.", true),
        ]
    };
    shoot_on("updates", egui::vec2(1200.0, 900.0), true, |ctx| super::settings_page::open_at(ctx, "updates"), |_| {});
    let mut accounts = harness(egui::vec2(1200.0, 900.0), true, |ctx| super::settings_page::open_at(ctx, "accounts"), |_| {});
    for _ in 0..20 {
        accounts.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    save(&mut accounts, "accounts");
    shoot_on(
        "health",
        egui::vec2(1200.0, 900.0),
        true,
        |ctx| {
            use pier::diag::{self, Source};
            diag::memory_only();
            diag::info(Source::Browser, "mcp__pier_browser__browser_navigate ok · 812 ms");
            diag::error(Source::Mcp, "mcp__context7__resolve-library-id failed · 30012 ms: connection refused");
            diag::info(Source::Pi, "answer from claude-haiku-4-5 · 18402 tokens");
            for i in 0..240 {
                super::health_page::record_frame(1.2 + (i % 7) as f32 * 0.3, 4.17);
            }
            super::health_page::check_now();
            super::settings_page::open_at(ctx, "health");
        },
        |_| {},
    );
    shoot_on(
        "diagnostics",
        egui::vec2(1200.0, 900.0),
        true,
        |ctx| {
            use pier::diag::{self, Source};
            diag::memory_only();
            diag::info(Source::Pier, "Pier 0.1.0 started");
            diag::info(Source::Pi, r"Pi started (process 18412) in C:\Users\leo\cafe");
            diag::info(Source::Pi, "run started");
            diag::info(Source::Browser, "page opened, Pi reaches it on port 51699");
            diag::info(Source::Approvals, "asked: mcp__pier_browser__browser_navigate https://demo.playwright.dev/todomvc");
            diag::info(Source::Approvals, "answered: allowed");
            diag::info(Source::Browser, "mcp__pier_browser__browser_navigate ok · 812 ms");
            diag::info(Source::Approvals, "allowed without asking (read-only): mcp__pier_browser__browser_snapshot");
            diag::error(Source::Browser, "mcp__pier_browser__browser_click failed · 30012 ms: Timeout 30000ms exceeded");
            diag::info(Source::Mcp, "mcp__context7__resolve-library-id ok · 1204 ms");
            diag::info(Source::Frames, "slow frame: drawn in 64 ms");
            diag::info(Source::Pi, "answer from claude-haiku-4-5 · 18402 tokens");
            diag::info(Source::Pi, "run ended");
            super::settings_page::open_at(ctx, "diagnostics");
        },
        |_| {},
    );
    shoot_on(
        "addons-discover",
        egui::vec2(1300.0, 860.0),
        true,
        |ctx| {
            super::settings_page::open_at(ctx, "mcp");
            super::addons_page::preset(ctx, super::addons_page::Kind::Mcp, servers(), false);
        },
        |_| {},
    );
    shoot_on(
        "addons-sheet",
        egui::vec2(1300.0, 860.0),
        true,
        |ctx| {
            super::settings_page::open_at(ctx, "mcp");
            super::addons_page::preset(ctx, super::addons_page::Kind::Mcp, servers(), true);
        },
        |_| {},
    );
    // A picture opened over the window.
    let picture = sunset();
    let (w, h) = picture.dimensions();
    let data = pier::attach::Image::from_rgba(w, h, picture.as_raw()).unwrap().content.data;
    shoot_on(
        "image-viewer",
        egui::vec2(1100.0, 700.0),
        true,
        move |ctx| super::viewer::open(ctx, &data, "pasted image · 120 KB"),
        tabs(true),
    );
    // A click on a sent picture opens it.
    {
        let picture = sunset();
        let (w, h) = picture.dimensions();
        let data = pier::attach::Image::from_rgba(w, h, picture.as_raw()).unwrap().content.data;
        let mut clicked = harness(
            egui::vec2(1100.0, 700.0),
            true,
            |_| {},
            move |app| {
                tabs(true)(app);
                app.ws.active = 1;
                let line = serde_json::json!({"type": "message_start", "message": {"role": "user", "content": [
                {"type": "text", "text": "look"}, {"type": "image", "data": data, "mimeType": "image/png"}]}})
                .to_string();
                app.ws.tabs[1].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
            },
        );
        let at = egui::pos2(1010.0, 170.0);
        clicked.hover_at(at);
        clicked.run_steps(2);
        for pressed in [true, false] {
            clicked.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            clicked.run_steps(1);
        }
        clicked.run_steps(4);
        save(&mut clicked, "image-viewer-clicked");
    }
    // The New conversation page with a picture and a file for its first message.
    shoot("new-attached", egui::vec2(1100.0, 700.0), true, |app| {
        let picture = sunset();
        let (w, h) = picture.dimensions();
        let image = pier::attach::Image::from_rgba(w, h, picture.as_raw()).unwrap();
        let file = pier::attach::Attached::new(std::path::Path::new("C:/work/blog/notes.md"), std::path::Path::new("C:/work/blog"), false);
        app.ws.recent = vec!["C:/work/blog".into()];
        app.new_page = Some(super::new_page::NewPage {
            folder: Some("C:/work/blog".into()),
            images: vec![image],
            attached: vec![file],
            ..Default::default()
        });
    });
    // A pasted picture as a thumbnail, a file and a folder as chips, over the editor.
    shoot("composer-attached", egui::vec2(1100.0, 700.0), true, |app| {
        tabs(true)(app);
        app.ws.active = 1;
        let picture = sunset();
        let (w, h) = picture.dimensions();
        let image = pier::attach::Image::from_rgba(w, h, picture.as_raw()).unwrap();
        // A message sent with the same: the picture and the chips above its words.
        let line = serde_json::json!({"type": "message_start", "message": {"role": "user", "content": [
            {"type": "text", "text": "@src/main.rs @docs/\n\nWhy does the sky look like this?"},
            {"type": "image", "data": image.content.data, "mimeType": "image/png"}]}})
        .to_string();
        let event = parse_line(line.as_bytes()).expect("a line").expect("an event");
        let tab = &mut app.ws.tabs[1];
        tab.t.apply_event(&event);
        tab.images.push(image);
        let folder = tab.folder.clone();
        tab.attached.push(pier::attach::Attached::new(&folder.join("src/main.rs"), &folder, false));
        tab.attached.push(pier::attach::Attached::new(&folder.join("docs"), &folder, true));
    });
}

#[test]
#[ignore = "the machine's own wallpaper behind a conversation, at a wide window's size: cargo test --bin pier own_wallpaper -- --ignored"]
fn own_wallpaper() {
    let Some(image) = super::picture::own_wallpaper() else { return };
    let wallpaper = move |ctx: &egui::Context| super::picture::show(ctx, image.clone());
    shoot_on("own-wallpaper", egui::vec2(1630.0, 1000.0), true, wallpaper, |app| {
        tabs(false)(app);
        app.settings.backdrop = pier::settings::Backdrop::Picture;
        app.settings.gradient_intensity = 30;
    });
    // A theme with quiet greys, its projects unfolded: the text stays readable over the picture's lightest part.
    let Some(image) = super::picture::own_wallpaper() else { return };
    let wallpaper = move |ctx: &egui::Context| super::picture::show(ctx, image.clone());
    shoot_on("own-wallpaper-flexoki", egui::vec2(1630.0, 1000.0), true, wallpaper, |app| {
        tabs(false)(app);
        app.settings.look = pier::settings::Look::Flexoki;
        app.settings.backdrop = pier::settings::Backdrop::Picture;
        app.settings.gradient = pier::settings::Gradient::Off;
        app.settings.gradient_intensity = 60;
        let folders: Vec<_> = app.ws.tabs.iter().map(|t| t.folder.clone()).collect();
        let projects = app.history.projects.as_mut().expect("given by the harness");
        folders.iter().for_each(|f| projects.set_open(f, true));
    });
}

/// A long conversation: `turns` questions, each answered with a read, a command and a Markdown answer (a list, a table,
/// code), so twice as many messages.
fn long_tab(turns: usize) -> Tab {
    let mut tab = Tab::offline("C:/work/blog");
    let feed = |tab: &mut Tab, line: &str| {
        let event = parse_line(line.as_bytes()).expect("a line").expect("an event");
        tab.t.apply_event(&event);
    };
    feed(
        &mut tab,
        r#"{"type":"extension_ui_request","id":"s","method":"setStatus","statusKey":"pier-supervision","statusText":"Supervised"}"#,
    );
    let answer = "The notes are in `RELEASE-NOTES.md`:\\n\\n- **New**: the Resume window and the queue editor.\\n- **Changed**: checkpoints are shared by the tabs of a folder.\\n\\n| File | Lines |\\n|---|---|\\n| src/main.rs | 82 |\\n| src/lib.rs | 23 |\\n\\n```rust\\nfn main() {\\n    println!(\\\"hello\\\");\\n}\\n```\\n\\nA last paragraph long enough to wrap over two lines in the reading column, so the layout has some work to do.";
    for i in 0..turns {
        feed(&mut tab, r#"{"type":"agent_start"}"#);
        feed(
            &mut tab,
            &format!(
                r#"{{"type":"message_start","message":{{"role":"user","content":"Question number {i}: write the release notes from the changelog, short."}}}}"#
            ),
        );
        feed(&mut tab, r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#);
        for (n, (tool, args)) in
            [("read", r#"{"path":"CHANGELOG.md"}"#), ("bash", r#"{"command":"git log --oneline v1.9..HEAD"}"#)].iter().enumerate()
        {
            let id = format!("c{i}-{n}");
            feed(
                &mut tab,
                &format!(
                    r#"{{"type":"message_update","assistantMessageEvent":{{"type":"toolcall_start","contentIndex":{n},"id":"{id}","toolName":"{tool}"}}}}"#
                ),
            );
            feed(
                &mut tab,
                &format!(
                    r#"{{"type":"message_update","assistantMessageEvent":{{"type":"toolcall_end","contentIndex":{n},"toolCall":{{"id":"{id}","name":"{tool}","arguments":{args}}}}}}}"#
                ),
            );
            feed(&mut tab, &format!(r#"{{"type":"tool_execution_end","toolCallId":"{id}","toolName":"{tool}","isError":false}}"#));
        }
        feed(&mut tab, r#"{"type":"message_update","assistantMessageEvent":{"type":"text_start","contentIndex":2}}"#);
        feed(
            &mut tab,
            &format!(r#"{{"type":"message_update","assistantMessageEvent":{{"type":"text_end","contentIndex":2,"content":"{answer}"}}}}"#),
        );
        feed(&mut tab, r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"stop"}}"#);
        feed(&mut tab, r#"{"type":"agent_settled"}"#);
    }
    tab
}

/// What building a frame costs Pier (layout and shapes, no GPU) in the big cases, the wheel turning all along:
/// `cargo test --release --bin pier frame_cost -- --ignored --nocapture`.
#[test]
#[ignore = "measures frames: cargo test --release --bin pier frame_cost -- --ignored --nocapture"]
fn frame_cost() {
    type Setup = Box<dyn FnOnce(&mut PierApp)>;
    let _gpu = gpu();
    let cases: Vec<(&str, Setup)> = vec![
        ("short conversation", Box::new(tabs(false))),
        ("2,000 messages", Box::new(|app: &mut PierApp| app.ws.tabs = vec![long_tab(1000)])),
        (
            "10 tabs, 3 panes",
            Box::new(|app: &mut PierApp| {
                app.ws.tabs = (0..10).map(|_| long_tab(50)).collect();
                let ids: Vec<u64> = app.ws.tabs.iter().map(|t| t.id).collect();
                app.panes = Some(super::panes::Preset::OneAndTwo.build(&[ids[0], ids[1], ids[2]]));
            }),
        ),
    ];
    let resizing: Setup = Box::new(|app: &mut PierApp| app.ws.tabs = vec![long_tab(1000)]);
    for (name, setup) in cases.into_iter().chain([("resizing, 2,000", resizing)]) {
        let resize = name.starts_with("resizing");
        let mut h = harness(egui::vec2(1600.0, 1000.0), true, |_| {}, setup);
        let over = egui::pos2(800.0, 500.0);
        let mut times = Vec::new();
        for frame in 0..400 {
            if resize {
                // A window edge dragged back and forth, 4 points a frame.
                let w = 1200.0 + 4.0 * (frame % 100) as f32 * if (frame / 100) % 2 == 0 { 1.0 } else { -1.0 };
                h.set_size(egui::vec2(w.max(900.0), 1000.0));
            } else {
                h.event(egui::Event::PointerMoved(over));
                // Up and down in bursts, as a fast wheel does.
                let down = (frame / 50) % 2 == 0;
                h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, if down { -120.0 } else { 120.0 }),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Default::default(),
                });
            }
            let start = std::time::Instant::now();
            h.step();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let at = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
        println!("{name:>20}: median {:.2} ms, p95 {:.2} ms, max {:.2} ms", at(0.5), at(0.95), at(1.0));
    }
}

/// Icons beside their text at 150 %, where half a pixel shows: agents, the sidebar, menus, a file, the settings.
#[test]
#[ignore = "renders screens: cargo test --bin pier preview -- --ignored"]
fn preview_icons_beside_text() {
    let _gpu = gpu();
    let size = egui::vec2(1200.0, 820.0);
    let mut talk = harness_at(
        1.5,
        size,
        true,
        |_| {},
        |app| {
            tabs(true)(app);
            app.ws.recent.push(pier::recent::no_folder());
            let folders: Vec<_> = app.ws.tabs.iter().map(|t| t.folder.clone()).collect();
            let projects = app.history.projects.as_mut().expect("given by the harness");
            folders.iter().for_each(|f| projects.set_open(f, true));
        },
    );
    save(&mut talk, "icons150-conversation");
    let mut agents = harness_at(1.5, size, true, |_| {}, |app| app.ws.tabs = vec![agents_tab()]);
    save(&mut agents, "icons150-agents");
    let mut changes = harness_at(1.5, size, true, super::info::choose_changes, |app| app.ws.tabs = vec![agents_tab()]);
    save(&mut changes, "icons150-changes");
    // The Changes page: a file an agent wrote, shown as it is on disk, and Pi's own edit.
    let folder = std::env::temp_dir().join(format!("pier-preview-changes-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(
        folder.join("src/config.rs"),
        "pub fn read() -> String {\n    std::fs::read_to_string(\"blog.toml\").unwrap_or_default()\n}\n",
    )
    .unwrap();
    let mut review = harness_at(
        1.5,
        size,
        true,
        |_| {},
        |app| {
            app.settings.look = pier::settings::Look::Flexoki;
            app.ws.tabs = vec![agents_tab_in(&folder.to_string_lossy())];
            app.review = Some(app.ws.tabs[0].id);
        },
    );
    save(&mut review, "icons150-changes-page");
    drop(review);
    let _ = std::fs::remove_dir_all(&folder);
    // The column folded, the pointer on a project: its list, then the whole column.
    for (name, column) in [("rail-peek-list", false), ("rail-peek-column", true)] {
        let mut rail = harness_at(
            1.5,
            size,
            true,
            |_| {},
            |app| {
                tabs(true)(app);
                app.sidebar_open = true;
                app.settings.look = pier::settings::Look::Flexoki;
                app.settings.peek_column = column;
            },
        );
        let mark = rail.get_by_label("blog, 2 conversations open").rect().center();
        rail.hover_at(mark);
        rail.run_steps(40);
        save(&mut rail, name);
    }
    // Hover help, solid then translucent, beside the rail and over text.
    for (name, translucent) in [("tip-solid", false), ("tip-translucent", true)] {
        let mut tip = harness_at(
            1.5,
            size,
            true,
            |_| {},
            |app| {
                tabs(true)(app);
                app.settings.look = pier::settings::Look::Flexoki;
                app.settings.translucent_tips = translucent;
            },
        );
        tip.hover_at(egui::pos2(30.0, 100.0));
        tip.run_steps(40);
        save(&mut tip, name);
    }
    let mut settings = harness_at(1.5, size, true, page("models"), |app| app.settings_open = true);
    save(&mut settings, "icons150-settings");
    let mut palette = harness_at(1.5, size, true, super::palette::open, tabs(false));
    save(&mut palette, "icons150-palette");
}

/// The column folded: the pointer on a project's mark brings its conversations; one chosen there shows, and they go.
#[test]
fn a_folded_projects_conversations_are_a_hover_away() {
    let folded = |column: bool| {
        harness(
            egui::vec2(1000.0, 600.0),
            true,
            |_| {},
            move |app| {
                tabs(false)(app);
                app.sidebar_open = true;
                app.settings.peek_column = column;
            },
        )
    };
    let mut window = folded(false);
    let shown = |window: &Harness<'_>| window.query_by_label("New conversation in api").is_some();
    let mark = window.get_by_label("api, 1 conversation open").rect().center();
    window.hover_at(mark);
    window.run_steps(2);
    assert!(!shown(&window), "not at once: the pointer may only pass by");
    window.run_steps(30);
    assert!(shown(&window));
    // Down its list, off the mark: it stays; away from both: it goes.
    window.hover_at(mark + egui::vec2(120.0, 40.0));
    window.run_steps(40);
    assert!(shown(&window));
    let row = window.get_all_by_role_and_label(egui::accesskit::Role::ListItem, "New session").next().expect("its conversation");
    row.click();
    window.run_steps(3);
    assert!(!shown(&window), "a conversation chosen: the list goes");
    window.hover_at(mark + egui::vec2(700.0, 300.0));
    window.run_steps(2);
    window.hover_at(mark);
    window.run_steps(30);
    assert!(shown(&window));
    window.hover_at(mark + egui::vec2(700.0, 300.0));
    window.run_steps(40);
    assert!(!shown(&window));

    let mut whole = folded(true);
    whole.hover_at(mark);
    whole.run_steps(40);
    assert!(whole.query_by_label("Keep the conversations open").is_some(), "the whole column");
    let rows = |window: &Harness<'_>| window.query_all_by_role_and_label(egui::accesskit::Role::ListItem, "New session").count();
    assert_eq!(rows(&whole), 1, "the project under the pointer is unfolded");
}

/// A long error with its code and Retry, in a narrow window at 150 %: the code and Retry stay inside the card.
#[test]
#[ignore = "renders screens: cargo test --bin pier preview -- --ignored"]
fn preview_error_card() {
    let _gpu = gpu();
    let error_tab = || {
        let mut tab = Tab::offline("C:/work/blog");
        let event = parse_line(br#"{"type":"message_start","message":{"role":"user","content":"Write the release notes."}}"#)
            .expect("a line")
            .expect("an event");
        tab.t.apply_event(&event);
        tab.t.error(
            r#"429 {"error":{"message":"You have sent too many requests in the last minute for this model on your plan; wait a little and send your message again, or pick another model in the menu below."}}"#,
        );
        tab
    };
    for (name, width, size) in [("error-card", 1100.0, 90), ("error-card-narrow-150", 640.0, 150)] {
        shoot(name, egui::vec2(width, 600.0), true, |app| {
            app.settings.text_size = size;
            app.ws.tabs = vec![error_tab()];
            app.ws.active = 0;
        });
    }
}

/// Escape over "Stop …?" keeps the conversation: it must not stop Pi, as it does with nothing in the way.
#[test]
fn escape_answers_the_question_before_it_stops_pi() {
    let id = std::rc::Rc::new(std::cell::Cell::new(0));
    let stopped = |window: &Harness<'_>| window.query_all_by_label_contains("Cannot send").count() > 0;
    // Typing a message: once is enough.
    let mut typing = harness(
        egui::vec2(1200.0, 820.0),
        true,
        |_| {},
        |app| {
            tabs(true)(app);
            id.set(app.ws.tabs[2].id);
        },
    );
    typing.ctx.memory_mut(|m| m.request_focus(super::composer::editor_id(id.get())));
    typing.run_steps(3);
    assert!(typing.ctx.memory(|m| m.has_focus(super::composer::editor_id(id.get()))));
    typing.key_press(egui::Key::Escape);
    typing.run_steps(3);
    assert!(stopped(&typing), "from the message box, the first Escape stops Pi");
    let mut window = harness(
        egui::vec2(1200.0, 820.0),
        true,
        |_| {},
        |app| {
            tabs(true)(app);
            id.set(app.ws.tabs[2].id);
        },
    );
    window.ctx.data_mut(|d| d.insert_temp(super::closing_id(), id.get()));
    window.run_steps(3);
    assert!(window.query_by_label("Keep it").is_some(), "the question shows");
    window.key_press(egui::Key::Escape);
    window.run_steps(3);
    assert!(window.query_by_label("Keep it").is_none(), "it is gone");
    assert!(!stopped(&window), "nothing was sent to stop Pi");
    window.key_press(egui::Key::Escape);
    window.run_steps(3);
    assert!(stopped(&window), "with nothing in the way, Escape stops it");
}

/// Two conversations side by side, both waiting: Alt+Y answers the active one, on the right.
#[test]
fn an_approvals_key_is_for_the_active_conversation() {
    let mut window = harness(
        egui::vec2(1500.0, 860.0),
        true,
        |_| {},
        |app| {
            app.ws.tabs = vec![sample_tab(true), sample_tab(true)];
            app.ws.active = 1;
            app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, app.ws.tabs[1].id]));
        },
    );
    std::thread::sleep(pier::session::transcript::ARM_DELAY); // the keys wait for the card to have been seen
    window.run_steps(2);
    let cards = |window: &Harness<'_>| window.query_all_by_label_contains("Always allow").map(|n| n.rect().left()).collect::<Vec<_>>();
    let both = cards(&window);
    assert_eq!(both.len(), 2);
    window.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Y);
    window.run_steps(3);
    assert_eq!(cards(&window), [both[0].min(both[1])], "the left one still waits");
}
