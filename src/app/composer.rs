//! The message card at the bottom: send a prompt (Enter), or steer while a run is going; the model, thinking level and
//! permission mode sit in the card. Typing `/` opens a palette of Pi's commands, `@` one
//! of the project's files. Images come by pasting (Ctrl+V), dropping a file on the window, or Attach image….

use super::style::Tip;
use super::{icons, menu, style};
use eframe::egui::{self, RichText};
use pier::attach::Image;
use pier::complete::{self, SHOWN_MAX};
use pier::session::state::State;
use pier::settings::Settings;
use pier::voice::Voice;
use pier::workspace::Tab;

/// What a palette line puts in the editor.
#[derive(Clone)]
enum Pick {
    Command(String),
    File(String),
}

/// The editor of `tab_id`'s composer, whatever pane it is drawn in (Escape stops a run only from there or from nowhere).
pub fn editor_id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("composer_editor", tab_id))
}

/// Whether the key that sends was pressed in `editor`: Enter, or Ctrl+Enter (setting). Taken with exactly those keys
/// (`consume_key` would take Shift+Enter too), before the editor would insert the line break.
pub(super) fn send_key(ui: &egui::Ui, editor: egui::Id, ctrl_enter: bool) -> bool {
    take_key(ui, editor, if ctrl_enter { egui::Modifiers::COMMAND } else { egui::Modifiers::NONE }, egui::Key::Enter)
}

/// `wanted` pressed in `editor` with exactly the keys `held`, and taken.
fn take_key(ui: &egui::Ui, editor: egui::Id, held: egui::Modifiers, wanted: egui::Key) -> bool {
    let it = |e: &egui::Event| {
        matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. }
            if *key == wanted && modifiers.matches_exact(held))
    };
    ui.memory(|m| m.has_focus(editor))
        && ui.input_mut(|i| {
            let before = i.events.len();
            i.events.retain(|e| !it(e));
            i.events.len() < before
        })
}

/// The keys of the `/` or `@` list, taken before the editor sees them: the arrows light a row, Tab and Enter take it.
/// Returns the lit row, and the one taken. `typed`: the row written in full already, lit first; Enter there sends.
fn list_keys(ui: &egui::Ui, editor: egui::Id, input: &str, rows: usize, typed: Option<usize>) -> (usize, Option<usize>) {
    use egui::{Key, Modifiers};
    if rows == 0 {
        return (0, None);
    }
    let id = editor.with("list row");
    let (seen, row): (String, usize) = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut row = if seen == input { row.min(rows - 1) } else { typed.unwrap_or(0) };
    let cursor = egui::TextEdit::load_state(ui.ctx(), editor).and_then(|s| s.cursor.char_range());
    let at_end = cursor.is_none_or(|c| c.is_empty() && c.primary.index.0 >= input.chars().count());
    let key = |key| take_key(ui, editor, Modifiers::NONE, key);
    if at_end && key(Key::ArrowDown) {
        row = (row + 1).min(rows - 1);
    }
    // From the first row, up is the message's: it may have several lines.
    if at_end && row > 0 && key(Key::ArrowUp) {
        row -= 1;
    }
    ui.data_mut(|d| d.insert_temp(id, (input.to_owned(), row)));
    let taken = key(Key::Tab) || (at_end && typed != Some(row) && key(Key::Enter));
    (row, taken.then_some(row))
}

/// Escape with the `/` or `@` list of `tab` open closes it, until the text changes. Says whether it did.
pub(super) fn escape_list(ctx: &egui::Context, tab: &Tab) -> bool {
    let editor = editor_id(tab.id);
    let open = ctx.data(|d| d.get_temp(editor.with("list open"))).unwrap_or(false);
    if !open || !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        return false;
    }
    ctx.data_mut(|d| d.insert_temp(editor.with("list closed for"), tab.input.clone()));
    ctx.memory_mut(|m| m.request_focus(editor)); // egui takes the keyboard from a field at Escape
    true
}

/// `active`: what is pasted or dropped is for it.
pub(super) fn show(tab: &mut Tab, ui: &mut egui::Ui, settings: &Settings, active: bool, schedule: &mut super::schedule_view::Schedule) {
    if active {
        take_images(tab, ui);
    }
    let (editor_id, ctrl_enter) = (editor_id(tab.id), settings.send_with_ctrl_enter);
    let paused = take_words(ui, &mut tab.preparing, &mut tab.input, editor_id);

    // One palette at a time: commands while the editor starts with `/`, files while it ends with `@partial`.
    let commands = complete::commands(tab.t.commands(), &tab.input);
    let closed = ui.data(|d| d.get_temp::<String>(editor_id.with("list closed for"))).is_some_and(|text| text == tab.input);
    let (header, lines): (String, Vec<(String, Option<String>, Pick)>) = if closed {
        (String::new(), vec![])
    } else if !commands.is_empty() {
        let total = commands.len();
        let lines: Vec<_> = commands
            .iter()
            .take(SHOWN_MAX)
            .map(|c| (format!("/{}", c.name), c.description.clone(), Pick::Command(c.name.clone())))
            .collect();
        let header =
            if total > lines.len() { format!("Pi commands: {} of {total}, type to filter", lines.len()) } else { "Pi commands".to_owned() };
        (header, lines)
    } else if let Some((files, total)) = tab.file_suggestions(SHOWN_MAX) {
        let header = match total {
            0 => "No matching file (ignored files are not listed)".to_owned(),
            t if t > files.len() => format!("Files: {} of {t}, type to filter", files.len()),
            _ => "Files".to_owned(),
        };
        (header, files.into_iter().map(|f| (f.clone(), None, Pick::File(f))).collect())
    } else {
        (String::new(), vec![])
    };

    ui.data_mut(|d| d.insert_temp(editor_id.with("list open"), !header.is_empty()));

    let typed = lines.iter().position(|(_, _, p)| match p {
        Pick::Command(name) => tab.input.strip_prefix('/') == Some(name),
        Pick::File(path) => complete::mention_query(&tab.input) == Some(path),
    });
    let (lit, taken) = list_keys(ui, editor_id, &tab.input, lines.len(), typed);
    let mut pick: Option<Pick> = taken.map(|n| lines[n].2.clone());

    // Enter sends and Shift+Enter starts a new line, or Ctrl+Enter sends (setting): taken before the editor would insert the line break.
    let enter = send_key(ui, editor_id, ctrl_enter) || paused && settings.dictation_sends;
    let running = tab.run_going();
    // Alt+Enter while Pi works: the message waits until it is done.
    let later = running && take_key(ui, editor_id, egui::Modifiers::ALT, egui::Key::Enter);
    let (send_key, new_line) = if ctrl_enter { ("Ctrl+Enter", "Enter") } else { ("Enter", "Shift+Enter") };

    egui::Panel::bottom(("input", tab.id))
        .frame(style::clear(egui::Margin { left: 24, right: 24, top: 4, bottom: 10 }))
        .show_separator_line(false)
        .show(ui, |ui| {
            // The checkpoint taken before a send is quick most times: said only when it takes long (a big folder), so
            // the line does not flash on every message.
            let since = ui.make_persistent_id("saving since");
            if tab.saving() {
                let now = ui.input(|i| i.time);
                let start = ui.data_mut(|d| *d.get_temp_mut_or(since, now));
                if now - start > 1.5 {
                    ui.weak("Saving a restore point before sending…");
                } else {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
            } else {
                ui.data_mut(|d| d.remove::<f64>(since));
            }
            let line = egui::Id::NULL.with(("run line", tab.id));
            // The space above the card is there with the lines or without them.
            let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
            // Blocked, the request just above says it.
            let working = tab.t.state() == State::Running;
            super::motion::section(ui, line, working, false, |ui| style::in_column(ui, |ui| run_line(tab, ui)));
            super::queue_view::show(tab, ui);
            ui.spacing_mut().item_spacing.y = gap;
            ui.add_space(gap);
            style::in_column(ui, |ui| {
                style::card(ui).inner_margin(CARD).show(ui, |ui| {
                    pending_row(ui, &mut tab.images, &mut tab.attached, &mut tab.preparing);
                    let summarising = tab.t.summarising();
                    let hint = if running && !summarising { "Pi reads it at its next step" } else { "Message Pi" };
                    editor(ui, &mut tab.input, editor_id, hint, 1);
                    // Fail closed: no prompt reaches Pi before Pier's approval extension has reported in.
                    let alive = tab.t.state() != State::Crashed && tab.t.supervised() && !summarising;
                    let empty = tab.input.trim().is_empty() && tab.images.is_empty() && tab.attached.is_empty();
                    let sent = egui::Id::NULL.with(("sent", tab.id));
                    let mut send = enter;
                    let mut after = later;
                    let mut insert = None;
                    controls(ui, |ui| {
                        let mode = tab.mode().map(str::to_owned);
                        let (model, level) = super::status_bar::model_words(tab);
                        let words = [mode.as_deref().unwrap_or_default(), &model, level.as_deref().unwrap_or_default()];
                        let shape = shape(ui, words, running && !empty);
                        insert = attach_menu(tab, ui, new_line);
                        if let Some(mode) = &mode {
                            super::status_bar::mode_menu(tab, ui, mode, shape);
                        } else if tab.t.state() != State::Crashed {
                            // Pi starting: nothing is sent before Pier's approval extension reports in.
                            let t = style::theme(ui);
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.add_space(6.0);
                            style::spinning(ui, 12.0, t.dim);
                            ui.label(RichText::new("Starting Pi…").small().color(t.dim))
                                .tip("You can write now, and send when Pi is ready.");
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // While Pi works and nothing is typed, the send button stops the run.
                            if running && empty {
                                // The second click of a double click on Send is not for the Stop that took its place.
                                let since = ui.data(|d| d.get_temp::<f64>(sent)).unwrap_or(f64::NEG_INFINITY);
                                if slot(ui, Slot::Stop, "Stop (Escape)") && ui.input(|i| i.time) - since > 0.4 {
                                    tab.stop();
                                }
                            } else if running {
                                let hint = match summarising {
                                    true => "Send once the summary is made".to_owned(),
                                    false => format!("Send: Pi reads it at its next step ({send_key})"),
                                };
                                send |= slot(ui, if alive { Slot::Send } else { Slot::Idle }, &hint);
                            } else {
                                send |= slot(ui, if alive && !empty { Slot::Send } else { Slot::Idle }, &format!("Send ({send_key})"));
                            }
                            mic_button(ui, &mut tab.preparing);
                            if shape.clock {
                                do_later(tab, ui, schedule);
                            }
                            ui.add_space(4.0);
                            if shape.ring {
                                super::status_bar::context_ring(tab, ui);
                            }
                            if mode.is_some() {
                                super::status_bar::model_menu(tab, ui, shape);
                            }
                            if running && !empty && !summarising {
                                let queue = egui::Button::new(RichText::new("Queue").small()).frame_when_inactive(false);
                                let queue = ui.add_enabled(alive, queue.min_size(egui::vec2(0.0, style::CONTROL_H)));
                                after |= queue.tip("Pi reads it once it is done with everything else (Alt+Enter)").clicked();
                            }
                        });
                    });
                    if let Some(text) = insert {
                        type_in(tab, ui, editor_id, text);
                    }
                    if (send || after) && alive && !empty {
                        let now = ui.input(|i| i.time);
                        ui.data_mut(|d| d.insert_temp(sent, now));
                        // Given to Pi while it works, it waits above the box: what is being read stays in sight.
                        if !running {
                            super::transcript_view::go(ui.ctx(), tab.id, super::transcript_view::Go::End);
                        }
                        if after { tab.queue_after() } else { tab.submit() }
                    }
                })
            });
        });
    // Drawn after the editor panel, so it sits just above it.
    if !header.is_empty() {
        egui::Panel::bottom(("palette", tab.id)).frame(style::clear(egui::Margin::symmetric(24, 0))).show_separator_line(false).show(
            ui,
            |ui| {
                style::in_column(ui, |ui| {
                    style::card(ui).inner_margin(6).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(&header).small().weak());
                        ui.add_space(4.0);
                        for (n, (label, description, p)) in lines.iter().enumerate() {
                            // A path is known by its end; Pi's commands are short.
                            let font = egui::TextStyle::Button.resolve(ui.style());
                            let room = ui.available_width() - 2.0 * ui.spacing().button_padding.x - 1.0;
                            let label = &if matches!(p, Pick::File(_)) { style::middle(ui, label, &font, room) } else { label.clone() };
                            let text = match description {
                                Some(d) => egui::Button::new(RichText::new(label)).right_text(RichText::new(d).small().weak()),
                                None => egui::Button::new(RichText::new(label)),
                            };
                            if ui
                                .add(
                                    text.selected(n == lit)
                                        .frame_when_inactive(n == lit)
                                        .truncate()
                                        .min_size(egui::vec2(ui.available_width(), 28.0)),
                                )
                                .clicked()
                            {
                                pick = Some(p.clone());
                            }
                        }
                    })
                });
            },
        );
    }

    if let Some(p) = pick {
        match p {
            Pick::Command(name) => tab.input = format!("/{name} "),
            Pick::File(path) => tab.mention(&path),
        }
        type_in(tab, ui, editor_id, "");
    }
}

/// `text` added at the end of the message, and back to the editor, cursor after it, ready to go on typing.
pub(super) fn type_in(tab: &mut Tab, ui: &egui::Ui, editor_id: egui::Id, text: &str) {
    if !text.is_empty() && !tab.input.is_empty() && !tab.input.ends_with(char::is_whitespace) {
        tab.input.push(' ');
    }
    tab.input.push_str(text);
    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id) {
        let end = egui::text::CCursor::new(tab.input.chars().count());
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
        state.store(ui.ctx(), editor_id);
    }
    ui.memory_mut(|m| m.request_focus(editor_id));
}

/// Inside the message card, here and on the New conversation page: the text on the left edge, the controls as far
/// from the bottom as from the right.
pub(super) const CARD: egui::Margin = egui::Margin { left: 12, right: 7, top: 11, bottom: 7 };

/// The message's field: as tall as its text up to a third of the window, then it scrolls.
pub(super) fn editor(ui: &mut egui::Ui, text: &mut String, id: egui::Id, hint: &str, rows: usize) -> egui::Response {
    let most = (ui.ctx().content_rect().height() / 3.0).clamp(60.0, 240.0);
    let card = style::theme(ui).card;
    let area = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, true]).max_height(most).min_scrolled_height(most);
    let field = egui::TextEdit::multiline(text)
        .id(id)
        .frame(egui::Frame::NONE)
        .background_color(card)
        .desired_rows(rows)
        .desired_width(f32::INFINITY)
        .hint_text(hint);
    style::scrolled(ui, area, [false, true], |ui| ui.add(field)).inner
}

/// The row of controls under the text: quiet, all one height, the + lined up with the text (its square reaches past the
/// text's edge, without widening the card).
pub(super) fn controls(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), style::CONTROL_H));
    let reach = egui::Rect::from_min_max(row.min - egui::vec2(8.0, 0.0), row.max);
    let mut line = ui.new_child(egui::UiBuilder::new().max_rect(reach).layout(egui::Layout::left_to_right(egui::Align::Center)));
    style::quiet(&mut line);
    line.spacing_mut().item_spacing.x = 2.0;
    add(&mut line);
    ui.advance_cursor_after_rect(row);
}

/// What the controls keep in the room they have: as it narrows go the context ring, the carets, the thinking level,
/// then the clock and the mode's word (a shield stays). The model's name never goes.
#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub(super) ring: bool,
    pub(super) clock: bool,
    carets: bool,
    level: bool,
    words: bool,
    /// The most the model's words may take.
    model: f32,
}

impl Shape {
    /// The same for two models: each has half the room, less the word between them.
    pub(super) fn halved(self) -> Self {
        Self { model: ((self.model - 48.0) / 2.0).max(0.0), ..self }
    }
}

/// A caret and the space before it, in a button.
const CARET: f32 = 14.0;

/// The fullest shape that fits `ui`'s width. `words`: the mode, the model, the thinking level. `queue`: Queue shows.
pub(super) fn shape(ui: &egui::Ui, words: [&str; 3], queue: bool) -> Shape {
    let small = egui::TextStyle::Small.resolve(ui.style());
    let wide = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), small.clone(), egui::Color32::WHITE).size().x;
    let level = if words[2].is_empty() { 0.0 } else { wide(&format!(" · {}", words[2])) };
    let queue = if queue { wide("Queue") + 18.0 } else { 0.0 };
    fitting(ui.available_width(), wide(words[0]), wide(words[1]), level, queue)
}

fn fitting(room: f32, mode: f32, model: f32, level: f32, queue: f32) -> Shape {
    let shape = |n: u8| {
        let mut s = Shape { ring: n < 1, carets: n < 2, level: n < 3, clock: n < 4, words: n < 4, model: 0.0 };
        let caret = if s.carets { CARET } else { 0.0 };
        // The +, the send button and the microphone, their gaps, and each button's padding.
        let others = 28.0 + 28.0 + 38.0 + 14.0 + queue + if s.ring { 24.0 } else { 0.0 } + if s.clock { 30.0 } else { 0.0 };
        let mode = if s.words { mode + 16.0 + caret } else { 28.0 };
        s.model = (room - others - mode - 16.0 - caret).max(0.0);
        s
    };
    (0..4).map(shape).find(|s| model + if s.level { level } else { 0.0 } <= s.model).unwrap_or(shape(4))
}

/// The permission mode's button: its name, or a shield where the name has no room.
pub(super) fn mode_button(ui: &mut egui::Ui, mode: &str, shape: Shape) -> egui::Response {
    // Another mode than the first is in full ink: what it lets through differs.
    let usual = mode == pier::session::transcript::MODES[0].1;
    if !shape.words {
        return style::icon_button(ui, icons::SHIELD, mode, !usual);
    }
    let text = RichText::new(mode).small();
    let text = if usual { text } else { text.color(style::theme(ui).fg) };
    control(ui, text.into(), shape.carets).tip("What Pi may do without asking, in this conversation")
}

/// The model's button: its name, then the thinking level, dim. The name is cut where even it has no room.
pub(super) fn model_button(ui: &mut egui::Ui, model: &str, level: Option<&str>, shape: Shape) -> egui::Response {
    let t = style::theme(ui);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    job.append(model, 0.0, egui::TextFormat::simple(small.clone(), t.fg));
    if let Some(level) = level.filter(|_| shape.level) {
        job.append(&format!(" · {level}"), 0.0, egui::TextFormat::simple(small, t.dim));
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(shape.model);
    let tip = level.map_or_else(|| model.to_owned(), |l| format!("{model}, thinking: {l}"));
    let words = ui.fonts_mut(|f| f.layout_job(job));
    control(ui, words.into(), shape.carets).tip(tip)
}

fn control(ui: &mut egui::Ui, text: egui::WidgetText, caret: bool) -> egui::Response {
    ui.spacing_mut().icon_spacing = CARET - 10.0;
    let button = if caret { egui::Button::new(style::picked(text, ui)) } else { egui::Button::new(text) };
    ui.add(button.min_size(egui::vec2(0.0, style::CONTROL_H)))
}

/// Above the card while Pi works: what it is doing now, how many steps so far, for how long; always in sight however
/// far the conversation is scrolled. The send button turns into Stop meanwhile (Escape too).
fn run_line(tab: &Tab, ui: &mut egui::Ui) {
    let entries = tab.t.entries();
    let secs = tab.t.run_started().map_or(0, |t| t.elapsed().as_secs());
    let t = style::theme(ui);
    egui::Frame::new().outer_margin(egui::Margin { left: 12, right: 0, top: 0, bottom: 6 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            style::spinning(ui, 12.0, t.accent);
            let what = super::transcript_view::current_step(entries).unwrap_or_else(|| "Thinking".to_owned());
            let mut job = egui::text::LayoutJob::default();
            let font = egui::TextStyle::Small.resolve(ui.style());
            job.append(&what, 0.0, egui::TextFormat::simple(font.clone(), style::mix(t.dim, t.fg, 0.6)));
            let steps = super::transcript_view::steps_so_far(entries);
            let count = match steps {
                0 => String::new(),
                1 => " · 1 step".to_owned(),
                n => format!(" · {n} steps"),
            };
            job.append(&format!("{count} · {}:{:02}", secs / 60, secs % 60), 0.0, egui::TextFormat::simple(font, t.dim));
            ui.add(egui::Label::new(job).truncate());
        });
    });
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
}

/// What was pasted (a screenshot) or dropped on the window this frame: pictures to prepare, and files or folders.
pub(super) fn pasted_and_dropped(ui: &egui::Ui) -> (Vec<impl FnOnce() -> Result<Image, String> + Send + 'static>, Vec<std::path::PathBuf>) {
    let (pasted, dropped) = ui.input(|i| {
        let pasted: Vec<_> = i
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::PasteImage(img) => Some(img.clone()),
                _ => None,
            })
            .collect();
        (pasted, i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>())
    });
    let prepare = |img: std::sync::Arc<egui::ColorImage>| {
        move || {
            // egui keeps premultiplied colors; PNG wants them straight.
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            Image::from_rgba(img.size[0] as u32, img.size[1] as u32, &rgba)
        }
    };
    (pasted.into_iter().map(prepare).collect(), dropped)
}

/// Images pasted (Ctrl+V of a screenshot) or files dropped on the window go to the active tab's next message.
fn take_images(tab: &mut Tab, ui: &egui::Ui) {
    let (pasted, dropped) = pasted_and_dropped(ui);
    for prepare in pasted {
        tab.attach_later(prepare);
    }
    tab.add_paths(dropped);
    look_again(ui, &tab.preparing);
}

/// Pier looks again soon while a picture is `preparing`, to show it once ready; once a second while the user is in the
/// window being filmed, a game perhaps, which needs the graphics card more. Coming back shows it at once.
pub(super) fn look_again(ui: &egui::Ui, preparing: &pier::attach::Preparing) {
    let away = preparing.filming().is_some() && !ui.input(|i| i.focused);
    if preparing.left() > 0 || preparing.voice.as_ref().is_some_and(Voice::moves) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(if away { 1000 } else { 50 }));
    }
}

/// What waits to go with the message, above its editor: the pictures (opened full size on a click), the files and folders
/// named to Pi, each removable, a place held for the pictures still `preparing`, and the window being filmed.
pub(super) fn pending_row(
    ui: &mut egui::Ui,
    images: &mut Vec<Image>,
    attached: &mut Vec<pier::attach::Attached>,
    preparing: &mut pier::attach::Preparing,
) {
    film_line(ui, preparing);
    voice_line(ui, preparing);
    let waiting = preparing.left() > usize::from(preparing.filming().is_some()) + usize::from(preparing.talking());
    if images.is_empty() && attached.is_empty() && !waiting {
        return;
    }
    let t = style::theme(ui);
    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        for (i, img) in images.iter().enumerate() {
            let size = pier::text::size(img.bytes as u64);
            let gone = match img.thumb.as_ref().and_then(|th| thumb_texture(ui, img, th)) {
                Some(texture) => {
                    let caption = format!("{} · {size}", img.name);
                    let (gone, opened) = thumbnail(ui, &texture, THUMB_SIDE, &caption, true);
                    if opened {
                        super::viewer::open(ui.ctx(), &img.content.data, caption);
                    }
                    gone
                }
                None => chip(ui, icons::FILE, t.dim, &format!("{}  {size}", img.name), "Remove this image", true),
            };
            if gone {
                remove = Some(i);
            }
        }
        let mut remove_file = None;
        for (i, a) in attached.iter().enumerate() {
            let (icon, color) = kind_look(std::path::Path::new(&a.name), a.folder, &t);
            if chip(ui, icon, color, a.short(), &format!("{}: Pi gets it as {} (click to remove)", a.name, a.mention()), true) {
                remove_file = Some(i);
            }
        }
        if let Some(i) = remove_file {
            attached.remove(i);
        }
        if waiting {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(THUMB_SIDE, THUMB_SIDE), egui::Sense::hover());
            ui.painter().rect_filled(rect, style::radius(ui).min(8), t.wash(0.06));
            style::spinner(ui, rect, 16.0, t.dim);
        }
    });
    if let Some(i) = remove {
        images.remove(i);
    }
    ui.add_space(4.0);
}

/// The clock: what is written starts at its hour, in a new conversation set as this one.
fn do_later(tab: &mut Tab, ui: &mut egui::Ui, schedule: &mut super::schedule_view::Schedule) {
    let not = if tab.input.trim().is_empty() {
        Some("Do it later: write something first")
    } else if tab.has_additions() {
        Some("Only words can wait: take out the files")
    } else if tab.mode().is_none() {
        Some("Do it later: wait for Pi to be ready")
    } else {
        None
    };
    let mode = |label: &str| pier::session::transcript::MODES.iter().find(|m| m.1 == label).map(|m| m.0.to_owned());
    let task = || pier::schedule::Task {
        text: tab.input.trim().to_owned(),
        folder: tab.folder.clone(),
        model: tab.t.model().filter(|m| m.id != "unknown").map(|m| m.key()),
        thinking: tab.t.thinking().map(str::to_owned),
        mode: tab.mode().and_then(mode),
        ..Default::default()
    };
    if let Some(when) = super::schedule_view::clock(ui, not, schedule, task) {
        tab.input.clear();
        tab.t.notice(format!("Starts {when}, in a new conversation. See Settings, Scheduled."));
    }
}

/// The microphone: a click listens, another ends it and writes what was said.
pub(super) fn mic_button(ui: &mut egui::Ui, preparing: &mut pier::attach::Preparing) {
    ui.add_space(8.0); // apart from the send button: a click beside one is not for the other
    let listening = matches!(&preparing.voice, Some(Voice::Talking(t)) if t.listening());
    let tip = if listening { "Stop, and write it" } else { "Dictate" };
    if style::icon_button(ui, icons::MIC, tip, listening).clicked() {
        match &preparing.voice {
            Some(Voice::Talking(t)) => t.finish(),
            Some(Voice::Getting(_)) => {}
            _ => preparing.voice = Some(Voice::start()),
        }
    }
}

/// The words dictated, once written, go in `input` where the caret is (at its end if it never had one). True when they
/// just did, after a pause.
pub(super) fn take_words(ui: &egui::Ui, preparing: &mut pier::attach::Preparing, input: &mut String, editor: egui::Id) -> bool {
    preparing.seen = true;
    let Some((words, paused)) = preparing.voice.as_mut().and_then(Voice::step) else { return false };
    preparing.voice = None;
    let state = egui::TextEdit::load_state(ui.ctx(), editor);
    let all = input.chars().count();
    let caret = state.as_ref().and_then(|s| s.cursor.char_range()).map_or(all, |r| r.primary.index.0.min(all));
    let (at, end) = put_words(input, caret, &words);
    let mut state = state.unwrap_or_default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at + end))));
    state.store(ui.ctx(), editor);
    ui.memory_mut(|m| m.request_focus(editor));
    paused
}

/// Puts `words` in `input` at the character `caret`, apart from what is around: where they start, and their length.
fn put_words(input: &mut String, caret: usize, words: &str) -> (usize, usize) {
    let at = input.char_indices().nth(caret).map_or(input.len(), |(i, _)| i);
    let apart = |c: Option<char>| if c.is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
    let put = format!("{}{words}{}", apart(input[..at].chars().next_back()), apart(input[at..].chars().next()));
    input.insert_str(at, &put);
    (caret, put.chars().count())
}

/// Where the dictation is: the download to agree to, what the microphone hears, the writing, or why it did not work.
fn voice_line(ui: &mut egui::Ui, preparing: &mut pier::attach::Preparing) {
    let Some(voice) = &preparing.voice else { return };
    let t = style::theme(ui);
    let size = pier::text::size(pier::voice::SIZE);
    let (words, wrong) = match voice {
        Voice::Ask => {
            (format!("Dictation works on this PC: nothing you say is sent. It needs a download, once: {size}, 700 MB on the disk."), false)
        }
        Voice::Getting(g) if g.share() < 1.0 => (format!("Downloading {size} · {:.0} %", g.share() * 100.0), false),
        Voice::Getting(_) => ("Unpacking, about a minute…".to_owned(), false),
        Voice::Ready => ("Ready: click the microphone, and speak".to_owned(), false),
        Voice::Talking(l) if l.listening() => (format!("Listening until you pause · {} s", l.since.elapsed().as_secs()), false),
        Voice::Talking(_) => ("Writing…".to_owned(), false),
        Voice::Failed(why) => (why.clone(), true),
    };
    let level = match voice {
        Voice::Talking(l) if l.listening() => Some(l.level()),
        _ => None,
    };
    let (ask, busy) = (matches!(voice, Voice::Ask), voice.moves() && level.is_none());
    let (mut gone, mut get) = (false, false);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let right = if ask { 28.0 + 8.0 + 90.0 } else { 28.0 };
        let (spot, _) = ui.allocate_exact_size(egui::vec2(16.0, 28.0), egui::Sense::hover());
        if busy {
            style::spinner(ui, spot, 14.0, t.dim);
        } else {
            style::paint_icon(ui, icons::MIC, spot, 16.0, if wrong { t.red } else { t.accent });
        }
        // What it hears moves: a microphone that is off is seen at once.
        if let Some(level) = level {
            let (bar, _) = ui.allocate_exact_size(egui::vec2(48.0, 28.0), egui::Sense::hover());
            let bar = egui::Rect::from_center_size(bar.center(), egui::vec2(48.0, 4.0));
            ui.painter().rect_filled(bar, 2, t.wash(0.12));
            let heard = egui::Rect::from_min_size(bar.min, egui::vec2(48.0 * level.sqrt().min(1.0), 4.0));
            ui.painter().rect_filled(heard, 2, t.accent);
        }
        let room = (ui.available_width() - right - 8.0).max(40.0);
        ui.allocate_ui(egui::vec2(room, 28.0), |ui| {
            ui.set_width(room);
            ui.add(egui::Label::new(RichText::new(words).color(if wrong { t.red } else { t.fg })).wrap());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            gone = style::icon_button(ui, icons::X, if busy || level.is_some() { "Give up" } else { "Close" }, false).clicked();
            get = ask && ui.add(style::button(ui, "Download")).clicked();
        });
    });
    if get {
        preparing.voice = Some(Voice::Getting(pier::voice::Getting::start()));
    } else if gone {
        preparing.voice = None;
    }
    ui.add_space(4.0);
}

/// The window being filmed and for how long, a button to end the film and one to give it up.
fn film_line(ui: &mut egui::Ui, preparing: &mut pier::attach::Preparing) {
    let Some(film) = preparing.filming() else { return };
    let t = style::theme(ui);
    let mut gone = false;
    // The buttons first, from the right: a long title gives way to them.
    let row = egui::vec2(ui.available_width(), 28.0);
    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        gone = style::icon_button(ui, icons::X, "Give up this film", false).clicked();
        if ui.button("Stop").clicked() {
            film.stop();
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let (spot, _) = ui.allocate_exact_size(egui::vec2(16.0, 28.0), egui::Sense::hover());
            style::paint_icon(ui, icons::FILM, spot, 16.0, t.accent);
            let line = format!("Filming · {} s · {}", film.since.elapsed().as_secs(), film.title);
            ui.add(egui::Label::new(line).truncate());
        });
    });
    if gone {
        preparing.drop_film();
    }
    ui.add_space(4.0);
}

/// The + menu: files or images (pictures go with the message, other files and folders show as chips and are named
/// to Pi as `@path` when it is sent), and what the editor understands: what to type there, if picked.
fn attach_menu(tab: &mut Tab, ui: &mut egui::Ui, new_line: &str) -> Option<&'static str> {
    let mut insert = None;
    let blank = tab.input.trim().is_empty();
    let (files, folder) = plus_menu(ui, Some(&tab.folder), new_line, &mut tab.preparing, |ui| {
        menu::separator(ui);
        if menu::Item::new("Name a file").icon(icons::FILE).keys(&["@"]).show(ui).clicked() {
            insert = Some("@");
        }
        // A command is the whole message.
        if blank && menu::Item::new("Commands").icon(icons::TERMINAL).keys(&["/"]).show(ui).clicked() {
            insert = Some("/");
        }
        if insert.is_some() {
            ui.close();
        }
    });
    tab.add_paths(files.into_iter().chain(folder).collect());
    insert
}

/// The + and its menu (files or images, a folder, a window to film into `preparing`, then `more`), its dialogs opened in
/// `dir`: the files and the folder picked. `new_line`: the keys that start a line in this editor.
pub(super) fn plus_menu(
    ui: &mut egui::Ui,
    dir: Option<&std::path::Path>,
    new_line: &str,
    preparing: &mut pier::attach::Preparing,
    more: impl FnOnce(&mut egui::Ui),
) -> (Vec<std::path::PathBuf>, Option<std::path::PathBuf>) {
    let (rect, plus) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&plus));
    let plus = style::icon_button_in(ui, rect, plus, icons::PLUS, "Add to the message", open);
    // The windows that can be filmed, in place of the menu's rows once asked for: listed once, as they were then (when).
    type Listed = (f64, std::sync::Arc<Vec<pier::film::Window>>);
    let windows = plus.id.with("windows to film");
    if !open {
        ui.data_mut(|d| d.remove::<Listed>(windows));
    }
    let now = ui.input(|i| i.time);
    let (_, picked) = menu::under(ui, plus, |ui| {
        if let Some((since, list)) = ui.data(|d| d.get_temp::<Listed>(windows)) {
            // The second click of a double click is not for the window that came under the pointer.
            if let Some(window) = window_rows(ui, &list).filter(|_| now - since > 0.4) {
                preparing.film(pier::film::Filming::start(window.clone()));
                ui.close();
            }
            return (false, false);
        }
        let files = menu::Item::new("Files or images…").icon(icons::PAPERCLIP).note("paste or drop").show(ui).clicked();
        let folder = menu::Item::new("Folder…").icon(icons::FOLDER).show(ui).clicked();
        if files || folder {
            ui.close();
        }
        if menu::Item::new("Film a window…").icon(icons::FILM).show(ui).clicked() {
            ui.data_mut(|d| d.insert_temp::<Listed>(windows, (now, std::sync::Arc::new(open_windows()))));
            ui.ctx().request_repaint();
        }
        more(ui);
        menu::separator(ui);
        menu::note(ui, &format!("{new_line} for a new line"));
        (files, folder)
    });
    let (files, folder) = picked.unwrap_or_default();
    let dialog = || {
        let d = rfd::FileDialog::new();
        match dir {
            Some(dir) => d.set_directory(dir),
            None => d,
        }
    };
    // shortcut: the dialogs block the window while open, like the folder picker.
    let files = if files { dialog().pick_files().unwrap_or_default() } else { Vec::new() };
    let folder = if folder { dialog().pick_folder() } else { None };
    (files, folder)
}

#[cfg(not(test))]
use pier::film::windows as open_windows;

/// Never the machine's own in a test or a preview.
#[cfg(test)]
fn open_windows() -> Vec<pier::film::Window> {
    ["Snake", "Untitled - Paint", "A very long page title that says everything about the site it is from - Browser"]
        .map(|title| pier::film::Window { id: 0, title: title.to_owned() })
        .into()
}

/// The windows that can be filmed: the one clicked.
fn window_rows<'a>(ui: &mut egui::Ui, windows: &'a [pier::film::Window]) -> Option<&'a pier::film::Window> {
    let mut picked = None;
    menu::heading(ui, "Film a window");
    style::scrolled(ui, egui::ScrollArea::vertical().max_height(360.0), [false, true], |ui| {
        for window in windows {
            if menu::Item::new(&pier::text::shorten(&window.title, 48)).show(ui).clicked() {
                picked = Some(window);
            }
        }
    });
    if windows.is_empty() {
        menu::note(ui, "No other window is open.");
    }
    menu::separator(ui);
    menu::note(ui, "Show the problem, then come back right away: Pi gets the last 5 seconds. The film ends after 1 minute.");
    picked
}

/// What the square at the end of the controls does now.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Slot {
    /// Nothing to send, or nowhere: it only shows its place.
    Idle,
    Send,
    Stop,
}

/// The square at the end of the controls, always there: an arrow, dim with nothing to send, on the main colour when a
/// click sends; a neutral square while Pi works, to stop it. True when clicked.
pub(super) fn slot(ui: &mut egui::Ui, now: Slot, hint: &str) -> bool {
    let t = style::theme(ui);
    let sense = if now == Slot::Idle { egui::Sense::hover() } else { egui::Sense::click() };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), sense);
    let toggle = |name: &str, on| super::motion::toggle(ui.ctx(), r.id.with(name), on, super::motion::QUICK);
    let (send, stop) = (toggle("send", now == Slot::Send), toggle("stop", now == Slot::Stop));
    let lit = style::hover_fade(ui, &r, now != Slot::Idle && r.hovered());
    let held = super::motion::pressed(ui.ctx(), r.id.with("pier_pressed"), r.is_pointer_button_down_on());
    let corners = menu::inner_radius(style::radius(ui), CARD.bottom as u8);
    let main = style::mix(style::mix(t.primary, t.accent, 0.22 * lit), t.bg, 0.18 * held);
    ui.painter().rect_filled(rect, corners, main.gamma_multiply(send));
    ui.painter().rect_filled(rect, corners, t.wash(0.12 + 0.06 * lit + 0.05 * held).gamma_multiply(stop));
    style::paint_icon(ui, icons::ARROW_UP, rect, 16.0, style::mix(t.dim, t.primary_fg, send).gamma_multiply(1.0 - stop));
    let square = egui::Rect::from_center_size(rect.center(), egui::vec2(9.0, 9.0));
    ui.painter().rect_filled(square, corners.min(2), t.fg.gamma_multiply(stop));
    style::focus_ring(ui, &r, rect);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, now != Slot::Idle, hint));
    let r = if now == Slot::Idle { r } else { r.on_hover_cursor(egui::CursorIcon::PointingHand) };
    r.tip(hint).clicked()
}

/// A thumbnail's side in the composer, in points.
const THUMB_SIDE: f32 = 64.0;

/// A file's icon and colour by kind, a folder's own.
pub(super) fn kind_look(path: &std::path::Path, folder: bool, t: &style::Theme) -> (icons::Icon, egui::Color32) {
    if folder { (icons::FOLDER, t.dim) } else { (super::files_view::file_icon(path), super::files_view::kind_color(path, t)) }
}

/// The texture of image `i`'s thumbnail, made once (kept by the tab, the image's place and its size).
fn thumb_texture(ui: &egui::Ui, img: &Image, th: &pier::attach::Thumb) -> Option<egui::TextureHandle> {
    // Named by the picture itself: one texture per picture, kept as it moves in the row, never another's.
    let id = super::transcript_view::picture_id(&img.content.data);
    if let Some(t) = ui.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let size = [th.width as usize, th.height as usize];
    if th.rgba.len() != size[0] * size[1] * 4 {
        return None;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &th.rgba);
    let texture = ui.ctx().load_texture("attach_thumb", image, egui::TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

/// An image as a square thumbnail `side` wide (cut to fill it), larger with `caption` under the pointer; a click
/// opens it whole. With `removable`, an × in its corner under the pointer takes it back. Returns (that ×, the click).
pub(super) fn thumbnail(ui: &mut egui::Ui, texture: &egui::TextureHandle, side: f32, caption: &str, removable: bool) -> (bool, bool) {
    let t = style::theme(ui);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::ZoomIn);
    let clicked = r.clicked();
    let [w, h] = texture.size().map(|v| v as f32);
    // Its middle square, so a wide screenshot fills the tile instead of a thin strip.
    let uv = if w > h {
        let k = h / w / 2.0;
        egui::Rect::from_min_max(egui::pos2(0.5 - k, 0.0), egui::pos2(0.5 + k, 1.0))
    } else {
        let k = w / h / 2.0;
        egui::Rect::from_min_max(egui::pos2(0.0, 0.5 - k), egui::pos2(1.0, 0.5 + k))
    };
    let radius = style::radius(ui).min(8);
    egui::Image::new((texture.id(), rect.size())).uv(uv).corner_radius(radius).paint_at(ui, rect);
    ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
    let hovered = r.hovered();
    if !removable {
        big_on_hover(r, texture, caption, radius);
        return (false, clicked);
    }
    // The × in the corner, on a patch of the card's colour so it reads on any picture: square, slightly rounded or
    // round, as the Corners setting draws every box.
    let x = egui::Rect::from_center_size(rect.right_top() + egui::vec2(-11.0, 11.0), egui::vec2(18.0, 18.0));
    let xr = ui.interact(x, r.id.with("remove"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let shown = super::motion::hover(ui.ctx(), r.id.with("x"), hovered || xr.hovered());
    if shown > 0.0 {
        let fill = if xr.hovered() { t.tint(t.red, 0.5) } else { t.card };
        ui.painter().rect_filled(x, style::radius(ui).min(9), fill.gamma_multiply(shown));
        style::paint_icon(ui, icons::X, x, 12.0, t.fg.gamma_multiply(shown));
    }
    if hovered && !xr.hovered() {
        big_on_hover(r, texture, caption, radius);
    } else if xr.hovered() {
        xr.clone().tip("Remove this image");
    }
    (xr.clicked(), clicked && !xr.hovered())
}

/// The picture larger, with its caption, in a hover.
fn big_on_hover(r: egui::Response, texture: &egui::TextureHandle, caption: &str, radius: u8) {
    let [tw, th] = texture.size().map(|v| v as f32);
    let scale = (240.0 / tw.max(th)).min(1.0);
    r.on_hover_ui(|ui| {
        ui.add(egui::Image::new((texture.id(), egui::vec2(tw, th) * scale)).corner_radius(radius));
        let hint = if caption.is_empty() { "Click to open".to_owned() } else { format!("{caption} · click to open") };
        ui.label(RichText::new(hint).small().weak());
    });
}

/// A file, a folder or an image Pier cannot show: its icon in its kind's colour, its name, an × when `removable`.
/// True on a click.
pub(super) fn chip(ui: &mut egui::Ui, icon: icons::Icon, color: egui::Color32, text: &str, hint: &str, removable: bool) -> bool {
    let t = style::theme(ui);
    let shown = style::middle(ui, text, &egui::TextStyle::Small.resolve(ui.style()), 240.0);
    let mut chip = egui::Button::image_and_text(style::image(icon, 14.0).tint(color), RichText::new(shown).small().color(t.fg))
        .fill(t.wash(0.06))
        .min_size(egui::vec2(0.0, 28.0));
    if removable {
        chip = chip.right_text(style::image(icons::X, 12.0).tint(t.dim));
    }
    ui.add(chip).tip(hint).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrower_box_gives_up_the_least_useful_first() {
        let at = |room| {
            let s = fitting(room, 60.0, 80.0, 60.0, 0.0);
            [s.ring, s.carets, s.level, s.words]
        };
        assert_eq!(at(1000.0), [true; 4]);
        let mut left = 4;
        for room in (0..400).rev() {
            let kept = at(room as f32).iter().filter(|k| **k).count();
            assert!(kept <= left, "nothing comes back as it narrows");
            left = kept;
        }
        assert_eq!(at(0.0), [false; 4]);
        assert_eq!(at(313.0), [false, false, false, true], "the mode's word is the last to go");
    }
}
