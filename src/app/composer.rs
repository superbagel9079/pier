//! The message card at the bottom: send a prompt (Enter), or steer while a run is going; the model, thinking level and
//! permission mode sit in the card. Typing `/` opens a palette of Pi's commands, `@` one
//! of the project's files. Images come by pasting (Ctrl+V), dropping a file on the window, or Attach image….

use eframe::egui::{self, RichText};
use pier::attach::Image;
use pier::complete::{self, SHOWN_MAX};
use pier::session::state::State;
use pier::workspace::Tab;

/// What a palette line puts in the editor.
#[derive(Clone)]
enum Pick {
    Command(String),
    File(String),
}

/// `ctrl_enter`: Ctrl+Enter sends and Enter makes a new line (setting).
pub fn show(tab: &mut Tab, ui: &mut egui::Ui, ctrl_enter: bool) {
    take_images(tab, ui);
    let editor_id = ui.make_persistent_id(("composer_editor", tab.id));

    // One palette at a time: commands while the editor starts with `/`, files while it ends with `@partial`.
    let commands = complete::commands(tab.t.commands(), &tab.input);
    let (header, lines): (String, Vec<(String, Option<String>, Pick)>) = if !commands.is_empty() {
        let total = commands.len();
        let lines: Vec<_> = commands
            .iter()
            .take(SHOWN_MAX)
            .map(|c| (format!("/{}", c.name), c.description.clone(), Pick::Command(c.name.clone())))
            .collect();
        let header = if total > lines.len() {
            format!("Pi commands: {} of {total}, type to filter (Tab takes the first)", lines.len())
        } else {
            "Pi commands (Tab takes the first)".to_owned()
        };
        (header, lines)
    } else if let Some((files, total)) = tab.file_suggestions(SHOWN_MAX) {
        let header = match total {
            0 => "No matching file (ignored files are not listed)".to_owned(),
            t if t > files.len() => format!("Files: {} of {t}, type to filter (Tab takes the first)", files.len()),
            _ => "Files (Tab takes the first)".to_owned(),
        };
        (header, files.into_iter().map(|f| (f.clone(), None, Pick::File(f))).collect())
    } else {
        (String::new(), vec![])
    };

    let mut pick: Option<Pick> = None;
    // Tab completes the first suggestion; taken before the editor would use the key to move focus.
    if let Some((_, _, first)) = lines.first()
        && ui.memory(|m| m.has_focus(editor_id))
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
    {
        pick = Some(first.clone());
    }

    // Enter sends and Shift+Enter starts a new line, or Ctrl+Enter sends (setting): taken before the editor would insert the line break.
    let send_keys = if ctrl_enter { egui::Modifiers::COMMAND } else { egui::Modifiers::NONE };
    let enter = ui.memory(|m| m.has_focus(editor_id)) && ui.input_mut(|i| i.consume_key(send_keys, egui::Key::Enter));
    let (send_key, new_line) = if ctrl_enter { ("Ctrl+Enter", "Enter") } else { ("Enter", "Shift+Enter") };

    egui::Panel::bottom("input").frame(egui::Frame::new().fill(ui.visuals().panel_fill).inner_margin(12)).show(ui, |ui| {
        if tab.saving() {
            ui.weak("Saving the folder's files (checkpoint) before sending…");
        }
        let card = super::style::Theme::of(ui.visuals().dark_mode).card;
        let pad = ((ui.available_width() - super::transcript_view::COLUMN) / 2.0).max(0.0) as i8;
        super::style::card(ui)
            .outer_margin(egui::Margin { left: pad, right: pad, ..Default::default() })
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                attachments(tab, ui);
                ui.add(
                    egui::TextEdit::multiline(&mut tab.input)
                        .id(editor_id)
                        .frame(egui::Frame::NONE)
                        .background_color(card)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text(format!("Message Pi. / for commands, @ for files, {new_line} for a new line")),
                );
                ui.horizontal(|ui| {
                    attach_button(tab, ui);
                    if let Some(mode) = tab.mode().map(str::to_owned) {
                        super::status_bar::mode_menu(tab, ui, &mode);
                    }
                    super::status_bar::model_menu(tab, ui);
                    super::status_bar::thinking_menu(tab, ui);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Fail closed: no prompt reaches Pi before Pier's approval extension has reported in.
                        let alive = tab.t.state() != State::Crashed && tab.t.supervised();
                        let running = tab.t.state().is_running();
                        let label = if running { "Steer" } else { "Send" };
                        let hint =
                            if running { format!("Pi reads it after the current tool calls ({send_key})") } else { send_key.to_owned() };
                        let send = ui.add_enabled(alive, super::style::primary(ui, label)).on_hover_text(hint).clicked();
                        let after = running
                            && ui
                                .add_enabled(alive, egui::Button::new("Queue for after"))
                                .on_hover_text("Pi reads it once it is done with everything else")
                                .clicked();
                        if (send || enter) && alive {
                            tab.submit();
                        } else if after && alive {
                            tab.queue_after();
                        }
                    });
                });
            });
    });
    // Drawn after the editor panel, so it sits just above it.
    if !header.is_empty() {
        egui::Panel::bottom("palette").show(ui, |ui| {
            ui.weak(&header);
            for (label, description, p) in &lines {
                ui.horizontal(|ui| {
                    if ui.button(label).clicked() {
                        pick = Some(p.clone());
                    }
                    if let Some(d) = description {
                        ui.weak(d);
                    }
                });
            }
        });
    }

    if let Some(p) = pick {
        match p {
            Pick::Command(name) => tab.input = format!("/{name} "),
            Pick::File(path) => tab.mention(&path),
        }
        // Back to the editor, cursor at the end, ready to go on typing.
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id) {
            let end = egui::text::CCursor::new(tab.input.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), editor_id);
        }
        ui.memory_mut(|m| m.request_focus(editor_id));
    }
}

/// Images pasted (Ctrl+V of a screenshot) or files dropped on the window go to the active tab's next message.
fn take_images(tab: &mut Tab, ui: &egui::Ui) {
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
    for img in pasted {
        tab.attach_later(move || {
            // egui keeps premultiplied colors; PNG wants them straight.
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            Image::from_rgba(img.size[0] as u32, img.size[1] as u32, &rgba)
        });
    }
    for path in dropped {
        tab.attach_later(move || Image::from_file(&path));
    }
    if tab.preparing_images() > 0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50)); // to show it once ready
    }
}

/// The images waiting to be sent, each removable, and a button to add one from a file.
/// Picks images to send with the next message.
fn attach_button(tab: &mut Tab, ui: &mut egui::Ui) {
    if ui.button("Attach…").on_hover_text("Images to send with the message").clicked() {
        // shortcut: blocks the window while open, like the folder picker.
        let picked = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"]).pick_files();
        for path in picked.unwrap_or_default() {
            tab.attach_later(move || Image::from_file(&path));
        }
    }
}

/// The images waiting to be sent, each with a way to take it back.
fn attachments(tab: &mut Tab, ui: &mut egui::Ui) {
    if tab.images.is_empty() && tab.preparing_images() == 0 {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        let mut remove = None;
        for (i, img) in tab.images.iter().enumerate() {
            let kb = img.bytes.div_ceil(1024);
            ui.label(RichText::new(format!("{}  {kb} KB", img.name)).weak());
            if ui.small_button("×").on_hover_text("Remove this image").clicked() {
                remove = Some(i);
            }
            ui.separator();
        }
        if let Some(i) = remove {
            tab.images.remove(i);
        }
        if tab.preparing_images() > 0 {
            ui.weak("Preparing image…");
        }
    });
}
