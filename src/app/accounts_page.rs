//! Settings › Accounts: who is signed in to GitHub, GitLab and Forgejo, through each forge's own tool. Adding an
//! account signs in in the browser (GitHub: a one-time code shown here) or in the tool's own window; Pier never
//! sees a password or a token. The sign-in card is also shown in the Git view, where Pi's requests land.

use super::{icons, style};
use eframe::egui::{self, RichText};
use pier::forge::{self, Account, Forge, Phase};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Read again after this long while shown (an account added in a terminal shows up by itself).
const STALE: Duration = Duration::from_secs(20);

#[derive(Default, Clone)]
struct Known {
    /// The tool's version line; `None` when it is not installed.
    version: Option<String>,
    accounts: Vec<Account>,
    error: Option<String>,
    at: Option<Instant>,
    loading: bool,
    /// What the last sign-out or switch said, when it failed.
    said: Option<String>,
}

static KNOWN: Mutex<Option<HashMap<Forge, Known>>> = Mutex::new(None);

fn with<R>(f: Forge, act: impl FnOnce(&mut Known) -> R) -> R {
    let mut s = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    act(s.get_or_insert_with(HashMap::new).entry(f).or_default())
}

/// What is known of `forge`'s tool and accounts, read again in the background when stale.
fn known(ctx: &egui::Context, f: Forge) -> Known {
    let go = with(f, |k| {
        let stale = k.at.is_none_or(|at| at.elapsed() > STALE);
        let go = stale && !k.loading;
        if go {
            k.loading = true;
        }
        go
    });
    if go {
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let version = forge::version(f);
            let read = if version.is_some() { forge::accounts(f) } else { Ok(vec![]) };
            with(f, |k| {
                k.version = version;
                match read {
                    Ok(a) => {
                        k.accounts = a;
                        k.error = None;
                    }
                    Err(e) => k.error = Some(e),
                }
                k.at = Some(Instant::now());
                k.loading = false;
            });
            ctx.request_repaint();
        });
    }
    ctx.request_repaint_after(STALE);
    with(f, |k| k.clone())
}

/// Reads every forge again on the next frame (after a sign-in, a sign-out, an install).
fn forget(f: Forge) {
    with(f, |k| k.at = None);
}

/// The account `gh`/`glab`/`tea` uses on `host`, as last read: `None` while unknown, `Some(None)` when none.
pub(super) fn account_for(ctx: &egui::Context, f: Forge, host: &str) -> Option<Option<Account>> {
    let k = known(ctx, f);
    k.at?;
    Some(k.accounts.into_iter().filter(|a| a.host.eq_ignore_ascii_case(host) && !a.broken).max_by_key(|a| a.active))
}

/// The forge's icon.
pub(super) fn icon(f: Forge) -> icons::Icon {
    match f {
        Forge::GitHub => icons::GITHUB,
        Forge::GitLab => icons::GITLAB,
        Forge::Forgejo => icons::GIT_FORK,
    }
}

fn host_id(f: Forge) -> egui::Id {
    egui::Id::NULL.with(("account host", f.key()))
}

pub(super) fn show(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("GitHub, GitLab and Forgejo keep your accounts in their own tools (gh, glab, tea) and Windows' credential store. Pi uses the same accounts in its terminal; it asks before signing in.")
            .small()
            .weak(),
    );
    ui.add_space(12.0);
    if sign_in_card(ui) {
        ui.add_space(12.0);
    }
    for f in forge::ALL {
        forge_card(ui, f);
        ui.add_space(12.0);
    }
}

fn forge_card(ui: &mut egui::Ui, f: Forge) {
    let t = style::theme(ui);
    let k = known(ui.ctx(), f);
    let running = forge::sign_in_state().is_some_and(|s| s.running());
    style::card(ui).inner_margin(egui::Margin::symmetric(16, 0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        // The forge, its tool and version.
        let line = ui.horizontal(|ui| {
            ui.set_min_height(60.0);
            let (slot, _) = ui.allocate_exact_size(egui::vec2(30.0, 1.0), egui::Sense::hover());
            ui.add_space(4.0);
            let detail = match (&k.version, k.at) {
                (_, None) => "Looking…".to_owned(),
                (Some(v), _) => v.clone(),
                (None, _) => format!("{} is not installed", f.cli()),
            };
            text(ui, f.name(), &detail);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if k.at.is_some() && k.version.is_none() {
                    if ui
                        .add(style::primary(ui, &format!("Install {}", f.cli())))
                        .on_hover_text(format!("winget install --id {} -e", f.winget()))
                        .clicked()
                        && let Err(e) = forge::install(f)
                    {
                        with(f, |k| k.said = Some(e));
                    }
                    if ui
                        .add(
                            egui::Button::image(style::image(icons::REFRESH, 14.0).tint(t.dim).alt_text("Look again"))
                                .frame_when_inactive(false),
                        )
                        .on_hover_text("Look again")
                        .clicked()
                    {
                        forget(f);
                    }
                } else if k.version.is_some() {
                    // The public forge by default; a company's or one's own server on asking.
                    let other_id = host_id(f).with("other");
                    let other = ui.data(|d| d.get_temp::<bool>(other_id).unwrap_or(false));
                    let mut host: String = ui.data(|d| d.get_temp(host_id(f))).unwrap_or_default();
                    let wanted = if other && !host.trim().is_empty() { host.trim().to_owned() } else { f.default_host().to_owned() };
                    let b = egui::Button::image_and_text(style::image(icons::PLUS, 14.0).tint(t.fg), "Add an account");
                    if ui.add_enabled(!running && forge::valid_host(&wanted), b).on_hover_text(format!("Sign in on {wanted}")).clicked() {
                        forge::start_sign_in(f, &wanted, None);
                    }
                    if other {
                        // Back to the public forge: the field goes, and what was typed with it.
                        let close = egui::Button::image(style::image(icons::X, 12.0).tint(t.dim).alt_text("Back to the public server"))
                            .frame_when_inactive(false);
                        if ui.add(close).on_hover_text(format!("Back to {}", f.default_host())).clicked() {
                            host.clear();
                            ui.data_mut(|d| d.insert_temp(other_id, false));
                        } else {
                            ui.add(egui::TextEdit::singleline(&mut host).desired_width(150.0).hint_text("git.example.com"));
                        }
                        ui.data_mut(|d| d.insert_temp(host_id(f), host));
                    } else if ui
                        .add(egui::Label::new(RichText::new("Another server").small().color(t.link)).sense(egui::Sense::click()))
                        .on_hover_text(format!("An account on a server of your own or your company's, not {}", f.default_host()))
                        .clicked()
                    {
                        ui.data_mut(|d| d.insert_temp(other_id, true));
                    }
                }
            });
            slot
        });
        paint_logo(ui, icon(f), line.inner, line.response.rect);
        // Its accounts.
        for a in &k.accounts {
            ui.painter().hline(ui.max_rect().x_range().expand(16.0), ui.cursor().top(), egui::Stroke::new(1.0, t.line));
            let line = ui.horizontal(|ui| {
                ui.set_min_height(52.0);
                let (slot, _) = ui.allocate_exact_size(egui::vec2(30.0, 1.0), egui::Sense::hover());
                ui.add_space(4.0);
                let state = if a.broken {
                    "Signed out by the forge: sign in again".to_owned()
                } else if a.active {
                    format!("{} · in use", a.host)
                } else {
                    a.host.clone()
                };
                text(ui, &a.user, &state);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let out = egui::Button::image_and_text(style::image(icons::LOG_OUT, 14.0).tint(t.fg), "Sign out");
                    if ui.add(out).clicked() {
                        let a = a.clone();
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let r = forge::sign_out(&a);
                            with(a.forge, |k| k.said = r.err());
                            forget(a.forge);
                            ctx.request_repaint();
                        });
                    }
                    if a.forge == Forge::GitHub
                        && !a.active
                        && !a.broken
                        && ui.button("Use this one").on_hover_text("gh auth switch").clicked()
                    {
                        let a = a.clone();
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let r = forge::switch(&a);
                            with(a.forge, |k| k.said = r.err());
                            forget(a.forge);
                            ctx.request_repaint();
                        });
                    }
                    if a.broken && ui.add_enabled(!running, egui::Button::new("Sign in again")).clicked() {
                        forge::start_sign_in(a.forge, &a.host, None);
                    }
                });
                slot
            });
            let r = egui::Rect::from_center_size(egui::pos2(line.inner.center().x, line.response.rect.center().y), egui::vec2(16.0, 16.0));
            style::image(icons::USER, 16.0).tint(if a.broken { t.red } else { t.dim }).paint_at(ui, r);
        }
        if let Some(e) = k.error.as_ref().or(k.said.as_ref()) {
            ui.painter().hline(ui.max_rect().x_range().expand(16.0), ui.cursor().top(), egui::Stroke::new(1.0, t.line));
            ui.add_space(10.0);
            ui.add(egui::Label::new(RichText::new(e).small().color(t.red)).wrap());
            ui.add_space(10.0);
        }
    });
}

fn text(ui: &mut egui::Ui, title: &str, detail: &str) {
    ui.vertical(|ui| {
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(title);
        ui.add(egui::Label::new(RichText::new(detail).small().weak()).truncate());
        ui.add_space(12.0);
    });
}

fn paint_logo(ui: &mut egui::Ui, icon: icons::Icon, slot: egui::Rect, row: egui::Rect) {
    let t = style::theme(ui);
    let r = egui::Rect::from_center_size(egui::pos2(slot.center().x, row.center().y), egui::vec2(30.0, 30.0));
    ui.painter().rect_filled(r, style::radius(ui), t.wash(0.06));
    style::image(icon, 16.0).tint(t.fg).paint_at(ui, egui::Rect::from_center_size(r.center(), egui::vec2(16.0, 16.0)));
}

/// The sign-in going on (or just finished): what to do, the code to enter, the account once it is there.
/// Returns whether it drew anything.
pub(super) fn sign_in_card(ui: &mut egui::Ui) -> bool {
    let Some(s) = forge::sign_in_state() else { return false };
    let t = style::theme(ui);
    if s.running() {
        // The spinner turns at the screen's pace.
        ui.ctx().request_repaint();
    } else {
        // The new account shows in the list: read once more when it ends.
        let id = egui::Id::NULL.with(("sign-in read", s.started));
        if !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
            ui.data_mut(|d| d.insert_temp(id, true));
            forget(s.forge);
        }
    }
    style::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            ui.add(style::image(icon(s.forge), 16.0).tint(t.fg));
            ui.label(style::strong(format!("Signing in to {}", s.forge.name())));
            ui.label(RichText::new(&s.host).small().weak());
            if s.running() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        forge::cancel();
                    }
                });
            } else {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::image(style::image(icons::X, 12.0).tint(t.dim).alt_text("Close")).frame_when_inactive(false))
                        .on_hover_text("Close")
                        .clicked()
                    {
                        forge::dismiss();
                    }
                });
            }
        });
        if let Some(why) = &s.asked_by_pi {
            ui.label(RichText::new(format!("Pi asked: {why}")).small().weak());
        }
        let waiting = |ui: &mut egui::Ui, what: &str| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                style::spinner(ui, r, 12.0, t.yellow);
                ui.label(RichText::new(what).small().color(t.yellow));
            });
        };
        match &s.phase {
            Phase::Starting => waiting(ui, &format!("Starting {}…", s.forge.cli())),
            Phase::Code { code, url } => {
                ui.label(RichText::new("Enter this code on the page that opens, then allow the access:").small());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(code).monospace().size(20.0).strong());
                    if ui.add(style::primary(ui, "Copy and open")).on_hover_text(url).clicked() {
                        ui.ctx().copy_text(code.clone());
                        open_link(url);
                    }
                });
                waiting(ui, &format!("Waiting for you on {}…", s.host));
            }
            Phase::Window => {
                ui.label(
                    RichText::new(format!(
                        "{} asks its questions in the window that opened. Pier waits for the account to show.",
                        s.forge.cli()
                    ))
                    .small(),
                );
                waiting(ui, "Waiting for the account…");
            }
            Phase::Done { user } => {
                ui.horizontal(|ui| {
                    ui.add(style::image(icons::CHECK, 14.0).tint(t.green));
                    ui.label(RichText::new(format!("Signed in as {user}")).color(t.green));
                });
                ui.label(RichText::new("git, Pi and the Git view now use this account.").small().weak());
            }
            Phase::Failed(e) => {
                ui.horizontal(|ui| {
                    ui.add(style::image(icons::CIRCLE_X, 14.0).tint(t.red));
                    ui.add(egui::Label::new(RichText::new(e).small().color(t.red)).wrap());
                });
                ui.horizontal(|ui| {
                    // The tool is missing: install it (winget, in its own window), then try again.
                    if forge::find(s.forge).is_none() && ui.add(style::primary(ui, &format!("Install {}", s.forge.cli()))).clicked() {
                        let _ = forge::install(s.forge);
                        forget(s.forge);
                    }
                    if ui.button("Try again").clicked() {
                        forge::start_sign_in(s.forge, &s.host, s.asked_by_pi.clone());
                    }
                });
            }
        }
        ui.label(RichText::new("Pier never sees your password or token.").small().weak());
    });
    true
}

fn open_link(url: &str) {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c == '"') {
        return;
    }
    let _ = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
}
