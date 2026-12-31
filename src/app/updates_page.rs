//! Settings › Updates: Pier, Pi, the browser engine, the browser server and Pi's packages, each with its version
//! and, when a newer one is out, a button. Nothing updates without the user.

use super::accounts_page::paint_logo;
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

    ui.horizontal_wrapped(|ui| {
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
        ui.add(egui::Label::new(RichText::new(when).small().weak()).extend());
    });
    ui.add_space(4.0);
    ui.label(RichText::new("Nothing updates without you: checking only looks.").small().weak());
    ui.add_space(14.0);

    let f = found.clone().unwrap_or_default();
    // As the settings' rows, a hairline between two.
    ui.scope(|ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut first = true;
        let mut separator = |ui: &mut egui::Ui| {
            if !first {
                ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), egui::Stroke::new(1.0, t.line));
            }
            first = false;
        };

        // Pier, from its repository.
        separator(ui);
        let commit = if updates::COMMIT.is_empty() { String::new() } else { format!(" · {}", updates::COMMIT) };
        let from = if updates::RELEASED { "Installed".to_owned() } else { format!("Built from {}", updates::SOURCE) };
        row(
            ui,
            icons::LAYOUT_PANEL_LEFT,
            &format!("Pier {}{commit}", updates::VERSION),
            &format!("{from} · github.com/superbagel9079/pier"),
            Item::Pier,
            updates::pier_new(&f).as_deref(),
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
            text(
                ui,
                &format!("Browser engine · WebView2 {}", webview()),
                "Windows keeps it up to date.",
                (ui.available_width() - 96.0).max(40.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("By Windows").small().weak());
            });
            at
        });
        paint_logo(ui, icons::GLOBE, line.inner, line.response.rect);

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

        // Pi's packages, installed for all projects.
        separator(ui);
        let packages = packages(ui.ctx());
        let detail = if packages.is_empty() { "None installed".to_owned() } else { packages.join(" · ") };
        let offer = (!f.packages.is_empty()).then(|| pier::text::count(f.packages.len(), "newer version"));
        row(ui, icons::PACKAGE, &format!("Packages ({})", packages.len()), &detail, Item::Packages, offer.as_deref(), &wake);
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

/// Whether every package is one Pi keeps at its version.
fn kept(ui: &egui::Ui) -> bool {
    let all = packages(ui.ctx());
    !all.is_empty() && all.iter().all(|p| updates::package_kept(p))
}

fn packages(ctx: &egui::Context) -> Vec<String> {
    super::from_disk(ctx, "packages", 2.0, || pier::addons::packages(&pier::addons::Scope::Everywhere)).unwrap_or_default()
}

/// An item's name and detail, with the settings rows' room around them.
fn text(ui: &mut egui::Ui, title: &str, detail: &str, width: f32) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add(egui::Label::new(title).truncate());
        ui.add(egui::Label::new(RichText::new(detail).small().weak()).truncate());
        ui.add_space(8.0);
    });
}

fn slot(ui: &mut egui::Ui) -> egui::Rect {
    ui.set_min_height(50.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(30.0, 1.0), egui::Sense::hover());
    ui.add_space(4.0);
    r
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
        // Clear of what is on the right, as wide as last frame; a long error there is cut.
        let id = egui::Id::NULL.with(("update side", title));
        let side = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0).min(200.0);
        text(ui, title, detail, (ui.available_width() - side - 16.0).max(40.0));
        let right = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match updates::job(item) {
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
                    updates::relaunch_at_exit(Some(built));
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ui.label(RichText::new("Built").small().color(t.green));
            }
            Some(Job::Failed(e)) => {
                if ui.add(style::button(ui, "Try again")).clicked() {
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
                None if item == Item::Packages && done.is_none() && kept(ui) => {
                    ui.label(RichText::new("Fixed version").small().weak())
                        .tip("The version is in the package's name: Pi keeps it.\nTo change it, install it again with another one.");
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
        let drawn = right.response.rect.width().min(200.0);
        if (drawn - side).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(id, drawn));
            ui.ctx().request_repaint();
        }
        at
    });
    paint_logo(ui, icon, line.inner, line.response.rect);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_of_different_widths_settle() {
        let mut h = egui_kittest::Harness::builder().with_size([600.0, 300.0]).build_ui(|ui| {
            if !style::fonts_ready(ui) {
                return;
            }
            row(ui, icons::GLOBE, "One", "short", Item::Packages, Some("a newer one is out"), &|| ());
            row(ui, icons::GLOBE, "Two", "short", Item::Packages, None, &|| ());
        });
        h.run(); // panics while it is drawn again and again
    }
}
