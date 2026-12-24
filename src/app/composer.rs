//! The message card at the bottom: send a prompt (Enter), or steer while a run is going; the model, thinking level and
//! permission mode sit in the card. Typing `/` opens a palette of Pi's commands, `@` one
//! of the project's files. Images come by pasting (Ctrl+V), dropping a file on the window, or Attach image….

use super::style::Tip;
use super::{icons, menu, style};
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

/// The editor of `tab_id`'s composer, whatever pane it is drawn in (Escape stops a run only from there or from nowhere).
pub fn editor_id(tab_id: u64) -> egui::Id {
    egui::Id::NULL.with(("composer_editor", tab_id))
}

/// `ctrl_enter`: Ctrl+Enter sends and Enter makes a new line (setting). `active`: what is pasted or dropped is for it.
pub fn show(tab: &mut Tab, ui: &mut egui::Ui, ctrl_enter: bool, active: bool) {
    if active {
        take_images(tab, ui);
    }
    let editor_id = editor_id(tab.id);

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
                    ui.weak("Saving the folder's files (checkpoint) before sending…");
                } else {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
            } else {
                ui.data_mut(|d| d.remove::<f64>(since));
            }
            let card = style::theme(ui).card;
            style::in_column(ui, |ui| run_line(tab, ui));
            style::in_column(ui, |ui| {
                style::card(ui).inner_margin(egui::Margin { left: 12, right: 8, top: 9, bottom: 6 }).show(ui, |ui| {
                    attachments(tab, ui);
                    ui.add(
                        egui::TextEdit::multiline(&mut tab.input)
                            .id(editor_id)
                            .frame(egui::Frame::NONE)
                            .background_color(card)
                            .desired_rows(1)
                            .desired_width(f32::INFINITY)
                            .hint_text(format!("Message Pi. / for commands, @ for files, {new_line} for a new line")),
                    );
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        attach_menu(tab, ui);
                        ui.scope(|ui| {
                            style::quiet(ui);
                            ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
                            if let Some(mode) = tab.mode().map(str::to_owned) {
                                // A narrow pane keeps what fits beside the send button: thinking goes first, then the model.
                                let room = ui.available_width();
                                if room >= 250.0 {
                                    super::status_bar::mode_menu(tab, ui, &mode);
                                }
                                if room >= 380.0 {
                                    super::status_bar::model_menu(tab, ui);
                                }
                                if room >= 560.0 {
                                    super::status_bar::thinking_menu(tab, ui);
                                }
                            } else if tab.t.state() != State::Crashed {
                                // Pi starting: nothing is sent before Pier's approval extension reports in.
                                let t = style::theme(ui);
                                ui.add_space(8.0);
                                style::spinning(ui, 12.0, t.dim);
                                ui.label(RichText::new("Starting Pi…").color(t.dim))
                                    .tip("Messages wait until Pier's approval extension is up, so nothing runs unsupervised.");
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            // Fail closed: no prompt reaches Pi before Pier's approval extension has reported in.
                            let alive = tab.t.state() != State::Crashed && tab.t.supervised();
                            let running = tab.t.state().is_running();
                            let hint = if running {
                                format!("Steer: Pi reads it after the current tool calls ({send_key})")
                            } else {
                                format!("Send ({send_key})")
                            };
                            // While Pi works and nothing is typed, the send button stops the run.
                            let empty = tab.input.trim().is_empty() && tab.images.is_empty() && tab.attached.is_empty();
                            let send = if running && empty {
                                if stop_button(ui) {
                                    tab.stop();
                                }
                                false
                            } else {
                                send_button(ui, alive, &hint)
                            };
                            super::status_bar::context_ring(tab, ui);
                            let after = running
                                && !empty
                                && ui
                                    .add_enabled(
                                        alive,
                                        egui::Button::new(RichText::new("Queue for after").small()).frame_when_inactive(false),
                                    )
                                    .tip("Pi reads it once it is done with everything else")
                                    .clicked();
                            if (send || enter) && alive && !(running && empty) {
                                tab.submit();
                            } else if after && alive {
                                tab.queue_after();
                            }
                        });
                    });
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
                        for (label, description, p) in &lines {
                            let text = match description {
                                Some(d) => egui::Button::new(RichText::new(label)).right_text(RichText::new(d).small().weak()),
                                None => egui::Button::new(RichText::new(label)),
                            };
                            if ui.add(text.frame_when_inactive(false).truncate().min_size(egui::vec2(ui.available_width(), 28.0))).clicked()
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
        // Back to the editor, cursor at the end, ready to go on typing.
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), editor_id) {
            let end = egui::text::CCursor::new(tab.input.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(ui.ctx(), editor_id);
        }
        ui.memory_mut(|m| m.request_focus(editor_id));
    }
}

/// Above the card while Pi works: what it is doing now, how many steps so far, for how long; always in sight however
/// far the conversation is scrolled. The send button turns into Stop meanwhile (Escape too).
fn run_line(tab: &Tab, ui: &mut egui::Ui) {
    if !tab.t.state().is_running() {
        return;
    }
    let entries = tab.t.entries();
    let secs = tab.t.run_started().map_or(0, |t| t.elapsed().as_secs());
    let t = style::theme(ui);
    egui::Frame::new().outer_margin(egui::Margin { left: 12, right: 0, top: 0, bottom: 6 }).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if tab.t.state() == State::Blocked {
                // Waiting for you, as everywhere (the tab, the rail): a still yellow dot. A spinner would repaint the
                // window at the screen's rate for as long as the approval waits.
                let (dot, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.5, t.yellow);
            } else {
                style::spinning(ui, 12.0, t.accent);
            }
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

/// Images pasted or dropped while the New conversation page shows, ready at once for its first message; why one
/// could not be read.
pub(super) fn take_images_now(ui: &egui::Ui, images: &mut Vec<Image>, others: &mut Vec<std::path::PathBuf>) -> Option<String> {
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
    let mut problem = None;
    let made = pasted
        .into_iter()
        .map(|img| {
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            Image::from_rgba(img.size[0] as u32, img.size[1] as u32, &rgba)
        })
        .collect::<Vec<_>>()
        .into_iter()
        .chain(dropped.iter().filter(|p| is_picture(p)).map(|path| Image::from_file(path)));
    others.extend(dropped.iter().filter(|p| !is_picture(p)).cloned());
    for image in made {
        match image {
            Ok(image) => images.push(image),
            Err(e) => problem = Some(e),
        }
    }
    problem
}

/// What waits to go with a first message: its pictures (opened full size on a click) and the files and folders named
/// to Pi, each removable.
pub(super) fn pending_row(ui: &mut egui::Ui, images: &mut Vec<Image>, attached: &mut Vec<pier::attach::Attached>) {
    if images.is_empty() && attached.is_empty() {
        return;
    }
    let t = style::theme(ui);
    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        for (i, img) in images.iter().enumerate() {
            let kb = img.bytes.div_ceil(1024);
            let size = if kb >= 1024 { format!("{:.1} MB", kb as f32 / 1024.0) } else { format!("{kb} KB") };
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
    });
    if let Some(i) = remove {
        images.remove(i);
    }
    ui.add_space(4.0);
}

/// The + menu: files or images (pictures go with the message, other files and folders show as chips and are named
/// to Pi as `@path` when it is sent).
fn attach_menu(tab: &mut Tab, ui: &mut egui::Ui) {
    let (files, folder) = plus_menu(ui, Some(&tab.folder));
    for path in files {
        if is_picture(&path) {
            tab.attach_later(move || Image::from_file(&path));
        } else {
            tab.attached.push(pier::attach::Attached::new(&path, &tab.folder, false));
        }
    }
    if let Some(path) = folder {
        tab.attached.push(pier::attach::Attached::new(&path, &tab.folder, true));
    }
}

/// A picture Pi can be sent (by its extension).
pub(super) fn is_picture(path: &std::path::Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["png", "jpg", "jpeg", "gif", "webp"].contains(&ext.as_str())
}

/// The + and its menu (files or images, a folder), its dialogs opened in `dir`: the files and the folder picked.
pub(super) fn plus_menu(ui: &mut egui::Ui, dir: Option<&std::path::Path>) -> (Vec<std::path::PathBuf>, Option<std::path::PathBuf>) {
    let t = style::theme(ui);
    // A square the send button's size, its tint only under the pointer: the + is the only thing in it.
    let (rect, plus) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let plus = plus.on_hover_cursor(egui::CursorIcon::PointingHand);
    plus.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Add to the message"));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&plus));
    let lit = style::hover_fade(ui, &plus, plus.hovered() || open);
    if lit > 0.0 {
        ui.painter().rect_filled(rect, style::radius(ui), t.wash(0.08 * lit));
    }
    style::paint_icon(ui, icons::PLUS, rect, 16.0, style::mix(t.dim, t.fg, lit));
    let plus = if open { plus } else { plus.tip("Add files, images or a folder") };
    let (_, picked) = menu::under(ui, plus, |ui| {
        let files = menu::Item::new("Files or images…")
            .icon(icons::PAPERCLIP)
            .detail("Pictures go with the message; other files are named for Pi to read")
            .show(ui)
            .clicked();
        let folder = menu::Item::new("Folder…").icon(icons::FOLDER).detail("Named for Pi to look through").show(ui).clicked();
        menu::note(ui, "You can also paste a screenshot (Ctrl+V) or drop files here.");
        if files || folder {
            ui.close();
        }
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

/// The square send button: the place's main button (the accent's 38% tint) with an arrow.
pub fn send_button(ui: &mut egui::Ui, enabled: bool, hint: &str) -> bool {
    let t = style::theme(ui);
    // Disabled, it takes no click and does not light up (its help still shows).
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), sense);
    let fill = if enabled { lit_fill(ui, &r) } else { t.tint(t.accent, 0.12) };
    ui.painter().rect_filled(rect, style::radius(ui), fill);
    style::paint_icon(ui, icons::ARROW_UP, rect, 16.0, if enabled { t.fg } else { t.dim });
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, hint));
    enabled && r.tip(hint).clicked()
}

/// The send and stop buttons' fill: the main button's, towards the accent under the pointer (faded), darker held.
fn lit_fill(ui: &egui::Ui, r: &egui::Response) -> egui::Color32 {
    let t = style::theme(ui);
    let lit = style::hover_fade(ui, r, r.hovered());
    let held = if r.is_pointer_button_down_on() { 0.15 } else { 0.0 };
    style::mix(style::mix(t.primary, t.tint(t.accent, 0.50), lit), t.bg, held)
}

/// The send button while Pi works with nothing typed: a square, to stop the run (Escape does it too).
fn stop_button(ui: &mut egui::Ui) -> bool {
    let t = style::theme(ui);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let fill = lit_fill(ui, &r);
    ui.painter().rect_filled(rect, style::radius(ui), fill);
    let square = egui::Rect::from_center_size(rect.center(), egui::vec2(10.0, 10.0));
    ui.painter().rect_filled(square, 2, t.fg);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Stop"));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).tip("Stop (Escape)").clicked()
}

/// What waits to go with the message, above the editor: images as thumbnails (larger under the pointer), files and
/// folders as chips with their kind's icon; each with an × to take it back.
fn attachments(tab: &mut Tab, ui: &mut egui::Ui) {
    if tab.images.is_empty() && tab.attached.is_empty() && tab.preparing_images() == 0 {
        return;
    }
    let t = style::theme(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        let mut remove_image = None;
        for (i, img) in tab.images.iter().enumerate() {
            let kb = img.bytes.div_ceil(1024);
            let size = if kb >= 1024 { format!("{:.1} MB", kb as f32 / 1024.0) } else { format!("{kb} KB") };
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
                remove_image = Some(i);
            }
        }
        if let Some(i) = remove_image {
            tab.images.remove(i);
        }
        let mut remove_file = None;
        for (i, a) in tab.attached.iter().enumerate() {
            let path = std::path::Path::new(&a.name);
            let (icon, color) = if a.folder {
                (icons::FOLDER, t.dim)
            } else {
                (super::files_view::file_icon(path), super::files_view::kind_color(path, &t))
            };
            if chip(ui, icon, color, a.short(), &format!("{}: Pi gets it as {} (click to remove)", a.name, a.mention()), true) {
                remove_file = Some(i);
            }
        }
        if let Some(i) = remove_file {
            tab.attached.remove(i);
        }
        if tab.preparing_images() > 0 {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(THUMB_SIDE, THUMB_SIDE), egui::Sense::hover());
            ui.painter().rect_filled(rect, style::radius(ui).min(8), t.wash(0.06));
            style::spinner(ui, rect, 16.0, t.dim);
        }
    });
    ui.add_space(4.0);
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
    let shown = ui.ctx().animate_bool_with_time(r.id.with("x"), hovered || xr.hovered(), 0.12);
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
    let mut chip = egui::Button::image_and_text(style::image(icon, 14.0).tint(color), RichText::new(text).small().color(t.fg))
        .fill(t.wash(0.06))
        .min_size(egui::vec2(0.0, 28.0));
    if removable {
        chip = chip.right_text(style::image(icons::X, 12.0).tint(t.dim));
    }
    ui.add(chip).tip(hint).clicked()
}
