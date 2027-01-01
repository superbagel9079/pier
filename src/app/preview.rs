//! Pier's screens drawn off screen into PNG files, to look at the interface without driving the desktop:
//! `cargo test --bin pier preview -- --ignored`, then open `target/ui-preview/*.png`.

use super::PierApp;
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pier::pi::process::parse_line;
use pier::workspace::{Tab, Workspace};
use std::cell::RefCell;
use std::rc::Rc;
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
pub(super) fn sample_tab(live: bool) -> Tab {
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
        r#"{"type":"tool_execution_end","toolCallId":"c2","toolName":"bash","isError":true,"result":{"content":[{"type":"text","text":"fatal: ambiguous argument 'v1.9..HEAD': unknown revision\nexit code 128"}]}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":3,"id":"c3","toolName":"edit"}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":3,"toolCall":{"id":"c3","name":"edit","arguments":{"path":"RELEASE-NOTES.md"}}}}"#,
        r#"{"type":"tool_execution_end","toolCallId":"c3","toolName":"edit","isError":false,"result":{"details":{"patch":"--- RELEASE-NOTES.md\n+++ RELEASE-NOTES.md\n@@ -1,1 +1,2 @@\n # Release notes\n+## 2.0"}}}"#,
        r##"{"type":"message_update","assistantMessageEvent":{"type":"text_start","contentIndex":4}}"##,
        r##"{"type":"message_update","assistantMessageEvent":{"type":"text_end","contentIndex":4,"content":"The notes are in `RELEASE-NOTES.md`:\n\n- **New**: the Resume window and the queue editor.\n- **Changed**: checkpoints are shared by the tabs of a folder.\n- **Fixed**: a restore no longer deletes ignored files.\n\n```sh\ncargo test\n```\n\nDone ✓ the file is saved 📝"}}"##,
        r#"{"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"stop"}}"#,
        r#"{"type":"extension_ui_request","id":"n","method":"notify","message":"Summary made: Pi goes on from it."}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":5,"id":"c4","toolName":"bash"}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":5,"toolCall":{"id":"c4","name":"bash","arguments":{"command":"cargo test"}}}}"#,
        r#"{"type":"extension_ui_request","id":"a1","method":"confirm","title":"Allow bash?","message":"{\"pier\":1,\"tool\":\"bash\",\"detail\":\"cargo test\",\"outside\":[],\"outsideGuessed\":true,\"diff\":null,\"risks\":[],\"allowAs\":\"cargo test\"}"}"#,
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
pub(super) fn agents_tab() -> Tab {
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
pub(super) fn failed_tab() -> Tab {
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
    assert!(h.query_by_label_contains("Pi is not running").is_some());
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
    harness_app(builder, ppp, size, dark, first, setup).0
}

/// As `harness_with`, with the app itself, to read what a click or a key did.
pub(super) fn harness_app<'a>(
    builder: egui_kittest::HarnessBuilder,
    ppp: f32,
    size: egui::Vec2,
    dark: bool,
    first: impl Fn(&egui::Context) + 'a,
    setup: impl FnOnce(&mut PierApp),
) -> (Harness<'a>, Rc<RefCell<PierApp>>) {
    // Never a line in the user's own log.
    pier::diag::memory_only();
    // Each shot as its animations end.
    super::motion::still(true);
    // A folder each: tests run together would read and write one another's messages.
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let nth = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let recent = std::env::temp_dir().join(format!("pier-preview-{}", std::process::id())).join(nth.to_string()).join("recent.json");
    // Windows gives a finished run's number to a later one.
    let _ = std::fs::remove_dir_all(recent.with_file_name(""));
    // Not PierApp::new: that also prunes the real checkpoints.
    // The projects' order and folds too: never the user's own file.
    let mut history = super::sidebar::History::default();
    history.projects = Some(pier::projects::Projects::load(recent.with_file_name("projects.json")));
    let mut app = PierApp {
        ws: Workspace::new(vec![], recent),
        history,
        sidebar_hidden: false,
        sidebar_over: false,
        narrow: false,
        new_page: None,
        kept_page: None,
        presets: Ok(vec![]),
        title: String::new(),
        awake: Default::default(),
        awake_failed: false,
        background_set: true,
        tried: None,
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
        close_after_restore: false,
        file_tab: None,
        review: None,
        commit: None,
        panes: None,
        pane_focus: 0,
        lone: None,
        lift: None,
        browsers: Default::default(),
        browser_due: None,
        compared: Vec::new(),
        schedule: Default::default(),
        keeping: None,
        papers: Default::default(),
    };
    setup(&mut app);
    let settings = app.settings.clone();
    let app = Rc::new(RefCell::new(app));
    let shown = Rc::clone(&app);
    let mut harness = builder.with_size(size).with_pixels_per_point(ppp).build_ui(move |ui| {
        if ui.ctx().cumulative_pass_nr() == 0 {
            first(ui.ctx());
            super::style::apply(ui.ctx(), &settings);
        }
        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        shown.borrow_mut().draw(ui);
    });
    harness.run_steps(4);
    (harness, app)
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

/// A conversation Pi is working in (nothing asked), with a model that thinks and a list to choose from.
pub(super) fn working_tab(waiting: bool) -> Tab {
    let mut tab = sample_tab(false);
    for line in [
        r#"{"type":"response","command":"get_available_thinking_levels","success":true,"data":{"levels":["off","minimal","low","medium","high","xhigh"]}}"#,
        r#"{"type":"response","command":"get_available_models","success":true,"data":{"models":[{"id":"auto","provider":"pier","name":"Auto","reasoning":true,"input":["text","image"]},{"id":"claude-opus-5-5","provider":"anthropic","name":"Claude Opus 5.5","reasoning":true,"input":["text","image"]},{"id":"deepseek-v4.1-flash","provider":"openrouter","name":"DeepSeek V4.1 Flash","reasoning":true,"input":["text"]}]}}"#,
        r#"{"type":"agent_start"}"#,
        r#"{"type":"message_start","message":{"role":"user","content":"Now run the tests."}}"#,
        if waiting {
            r#"{"type":"queue_update","steering":["Skip the slow ones, and tell me which of them you skipped when you are done with it"],"followUp":["Then write the changelog"]}"#
        } else {
            r#"{"type":"queue_update","steering":[],"followUp":[]}"#
        },
    ] {
        tab.t.apply_event(&parse_line(line.as_bytes()).expect("a line").expect("an event"));
    }
    tab
}

/// An extension's questions, in the place of an approval: a choice, then a text.
/// The servers shown before any search, as the registry gives them now, with their pictures (network).
#[test]
#[ignore]
fn preview_discover() {
    let servers = pier::addons::featured_mcp().unwrap();
    for (name, size) in [("addons-discover", egui::vec2(1300.0, 860.0)), ("addons-discover-narrow", egui::vec2(760.0, 860.0))] {
        let servers = servers.clone();
        let open = move |ctx: &egui::Context| {
            super::settings_page::open_at(ctx, "mcp");
            super::addons_page::preset(ctx, super::addons_page::Kind::Mcp, servers.clone(), false);
        };
        let mut h = harness(size, true, open, |_| {});
        for _ in 0..40 {
            h.run_steps(2);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        save(&mut h, name);
    }
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_questions() {
    let _gpu = gpu();
    for (name, fields) in [
        (
            "question-choice",
            r#""method":"select","title":"Which database should the blog use?\nThe notes are kept in it.","options":["SQLite, one file in the project, nothing to install","Postgres","Files only: each note stays a Markdown file in the posts folder, and the list is made again each time the blog starts, which is slower with many notes"]"#,
        ),
        (
            "question-limit",
            r#""method":"select","title":"This conversation has cost $5.02. Your limit is $5.00.","options":["Go on, up to $10.02","Stop here"]"#,
        ),
        ("question-text", r#""method":"input","title":"What is the blog's address?","placeholder":"https://…","timeout":60000"#),
    ] {
        let dark = name != "question-text";
        let mut h = harness(
            egui::vec2(1000.0, 640.0),
            dark,
            |_| {},
            |app| {
                let mut tab = working_tab(false);
                let line = format!(r#"{{"type":"extension_ui_request","id":"q",{fields}}}"#);
                tab.t.apply_event(&parse_line(line.as_bytes()).expect("a line").expect("an event"));
                app.ws.tabs = vec![tab];
            },
        );
        std::thread::sleep(pier::session::transcript::ARM_DELAY);
        h.run_steps(4);
        save(&mut h, name);
    }
}

/// Two models compared: the page that starts them, then side by side, with the question of what is kept.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_compare() {
    let _gpu = gpu();
    for (name, folder) in [("compare-new", env!("CARGO_MANIFEST_DIR")), ("compare-new-plan", "C:/work/blog")] {
        let setup = |app: &mut PierApp| {
            app.new_page = Some(super::new_page::NewPage {
                folder: Some(folder.into()),
                text: "Move the cart to the new payment page.".into(),
                model: Some("anthropic/claude-opus-5-5".into()),
                against: Some((Some("anthropic/claude-haiku-5-5".into()), Some("high".into()))),
                ..Default::default()
            });
        };
        let mut h = harness(egui::vec2(1200.0, 820.0), true, |_| {}, setup);
        for _ in 0..20 {
            h.run_steps(2);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        save(&mut h, name);
    }
    for (name, size) in [("compare", egui::vec2(1400.0, 820.0)), ("compare-narrow", egui::vec2(760.0, 820.0))] {
        let mut root = Default::default();
        let mut h = harness(size, true, |_| {}, |app| root = super::behaviour::compared(app, name));
        h.run_steps(5);
        save(&mut h, name);
        h.get_all_by_label("Keep this one").next().unwrap().click();
        for _ in 0..20 {
            h.run_steps(3);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        save(&mut h, &format!("{name}-keep"));
        drop(h);
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// A request to start later: the button under the box, its menu, and the settings' page, in the smallest window too.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_scheduled() {
    let _gpu = gpu();
    let new = |app: &mut PierApp| {
        app.schedule.tasks = super::schedule_view::samples();
        app.new_page = Some(super::new_page::NewPage {
            folder: Some(env!("CARGO_MANIFEST_DIR").into()),
            text: "Look for new versions of the packages".into(),
            ..Default::default()
        });
    };
    for (name, size) in [("later", egui::vec2(1200.0, 860.0)), ("later-small", egui::vec2(640.0, 760.0))] {
        let mut h = harness(size, true, |_| {}, new);
        h.run_steps(5);
        save(&mut h, name);
        h.get_by_label("Do it later").click();
        h.run_steps(30);
        h.get_by_label("Every week").click();
        h.run_steps(30);
        save(&mut h, &format!("{name}-menu"));
    }
    for (name, size) in [("scheduled", egui::vec2(1200.0, 760.0)), ("scheduled-narrow", egui::vec2(640.0, 760.0))] {
        let mut h = harness(size, true, page("scheduled"), |app| {
            app.settings_open = true;
            app.schedule.tasks = super::schedule_view::samples();
        });
        h.run_steps(30);
        save(&mut h, name);
    }
}

/// The Spending page: whole, light, and in the narrowest window.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_spending() {
    let _gpu = gpu();
    for (name, size, dark) in [
        ("spending", egui::vec2(1200.0, 1120.0), true),
        ("spending-light", egui::vec2(1200.0, 1120.0), false),
        ("spending-narrow", egui::vec2(640.0, 1120.0), true),
    ] {
        let mut h = harness(size, dark, page("spending"), |app| app.settings_open = true);
        if dark {
            let bar = h.get_by_label_contains("Day 26").rect().center();
            h.hover_at(bar);
            h.run_steps(60);
        }
        save(&mut h, name);
    }
}

/// The message box in its states, wide and narrow.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_composer() {
    let _gpu = gpu();
    let typed = |mut tab: Tab| {
        tab.input = "Skip the release build, the tests are enough".into();
        tab
    };
    for (name, tab) in [
        ("composer-empty", sample_tab(false)),
        ("composer-typed", typed(sample_tab(false))),
        ("composer-working", working_tab(false)),
        ("composer-steer", typed(working_tab(true))),
    ] {
        shoot(name, egui::vec2(1200.0, 700.0), true, |app| app.ws.tabs = vec![tab]);
    }
    for width in [560.0, 420.0, 320.0] {
        shoot(&format!("composer-{width}"), egui::vec2(width, 500.0), true, |app| app.ws.tabs = vec![typed(working_tab(true))]);
    }
    let mut menu = harness(egui::vec2(1200.0, 700.0), true, |_| {}, |app| app.ws.tabs = vec![working_tab(false)]);
    menu.get_by_label_contains("deepseek-v4.1-flash · Medium").click();
    menu.run_steps(4);
    save(&mut menu, "composer-model");
    let mut plus = harness(egui::vec2(1200.0, 700.0), true, |_| {}, |app| app.ws.tabs = vec![sample_tab(false)]);
    plus.get_by_label("Add to the message").click();
    plus.run_steps(4);
    save(&mut plus, "composer-plus");
    // The windows to film, in place of its rows.
    plus.get_by_label_contains("Film a window…").click();
    plus.run_steps(6);
    save(&mut plus, "composer-film-windows");
    shoot("composer-long", egui::vec2(1200.0, 700.0), true, |app| {
        let mut tab = sample_tab(false);
        tab.input = (1..40).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        app.ws.tabs = vec![tab];
    });
    shoot("composer-queue", egui::vec2(1200.0, 700.0), true, |app| {
        let mut tab = working_tab(false);
        tab.t.apply_event(
            &parse_line(br#"{"type":"queue_update","steering":["Skip the slow ones"],"followUp":["Then write the changelog"]}"#)
                .unwrap()
                .unwrap(),
        );
        tab.edit_queue();
        let cleared = br#"{"type":"response","command":"clear_queue","success":true,"data":{"steering":["Skip the slow ones"],"followUp":["Then write the changelog"]}}"#;
        tab.t.apply_event(&parse_line(cleared).unwrap().unwrap());
        app.ws.tabs = vec![tab];
    });
    let mut palette = harness(
        egui::vec2(1200.0, 700.0),
        true,
        |_| {},
        |app| {
            let mut tab = sample_tab(false);
            let commands = br#"{"type":"response","command":"get_commands","success":true,"data":{"commands":[{"name":"review","description":"Read the changes and say what is wrong","source":"prompt"},{"name":"release-notes","description":"Write them from the commits","source":"prompt"}]}}"#;
            tab.t.apply_event(&parse_line(commands).unwrap().unwrap());
            tab.input = "/re".into();
            app.ws.tabs = vec![tab];
        },
    );
    save(&mut palette, "composer-slash");
    let mut ring = harness(egui::vec2(1200.0, 700.0), true, |_| {}, |app| app.ws.tabs = vec![sample_tab(false)]);
    ring.get_by_label("Context 12%").click();
    ring.run_steps(4);
    save(&mut ring, "composer-summary");
    // Two accounts have the model: the button says which one answers.
    let listed = |provider: &str| pier::pi::config::Listed {
        provider: provider.into(),
        id: "claude-haiku-4-5".into(),
        context: "200K".into(),
        thinks: true,
        images: true,
    };
    super::catalog::show(vec![listed("anthropic"), listed("anthropic~work")]);
    let mut account = harness(
        egui::vec2(1200.0, 700.0),
        true,
        |_| {},
        |app| {
            let mut tab = working_tab(false);
            let state = br#"{"type":"response","command":"get_state","success":true,"data":{"sessionFile":"a.jsonl","model":{"id":"claude-haiku-4-5","name":"Claude Haiku 4.5","provider":"anthropic~work"},"thinkingLevel":"medium"}}"#;
            tab.t.apply_event(&parse_line(state).unwrap().unwrap());
            app.ws.tabs = vec![tab];
        },
    );
    account.get_by_label_contains("claude-haiku-4-5 · ").click();
    account.run_steps(4);
    save(&mut account, "composer-account");
}

/// The right column's five views, wide and narrow, empty and full.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_column() {
    let _gpu = gpu();
    let size = egui::vec2(1200.0, 640.0);
    let edited = |tab: &mut Tab, n: usize, path: &str, patch: &str| {
        for line in [
            format!(
                r#"{{"type":"message_update","assistantMessageEvent":{{"type":"toolcall_start","contentIndex":{n},"id":"e{n}","toolName":"edit"}}}}"#
            ),
            format!(
                r#"{{"type":"message_update","assistantMessageEvent":{{"type":"toolcall_end","contentIndex":{n},"toolCall":{{"id":"e{n}","name":"edit","arguments":{{"path":"{path}"}}}}}}}}"#
            ),
            format!(
                r#"{{"type":"tool_execution_end","toolCallId":"e{n}","toolName":"edit","isError":false,"result":{{"details":{{"patch":"{patch}"}}}}}}"#
            ),
        ] {
            tab.t.apply_event(&parse_line(line.as_bytes()).expect("a line").expect("an event"));
        }
    };
    let project = sample_project();
    let full = || {
        let mut tab = sample_tab(false);
        tab.folder.clone_from(&project);
        edited(
            &mut tab,
            20,
            "src/app/a_long_name_for_a_rust_file.rs",
            "@@ -1,2 +1,3 @@\\n fn main() {\\n-    old();\\n+    new();\\n+    more();\\n }",
        );
        edited(&mut tab, 21, "docs/changes.md", "@@ -0,0 +1,1 @@\\n+# Changes");
        edited(&mut tab, 22, "data/readers.csv", ""); // written whole, too long for a diff
        tab
    };
    let mut h = harness(size, true, |_| {}, |app| app.ws.tabs = vec![full(), sample_tab(true)]);
    save(&mut h, "column-overview");
    for (view, name) in [("Changes 4", "column-changes"), ("Files", "column-files"), ("Restore", "column-restore")] {
        h.get_by_role_and_label(egui::accesskit::Role::Tab, view).click();
        h.run_steps(4);
        save(&mut h, name);
    }
    h.get_by_role_and_label(egui::accesskit::Role::Tab, "Changes 4").click();
    h.run_steps(4);
    h.get_by_label("a_long_name_for_a_rust_file.rs").click();
    h.run_steps(4);
    save(&mut h, "column-changes-open");
    let mut none = harness(size, true, |_| {}, |app| app.ws.tabs = vec![Tab::offline("C:/work/blog")]);
    save(&mut none, "column-nothing");
    none.get_by_role_and_label(egui::accesskit::Role::Tab, "Changes").click();
    none.run_steps(4);
    save(&mut none, "column-changes-none");
    // A long conversation pointed at: its bar, and a mark for each of the user's messages.
    let mut long = harness(size, true, |_| {}, |app| app.ws.tabs = vec![long_tab(6)]);
    long.hover_at(egui::pos2(560.0, 300.0));
    long.run_steps(4);
    save(&mut long, "scroll-marks");
    let mut git = harness(egui::vec2(1200.0, 900.0), true, |_| {}, |app| app.ws.tabs = vec![Tab::offline(env!("CARGO_MANIFEST_DIR"))]);
    git.get_by_role_and_label(egui::accesskit::Role::Tab, "Git").click();
    for _ in 0..20 {
        git.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    save(&mut git, "column-git");
}

/// "Find what broke it", from the row to the message found.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_find() {
    let _gpu = gpu();
    use pier::find::{End, How, Progress, Search};
    let size = egui::vec2(1200.0, 700.0);
    let how = |look| How { command: if look { "npm run dev" } else { "npm test" }.into(), look };
    let said = "  1) login keeps the user signed in\n\n  AssertionError: expected 401 to equal 200\n      at test/login.test.js:14:10\n\n1 failing";
    let points = || -> Vec<(String, String)> {
        ["Set up the project", "Add a login page", "Make the session last a week, and tidy up the way it is kept", "Change the colours"]
            .map(|m| (m.to_owned(), m.to_owned()))
            .into()
    };
    let trying =
        || Progress { before: Some(1), tries: 3, running: true, said: "Local: http://localhost:5173/".into(), ..Default::default() };
    let files = vec![("src/session.js".to_owned(), 24, 9), ("src/login/page_with_a_long_name_for_a_file.js".to_owned(), 3, 1)];
    let states = [
        ("find-trying", how(false), Progress { said: String::new(), ..trying() }),
        ("find-look", how(true), trying()),
        (
            "find-found",
            how(false),
            Progress { end: Some(End::Broken { at: 2, files, said: said.into(), missing: vec![] }), ..Default::default() },
        ),
        (
            "find-never",
            how(false),
            Progress { end: Some(End::Never { said: said.into(), missing: vec!["data/".into()] }), ..Default::default() },
        ),
    ];
    let shot = |dark: bool, name: &str, state: Option<(How, Progress)>| {
        let mut h = harness(
            size,
            dark,
            |_| {},
            |app| {
                let mut tab = sample_tab(false).with_points(&points());
                tab.finding = state.map(|(how, progress)| Search::at(how, points(), progress).0);
                app.ws.tabs = vec![tab];
            },
        );
        h.get_by_role_and_label(egui::accesskit::Role::Tab, "Restore").click();
        h.run_steps(4);
        if name == "find-ask" {
            h.get_by_label("Find what broke it").click();
            h.run_steps(6);
        }
        save(&mut h, name);
    };
    shot(true, "find-row", None);
    shot(true, "find-ask", None);
    for (name, how, progress) in states {
        shot(name != "find-found", name, Some((how, progress)));
    }
}

/// The project's check under a conversation, and its row in the project's settings.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_check() {
    use pier::workspace::check::{Check, Report};
    let _gpu = gpu();
    let said = "  1) login keeps the user signed in\n\n  AssertionError: expected 401 to equal 200\n      at test/login.test.js:14:10\n\n1 failing";
    let report = |passed| Some(Report { command: "npm test".into(), passed, said: said.into(), took: std::time::Duration::from_secs(12) });
    let states = [
        ("check-running", Check::at(Some("npm test"), None)),
        ("check-passed", Check::at(None, report(Ok(true)))),
        ("check-failed", Check::at(None, report(Ok(false)))),
        ("check-unknown", Check::at(None, report(Err("the command did not end after 10 minutes".into())))),
    ];
    for (name, check) in states {
        let mut h = harness(
            egui::vec2(1000.0, 700.0),
            name != "check-failed",
            |_| {},
            |app| {
                let mut tab = sample_tab(false);
                if name == "check-passed" {
                    let asked = format!("The project's check failed: `npm test`\n\n````\n{said}\n````\n\nFix it.");
                    let answer = "The session was read before it was saved: the save now comes first.";
                    for line in [
                        serde_json::json!({"type": "message_start", "message": {"role": "user", "content": asked}}),
                        serde_json::json!({"type": "message_start", "message": {"role": "assistant", "content": []}}),
                        serde_json::json!({"type": "message_update", "assistantMessageEvent": {"type": "text_start", "contentIndex": 0}}),
                        serde_json::json!({"type": "message_update", "assistantMessageEvent": {"type": "text_end", "contentIndex": 0, "content": answer}}),
                        serde_json::json!({"type": "agent_settled"}),
                    ] {
                        tab.t.apply_event(&parse_line(line.to_string().as_bytes()).unwrap().unwrap());
                    }
                }
                tab.check = check;
                app.ws.tabs = vec![tab];
            },
        );
        save(&mut h, name);
    }
}

/// Every settings page in the smallest window: nothing may run past its edge.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn narrow() {
    let _gpu = gpu();
    let mut h = harness(egui::vec2(super::MIN_SIZE[0], 900.0), true, |_| {}, |app| app.settings_open = true);
    for (key, ..) in super::settings_page::PAGES {
        page(key)(&h.ctx);
        h.run_steps(3);
        std::thread::sleep(std::time::Duration::from_millis(150)); // what it reads on a thread
        h.run_steps(3);
        save(&mut h, &format!("narrow-{key}"));
    }
    drop(h);
    let size = egui::vec2(super::MIN_SIZE[0], 1150.0);
    shoot_on(
        "narrow-project",
        size,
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
    shoot("narrow-conversation", size, true, tabs(true));
    for (width, name) in [(1200.0, "file-head"), (640.0, "narrow-file"), (430.0, "narrowest-file")] {
        shoot(name, egui::vec2(width, 700.0), true, |app| {
            let folder = sample_project();
            app.ws.tabs = vec![Tab::offline(&folder.to_string_lossy())];
            app.files = vec![super::files_view::FilePage::open(folder.join("README.md"), folder, None)];
            app.show_file(0);
        });
    }
    shoot("narrow-review", size, false, |app| {
        app.ws.tabs = vec![sample_tab(true)];
        app.review = Some(app.ws.tabs[0].id);
    });
    shoot("narrow-new", size, true, |app| {
        app.ws.recent.push("C:/work/a-project-with-a-rather-long-name".into());
        app.open_new_page(None);
    });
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
    steps.get_all_by_label_contains("Thought once").last().unwrap().click();
    // Until the list has settled (it sticks to the bottom as it grows), or the next click lands on another line.
    steps.run_steps(10);
    steps.get_all_by_label_contains("1 sentence").last().unwrap().click();
    steps.run_steps(3);
    save(&mut steps, "steps-open");
    steps.get_by_label("Show changes").click();
    steps.run_steps(10);
    save(&mut steps, "steps-changes");
    shoot("compare-conversation", egui::vec2(1456.0, 916.0), true, tabs(false));
    shoot("compare-new", egui::vec2(1456.0, 916.0), true, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    shoot_on("compare-settings", egui::vec2(1456.0, 916.0), true, page("conversations"), |app| app.settings_open = true);
    shoot_on("compare-palette", egui::vec2(1456.0, 916.0), true, super::palette::open, tabs(false));
    shoot_on("palette-projects", egui::vec2(1200.0, 820.0), true, super::palette::open, |app| {
        app.ws.recent = vec!["C:/work/blog".into(), "C:/work/api".into()];
        app.ws.browser.sessions = super::palette::saved_samples();
    });
    let mut actions = harness(egui::vec2(1456.0, 916.0), true, super::palette::open, tabs(false));
    actions.event(egui::Event::Text("con".into()));
    actions.run_steps(3);
    save(&mut actions, "palette-actions");
    shoot("conversation-light", egui::vec2(1200.0, 820.0), false, tabs(true));
    // The inspector's Changes tab, beside the conversation that edited a file.
    shoot_on("inspector-changes", egui::vec2(1200.0, 820.0), true, super::info::choose_changes, tabs(true));
    // The Changes page of the conversation that edited a file.
    shoot("review-page", egui::vec2(1200.0, 820.0), true, |app| {
        tabs(true)(app);
        let tab = app.ws.tabs.iter().find(|t| super::info::touched(&t.folder, t.t.entries()).iter().any(|f| !f.diffs.is_empty()));
        app.review = tab.map(|t| t.id);
        if let Some(i) = app.ws.tabs.iter().position(|t| Some(t.id) == app.review) {
            app.ws.active = i;
        }
    });
    shoot("conversation-narrow", egui::vec2(640.0, 820.0), true, tabs(true));
    // Pier's own repository, for its branches: the worktree chosen, and its menu.
    let mut tree = harness(
        egui::vec2(1200.0, 820.0),
        true,
        |_| {},
        |app| {
            app.new_page = Some(super::new_page::NewPage {
                folder: Some(env!("CARGO_MANIFEST_DIR").into()),
                worktree: Some("main".into()),
                ..Default::default()
            });
        },
    );
    // Read in the background.
    for _ in 0..50 {
        tree.run_steps(2);
        if tree.query_by_label("New worktree").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    save(&mut tree, "new-worktree");
    tree.get_by_label("New worktree").click();
    tree.run_steps(4);
    save(&mut tree, "new-worktree-menu");
    shoot("new-first-launch", egui::vec2(1200.0, 820.0), true, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    // The conversations open when Pier stopped, one click away.
    shoot("new-last-time", egui::vec2(1200.0, 820.0), true, |app| {
        app.ws.recent = vec!["C:/work/blog".into()];
        app.ws.last_time = ["a", "b", "c"].map(|n| ("C:/work/blog".into(), n.into())).into();
    });
    shoot("new-with-tabs", egui::vec2(1200.0, 820.0), false, |app| {
        tabs(true)(app);
        app.new_page = Some(Default::default());
    });
    // The presets over the models, under the model's button (as presets.json has them on this PC); then one picked.
    let mut presets = harness(egui::vec2(1200.0, 820.0), true, |_| {}, |app| app.ws.recent = vec!["C:/work/blog".into()]);
    presets.get_by_label("Default model").click();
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
    // Nothing chosen: the projects to work in, with what waits in them; one chosen: what there is to do there.
    let mut none = harness(
        egui::vec2(1200.0, 820.0),
        true,
        |_| {},
        |app| {
            app.ws.recent = vec![env!("CARGO_MANIFEST_DIR").into(), "C:/work/blog".into(), "C:/work/api".into()];
            app.new_page = Some(super::new_page::NewPage {
                folder: Some(pier::recent::no_folder()),
                preset: Some(pier::presets::Preset {
                    name: "Read-only review".into(),
                    cwd: None,
                    model: None,
                    thinking: None,
                    tools: None,
                    append_system_prompt: None,
                }),
                ..Default::default()
            });
        },
    );
    for _ in 0..30 {
        none.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    save(&mut none, "new-no-folder");
    none.get_by_label("Work in pier").click();
    for _ in 0..30 {
        none.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    save(&mut none, "new-project");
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
        app.sidebar_hidden = true;
    });
    // The list folded: the projects with conversations open, under the rail's buttons.
    shoot("rail-folded", egui::vec2(1000.0, 600.0), true, |app| {
        tabs(true)(app);
        app.sidebar_hidden = true;
        app.ws.recent.push("C:/work/notes".into());
    });
}

/// The settings, the menus open and the hover help.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_settings() {
    let _gpu = gpu();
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
    open.get_by_label("Never").click();
    open.run_steps(3);
    save(&mut open, "dropdown-open");
    let mut limit = harness(egui::vec2(1200.0, 1160.0), true, page("spending"), |app| {
        app.settings_open = true;
        app.settings.conversation_limit = 5.0;
    });
    limit.get_by_label("$5").click();
    limit.run_steps(3);
    limit.get_all_by_role(egui::accesskit::Role::TextInput).last().expect("the menu's").focus();
    limit.run_steps(1);
    limit.event(egui::Event::Text("7,5".into()));
    limit.run_steps(3);
    save(&mut limit, "menu-limit");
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
    // The themes' list, each with its colours, another one tried on the window; then the backdrops'.
    for (name, dark, value) in [("menu-theme", true, "Pier"), ("menu-theme-light", false, "Pier"), ("menu-backdrop", true, "Aurora")] {
        let mut list = harness(egui::vec2(1200.0, 820.0), dark, page("appearance"), |app| app.settings_open = true);
        list.get_by_role_and_label(egui::accesskit::Role::ComboBox, value).click();
        list.run_steps(3);
        for _ in 0..3 {
            list.key_press(egui::Key::ArrowDown);
            list.run_steps(2);
        }
        save(&mut list, name);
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
        let at = egui::pos2(500.0, 286.0);
        super::behaviour::click_at(&mut folders, at);
        folders.run_steps(3);
        if !typed.is_empty() {
            folders.event(egui::Event::Text(typed.to_owned()));
            folders.run_steps(3);
        }
        save(&mut folders, name);
    }
    // Hover help: beside a rail icon with its keys, under a button with its key, at the pointer along a row.
    for (name, at) in [("tip-rail", egui::pos2(30.0, 28.0)), ("tip-allow", egui::pos2(766.0, 676.0)), ("tip-row", egui::pos2(150.0, 66.0))]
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
    for name in ["conversations", "models", "approvals", "spending", "skills", "advanced"] {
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
    shoot_on("settings-models-roles", egui::vec2(1200.0, 1000.0), true, page("models"), |app| app.settings_open = true);
    shoot_on("settings-models-roles-narrow", egui::vec2(640.0, 1000.0), true, page("models"), |app| app.settings_open = true);
    // An account's menu, the providers to add, then one chosen: its key to paste.
    let mut models = harness(egui::vec2(1200.0, 1000.0), true, page("models"), |app| app.settings_open = true);
    models.get_by_label("Change Anthropic (work)").click();
    models.run_steps(3);
    save(&mut models, "models-account-menu");
    models.get_by_label("Rename…").click();
    models.run_steps(3);
    models.event(egui::Event::Text(" 2".into()));
    models.run_steps(2);
    save(&mut models, "models-rename");
    models.key_press(egui::Key::Enter);
    models.run_steps(4);
    let _renamed = models.get_by_label("Anthropic (work 2)");
    models.get_by_label("Add a provider").click();
    models.run_steps(3);
    save(&mut models, "models-add-menu");
    models.event(egui::Event::Text("mistral".into()));
    models.run_steps(2);
    models.key_press(egui::Key::Enter);
    models.run_steps(3);
    save(&mut models, "models-add-key");
    // Named and its key pasted, in this preview's own folder.
    let name = models.get_all_by_role(egui::accesskit::Role::TextInput).last().expect("the name's field").rect();
    models.hover_at(name.center());
    models.drag_at(name.center());
    models.drop_at(name.center());
    models.run_steps(2);
    models.event(egui::Event::Text("perso".into()));
    models.run_steps(2);
    let key = models.get_all_by_role(egui::accesskit::Role::PasswordInput).next().expect("the key's field").rect();
    models.drag_at(key.center());
    models.drop_at(key.center());
    models.run_steps(2);
    models.event(egui::Event::Text("x".into()));
    models.run_steps(2);
    models.key_press(egui::Key::Enter);
    models.run_steps(4);
    let _named = models.get_by_label("Mistral (perso)");
    save(&mut models, "models-named");
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_trust() {
    let _gpu = gpu();
    // Pi's folder and a project of their own: the user's real files are not read or changed.
    let dir = std::env::temp_dir().join("pier-preview-trust");
    let (agent, project) = (dir.join("agent"), dir.join("blog"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::create_dir_all(project.join(".pi")).unwrap();
    std::fs::write(project.join(".pi/mcp.json"), r#"{"mcpServers":{"docs":{"command":"npx","args":["-y","docs-mcp"]}}}"#).unwrap();
    // SAFETY: an ignored test run alone; nothing else reads the environment meanwhile.
    unsafe { std::env::set_var("PI_CODING_AGENT_DIR", &agent) };
    // What Pi skips is looked at on a thread.
    let looked = |h: &mut egui_kittest::Harness| {
        h.run_steps(3);
        std::thread::sleep(std::time::Duration::from_millis(300));
        h.run_steps(3);
    };
    let setup = |app: &mut super::PierApp| {
        app.settings_open = true;
        app.ws.recent = vec![project.clone()];
    };
    let mut servers = harness(egui::vec2(1200.0, 700.0), true, page("mcp"), setup);
    servers.get_by_label("Everywhere").click();
    servers.run_steps(3);
    servers.get_by_label("blog").click();
    looked(&mut servers);
    save(&mut servers, "addons-trust");
    let known = project.clone();
    let on_project = move |ctx: &egui::Context| {
        super::projects_page::edit(ctx, &known);
        page("projects")(ctx);
    };
    let mut its_page = harness(egui::vec2(820.0, 1150.0), true, on_project, setup);
    looked(&mut its_page);
    save(&mut its_page, "project-trust");
    assert!(!agent.join("trust.json").exists(), "nothing is trusted by itself");
    servers.get_by_label("Trust").click();
    looked(&mut servers);
    assert!(servers.query_by_label("Trust").is_none());
    assert!(std::fs::read_to_string(agent.join("trust.json")).unwrap().contains("blog"));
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

/// Stops unless the `gh` first on the PATH is a pretend one: the real one says where it comes from, and would act on the
/// user's account.
fn only_pretend_gh() {
    let said = pier::command::quiet_command("gh").arg("--version").output().expect("a pretend gh on the PATH");
    assert!(!String::from_utf8_lossy(&said.stdout).contains("github.com/cli"), "never with the user's own gh");
}

/// The Git view of the project at `folder`, read.
fn git_view_of(folder: &std::path::Path) -> Harness<'static> {
    let folder = folder.to_string_lossy().into_owned();
    let mut h = harness(egui::vec2(1300.0, 620.0), true, |_| {}, move |app| app.ws.tabs = vec![Tab::offline(&folder)]);
    h.get_by_label("Git").click();
    wait_for(&mut h, "Not committed");
    h
}

/// Leaves git the time to answer: until `label` shows.
fn wait_for(h: &mut Harness<'_>, label: &str) {
    wait_until(h, label, |h| h.query_by_label(label).is_some());
}

fn wait_until(h: &mut Harness<'_>, what: &str, done: impl Fn(&Harness<'_>) -> bool) {
    for _ in 0..200 {
        h.run_steps(2);
        if done(h) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("no {what}");
}

/// A conversation's own copy of a project: merge it, or discard it once told what is lost.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_git_copy() {
    let _gpu = gpu();
    let root = std::env::temp_dir().join(format!("pier-preview-copy-{}", std::process::id()));
    let project = agents_worktree_tab(&root).folder.clone();
    let at = pier::git::new_worktree(&root.join("pier/worktrees"), &project, "Fix the login page", "main").unwrap();
    std::fs::write(at.join("src/login.rs"), "pub fn login() {}\n").unwrap();
    pier::git::commit_all(&at, "Login: ask again after a wrong password").unwrap();
    std::fs::write(at.join("src/config.rs"), "pub fn read() {}\n").unwrap();
    std::fs::write(at.join("notes.md"), "notes\n").unwrap();
    let folder = at.to_string_lossy().into_owned();
    let (mut h, app) = harness_app(
        Harness::builder(),
        1.0,
        egui::vec2(1300.0, 620.0),
        true,
        |_| {},
        |app| {
            app.ws.tabs = vec![Tab::offline(&folder)];
            app.ws.recent = vec![at.clone(), project.clone()];
        },
    );
    h.get_by_label("Git").click();
    wait_for(&mut h, "Discard copy…");
    save(&mut h, "git-copy");
    let branch = h.get_all_by_label("pier/fix-the-login-page").last().unwrap().rect().center();
    super::behaviour::click_at(&mut h, branch);
    h.run_steps(20);
    save(&mut h, "git-copy-branches");
    h.key_press(egui::Key::Escape);
    h.run_steps(20);
    h.get_by_label("Discard copy…").click();
    h.run_steps(8);
    save(&mut h, "git-copy-discard");
    // A program has a file of it open: nothing is deleted, and the sidebar says why.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(at.join("notes.md")).unwrap();
        h.get_by_label("Discard").click();
        wait_until(&mut h, "Not discarded", |h| h.query_by_label_contains("Not discarded").is_some());
        save(&mut h, "git-copy-kept");
        assert!(app.borrow().ws.tabs.is_empty() && at.join("src/config.rs").exists());
        drop(held);
        app.borrow_mut().ws.tabs = vec![Tab::offline(&folder)];
        app.borrow_mut().new_page = None;
        wait_for(&mut h, "Discard copy…");
        h.get_by_label("Discard copy…").click();
        h.run_steps(8);
    }
    h.get_by_label("Discard").click();
    wait_until(&mut h, "end of the discard", |_| !app.borrow().ws.recent.contains(&at));
    assert!(app.borrow().ws.tabs.is_empty() && !at.exists() && project.join("src/config.rs").exists());
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

/// The review of what is not committed: before, with remarks, with none, failed; then in the smallest window.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_changes_review() {
    use pier::review::{Remark, Review};
    let _gpu = gpu();
    let root = std::env::temp_dir().join(format!("pier-preview-review-{}", std::process::id()));
    let project = agents_worktree_tab(&root).folder.clone();
    std::fs::write(project.join("notes.md"), "notes\n").unwrap();
    let folder = project.to_string_lossy().into_owned();
    let (mut h, _app) =
        harness_app(Harness::builder(), 1.0, egui::vec2(1300.0, 760.0), true, |_| {}, |app| app.ws.tabs = vec![Tab::offline(&folder)]);
    h.get_by_label("Git").click();
    wait_for(&mut h, "Find mistakes");
    save(&mut h, "review-before");
    let at = pier::git::read(&project).unwrap().unwrap().root;
    let on = |path: &str, line, text: &str| Remark { at: Some((path.into(), line)), text: text.into() };
    let mut review = Review {
        remarks: vec![
            on(
                "src/cart.rs",
                Some(42),
                "`somme = 1` fausse chaque total de 1, m\u{ea}me pour une liste vide. Pars de `somme = 0`, ou `return sum(prix)`.",
            ),
            on("src/a-folder-with-a-long-name/discounts.rs", Some(7), "A code used twice counts twice. Check it before adding it."),
            on(".env", None, "Its name says it may hold passwords or keys, and it would be committed. The model did not read it."),
        ],
        model: "anthropic/claude-haiku-5-5".into(),
        cost: 0.012,
        unread: vec!["Cargo.lock".into()],
    };
    super::review_view::ended(&at, Ok(review.clone()));
    h.run_steps(20);
    save(&mut h, "review-remarks");
    review.remarks.clear();
    super::review_view::ended(&at, Ok(review));
    h.run_steps(20);
    save(&mut h, "review-none");
    super::review_view::ended(&at, Err("Your credit balance is too low to access the API.".into()));
    h.run_steps(20);
    save(&mut h, "review-failed");
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

/// The folder menu's projects on GitHub: listed, one found, an address pasted, one downloaded. Needs the pretend `gh` of
/// `preview_pull_request`.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_from_github() {
    only_pretend_gh();
    let _gpu = gpu();
    let root = std::env::temp_dir().join(format!("pier-preview-github-{}", std::process::id()));
    std::fs::create_dir_all(root.join("shop")).unwrap();
    let recent = vec![root.join("shop")];
    let (mut h, app) =
        harness_app(Harness::builder(), 1.0, egui::vec2(1200.0, 820.0), true, |_| {}, move |app| app.ws.recent = recent.clone());
    let open = |h: &mut Harness<'_>| {
        h.get_all_by_label("shop").last().unwrap().click();
        h.run_steps(4);
        save(h, "github-menu");
        h.get_by_label("From GitHub…").click();
        wait_for(h, "acme/blog");
        h.run_steps(10);
    };
    open(&mut h);
    save(&mut h, "github-projects");
    h.event(egui::Event::Text("https://gitlab.com/acme/site".into()));
    h.run_steps(6);
    save(&mut h, "github-address");
    for _ in 0..28 {
        h.key_press(egui::Key::Backspace);
    }
    h.event(egui::Event::Text("blo".into()));
    h.run_steps(6);
    save(&mut h, "github-found");
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    save(&mut h, "github-downloading");
    wait_until(&mut h, "project", |_| app.borrow().new_page.as_ref().is_some_and(|p| p.folder.as_deref() == Some(&root.join("blog"))));
    h.run_steps(20);
    save(&mut h, "github-downloaded");
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

/// The branch's pull request: the button, what it says, then the one opened. Needs a pretend `gh` first on PATH, signed in to
/// github.com, that opens nothing.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_pull_request() {
    use pier::git::git;
    only_pretend_gh();
    let _gpu = gpu();
    let root = std::env::temp_dir().join(format!("pier-preview-pull-{}", std::process::id()));
    let repo = agents_worktree_tab(&root).folder.clone();
    let server = root.join("server").to_string_lossy().into_owned();
    git(&repo, &["init", "-q", "--bare", &server]).unwrap();
    for args in [
        &["remote", "add", "origin", "https://github.com/acme/blog.git"][..],
        &["remote", "set-url", "--push", "origin", &server],
        &["push", "-q", "origin", "main"],
        &["checkout", "-qb", "pier/fix-the-login"],
        &["commit", "--allow-empty", "-qm", "Login: ask again after a wrong password"],
        &["commit", "--allow-empty", "-qm", "Say why the login failed, in the user's language and not the server's"],
    ] {
        git(&repo, args).unwrap();
    }
    std::fs::write(repo.join("notes.md"), "notes\n").unwrap();
    let mut h = git_view_of(&repo);
    wait_for(&mut h, "Pull request");
    save(&mut h, "pull-request");
    h.get_by_label("Pull request").click();
    h.run_steps(20);
    save(&mut h, "pull-request-form");
    h.get_by_label("Create").click();
    wait_for(&mut h, "#12 Fix the login");
    h.run_steps(20);
    save(&mut h, "pull-request-opened");
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

/// A commit opened from the history: its message, its files and their lines.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_commit_page() {
    use pier::git::git;
    let _gpu = gpu();
    let root = std::env::temp_dir().join(format!("pier-preview-commit-page-{}", std::process::id()));
    let repo = agents_worktree_tab(&root).folder.clone();
    std::fs::write(repo.join("src/config.rs"), "/// Read once, at the start.\npub fn read() -> Config {\n    Config::default()\n}\n")
        .unwrap();
    std::fs::write(repo.join("logo.png"), b"\0\x01").unwrap();
    git(&repo, &["add", "-A"]).unwrap();
    git(&repo, &["commit", "-qm", "Read the config in one place", "-m", "It was read by each page, and two of them did not agree."])
        .unwrap();
    git(&repo, &["tag", "v0.2.0"]).unwrap();
    std::fs::write(repo.join("notes.md"), "notes\n").unwrap();
    let mut h = git_view_of(&repo);
    h.get_by_role_and_label(egui::Role::Button, "Read the config in one place").hover();
    h.run_steps(20);
    save(&mut h, "git-history");
    h.get_by_role_and_label(egui::Role::Button, "Read the config in one place").click();
    wait_for(&mut h, "Fold all");
    h.run_steps(20);
    save(&mut h, "git-commit-page");
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

/// Files to commit: the line under them, then with its message.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_git_commit() {
    let _gpu = gpu();
    let root = std::env::temp_dir().join(format!("pier-preview-commit-{}", std::process::id()));
    let tab = agents_worktree_tab(&root);
    std::fs::write(tab.folder.join("src/config.rs"), "pub fn read() {}\n").unwrap();
    std::fs::write(tab.folder.join("notes.md"), "notes\n").unwrap();
    let mut h = git_view_of(&tab.folder);
    save(&mut h, "git-commit-empty");
    h.get_by_role(egui::Role::TextInput).focus();
    h.run_steps(2);
    h.get_by_role(egui::Role::TextInput).type_text("Read the config in one place");
    h.run_steps(4);
    save(&mut h, "git-commit");
    h.key_press(egui::Key::Enter);
    wait_for(&mut h, "nothing");
    save(&mut h, "git-commit-done");
    assert_eq!(pier::git::read(&tab.folder).unwrap().unwrap().commits[0].subject, "Read the config in one place");
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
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
        |ctx| super::search::open_with(ctx, SEARCHED.load(std::sync::atomic::Ordering::Relaxed), "release", usize::MAX),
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
    // The branches under their short button: the field to start one is not cut.
    let branch = pier::git::git(std::path::Path::new(env!("CARGO_MANIFEST_DIR")), &["branch", "--show-current"]).expect("a branch");
    git.get_all_by_label(branch.trim()).next().expect("the branch").click();
    git.run_steps(6);
    save(&mut git, "git-branches");
    git.key_press(egui::Key::Escape);
    git.run_steps(4);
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
        let id = app.browsers.open("localhost:5173");
        app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, id]));
    });
    // Pi asks for a gesture on a site: what the user may allow at once; then what waits, from the rail.
    let mut site = harness(
        egui::vec2(1400.0, 820.0),
        true,
        |_| {},
        |app| {
            in_project(app);
            super::behaviour::asked_on(&mut app.ws.tabs[0], "a", &["shop.example"]);
        },
    );
    std::thread::sleep(std::time::Duration::from_millis(700));
    site.run_steps(4);
    site.get_by_label("Allow site").click();
    site.run_steps(40);
    save(&mut site, "browser-site");
    site.key_press(egui::Key::Escape);
    site.run_steps(20);
    site.get_by_role_and_label(egui::accesskit::Role::Button, "Waiting for you").click();
    site.run_steps(40);
    save(&mut site, "rail-waiting");
    // Pi's page, taken by the user.
    super::browser::pause(true);
    shoot("browser-paused", egui::vec2(1400.0, 820.0), true, |app| {
        in_project(app);
        for line in [
            r#"{"type":"agent_start"}"#,
            r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"c1","toolName":"mcp__pier_browser__browser_click"}}"#,
        ] {
            app.ws.tabs[0].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
        }
        let id = app.browsers.open("localhost:5173");
        app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, id]));
    });
    super::browser::pause(false);
    // The help of a pane's head, under its title.
    let mut head = harness(
        egui::vec2(1400.0, 820.0),
        true,
        |_| {},
        |app| {
            in_project(app);
            let id = app.browsers.open("localhost:5173");
            app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, id]));
        },
    );
    head.hover_at(egui::pos2(712.0, 68.0));
    head.run_steps(40);
    save(&mut head, "tip-pane-head");
    // The same, narrow: the bar keeps the address, the page stays in its pane.
    shoot("browser-narrow", egui::vec2(900.0, 700.0), true, |app| {
        in_project(app);
        let id = app.browsers.open("localhost:5173");
        app.panes = Some(super::panes::Preset::Columns.build(&[app.ws.tabs[0].id, id]));
    });
    let empty = project.join("docs").join("empty.txt");
    // Opened at a line Pi named, then Ctrl+F in it.
    let main = project.join("src/main.rs");
    let mut line = harness(egui::vec2(1300.0, 820.0), true, |_| {}, in_project);
    super::files_view::request_line(&line.ctx, main, Some(6));
    line.run_steps(4);
    save(&mut line, "file-line");
    line.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    line.run_steps(2);
    line.event(egui::Event::Text("post".into()));
    line.run_steps(4);
    save(&mut line, "file-search");
    shoot_on("file-empty", egui::vec2(1300.0, 820.0), true, move |ctx| super::files_view::request(ctx, empty.clone(), None), in_project);
    let readme = project.join("README.md");
    shoot_on(
        "file-markdown-source",
        egui::vec2(1300.0, 820.0),
        true,
        move |ctx| super::files_view::request(ctx, readme.clone(), Some(super::files_view::Mode::Source)),
        in_project,
    );
    // A selection through a table, and its Copy under the pointer.
    let readme = project.join("README.md");
    let open = move |ctx: &egui::Context| super::files_view::request(ctx, readme.clone(), None);
    let mut table = harness(egui::vec2(1300.0, 820.0), true, open, in_project);
    table.run_steps(10);
    let (from, to) = (table.get_by_label_contains("The worker wrote").rect(), table.get_by_label("pier/worker-mxnw02qn1").rect());
    table.drag_at(from.left_top() + egui::vec2(60.0, 8.0));
    table.run_steps(2);
    for y in [0.3, 0.6, 1.0] {
        table.hover_at(from.left_top().lerp(to.center(), y));
        table.run_steps(2);
    }
    save(&mut table, "table-selected");
    // Settings › MCP servers: the registry's servers in a list, then one's sheet before it is installed.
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
        "addons-sheet",
        egui::vec2(1300.0, 860.0),
        true,
        |ctx| {
            super::settings_page::open_at(ctx, "mcp");
            super::addons_page::preset(ctx, super::addons_page::Kind::Mcp, servers(), true);
        },
        |_| {},
    );
    shoot_on(
        "addons-unread",
        egui::vec2(1300.0, 860.0),
        true,
        |ctx| {
            super::settings_page::open_at(ctx, "skills");
            super::addons_page::preset(ctx, super::addons_page::Kind::Skills, servers(), false);
            super::addons_page::preset_unread(super::addons_page::Kind::Skills, "GitHub: too many questions, try later");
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
        super::behaviour::click_at(&mut clicked, at);
        clicked.run_steps(4);
        save(&mut clicked, "image-viewer-clicked");
    }
    // The New conversation page with a picture and a file for its first message, another picture on its way.
    shoot("new-attached", egui::vec2(1100.0, 700.0), true, |app| {
        let mut preparing = pier::attach::Preparing::default();
        preparing.add(|| {
            loop {
                std::thread::park();
            }
        });
        let picture = sunset();
        let (w, h) = picture.dimensions();
        let image = pier::attach::Image::from_rgba(w, h, picture.as_raw()).unwrap();
        let file = pier::attach::Attached::new(std::path::Path::new("C:/work/blog/notes.md"), std::path::Path::new("C:/work/blog"), false);
        app.ws.recent = vec!["C:/work/blog".into()];
        app.new_page = Some(super::new_page::NewPage {
            folder: Some("C:/work/blog".into()),
            images: vec![image],
            preparing,
            attached: vec![file],
            ..Default::default()
        });
    });
    // A dictation, from the download to the words; the last ones in the smallest window.
    use pier::voice::{Talking, Voice};
    type Shot = (&'static str, f32, fn() -> Voice);
    let voices: [Shot; 6] = [
        ("ask", 1100.0, || Voice::Ask),
        ("listening", 1100.0, || Voice::Talking(heard(false))),
        ("writing", 1100.0, || Voice::Talking(heard(true))),
        ("ask-small", 640.0, || Voice::Ask),
        ("listening-small", 640.0, || Voice::Talking(heard(false))),
        ("failed-small", 640.0, || {
            Voice::Failed("The microphone gave only silence. Check it in Windows' settings: Sound, then Privacy, Microphone.".into())
        }),
    ];
    fn heard(writing: bool) -> Talking {
        let talking = Talking::by(|_, _, level| {
            level.store(300, std::sync::atomic::Ordering::Relaxed);
            loop {
                std::thread::park();
            }
        });
        if writing {
            talking.finish();
        }
        talking
    }
    for (name, width, voice) in voices {
        shoot(&format!("dictation-{name}"), egui::vec2(width, 700.0), true, move |app| {
            tabs(true)(app);
            app.ws.active = 1;
            app.ws.tabs[1].preparing.voice = Some(voice());
        });
    }
    // A window being filmed, over the editor; then its pictures.
    shoot("composer-filming", egui::vec2(1100.0, 700.0), true, |app| {
        tabs(true)(app);
        app.ws.active = 1;
        app.ws.tabs[1].preparing.film(pier::film::Filming::by("A long page title that says a lot about its site - Browser".into(), |_| {
            loop {
                std::thread::park();
            }
        }));
    });
    shoot("composer-filmed", egui::vec2(1100.0, 700.0), true, |app| {
        tabs(true)(app);
        app.ws.active = 1;
        let picture = image::DynamicImage::ImageRgba8(sunset()).to_rgb8();
        app.ws.tabs[1].images = [0.0, 1.62, 1.63, 1.65, 3.2]
            .map(|at| {
                let moment = pier::film::Moment { title: "Snake".into(), at };
                pier::attach::Image::from_film(picture.width(), picture.height(), picture.as_raw(), moment).unwrap()
            })
            .into();
    });
    // The same sent: their times under them, not the line Pi reads.
    for (name, width, dark) in [("film-sent", 1100.0, true), ("film-sent-narrow-light", 700.0, false)] {
        shoot(name, egui::vec2(width, 700.0), dark, |app| {
            tabs(dark)(app);
            app.ws.active = 1;
            let picture = image::DynamicImage::ImageRgba8(sunset()).to_rgb8();
            let images = [0.0, 1.47, 2.18, 3.33, 3.35, 5.0].map(|at| {
                let moment = pier::film::Moment { title: "Snake".into(), at };
                pier::attach::Image::from_film(picture.width(), picture.height(), picture.as_raw(), moment).unwrap()
            });
            let text = format!("Why does the snake jump? \n\n{}", pier::film::said(&images).unwrap());
            let mut content = vec![serde_json::json!({"type": "text", "text": text})];
            content.extend(images.map(|i| serde_json::json!({"type": "image", "data": i.content.data, "mimeType": "image/jpeg"})));
            let line = serde_json::json!({"type": "message_start", "message": {"role": "user", "content": content}}).to_string();
            app.ws.tabs[1].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
        });
    }
    // A pasted picture as a thumbnail, a file and a folder as chips, over the editor.
    shoot("composer-attached", egui::vec2(1100.0, 700.0), true, |app| {
        tabs(true)(app);
        app.ws.active = 1;
        let picture = sunset();
        let (w, h) = picture.dimensions();
        let image = pier::attach::Image::from_rgba(w, h, picture.as_raw()).unwrap();
        let other = |format| {
            let mut out = std::io::Cursor::new(Vec::new());
            picture.write_to(&mut out, format).unwrap();
            pier::attach::base64(&out.into_inner())
        };
        // A message sent with the same, also as a GIF and a WebP: the pictures and the chips above its words.
        let line = serde_json::json!({"type": "message_start", "message": {"role": "user", "content": [
            {"type": "text", "text": "@src/main.rs @docs/\n\nWhy does the sky look like this?"},
            {"type": "image", "data": image.content.data, "mimeType": "image/png"},
            {"type": "image", "data": other(image::ImageFormat::Gif), "mimeType": "image/gif"},
            {"type": "image", "data": other(image::ImageFormat::WebP), "mimeType": "image/webp"}]}})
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
pub(super) fn long_tab(turns: usize) -> Tab {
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

/// Pi edits `path` with `patch` (hunks only), as call number `n`.
pub(super) fn edited(tab: &mut Tab, n: usize, path: &str, patch: &str) {
    let id = format!("c{n}");
    for line in [
        serde_json::json!({"type": "message_update", "assistantMessageEvent": {"type": "toolcall_start", "contentIndex": 0,
            "id": id, "toolName": "edit"}}),
        serde_json::json!({"type": "message_update", "assistantMessageEvent": {"type": "toolcall_end", "contentIndex": 0,
            "toolCall": {"id": id, "name": "edit", "arguments": {"path": path}}}}),
        serde_json::json!({"type": "tool_execution_end", "toolCallId": id, "toolName": "edit", "isError": false,
            "result": {"content": [{"type": "text", "text": "done"}],
                "details": {"patch": format!("--- a/{path}\n+++ b/{path}\n{patch}")}}}),
    ] {
        tab.t.apply_event(&parse_line(line.to_string().as_bytes()).unwrap().unwrap());
    }
}

/// A patch where `n` lines in a row each change two words.
fn replaced_lines(n: usize) -> String {
    let lines = |sign: char, of: &str, by: usize| -> String {
        (0..n).map(|i| format!("{sign}    let value_{i} = {of}(\"text {i}\", {}); // why it is so\n", i * by)).collect()
    };
    format!("@@ -1,{n} +1,{n} @@\n{}{}", lines('-', "compute", 1), lines('+', "measure", 7))
}

/// A conversation in which Pi wrote `files` files of `lines` lines, each `width` letters wide.
fn changes_tab(files: usize, lines: usize, width: usize) -> Tab {
    let mut tab = Tab::offline("C:/work/blog");
    for f in 0..files {
        let body: String = (0..lines).map(|i| format!("+{}\n", format!("line {i} ").repeat(width / 7 + 1).get(..width).unwrap())).collect();
        edited(&mut tab, f, &format!("src/f{f}.rs"), &format!("@@ -1,0 +1,{lines} @@\n{body}"));
    }
    tab
}

fn review_of(app: &mut PierApp, tab: Tab) {
    assert!(super::info::touched(&tab.folder, tab.t.entries()).iter().all(|f| f.added > 0), "the diffs are there");
    app.review = Some(tab.id);
    app.ws.tabs = vec![tab];
}

/// The changed words of a line, in both themes: the Changes page and the conversation.
#[test]
#[ignore = "renders screens: cargo test --bin pier preview -- --ignored"]
fn preview_changed_words() {
    let _gpu = gpu();
    let patch = [
        "@@ -1,12 +1,13 @@",
        " fn timeout() -> Duration {",
        "-    Duration::from_secs(60) // how long a request waits for you",
        "+    Duration::from_secs(300) // how long a request waits for you",
        " }",
        " ",
        "-let old = read(path)?;",
        "-let name = old.title.unwrap_or_default();",
        "+let page = read(path)?;",
        "+let name = page.title.unwrap_or(\"Été à Paris\").to_owned();",
        " ",
        "-    return None;",
        "+    log::warn!(\"{path}: {e}\");",
        " ",
        "-    a();",
        "+    a();   ",
        "+    b();",
        " // end",
    ];
    for dark in [true, false] {
        let name = |what: &str| format!("words-{what}-{}", if dark { "dark" } else { "light" });
        let tab = || {
            let mut tab = Tab::offline("C:/work/blog");
            edited(&mut tab, 0, "src/wait.rs", &patch.join("\n"));
            tab
        };
        let mut page = harness(egui::vec2(1000.0, 520.0), dark, |_| {}, |app| review_of(app, tab()));
        save(&mut page, &name("page"));
        let mut talk = harness(egui::vec2(1000.0, 520.0), dark, |_| {}, |app| app.ws.tabs = vec![tab()]);
        talk.query_all_by_label_contains("Edited").last().unwrap().click();
        talk.run_steps(60);
        save(&mut talk, &name("talk"));
    }
}

/// What building a frame costs Pier (layout, shapes and triangles, no GPU) in the big cases, the wheel turning all along:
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
    let folder = std::env::temp_dir().join(format!("pier-frame-cost-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = |name: &str, text: String| {
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let page = |path: std::path::PathBuf| -> Setup {
        let folder = folder.clone();
        Box::new(move |app: &mut PierApp| {
            app.ws.tabs = vec![long_tab(10)];
            app.files = vec![super::files_view::FilePage::open(path, folder, Some(super::files_view::Mode::Source))];
            app.show_file(0);
        })
    };
    let words = "Some words of a long document, with `code`, **bold** and [a link](https://example.com).";
    let doc: String = (0..5_000).map(|i| if i % 20 == 0 { format!("## Part {i}\n") } else { format!("{words}\n") }).collect();
    let code: String = (0..5_000).map(|i| format!("    let value_{i} = compute(\"text {i}\", {i}); // why\n")).collect();
    // Documents: read before the measure, by the thread they open on.
    let document = |name: &str, text: String| -> Setup {
        std::fs::write(folder.join("from.md"), text).unwrap();
        pier::document::make(&folder.join("from.md"), &folder.join(name)).unwrap();
        let shown = super::files_view::FilePage::open(folder.join(name), folder.clone(), None);
        std::thread::sleep(std::time::Duration::from_secs(3));
        Box::new(move |app: &mut PierApp| {
            app.ws.tabs = vec![long_tab(10)];
            app.files = vec![shown];
            app.show_file(0);
        })
    };
    let rows: String =
        (0..20_000).map(|i| format!("Name {i},{},{}.5,Some words of row {i},2026-01-02,=B{}*2\n", i * 7, i % 90, i + 2)).collect();
    let slides: String = (0..80)
        .map(|i| {
            format!("## Slide {i}\n\n- One thing\n- Another, with **bold** words\n- A third\n\n|A|B|C|\n|-|-|-|\n|1|2|3|\n|4|5|6|\n\n")
        })
        .collect();
    let documents = [
        ("Excel, 20,000 rows", document("big.xlsx", format!("```csv\nName,Count,Price,Note,Date,Double\n{rows}```\n"))),
        ("PowerPoint, 80", document("big.pptx", slides)),
    ];
    let cases = cases.into_iter().chain(documents).chain([
        ("10,000-line diff", Box::new(|app: &mut PierApp| review_of(app, changes_tab(100, 100, 60))) as Setup),
        (
            "same, words changed",
            Box::new(|app: &mut PierApp| {
                let mut tab = Tab::offline("C:/work/blog");
                (0..100).for_each(|f| edited(&mut tab, f, &format!("src/f{f}.rs"), &replaced_lines(50)));
                review_of(app, tab)
            }),
        ),
        (
            "same, rows of numbers",
            Box::new(|app: &mut PierApp| {
                let row = |sign: char, by: usize| -> String {
                    (0..50)
                        .map(|l| format!("{sign}{}\n", (0..380).map(|i| (1000 + (i + l) * by).to_string()).collect::<Vec<_>>().join(",")))
                        .collect()
                };
                let mut tab = Tab::offline("C:/work/blog");
                (0..20).for_each(|f| {
                    edited(&mut tab, f, &format!("src/f{f}.rs"), &format!("@@ -1,50 +1,50 @@\n{}{}", row('-', 1), row('+', 3)))
                });
                review_of(app, tab)
            }),
        ),
        ("one 1 MB line", Box::new(|app: &mut PierApp| review_of(app, changes_tab(1, 1, 1_000_000))) as Setup),
        ("Markdown, 5,000 lines", page(file("doc.md", doc))),
        ("Rust, 5,000 lines", page(file("code.rs", code.clone()))),
        ("typing in that file", page(file("typed.rs", code))),
    ]);
    let resizing: Setup = Box::new(|app: &mut PierApp| app.ws.tabs = vec![long_tab(1000)]);
    // An answer of 300 lines, 40 letters more every other frame: as it was sent, then flowing in, then one block of code.
    let line = "- a line with `code`, **bold** and [a link](https://example.com)\\n";
    let code = "    let value = compute(1, 2); // why\\n";
    let arriving = |name, start: &'static str, line: &'static str| -> (&'static str, Setup) {
        let setup = move |app: &mut PierApp| {
            let mut tab = working_tab(false);
            let text = start.to_owned() + &line.repeat(300);
            for e in [r#"{"type":"text_start","contentIndex":0}"#, &format!(r#"{{"type":"text_delta","contentIndex":0,"delta":"{text}"}}"#)]
            {
                let line = format!(r#"{{"type":"message_update","assistantMessageEvent":{e}}}"#);
                tab.t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
            }
            app.ws.tabs = vec![tab];
        };
        (name, Box::new(setup))
    };
    let arriving = [
        arriving("arriving at once", "", line),
        arriving("arriving, flowing", "", line),
        arriving("arriving, all code", "```rust\\n", code),
        // There, and the wheel turned over it.
        arriving("300 lines, there", "", line),
    ];
    let only = std::env::var("PIER_ONLY").ok();
    for (name, setup) in cases.into_iter().chain(arriving).chain([("resizing, 2,000", resizing)]) {
        if only.as_ref().is_some_and(|o| !o.split(';').any(|o| name.starts_with(o))) {
            continue;
        }
        let resize = name.starts_with("resizing");
        let (h, app) = harness_app(Harness::builder(), 1.0, egui::vec2(1600.0, 1000.0), true, |_| {}, setup);
        // Drawn as the window does, one frame at a time: the harness keeps an accessibility tree of every line, which
        // the real window makes only for a screen reader.
        let ctx = h.ctx.clone();
        ctx.disable_accesskit();
        let mut size = egui::vec2(1600.0, 1000.0);
        let over = egui::pos2(800.0, 500.0);
        let mut times = Vec::new();
        for frame in 0..400 {
            let mut events = Vec::new();
            super::motion::still(!name.starts_with("arriving, "));
            if name.starts_with("arriving") {
                if frame % 2 == 0 {
                    let line = r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"some more words of it, as they are sent, "}}"#;
                    app.borrow_mut().ws.tabs[0].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
                }
            } else if name.starts_with("typing") {
                let path = app.borrow().files[0].path.clone();
                ctx.memory_mut(|m| m.request_focus(egui::Id::NULL.with(("file_editor", &path))));
                if frame % 10 == 5 {
                    events.push(egui::Event::Text("x".into()));
                }
            } else if resize {
                // A window edge dragged back and forth, 4 points a frame.
                let w = 1200.0 + 4.0 * (frame % 100) as f32 * if (frame / 100) % 2 == 0 { 1.0 } else { -1.0 };
                size.x = w.max(900.0);
            } else {
                events.push(egui::Event::PointerMoved(over));
                // Up and down in bursts, as a fast wheel does.
                let down = (frame / 50) % 2 == 0;
                events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, if down { -120.0 } else { 120.0 }),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Default::default(),
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                time: Some(100.0 + frame as f64 / 60.0),
                events,
                ..Default::default()
            };
            let start = std::time::Instant::now();
            let mut out = ctx.run_ui(input, |ui| app.borrow_mut().draw(ui));
            out.textures_delta.clear(); // no GPU here
            let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        if name.starts_with("typing") {
            times.drain(..times.len() - 40); // the letters' own frames
        }
        let at = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
        println!("{name:>22}: median {:.2} ms, p95 {:.2} ms, max {:.2} ms", at(0.5), at(0.95), at(1.0));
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
    // The other text sizes of the settings on that screen: 90, 110 and 125 %.
    for (name, ppp) in [("90", 1.35), ("110", 1.65), ("125", 1.875)] {
        let mut talk = harness_at(ppp, size, true, |_| {}, tabs(true));
        save(&mut talk, &format!("icons150-text{name}-conversation"));
        let mut changes = harness_at(ppp, size, true, super::info::choose_changes, |app| app.ws.tabs = vec![agents_tab()]);
        save(&mut changes, &format!("icons150-text{name}-changes"));
    }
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
                app.sidebar_hidden = true;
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
                app.sidebar_hidden = true;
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
    let row = window.get_all_by_role_and_label(egui::accesskit::Role::ListItem, "New conversation").next().expect("its conversation");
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
    let rows = |window: &Harness<'_>| window.query_all_by_role_and_label(egui::accesskit::Role::ListItem, "New conversation").count();
    assert_eq!(rows(&whole), 1, "the project under the pointer is unfolded");
}

/// A long error with its code and Retry, in a narrow window at 150 %: the code and Retry stay inside the card.
#[test]
#[ignore = "renders screens: cargo test --bin pier preview -- --ignored"]
fn preview_browser_steps() {
    let _gpu = gpu();
    // What Pi did in the browser, in words; a failure says why, not the page.
    shoot("browser-steps", egui::vec2(1000.0, 700.0), true, |app| {
        app.ws.tabs = vec![Tab::offline("C:/work/blog")];
        for line in [
            r#"{"type":"agent_start"}"#,
            r#"{"type":"message_start","message":{"role":"user","content":"Look for the cursor on Wikipedia."}}"#,
        ] {
            app.ws.tabs[0].t.apply_event(&parse_line(line.as_bytes()).unwrap().unwrap());
        }
        let mut step = |id: &str, tool: &str, args: serde_json::Value, failed: bool, said: &str| {
            let name = format!("mcp__pier_browser__browser_{tool}");
            for line in [
                serde_json::json!({"type":"message_start","message":{"role":"assistant","content":[]}}),
                serde_json::json!({"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":id,"toolName":name}}),
                serde_json::json!({"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":0,"toolCall":{"id":id,"name":name,"arguments":args}}}),
                serde_json::json!({"type":"tool_execution_end","toolCallId":id,"toolName":name,"isError":failed,"result":{"content":[{"type":"text","text":said}]}}),
            ] {
                app.ws.tabs[0].t.apply_event(&parse_line(line.to_string().as_bytes()).unwrap().unwrap());
            }
        };
        let page = "### Page\n- Page URL: https://fr.wikipedia.org/\n### Page, in short\n- search [ref=e1]\n- main [ref=e2]";
        step("a", "navigate", serde_json::json!({"url":"https://fr.wikipedia.org"}), false, page);
        step(
            "b",
            "steps",
            serde_json::json!({"steps":[{"do":"click","target":"f2e18"},{"do":"type","text":"Curseur","element":"Search"},{"do":"press","text":"Enter"}]}),
            false,
            page,
        );
        step(
            "c",
            "click",
            serde_json::json!({"target":"e4","element":"Send"}),
            true,
            &format!("### Error\nTimeout: the element is under another one.\n{page}"),
        );
        step("d", "take_screenshot", serde_json::json!({}), false, "");
    });
}

#[test]
#[ignore = "renders screens: cargo test --bin pier preview -- --ignored"]
fn preview_error_card() {
    let _gpu = gpu();
    // An edit waiting for an answer: every line of its diff, in the code's colours.
    shoot("approval-edit", egui::vec2(1200.0, 820.0), true, |app| {
        let diff = "--- q.sql\n+++ q.sql\n@@ -1,4 +1,4 @@\n select id, title from posts\n--- only those shown\n-where hidden = 0\n+-- the last ten\n+order by day desc limit 10\n ;\n";
        let message = serde_json::json!({ "pier": 1, "tool": "edit", "detail": "q.sql", "outside": [], "diff": diff, "risks": [] });
        let ask = serde_json::json!({ "type": "extension_ui_request", "id": "a", "method": "confirm", "title": "Allow edit?", "message": message.to_string(), "timeout": 60000 });
        let mut tab = Tab::offline("C:/work/blog");
        tab.t.apply_event(&parse_line(ask.to_string().as_bytes()).unwrap().unwrap());
        app.ws.tabs = vec![tab];
    });
    // A command that installs packages: one that looks wrong, two that do not.
    shoot("approval-packages", egui::vec2(1000.0, 520.0), true, |app| {
        let message = serde_json::json!({
            "pier": 1, "tool": "bash", "detail": "npm install react zod react-codeshift", "outside": [],
            "risks": ["react-codeshift: 23 downloads a week, first published in 2026"],
            "packages": ["react: 279.7M downloads a week", "zod: 98.1M downloads a week"],
        });
        let ask = serde_json::json!({ "type": "extension_ui_request", "id": "a", "method": "confirm", "title": "Allow bash?", "message": message.to_string() });
        let mut tab = Tab::offline("C:/work/blog");
        tab.t.apply_event(&parse_line(ask.to_string().as_bytes()).unwrap().unwrap());
        app.ws.tabs = vec![tab];
    });
    let error_tab = || {
        let mut tab = Tab::offline("C:/work/blog");
        for line in [
            r#"{"type":"message_start","message":{"role":"user","content":"Write the release notes."}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","stopReason":"error","errorMessage":"429 {\"error\":{\"message\":\"You have sent too many requests in the last minute for this model on your plan; wait a little and send your message again, or pick another model in the menu below.\"}}"}}"#,
        ] {
            tab.t.apply_event(&parse_line(line.as_bytes()).expect("a line").expect("an event"));
        }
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

/// What a conversation says besides its messages, in one run left open.
#[test]
#[ignore = "renders screens: cargo test --bin pier preview -- --ignored"]
fn preview_talk() {
    let _gpu = gpu();
    let log: String = (1..=40).map(|n| format!("test parser::case_{n} ... ok\\n")).collect();
    let mut tab = Tab::offline("C:/work/blog");
    for line in [
        r#"{"type":"message_start","message":{"role":"user","content":"Run the tests."}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_start","contentIndex":0,"id":"c1","toolName":"bash"}}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","contentIndex":0,"toolCall":{"id":"c1","name":"bash","arguments":{"command":"cargo test"}}}}"#,
        &format!(
            r#"{{"type":"tool_execution_end","toolCallId":"c1","toolName":"bash","isError":true,"result":{{"content":[{{"type":"text","text":"{log}test parser::quotes ... FAILED"}}]}}}}"#
        ),
    ] {
        tab.t.apply_event(&parse_line(line.as_bytes()).expect("a line").expect("an event"));
    }
    let mut h = harness(egui::vec2(1100.0, 900.0), true, |_| {}, |app| app.ws.tabs = vec![tab]);
    h.get_all_by_label_contains("1 failed").last().unwrap().click();
    h.run_steps(10);
    save(&mut h, "talk");
    let mut quit = failed_tab();
    quit.t.apply(pier::pi::process::Incoming::Exited);
    shoot("talk-key", egui::vec2(640.0, 700.0), true, |app| {
        app.settings.text_size = 150;
        app.ws.tabs = vec![failed_tab()];
    });
    // The user's messages beside the scroll bar: dashes, and the list they open into.
    for (name, width, dark, messages) in [("asked", 1090.0, true, 11), ("asked-light", 1090.0, false, 11), ("asked-many", 520.0, true, 90)]
    {
        let ask = |n: usize| match n % 5 {
            0 => "Summarize this project in three sentences".to_owned(),
            1 => "Add a test for empty names, then run every test there is in the folder".to_owned(),
            2 => "Why does it fail?".to_owned(),
            3 => "@src/parser.py\n\nFix it".to_owned(),
            _ => format!("Explain part {n}"),
        };
        let mut tab = Tab::offline("C:/work/blog");
        for n in 0..messages {
            let answer =
                "A line of an answer long enough to fill the column from one side to the other, more or less.\n\n".repeat(2 + n % 4);
            for message in [
                serde_json::json!({ "type": "message_start", "message": { "role": "user", "content": ask(n) } }),
                serde_json::json!({ "type": "message_start", "message": { "role": "assistant" } }),
                serde_json::json!({ "type": "message_update", "assistantMessageEvent": { "type": "text_start", "contentIndex": 0 } }),
                serde_json::json!({ "type": "message_update", "assistantMessageEvent": { "type": "text_delta", "contentIndex": 0, "delta": answer } }),
                serde_json::json!({ "type": "agent_settled" }),
            ] {
                tab.t.apply_event(&parse_line(message.to_string().as_bytes()).expect("a line").expect("an event"));
            }
        }
        let mut h = harness(egui::vec2(width, 700.0), dark, |_| {}, |app| app.ws.tabs = vec![tab]);
        h.hover_at(egui::pos2(width / 2.0, 300.0));
        h.run_steps(20);
        save(&mut h, name);
        h.hover_at(egui::pos2(width - 24.0, 320.0));
        h.run_steps(60);
        save(&mut h, &format!("{name}-open"));
    }
    shoot("talk-quit", egui::vec2(1100.0, 700.0), true, |app| app.ws.tabs = vec![quit]);
}

/// The questions over the window: `target/ui-preview/ask-*.png`.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_ask() {
    let _gpu = gpu();
    let written = || {
        let mut tab = failed_tab();
        tab.input = "not sent".into();
        tab
    };
    let size = egui::vec2(900.0, 500.0);
    shoot("ask-delete", size, true, |app| {
        app.ws.tabs = vec![written()];
        app.history.deleting = Some(("C:/not/there.jsonl".into(), "Rename the button".into()));
    });
    shoot("ask-quit", size, false, |app| {
        app.ws.tabs = vec![written(), written()];
        app.quit_ask = true;
    });
    shoot("ask-quit-working", size, true, |app| {
        app.ws.tabs = vec![sample_tab(true)];
        app.quit_ask = true;
    });
    let mut close = harness(size, true, |_| {}, |app| app.ws.tabs = vec![written()]);
    close.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    close.run_steps(3);
    save(&mut close, "ask-close");
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn preview_changed_documents() {
    let _gpu = gpu();
    let dir = std::env::temp_dir().join(format!("pier-preview-changed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let made = |name: &str, from: &str, text: &str| {
        std::fs::write(dir.join(from), text).unwrap();
        pier::document::make(&dir.join(from), &dir.join(name)).unwrap();
        std::fs::read(dir.join(name)).unwrap()
    };
    let changed = |name: &str, from: &str, old: Option<&str>, new: &str| {
        let old = old.map(|old| made(name, from, old));
        (name.to_owned(), pier::document::compared(std::path::Path::new(name), old, made(name, from, new)))
    };
    let prices = "Product,Price,January,February,Total\nCoffee,2.40 €,810,934,=SUM(C2:D2)\nBreakfast,9.50 €,402,515,=SUM(C3:D3)\nSoup of the day,7.20 €,344,301,=SUM(C4:D4)\n";
    let words = "# Lease\n\nThe lease runs for three years from 1 March 2026. The rent is 1,450 € a month, paid on the first. Either side can end it with three months' notice.\n\n## Repairs\n\nThe owner pays for the roof and the walls.\n";
    let documents = vec![
        changed("prices.xlsx", "p.csv", Some(prices), &(prices.replace("9.50", "9.90") + "Cake,4.10 €,288,342,=SUM(C5:D5)\n")),
        changed("lease.docx", "l.md", Some(words), &words.replace("three years", "six years").replace("1,450", "1,390")),
        changed("notes.docx", "n.md", None, "What the owner said on the phone. To check with the bank.\n"),
    ];
    std::fs::remove_dir_all(&dir).unwrap();
    shoot("changed-documents", egui::vec2(1300.0, 860.0), true, |app| {
        let mut tab = sample_tab(false);
        // As an edit's patch, which shows the same way.
        for (n, (path, patch)) in documents.into_iter().enumerate() {
            let part = |event| serde_json::json!({"type": "message_update", "assistantMessageEvent": event});
            let call = serde_json::json!({"id": path, "name": "edit", "arguments": {"path": path}});
            let result = serde_json::json!({"details": {"patch": patch}});
            for line in [
                part(serde_json::json!({"type": "toolcall_start", "contentIndex": n, "id": path, "toolName": "edit"})),
                part(serde_json::json!({"type": "toolcall_end", "contentIndex": n, "toolCall": call})),
                serde_json::json!({"type": "tool_execution_end", "toolCallId": path, "toolName": "edit", "isError": false, "result": result}),
            ] {
                tab.t.apply_event(&parse_line(line.to_string().as_bytes()).unwrap().unwrap());
            }
        }
        app.review = Some(tab.id);
        app.ws.tabs = vec![tab];
    });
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
    let cards = |window: &Harness<'_>| window.query_all_by_label_contains("Always").map(|n| n.rect().left()).collect::<Vec<_>>();
    let both = cards(&window);
    assert_eq!(both.len(), 2);
    window.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Y);
    window.run_steps(3);
    assert_eq!(cards(&window), [both[0].min(both[1])], "the left one still waits");
}

#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn links_in_an_answer() {
    let _gpu = gpu();
    let said = "The server runs: [open the app](http://localhost:5173/) or http://localhost:5173/admin.\n\nHow it works: [the guide](https://vite.dev/guide/).";
    let mut h = harness(egui::vec2(1000.0, 700.0), true, |_| {}, |app| app.ws.tabs = vec![super::behaviour::answered(said)]);
    let line = |h: &Harness<'_>, start: &str| h.get_by_label_contains(start).rect().left_center();
    let local = line(&h, "The server runs") + egui::vec2(140.0, 0.0);
    h.hover_at(local);
    h.run_steps(40);
    save(&mut h, "link-local");
    let web = line(&h, "How it works") + egui::vec2(110.0, 0.0);
    h.hover_at(web);
    h.run_steps(40);
    save(&mut h, "link-web");
    super::behaviour::click_with(&mut h, web, egui::PointerButton::Secondary);
    h.run_steps(20);
    save(&mut h, "link-menu");
}

/// The browser's bar beside a conversation, at two widths, and its tips.
#[test]
#[ignore = "draws previews for a person to look at: cargo test --bin pier preview -- --ignored"]
fn browser_bar() {
    let _gpu = gpu();
    for (width, name) in [(1000.0, "browser-bar-narrow"), (1500.0, "browser-bar")] {
        let mut h = harness(
            egui::vec2(width, 500.0),
            true,
            |_| {},
            |app| {
                app.ws.tabs = vec![super::behaviour::answered("The server runs.")];
                app.sidebar_hidden = true;
                let page = app.browsers.open("localhost:5173");
                app.show_browser(page);
            },
        );
        h.get_by_label("Open in your browser").hover();
        h.run_steps(40);
        save(&mut h, name);
        h.get_by_label("Add this page to the message").click();
        h.run_steps(10);
        save(&mut h, &format!("{name}-added"));
    }
}

/// Made by Pier from Markdown, then shown by it: an Excel and a PowerPoint file. WebView2 draws the others (paper.rs).
#[test]
#[ignore = "writes PNGs, run by hand"]
fn preview_documents() {
    let _gpu = gpu();
    let dir = std::env::temp_dir().join("pier-preview-documents");
    std::fs::create_dir_all(&dir).unwrap();
    for kind in ["png", "gif", "webp"] {
        sunset().save(dir.join(format!("harbour.{kind}"))).unwrap();
    }
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    write(
        "sales.md",
        "## Sales\n\n```csv\nProduct,Price,January,February,March,Total,Income\nCoffee,2.40 €,810,934,1120,=SUM(C2:E2),=B2*F2\nBreakfast,9.50 €,402,515,690,=SUM(C3:E3),=B3*F3\nSoup of the day,7.20 €,344,301,280,=SUM(C4:E4),=B4*F4\n\"Cake, by the slice\",4.10 €,288,342,395,=SUM(C5:E5),=B5*F5\n**Total**,,=SUM(C2:C5),=SUM(D2:D5),=SUM(E2:E5),=SUM(F2:F5),=SUM(G2:G5)\n```\n\n## Suppliers\n\n| Name | Since | Share |\n|---|---|---|\n| Old mill | 2026-01-12 | 35% |\n| Coast farm | 2026-02-03 | 65% |\n",
    );
    write(
        "talk.md",
        "---\naccent: #2F6F73\n---\n\n# Harbour café\n\nFirst quarter 2026\n\n## What changed this winter\n\n- **Breakfast** now brings in more than lunch\n- Two new suppliers, both within 20 km\n  - Bread from the old mill\n  - Milk from the coast farm\n- The terrace opens in May\n\n## The harbour side\n\nMost guests come for the view, and stay for the cake.\n\n- 40 seats inside\n- 24 on the terrace\n\n![The harbour](harbour.png)\n\n## Sales by month\n\n| Month | Guests | Sales |\n|---|---|---|\n| January | 1204 | 14,820 € |\n| February | 1391 | 17,055 € |\n| March | 1688 | 21,430 € |\n\n## Two ways to grow\n\n### Longer days\n\n- Open until 20:00\n- One more person\n- Pays for itself in four months\n\n### A second place\n\n- Near the station\n- A loan to ask for\n- A year of work\n",
    );
    let make = |from: &str, to: &str| {
        let said = pier::document::make(&dir.join(from), &dir.join(to)).unwrap();
        assert!(!said.contains("To check"), "{said}");
    };
    make("sales.md", "sales.xlsx");
    make("talk.md", "talk.pptx");
    let only = std::env::var("PIER_ONLY").ok();
    if only.as_ref().is_none_or(|o| o == "long-names") {
        let long = dir.join("long");
        std::fs::create_dir_all(&long).unwrap();
        let names = ["v1", "v2"].map(|v| format!("rapport-annuel-du-port-de-plaisance-2026-{v}.txt"));
        for name in names.iter().chain([&"notes.txt".to_owned()]) {
            std::fs::write(long.join(name), "The harbour").unwrap();
        }
        let mut h = harness(
            egui::vec2(1300.0, 700.0),
            true,
            |_| {},
            |app| {
                app.ws.tabs = vec![Tab::offline(&long.to_string_lossy())];
                app.files = names.iter().map(|n| super::files_view::FilePage::open(long.join(n), long.clone(), None)).collect();
                app.show_file(0);
            },
        );
        h.run_steps(5);
        h.get_by_label("Files").click();
        for _ in 0..20 {
            h.run_steps(2);
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        save(&mut h, "long-names");
    }
    let shot = |name: &str, file: &str, size: egui::Vec2, dark: bool, then: &dyn Fn(&mut Harness<'_>)| {
        if only.as_ref().is_some_and(|o| !o.split(',').any(|o| o == name)) {
            return;
        }
        let path = dir.join(file);
        let mut h = harness(
            size,
            dark,
            |_| {},
            |app| {
                app.ws.tabs = vec![sample_tab(false)];
                app.files = vec![super::files_view::FilePage::open(path.clone(), dir.clone(), None)];
                app.show_file(0);
            },
        );
        // Read, and drawn, by threads of their own.
        for _ in 0..40 {
            h.run_steps(2);
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        then(&mut h);
        save(&mut h, name);
    };
    let (wide, narrow) = (egui::vec2(1300.0, 860.0), egui::vec2(560.0, 720.0));
    let wheel = |by: f32| {
        move |h: &mut Harness<'_>| {
            h.hover_at(egui::pos2(700.0, 500.0));
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -by),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            });
            for _ in 0..30 {
                h.run_steps(2);
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        }
    };
    for (name, file) in [("excel", "sales.xlsx"), ("powerpoint", "talk.pptx")] {
        for kind in ["gif", "webp"] {
            shot(&format!("picture-{kind}"), &format!("harbour.{kind}"), egui::vec2(900.0, 600.0), true, &|_| {});
        }
        shot(&format!("document-{name}"), file, wide, true, &|_| {});
        shot(&format!("document-{name}-light"), file, wide, false, &wheel(700.0));
        shot(&format!("document-{name}-narrow"), file, narrow, true, &|_| {});
    }
    shot("document-powerpoint-end", "talk.pptx", wide, true, &wheel(2000.0));
    shot("document-powerpoint-last", "talk.pptx", wide, true, &wheel(9000.0));
    shot("document-excel-selected", "sales.xlsx", wide, true, &|h| {
        h.drag_at(egui::pos2(620.0, 230.0));
        h.run_steps(2);
        h.hover_at(egui::pos2(800.0, 280.0));
        h.run_steps(2);
        h.drop_at(egui::pos2(800.0, 280.0));
        h.run_steps(3);
    });
    shot("document-excel-menu", "sales.xlsx", wide, true, &|h| {
        super::behaviour::click_with(h, egui::pos2(620.0, 230.0), egui::PointerButton::Secondary);
        h.run_steps(8);
    });
    shot("document-excel-find", "sales.xlsx", wide, true, &|h| {
        h.get_by_label("Find in the file (Ctrl+F)").click();
        h.run_steps(4);
        h.event(egui::Event::Text("coffee".into()));
        h.run_steps(8);
    });
    if let Ok(files) = std::env::var("PIER_DOCUMENTS") {
        for (i, file) in files.split(';').enumerate() {
            // A window wider than the reading column, for a Markdown file.
            let size = if file.ends_with(".md") || file.ends_with(".xlsx") { egui::vec2(1900.0, 1000.0) } else { wide };
            shot(&format!("document-real-{i}"), file, size, true, &|_| {});
        }
    }
}
