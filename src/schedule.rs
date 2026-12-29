//! Requests to start later, once or again and again, in `%APPDATA%\pier\schedule.json`. Pier starts them while it is open.
//! Each is claimed in the file before it starts: two Pier windows never both pay for it.

use crate::document::sheet::{civil, serial};
use crate::presets::Preset;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const DAY: i64 = 1440;
/// The day 1970 starts at, counted as Excel does (`civil`).
const EPOCH: i64 = 25569;
/// A request this late (in minutes) still starts: the PC slept a moment. Later, it is left out and said.
const LATE: i64 = 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Every {
    #[default]
    Once,
    Day,
    /// Monday to Friday.
    Weekday,
    Week,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: u64,
    pub text: String,
    pub folder: PathBuf,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thinking: Option<String>,
    #[serde(default)]
    pub preset: Option<Preset>,
    /// A key of `MODES`; `None`: the first.
    #[serde(default)]
    pub mode: Option<String>,
    pub every: Every,
    /// When it starts next, in minutes of the clock on the wall since 1970: 9:00 stays 9:00 when summer time comes.
    /// `None`: it was to start once, and could not.
    pub next: Option<i64>,
    #[serde(default)]
    pub paused: bool,
    /// The last time it was due, and why it did not start then, if so.
    #[serde(default)]
    pub last: Option<(i64, Option<String>)>,
}

pub fn path() -> PathBuf {
    crate::files::data_dir().join("schedule.json")
}

/// The local time, in the minutes `Task::next` counts.
pub fn now() -> i64 {
    let part = |s: &str, sep, n| s.split(sep).nth(n).and_then(|p: &str| p.parse::<i64>().ok()).unwrap_or(0);
    let (day, time) = (crate::diag::today(), crate::diag::clock());
    let days = serial(part(&day, '-', 0), part(&day, '-', 1) as u32, part(&day, '-', 2) as u32).unwrap_or(EPOCH);
    (days - EPOCH) * DAY + part(&time, ':', 0) * 60 + part(&time, ':', 1)
}

pub const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// The day of the week of a minute, from Monday (0).
pub fn weekday(minute: i64) -> u8 {
    (minute.div_euclid(DAY) + 3).rem_euclid(7) as u8 // 1970 began on a Thursday
}

/// "18:00", "18h30" or "9" as minutes of the day.
pub fn time(text: &str) -> Option<i64> {
    let text = text.trim().to_lowercase();
    let (hour, minute) = text.split_once([':', 'h']).unwrap_or((&text, ""));
    let number = |s: &str| if s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()) { s.parse::<i64>().ok() } else { None };
    let minute = if minute.is_empty() { 0 } else { number(minute)? };
    number(hour).filter(|h| *h < 24 && minute < 60).map(|h| h * 60 + minute)
}

/// The first time after `after` it is `at` (minutes of the day) on a day that suits; `day`: the day of the week, for once and
/// every week.
pub fn first(at: i64, every: Every, day: Option<u8>, after: i64) -> i64 {
    let suits = |t: i64| match every {
        Every::Day => true,
        Every::Weekday => weekday(t) < 5,
        Every::Once | Every::Week => day.is_none_or(|d| d == weekday(t)),
    };
    let today = after.div_euclid(DAY) * DAY + at;
    (0..=7).map(|n| today + n * DAY).find(|t| *t > after && suits(*t)).unwrap_or(today + 7 * DAY)
}

/// "today at 18:00", "tomorrow at 09:00", "Friday at 09:00".
pub fn said(minute: i64, now: i64) -> String {
    let name = DAYS[usize::from(weekday(minute))];
    let day = match minute.div_euclid(DAY) - now.div_euclid(DAY) {
        0 => "today".to_owned(),
        1 => "tomorrow".to_owned(),
        -1 => "yesterday".to_owned(),
        2..=7 => name.to_owned(),
        _ => {
            let (y, m, d) = civil(minute.div_euclid(DAY) + EPOCH);
            format!("{y}-{m:02}-{d:02}")
        }
    };
    format!("{day} at {:02}:{:02}", minute.rem_euclid(DAY) / 60, minute.rem_euclid(DAY) % 60)
}

impl Task {
    fn is_due(&self, now: i64) -> bool {
        !self.paused && self.next.is_some_and(|n| n <= now)
    }

    /// On to its next time after `now`; none for one that was to start once.
    fn move_on(&mut self, now: i64) {
        self.next = self.next.filter(|_| self.every != Every::Once).map(|n| first(n.rem_euclid(DAY), self.every, Some(weekday(n)), now));
    }

    /// Goes on after a pause: what was due meanwhile does not start all at once.
    pub fn resume(&mut self, now: i64) {
        self.paused = false;
        if let Some(due) = self.next.filter(|n| *n <= now) {
            self.last = Some((due, Some("it was paused".into())));
            self.move_on(now);
        }
    }
}

/// No file yet: nothing scheduled.
pub fn load(path: &Path) -> Result<Vec<Task>, String> {
    match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
        Ok(b) => {
            serde_json::from_slice(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).map_err(|e| format!("{} is invalid: {e}", path.display()))
        }
    }
}

/// Changes the list as the file has it now, no other Pier window writing meanwhile. A broken file is left as it is.
pub fn change<R>(path: &Path, f: impl FnOnce(&mut Vec<Task>) -> R) -> Result<(Vec<Task>, R), String> {
    let why = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(why)?;
    }
    let lock = std::fs::File::create(path.with_extension("lock")).map_err(why)?;
    lock.lock().map_err(why)?; // let go when it closes
    let mut tasks = load(path)?;
    let r = f(&mut tasks);
    let bytes = serde_json::to_vec_pretty(&tasks).map_err(|e| e.to_string())?;
    crate::files::write_atomic(path, &bytes).map_err(why)?;
    Ok((tasks, r))
}

/// The list, and the requests to start now: they are this caller's alone, and already moved on to their next time.
pub fn due(path: &Path, now: i64) -> Result<(Vec<Task>, Vec<Task>), String> {
    let tasks = load(path)?;
    if !tasks.iter().any(|t| t.is_due(now)) {
        return Ok((tasks, vec![]));
    }
    change(path, |tasks| {
        let mut start = Vec::new();
        tasks.retain_mut(|t| {
            let Some(due) = t.next.filter(|_| t.is_due(now)) else { return true };
            let why = if now - due > LATE {
                Some("Pier was closed or the PC was off".to_owned())
            } else if !t.folder.is_dir() {
                Some("its folder is not there".to_owned())
            } else {
                None
            };
            let starts = why.is_none();
            t.last = Some((due, why));
            t.move_on(now);
            if starts {
                start.push(t.clone());
            }
            // One that was to start once has: its conversation is what is left of it.
            !(starts && t.every == Every::Once)
        });
        start
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-29, a Tuesday, at `h`:`m`.
    fn tuesday(h: i64, m: i64) -> i64 {
        (serial(2026, 12, 29).unwrap() - EPOCH) * DAY + h * 60 + m
    }

    #[test]
    fn a_time_is_read_and_its_next_day_found() {
        assert_eq!(["18:00", "18h30", " 9 ", "9H", "0:05"].map(time), [Some(1080), Some(1110), Some(540), Some(540), Some(5)]);
        assert_eq!(["", "24:00", "9:60", "9:", "+9", "soon", "9:5:1"].map(time), [None, None, None, Some(540), None, None, None]);
        let now = tuesday(10, 0);
        assert_eq!(weekday(now), 1);
        assert_eq!(first(1080, Every::Once, None, now), tuesday(18, 0));
        assert_eq!(first(600, Every::Day, None, now), tuesday(10, 0) + DAY, "not again in the same minute");
        assert_eq!(first(540, Every::Week, Some(1), now), tuesday(9, 0) + 7 * DAY);
        let friday = tuesday(9, 0) + 3 * DAY;
        assert_eq!(first(540, Every::Weekday, None, friday), friday + 3 * DAY, "over the week-end");
        assert_eq!(said(friday, now), "Friday at 09:00");
        assert_eq!(said(friday + 7 * DAY, now), "2027-01-08 at 09:00");
        assert!(now_is_sound());
    }

    fn now_is_sound() -> bool {
        let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 / 60;
        (now() - utc).abs() <= 15 * 60
    }

    #[test]
    fn each_request_starts_once_and_a_late_one_does_not() {
        let dir = std::env::temp_dir().join(format!("pier-schedule-{}", std::process::id()));
        let file = dir.join("schedule.json");
        let task = |id, every, next| Task {
            id,
            text: "Look".into(),
            folder: std::env::temp_dir(),
            model: None,
            thinking: None,
            preset: None,
            mode: None,
            every,
            next: Some(next),
            paused: false,
            last: None,
        };
        let now = tuesday(10, 0);
        let mut paused = task(5, Every::Day, now - 1);
        paused.paused = true;
        let nowhere = Task { folder: dir.join("gone"), ..task(6, Every::Day, now) };
        let all = [
            task(1, Every::Once, now),
            task(2, Every::Day, now - 30),
            task(3, Every::Once, now - 61),
            task(4, Every::Day, now - 3 * DAY),
            paused,
            nowhere,
            task(7, Every::Day, now + 1),
        ];
        change(&file, |t| t.extend(all)).unwrap();
        // Two windows at the same moment: each request goes to one of them.
        let both: Vec<_> = (0..2).map(|_| file.clone()).map(|f| std::thread::spawn(move || due(&f, now).unwrap().1)).collect();
        let mut started: Vec<u64> = both.into_iter().flat_map(|t| t.join().unwrap()).map(|t| t.id).collect();
        started.sort_unstable();
        assert_eq!(started, [1, 2]);

        let mut left = load(&file).unwrap();
        assert_eq!(left.iter().map(|t| t.id).collect::<Vec<_>>(), [2, 3, 4, 5, 6, 7], "what started once is done");
        assert_eq!((left[0].next, left[0].last.clone()), (Some(now - 30 + DAY), Some((now - 30, None))));
        assert!(left[1].next.is_none() && left[1].last.as_ref().unwrap().1.is_some(), "missed, and said");
        assert_eq!(left[2].next, Some(now + DAY), "not three times");
        assert!(left[4].last.as_ref().unwrap().1.is_some());
        left[3].resume(now);
        assert_eq!(left[3].next, Some(now - 1 + DAY), "not at once after a pause");

        std::fs::write(&file, "{ mine").unwrap();
        assert!(change(&file, |t| t.clear()).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ mine", "a broken file is not written over");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
