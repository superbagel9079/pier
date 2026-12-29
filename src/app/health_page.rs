//! Settings › Health: is everything Pier leans on there and answering? Pi, the frames, the browser, the errors,
//! then a list of checks (Node, npx, WebView2, the MCP servers, the models). A dot in the settings' list says when
//! something needs a look.

use super::{icons, style};
use eframe::egui::{self, Color32, RichText};
use pier::diag::{self, Kind, Source};
use pier::session::state::State;
use pier::text::count;
use pier::workspace::Workspace;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// What the slow checks found (they start programs: off the UI thread).
#[derive(Clone, Default)]
struct Checks {
    running: bool,
    /// When they last ended, "14:02".
    at: Option<String>,
    node: Option<(PathBuf, String)>,
    npx: Option<PathBuf>,
    webview: Option<Result<String, String>>,
    pi: String,
    servers: Vec<pier::addons::Server>,
}

static CHECKS: Mutex<Option<Checks>> = Mutex::new(None);
/// The last frames: draw time and gap since the one before, in ms.
static FRAMES: Mutex<VecDeque<(f32, f32)>> = Mutex::new(VecDeque::new());
/// Errors counted when the page was last looked at: newer ones light the dot.
static ERRORS_SEEN: AtomicU64 = AtomicU64::new(0);

/// Kept for every frame (two floats): the Frames card reads them.
pub(super) fn record_frame(drew_ms: f32, gap_ms: f32) {
    let mut f = FRAMES.lock().unwrap_or_else(|e| e.into_inner());
    if f.len() >= 2000 {
        f.pop_front();
    }
    f.push_back((drew_ms, gap_ms));
}

fn checks() -> Option<Checks> {
    CHECKS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Runs the checks in the background, unless they run already.
pub(super) fn check(ctx: &egui::Context) {
    {
        let mut c = CHECKS.lock().unwrap_or_else(|e| e.into_inner());
        let state = c.get_or_insert_with(Checks::default);
        if state.running {
            return;
        }
        state.running = true;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let found = run_checks();
        *CHECKS.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
        ctx.request_repaint();
    });
}

/// Runs the checks now, on this thread (the previews).
#[cfg(test)]
pub(super) fn check_now() {
    *CHECKS.lock().unwrap_or_else(|e| e.into_inner()) = Some(run_checks());
}

fn run_checks() -> Checks {
    let node = pier::pi::process::bundled_node().or_else(|| on_path("node.exe")).map(|p| {
        let v = quiet(&p, "--version").unwrap_or_else(|| "?".into());
        (p, v)
    });
    let npx = on_path("npx.cmd").or_else(|| on_path("npx"));
    let webview = Some(wry::webview_version().map_err(|e| e.to_string()));
    let servers = pier::addons::servers(&pier::addons::Scope::Everywhere).unwrap_or_default();
    let found = Checks {
        running: false,
        at: Some(now_short()),
        node,
        npx,
        webview,
        pi: super::diagnostics_page::pi_version(),
        servers: servers.into_iter().filter(|s| s.enabled && !s.only_override).collect(),
    };
    let missing: Vec<&str> =
        [(found.node.is_none(), "Node"), (found.npx.is_none(), "npx"), (!matches!(found.webview, Some(Ok(_))), "WebView2")]
            .into_iter()
            .filter_map(|(m, n)| m.then_some(n))
            .collect();
    if missing.is_empty() {
        diag::info(Source::Pier, "health checks: all found");
    } else {
        diag::error(Source::Pier, format!("health checks: not found: {}", missing.join(", ")));
    }
    found
}

/// The first `name` in a folder of PATH.
fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

/// A program's first line of output, run without a console window.
fn quiet(program: &std::path::Path, arg: &str) -> Option<String> {
    let out = pier::command::quiet_command(program).arg(arg).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().next().map(|l| l.trim().to_owned())
}

fn now_short() -> String {
    diag::clock()[..5].to_owned()
}

/// The dot by Health in the settings' list: red when something Pier needs is missing or a Pi stopped,
/// orange when errors came since the page was last looked at.
pub(super) fn status(ui: &egui::Ui, ws: &Workspace) -> Option<Color32> {
    let t = style::theme(ui);
    let c = checks();
    let missing = c.as_ref().is_some_and(|c| c.at.is_some() && (c.node.is_none() || c.npx.is_none() || !matches!(c.webview, Some(Ok(_)))));
    if missing || ws.tabs.iter().any(|tab| tab.t.state() == State::Crashed) {
        Some(t.red)
    } else if diag::error_count() > ERRORS_SEEN.load(Ordering::Relaxed) {
        Some(t.yellow)
    } else {
        None
    }
}

/// The page. Returns a page to go to (Diagnostics, from an error's button).
pub(super) fn show(ui: &mut egui::Ui, ws: &Workspace) -> Option<&'static str> {
    let t = style::theme(ui);
    let mut go = None;
    let c = checks();
    if c.is_none() {
        check(ui.ctx());
    }
    let c = c.unwrap_or_default();
    let lines = diag::lines();
    let errors: Vec<&diag::Line> = lines.iter().filter(|l| l.kind == Kind::Error).collect();

    // The summary, and Check again.
    let crashed = ws.tabs.iter().filter(|tab| tab.t.state() == State::Crashed).count();
    let missing = usize::from(c.at.is_some() && c.node.is_none())
        + usize::from(c.at.is_some() && c.npx.is_none())
        + usize::from(matches!(c.webview, Some(Err(_))));
    let issues = missing + crashed;
    let state = |ui: &mut egui::Ui| {
        let (dot, text) = match (c.at.is_none(), issues, errors.len()) {
            (true, ..) => (t.dim, "Checking…".to_owned()),
            (false, 0, 0) => (t.green, "All good".to_owned()),
            (false, 0, n) => (t.yellow, format!("Running, with {} to look at", count(n, "error"))),
            (false, n, _) => (t.red, format!("{} need{} you", count(n, "thing"), if n == 1 { "s" } else { "" })),
        };
        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, dot);
        ui.label(RichText::new(text).strong());
    };
    style::sides(ui, style::CONTROL_H, state, |ui| {
        let label = if c.running { "Checking…" } else { "Check again" };
        let b = egui::Button::image_and_text(style::image(icons::REFRESH, 14.0).tint(t.fg), label);
        if ui.add_enabled(!c.running, b).clicked() {
            check(ui.ctx());
        }
        if let Some(at) = c.at.as_ref().filter(|_| ui.available_width() > 200.0) {
            ui.label(RichText::new(format!("Checked at {at}")).small().weak());
        }
    });
    ui.add_space(14.0);

    // The four numbers.
    let frames: Vec<(f32, f32)> = FRAMES.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().collect();
    let draw = median(frames.iter().map(|f| f.0).collect());
    // Frames drawn one after another (scrolling, an animation), not those after a pause.
    let hz = median(frames.iter().map(|f| f.1).filter(|g| *g > 0.5 && *g < 50.0).collect()).map(|g| 1000.0 / g);
    let late = frames.iter().filter(|f| f.0 > 16.7).count();
    let open = ws.tabs.len();
    let mut cards = Vec::new();
    {
        let mut card = |title, value: &str, color, sub: &str| cards.push((title, value.to_owned(), color, sub.to_owned()));
        let pi = if crashed > 0 {
            (format!("{crashed} stopped"), t.red)
        } else if open == 0 {
            ("Idle".to_owned(), t.dim)
        } else {
            ("Ready".to_owned(), t.green)
        };
        card("Pi", &pi.0, pi.1, &format!("{} · {}", count(open, "conversation"), c.pi));
        let d = draw.map_or("–".to_owned(), |d| format!("{d:.1} ms"));
        let hz = hz.map_or("idle".to_owned(), |h| format!("{h:.0} Hz"));
        // Coloured by the usual draw time; a late frame now and then is normal (a page opening, fonts loading).
        let draw_color = if draw.is_some_and(|d| d > 8.0) { t.yellow } else { t.fg };
        let late = match late {
            0 => "none late".to_owned(),
            n => format!("{n} late"),
        };
        card("Frames", &d, draw_color, &format!("{hz} · {late}"));
        let (b, bc, bs) = match &c.webview {
            Some(Ok(v)) => ("Ready".to_owned(), t.green, format!("WebView2 {v}")),
            Some(Err(e)) => ("Missing".to_owned(), t.red, e.clone()),
            None => ("…".to_owned(), t.dim, "Checking".to_owned()),
        };
        card("Browser", &b, bc, &bs);
        let ec = if errors.is_empty() { t.fg } else { t.red };
        card("Errors", &errors.len().to_string(), ec, "since Pier started");
    }
    // Two by two in a narrow window: a word is not cut in two.
    let across = if ui.available_width() < 480.0 { 2 } else { 4 };
    for (n, line) in cards.chunks(across).enumerate() {
        if n > 0 {
            ui.add_space(12.0);
        }
        ui.columns(across, |cols| {
            for (ui, (title, value, color, sub)) in cols.iter_mut().zip(line) {
                card(ui, title, value, *color, sub);
            }
        });
    }
    ui.add_space(18.0);

    // The checks.
    ui.label(RichText::new("Checks").small().weak());
    ui.add_space(4.0);
    // As the settings' rows, a hairline between two.
    ui.scope(|ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut first = true;
        let mut item = |ui: &mut egui::Ui, ok: Option<bool>, title: &str, detail: &str, button: Option<&str>| {
            if !first {
                let y = ui.cursor().top();
                ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, t.line));
            }
            first = false;
            let mut clicked = false;
            let row = ui.horizontal(|ui| {
                ui.set_min_height(50.0);
                let (icon, color) = match ok {
                    Some(true) => (icons::CHECK, t.green),
                    Some(false) => (icons::CIRCLE_ALERT, t.red),
                    None => (icons::INFO, t.dim),
                };
                // A slot for the icon, painted once the row's height is known: centred on both lines.
                let (slot, _) = ui.allocate_exact_size(egui::vec2(18.0, 1.0), egui::Sense::hover());
                ui.add_space(4.0);
                // The words wrap before the button, however long.
                let beside = button.map_or(0.0, |b| {
                    let font = egui::TextStyle::Button.resolve(ui.style());
                    let words = ui.painter().layout_no_wrap(b.to_owned(), font, t.fg).size().x;
                    words + 2.0 * ui.spacing().button_padding.x + 12.0
                });
                // Under them where they would have next to nothing.
                let under = ui.available_width() - beside < 120.0;
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - if under { 0.0 } else { beside });
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(title);
                    ui.label(RichText::new(detail).small().weak());
                    if let Some(b) = button.filter(|_| under) {
                        clicked = ui.add(style::button(ui, b)).clicked();
                    }
                    ui.add_space(8.0);
                });
                if let Some(b) = button.filter(|_| !under) {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| clicked = ui.add(style::button(ui, b)).clicked());
                }
                (icon, color, slot)
            });
            let (icon, color, slot) = row.inner;
            let at = egui::Rect::from_center_size(egui::pos2(slot.center().x, row.response.rect.center().y), egui::vec2(16.0, 16.0));
            style::image(icon, 16.0).tint(color).paint_at(ui, at);
            clicked
        };
        let checking = c.at.is_none();
        let state = |found: bool| if checking { None } else { Some(found) };
        match &c.node {
            Some((path, v)) => item(ui, Some(true), &format!("Node {v}"), &path.display().to_string(), None),
            None => item(
                ui,
                state(false),
                "Node",
                if checking { "Checking…" } else { "Not found on PATH: MCP servers started with npx will not run." },
                None,
            ),
        };
        match &c.npx {
            Some(path) => item(ui, Some(true), "npx", &path.display().to_string(), None),
            None => item(ui, state(false), "npx", if checking { "Checking…" } else { "Not found on PATH: comes with Node." }, None),
        };
        // An MCP server answers when one of its tools did; Pi starts it at the first call.
        for s in &c.servers {
            let prefix = format!("mcp__{}__", s.name.replace('-', "_"));
            let last = lines.iter().rev().find(|l| l.text.starts_with(&prefix) && matches!(l.source, Source::Mcp | Source::Browser));
            let (ok, detail) = match last {
                Some(l) if l.kind == Kind::Error => {
                    (Some(false), format!("Failed at {}: {}", &l.at[..8], l.text.trim_start_matches(&prefix)))
                }
                Some(l) => (Some(true), format!("Answered at {}: {}", &l.at[..8], l.text.trim_start_matches(&prefix))),
                None => (None, "Not called since Pier started: Pi starts it when a tool of it is used.".to_owned()),
            };
            item(ui, ok, &format!("MCP server {}", s.name), &detail, None);
        }
        // The models: the last answer or the last error, whichever came last.
        let model =
            lines.iter().rev().find(|l| l.source == Source::Pi && (l.text.starts_with("answer from") || l.text.starts_with("model error")));
        match model {
            Some(l) if l.kind == Kind::Error => item(ui, Some(false), "Models", &format!("{} at {}", l.text, &l.at[..8]), None),
            Some(l) => item(
                ui,
                Some(true),
                "Models",
                &format!("Providers answer: last {} at {}", l.text.trim_start_matches("answer "), &l.at[..8]),
                None,
            ),
            None => item(ui, None, "Models", "No answer yet since Pier started.", None),
        };
        for e in errors.iter().rev().take(5) {
            let title = format!("Error from {} at {}", e.source.name(), &e.at[..8]);
            let text: String = e.text.chars().take(160).collect();
            if item(ui, Some(false), &title, &text, Some("See in Diagnostics")) {
                super::diagnostics_page::errors_only(ui.ctx());
                go = Some("diagnostics");
            }
        }
    });
    ERRORS_SEEN.store(diag::error_count(), Ordering::Relaxed);
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    go
}

fn card(ui: &mut egui::Ui, title: &str, value: &str, color: Color32, sub: &str) {
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).small().weak());
        ui.label(RichText::new(value).size(20.0).color(color));
        ui.add(egui::Label::new(RichText::new(sub).small().weak()).truncate());
    });
}

fn median(mut v: Vec<f32>) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f32::total_cmp);
    Some(v[v.len() / 2])
}
