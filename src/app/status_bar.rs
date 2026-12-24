//! The middle column's head (title, folder, Stop) and tabs (right-click renames), and the composer's pickers (mode,
//! model, thinking).

use super::style::Tip;
use super::{PierApp, icons, menu, style};
use eframe::egui::{self, Color32, RichText};
use pier::session::state::State;
use pier::session::transcript::MODES;
use pier::workspace::Tab;

/// The theme's green, for what went well.
pub fn ok_green(v: &egui::Visuals) -> Color32 {
    super::style::Theme::of(v.dark_mode).green
}
/// Context-window use (percent) from which the gauge turns orange, then red.
const CONTEXT_WARN: f64 = 80.0;
const CONTEXT_ALERT: f64 = 95.0;
/// Enough to scan; the search box narrows the rest.
const MODEL_LIST_MAX: usize = 200;

/// Label and color of a session state, shared by the top bar and the tab strip.
pub fn state_style(state: State, v: &egui::Visuals) -> (&'static str, Color32) {
    match state {
        State::Ready => ("Ready", v.weak_text_color()),
        State::Running => ("Running", v.selection.bg_fill),
        State::Blocked => ("Waiting for you", v.warn_fg_color),
        State::Completed => ("Done", ok_green(v)),
        State::Stopped => ("Stopped", v.weak_text_color()),
        State::Failed => ("Failed", v.error_fg_color),
        State::Crashed => ("Pi exited", v.error_fg_color),
    }
}

impl PierApp {
    /// The head of the middle column: the open conversations as chips (the active one whole, its folder's mark on
    /// each), then its actions and the right column's toggle.
    pub(super) fn head(&mut self, ui: &mut egui::Ui, info_shown: bool) {
        let room_for_info = self.info_has_content();
        let wide = ui.ctx().content_rect().width() >= super::info::MIN_WINDOW;
        let new_page = self.new_page.is_some() || (self.ws.tabs.is_empty() && self.file_shown.is_none());
        // The title starts where the first tab's icon does (the strip's margin plus the tab's own), not at its tint.
        let margin = egui::Margin { left: 8, right: 12, top: 0, bottom: 0 };
        let head = egui::Panel::top("head").exact_size(44.0).frame(style::clear(margin)).show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if !info_shown {
                    ui.add_space(super::window::CONTROLS_WIDTH);
                }
                // The panes: one conversation, or several beside and above one another.
                if !new_page && self.ws.tabs.len() > 1 {
                    self.layout_menu(ui);
                }
                if room_for_info {
                    let icon = if info_shown { icons::PANEL_RIGHT_CLOSE } else { icons::PANEL_RIGHT };
                    let hint = if info_shown { "Hide the right side" } else { "Show the right side" };
                    if style::icon_button(ui, icon, hint, false).clicked() {
                        super::info::toggle(ui, wide);
                    }
                }
                if let Some(tab) = if new_page { None } else { self.ws.active_tab() } {
                    // A dot and a word in the state's colour, no pill: it tells without shouting.
                    let state = tab.t.state();
                    if matches!(state, State::Blocked | State::Failed | State::Crashed) {
                        let (label, color) = state_style(state, ui.visuals());
                        ui.add_space(8.0);
                        ui.label(RichText::new(label).small().color(color));
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.0, color);
                    }
                    // The branch, and its menu (when the project is under git).
                    if !pier::recent::is_no_folder(&tab.folder) && ui.available_width() > 420.0 {
                        let folder = tab.folder.clone();
                        super::git_view::chip(ui, &folder);
                    }
                }
                // The open conversations, files and pages, in what is left: the head says no title of its own.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.shrink_clip_rect(ui.max_rect());
                    self.tab_row(ui, new_page);
                });
            });
        });
        style::hairline_under(ui, head.response.rect);
    }

    /// The open conversations as chips; + opens the New conversation page.
    fn tab_row(&mut self, ui: &mut egui::Ui, new_page: bool) {
        let (mut select, mut close, mut cancel, mut add, mut rename) = (None, None, false, false, None);
        // From a tab's menu: opened in a pane on a side of the active one, or its pane closed.
        let mut pane_to: Option<(u64, Option<super::panes::Zone>)> = None;
        // A conversation's tab taken by the pointer: to a pane.
        let mut lifted = None;
        let (shown, room) = (self.pane_count(), self.pane_count() < super::panes::MOST);
        let in_pane: Vec<bool> = self.ws.tabs.iter().map(|t| self.in_pane(t.id)).collect();
        let (mut select_file, mut close_file) = (None, None);
        let (mut select_page, mut close_page, mut new_browser) = (None, None, false);
        {
            // The active chip shows its whole title (up to 380 px); the others share what is left, + still in sight.
            let count = self.ws.tabs.len() + self.files.len() + self.browsers.pages.len() + usize::from(new_page);
            // A chip is its title and 58 px of icon, × and padding; + and the globe take 84 with their gaps.
            let others = count.saturating_sub(1) as f32;
            let text_room = ui.available_width() - 84.0 - count as f32 * (58.0 + 4.0);
            // Short of room (less than 56 px of title each, 120 left to the active one): the others show their mark
            // alone, their title in their tip.
            let compact = others > 0.0 && (text_room - 120.0) / others < 56.0;
            let (active_title, max_title) = if compact {
                ((ui.available_width() - 84.0 - 62.0 - others * (CHIP_ALONE + 4.0)).clamp(60.0, 380.0), 0.0)
            } else {
                let active = (text_room - others * 60.0).clamp(60.0, 380.0);
                (active, if others > 0.0 { ((text_room - active) / others).clamp(56.0, 140.0) } else { 140.0 })
            };
            egui::ScrollArea::horizontal()
                .scroll_source(egui::scroll_area::ScrollSource::MOUSE_WHEEL)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (i, tab) in self.ws.tabs.iter().enumerate() {
                            let active = i == self.ws.active && !new_page && self.file_shown.is_none();
                            let title = tab.title();
                            let state = tab.t.state();
                            let width = if active { active_title } else { max_title };
                            let look = Look { mark: Some(&tab.folder), state: Some(state), edited: false };
                            let (r, closed) = tab_item(ui, tab.id, icons::MESSAGE_SQUARE, &title, width, active, true, look);
                            // The whole title (the tab may cut it), its folder, and what Pi is doing there.
                            let mut tip = format!("{title}\n{}", super::folder_name(&tab.folder));
                            if state != State::Ready {
                                let doing = match state {
                                    State::Running => super::transcript_view::current_step(tab.t.entries()),
                                    _ => None,
                                };
                                tip = format!("{tip} · {}", doing.unwrap_or_else(|| state_style(state, ui.visuals()).0.to_owned()));
                            }
                            let r = r.tip(tip);
                            // Another one active (Ctrl+9, a new one): brought into sight, once.
                            let seen = egui::Id::NULL.with("active tab in sight");
                            if active && ui.data(|d| d.get_temp::<u64>(seen)) != Some(tab.id) {
                                r.scroll_to_me(None);
                                ui.data_mut(|d| d.insert_temp(seen, tab.id));
                            }
                            if r.drag_started()
                                && let Some(at) = r.interact_pointer_pos()
                            {
                                lifted = Some((tab.id, title.clone(), r.rect, at));
                            }
                            let side = |ui: &mut egui::Ui| {
                                use super::panes::Zone;
                                if in_pane[i] && i != self.ws.active && shown > 1 {
                                    if super::menu::Item::new("Close its pane").icon(icons::X).show(ui).clicked() {
                                        pane_to = Some((tab.id, None));
                                        ui.close();
                                    }
                                } else if i != self.ws.active && room {
                                    for (label, icon, zone) in
                                        [("Open on the right", icons::COLUMNS_2, Zone::Right), ("Open below", icons::ROWS_2, Zone::Bottom)]
                                    {
                                        if super::menu::Item::new(label).icon(icon).show(ui).clicked() {
                                            pane_to = Some((tab.id, Some(zone)));
                                            ui.close();
                                        }
                                    }
                                }
                            };
                            if let Some(name) = super::sidebar::conversation_menu(ui, &r, &title, side) {
                                rename = Some((i, name));
                            }
                            if r.clicked() && !closed {
                                select = Some(i);
                            }
                            if closed {
                                close = Some(i);
                            }
                        }
                        // The open files, each its own tab: the dot of unsaved edits where its × is.
                        for (j, file) in self.files.iter().enumerate() {
                            let active = self.file_shown == Some(j) && !new_page;
                            let icon = if super::files_view::is_markdown(&file.path) { icons::FILE_TEXT } else { icons::FILE_CODE };
                            let id = super::panes::file_id(&file.path);
                            let width = if active { active_title } else { max_title };
                            let look = Look { mark: None, state: None, edited: file.dirty() };
                            let (r, closed) = tab_item(ui, id, icon, &file.name(), width, active, true, look);
                            // Taken by the pointer, a file goes beside a conversation, in a pane.
                            if r.drag_started()
                                && let Some(at) = r.interact_pointer_pos()
                            {
                                lifted = Some((id, file.name(), r.rect, at));
                            }
                            let r = r.tip(format!(
                                "{}
Drag it beside a conversation to see both",
                                file.path.display()
                            ));
                            if r.clicked() && !closed {
                                select_file = Some(j);
                            }
                            if closed {
                                close_file = Some(j);
                            }
                        }
                        // The browser tabs: each in a pane beside a conversation.
                        for page in &self.browsers.pages {
                            let title = page.title();
                            let active = self.in_pane(page.id) && !new_page && self.file_shown.is_none();
                            let width = if active { active_title } else { max_title };
                            let (r, closed) = tab_item(ui, page.id, icons::GLOBE, &title, width, active, true, Look::default());
                            if r.drag_started()
                                && let Some(at) = r.interact_pointer_pos()
                            {
                                lifted = Some((page.id, title.clone(), r.rect, at));
                            }
                            let url = page.url();
                            let r = r.tip(if url.is_empty() {
                                title.clone()
                            } else {
                                format!(
                                    "{title}
{url}"
                                )
                            });
                            if r.clicked() && !closed {
                                select_page = Some(page.id);
                            }
                            if closed {
                                close_page = Some(page.id);
                            }
                        }
                        if new_page {
                            let (_, closed) = tab_item(
                                ui,
                                u64::MAX,
                                icons::SQUARE_PEN,
                                "New conversation",
                                active_title,
                                true,
                                !self.ws.tabs.is_empty(),
                                Look::default(),
                            );
                            cancel = closed;
                        }
                        // A click that adds a tab moves these buttons: the one that slides under the pointer stays
                        // unlit and deaf until the pointer moves (a second click must not open something else).
                        let still_id = egui::Id::NULL.with("tab buttons still");
                        let pointer = ui.input(|i| i.pointer.latest_pos());
                        let still = ui.data(|d| d.get_temp::<egui::Pos2>(still_id)).is_some_and(|p| Some(p) == pointer);
                        if !still {
                            ui.data_mut(|d| d.remove::<egui::Pos2>(still_id));
                        }
                        let button = |ui: &mut egui::Ui, icon, hint: &str| {
                            if still {
                                style::icon_still(ui, icon);
                                false
                            } else {
                                style::icon_button(ui, icon, hint, false).clicked()
                            }
                        };
                        add = button(ui, icons::PLUS, "New conversation (Ctrl+T)");
                        if !self.ws.tabs.is_empty() {
                            new_browser = button(ui, icons::GLOBE, "New browser tab, beside the conversation");
                        }
                        if (add || new_browser)
                            && let Some(p) = pointer
                        {
                            ui.data_mut(|d| d.insert_temp(still_id, p));
                        }
                    });
                });
        }
        if let Some(i) = select {
            self.show_tab(i);
        }
        if let Some(j) = select_file {
            // Shown in a pane already: the panes stay; else it takes the conversation's place.
            if self.in_pane(super::panes::file_id(&self.files[j].path)) {
                self.file_shown = None;
                self.new_page = None;
            } else {
                self.show_file(j);
            }
        }
        if let Some(id) = select_page {
            self.show_browser(id);
        }
        if let Some(id) = close_page {
            self.close_browser(id);
        }
        if new_browser {
            self.new_browser(ui.ctx(), "");
        }
        if let Some(j) = close_file {
            self.close_file(j, true);
        }
        if let Some((i, name)) = rename {
            self.ws.tabs[i].rename(&name);
        }
        match pane_to {
            Some((id, Some(zone))) => self.open_in_pane(id, zone),
            Some((id, None)) => self.close_pane(id),
            None => {}
        }
        if let Some((id, title, from, at)) = lifted {
            self.lift_tab(id, title, from, at);
        }
        if let Some(i) = close {
            self.close_tab(ui.ctx(), i);
        }
        if cancel {
            self.new_page = None;
        }
        if add {
            self.new_page = Some(super::new_page::NewPage { folder: self.ws.active_folder(), ..Default::default() });
        }
    }
}

/// From a tab's edge to its icon.
const TAB_PAD: f32 = 10.0;
/// A chip's height.
const TAB_H: f32 = 28.0;
/// A chip with no title: its icon and ×.
const CHIP_ALONE: f32 = TAB_PAD + 14.0 + 26.0;

/// How a chip looks beyond its icon and title: its folder's mark in the icon's place (a conversation's), what Pi is
/// doing there, and whether it holds unsaved edits (a file's).
#[derive(Default, Clone, Copy)]
struct Look<'a> {
    mark: Option<&'a std::path::Path>,
    state: Option<State>,
    edited: bool,
}

/// A chip: its icon (or its folder's mark), its title (fading out past `max_title`) and x when it can close; the
/// active one tinted. A conversation's turns while Pi works, and takes a dot when it waits on you (orange) or failed
/// (red).
#[allow(clippy::too_many_arguments)]
fn tab_item(
    ui: &mut egui::Ui,
    id: u64,
    icon: icons::Icon,
    title: &str,
    max_title: f32,
    active: bool,
    closable: bool,
    look: Look,
) -> (egui::Response, bool) {
    let Look { mark, state, edited } = look;
    let t = style::theme(ui);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = if active { t.fg } else { t.dim };
    // No room for a title: the icon alone (its tip says the title).
    let galley = (max_title > 0.0).then(|| style::faded(ui, title, font, color, max_title));
    let text = galley.as_ref().map_or(0.0, |g| 8.0 + g.size().x.min(max_title));
    let width = TAB_PAD + 14.0 + text + if closable { 26.0 } else { 12.0 };
    // Conversations' and files' tabs are taken by the pointer to a pane.
    let sense = if id == u64::MAX { egui::Sense::click() } else { egui::Sense::click_and_drag() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, TAB_H), sense);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, active, title));
    let close_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 14.0, rect.center().y), egui::vec2(18.0, 18.0));
    let close = closable.then(|| ui.interact(close_rect, ui.make_persistent_id(("tab_close", id)), egui::Sense::click()));
    if ui.is_rect_visible(rect) {
        style::focus_ring(ui, &response, rect);
        let r = style::radius(ui);
        let lit = style::hover_fade(ui, &response, response.hovered());
        if active {
            ui.painter().rect_filled(rect, r, t.tint(t.accent, 0.12));
        } else if lit > 0.0 {
            ui.painter().rect_filled(rect, r, t.wash(0.05 * lit));
        }
        let spot = egui::Rect::from_min_size(rect.left_top() + egui::vec2(TAB_PAD, 0.0), egui::vec2(14.0, TAB_H));
        if state == Some(State::Running) {
            style::spinner(ui, spot, 14.0, color);
        } else if let Some(folder) = mark {
            let square = egui::Rect::from_center_size(spot.center(), egui::vec2(14.0, 14.0));
            style::paint_folder_mark(ui.painter(), square, folder, r.min(3));
        } else {
            style::paint_icon(ui, icon, spot, 14.0, color);
        }
        let dot = match state {
            Some(State::Blocked) => Some(ui.visuals().warn_fg_color),
            Some(State::Failed | State::Crashed) => Some(ui.visuals().error_fg_color),
            _ => None,
        };
        if let Some(dot) = dot {
            // On the icon's top right corner, ringed by the tab's own colour.
            let at = spot.center() + egui::vec2(6.0, -5.0);
            let ring = if active { t.tint(t.accent, 0.12) } else { t.bg };
            ui.painter().circle(at, 3.5, dot, egui::Stroke::new(1.5, ring));
        }
        if let Some(galley) = galley {
            ui.painter().galley(egui::pos2(rect.left() + TAB_PAD + 22.0, rect.center().y - galley.size().y / 2.0), galley, color);
        }
        if let Some(close) = &close {
            if close.hovered() {
                ui.painter().rect_filled(close_rect, r, t.wash(0.10));
            }
            // Edited, not saved: a dot in the ×'s place, the × back under the pointer.
            if edited && !close.hovered() {
                ui.painter().circle_filled(close_rect.center(), 3.5, t.yellow);
            } else {
                style::paint_icon(ui, icons::X, close_rect, 12.0, if close.hovered() { t.fg } else { t.dim });
            }
        }
    }
    let tip = match state {
        Some(_) => "Close (stops its Pi). Ctrl+W when it is idle",
        None if edited => "Edited, not saved: close (asks first)",
        None => "Close",
    };
    let closed = close.is_some_and(|c| c.tip(tip).clicked());
    (response, closed)
}

/// Color of the context gauge: orange then red as the window fills.
pub(super) fn context_color(percent: Option<f64>, v: &egui::Visuals) -> Color32 {
    match percent {
        Some(p) if p >= CONTEXT_ALERT => v.error_fg_color,
        Some(p) if p >= CONTEXT_WARN => v.warn_fg_color,
        _ => v.hyperlink_color,
    }
}

/// What a permission mode (a `MODES` key) lets Pi do, in a line.
pub(super) fn mode_help(key: &str) -> &'static str {
    match key {
        "accept-edits" => "Writes inside the folder pass; outside it, and commands, ask.",
        "plan" => "Read-only: whatever writes or runs is refused.",
        _ => "Every tool that writes or runs waits for your approval.",
    }
}

/// The permission mode Pier's extension reports, and the menu to switch it (applied at once, even during a run).
pub(super) fn mode_menu(tab: &mut Tab, ui: &mut egui::Ui, current: &str) {
    let color = if current == MODES[0].1 { ui.visuals().weak_text_color() } else { ui.visuals().warn_fg_color };
    let mut pick = None;
    let button = egui::Button::new(style::picked(RichText::new(current).color(color), ui));
    let (response, _) = menu::show(ui, button, |ui| {
        for (key, label) in MODES.iter() {
            if menu::Item::new(label).chosen(*label == current).detail(mode_help(key)).show(ui).clicked() {
                pick = Some(*key);
                ui.close();
            }
        }
        menu::note(ui, "Back to Supervised in every new tab and after a fork.");
        menu::separator(ui);
        let edit = menu::Item::new("Edit allowed commands…").icon(icons::PENCIL).show(ui).tip(
            "Commands that run without asking (except in Plan): a single command starting with an entry, inside the folder, nothing risky.",
        );
        if edit.clicked() {
            let opened =
                pier::allowlist::ensure_file(&pier::allowlist::path()).and_then(|p| super::open_in_editor(&p).map_err(|e| e.to_string()));
            if let Err(e) = opened {
                tab.t.error(format!("Cannot open the allowlist: {e}"));
            }
            ui.close();
        }
    });
    response.tip("Permission mode of this tab");
    if let Some(key) = pick {
        tab.set_mode(key);
    }
}

/// How full the model's window is, as a ring beside the send button: it fills as the context grows, amber near the
/// limit, red at it. Its help gives the numbers and the session's cost.
pub(super) fn context_ring(tab: &Tab, ui: &mut egui::Ui) {
    let Some(stats) = tab.t.stats() else { return };
    let Some(c) = &stats.context_usage else { return };
    let t = style::theme(ui);
    let v = ui.visuals();
    let percent = c.percent;
    let color = match percent {
        Some(p) if p >= CONTEXT_ALERT => v.error_fg_color,
        Some(p) if p >= CONTEXT_WARN => v.warn_fg_color,
        _ => t.fg.gamma_multiply(0.7),
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(22.0, 28.0), egui::Sense::hover());
    let center = rect.center();
    let radius = 7.0;
    let painter = ui.painter();
    painter.circle_stroke(center, radius, egui::Stroke::new(2.0, t.fg.gamma_multiply(0.15)));
    // From the top, clockwise; at least a sliver once there is anything.
    let share = percent.map_or(0.0, |p| (p / 100.0).clamp(0.0, 1.0) as f32);
    let share = if share > 0.0 { share.max(0.03) } else { 0.0 };
    if share > 0.0 {
        let steps = (share * 48.0).ceil().max(2.0) as usize;
        let start = -std::f32::consts::FRAC_PI_2;
        let points: Vec<egui::Pos2> = (0..=steps)
            .map(|i| {
                let a = start + std::f32::consts::TAU * share * i as f32 / steps as f32;
                center + radius * egui::vec2(a.cos(), a.sin())
            })
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(2.0, color)));
    }
    let used = match percent {
        Some(p) if p > 0.0 && p < 1.0 => "< 1%".to_owned(),
        Some(p) => format!("{p:.0}%"),
        None => "?".to_owned(), // right after a compaction
    };
    let tokens = c.tokens.map_or_else(|| "?".to_owned(), |t| format!("{:.1}k", t as f64 / 1000.0));
    let window = format!("{:.0}k", c.context_window as f64 / 1000.0);
    let cost = if stats.cost >= 0.01 { format!("${:.2}", stats.cost) } else { format!("${:.4}", stats.cost) };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("Context {used}")));
    response
        .tip(format!("Context: {used}, {tokens} of {window} tokens\nSession cost: {cost}\nPi compacts the session as it nears the limit."));
}

/// Current model; the menu lists Pi's models (asked when it opens) with a search box, since providers can have hundreds.
pub(super) fn model_menu(tab: &mut Tab, ui: &mut egui::Ui) {
    // Pi says "unknown" when it has no model it may use.
    let chosen = tab.t.model().filter(|m| m.id != "unknown");
    let current = match (chosen, tab.t.answered_by.as_deref()) {
        // Auto: the model it picked last, so you see who answers.
        (Some(m), Some(by)) if m.provider == "pier" => format!("Auto → {}", super::catalog::model_label(by)),
        (Some(m), _) if m.provider == "pier" && m.id == "auto" => "Auto".to_owned(),
        (Some(m), _) => m.name.clone().unwrap_or_else(|| m.id.clone()),
        (None, _) => "Choose a model".to_owned(),
    };
    let current_key = chosen.map(|m| m.key());
    // The filter's text is pure UI state: kept in egui's memory, not in the tab.
    let filter_id = ui.make_persistent_id(("model_filter", tab.id));
    let known = tab.t.models_known();
    let (response, picked) = menu::show(ui, egui::Button::new(style::picked(current, ui)), |ui| {
        ui.set_min_width(340.0);
        if tab.t.models().is_empty() {
            // Not asked yet or on its way; or Pi has none: no provider has a key.
            if known {
                menu::heading(ui, "No model yet");
                menu::note(ui, "Pi lists the models of the providers it has a key or a sign-in for. Add one in Settings.");
                ui.add_space(2.0);
                if menu::Item::new("Set up a provider…").icon(icons::SETTINGS).show(ui).clicked() {
                    super::settings_page::open_at(ui.ctx(), "models");
                    ui.close();
                }
            } else {
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    style::spinning(ui, 12.0, style::theme(ui).dim);
                    menu::note(ui, "Asking Pi for its models…");
                });
            }
            return None;
        }
        let mut filter = menu::Filter::show(ui, filter_id, "Search models");
        // Each model under its provider, by its name; the search also finds provider/id.
        let matching: Vec<_> = tab
            .t
            .models()
            .iter()
            // Pier's agents' own models (pier/worker…) are theirs, not a choice for a conversation.
            .filter(|m| m.provider != "pier" || m.id == "auto")
            .filter_map(|m| {
                let name = m.name.clone().unwrap_or_else(|| m.id.clone());
                let found = filter.find(&name).or_else(|| filter.find(&m.key()).map(|_| None))?;
                Some((m, name, found))
            })
            .take(MODEL_LIST_MAX)
            .collect();
        let (lit, entered) = filter.rows(ui, matching.len());
        let mut pick = entered.map(|n| matching[n].0.clone());
        super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(360.0), [false, true], |ui| {
            if matching.is_empty() {
                menu::note(ui, "No model matches.");
            }
            let mut provider = "";
            for (n, (m, name, found)) in matching.iter().enumerate() {
                if m.provider != provider {
                    if !provider.is_empty() {
                        ui.add_space(4.0);
                    }
                    provider = &m.provider;
                    menu::heading(ui, &super::catalog::provider_name(provider));
                }
                let mut what = Vec::new();
                if m.reasoning {
                    what.push("thinks");
                }
                if m.input.iter().any(|i| i == "image") {
                    what.push("images");
                }
                let note = what.join(" · ");
                let key = m.key();
                let mut item =
                    menu::Item::new(name).chosen(current_key.as_deref() == Some(key.as_str())).lit(n == lit).found(found.clone());
                if !note.is_empty() {
                    item = item.note(&note);
                }
                if item.show(ui).tip(key).clicked() {
                    pick = Some((*m).clone());
                }
            }
        });
        menu::separator(ui);
        if menu::Item::new("Providers and keys…").icon(icons::SETTINGS).show(ui).clicked() {
            super::settings_page::open_at(ui.ctx(), "models");
            ui.close();
        }
        menu::Filter::footer(ui);
        if pick.is_some() {
            ui.close();
        }
        pick
    });
    if response.clicked() {
        tab.refresh_models();
    }
    if let Some(Some(m)) = picked {
        tab.set_model(&m);
    }
}

/// Thinking level, limited to what the current model accepts; hidden for models without reasoning.
pub(super) fn thinking_menu(tab: &mut Tab, ui: &mut egui::Ui) {
    if tab.t.thinking_levels().len() < 2 {
        return;
    }
    let current = tab.t.thinking().map(str::to_owned).unwrap_or_else(|| "?".into());
    let mut pick = None;
    menu::show(ui, egui::Button::new(style::picked(format!("thinking: {current}"), ui)), |ui| {
        for level in tab.t.thinking_levels() {
            if menu::Item::new(level).chosen(*level == current).show(ui).clicked() {
                pick = Some(level.clone());
                ui.close();
            }
        }
    });
    if let Some(level) = pick {
        tab.set_thinking(&level);
    }
}
