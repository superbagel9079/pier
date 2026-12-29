//! Requests to start later (`pier::schedule`): the clock of a message box, that schedules one, their page in the settings, and the moment they start.

use super::style::{self, Tip};
use super::{icons, info, menu};
use eframe::egui::{self, RichText};
use pier::schedule::{self, Every, Task};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// How often the file is looked at: a request starts this late at most.
const LOOK: Duration = Duration::from_secs(15);

const DAYS: [(u8, &str); 7] = [(0, "Mo"), (1, "Tu"), (2, "We"), (3, "Th"), (4, "Fr"), (5, "Sa"), (6, "Su")];

type Looked = Result<(Vec<Task>, Vec<Task>), String>;

/// What is scheduled, as the file had it last.
#[derive(Default)]
pub struct Schedule {
    /// None in the tests: nothing is read nor started.
    pub file: Option<PathBuf>,
    pub tasks: Vec<Task>,
    error: Option<String>,
    /// None: to look at now.
    looked: Option<Instant>,
    /// On a thread: a request's folder may be on a drive that does not answer.
    looking: Option<Receiver<Looked>>,
}

impl Schedule {
    pub fn new() -> Self {
        Self { file: Some(schedule::path()), ..Self::default() }
    }

    /// The requests to start now.
    fn due(&mut self, ctx: &egui::Context) -> Vec<Task> {
        let Some(file) = &self.file else { return vec![] };
        let mut start = Vec::new();
        if let Some(result) = self.looking.as_ref().and_then(|l| l.try_recv().ok()) {
            self.looking = None;
            match result {
                Ok((tasks, due)) => {
                    start = due;
                    // Changed here since it was read: read again below.
                    if self.looked.is_some() {
                        (self.tasks, self.error) = (tasks, None);
                    }
                }
                Err(e) => self.error = Some(e),
            }
        }
        if self.looking.is_none() && self.looked.is_none_or(|at| at.elapsed() >= LOOK) {
            self.looked = Some(Instant::now());
            let (tx, rx) = channel();
            let (file, ctx) = (file.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(schedule::due(&file, schedule::now()));
                ctx.request_repaint();
            });
            self.looking = Some(rx);
        }
        // Nothing to come: nothing to wake up for.
        if self.tasks.iter().any(|t| t.next.is_some() && !t.paused) {
            ctx.request_repaint_after(LOOK);
        }
        start
    }

    fn change(&mut self, f: impl FnOnce(&mut Vec<Task>)) -> bool {
        let Some(file) = &self.file else { return false };
        match schedule::change(file, f) {
            Ok((tasks, ())) => (self.tasks, self.error, self.looked) = (tasks, None, None),
            Err(e) => self.error = Some(e),
        }
        self.error.is_none()
    }
}

impl super::PierApp {
    /// Starts what is due, behind the conversation being read.
    pub(super) fn start_scheduled(&mut self, ctx: &egui::Context) {
        for task in self.schedule.due(ctx) {
            let (active, panes, last_time) = (self.ws.active, self.panes.clone(), std::mem::take(&mut self.ws.last_time));
            self.start_task(task, ctx);
            (self.ws.active, self.panes, self.ws.last_time) = (active, panes, last_time);
        }
    }

    /// The conversation of a scheduled request, in front.
    pub(super) fn start_task(&mut self, task: Task, ctx: &egui::Context) {
        let mode = pier::session::transcript::MODES.iter().map(|m| m.0).find(|m| Some(*m) == task.mode.as_deref());
        let page = super::new_page::NewPage {
            folder: Some(task.folder),
            text: task.text,
            model: task.model,
            thinking: task.thinking,
            preset: task.preset,
            mode,
            ..Default::default()
        };
        self.open_page(page, ctx);
    }
}

/// What the menu is set to.
#[derive(Clone)]
struct Plan {
    time: String,
    every: Every,
    /// The day of the week picked; none: the first that comes.
    day: Option<u8>,
}

/// The clock of a message box: schedules what is written, as `task` says it but for its time. `not`: why it cannot be.
/// Returns when it starts, once done.
pub(super) fn clock(ui: &mut egui::Ui, not: Option<&str>, schedule: &mut Schedule, task: impl FnOnce() -> Task) -> Option<String> {
    let tip = not.unwrap_or("Do it later");
    let r = ui.add_enabled_ui(not.is_none(), |ui| style::icon_button(ui, icons::CLOCK, tip, false)).inner;
    let id = egui::Id::NULL.with("schedule: plan");
    let mut plan = ui.data(|d| d.get_temp::<Plan>(id)).unwrap_or(Plan { time: "09:00".into(), every: Every::Once, day: None });
    let now = schedule::now();
    let mut done = None;
    menu::under(ui, r, |ui| {
        let field = menu::field(ui, &mut plan.time, "Time, as 18:00", icons::CLOCK, 5);
        field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Time"));
        ui.add_space(4.0);
        for (every, name) in
            [(Every::Once, "Once"), (Every::Day, "Every day"), (Every::Weekday, "Monday to Friday"), (Every::Week, "Every week")]
        {
            if menu::Item::new(name).chosen(plan.every == every).show(ui).clicked() {
                plan.every = every;
            }
        }
        let next = schedule::time(&plan.time).map(|at| schedule::first(at, plan.every, plan.day, now));
        if let (Some(next), Every::Once | Every::Week) = (next, plan.every) {
            ui.add_space(4.0);
            menu::want_width(ui, style::segmented_width(ui, &DAYS));
            let mut day = schedule::weekday(next);
            style::segmented(ui, &mut day, &DAYS);
            if day != schedule::weekday(next) {
                plan.day = Some(day);
            }
        }
        menu::separator(ui);
        match next {
            Some(next) => menu::note(ui, &format!("Starts {}, if Pier is open.", schedule::said(next, now))),
            None => menu::note(ui, "Write the time as 18:00."),
        }
        if let Some(e) = &schedule.error {
            menu::error(ui, e);
        }
        ui.add_space(6.0);
        let button = |ui: &mut egui::Ui| {
            ui.add_space(8.0);
            ui.add_enabled(next.is_some(), style::primary(ui, "Schedule")).clicked()
        };
        let go = ui.horizontal(button).inner;
        ui.add_space(4.0);
        if let (true, Some(next)) = (go, next) {
            let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
            let task = Task { id, every: plan.every, next: Some(next), ..task() };
            if schedule.change(|tasks| tasks.push(task)) {
                done = Some(schedule::said(next, now));
                ui.close();
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, plan));
    done
}

/// What is to come, in a few words: "tomorrow at 09:00". None when nothing is.
pub(super) fn coming(schedule: &Schedule) -> Option<(usize, String)> {
    let next = |t: &Task| t.next.filter(|_| !t.paused);
    let first = schedule.tasks.iter().filter_map(next).min()?;
    Some((schedule.tasks.iter().filter_map(next).count(), schedule::said(first, schedule::now())))
}

/// The settings' page. Returns a request to start now.
pub(super) fn show(ui: &mut egui::Ui, schedule: &mut Schedule) -> Option<Task> {
    let t = style::theme(ui);
    if let Some(e) = &schedule.error {
        style::notice(ui, t.red, e, |_| ());
        ui.add_space(12.0);
    }
    if schedule.tasks.is_empty() {
        let words = "Nothing scheduled. Write a request in a message box, then click the clock beside the microphone.";
        ui.label(RichText::new(words).small().weak());
        return None;
    }
    let now = schedule::now();
    let (mut run, mut pause, mut delete) = (None, None, None);
    for task in &schedule.tasks {
        let at = |m: i64| format!("{:02}:{:02}", m.rem_euclid(1440) / 60, m.rem_euclid(1440) % 60);
        let when = match (task.next, task.every) {
            (None, _) => "Once".to_owned(),
            (Some(n), Every::Once) => format!("Once, {}", schedule::said(n, now)),
            (Some(n), Every::Day) => format!("Every day at {}", at(n)),
            (Some(n), Every::Weekday) => format!("Monday to Friday at {}", at(n)),
            (Some(n), Every::Week) => format!("Every {} at {}", schedule::DAYS[usize::from(schedule::weekday(n))], at(n)),
        };
        let mut detail = format!("{} · {when}", super::folder_name(&task.folder));
        if task.paused {
            detail.push_str(" · paused");
        } else if let (Some(n), true) = (task.next, task.every != Every::Once) {
            detail.push_str(&format!(" · next {}", schedule::said(n, now)));
        }
        let missed = task.last.as_ref().and_then(|(m, why)| Some(format!("Not started {}: {}", schedule::said(*m, now), why.as_ref()?)));
        ui.push_id(task.id, |ui| {
            ui.add_space(6.0);
            info::head(
                ui,
                |ui| ui.add(egui::Label::new(pier::text::shorten(&task.text, 200)).truncate()).tip(&task.text),
                |ui| {
                    if style::icon_button(ui, icons::TRASH, "Delete", false).clicked() {
                        delete = Some(task.id);
                    }
                    if task.next.is_some() {
                        let (icon, name) = if task.paused { (icons::PLAY, "Go on") } else { (icons::PAUSE, "Pause") };
                        if style::icon_button(ui, icon, name, false).clicked() {
                            pause = Some(task.id);
                        }
                    }
                    if ui.add(style::button(ui, "Run now")).tip("Starts it once more, now").clicked() {
                        run = Some(task.clone());
                    }
                },
            );
            ui.add(egui::Label::new(RichText::new(detail).small().color(t.dim)).truncate());
            if let Some(missed) = missed {
                ui.add(egui::Label::new(RichText::new(missed).small().color(t.yellow)).wrap());
            }
            ui.add_space(6.0);
            style::hairline(ui);
        });
    }
    ui.add_space(12.0);
    let words = "Pier starts them while it is open, up to an hour late. Each is paid as if you had sent it, and what needs your approval waits for you.";
    ui.add(egui::Label::new(RichText::new(words).small().weak()).wrap());
    if let Some(id) = delete {
        schedule.change(|tasks| tasks.retain(|t| t.id != id));
    }
    if let Some(id) = pause {
        schedule.change(|tasks| {
            if let Some(t) = tasks.iter_mut().find(|t| t.id == id) {
                if t.paused { t.resume(now) } else { t.paused = true }
            }
        });
    }
    // One that was missed has now had its turn.
    if let Some(task) = run.as_ref().filter(|t| t.next.is_none()) {
        schedule.change(|tasks| tasks.retain(|t| t.id != task.id));
    }
    run
}

/// A few requests (tests and previews): to come, every week, paused, missed.
#[cfg(test)]
pub(super) fn samples() -> Vec<Task> {
    let now = schedule::now();
    let task = |id, text: &str, every, at| Task {
        id,
        text: text.into(),
        folder: "C:/work/blog".into(),
        model: None,
        thinking: None,
        preset: None,
        mode: None,
        every,
        next: Some(schedule::first(at, every, Some(0), now)),
        paused: false,
        last: None,
    };
    let missed = Some((now - 1440, Some("Pier was closed or the PC was off".to_owned())));
    vec![
        task(1, "Look for new versions of the packages, and say which are worth it", Every::Day, 540),
        task(2, "Sum up what changed this week in a few lines", Every::Week, 1080),
        Task { paused: true, ..task(3, "Run the slow tests and say what fails", Every::Weekday, 1290) },
        Task { next: None, last: missed, ..task(4, "Write the release notes", Every::Once, 0) },
    ]
}
