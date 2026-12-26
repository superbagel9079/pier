//! Settings › Diagnostics, under its rows (the level, how long files are kept, the frame meter): what Pier wrote
//! down, live, filtered by where it comes from; a bug report to paste; the logs folder.

use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, RichText};
use pier::diag::{self, Kind, Line, Source};

/// Lines shown at most (the newest): more would only slow the page.
const SHOWN: usize = 600;
/// Lines put in a bug report.
const REPORTED: usize = 400;

#[derive(Clone, Default)]
struct View {
    /// Sources left out.
    hidden: Vec<Source>,
    errors_only: bool,
    /// While paused: the lines as they were.
    paused: Option<Vec<Line>>,
    /// When the report was copied (the button says so for a moment).
    copied: Option<f64>,
}

fn view_id() -> egui::Id {
    egui::Id::NULL.with("diagnostics view")
}

/// The console set to show errors only, from every source (Health's buttons).
pub(super) fn errors_only(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(view_id(), View { errors_only: true, ..View::default() }));
}

pub(super) fn show(ui: &mut egui::Ui) {
    let t = style::theme(ui);
    let id = view_id();
    let mut view: View = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let now = ui.input(|i| i.time);
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        let copied = view.copied.is_some_and(|at| now - at < 2.0);
        let label = if copied { "Copied" } else { "Copy a bug report" };
        let b =
            egui::Button::image_and_text(style::image(icons::CLIPBOARD, 14.0).tint(t.primary_fg), RichText::new(label).color(t.primary_fg))
                .fill(t.primary);
        if ui.add(b).tip("Versions, Windows, the settings and the last lines, ready to paste. Secrets are blanked.").clicked() {
            ui.ctx().copy_text(report());
            view.copied = Some(now);
        }
        let open = egui::Button::image_and_text(style::image(icons::FOLDER_OPEN, 14.0).tint(t.fg), "Open the logs folder");
        if ui.add(open).tip(diag::folder().display().to_string()).clicked() {
            let _ = std::fs::create_dir_all(diag::folder());
            let _ = super::open_in_editor(&diag::folder());
        }
    });
    ui.add_space(16.0);

    // The filters: a chip per source, errors only, pause.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for source in Source::ALL {
            let on = !view.hidden.contains(&source);
            if chip(ui, source.name(), on, color(&t, source)).clicked() {
                if on {
                    view.hidden.push(source);
                } else {
                    view.hidden.retain(|s| *s != source);
                }
            }
        }
        ui.add_space(8.0);
        if chip(ui, "errors only", view.errors_only, t.red).clicked() {
            view.errors_only = !view.errors_only;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (icon, hint) =
                if view.paused.is_some() { (icons::PLAY, "Resume") } else { (icons::PAUSE, "Pause: the lines stay as they are") };
            if style::icon_button(ui, icon, hint, view.paused.is_some()).clicked() {
                view.paused = if view.paused.is_some() { None } else { Some(diag::lines()) };
            }
        });
    });
    ui.add_space(8.0);

    let all = view.paused.clone().unwrap_or_else(diag::lines);
    let shown: Vec<&Line> =
        all.iter().filter(|l| !view.hidden.contains(&l.source) && (!view.errors_only || l.kind == Kind::Error)).collect();
    let skipped = shown.len().saturating_sub(SHOWN);
    let mono = egui::FontId::monospace(11.5);
    egui::Frame::new().fill(t.wash(0.04)).corner_radius(style::radius(ui)).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if shown.is_empty() {
            let why = if all.is_empty() { "Nothing written down yet." } else { "No line matches the filters." };
            ui.label(RichText::new(why).weak());
            return;
        }
        if skipped > 0 {
            ui.label(RichText::new(format!("{skipped} older lines in the log files")).small().weak());
        }
        let area =
            egui::ScrollArea::vertical().id_salt("diagnostics lines").max_height(380.0).stick_to_bottom(true).auto_shrink([false, true]);
        style::scrolled(ui, area, [false, true], |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for line in &shown[skipped..] {
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_width = ui.available_width();
                job.append(&line.at, 0.0, egui::TextFormat::simple(mono.clone(), t.dim));
                let c = color(&t, line.source);
                job.append(&format!("{:<8}", line.source.name()), 10.0, egui::TextFormat::simple(mono.clone(), c));
                let text_color = match line.kind {
                    Kind::Error => t.red,
                    Kind::Info => t.fg,
                    Kind::Detail => t.dim,
                };
                job.append(&line.text, 8.0, egui::TextFormat::simple(mono.clone(), text_color));
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                if line.kind == Kind::Error {
                    ui.painter().rect_filled(rect.expand2(egui::vec2(4.0, 1.0)), 3, t.tint(t.red, 0.10));
                }
                ui.painter().galley(rect.min, galley, t.fg);
            }
        });
    });
    ui.add_space(6.0);
    ui.label(RichText::new(format!("Files in {}", diag::folder().display())).small().weak());
    ui.data_mut(|d| d.insert_temp(id, view));
    // New lines come from other threads: look again now and then.
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
}

fn chip(ui: &mut egui::Ui, text: &str, on: bool, color: egui::Color32) -> egui::Response {
    let t = style::theme(ui);
    let (fill, fg) = if on { (t.tint(color, 0.16), color) } else { (egui::Color32::TRANSPARENT, t.dim) };
    let b = egui::Button::new(RichText::new(text).small().color(fg))
        .fill(fill)
        .corner_radius(style::radius(ui))
        .stroke(egui::Stroke::new(1.0, if on { egui::Color32::TRANSPARENT } else { t.line }));
    ui.add(b)
}

fn color(t: &style::Theme, source: Source) -> egui::Color32 {
    match source {
        Source::Pi => t.link,
        Source::Approvals => t.yellow,
        Source::Browser => t.green,
        Source::Mcp => t.accent,
        Source::Frames => t.dim,
        Source::Pier => t.fg,
    }
}

/// What to paste in a bug report: versions, Windows, the settings, the last lines. Secrets were blanked when the
/// lines were kept; the settings hold none.
fn report() -> String {
    let mut out = String::from("Pier bug report\n\n");
    out.push_str(&format!("Pier: {} ({})\n", env!("CARGO_PKG_VERSION"), pier::updates::COMMIT));
    out.push_str(&format!("Windows: {}\n", windows_version()));
    out.push_str(&format!("Pi: {}\n", pi_version()));
    out.push_str(&format!("Log level: {:?}\n", diag::level()));
    let (settings, _) = pier::settings::load(&pier::settings::path());
    if let Ok(json) = serde_json::to_string(&settings) {
        out.push_str(&format!("Settings: {}\n", diag::redact(&json)));
    }
    let lines = diag::lines();
    let from = lines.len().saturating_sub(REPORTED);
    out.push_str(&format!("\nLast {} lines:\n", lines.len() - from));
    for l in &lines[from..] {
        let kind = match l.kind {
            Kind::Error => "ERROR ",
            Kind::Info => "",
            Kind::Detail => "· ",
        };
        out.push_str(&format!("{} {:<8} {kind}{}\n", l.at, l.source.name(), l.text));
    }
    out
}

/// The Pi installed.
pub(super) fn pi_version() -> String {
    pier::updates::pi_version()
}

#[cfg(windows)]
fn windows_version() -> String {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let read = |name: &str| {
        let name = wide(name);
        let mut buf = [0u16; 128];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: reads a string into a local buffer, its size given; the names are NUL-terminated and outlive the call.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 {
            return String::new();
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    };
    format!("{} {} (build {})", read("ProductName"), read("DisplayVersion"), read("CurrentBuild"))
}

#[cfg(not(windows))]
fn windows_version() -> String {
    std::env::consts::OS.into()
}
