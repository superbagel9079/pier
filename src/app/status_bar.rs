//! The middle column's head (title, folder, Stop) and tabs (right-click renames), and the composer's pickers (mode,
//! model, thinking).

use super::style::Tip;
use super::{PierApp, icons, menu, motion, style};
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
        State::Running => ("Running", v.text_cursor.stroke.color),
        State::Blocked => ("Waiting for you", v.warn_fg_color),
        State::Completed => ("Done", ok_green(v)),
        State::Stopped => ("Stopped", v.weak_text_color()),
        State::Failed => ("Failed", v.error_fg_color),
        State::Crashed => ("Pi has quit", v.error_fg_color),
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
        // How far the right column comes over the window's buttons, whole or sliding: they need no room here then.
        let beside = ui.max_rect().right() - ui.available_rect_before_wrap().right();
        let head = egui::Panel::top("head").exact_size(44.0).frame(style::clear(margin)).show(ui, |ui| {
            // The window resized, or a column sliding: the tabs follow at once instead of gliding after it.
            let (width_id, width) = (egui::Id::NULL.with("head width"), ui.max_rect().width());
            let resized = ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or(width_id, width), width)) != width;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space((super::window::CONTROLS_WIDTH - beside).max(0.0));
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
                    // Not "Waiting for you": the request is there, and the tab has its yellow dot.
                    if matches!(state, State::Failed | State::Crashed) {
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
                    self.tab_row(ui, new_page, resized);
                });
            });
        });
        style::hairline_under(ui, head.response.rect);
    }

    /// The open conversations as chips; + opens the New conversation page.
    fn tab_row(&mut self, ui: &mut egui::Ui, new_page: bool, resized: bool) {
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
                            let look = Look { mark: Some(&tab.folder), state: Some(state), edited: false, file: false, resized };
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
                            let icon = super::files_view::file_icon(&file.path);
                            let id = super::panes::file_id(&file.path);
                            let width = if active { active_title } else { max_title };
                            let look = Look { edited: file.dirty(), file: true, resized, ..Look::default() };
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
                            let (r, closed) =
                                tab_item(ui, page.id, icons::GLOBE, &title, width, active, true, Look { resized, ..Look::default() });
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
                                Look { resized, ..Look::default() },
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
                        // They slide along with the tabs before them.
                        let (from, x) = (style::paint_mark(ui), ui.cursor().left() - ui.min_rect().left());
                        let slide = egui::Id::NULL.with("tab buttons at");
                        if resized {
                            motion::land(ui.ctx(), slide);
                        }
                        let off = motion::glide(ui.ctx(), slide, x, SLIDE) - x;
                        add = button(ui, icons::PLUS, "New conversation (Ctrl+T)");
                        if !self.ws.tabs.is_empty() {
                            new_browser = button(ui, icons::GLOBE, "New browser tab, beside the conversation");
                        }
                        motion::shift(ui, from, egui::vec2(off, 0.0));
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
            let id = super::panes::file_id(&self.files[j].path);
            if self.in_pane(id) {
                self.uncover();
                self.show_lone(id);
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
            self.new_browser(ui.ctx());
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
            self.leave_new_page();
        }
        if add {
            self.open_new_page(None);
        }
    }
}

/// From a tab's edge to its icon.
const TAB_PAD: f32 = 10.0;
/// A chip's height.
const TAB_H: f32 = 28.0;
/// How long a chip takes to its new place when one opens, closes or becomes the active one.
const SLIDE: f32 = motion::MOVE;
/// A chip with no title: its icon and ×.
const CHIP_ALONE: f32 = TAB_PAD + 14.0 + 26.0;

/// How a chip looks beyond its icon and title: its folder's mark in the icon's place (a conversation's), what Pi is
/// doing there, and whether it holds unsaved edits (a file's).
#[derive(Default, Clone, Copy)]
struct Look<'a> {
    mark: Option<&'a std::path::Path>,
    state: Option<State>,
    edited: bool,
    /// A file's: its name is cut in its middle, not faded at its end.
    file: bool,
    /// The strip's own width just changed: the chip is where it goes at once.
    resized: bool,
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
    let Look { mark, state, edited, file, resized } = look;
    let t = style::theme(ui);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let key = egui::Id::NULL.with(("tab chip", id));
    let on = motion::toggle(ui.ctx(), key.with("active"), active, motion::QUICK);
    let color = style::mix(t.dim, t.fg, on);
    let cut = if file { style::middle(ui, title, &font, max_title) } else { title.to_owned() };
    // No room for a title: the icon alone (its tip says the title).
    let mut galley = (max_title > 0.0).then(|| style::faded(ui, &cut, font.clone(), color, max_title));
    let text = galley.as_ref().map_or(0.0, |g| 8.0 + g.size().x.min(max_title));
    let around = TAB_PAD + 14.0 + if closable { 26.0 } else { 12.0 };
    let width = around + text;
    // Conversations' and files' tabs are taken by the pointer to a pane.
    let sense = if id == u64::MAX { egui::Sense::click() } else { egui::Sense::click_and_drag() };
    // Its room is where it goes; it glides there from where it was, in the strip's own points (scrolling moves it at
    // once), and answers the pointer where it is seen. A new one fades in, in place.
    let (room, _) = ui.allocate_exact_size(egui::vec2(width, TAB_H), egui::Sense::hover());
    let ctx = ui.ctx().clone();
    let born = motion::since(&ctx, key);
    if resized || born == ctx.input(|i| i.time) {
        motion::land(&ctx, key.with("x"));
        motion::land(&ctx, key.with("width"));
    }
    let start = ui.min_rect().left();
    let x = start + motion::glide(&ctx, key.with("x"), room.left() - start, SLIDE);
    let wide = motion::glide(&ctx, key.with("width"), width, SLIDE);
    if (wide - width).abs() > 0.5 {
        // On its way, its title fills the room there is, fading out at its end as ever.
        let room = wide - around - 8.0;
        galley = (room > 1.0).then(|| style::faded(ui, &cut, font, color, room));
    }
    let rect = egui::Rect::from_min_size(egui::pos2(x, room.top()), egui::vec2(wide, TAB_H));
    let response = ui.interact(rect, key, sense).on_hover_cursor(egui::CursorIcon::PointingHand);
    let opacity = ui.opacity();
    ui.multiply_opacity(motion::entrance(&ctx, born, motion::SHOW));
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, active, title));
    let close_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 14.0, rect.center().y), egui::vec2(18.0, 18.0));
    let close = closable.then(|| ui.interact(close_rect, ui.make_persistent_id(("tab_close", id)), egui::Sense::click()));
    if ui.is_rect_visible(rect) {
        style::focus_ring(ui, &response, rect);
        let r = style::radius(ui);
        let lit = style::hover_fade(ui, &response, response.hovered());
        if lit > 0.0 && on < 1.0 {
            ui.painter().rect_filled(rect, r, t.wash(0.05 * lit * (1.0 - on)));
        }
        if on > 0.0 {
            ui.painter().rect_filled(rect, r, t.tint(t.accent, 0.12).gamma_multiply(on));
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
            let at = egui::pos2(rect.left() + TAB_PAD + 22.0, rect.center().y - galley.size().y / 2.0);
            ui.painter().galley(at, galley, color);
        }
        if let Some(close) = &close {
            if close.hovered() {
                ui.painter().rect_filled(close_rect, r, t.wash(0.10));
            }
            close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Close {title}")));
            style::focus_ring(ui, close, close_rect);
            // Edited, not saved: a dot in the ×'s place, the × back under the pointer.
            if edited && !close.hovered() {
                ui.painter().circle_filled(close_rect.center(), 3.5, t.yellow);
            } else {
                style::paint_icon(ui, icons::X, close_rect, 12.0, if close.hovered() { t.fg } else { t.dim });
            }
        }
    }
    ui.set_opacity(opacity);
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
        "accept-edits" => "Edits in the folder pass; anything else asks.",
        "plan" => "Read-only: whatever writes or runs is refused.",
        _ => "Every tool that writes or runs waits for your approval.",
    }
}

/// The permission modes as a menu's rows, `current` (a `MODES` key) checked: the key of the one picked.
pub(super) fn mode_rows(ui: &mut egui::Ui, current: &str) -> Option<&'static str> {
    let mut pick = None;
    for (key, label) in MODES {
        if menu::Item::new(label).chosen(key == current).detail(mode_help(key)).show(ui).clicked() {
            pick = Some(key);
            ui.close();
        }
    }
    pick
}

/// The permission mode Pier's extension reports (its label), and the menu to switch it (applied at once, even during
/// a run).
pub(super) fn mode_menu(tab: &mut Tab, ui: &mut egui::Ui, current: &str, shape: super::composer::Shape) {
    let button = super::composer::mode_button(ui, current, shape);
    let key = MODES.iter().find(|(_, label)| *label == current).map_or("", |m| m.0);
    let mut pick = None;
    menu::under(ui, button, |ui| {
        pick = mode_rows(ui, key);
        menu::note(ui, "A fork starts in Supervised. So does a new conversation, unless you choose another mode.");
        menu::separator(ui);
        let edit = menu::Item::new("Edit allowed commands…")
            .icon(icons::PENCIL)
            .show(ui)
            .tip("Commands Pi runs without asking, in every project, except in Plan.");
        if edit.clicked() {
            let opened =
                pier::allowlist::ensure_file(&pier::allowlist::path()).and_then(|p| super::open_in_editor(&p).map_err(|e| e.to_string()));
            if let Err(e) = opened {
                tab.t.error(format!("Cannot open the allowed commands: {e}"));
            }
            ui.close();
        }
    });
    if let Some(key) = pick {
        tab.set_mode(key);
    }
}

/// How full the model's window is, as a ring beside the send button: it fills as the context grows, amber near the
/// limit, red at it. Its help gives the numbers and the session's cost; its menu makes room now.
pub(super) fn context_ring(tab: &mut Tab, ui: &mut egui::Ui) {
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
    let (rect, response) = ui.allocate_exact_size(egui::vec2(22.0, 28.0), egui::Sense::click());
    let center = rect.center();
    let radius = 7.0;
    let painter = ui.painter();
    painter.circle_stroke(center, radius, egui::Stroke::new(2.0, t.fg.gamma_multiply(0.15)));
    // From the top, clockwise; at least a sliver once there is anything.
    let share = percent.map_or(0.0, |p| (p / 100.0).clamp(0.0, 1.0) as f32);
    let share = if share > 0.0 { share.max(0.03) } else { 0.0 };
    let share = super::motion::glide(ui.ctx(), egui::Id::NULL.with(("context ring", tab.id)), share, super::motion::MOVE);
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
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Context {used}")));
    style::focus_ring(ui, &response, rect);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).tip(format!(
        "Context: {used}, {tokens} of {window} tokens\nCost: {cost}\nNear the limit, Pi makes a summary and goes on from it."
    ));
    let busy = tab.busy();
    let (_, asked) = menu::under(ui, response, |ui| {
        let mut asked = false;
        if busy {
            menu::note(ui, "Once Pi is done, you can make a summary here.");
        } else {
            asked = menu::Item::new("Make a summary now").show(ui).clicked();
            menu::note(ui, "More room for Pi, which forgets some details.");
        }
        menu::separator(ui);
        if menu::Item::new("See what everything cost").show(ui).clicked() {
            super::settings_page::open_at(ui.ctx(), "spending");
            ui.close();
        }
        if asked {
            ui.close();
        }
        asked
    });
    if asked == Some(true) {
        tab.compact("");
    }
}

/// What the model button says: who answers, and how hard it thinks (nothing for a model that does not).
pub(super) fn model_words(tab: &Tab) -> (String, Option<String>) {
    // Pi says "unknown" when it has no model it may use.
    let chosen = tab.t.model().filter(|m| m.id != "unknown");
    let model = match (chosen, tab.t.answered_by.as_deref()) {
        // Auto: the model it picked last, so you see who answers.
        (Some(m), Some(by)) if m.provider == "pier" => format!("Auto → {}", super::catalog::label(by)),
        (Some(m), _) => super::catalog::label(&m.key()),
        (None, _) => "Choose a model".to_owned(),
    };
    let level = tab.t.thinking().filter(|_| tab.t.thinking_levels().len() > 1).map(super::catalog::level_name);
    (model, level)
}

/// Current model and thinking level. The menu lists Pi's models (asked when it opens) with a search box, since
/// providers can have hundreds; under them, the levels the model accepts.
pub(super) fn model_menu(tab: &mut Tab, ui: &mut egui::Ui, shape: super::composer::Shape) {
    let chosen = tab.t.model().filter(|m| m.id != "unknown");
    let current_key = chosen.map(|m| m.key());
    // The filter's text is pure UI state: kept in egui's memory, not in the tab.
    let filter_id = ui.make_persistent_id(("model_filter", tab.id));
    let known = tab.t.models_known();
    let (model, level) = model_words(tab);
    let button = super::composer::model_button(ui, &model, level.as_deref(), shape);
    let mut thinking = None;
    let (response, picked) = menu::under(ui, button, |ui| {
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
        // Each model under its provider, by its id as everywhere in Pier; the search also finds its name and provider/id.
        let matching: Vec<_> = tab
            .t
            .models()
            .iter()
            // Pier's agents' own models (pier/worker…) are theirs, not a choice for a conversation.
            .filter(|m| m.provider != "pier" || m.id == "auto")
            .filter_map(|m| {
                let id = if m.provider == "pier" { super::catalog::label(&m.key()) } else { m.id.clone() };
                let by = |text: &str| filter.find(text).map(|_| None);
                let found = filter.find(&id).or_else(|| m.name.as_deref().and_then(by)).or_else(|| by(&m.key()))?;
                Some((m, id, found))
            })
            .take(MODEL_LIST_MAX)
            .collect();
        let (lit, entered) = filter.rows(ui, matching.len(), matching.iter().position(|m| Some(m.0.key()) == current_key));
        let mut pick = entered.map(|n| matching[n].0.clone());
        super::style::scrolled(ui, egui::ScrollArea::vertical().max_height(360.0), [false, true], |ui| {
            if matching.is_empty() {
                menu::note(ui, "No model matches.");
            }
            let mut provider = "";
            for (n, (m, id, found)) in matching.iter().enumerate() {
                if m.provider != provider {
                    if !provider.is_empty() {
                        ui.add_space(4.0);
                    }
                    provider = &m.provider;
                    menu::heading(ui, &super::catalog::provider_name(provider));
                }
                let key = m.key();
                let item = menu::Item::new(id).chosen(current_key.as_deref() == Some(key.as_str())).lit(n == lit).found(found.clone());
                let r = item.detail(super::catalog::abilities(m.reasoning, m.input.iter().any(|i| i == "image"))).show(ui).tip(key);
                filter.follow(ui, n, &r);
                if r.clicked() {
                    pick = Some((*m).clone());
                }
            }
        });
        let levels = tab.t.thinking_levels();
        if levels.len() > 1 {
            menu::separator(ui);
            let names: Vec<String> = levels.iter().map(|l| super::catalog::level_name(l)).collect();
            let on = levels.iter().position(|l| tab.t.thinking() == Some(l));
            thinking = menu::choices(ui, "Thinking", &names, on).map(|n| levels[n].clone());
        }
        menu::separator(ui);
        if menu::Item::new("Providers and accounts…").icon(icons::SETTINGS).show(ui).clicked() {
            super::settings_page::open_at(ui.ctx(), "models");
            ui.close();
        }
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
    if let Some(level) = thinking {
        tab.set_thinking(&level);
    }
}
