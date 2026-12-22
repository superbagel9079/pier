//! Settings › Updates: Pier, Pi, the browser engine, the browser server and Pi's packages, each with its version
//! and, when a newer one is out, a button. Nothing updates without the user.

use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, Color32, RichText};
use pier::updates::{self, Item, Job};

fn webview() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| wry::webview_version().unwrap_or_else(|e| format!("not found ({e})")))
}

/// The dot by Updates in the settings' list: something has a newer version.
pub(super) fn waiting(ui: &egui::Ui) -> Option<Color32> {
    (!updates::available().is_empty()).then(|| style::theme(ui).accent)
}

pub(super) fn show(ui: &mut egui::Ui) {
    let t = style::theme(ui);
    let ctx = ui.ctx().clone();
    let wake = move || ctx.request_repaint();
    let found = updates::found();
    let available = updates::available();
    let checking = updates::checking();

    ui.horizontal(|ui| {
        let n = available.len();
        let label = if n == 0 { "Update all".to_owned() } else { format!("Update all ({n})") };
        if ui.add_enabled(n > 0, style::primary(ui, &label)).clicked() {
            for item in &available {
                updates::update(*item, wake.clone());
            }
        }
        let b =
            egui::Button::image_and_text(style::image(icons::REFRESH, 14.0).tint(t.fg), if checking { "Checking…" } else { "Check now" });
        if ui.add_enabled(!checking, b).clicked() {
            updates::check(wake.clone());
        }
        let when = found.as_ref().map_or("Never checked".to_owned(), |f| format!("Last checked {}", f.checked_at));
        ui.label(RichText::new(when).small().weak());
    });
    ui.add_space(4.0);
    ui.label(RichText::new("Nothing updates without you: checking only looks.").small().weak());
    ui.add_space(14.0);

    let f = found.clone().unwrap_or_default();
    // As the settings' rows: 12 points around the text, 60 at least, a line across the whole card between.
    style::card(ui).inner_margin(egui::Margin::symmetric(16, 0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut first = true;
        let mut separator = |ui: &mut egui::Ui| {
            if !first {
                ui.painter().hline(ui.max_rect().x_range().expand(16.0), ui.cursor().top(), egui::Stroke::new(1.0, t.line));
            }
            first = false;
        };

        // Pier, from its repository.
        separator(ui);
        let commit = if updates::COMMIT.is_empty() { String::new() } else { format!(" · {}", updates::COMMIT) };
        let pier_new = f.pier_behind.filter(|n| *n > 0).map(|n| format!("{n} new commit{}", if n == 1 { "" } else { "s" }));
        row(
            ui,
            icons::LAYOUT_PANEL_LEFT,
            &format!("Pier {}{commit}", env!("CARGO_PKG_VERSION")),
            &format!("Built from {} · github.com/superbagel9079/pier", updates::SOURCE),
            Item::Pier,
            pier_new.as_deref(),
            &wake,
        );

        // Pi.
        separator(ui);
        let pi = updates::pi_version();
        let pi_new = f.pi_latest.as_deref().filter(|l| updates::newer(Some(l), &pi)).map(|l| format!("{l} available"));
        row(
            ui,
            icons::TERMINAL,
            &format!("Pi {pi}"),
            "pi update · open conversations keep the Pi they started with",
            Item::Pi,
            pi_new.as_deref(),
            &wake,
        );

        // The browser engine: Windows' own.
        separator(ui);
        let line = ui.horizontal(|ui| {
            let at = slot(ui);
            text(ui, &format!("Browser engine · WebView2 {}", webview()), "Windows keeps it up to date.");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("By Windows").small().weak());
            });
            at
        });
        logo(ui, icons::GLOBE, line.inner, line.response.rect);

        // Pier's browser server.
        separator(ui);
        let mcp = updates::mcp_version();
        let mcp_new = f.mcp_latest.as_deref().filter(|l| updates::newer(Some(l), &mcp)).map(|l| format!("{l} available"));
        let pinned = if mcp == updates::PINNED_MCP { "the version Pier was made with" } else { "newer than Pier's own" };
        row(
            ui,
            icons::PLUG,
            &format!("Browser server · Playwright MCP {mcp}"),
            &format!("Drives Pier's browser for Pi; {pinned}"),
            Item::BrowserServer,
            mcp_new.as_deref(),
            &wake,
        );

        // Pi's packages: Pi knows whether they have newer versions; updating asks it.
        separator(ui);
        let packages = pier::addons::packages(&pier::addons::Scope::Everywhere);
        let detail = if packages.is_empty() { "None installed".to_owned() } else { packages.join(" · ") };
        let offer = (!packages.is_empty()).then_some("pi update --extensions");
        row(ui, icons::PACKAGE, &format!("Packages ({})", packages.len()), &detail, Item::Packages, offer, &wake);
    });
    if !f.errors.is_empty() {
        ui.add_space(8.0);
        for e in &f.errors {
            ui.label(RichText::new(format!("Could not check {e}")).small().color(t.red));
        }
    }
    if checking || updates::job(Item::Pier).is_some_and(|j| matches!(j, Job::Working(_))) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }
}

/// Room for an item's logo; painted by `logo` once the row's height is known, centred on its lines.
/// An item's name and detail, with the settings rows' room around them.
fn text(ui: &mut egui::Ui, title: &str, detail: &str) {
    ui.vertical(|ui| {
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(title);
        ui.add(egui::Label::new(RichText::new(detail).small().weak()).truncate());
        ui.add_space(12.0);
    });
}

fn slot(ui: &mut egui::Ui) -> egui::Rect {
    ui.set_min_height(60.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 1.0), egui::Sense::hover());
    ui.add_space(4.0);
    r
}

fn logo(ui: &mut egui::Ui, icon: icons::Icon, slot: egui::Rect, row: egui::Rect) {
    let t = style::theme(ui);
    let r = egui::Rect::from_center_size(egui::pos2(slot.center().x, row.center().y), egui::vec2(30.0, 30.0));
    ui.painter().rect_filled(r, style::radius(ui), t.wash(0.06));
    style::image(icon, 16.0).tint(t.fg).paint_at(ui, egui::Rect::from_center_size(r.center(), egui::vec2(16.0, 16.0)));
}

/// An item: its logo, name and detail; on the right, where its update is, or a button when one is out.
fn row(
    ui: &mut egui::Ui,
    icon: icons::Icon,
    title: &str,
    detail: &str,
    item: Item,
    new: Option<&str>,
    wake: &(impl Fn() + Send + Clone + 'static),
) {
    let t = style::theme(ui);
    let line = ui.horizontal(|ui| {
        let at = slot(ui);
        text(ui, title, detail);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match updates::job(item) {
            Some(Job::Working(step)) => {
                ui.spinner();
                ui.label(RichText::new(step).small().weak());
            }
            Some(Job::Relaunch(built)) => {
                if ui
                    .add(style::primary(ui, "Relaunch Pier"))
                    .tip("Pier closes, the new build takes its place, and it opens again.")
                    .clicked()
                {
                    match updates::relaunch(&built) {
                        Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => pier::diag::error(pier::diag::Source::Pier, e),
                    }
                }
                ui.label(RichText::new("Built").small().color(t.green));
            }
            Some(Job::Failed(e)) => {
                if ui.button("Try again").clicked() {
                    updates::update(item, wake.clone());
                }
                ui.add(egui::Label::new(RichText::new(&e).small().color(t.red)).truncate()).tip(e);
            }
            done => match new {
                Some(what) => {
                    if ui.add(style::primary(ui, "Update")).clicked() {
                        updates::update(item, wake.clone());
                    }
                    ui.label(RichText::new(what).small().color(t.accent));
                }
                None => {
                    let text = match done {
                        Some(Job::Done(d)) => d,
                        _ => "Up to date".into(),
                    };
                    ui.label(RichText::new(text).small().color(t.green));
                }
            },
        });
        at
    });
    logo(ui, icon, line.inner, line.response.rect);
}
