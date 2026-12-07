//! The Settings page, in the middle column: one row per setting (what it does on the left, the control on the right).
//! Every change is saved at once.

use super::{PierApp, open_in_editor, style};
use eframe::egui::{self, RichText};
use pier::settings::{self, AUTO_DENY, Corners, RESTORE_DAYS, Renderer, TEXT_SIZES, Theme};

const WIDTH: f32 = 680.0;

impl PierApp {
    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let before = self.settings.clone();
        let mut close = false;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let pad = ((ui.available_width() - WIDTH) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width().min(WIDTH));
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Settings").size(24.0).family(style::bold()));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                close = ui.button("Back").on_hover_text("Escape").clicked();
                            });
                        });
                        if let Some(e) = &self.settings_error {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        self.rows(ui);
                        ui.add_space(24.0);
                    });
                });
            });
        });
        close |= ui.input(|i| i.key_pressed(egui::Key::Escape));
        if close {
            self.settings_open = false;
        }
        if self.settings != before {
            self.settings_error = settings::save(&settings::path(), &self.settings).err();
            self.settings.publish();
            style::apply_settings(ui.ctx(), &self.settings);
            self.background_set = false; // the window's own background follows the theme
        }
    }

    fn rows(&mut self, ui: &mut egui::Ui) {
        let s = &mut self.settings;
        section(ui, "General", |ui| {
            row(ui, "Theme", "Follow Windows, or always dark or light.", |ui| {
                choice(ui, &mut s.theme, &[(Theme::System, "System"), (Theme::Dark, "Dark"), (Theme::Light, "Light")]);
            });
            line(ui);
            row(ui, "Text size", "Everything in the window, menus included.", |ui| {
                let sizes: Vec<(u16, String)> = TEXT_SIZES.iter().map(|&p| (p, format!("{p}%"))).collect();
                let sizes: Vec<(u16, &str)> = sizes.iter().map(|(p, l)| (*p, l.as_str())).collect();
                choice(ui, &mut s.text_size, &sizes);
            });
            line(ui);
            row(ui, "Corners", "Buttons, menus, fields.", |ui| {
                choice(ui, &mut s.corners, &[(Corners::Square, "Square"), (Corners::Slight, "Slight"), (Corners::Round, "Round")]);
            });
        });
        section(ui, "Conversations", |ui| {
            switch(
                ui,
                "Fold finished runs",
                "A finished run's steps fold into one line: \"Read 2 files, ran 1 command\".",
                &mut s.fold_runs,
            );
            line(ui);
            row(ui, "Send with", "The other key makes a new line.", |ui| {
                choice(ui, &mut s.send_with_ctrl_enter, &[(false, "Enter"), (true, "Ctrl+Enter")]);
            });
        });
        section(ui, "Notifications", |ui| {
            switch(ui, "Flash the taskbar when Pi finishes", "Unless you are looking at that conversation.", &mut s.flash_when_done);
            line(ui);
            switch(ui, "Flash the taskbar when an approval waits", "A tool call waits for Allow or Deny.", &mut s.flash_when_approval);
            line(ui);
            switch(ui, "Keep the PC awake while Pi works", "Windows does not go to sleep in the middle of a run.", &mut s.keep_awake);
        });
        section(ui, "Approvals and files", |ui| {
            row(ui, "Deny unanswered approvals after", "For conversations started from now on. Never: Pi waits for you.", |ui| {
                let labels: Vec<(u64, String)> = AUTO_DENY.iter().map(|&s| (s, delay(s))).collect();
                let labels: Vec<(u64, &str)> = labels.iter().map(|(s, l)| (*s, l.as_str())).collect();
                choice(ui, &mut s.auto_deny_secs, &labels);
            });
            line(ui);
            row(ui, "Keep restore points for", "Older ones are deleted when Pier starts.", |ui| {
                let labels: Vec<(u64, String)> = RESTORE_DAYS.iter().map(|&d| (d, format!("{d} days"))).collect();
                let labels: Vec<(u64, &str)> = labels.iter().map(|(d, l)| (*d, l.as_str())).collect();
                choice(ui, &mut s.restore_points_days, &labels);
            });
            line(ui);
            row(ui, "Allowed commands", "Commands that run without asking (except in Plan).", |ui| {
                if ui.button("Edit…").clicked()
                    && let Err(e) =
                        pier::allowlist::ensure_file(&pier::allowlist::path()).and_then(|p| open_in_editor(&p).map_err(|e| e.to_string()))
                {
                    self.settings_error = Some(format!("Cannot open the allowlist: {e}"));
                }
            });
            line(ui);
            row(ui, "Presets", "A name plus Pi options, offered in the Presets menu.", |ui| {
                if ui.button("Edit…").clicked()
                    && let Err(e) = pier::presets::ensure_file().and_then(|p| open_in_editor(&p))
                {
                    self.settings_error = Some(format!("Cannot open presets.json: {e}"));
                }
            });
        });
        section(ui, "Advanced", |ui| {
            row(ui, "Renderer", "Applies at the next start. OpenGL uses less memory but froze one PC on resize.", |ui| {
                choice(ui, &mut s.renderer, &[(Renderer::Wgpu, "DirectX 12"), (Renderer::OpenGl, "OpenGL")]);
            });
        });
    }
}

fn delay(secs: u64) -> String {
    match secs {
        0 => "Never".into(),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

/// A titled group of rows on a faint card.
fn section(ui: &mut egui::Ui, title: &str, rows: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(20.0);
    ui.label(RichText::new(title).small().weak());
    ui.add_space(2.0);
    egui::Frame::new().fill(ui.visuals().faint_bg_color).corner_radius(10).inner_margin(egui::Margin::symmetric(14, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        rows(ui);
    });
}

fn line(ui: &mut egui::Ui) {
    ui.separator();
}

/// What the setting is (title and one line of help) on the left, its control on the right.
fn row(ui: &mut egui::Ui, title: &str, help: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.label(title);
            ui.label(RichText::new(help).small().weak());
            ui.add_space(4.0);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

/// A setting that is on or off: a checkbox named after the row, so screen readers say what it is.
fn switch(ui: &mut egui::Ui, title: &str, help: &str, value: &mut bool) {
    row(ui, title, help, |ui| {
        let on = *value;
        // The box takes the buttons' tint: the neutral one disappears on the card.
        let w = &mut ui.visuals_mut().widgets;
        (w.inactive.bg_fill, w.hovered.bg_fill) = (w.inactive.weak_bg_fill, w.hovered.weak_bg_fill);
        ui.add(egui::Checkbox::without_text(value)).widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, title));
    });
}

/// A few mutually exclusive values side by side; drawn right to left, so the list is reversed to read in order.
fn choice<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    for (v, label) in options.iter().rev() {
        if ui.selectable_label(*value == *v, *label).clicked() {
            *value = *v;
        }
    }
}
