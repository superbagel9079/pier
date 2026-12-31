//! Settings: the whole window, a short menu of pages on the left (back, a search, the pages), the page on the right: its
//! title, then a line a setting, its name on the left and its control on the right, a hairline between two. What a
//! setting does is said only where its name is not enough. Every change is saved at once; a theme and a backdrop are
//! tried on the whole window while their list is open.

mod roles;

use super::style::Tip;
use super::{PierApp, icons, open_in_editor, style};
use eframe::egui::{self, Color32, RichText};
use pier::settings::{
    AUTO_DENY, Backdrop, Corners, Gradient, Look, Material, Motion, RESTORE_DAYS, Renderer, SPEND_LIMITS, Settings, TEXT_SIZES, Theme,
};

/// Every page: key, title, icon, and a line on what it is when its title is not enough. Those that share an entry of the
/// menu (`NAV`) are its tabs, or parts of one page.
pub(super) const PAGES: [(&str, &str, icons::Icon, &str); 18] = [
    ("appearance", "Appearance", icons::PALETTE, ""),
    ("conversations", "Conversations", icons::MESSAGE_SQUARE, ""),
    ("scheduled", "Scheduled", icons::CLOCK, ""),
    ("notifications", "Notifications", icons::BELL, ""),
    ("restore", "Restore points", icons::HISTORY, ""),
    ("approvals", "Approvals", icons::SHIELD, ""),
    ("projects", "Projects", icons::FOLDER, ""),
    ("everywhere", "Every project", icons::SLIDERS_HORIZONTAL, ""),
    ("models", "Models", icons::CPU, ""),
    ("skills", "Skills", icons::BOOK_OPEN, "Instructions Pi loads when a task fits them."),
    ("mcp", "MCP servers", icons::PLUG, "Tools and data from other programs and services."),
    ("packages", "Packages", icons::PACKAGE, "Extensions, skills, prompts and themes shared as one, from npm or git."),
    ("accounts", "Accounts", icons::USER, ""),
    (
        "spending",
        "Spending",
        icons::CHART_LINE,
        "What Pi's conversations cost, at the prices it knows. With a subscription: what the same use would cost with a key.",
    ),
    ("health", "Health", icons::HEART_PULSE, ""),
    ("updates", "Updates", icons::DOWNLOAD, ""),
    ("diagnostics", "Diagnostics", icons::BUG, ""),
    ("advanced", "Advanced", icons::SETTINGS, ""),
];
/// The menu: title, icon, the pages under it (the first is where it opens); an empty title is a gap.
const NAV: [(&str, icons::Icon, &[&str]); 12] = [
    ("Appearance", icons::PALETTE, &["appearance"]),
    ("Conversations", icons::MESSAGE_SQUARE, &["conversations"]),
    ("Scheduled", icons::CLOCK, &["scheduled"]),
    ("Approvals", icons::SHIELD, &["approvals"]),
    ("", icons::X, &[]),
    ("Projects", icons::FOLDER, &["projects", "everywhere"]),
    ("Models", icons::CPU, &["models"]),
    ("Add-ons", icons::PLUG, &["skills", "mcp", "packages"]),
    ("Accounts", icons::USER, &["accounts"]),
    ("Spending", icons::CHART_LINE, &["spending"]),
    ("", icons::X, &[]),
    ("System", icons::HEART_PULSE, &["health", "updates", "diagnostics", "advanced"]),
];
/// The entries whose pages are tabs.
const TABBED: [&str; 2] = ["Add-ons", "System"];
/// The page column's width at most.
const WIDTH: f32 = 720.0;

/// One setting: what it says, its control.
struct Row {
    /// The heading it goes under on its page ("" for none).
    section: &'static str,
    /// Drawn across the page, without a name of its own on the left.
    wide: bool,
    title: &'static str,
    help: &'static str,
    /// Its help shows under the pointer only: a list of short names reads better without a line under each.
    quiet: bool,
    control: Control,
}

/// Draws a setting's control and changes it; an error of its own is left to show over the page.
type Control = Box<dyn Fn(&mut egui::Ui, &mut Settings, &mut Option<String>)>;

/// The pages, for the search: key, title, icon.
pub(super) fn pages() -> impl Iterator<Item = (&'static str, &'static str, icons::Icon)> {
    PAGES.iter().map(|p| (p.0, p.1, p.2))
}

pub(super) fn page_id() -> egui::Id {
    egui::Id::NULL.with("settings_page")
}
pub(super) fn open_id() -> egui::Id {
    egui::Id::NULL.with("settings_open_at")
}

/// Opens the settings at `page` on the next frame, from where `PierApp` is not at hand.
pub(super) fn open_at(ctx: &egui::Context, page: &'static str) {
    ctx.data_mut(|d| {
        d.insert_temp(page_id(), page);
        d.insert_temp(query_id(), String::new());
        d.insert_temp(open_id(), true);
    });
}

fn query_id() -> egui::Id {
    egui::Id::NULL.with("settings_query")
}
fn search_id() -> egui::Id {
    egui::Id::NULL.with("settings_search")
}

/// The settings with something tried on, asked for at this frame (`PierApp::try_on` wears them).
fn tried_id() -> egui::Id {
    egui::Id::NULL.with("settings tried")
}

impl PierApp {
    /// What the window wears: the settings, or what a list being gone through tries on.
    pub(super) fn worn(&self) -> &Settings {
        self.tried.as_ref().unwrap_or(&self.settings)
    }

    /// Once a frame: the window wears what a list tried on it at this frame, and its own settings again once nothing does.
    pub(super) fn try_on(&mut self, ctx: &egui::Context) {
        let tried = ctx.data_mut(|d| d.remove_temp::<Settings>(tried_id())).filter(|t| self.settings_open && *t != self.settings);
        if tried != self.tried {
            let was = self.worn().clone();
            self.tried = tried;
            style::change_settings(ctx, &was, self.worn());
            self.background_set = false;
        }
    }

    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.clone();
        let mut close = false;
        let mut page: &'static str = ui.data(|d| d.get_temp(page_id())).unwrap_or(PAGES[0].0);
        // Parts of the Conversations page now.
        if matches!(page, "notifications" | "restore") {
            page = "conversations";
        }
        let mut query: String = ui.data(|d| d.get_temp(query_id())).unwrap_or_default();

        let nav = style::clear(egui::Margin::symmetric(12, 14));
        let nav =
            egui::Panel::left("settings_nav").resizable(false).exact_size(220.0).frame(nav).show_separator_line(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                close = nav_row(ui, "Settings", icons::ARROW_LEFT, 0.0).tip("Back to the conversation (Escape)").clicked();
                ui.add_space(6.0);
                style::search(ui, &mut query, "Search", search_id(), true);
                // "/" goes to the search.
                if !ui.memory(|m| m.focused().is_some()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Slash)) {
                    ui.memory_mut(|m| m.request_focus(search_id()));
                }
                ui.add_space(8.0);
                let health = super::health_page::status(ui, &self.ws);
                let updates = super::updates_page::waiting(ui);
                // In a short window the pages scroll under the search, with the wheel, as the page beside them does.
                let mark = style::paint_mark(ui);
                let list = egui::ScrollArea::vertical()
                    .id_salt("settings_pages")
                    .auto_shrink(false)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let top = ui.cursor().top();
                        // The chosen page's ground, painted once the rows are placed: it slides to another.
                        let ground = ui.painter().add(egui::Shape::Noop);
                        for (title, icon, keys) in NAV {
                            if title.is_empty() {
                                ui.add_space(12.0);
                                continue;
                            }
                            let on = keys.contains(&page) && query.is_empty();
                            let item = nav_row(ui, title, icon, f32::from(u8::from(on)));
                            if on {
                                let (from, to) =
                                    super::motion::stretch(ui.ctx(), page_id(), item.rect.top() - top, item.rect.bottom() - top);
                                let rect = egui::Rect::from_x_y_ranges(item.rect.x_range(), top + from..=top + to);
                                let fill = style::theme(ui).wash(0.13);
                                ui.painter().set(ground, egui::Shape::rect_filled(rect, style::radius(ui), fill));
                            }
                            // What needs you there: a dot, and a click goes to the tab it is about.
                            let (dot, at) = match (title, health, updates) {
                                ("System", None, Some(dot)) => (Some(dot), "updates"),
                                ("System", dot, _) => (dot, keys[0]),
                                _ => (None, keys[0]),
                            };
                            if let Some(dot) = dot {
                                ui.painter().circle_filled(egui::pos2(item.rect.right() - 14.0, item.rect.center().y), 4.0, dot);
                            }
                            if item.clicked() {
                                page = at;
                                query.clear();
                            }
                        }
                        ui.add_space(12.0);
                    });
                style::fade_scrolled(ui, mark, &list, 24.0);
            });

        style::hairline_right(ui, nav.response.rect);
        // This page covers the conversation, its request and the sidebar's mark: a request that waits is said here.
        let waiting = self.ws.tabs.iter().position(|t| !t.t.approvals().is_empty());
        let mut go_to_it = false;
        let error_shown = self.settings_error.clone();
        let PierApp { settings: s, settings_error: error, ws, history, schedule, .. } = self;
        let projects = history.projects.get_or_insert_with(|| pier::projects::Projects::load_folded(pier::projects::path()));
        let mut action = None;
        let mut go = None;
        let mut reopen = None;
        let mut run = None;
        let folders = super::projects_page::listed(ws, projects);
        egui::CentralPanel::default().frame(style::clear(egui::Margin { left: 32, right: 32, top: 26, bottom: 0 })).show(ui, |ui| {
            super::motion::section(ui, page_id().with("waiting"), waiting.is_some(), false, |ui| {
                ui.set_max_width(WIDTH.min(ui.available_width()));
                let button = |ui: &mut egui::Ui| ui.add(style::button(ui, "Go to it")).clicked();
                go_to_it = style::notice(ui, style::theme(ui).yellow, "Pi waits for you", button);
                ui.add_space(16.0);
            });
            // Another page (or what a search found) comes in from its side of the menu.
            let shown = if query.trim().is_empty() { PAGES.iter().position(|p| p.0 == page).unwrap_or(0) } else { PAGES.len() };
            let (come, off) = super::motion::arrival_along(ui.ctx(), page_id().with("arrival"), shown);
            ui.multiply_opacity(come);
            // No scrollbar (the wheel and the fades say there is more); the content fades out at the edges.
            let mark = style::paint_mark(ui);
            let area = egui::ScrollArea::vertical()
                .auto_shrink(false)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.set_max_width(WIDTH.min(ui.available_width()));
                    if let Some(e) = &error_shown {
                        style::notice(ui, style::theme(ui).red, e, |_| ());
                    }
                    let wanted = query.trim().to_lowercase();
                    if wanted.is_empty() {
                        let (_, title, _, lede) = PAGES.iter().find(|p| p.0 == page).copied().unwrap_or(PAGES[0]);
                        let entry = NAV.iter().find(|n| n.2.contains(&page));
                        // Every project's page has a way back beside its title.
                        if page != "everywhere" {
                            ui.label(RichText::new(entry.map_or(title, |n| n.0)).heading());
                            ui.add_space(12.0);
                        }
                        if let Some((_, _, keys)) = entry.filter(|n| TABBED.contains(&n.0)) {
                            let titles = |key: &'static str| (key, PAGES.iter().find(|p| p.0 == key).map_or("", |p| p.1));
                            let tabs: Vec<_> = keys.iter().map(|k| titles(k)).collect();
                            let mut tab = page;
                            // Its first word on the page's edge, its ground reaching past it.
                            style::segmented(ui, &mut tab, &tabs);
                            if tab != page {
                                go = Some(tab);
                            }
                            ui.add_space(14.0);
                        }
                        if !lede.is_empty() {
                            ui.label(RichText::new(lede).small().weak());
                            ui.add_space(12.0);
                        }
                        match page {
                            "projects" => match super::projects_page::projects(ui, ws, projects) {
                                Some(super::projects_page::Action::Everywhere) => go = Some("everywhere"),
                                other => action = other,
                            },
                            "health" => go = super::health_page::show(ui, ws).or(go),
                            "accounts" => super::accounts_page::show(ui),
                            "scheduled" => run = super::schedule_view::show(ui, schedule),
                            "spending" => {
                                reopen = super::spending_page::show(ui);
                                style::section(ui, "Limits", true);
                                groups(ui, page, &rows(page, s), s, error);
                            }
                            "updates" => {
                                super::updates_page::show(ui);
                                ui.add_space(16.0);
                                groups(ui, page, &rows(page, s), s, error);
                            }
                            "diagnostics" => {
                                groups(ui, page, &rows(page, s), s, error);
                                super::diagnostics_page::show(ui);
                            }
                            "everywhere" => {
                                if super::projects_page::everywhere(ui) {
                                    go = Some("projects");
                                }
                            }
                            p if let Some(kind) = super::addons_page::Kind::of(p) => super::addons_page::show(ui, kind, &folders),
                            _ => groups(ui, page, &rows(page, s), s, error),
                        }
                    } else {
                        ui.label(RichText::new("Search").heading());
                        let matches = |r: &Row| r.title.to_lowercase().contains(&wanted) || r.help.to_lowercase().contains(&wanted);
                        let found = PAGES.map(|(key, ..)| rows(key, s).into_iter().filter(matches).collect::<Vec<_>>());
                        let count = found.iter().flatten().count();
                        ui.label(RichText::new(format!("{} for \"{}\"", pier::text::count(count, "setting"), query.trim())).weak());
                        // A page by its name too: some (Skills, Health) have no setting of their own to find.
                        for ((key, title, icon, _), rows) in PAGES.iter().zip(&found) {
                            if rows.is_empty() && title.to_lowercase().contains(&wanted) {
                                ui.add_space(4.0);
                                if super::menu::Item::new(title).icon(*icon).show(ui).clicked() {
                                    go = Some(key);
                                }
                            }
                        }
                        for ((key, title, ..), rows) in PAGES.iter().zip(&found) {
                            if !rows.is_empty() {
                                ui.add_space(20.0);
                                ui.label(RichText::new(*title).small().weak());
                                groups(ui, key, rows, s, error);
                            }
                        }
                    }
                    ui.add_space(style::space::XXXL);
                });
            style::fade_scrolled(ui, mark, &area, 40.0);
            super::motion::shift(ui, mark, egui::vec2(0.0, off));
        });
        if let Some(p) = go {
            page = p;
            query.clear();
        }
        if let Some(super::projects_page::Action::Remove(folder)) = action {
            self.remove_project(&folder);
        }

        if let Some((folder, file)) = reopen {
            self.ws.open(&folder, pier::workspace::Launch::Resume(&file), super::waker(ui.ctx()));
            self.show_tab(self.ws.active);
            close = true;
        }

        if let Some(task) = run {
            self.start_task(task, ui.ctx());
            self.show_tab(self.ws.active);
            close = true;
        }

        // Escape in a field (the search, a key being typed) leaves the field, not the settings.
        close |= style::escape(ui.ctx());
        ui.data_mut(|d| {
            d.insert_temp(page_id(), page);
            d.insert_temp(query_id(), query);
        });
        if close {
            self.settings_open = false;
        }
        if let Some(i) = waiting.filter(|_| go_to_it) {
            self.show_tab(i);
        }
        if self.settings != before {
            if (&self.settings.ui_font, &self.settings.code_font) != (&before.ui_font, &before.code_font) {
                style::set_fonts(ui.ctx(), style::fonts(&self.settings));
            }
            self.settings_changed(before.clone());
            self.settings.publish();
            // From what the window wears: the theme just chosen, when it was being tried on.
            let was = self.tried.take().unwrap_or(before);
            style::change_settings(ui.ctx(), &was, &self.settings);
            self.background_set = false; // the window's own background follows the theme
        }
    }
}

/// An entry of the menu, `on` for the page shown: its ground is painted under it, sliding.
fn nav_row(ui: &mut egui::Ui, title: &str, icon: icons::Icon, on: f32) -> egui::Response {
    let t = style::theme(ui);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on > 0.0, title));
    let on = super::motion::toggle(ui.ctx(), r.id.with("on"), on > 0.0, super::motion::SHOW);
    let lit = style::hover_fade(ui, &r, r.hovered());
    ui.painter().rect_filled(rect, style::radius(ui), t.wash(0.06 * lit * (1.0 - on)));
    let color = style::mix(t.dim, t.fg, lit.max(on));
    let spot = egui::Rect::from_center_size(egui::pos2(rect.left() + 16.0, rect.center().y), egui::vec2(16.0, 16.0));
    style::paint_icon(ui, icon, spot, 16.0, color);
    let g = ui.painter().layout_no_wrap(title.to_owned(), egui::TextStyle::Body.resolve(ui.style()), color);
    ui.painter().galley(egui::pos2(rect.left() + 33.0, rect.center().y - g.size().y / 2.0), g, color);
    style::focus_ring(ui, &r, rect);
    r
}

/// A page's rows by section: its heading, then a line a setting, a hairline between two.
fn groups(ui: &mut egui::Ui, page: &str, rows: &[Row], s: &mut Settings, error: &mut Option<String>) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut last: Option<&str> = None;
    for row in rows {
        if last != Some(row.section) {
            style::section(ui, row.section, last.is_some());
        } else if !row.wide {
            style::hairline(ui);
        }
        last = Some(row.section);
        if row.wide {
            if !row.help.is_empty() {
                ui.label(RichText::new(row.help).small().weak());
                ui.add_space(6.0);
            }
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                (row.control)(ui, s, error);
            });
            ui.add_space(8.0);
            continue;
        }
        // By page too: a search shows both "When Pi finishes", and one id would make their widths fight every frame.
        let id = egui::Id::NULL.with(("settings control", page, row.title));
        let name = |ui: &mut egui::Ui| match row.quiet {
            true => _ = ui.scope(|ui| style::named(ui, row.title, "")).response.tip(row.help),
            false => style::named(ui, row.title, row.help),
        };
        style::setting_row(ui, id, ROW, 220.0, name, |ui| (row.control)(ui, s, error));
    }
}

/// A setting's height at least.
const ROW: f32 = 46.0;

/// The theme's list: each look's colours (background, field, text, accent) as they are in the version shown now.
fn theme_art(ui: &egui::Ui, rect: egui::Rect, look: Look) {
    let p = style::Theme::of_look(look, ui.visuals().dark_mode);
    // Pier's accent is its text colour: its links' blue says more.
    let accent = if p.accent == p.fg { p.link } else { p.accent };
    let corner = style::radius(ui).min(3);
    let mut x = rect.left();
    for (n, color) in [p.bg, p.card, p.fg, accent].into_iter().enumerate() {
        let part = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(rect.width() / 4.0, rect.height()));
        let (left, right) = (if n == 0 { corner } else { 0 }, if n == 3 { corner } else { 0 });
        ui.painter().rect_filled(part, egui::CornerRadius { nw: left, sw: left, ne: right, se: right }, color);
        x = part.right();
    }
    ui.painter().rect_stroke(rect, corner, egui::Stroke::new(1.0, style::theme(ui).line), egui::StrokeKind::Inside);
}

/// What lies behind the window: a gradient, Windows' wallpaper, or a picture of the user's.
#[derive(Clone, Copy, PartialEq)]
enum Behind {
    Gradient(Gradient),
    Wallpaper,
    Picture,
}

const BEHIND: [(Behind, &str); 14] = [
    (Behind::Gradient(Gradient::Off), "Off"),
    (Behind::Gradient(Gradient::Aurora), "Aurora"),
    (Behind::Gradient(Gradient::Mesh), "Mesh"),
    (Behind::Gradient(Gradient::Linear), "Linear"),
    (Behind::Gradient(Gradient::Glow), "Glow"),
    (Behind::Gradient(Gradient::Dusk), "Dusk"),
    (Behind::Gradient(Gradient::Horizon), "Horizon"),
    (Behind::Gradient(Gradient::Halo), "Halo"),
    (Behind::Gradient(Gradient::Corners), "Corners"),
    (Behind::Gradient(Gradient::Dawn), "Dawn"),
    (Behind::Gradient(Gradient::Prism), "Prism"),
    (Behind::Gradient(Gradient::Tide), "Tide"),
    (Behind::Wallpaper, "Windows' wallpaper"),
    (Behind::Picture, "Your picture"),
];

impl Behind {
    fn of(s: &Settings) -> Self {
        match (s.backdrop, &s.backdrop_image) {
            (Backdrop::Gradient, _) => Self::Gradient(s.gradient),
            (Backdrop::Picture, None) => Self::Wallpaper,
            (Backdrop::Picture, Some(_)) => Self::Picture,
        }
    }

    /// `s` with this behind the window; `picture` for the user's own, which leaves `s` as it is when there is none.
    fn on(self, s: &Settings, picture: Option<String>) -> Settings {
        let mut s = s.clone();
        match self {
            Self::Gradient(gradient) => (s.backdrop, s.gradient) = (Backdrop::Gradient, gradient),
            Self::Wallpaper => (s.backdrop, s.backdrop_image) = (Backdrop::Picture, None),
            Self::Picture if picture.is_some() => (s.backdrop, s.backdrop_image) = (Backdrop::Picture, picture),
            Self::Picture => {}
        }
        s
    }
}

/// The user picks a picture for the backdrop.
fn pick_picture() -> Option<String> {
    let dialog =
        rfd::FileDialog::new().set_title("Choose the backdrop picture").add_filter("Images", &["jpg", "jpeg", "png", "bmp", "webp", "gif"]);
    dialog.pick_file().map(|path| path.to_string_lossy().into_owned())
}

/// A row of colours to pick from, then any colour.
fn swatches(ui: &mut egui::Ui, color: &mut [u8; 3]) {
    // Right to left: the "any colour" button first, at the far right.
    ui.color_edit_button_srgb(color).tip("Any colour");
    for c in ACCENTS.iter().rev() {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, color == c, format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
        });
        if response.clicked() {
            *color = *c;
        }
        let t = style::theme(ui);
        ui.painter().circle_filled(rect.center(), 8.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
        if color == c || response.hovered() {
            ui.painter().circle_stroke(rect.center(), 10.0, egui::Stroke::new(1.5, if color == c { t.fg } else { t.dim }));
        }
    }
}

/// The accents offered first: blue, violet, pink, red, orange, green.
const ACCENTS: [[u8; 3]; 6] = [[76, 141, 255], [155, 123, 255], [240, 111, 168], [242, 104, 92], [242, 154, 74], [92, 194, 138]];

fn delay(secs: u64) -> String {
    match secs {
        0 => "Never".into(),
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

/// "$5", "$0.50"; 0 is no limit.
fn dollars(n: f64) -> String {
    match n {
        0.0 => "No limit".into(),
        n if n.fract() == 0.0 => format!("${n}"),
        n => format!("${n:.2}"),
    }
}

/// A dropdown whose labels are made from the values.
fn dropdown_of<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, values: &[T], label: impl Fn(T) -> String) {
    let labels: Vec<(T, String)> = values.iter().map(|&v| (v, label(v))).collect();
    let options: Vec<(T, &str)> = labels.iter().map(|(v, l)| (*v, l.as_str())).collect();
    style::dropdown(ui, value, &options, None);
}

/// `dropdown_of` with a field at the foot of its menu for a value of the user's own: `read` makes it of what is written.
fn dropdown_or_own<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    values: &[T],
    label: impl Fn(T) -> String,
    hint: &str,
    read: impl Fn(&str) -> Option<T>,
) {
    let now = *value;
    let button = style::value_button(ui, &label(now), None::<fn(&egui::Ui, egui::Rect)>);
    let id = button.id.with("own value");
    let (_, open) = super::menu::under(ui, button, |ui| {
        let mut pick = None;
        for v in values.iter().copied().chain((!values.contains(&now)).then_some(now)) {
            if super::menu::Item::new(&label(v)).chosen(v == now).show(ui).clicked() {
                pick = Some(v);
            }
        }
        super::menu::separator(ui);
        let mut written: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let field = super::menu::field(ui, &mut written, hint, icons::PENCIL, 12);
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        // What it was understood as, before it is chosen.
        match read(&written) {
            Some(own) => {
                if super::menu::Item::new(&format!("Set to {}", label(own))).show(ui).clicked() || entered {
                    pick = Some(own);
                }
            }
            None if !written.trim().is_empty() => super::menu::note(ui, hint),
            None => {}
        }
        ui.data_mut(|d| d.insert_temp(id, written));
        if let Some(v) = pick {
            *value = v;
            ui.close();
        }
    });
    if open.is_none() {
        ui.data_mut(|d| d.remove::<String>(id));
    }
}

/// Seconds of "45 s", "5 min" or "1 h"; a number alone is minutes. From 10 s, the time to read a request, to a day.
fn delay_of(written: &str) -> Option<u64> {
    let written = written.trim().to_lowercase().replace(',', ".");
    let (number, unit) = written.split_at(written.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(written.len()));
    let each = match unit.trim() {
        "s" | "sec" | "second" | "seconds" => 1.0,
        "" | "m" | "min" | "minute" | "minutes" => 60.0,
        "h" | "hour" | "hours" => 3600.0,
        _ => return None,
    };
    let secs = (number.parse::<f64>().ok()? * each).round();
    (10.0..=86400.0).contains(&secs).then_some(secs as u64)
}

/// Dollars of "7.5", "7,50" or "$7.50": from a cent to 10,000.
fn dollars_of(written: &str) -> Option<f64> {
    let number = written.trim().trim_start_matches('$').trim_end_matches('$').trim().replace(',', ".");
    let cents = (number.parse::<f64>().ok()? * 100.0).round();
    (1.0..=1_000_000.0).contains(&cents).then_some(cents / 100.0)
}

/// A row of the usual kind.
fn row(
    section: &'static str,
    title: &'static str,
    help: &'static str,
    control: impl Fn(&mut egui::Ui, &mut Settings, &mut Option<String>) + 'static,
) -> Row {
    Row { section, wide: false, title, help, quiet: false, control: Box::new(control) }
}

/// A setting that is on or off.
fn switch_row(section: &'static str, title: &'static str, help: &'static str, on: fn(&mut Settings) -> &mut bool) -> Row {
    row(section, title, help, move |ui, s, _| _ = style::switch(ui, on(s), title))
}

/// The settings of a page; none on those drawn by their own file. Some rows show only while another setting is on.
fn rows(page: &str, s: &Settings) -> Vec<Row> {
    match page {
        "appearance" => appearance_rows(s),
        "conversations" => conversation_rows(),
        "approvals" => approval_rows(),
        "spending" => spending_rows(),
        "models" => model_rows(),
        "updates" => update_rows(),
        "diagnostics" => diagnostic_rows(),
        "advanced" => advanced_rows(),
        _ => vec![],
    }
}

fn appearance_rows(s: &Settings) -> Vec<Row> {
    // Worn by the window for as long as the list is on it.
    let try_with = |ui: &egui::Ui, s: Settings| ui.data_mut(|d| d.insert_temp(tried_id(), s));
    let mut rows = vec![
        row("", "Theme", "", move |ui, s, _| {
            if let Some(tried) = style::dropdown(ui, &mut s.look, &style::LOOKS, Some(&theme_art)) {
                try_with(ui, Settings { look: tried, ..s.clone() });
            }
        }),
        row("", "Dark or light", "", |ui, s, _| {
            style::segmented(ui, &mut s.theme, &[(Theme::System, "Same as Windows"), (Theme::Dark, "Dark"), (Theme::Light, "Light")]);
        }),
        row("", "Accent colour", "", |ui, s, _| {
            #[derive(Clone, Copy, PartialEq)]
            enum From {
                Theme,
                Picture,
                Custom,
            }
            let was = if s.accent_from_picture {
                From::Picture
            } else if s.accent.is_some() {
                From::Custom
            } else {
                From::Theme
            };
            let mut now = was;
            style::segmented(ui, &mut now, &[(From::Theme, "Theme"), (From::Picture, "Wallpaper"), (From::Custom, "Custom")]);
            if now != was {
                s.accent_from_picture = now == From::Picture;
                s.accent = (now == From::Custom).then(|| s.accent.unwrap_or(ACCENTS[0]));
            }
        }),
    ];
    // A grey wallpaper (black and white, snow): nothing vivid to take, so the theme's colour stays. Said, not left to guess.
    if s.accent_from_picture && !style::picture_has_accent() {
        let help = "It is grey, or nearly, so the theme's accent stays. A colourful one, or Custom, changes it.";
        rows.push(row("", "No colour in your wallpaper", help, |_, _, _| {}));
    }
    if s.accent.is_some() && !s.accent_from_picture {
        rows.push(row("", "Your colour", "", |ui, s, _| {
            if let Some(color) = &mut s.accent {
                swatches(ui, color);
            }
        }));
    }
    rows.push(row("Backdrop", "Style", "", move |ui, s, _| {
        let was = Behind::of(s);
        let mut now = was;
        let art = |ui: &egui::Ui, rect: egui::Rect, behind: Behind| match behind {
            // Small: light enough for the style to read, however faint the window's.
            Behind::Gradient(gradient) => {
                ui.painter().add(style::gradient_mesh(&style::theme(ui), &Settings { gradient, ..s.clone() }, rect, 12, 0.45));
                ui.painter().rect_stroke(rect, 0, egui::Stroke::new(1.0, style::theme(ui).line), egui::StrokeKind::Inside);
            }
            _ => style::paint_icon(ui, icons::IMAGE_PLUS, rect, 14.0, style::theme(ui).dim),
        };
        let tried = style::dropdown(ui, &mut now, &BEHIND, Some(&art));
        let another =
            was == Behind::Picture && ui.add(style::button(ui, "Choose…")).tip(s.backdrop_image.as_deref().unwrap_or_default()).clicked();
        if let Some(tried) = tried {
            try_with(ui, tried.on(s, s.backdrop_image.clone()));
        } else if now != was || another {
            let picture = if now != Behind::Picture {
                None
            } else if another {
                pick_picture()
            } else {
                s.backdrop_image.clone().or_else(pick_picture)
            };
            *s = now.on(s, picture);
        }
    }));
    rows.push(row("Backdrop", "Intensity", "", |ui, s, _| _ = style::slider(ui, &mut s.gradient_intensity, 5..=60, "Intensity")));
    let picture = s.backdrop == Backdrop::Picture;
    if !picture {
        rows.extend([
            row("Backdrop", "Colours", "", |ui, s, _| {
                if let Some([first, second]) = &mut s.gradient_colors {
                    ui.color_edit_button_srgb(second).tip("Second colour");
                    ui.color_edit_button_srgb(first).tip("First colour");
                }
                let mut custom = s.gradient_colors.is_some();
                style::segmented(ui, &mut custom, &[(false, "Theme"), (true, "Custom")]);
                if custom != s.gradient_colors.is_some() {
                    s.gradient_colors = custom.then_some([ACCENTS[1], ACCENTS[0]]);
                }
            }),
            switch_row("Backdrop", "Dithering", "No visible bands between two shades.", |s| &mut s.dither),
            switch_row("Backdrop", "Drift", "The light moves, very slowly.", |s| &mut s.gradient_drift),
        ]);
    }
    let sharp_help = if s.subpixel_text && !super::window::subpixel_possible() {
        "This graphics card, or OpenGL, cannot draw letters this way: they keep their grey edges."
    } else if s.subpixel_text != egui::epaint::text::subpixel_rgb() {
        "Restart Pier to see it: the letters already drawn stay as they are."
    } else {
        "Letters drawn by Windows, with your ClearType settings."
    };
    rows.extend([
        switch_row("Backdrop", "Around the window", "Behind the columns and the bars too.", |s| &mut s.gradient_around),
        row("Text", "Font", "", |ui, s, _| font_choice(ui, &mut s.ui_font, &style::installed_fonts().0)),
        row("Text", "Code font", "", |ui, s, _| font_choice(ui, &mut s.code_font, &style::installed_fonts().1)),
        row("Text", "Text size", "", |ui, s, _| dropdown_of(ui, &mut s.text_size, &TEXT_SIZES, |p| format!("{p}%"))),
        switch_row("Text", "Sharp text", sharp_help, |s| &mut s.subpixel_text),
        row("Window", "Corners", "", |ui, s, _| {
            style::segmented(ui, &mut s.corners, &[(Corners::Square, "Square"), (Corners::Slight, "Slight"), (Corners::Round, "Round")]);
        }),
        row("Window", "Animations", "", |ui, s, _| {
            style::segmented(ui, &mut s.motion, &[(Motion::System, "Same as Windows"), (Motion::On, "On"), (Motion::Off, "Off")]);
        }),
        row("Window", "Hover help", "The labels that say what a button does.", |ui, s, _| {
            style::segmented(ui, &mut s.translucent_tips, &[(false, "Solid"), (true, "Translucent")]);
        }),
        row("Window", "Folded conversations", "What shows when you point at a project while their column is folded.", |ui, s, _| {
            _ = style::segmented(ui, &mut s.peek_column, &[(false, "List"), (true, "Column")])
        }),
    ]);
    // What lies behind the window: only under a gradient (a picture covers it, and shows the wallpaper itself).
    if !picture {
        let see_through = s.material.see_through();
        let transparency_effects = super::window::transparency_effects();
        let help = if !transparency_effects {
            "Windows' transparency effects are off (Settings, Personalisation, Colours): turn them on, then restart Pier, \
             for the desktop to show behind it."
        } else if see_through != super::window::opened_see_through() {
            "Restart Pier to see it: Windows makes a window see-through, or opaque again, only when it opens."
        } else {
            "Clear shows the desktop through the gradient."
        };
        rows.push(row("Window", "Material", help, |ui, s, _| {
            style::segmented(ui, &mut s.material, &[(Material::Solid, "Solid"), (Material::Clear, "Clear")]);
        }));
        if see_through && transparency_effects {
            rows.push(row("Window", "Opacity", "", |ui, s, _| _ = style::slider(ui, &mut s.opacity, 20..=100, "Opacity")));
        }
    }
    rows
}

fn conversation_rows() -> Vec<Row> {
    let call = "Call me back";
    let done_help = "The taskbar flashes; a Windows notification too, when Pier is not in front.";
    vec![
        switch_row("", "Fold Pi's steps when it finishes", "Into one line: \"Read 2 files, ran 1 command\".", |s| &mut s.fold_runs),
        row("", "Send with", "The other key makes a new line.", |ui, s, _| {
            style::segmented(ui, &mut s.send_with_ctrl_enter, &[(false, "Enter"), (true, "Ctrl+Enter")]);
        }),
        switch_row("", "Send a dictation when you pause", "Click the microphone instead to read it before you send it.", |s| {
            &mut s.dictation_sends
        }),
        switch_row("", "Wrap long lines in files", "", |s| &mut s.wrap_files),
        row("", "Keep restore points for", "The folder's files, saved before each of your messages.", |ui, s, _| {
            dropdown_of(ui, &mut s.restore_points_days, &RESTORE_DAYS, |d| format!("{d} days"));
        }),
        row(call, "When Pi finishes", done_help, |ui, s, _| {
            style::switch(ui, &mut s.flash_when_done, "Flash the taskbar when Pi finishes");
        }),
        row(call, "When a request waits", "", |ui, s, _| {
            style::switch(ui, &mut s.flash_when_approval, "Flash the taskbar when an approval waits");
        }),
        switch_row(call, "Keep the PC awake while Pi works", "", |s| &mut s.keep_awake),
    ]
}

/// How many sites are allowed; under it, each with a way to take it out, and a field to add one.
fn site_list(ui: &mut egui::Ui, error: &mut Option<String>) {
    let sites = match pier::sites::current() {
        Ok(known) => known.sites,
        Err(e) => {
            *error = Some(format!("The allowed sites cannot be read: {e}"));
            return;
        }
    };
    let label = if sites.is_empty() { "None yet".to_owned() } else { pier::text::count(sites.len(), "site") };
    let mut change: Option<(String, bool)> = None;
    let button = ui.add(style::button(ui, &label));
    super::menu::under(ui, button, |ui| {
        ui.set_width(280.0);
        let id = egui::Id::NULL.with("site to allow");
        let mut written: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let field = super::menu::field(ui, &mut written, "Add a site: example.com", icons::PLUS, 200);
        if field.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && let Some(name) = pier::sites::name(&written)
        {
            change = Some((name, true));
            written.clear();
            field.request_focus();
        }
        ui.data_mut(|d| d.insert_temp(id, written));
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for site in &sites {
                if super::menu::Item::new(site).icon(icons::GLOBE).note("Remove").show(ui).tip("Pi asks there again").clicked() {
                    change = Some((site.clone(), false));
                }
            }
        });
    });
    if let Some((site, add)) = change {
        let done = pier::sites::change(&pier::sites::path(), |s| if add { s.sites.push(site) } else { s.sites.retain(|k| *k != site) });
        if let Err(e) = done {
            *error = Some(format!("The allowed sites were not saved: {e}"));
        }
    }
}

fn approval_rows() -> Vec<Row> {
    vec![
        row("", "Deny a request left unanswered after", "In conversations started from now on.", |ui, s, _| {
            dropdown_or_own(ui, &mut s.auto_deny_secs, &AUTO_DENY, delay, "Your own: 45 s, 5 min, 1 h", delay_of);
        }),
        row("", "Allowed commands", "They run without asking, except in Plan.", |ui, _, error| {
            if ui.add(style::button(ui, "Edit…")).clicked()
                && let Err(e) =
                    pier::allowlist::ensure_file(&pier::allowlist::path()).and_then(|p| open_in_editor(&p).map_err(|e| e.to_string()))
            {
                *error = Some(format!("Cannot open the allowed commands: {e}"));
            }
        }),
        switch_row("", "Hide keys and passwords from the model", "Pi reads \"[hidden by Pier]\". Commands still use the real ones.", |s| {
            &mut s.hide_secrets
        }),
        row("The browser", "Allowed sites", "Pi clicks and types there without asking, except in Plan.", |ui, _, error| {
            site_list(ui, error)
        }),
        row(
            "The browser",
            "Allow all sites",
            "A page can hold text that tries to give Pi orders. Safer: allow each site.",
            |ui, _, error| {
                let mut all = pier::sites::current().is_ok_and(|s| s.all);
                if style::switch(ui, &mut all, "Allow all sites").changed()
                    && let Err(e) = pier::sites::change(&pier::sites::path(), |s| s.all = all)
                {
                    *error = Some(format!("The allowed sites were not saved: {e}"));
                }
            },
        ),
        row("", "Presets", "A name plus Pi options: model, thinking, tools, folder.", |ui, _, error| {
            if ui.add(style::button(ui, "Edit…")).clicked()
                && let Err(e) = pier::presets::ensure_file().and_then(|p| open_in_editor(&p))
            {
                *error = Some(format!("Cannot open presets.json: {e}"));
            }
        }),
    ]
}

fn spending_rows() -> Vec<Row> {
    vec![
        row("", "Ask when a conversation has cost", "Pi waits for your answer before it goes on.", |ui, s, _| {
            dropdown_or_own(ui, &mut s.conversation_limit, &SPEND_LIMITS, dollars, "Your own amount: $7.50", dollars_of);
        }),
        row("", "Ask when a day has cost", "In all your conversations.", |ui, s, _| {
            dropdown_or_own(ui, &mut s.day_limit, &SPEND_LIMITS, dollars, "Your own amount: $7.50", dollars_of);
        }),
    ]
}

fn update_rows() -> Vec<Row> {
    use pier::updates::Every;
    vec![row("", "Check for updates", "When Pier starts. It only looks: you choose what to update.", |ui, s, _| {
        style::segmented(ui, &mut s.update_check, &[(Every::Never, "Never"), (Every::Day, "Daily"), (Every::Week, "Weekly")]);
    })]
}

fn diagnostic_rows() -> Vec<Row> {
    use pier::diag::Level;
    vec![
        row("", "Logs", "Keys and tokens are blanked first.", |ui, s, _| {
            style::segmented(
                ui,
                &mut s.log_level,
                &[(Level::Errors, "Errors"), (Level::Normal, "Normal"), (Level::Everything, "Everything")],
            );
        }),
        row("", "Keep log files for", "Nothing leaves this computer.", |ui, s, _| {
            let days = |d| pier::text::count(d as usize, "day");
            dropdown_of(ui, &mut s.log_days, &pier::settings::LOG_DAYS, days);
        }),
        switch_row("", "Frame meter", "What each frame costs, in the window's corner.", |s| &mut s.frame_meter),
    ]
}

fn advanced_rows() -> Vec<Row> {
    let help = "Applies at the next start. OpenGL uses less memory but froze one PC on resize.";
    vec![row("", "Renderer", help, |ui, s, _| {
        style::segmented(ui, &mut s.renderer, &[(Renderer::Wgpu, "DirectX 12"), (Renderer::OpenGl, "OpenGL")]);
    })]
}

/// What Settings › Models reads from Pi's files, again each second and after each change, and the last error.
struct PiFiles {
    auth: serde_json::Map<String, serde_json::Value>,
    settings: serde_json::Map<String, serde_json::Value>,
    /// The providers of models.json, or why it cannot be read.
    customs: Result<Vec<pier::pi::models::Custom>, String>,
    read_at: Option<std::time::Instant>,
    /// Why the files cannot be read, for as long as they cannot; and why the last change was not made.
    unread: Option<String>,
    error: Option<String>,
    /// A key or sign-in changed: open conversations still use what they started with.
    changed: bool,
}

thread_local! {
    static PI_FILES: std::cell::RefCell<PiFiles> = std::cell::RefCell::new(PiFiles {
        auth: Default::default(),
        settings: Default::default(),
        customs: Ok(vec![]),
        read_at: None,
        unread: None,
        error: None,
        changed: false,
    });
}

/// `f` on Pi's files as last read, read again when older than a second.
fn pi_files<R>(f: impl FnOnce(&mut PiFiles) -> R) -> R {
    use pier::pi::config;
    PI_FILES.with_borrow_mut(|p| {
        if p.read_at.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(1)) {
            p.read_at = Some(std::time::Instant::now());
            match (config::read_object(&config::auth_path()), config::read_object(&config::settings_path())) {
                (Ok(a), Ok(s)) => (p.auth, p.settings, p.unread) = (a, s, None),
                (Err(e), _) | (_, Err(e)) => p.unread = Some(e),
            }
            p.customs = config::read_object(&pier::pi::models::models_path()).map(|file| pier::pi::models::customs(&file));
        }
        f(p)
    })
}

/// A change to Pi's files: its error kept to show, the files read again on the next frame.
fn pi_change(result: Result<(), String>) {
    PI_FILES.with_borrow_mut(|p| {
        p.error = result.err();
        p.read_at = None;
    });
}

/// `pi_change` for what open conversations read when they started: once saved, the page says they keep what they had.
fn keys_changed(result: Result<(), String>) {
    PI_FILES.with_borrow_mut(|p| p.changed |= result.is_ok());
    pi_change(result);
}

/// The model and thinking new conversations start with, the roles, each provider's key, signing in.
fn model_rows() -> Vec<Row> {
    use pier::pi::config;
    let mut rows = Vec::new();
    if let Some(e) = pi_files(|p| p.error.clone().or(p.unread.clone())) {
        let notice = row("", "", "", move |ui, _, _| style::notice(ui, style::theme(ui).red, &e, |_| ()));
        rows.push(Row { wide: true, ..notice });
    }
    let start = "New conversations";
    rows.push(row(start, "Model", "", |ui, _, _| {
        let current = pi_files(|p| config::default_model(&p.settings));
        if let Some(pick) = super::catalog::picker(ui, current.as_deref(), "Pi chooses", egui::Id::NULL.with("default_model")) {
            pi_change(config::set_default_model(&config::settings_path(), pick.as_deref()));
        }
    }));
    rows.push(row(start, "Thinking", "", |ui, _, _| {
        let current = pi_files(|p| config::default_thinking(&p.settings));
        if let Some(pick) = super::catalog::thinking_picker(ui, current.as_deref(), "Pi's default") {
            pi_change(config::set_default_thinking(&config::settings_path(), pick.as_deref()));
        }
    }));

    rows.extend(roles::rows());
    if pi_files(|p| p.changed) {
        let note = row("", "", "", |ui, _, _| {
            let text = "Pi reads keys when a conversation starts: open conversations keep what they had, new ones use the change.";
            ui.add_space(4.0);
            ui.label(RichText::new(text).small().weak());
        });
        rows.push(Row { wide: true, ..note });
    }
    rows
}

/// The provider being added or edited in Settings › Models, and the models a server was asked for.
#[derive(Default)]
struct CustomEdit {
    /// The provider in the form, and its id before the edit (`None`: a new one).
    form: Option<(pier::pi::models::Custom, Option<String>)>,
    /// Its models, one a line, as typed.
    models: String,
    finding: Option<std::sync::mpsc::Receiver<Result<Vec<String>, String>>>,
    /// The provider whose Remove asks to be clicked again.
    removing: Option<String>,
    note: Option<String>,
}

thread_local! {
    static CUSTOM: std::cell::RefCell<CustomEdit> = std::cell::RefCell::new(CustomEdit::default());
}
/// The servers of Pi's models.json (on this PC, or any compatible address), a line each.
fn custom_models(ui: &mut egui::Ui) {
    use pier::pi::models;
    let t = style::theme(ui);
    let customs = match pi_files(|p| p.customs.clone()) {
        Ok(customs) => customs,
        // Never as if there were none: a file with comments (Pi takes them, Pier cannot keep them) is edited by hand.
        Err(e) => {
            let e = format!("{e}. Pier leaves this file as it is: edit it by hand (it has comments, or a mistake).");
            style::notice(ui, t.red, &e, |_| ());
            return;
        }
    };
    for c in &customs {
        let name = c.shown_name();
        roles::line(ui, name, |ui| {
            if CUSTOM.with_borrow(|e| e.removing.as_deref() == Some(c.id.as_str())) {
                if ui.add(style::button(ui, "Cancel")).clicked() {
                    CUSTOM.with_borrow_mut(|e| e.removing = None);
                }
                if ui.add(style::button(ui, RichText::new("Remove it").color(t.red))).tip("Removes it from Pi's models.json").clicked() {
                    keys_changed(models::remove(&models::models_path(), &c.id));
                    CUSTOM.with_borrow_mut(|e| e.removing = None);
                }
                return;
            }
            roles::more(ui, name, |ui| {
                if super::menu::Item::new("Edit…").icon(icons::PENCIL).show(ui).clicked() {
                    CUSTOM.with_borrow_mut(|e| {
                        e.models = c.models.join("\n");
                        e.form = Some((c.clone(), Some(c.id.clone())));
                        e.note = None;
                    });
                    ui.close();
                }
                if super::menu::Item::new("Remove…").icon(icons::TRASH).danger().show(ui).clicked() {
                    CUSTOM.with_borrow_mut(|e| e.removing = Some(c.id.clone()));
                    ui.close();
                }
            });
            let n = c.models.len();
            ui.label(RichText::new(pier::text::count(n, "model")).small().color(t.dim)).tip(format!(
                "{}: {}",
                c.base_url,
                c.models.join(", ")
            ));
        });
    }
}

/// Opens the form on a new server like `preset`; a second one of the same kind gets its own id.
fn add_custom(preset: &pier::pi::models::Preset) {
    let mut c = pier::pi::models::Custom::from_preset(preset);
    let customs = pi_files(|p| p.customs.clone()).unwrap_or_default();
    let mut n = 2;
    while customs.iter().any(|o| o.id == c.id) {
        c.id = format!("{}-{n}", preset.id);
        n += 1;
    }
    CUSTOM.with_borrow_mut(|e| {
        e.models.clear();
        e.form = Some((c, None));
        e.note = None;
    });
}

/// For the previews: the form open on a new Ollama server with two models.
#[cfg(test)]
pub(super) fn preview_custom_form() {
    let mut c = pier::pi::models::Custom::from_preset(&pier::pi::models::PRESETS[0]);
    c.models = vec!["qwen2.5-coder:7b".into(), "llama3.2:3b".into()];
    CUSTOM.with_borrow_mut(|e| {
        e.models = c.models.join("\n");
        e.form = Some((c, None));
        e.note = Some("Found 2 models. Keep the lines you want.".into());
    });
}

/// The form of a provider: name, id, address, API, key, its models (found on the server, or typed), Save.
fn custom_form(ui: &mut egui::Ui) {
    use pier::pi::models::{self, APIS};
    let t = style::theme(ui);
    let Some((mut c, was)) = CUSTOM.with_borrow(|e| e.form.clone()) else { return };
    let mut text = CUSTOM.with_borrow(|e| e.models.clone());
    // The server's answer, once it came.
    if let Some(found) = CUSTOM.with_borrow(|e| e.finding.as_ref().and_then(|r| r.try_recv().ok())) {
        CUSTOM.with_borrow_mut(|e| e.finding = None);
        match found {
            Ok(ids) if ids.is_empty() => CUSTOM.with_borrow_mut(|e| e.note = Some("The server has no model loaded.".into())),
            Ok(ids) => {
                text = ids.join("\n");
                let n = ids.len();
                CUSTOM.with_borrow_mut(|e| e.note = Some(format!("Found {}. Keep the lines you want.", pier::text::count(n, "model"))));
            }
            Err(err) => CUSTOM.with_borrow_mut(|e| e.note = Some(err)),
        }
    }
    let finding = CUSTOM.with_borrow(|e| e.finding.is_some());
    if finding {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    ui.label(style::strong(if was.is_some() { format!("Edit {}", c.shown_name()) } else { format!("Add {}", c.shown_name()) }));
    let field_width = 320.0;
    let wash = t.wash(0.06);
    fn line(text: &mut String, width: f32, wash: Color32) -> egui::TextEdit<'_> {
        egui::TextEdit::singleline(text).desired_width(width).background_color(wash).margin(egui::vec2(8.0, 6.0))
    }
    egui::Grid::new("custom_provider").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
        let l = ui.label("Name");
        ui.add(line(&mut c.name, field_width, wash).hint_text("What Pier shows")).labelled_by(l.id);
        ui.end_row();
        let l = ui.label("Id").tip("How Pi names it: provider/model");
        ui.add(line(&mut c.id, field_width, wash).font(egui::TextStyle::Monospace)).labelled_by(l.id);
        ui.end_row();
        let l = ui.label("Address");
        ui.add(line(&mut c.base_url, field_width, wash).font(egui::TextStyle::Monospace)).labelled_by(l.id);
        ui.end_row();
        ui.label("API");
        // One Pier has no name for (or none: each model says its own) stays as it is until another is chosen.
        let was = c.api.clone();
        let mut api = was.as_str();
        let mut options = APIS.to_vec();
        if !APIS.iter().any(|(a, _)| *a == api) {
            options.push((api, if api.is_empty() { "Set by each model" } else { api }));
        }
        style::dropdown(ui, &mut api, &options, None);
        c.api = api.to_owned();
        ui.end_row();
        let l = ui.label("Key").tip("A local server ignores it, but Pi needs one to list the models");
        ui.add(line(&mut c.api_key, field_width, wash).password(true).hint_text("A key, $VARIABLE or !command")).labelled_by(l.id);
        ui.end_row();
    });
    // Its models: found on the server, or typed.
    let label = ui.horizontal(|ui| {
        let label = ui.label("Models");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let local = c.base_url.starts_with("http://");
            let button = ui.add_enabled(local && !finding, egui::Button::new(if finding { "Asking the server…" } else { "Find models" }));
            let button = button.tip(if local { "Asks the server which models it has" } else { "For a local http:// address" });
            if button.clicked() {
                let (tx, rx) = std::sync::mpsc::channel();
                let (url, key, ctx) = (c.base_url.clone(), c.api_key.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let _ = tx.send(models::discover(&url, &key));
                    ctx.request_repaint();
                });
                CUSTOM.with_borrow_mut(|e| (e.finding, e.note) = (Some(rx), None));
            }
        });
        label
    });
    ui.add(
        egui::TextEdit::multiline(&mut text)
            .desired_width(f32::INFINITY)
            .desired_rows(4)
            .font(egui::TextStyle::Monospace)
            .background_color(wash)
            .margin(egui::vec2(8.0, 6.0))
            .hint_text("One model id a line: qwen2.5-coder:7b"),
    )
    .labelled_by(label.inner.id);
    c.models = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
    if let Some(note) = CUSTOM.with_borrow(|e| e.note.clone()) {
        ui.label(RichText::new(note).small().color(t.dim));
    }
    let problem = c.problem();
    let mut close = false;
    ui.horizontal(|ui| {
        let save = ui.add_enabled(problem.is_none(), egui::Button::new("Save"));
        if let Some(p) = problem {
            ui.label(RichText::new(p).small().color(t.dim));
        }
        if save.clicked() {
            match models::save(&models::models_path(), &c, was.as_deref()) {
                Ok(()) => {
                    close = true;
                    keys_changed(Ok(()));
                }
                Err(e) => CUSTOM.with_borrow_mut(|s| s.note = Some(e)),
            }
        }
        if ui.add(style::button(ui, "Cancel")).clicked() {
            close = true;
        }
    });
    CUSTOM.with_borrow_mut(|e| {
        if close {
            *e = CustomEdit::default();
        } else {
            e.form = Some((c, was));
            e.models = text;
        }
    });
}

/// A dot and a few words, at the left of a row's buttons.
fn status(ui: &mut egui::Ui, text: &str, color: Color32) {
    let t = style::theme(ui);
    ui.label(RichText::new(text).small().color(t.dim));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
}

/// A font among those this PC has; a name from elsewhere shows as the first.
fn font_choice(ui: &mut egui::Ui, font: &mut String, installed: &[&'static str]) {
    let Some(&first) = installed.first() else { return };
    let mut pick = installed.iter().copied().find(|f| *f == font.as_str()).unwrap_or(first);
    let options: Vec<(&str, &str)> = installed.iter().map(|f| (*f, *f)).collect();
    style::dropdown(ui, &mut pick, &options, None);
    if pick != font.as_str() {
        *font = pick.to_owned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_reached_from_the_menu() {
        for (key, title, ..) in PAGES {
            let part = matches!(key, "notifications" | "restore"); // of the Conversations page
            assert!(part || NAV.iter().any(|n| n.2.contains(&key)), "{title}");
        }
        assert!(NAV.iter().flat_map(|n| n.2).all(|key| PAGES.iter().any(|p| p.0 == *key)));
    }

    #[test]
    fn a_delay_and_an_amount_are_read_as_people_write_them() {
        let delays = ["45", "45 s", "1,5 min", "2h", "9 s", "2 days", "", "min", "1.2.3"].map(delay_of);
        assert_eq!(delays, [Some(2700), Some(45), Some(90), Some(7200), None, None, None, None, None]);
        let amounts = ["7.5", "7,50 $", "$20", "0.001", "0", "-5", "inf", "nan", "a lot"].map(dollars_of);
        assert_eq!(amounts, [Some(7.5), Some(7.5), Some(20.0), None, None, None, None, None, None]);
        assert_eq!([90, 7200].map(delay), ["90 s", "2 h"]);
    }

    #[test]
    fn the_backdrop_list_changes_only_what_lies_behind() {
        let own = Settings { backdrop_image: Some("a.png".into()), ..Settings::default() };
        for (behind, name) in BEHIND {
            let s = behind.on(&own, own.backdrop_image.clone());
            assert!(Behind::of(&s) == behind, "{name}");
            assert_eq!(s.look, own.look);
        }
        assert_eq!(Behind::Picture.on(&own, None), own, "no picture chosen: as it was");
    }
}
