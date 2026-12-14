//! Settings, as pier-interface's: the whole window, a menu of pages on the left (Back to Pier, a search, the pages
//! by group), the page on the right: its title, one line on what it is for, its rows on a card (what a setting does
//! on the left, its control on the right). Every change is saved at once.

mod roles;

use super::style::Tip;
use super::{PierApp, icons, open_in_editor, style};
use eframe::egui::{self, Color32, RichText};
use pier::settings::{
    self, AUTO_DENY, Backdrop, Corners, Gradient, Look, Material, Motion, RESTORE_DAYS, Renderer, Settings, TEXT_SIZES, Theme,
};

/// The pages: key, title, icon, group, what it is for.
const PAGES: [(&str, &str, icons::Icon, &str, &str); 16] = [
    ("appearance", "Appearance", icons::PALETTE, "Pier", "Theme, accent, backdrop, fonts and the window."),
    ("conversations", "Conversations", icons::MESSAGE_SQUARE, "Pier", "What the conversation view shows and does."),
    ("notifications", "Notifications", icons::BELL, "Pier", "When Pier calls you back."),
    ("projects", "Projects", icons::FOLDER, "Pi", "Each project's name, icon and colour in Pier, and how Pi works in it."),
    ("everywhere", "Everywhere", icons::SLIDERS_HORIZONTAL, "Pi", "What Pi is told in every project."),
    ("skills", "Skills", icons::SPARKLES, "Pi", "Instructions Pi loads when a task fits them, everywhere or in one project."),
    ("mcp", "MCP servers", icons::PLUG, "Pi", "Tools and data from other programs and services, through the Model Context Protocol."),
    ("packages", "Packages", icons::PACKAGE, "Pi", "Extensions, skills, prompts and themes shared as one, from npm or git."),
    ("models", "Models", icons::CPU, "Pi", "The providers Pi may use, and the model new conversations start with."),
    ("accounts", "Accounts", icons::USER, "Pi", "GitHub, GitLab and Forgejo: the accounts git and Pi work with."),
    ("approvals", "Approvals", icons::SHIELD, "Pi", "What Pi may do without asking, and how long a request waits for you."),
    ("restore", "Restore points", icons::HISTORY, "Pi", "The folder's files, saved before each of your messages."),
    ("health", "Health", icons::HEART_PULSE, "More", "Whether what Pier leans on is there and answering."),
    ("updates", "Updates", icons::DOWNLOAD, "More", "New versions of Pier, Pi and what they use."),
    ("diagnostics", "Diagnostics", icons::BUG, "More", "What Pier writes down, to find a bug or see what is slow."),
    ("advanced", "Advanced", icons::SETTINGS, "More", "How Pier draws its window."),
];
/// The page column's width at most.
const WIDTH: f32 = 720.0;

/// One setting: where it is, what it says, its control.
struct Row<'a> {
    page: &'static str,
    /// The heading it goes under on its page ("" for none).
    section: &'static str,
    /// Drawn across the page, not on a card (the galleries).
    wide: bool,
    title: &'static str,
    help: &'static str,
    control: Box<dyn FnMut(&mut egui::Ui) + 'a>,
}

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

impl PierApp {
    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.clone();
        let mut close = false;
        let mut page: &'static str = ui.data(|d| d.get_temp(page_id())).unwrap_or(PAGES[0].0);
        let mut query: String = ui.data(|d| d.get_temp(query_id())).unwrap_or_default();

        let nav = style::clear(egui::Margin::symmetric(12, 14));
        let nav =
            egui::Panel::left("settings_nav").resizable(false).exact_size(220.0).frame(nav).show_separator_line(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let t = style::theme(ui);
                let back = egui::Button::image_and_text(
                    style::image(icons::ARROW_LEFT, 14.0).tint(t.dim),
                    RichText::new("Back to Pier").color(t.dim),
                )
                .frame_when_inactive(false);
                close = ui.add(back).tip("Escape").clicked();
                ui.add_space(8.0);
                style::search(ui, &mut query, "Search settings", search_id(), true);
                // "/" goes to the search, as in pier-interface.
                if !ui.memory(|m| m.focused().is_some()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Slash)) {
                    ui.memory_mut(|m| m.request_focus(search_id()));
                }
                let mut group = "";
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
                        for (key, title, icon, in_group, _) in PAGES {
                            if in_group != group {
                                group = in_group;
                                ui.add_space(14.0);
                                ui.label(RichText::new(group).small().weak());
                                ui.add_space(4.0);
                            }
                            let on = page == key && query.is_empty();
                            let item = egui::Button::selectable(on, (style::image(icon, 16.0).tint(if on { t.fg } else { t.dim }), title))
                                .min_size(egui::vec2(ui.available_width(), 32.0));
                            let item = ui.add(item);
                            let dot = match key {
                                "health" => health,
                                "updates" => updates,
                                _ => None,
                            };
                            if let Some(dot) = dot {
                                ui.painter().circle_filled(egui::pos2(item.rect.right() - 14.0, item.rect.center().y), 4.0, dot);
                            }
                            if item.clicked() {
                                page = key;
                                query.clear();
                            }
                        }
                        ui.add_space(12.0);
                    });
                style::fade_scrolled(ui, mark, &list, 24.0);
            });

        style::hairline_right(ui, nav.response.rect);
        let error_shown = self.settings_error.clone();
        let PierApp { settings: s, settings_error: error, ws, history, .. } = self;
        let projects = history.projects.get_or_insert_with(|| pier::projects::Projects::load_folded(pier::projects::path()));
        let mut action = None;
        let mut go = None;
        let folders = super::projects_page::listed(ws, projects);
        let mut rows = rows(s, error);
        rows.extend(model_rows());
        egui::CentralPanel::default().frame(style::clear(egui::Margin { left: 32, right: 32, top: 26, bottom: 0 })).show(ui, |ui| {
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
                        let (_, title, _, _, lede) = PAGES.iter().find(|p| p.0 == page).copied().unwrap_or(PAGES[0]);
                        ui.label(RichText::new(title).heading());
                        ui.label(RichText::new(lede).weak());
                        ui.add_space(16.0);
                        match page {
                            "projects" => action = super::projects_page::projects(ui, ws, projects),
                            "health" => go = super::health_page::show(ui, ws),
                            "accounts" => super::accounts_page::show(ui),
                            "updates" => {
                                super::updates_page::show(ui);
                                ui.add_space(16.0);
                                groups(ui, rows.iter_mut().filter(|r| r.page == page));
                            }
                            "diagnostics" => {
                                groups(ui, rows.iter_mut().filter(|r| r.page == page));
                                super::diagnostics_page::show(ui);
                            }
                            "everywhere" => super::projects_page::everywhere(ui),
                            p if let Some(kind) = super::addons_page::Kind::of(p) => super::addons_page::show(ui, kind, &folders),
                            _ => groups(ui, rows.iter_mut().filter(|r| r.page == page)),
                        }
                    } else {
                        ui.label(RichText::new("Search").heading());
                        let matches = |r: &Row| r.title.to_lowercase().contains(&wanted) || r.help.to_lowercase().contains(&wanted);
                        let found = rows.iter().filter(|r| matches(r)).count();
                        ui.label(
                            RichText::new(format!("{found} setting{} for \"{}\"", if found == 1 { "" } else { "s" }, query.trim())).weak(),
                        );
                        for (key, title, ..) in PAGES {
                            if !rows.iter().any(|r| r.page == key && matches(r)) {
                                continue;
                            }
                            ui.add_space(16.0);
                            ui.label(RichText::new(title).small().weak());
                            ui.add_space(4.0);
                            groups(ui, rows.iter_mut().filter(|r| r.page == key && matches(r)));
                        }
                    }
                    ui.add_space(32.0);
                });
            style::fade_scrolled(ui, mark, &area, 40.0);
        });
        drop(rows);
        if let Some(p) = go {
            page = p;
        }
        if let Some(super::projects_page::Action::Remove(folder)) = action {
            self.remove_project(&folder);
        }

        // Escape in a field (the search, a key being typed) leaves the field, not the settings.
        close |= ui.input(|i| i.key_pressed(egui::Key::Escape)) && !ui.memory(|m| m.focused().is_some()) && !ui.ctx().any_popup_open();
        ui.data_mut(|d| {
            d.insert_temp(page_id(), page);
            d.insert_temp(query_id(), query);
        });
        if close {
            self.settings_open = false;
        }
        if self.settings != before {
            if (&self.settings.ui_font, &self.settings.code_font) != (&before.ui_font, &before.code_font) {
                ui.ctx().set_fonts(style::fonts(&self.settings));
            }
            self.settings_error = settings::save(&settings::path(), &self.settings).err();
            self.settings.publish();
            style::change_settings(ui.ctx(), &before, &self.settings);
            self.background_set = false; // the window's own background follows the theme
        }
    }
}

/// A page's rows by section: its heading, then the galleries across the page and the other rows on cards.
fn groups<'r, 'a: 'r>(ui: &mut egui::Ui, rows: impl Iterator<Item = &'r mut Row<'a>>) {
    let mut rows: Vec<&mut Row<'a>> = rows.collect();
    let mut start = 0;
    while start < rows.len() {
        let section = rows[start].section;
        let end = start + rows[start..].iter().take_while(|r| r.section == section).count();
        if !section.is_empty() {
            if start > 0 {
                ui.add_space(24.0);
            }
            ui.label(RichText::new(section).small().weak());
            ui.add_space(6.0);
        }
        let mut i = start;
        while i < end {
            if rows[i].wide {
                let row = &mut rows[i];
                (row.control)(ui);
                if !row.help.is_empty() {
                    ui.add_space(2.0);
                    ui.label(RichText::new(row.help).small().weak());
                }
                ui.add_space(10.0);
                i += 1;
            } else {
                let next = i + rows[i..end].iter().take_while(|r| !r.wide).count();
                card(ui, rows[i..next].iter_mut().map(|r| &mut **r));
                i = next;
            }
        }
        start = end;
    }
}

/// The looks as cards, as pier-interface's gallery: each one's colours (background, field, text, accent) in the
/// theme shown now, its name under them.
fn theme_gallery(ui: &mut egui::Ui, look: &mut Look) {
    let t = style::theme(ui);
    let dark = ui.visuals().dark_mode;
    let gap = 8.0;
    let width = ((ui.available_width() - 3.0 * gap) / 4.0).floor();
    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
    for chunk in style::LOOKS.chunks(4) {
        ui.horizontal(|ui| {
            for &(choice, name) in chunk {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 78.0), egui::Sense::click());
                let on = *look == choice;
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
                if response.clicked() {
                    *look = choice;
                }
                let fill = if on {
                    t.tint(t.fg, 0.16)
                } else if response.hovered() {
                    t.tint(t.fg, 0.10)
                } else {
                    t.card
                };
                let stroke = if on { egui::Stroke::new(2.0, t.accent) } else { egui::Stroke::new(1.0, t.line) };
                ui.painter().rect(rect, style::radius(ui), fill, stroke, egui::StrokeKind::Inside);
                let p = style::Theme::of_look(choice, dark);
                // Pier's accent is its text colour: its links' blue says more.
                let accent = if p.accent == p.fg { p.link } else { p.accent };
                let strip = egui::Rect::from_min_size(rect.min + egui::vec2(8.0, 8.0), egui::vec2(width - 16.0, 36.0));
                let mut x = strip.left();
                for (color, share) in [(p.bg, 0.4), (p.card, 0.2), (p.fg, 0.2), (accent, 0.2)] {
                    let part = egui::Rect::from_min_size(egui::pos2(x, strip.top()), egui::vec2(strip.width() * share, strip.height()));
                    ui.painter().rect_filled(part, 0, color);
                    x = part.right();
                }
                let label = egui::pos2(rect.left() + 9.0, rect.bottom() - 16.0);
                ui.painter().text(label, egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), t.fg);
            }
        });
    }
}

/// A small Pier, drawn with the theme, accent, corners and backdrop chosen: the rail, the conversations (one
/// chosen), a message, an answer with a link and a block of code, the composer.
fn preview(ui: &mut egui::Ui, s: &Settings) {
    let t = style::theme(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 200.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect);
    let r = f32::from(s.corners.radius()) * 0.6;
    painter.rect_filled(rect, 0, t.bg);
    let picture =
        (s.backdrop == pier::settings::Backdrop::Picture).then(|| super::picture::texture(ui.ctx(), s.backdrop_image.as_deref())).flatten();
    match picture {
        Some(texture) => {
            let [w, h] = texture.size();
            let (image, area) = (w as f32 / h.max(1) as f32, rect.aspect_ratio());
            let part = (area / image).min(1.0);
            let uv = egui::Rect::from_min_max(egui::pos2((1.0 - part) / 2.0, 0.0), egui::pos2((1.0 + part) / 2.0, 1.0));
            painter.image(texture.id(), rect, uv, Color32::WHITE.gamma_multiply(0.35));
        }
        None => {
            painter.add(style::gradient_mesh(&t, s, rect, 16, 0.0));
        }
    }
    painter.rect_stroke(rect, 0, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
    let bar = |x: f32, y: f32, w: f32, c: Color32| {
        painter.rect_filled(egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, 6.0)), 3, c);
    };
    // The rail: four icons as dots; the conversations: a folder and its conversations, the second chosen.
    for k in 0..4 {
        painter.circle_filled(egui::pos2(rect.left() + 14.0, rect.top() + 18.0 + 22.0 * k as f32), 4.0, t.dim.gamma_multiply(0.7));
    }
    painter.vline(rect.left() + 28.5, rect.y_range(), egui::Stroke::new(1.0, t.line));
    let list = rect.left() + 28.0;
    painter.vline(list + 130.5, rect.y_range(), egui::Stroke::new(1.0, t.line));
    bar(list + 12.0, rect.top() + 16.0, 60.0, t.fg.gamma_multiply(0.8));
    for k in 0..4 {
        let y = rect.top() + 40.0 + 24.0 * k as f32;
        if k == 1 {
            let row = egui::Rect::from_min_size(egui::pos2(list + 6.0, y - 8.0), egui::vec2(118.0, 22.0));
            painter.rect_filled(row, r, t.tint(t.accent, 0.12));
        }
        bar(list + 14.0, y, [84.0, 96.0, 70.0, 88.0][k], if k == 1 { t.fg } else { t.dim.gamma_multiply(0.8) });
    }
    // The conversation: your message on the right, Pi's answer, a link, a block of code.
    let left = list + 150.0;
    let right = rect.right() - 20.0;
    let width = (right - left).max(60.0);
    let message = egui::Rect::from_min_size(egui::pos2(right - width * 0.45, rect.top() + 16.0), egui::vec2(width * 0.45, 26.0));
    painter.rect_filled(message, r, t.card);
    bar(message.left() + 10.0, message.center().y - 3.0, message.width() - 40.0, t.fg.gamma_multiply(0.85));
    let mut y = message.bottom() + 14.0;
    for (k, share) in [0.9, 0.75, 0.6].into_iter().enumerate() {
        bar(left, y, width * share, t.fg.gamma_multiply(0.55));
        if k == 1 {
            bar(left + width * share + 6.0, y, 40.0, t.link);
        }
        y += 13.0;
    }
    let code = egui::Rect::from_min_size(egui::pos2(left, y + 2.0), egui::vec2(width * 0.7, 40.0));
    painter.rect(code, r, t.card, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
    bar(code.left() + 10.0, code.top() + 10.0, 30.0, t.accent);
    bar(code.left() + 46.0, code.top() + 10.0, 70.0, t.fg.gamma_multiply(0.6));
    bar(code.left() + 10.0, code.top() + 24.0, 50.0, t.green);
    bar(code.left() + 66.0, code.top() + 24.0, 40.0, t.fg.gamma_multiply(0.6));
    // The composer, at the bottom.
    let composer = egui::Rect::from_min_max(egui::pos2(left, rect.bottom() - 40.0), egui::pos2(right, rect.bottom() - 12.0));
    painter.rect(composer, r, t.card, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
    bar(composer.left() + 10.0, composer.center().y - 3.0, 120.0, t.dim.gamma_multiply(0.6));
    let send = egui::Rect::from_center_size(egui::pos2(composer.right() - 14.0, composer.center().y), egui::vec2(18.0, 18.0));
    painter.rect_filled(send, r, t.tint(t.fg, 0.3));
}

/// The gradient styles as tiles, each drawn as it would be behind the window.
fn gradient_gallery(ui: &mut egui::Ui, settings: &Settings, chosen: &mut Gradient) {
    const STYLES: [(Gradient, &str); 12] = [
        (Gradient::Off, "Off"),
        (Gradient::Aurora, "Aurora"),
        (Gradient::Mesh, "Mesh"),
        (Gradient::Linear, "Linear"),
        (Gradient::Glow, "Glow"),
        (Gradient::Dusk, "Dusk"),
        (Gradient::Horizon, "Horizon"),
        (Gradient::Halo, "Halo"),
        (Gradient::Corners, "Corners"),
        (Gradient::Dawn, "Dawn"),
        (Gradient::Prism, "Prism"),
        (Gradient::Tide, "Tide"),
    ];
    let t = style::theme(ui);
    let gap = 4.0;
    let width = ((ui.available_width() - 5.0 * gap) / 6.0).floor();
    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
    for chunk in STYLES.chunks(6) {
        ui.horizontal(|ui| {
            for &(style, name) in chunk {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 64.0), egui::Sense::click());
                let on = *chosen == style;
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
                if response.clicked() {
                    *chosen = style;
                }
                let shown = Settings { gradient: style, ..settings.clone() };
                // Small tiles: light enough for the style to read, however faint the window's.
                ui.painter().add(style::gradient_mesh(&t, &shown, rect, 16, 0.35));
                if on || response.hovered() {
                    let stroke = egui::Stroke::new(1.0, if on { t.fg } else { t.tint(t.fg, 0.4) });
                    ui.painter().rect_stroke(rect, 0, stroke, egui::StrokeKind::Inside);
                }
                let label = egui::pos2(rect.left() + 8.0, rect.bottom() - 14.0);
                ui.painter().text(label, egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), t.fg);
            }
        });
    }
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

/// The rows of a page (or of a search) on one card, a hairline between them.
fn card<'r, 'a: 'r>(ui: &mut egui::Ui, rows: impl Iterator<Item = &'r mut Row<'a>>) {
    style::card(ui).inner_margin(egui::Margin::symmetric(16, 0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, row) in rows.enumerate() {
            if i > 0 {
                // Across the whole card, as in pier-interface, not only between its margins.
                let y = ui.cursor().top();
                let t = style::theme(ui);
                ui.painter().hline(ui.max_rect().x_range().expand(16.0), y, egui::Stroke::new(1.0, t.line));
            }
            ui.horizontal(|ui| {
                ui.set_min_height(60.0);
                // The text keeps clear of the control: 220 points, more for a wide one (as wide as last frame).
                let id = egui::Id::NULL.with(("settings control", row.title));
                let control = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
                let room = (ui.available_width() - (control + 32.0).max(220.0)).max(160.0);
                ui.vertical(|ui| {
                    ui.set_width(room);
                    ui.add_space(12.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(style::strong(row.title));
                    ui.add(egui::Label::new(RichText::new(row.help).small().weak()).wrap());
                    ui.add_space(12.0);
                });
                let drawn = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| (row.control)(ui)).response.rect.width();
                if (drawn - control).abs() > 0.5 {
                    ui.data_mut(|d| d.insert_temp(id, drawn));
                    ui.ctx().request_repaint();
                }
            });
        }
    });
}

fn delay(secs: u64) -> String {
    match secs {
        0 => "Never".into(),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

/// A dropdown whose labels are made from the values.
fn dropdown_of<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, values: &[T], label: impl Fn(T) -> String) {
    let labels: Vec<(T, String)> = values.iter().map(|&v| (v, label(v))).collect();
    let options: Vec<(T, &str)> = labels.iter().map(|(v, l)| (*v, l.as_str())).collect();
    style::dropdown(ui, value, &options);
}

/// Every setting, page by page.
fn rows<'a>(s: &'a mut Settings, error: &'a mut Option<String>) -> Vec<Row<'a>> {
    let snapshot = s.clone();
    // Rows shown only while another setting is on.
    let see_through = snapshot.material.see_through() && super::window::transparency_effects();
    let picture = snapshot.backdrop == Backdrop::Picture;
    let clear_chosen = snapshot.material.see_through();
    let row = |page, title, help, control: Box<dyn FnMut(&mut egui::Ui) + 'a>| Row { page, section: "", wide: false, title, help, control };
    let under = |section, title, help, control: Box<dyn FnMut(&mut egui::Ui) + 'a>| Row {
        page: "appearance",
        section,
        wide: false,
        title,
        help,
        control,
    };
    let wide = |section, title, help, control: Box<dyn FnMut(&mut egui::Ui) + 'a>| Row {
        page: "appearance",
        section,
        wide: true,
        title,
        help,
        control,
    };
    let Settings {
        look,
        theme,
        text_size,
        subpixel_text,
        corners,
        motion,
        fold_runs,
        send_with_ctrl_enter,
        flash_when_done,
        flash_when_approval,
        keep_awake,
        auto_deny_secs,
        restore_points_days,
        renderer,
        accent,
        accent_from_picture,
        gradient,
        gradient_intensity,
        gradient_colors,
        dither,
        gradient_drift,
        backdrop,
        backdrop_image,
        material,
        opacity,
        gradient_around,
        ui_font,
        code_font,
        log_level,
        log_days,
        frame_meter,
        update_check,
    } = s;
    let custom_accent = accent.is_some();
    let accent = std::rc::Rc::new(std::cell::RefCell::new(accent));
    let (a1, a2) = (accent.clone(), accent);
    let (ui_fonts, code_fonts) = style::installed_fonts();
    let error = std::cell::RefCell::new(error);
    let error = std::rc::Rc::new(error);
    let (e1, e2) = (error.clone(), error);
    let shown = snapshot.clone();
    let mut rows = vec![
        wide("Preview", "Preview", "Pier with these settings: changes show here at once.", Box::new(move |ui| preview(ui, &shown))),
        wide("Theme", "Theme", "Each in its dark or light version, as chosen below.", Box::new(move |ui| theme_gallery(ui, look))),
        under(
            "Theme",
            "Dark or light",
            "Follow Windows, or always one of them.",
            Box::new(move |ui| {
                style::segmented(ui, theme, &[(Theme::System, "Same as Windows"), (Theme::Dark, "Dark"), (Theme::Light, "Light")]);
            }),
        ),
        under(
            "Accent colour",
            "Accent colour",
            "Links, file names, what is selected: the theme's own, your wallpaper's (as pywal and matugen take it), or \
             one of yours. The green, red and yellow lean to it.",
            Box::new(move |ui| {
                let mut accent = a1.borrow_mut();
                #[derive(Clone, Copy, PartialEq)]
                enum From {
                    Theme,
                    Picture,
                    Custom,
                }
                let was = if *accent_from_picture {
                    From::Picture
                } else if accent.is_some() {
                    From::Custom
                } else {
                    From::Theme
                };
                let mut now = was;
                style::segmented(ui, &mut now, &[(From::Theme, "Theme"), (From::Picture, "Wallpaper"), (From::Custom, "Custom")]);
                if now != was {
                    *accent_from_picture = now == From::Picture;
                    **accent = (now == From::Custom).then(|| accent.unwrap_or(ACCENTS[0]));
                }
            }),
        ),
    ];
    // A grey wallpaper (black and white, snow): nothing vivid to take, so the theme's colour stays. Said, not left to guess.
    if snapshot.accent_from_picture && !style::picture_has_accent() {
        rows.push(under(
            "Accent colour",
            "No colour in your wallpaper",
            "It is grey, or nearly: there is no vivid colour to take, so the theme's accent stays. A colourful wallpaper, \
             your own picture or Custom changes it.",
            Box::new(|_| {}),
        ));
    }
    if custom_accent && !snapshot.accent_from_picture {
        rows.push(under(
            "Accent colour",
            "Your colour",
            "One of these, or any colour.",
            Box::new(move |ui| {
                if let Some(color) = a2.borrow_mut().as_mut() {
                    swatches(ui, color);
                }
            }),
        ));
    }
    rows.push(under(
        "Backdrop",
        "Backdrop",
        "A gradient, or a picture (Windows' wallpaper or one of yours) blurred and veiled by the theme.",
        Box::new(move |ui| {
            style::segmented(ui, backdrop, &[(Backdrop::Gradient, "Gradient"), (Backdrop::Picture, "Picture")]);
        }),
    ));
    if picture {
        rows.push(under(
            "Backdrop",
            "Picture",
            "Windows' wallpaper: the part behind the window, as if Pier were frosted glass on the desktop. Intensity sets how much shows.",
            Box::new(move |ui| {
                let pick = || {
                    rfd::FileDialog::new()
                        .set_title("Choose the backdrop picture")
                        .add_filter("Images", &["jpg", "jpeg", "png", "bmp"])
                        .pick_file()
                        .map(|path| path.to_string_lossy().into_owned())
                };
                let mut own = backdrop_image.is_some();
                if own && ui.button("Choose…").tip(backdrop_image.as_deref().unwrap_or_default()).clicked() {
                    *backdrop_image = pick().or(backdrop_image.take());
                }
                style::segmented(ui, &mut own, &[(false, "Wallpaper"), (true, "Your picture")]);
                if own != backdrop_image.is_some() {
                    *backdrop_image = if own { pick() } else { None };
                }
            }),
        ));
    }
    let intensity = |help| {
        under(
            "Backdrop",
            "Intensity",
            help,
            Box::new(move |ui: &mut egui::Ui| {
                style::slider(ui, gradient_intensity, 5..=60, "Intensity");
            }) as Box<dyn FnMut(&mut egui::Ui) + 'a>,
        )
    };
    if picture {
        rows.push(intensity("How much of the picture shows through the theme's colour."));
    } else {
        rows.extend([
            wide(
                "Backdrop",
                "Gradient",
                "Behind the conversation, and around the window if you like.",
                Box::new(move |ui| gradient_gallery(ui, &snapshot, gradient)),
            ),
            intensity("From a hint of colour to vivid."),
            under(
                "Backdrop",
                "Colours",
                "The theme's (its accent and its links' colour), or two of yours.",
                Box::new(move |ui| {
                    if let Some([first, second]) = gradient_colors.as_mut() {
                        ui.color_edit_button_srgb(second).tip("Second colour");
                        ui.color_edit_button_srgb(first).tip("First colour");
                    }
                    let mut custom = gradient_colors.is_some();
                    style::segmented(ui, &mut custom, &[(false, "Theme"), (true, "Custom")]);
                    if custom != gradient_colors.is_some() {
                        *gradient_colors = custom.then_some([ACCENTS[1], ACCENTS[0]]);
                    }
                }),
            ),
            under(
                "Backdrop",
                "Dithering",
                "Smooths the gradient: no visible bands between its shades. Invisible otherwise.",
                Box::new(move |ui| {
                    style::switch(ui, dither, "Dithering");
                }),
            ),
            under(
                "Backdrop",
                "Drift",
                "The gradient's light moves, very slowly. Not while Animations are off.",
                Box::new(move |ui| {
                    style::switch(ui, gradient_drift, "Drift");
                }),
            ),
        ]);
    }
    rows.extend([
        under(
            "Backdrop",
            "Around the window",
            "The rail, the conversations, Details and the bars at the top: one backdrop across the window.",
            Box::new(move |ui| {
                style::switch(ui, gradient_around, "Around the window");
            }),
        ),
        under(
            "Fonts",
            "Pier's font",
            "Panels, menus, the conversation, the settings.",
            Box::new(move |ui| font_choice(ui, ui_font, ui_fonts)),
        ),
        under("Fonts", "Code font", "Files, commands, the terminal.", Box::new(move |ui| font_choice(ui, code_font, code_fonts))),
        under(
            "Window",
            "Text size",
            "Everything in the window, menus included.",
            Box::new(move |ui| {
                dropdown_of(ui, text_size, &TEXT_SIZES, |p| format!("{p}%"));
            }),
        ),
        under(
            "Window",
            "Sharp text",
            if *subpixel_text != egui::epaint::text::subpixel_rgb() && !(*subpixel_text && !super::window::subpixel_possible()) {
                "Restart Pier to see it: the letters already drawn stay as they are."
            } else if *subpixel_text && !super::window::subpixel_possible() {
                "This graphics card, or OpenGL, can't blend the three colours apart: the letters stay grey-smoothed."
            } else {
                "Letters drawn by Windows itself, with ClearType, as in your browser and Windows' own apps: on the \
                 screen's red, green and blue sub-pixels, with your ClearType settings."
            },
            Box::new(move |ui| {
                style::switch(ui, subpixel_text, "Sharp text");
            }),
        ),
        under(
            "Window",
            "Corners",
            "Buttons, menus, cards and fields.",
            Box::new(move |ui| {
                style::segmented(ui, corners, &[(Corners::Square, "Square"), (Corners::Slight, "Slight"), (Corners::Round, "Round")]);
            }),
        ),
        under(
            "Window",
            "Animations",
            "Switches, menus, help and theme changes move briefly. Same as Windows follows its Animation effects setting.",
            Box::new(move |ui| {
                style::segmented(ui, motion, &[(Motion::System, "Same as Windows"), (Motion::On, "On"), (Motion::Off, "Off")]);
            }),
        ),
    ]);
    // What lies behind the window: only under a gradient (a picture covers it, and shows the wallpaper itself).
    if !picture {
        rows.push(under(
            "Window",
            "Material",
            if !super::window::transparency_effects() {
                "Windows' transparency effects are off (Settings, Personalisation, Colours): Pier stays opaque. Turn them on, \
                 then restart Pier, for the desktop to show behind it."
            } else if clear_chosen != super::window::opened_see_through() {
                "Restart Pier to see it: Windows makes a window see-through, or opaque again, only when it opens."
            } else if clear_chosen {
                "The desktop shows through the gradient, as much as Opacity leaves."
            } else {
                "The theme's colour, nothing behind. Clear shows the desktop through the gradient, from the next start."
            },
            Box::new(move |ui| {
                style::segmented(ui, material, &[(Material::Solid, "Solid"), (Material::Clear, "Clear")]);
            }),
        ));
    }
    if see_through && !picture {
        rows.push(under(
            "Window",
            "Opacity",
            "How much of Pier's own background stays over the desktop.",
            Box::new(move |ui| {
                style::slider(ui, opacity, 20..=100, "Opacity");
            }),
        ));
    }
    rows.extend([
        row(
            "conversations",
            "When Pi finishes",
            "Its steps fold into one line: \"Read 2 files, ran 1 command\".",
            Box::new(move |ui| {
                style::segmented(ui, fold_runs, &[(true, "Fold them"), (false, "Leave them open")]);
            }),
        ),
        row(
            "conversations",
            "Send with",
            "The other key makes a new line.",
            Box::new(move |ui| {
                style::segmented(ui, send_with_ctrl_enter, &[(false, "Enter"), (true, "Ctrl+Enter")]);
            }),
        ),
        row(
            "notifications",
            "When Pi finishes",
            "Flash the taskbar, and show a Windows notification when Pier is not in front, unless you are looking at that conversation.",
            Box::new(move |ui| {
                style::switch(ui, flash_when_done, "Flash the taskbar when Pi finishes");
            }),
        ),
        row(
            "notifications",
            "When an approval waits",
            "Flash the taskbar, and show a Windows notification when Pier is not in front: a tool call waits for Allow or Deny.",
            Box::new(move |ui| {
                style::switch(ui, flash_when_approval, "Flash the taskbar when an approval waits");
            }),
        ),
        row(
            "notifications",
            "Keep the PC awake while Pi works",
            "Windows does not go to sleep in the middle of a run.",
            Box::new(move |ui| {
                style::switch(ui, keep_awake, "Keep the PC awake while Pi works");
            }),
        ),
        row(
            "approvals",
            "Deny unanswered requests after",
            "For conversations started from now on. Never: Pi waits for you.",
            Box::new(move |ui| {
                dropdown_of(ui, auto_deny_secs, &AUTO_DENY, delay);
            }),
        ),
        row(
            "approvals",
            "Allowed commands",
            "Commands that run without asking (except in Plan).",
            Box::new(move |ui| {
                if ui.button("Edit…").clicked()
                    && let Err(e) =
                        pier::allowlist::ensure_file(&pier::allowlist::path()).and_then(|p| open_in_editor(&p).map_err(|e| e.to_string()))
                {
                    **e1.borrow_mut() = Some(format!("Cannot open the allowlist: {e}"));
                }
            }),
        ),
        row(
            "approvals",
            "Presets",
            "A name plus Pi options: model, thinking, tools, folder.",
            Box::new(move |ui| {
                if ui.button("Edit…").clicked()
                    && let Err(e) = pier::presets::ensure_file().and_then(|p| open_in_editor(&p))
                {
                    **e2.borrow_mut() = Some(format!("Cannot open presets.json: {e}"));
                }
            }),
        ),
        row(
            "restore",
            "Keep restore points for",
            "Older ones are deleted when Pier starts.",
            Box::new(move |ui| {
                dropdown_of(ui, restore_points_days, &RESTORE_DAYS, |d| format!("{d} days"));
            }),
        ),
        row(
            "updates",
            "Check for updates",
            "Pier looks for new versions this often, when it starts. It only looks; you choose what to update.",
            Box::new(move |ui| {
                use pier::updates::Every;
                style::segmented(ui, update_check, &[(Every::Never, "Never"), (Every::Day, "Daily"), (Every::Week, "Weekly")]);
            }),
        ),
        row(
            "diagnostics",
            "Logs",
            "Errors are always written down; more when you are chasing something. Keys and tokens are blanked first.",
            Box::new(move |ui| {
                style::segmented(
                    ui,
                    log_level,
                    &[
                        (pier::diag::Level::Errors, "Errors"),
                        (pier::diag::Level::Normal, "Normal"),
                        (pier::diag::Level::Everything, "Everything"),
                    ],
                );
            }),
        ),
        row(
            "diagnostics",
            "Keep log files for",
            "Older ones are deleted when Pier starts. Nothing leaves this computer.",
            Box::new(move |ui| {
                dropdown_of(ui, log_days, &pier::settings::LOG_DAYS, |d| if d == 1 { "1 day".into() } else { format!("{d} days") });
            }),
        ),
        row(
            "diagnostics",
            "Frame meter",
            "Draw time and the gaps between frames, in the window's top right corner.",
            Box::new(move |ui| {
                style::switch(ui, frame_meter, "Frame meter");
            }),
        ),
        row(
            "advanced",
            "Renderer",
            "Applies at the next start. OpenGL uses less memory but froze one PC on resize.",
            Box::new(move |ui| {
                style::segmented(ui, renderer, &[(Renderer::Wgpu, "DirectX 12"), (Renderer::OpenGl, "OpenGL")]);
            }),
        ),
    ]);
    rows
}

/// What Settings › Models reads from Pi's files (again each second, and after each change), and its own state: the
/// provider whose key is being typed, the key, the last error.
#[derive(Default)]
struct PiFiles {
    auth: serde_json::Map<String, serde_json::Value>,
    settings: serde_json::Map<String, serde_json::Value>,
    read_at: Option<std::time::Instant>,
    editing: Option<&'static str>,
    key: String,
    error: Option<String>,
    /// A key or sign-in changed: open conversations still use what they started with.
    changed: bool,
}

thread_local! {
    static PI_FILES: std::cell::RefCell<PiFiles> = std::cell::RefCell::new(PiFiles::default());
}

/// `f` on Pi's files as last read, read again when older than a second.
fn pi_files<R>(f: impl FnOnce(&mut PiFiles) -> R) -> R {
    use pier::pi::config;
    PI_FILES.with_borrow_mut(|p| {
        if p.read_at.is_none_or(|t| t.elapsed() > std::time::Duration::from_secs(1)) {
            p.read_at = Some(std::time::Instant::now());
            match (config::read_object(&config::auth_path()), config::read_object(&config::settings_path())) {
                (Ok(a), Ok(s)) => (p.auth, p.settings) = (a, s),
                (Err(e), _) | (_, Err(e)) => p.error = Some(e),
            }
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

/// Settings › Models: the model and thinking new conversations start with, each provider's key, signing in.
fn model_rows<'a>() -> Vec<Row<'a>> {
    use pier::pi::config::{self, PROVIDERS};
    let row = |section, title, help, control: Box<dyn FnMut(&mut egui::Ui) + 'a>| Row {
        page: "models",
        section,
        wide: false,
        title,
        help,
        control,
    };
    let mut rows = Vec::new();
    if let Some(e) = pi_files(|p| p.error.clone()) {
        rows.push(Row {
            page: "models",
            section: "",
            wide: true,
            title: "",
            help: "",
            control: Box::new(move |ui| {
                style::notice(ui, style::theme(ui).red, &e, |_| ());
            }),
        });
    }
    let start = "New conversations";
    rows.push(row(
        start,
        "Model",
        "What a new conversation starts with; each one can change it from the box. Pi's choice is the first it has a key for.",
        Box::new(move |ui| {
            let current = pi_files(|p| config::default_model(&p.settings));
            if let Some(pick) = super::catalog::picker(ui, current.as_deref(), "Pi chooses", egui::Id::NULL.with("default_model")) {
                pi_change(config::set_default_model(&config::settings_path(), pick.as_deref()));
            }
        }),
    ));
    rows.push(row(
        start,
        "Thinking",
        "How long the model thinks before it answers, where it can. Pi clamps it to what the model accepts.",
        Box::new(move |ui| {
            let current = pi_files(|p| config::default_thinking(&p.settings));
            if let Some(pick) = super::catalog::thinking_picker(ui, current.as_deref(), "Pi's default") {
                pi_change(config::set_default_thinking(&config::settings_path(), pick.as_deref()));
            }
        }),
    ));

    rows.extend(roles::rows());
    for provider in &PROVIDERS {
        rows.push(row("API keys", provider.name, provider.help, Box::new(move |ui| provider_control(ui, provider))));
    }
    rows.push(Row {
        page: "models",
        section: "Custom and local models",
        wide: true,
        title: "Custom and local models",
        help: "A server on this PC (Ollama, LM Studio, llama.cpp, vLLM) or any compatible endpoint. Saved in Pi's models.json; new conversations can pick them.",
        control: Box::new(custom_models),
    });
    rows.push(row(
        "Sign in",
        "Subscriptions",
        "Claude Pro or Max, ChatGPT Plus or Pro, GitHub Copilot…: opens Pi in a window, type /login there and follow it.",
        Box::new(move |ui| {
            if ui.button("Open Pi to sign in…").clicked() {
                let opened = pier::pi::process::open_console().map_err(|e| format!("Cannot start Pi: {e}"));
                if opened.is_ok() {
                    PI_FILES.with_borrow_mut(|p| p.changed = true);
                }
                pi_change(opened);
            }
            // Signed in elsewhere: the providers auth.json holds that Pier does not list.
            let others: Vec<String> = pi_files(|p| config::stored(&p.auth))
                .into_iter()
                .filter(|id| PROVIDERS.iter().all(|p| p.id != id) && !id.contains('~')) // accounts show under Accounts
                .collect();
            if !others.is_empty() {
                ui.label(RichText::new(format!("Signed in: {}", others.join(", "))).small().weak());
            }
        }),
    ));
    if pi_files(|p| p.changed) {
        rows.push(Row {
            page: "models",
            section: "",
            wide: true,
            title: "",
            help: "",
            control: Box::new(|ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Pi reads keys when a conversation starts: open conversations keep what they had, new ones use the change.",
                    )
                    .small()
                    .weak(),
                );
            }),
        });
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

/// Settings › Models › Custom and local models: the providers of models.json, each with Edit and Remove, then one
/// button per kind of server to add; or the form of the one being added or edited.
fn custom_models(ui: &mut egui::Ui) {
    use pier::pi::models::{self, Custom, PRESETS};
    let t = style::theme(ui);
    let customs = models::customs(&pier::pi::config::read_object(&models::models_path()).unwrap_or_default());
    style::card(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        if CUSTOM.with_borrow(|c| c.form.is_some()) {
            custom_form(ui);
            return;
        }
        for c in &customs {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(style::strong(c.shown_name()));
                    let n = c.models.len();
                    let what = format!("{} · {n} model{}", c.base_url, if n == 1 { "" } else { "s" });
                    ui.label(RichText::new(what).small().color(t.dim));
                    let names = style::faded(
                        ui,
                        &c.models.join(", "),
                        egui::TextStyle::Small.resolve(ui.style()),
                        t.dim,
                        ui.available_width().min(420.0),
                    );
                    ui.label(egui::WidgetText::Galley(names));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let asked = CUSTOM.with_borrow(|e| e.removing.as_deref() == Some(c.id.as_str()));
                    if asked {
                        if ui.button("Cancel").clicked() {
                            CUSTOM.with_borrow_mut(|e| e.removing = None);
                        }
                        if ui.button(RichText::new("Remove it").color(t.red)).tip("Removes it from Pi's models.json").clicked() {
                            pi_change(models::remove(&models::models_path(), &c.id));
                            PI_FILES.with_borrow_mut(|p| p.changed = true);
                            CUSTOM.with_borrow_mut(|e| e.removing = None);
                        }
                    } else {
                        if ui.button("Remove").clicked() {
                            CUSTOM.with_borrow_mut(|e| e.removing = Some(c.id.clone()));
                        }
                        if ui.button("Edit").clicked() {
                            CUSTOM.with_borrow_mut(|e| {
                                e.models = c.models.join("\n");
                                e.form = Some((c.clone(), Some(c.id.clone())));
                                e.note = None;
                            });
                        }
                    }
                });
            });
            ui.separator();
        }
        if customs.is_empty() {
            ui.label(RichText::new("None yet. Add one:").color(t.dim));
        } else {
            ui.label(RichText::new("Add another:").small().color(t.dim));
        }
        ui.horizontal_wrapped(|ui| {
            for preset in &PRESETS {
                if ui.button(format!("+ {}", preset.name)).tip(preset.base_url).clicked() {
                    let mut c = Custom::from_preset(preset);
                    // A second server of the same kind gets its own id.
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
            }
        });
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
                CUSTOM.with_borrow_mut(|e| {
                    e.note = Some(format!("Found {n} model{}. Keep the lines you want.", if n == 1 { "" } else { "s" }))
                });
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
        let mut api = APIS.iter().map(|(a, _)| *a).find(|a| *a == c.api).unwrap_or(APIS[0].0);
        style::dropdown(ui, &mut api, &APIS);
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
                    PI_FILES.with_borrow_mut(|p| p.changed = true);
                }
                Err(e) => CUSTOM.with_borrow_mut(|s| s.note = Some(e)),
            }
        }
        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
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

/// A provider's row: what it has (a key, a sign-in, the variable), Add key / Replace / Remove, or the key being typed.
fn provider_control(ui: &mut egui::Ui, provider: &'static pier::pi::config::Provider) {
    use pier::pi::config::{self, Credential};
    let t = style::theme(ui);
    let (has, editing) = pi_files(|p| (config::credential(&p.auth, provider), p.editing == Some(provider.id)));
    // Right to left: the buttons, then what it has.
    if editing {
        let mut key = PI_FILES.with_borrow(|p| p.key.clone());
        let cancel = ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
        let save = ui.add_enabled(!key.trim().is_empty(), egui::Button::new("Save")).clicked();
        let field = egui::TextEdit::singleline(&mut key).password(true).hint_text("Paste the key").desired_width(220.0);
        let r = ui.add(field);
        if !r.has_focus() && !r.lost_focus() && ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (save || enter) && !key.trim().is_empty() {
            pi_change(config::set_key(&config::auth_path(), provider.id, &key));
            PI_FILES.with_borrow_mut(|p| {
                p.editing = None;
                p.key.clear();
                p.changed = true;
            });
        } else if cancel {
            PI_FILES.with_borrow_mut(|p| {
                p.editing = None;
                p.key.clear();
            });
        } else {
            PI_FILES.with_borrow_mut(|p| p.key = key);
        }
        return;
    }
    let start_editing = || PI_FILES.with_borrow_mut(|p| (p.editing, p.key) = (Some(provider.id), String::new()));
    match has {
        Credential::Key | Credential::SignedIn => {
            if ui.button("Remove").tip("Removes it from Pi's auth.json").clicked() {
                pi_change(config::remove(&config::auth_path(), provider.id));
                PI_FILES.with_borrow_mut(|p| p.changed = true);
            }
            if has == Credential::Key && ui.button("Replace").clicked() {
                start_editing();
            }
            let what = if has == Credential::Key { "Key saved" } else { "Signed in" };
            status(ui, what, t.green);
        }
        Credential::Environment => {
            if ui.button("Save a key").tip("Pi then uses it instead of the variable").clicked() {
                start_editing();
            }
            status(ui, &format!("From {}", provider.env), t.dim);
        }
        Credential::None => {
            if ui.button("Add key").clicked() {
                start_editing();
            }
        }
    }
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
    style::dropdown(ui, &mut pick, &options);
    if pick != font.as_str() {
        *font = pick.to_owned();
    }
}
