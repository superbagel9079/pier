//! What Pi's conversations cost, by day, project, model and conversation: read from the files Pi keeps them in, so the
//! past counts too and no model is asked. The reviews of changes are in no conversation: Pier writes down what they cost.

use crate::document::sheet::{civil, date, serial};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// How far back, and how the bars cut it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Period {
    Week,
    Month,
    Year,
}

/// An amount in dollars and the tokens it paid.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Sum {
    pub cost: f64,
    pub tokens: u64,
}

impl Sum {
    pub(crate) fn add(&mut self, other: Sum) {
        self.cost += other.cost;
        self.tokens += other.tokens;
    }
}

/// A conversation, and what it cost in the period.
#[derive(Clone, PartialEq, Debug)]
pub struct Conversation {
    pub file: PathBuf,
    pub folder: PathBuf,
    pub title: String,
}

/// What a period cost. Each list has the dearest first.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Report {
    pub total: Sum,
    /// A bar a day, or a month for a year: "Tue 29 Dec", "December 2026".
    pub bars: Vec<(String, Sum)>,
    pub projects: Vec<(PathBuf, Sum)>,
    /// As `provider/model`.
    pub models: Vec<(String, Sum)>,
    pub conversations: Vec<(Conversation, Sum)>,
}

/// One thing paid: an answer, a summary, or an agent's work.
struct Paid {
    /// The same in a fork's file, which holds a copy of what came before it.
    id: u64,
    day: i64,
    model: String,
    sum: Sum,
}

struct Session {
    /// As Pi writes it: "2026-12-29T11:46:19.000Z".
    started: String,
    project: PathBuf,
    is: Conversation,
    paid: Vec<Paid>,
}

/// The files read, until they change.
type Cache = HashMap<PathBuf, (SystemTime, u64, Arc<Session>)>;
static READ: Mutex<Option<Cache>> = Mutex::new(None);

/// A line of `reviews.jsonl`: a review of the changes in `folder`, on `day` ("2026-12-29").
#[derive(serde::Serialize, serde::Deserialize)]
struct Reviewed {
    day: String,
    folder: PathBuf,
    model: String,
    cost: f64,
    tokens: u64,
}

fn append(file: &Path, line: &str) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
    // In one write: another Pier or Pi may add a line at the same moment.
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(format!("{line}\n").as_bytes())
}

/// Writes down what a review cost, for the page and for the limit of the day. `dir`: Pier's folder.
pub(crate) fn reviewed(dir: &Path, folder: &Path, model: &str, sum: Sum) -> std::io::Result<()> {
    let day = crate::diag::today();
    append(&dir.join("spent").join(&day), &sum.cost.to_string())?;
    let line = Reviewed { day, folder: folder.to_path_buf(), model: model.to_owned(), cost: sum.cost, tokens: sum.tokens };
    append(&dir.join("reviews.jsonl"), &serde_json::to_string(&line)?)
}

/// The reviews, a session each with no file: they are no conversation.
fn reviews(dir: &Path) -> Vec<Arc<Session>> {
    let text = std::fs::read_to_string(dir.join("reviews.jsonl")).unwrap_or_default();
    let read = |(n, line): (usize, &str)| {
        let r: Reviewed = serde_json::from_str(line).ok()?;
        let day = seconds(&format!("{}T00:00:00", r.day))?.div_euclid(86400) + EPOCH;
        let mut h = std::hash::DefaultHasher::new();
        ("review", n).hash(&mut h);
        let paid = vec![Paid { id: h.finish(), day, model: r.model, sum: Sum { cost: r.cost, tokens: r.tokens } }];
        let project = crate::projects::home_of(&r.folder).unwrap_or_else(|| r.folder.clone());
        let is = Conversation { file: PathBuf::new(), folder: r.folder, title: String::new() };
        Some(Arc::new(Session { started: String::new(), project, is, paid }))
    };
    text.lines().enumerate().filter_map(read).collect()
}

/// Why nothing more may be paid today, when the limit of a day is reached. What the user let Pi go on up to counts
/// (`readDay` in the approval extension, which writes the same file).
pub fn day_is_spent() -> Option<String> {
    let dir = crate::files::data_dir();
    let limit = crate::settings::load(&dir.join("settings.json")).0.day_limit;
    let (spent, up_to) = spent_today(&dir);
    (limit > 0.0 && spent >= limit.max(up_to))
        .then(|| format!("Today has cost ${spent:.2} and your limit is ${limit:.2}. Raise it in Settings, on the Spending page."))
}

fn spent_today(dir: &Path) -> (f64, f64) {
    let text = std::fs::read_to_string(dir.join("spent").join(crate::diag::today())).unwrap_or_default();
    let number = |s: &str| s.trim().parse::<f64>().unwrap_or(0.0);
    text.lines().fold((0.0, 0.0), |(spent, up_to): (f64, f64), line| match line.strip_prefix("to ") {
        Some(to) => (spent, up_to.max(number(to))),
        None => (spent + number(line), up_to),
    })
}

/// What `period` cost up to today. Reads files: not on the window's thread.
pub fn report(period: Period) -> Report {
    let (today, clock) = (crate::diag::today(), crate::diag::clock());
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    // shortcut: today's distance from UTC for every day, an hour off across a change of season; ask Windows for each if it shows.
    let away = seconds(&format!("{today}T{clock}")).map_or(0, |local| ((local - now) as f64 / 900.0).round() as i64 * 900);
    let mut cache = READ.lock().unwrap_or_else(|e| e.into_inner());
    let mut sessions = read(&crate::pi::config::agent_dir().join("sessions"), away, cache.get_or_insert_default());
    sessions.extend(reviews(&crate::files::data_dir()));
    drop(cache);
    sum_up(&sessions, period, (now + away).div_euclid(86400) + EPOCH)
}

/// The day 1970 starts at, counted as Excel does (`civil`).
const EPOCH: i64 = 25569;

/// Seconds since 1970 of "2026-12-29T11:46:19…", as if it were UTC.
fn seconds(time: &str) -> Option<i64> {
    let n = |range: std::ops::Range<usize>| time.get(range)?.parse::<i64>().ok();
    let day = serial(n(0..4)?, n(5..7)? as u32, n(8..10)? as u32)? - EPOCH;
    Some(day * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

/// Every session of Pi's, the first started first. `away`: seconds from UTC to here.
fn read(sessions: &Path, away: i64, cache: &mut Cache) -> Vec<Arc<Session>> {
    let files = std::fs::read_dir(sessions).into_iter().flatten().flatten().flat_map(|d| std::fs::read_dir(d.path())).flatten().flatten();
    let mut fresh = Cache::new();
    for path in files.map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")) {
        let Some((at, bytes)) = path.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len()))) else { continue };
        let known = cache.remove(&path).filter(|k| (k.0, k.1) == (at, bytes)).map(|k| k.2);
        if let Some(session) = known.or_else(|| session(&path, away).map(Arc::new)) {
            fresh.insert(path, (at, bytes, session));
        }
    }
    *cache = fresh;
    let mut all: Vec<_> = cache.values().map(|k| k.2.clone()).collect();
    all.sort_by(|a, b| (&a.started, &a.is.file).cmp(&(&b.started, &b.is.file)));
    all
}

fn session(file: &Path, away: i64) -> Option<Session> {
    let text = String::from_utf8_lossy(&std::fs::read(file).ok()?).into_owned();
    let mut lines = text.lines();
    let header: Value = serde_json::from_str(lines.next()?).ok()?;
    let folder = PathBuf::from(header["cwd"].as_str()?);
    let mut paid = Vec::new();
    let mut model = String::new();
    // Only the lines that say what something cost: files can be large.
    for line in lines.filter(|l| l.contains(r#""usage""#)) {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        let Some(day) = entry["timestamp"].as_str().and_then(seconds).map(|s| (s + away).div_euclid(86400) + EPOCH) else { continue };
        let message = &entry["message"];
        if let (Some(provider), Some(id)) = (message["provider"].as_str(), message["model"].as_str()) {
            model = format!("{provider}/{id}");
        }
        let mut add = |n: usize, model: &str, sum: Sum| {
            if sum != Sum::default() {
                let mut h = std::hash::DefaultHasher::new();
                (entry["id"].as_str(), entry["timestamp"].as_str(), n).hash(&mut h);
                paid.push(Paid { id: h.finish(), day, model: model.to_owned(), sum });
            }
        };
        // The agents of a call, each with its own model; else an answer, or a summary by the model in use.
        let agents = message["details"]["results"].as_array().filter(|a| a.iter().any(|a| a["usage"].is_object()));
        match agents {
            Some(agents) => {
                for (n, agent) in agents.iter().enumerate() {
                    add(n, agent["model"].as_str().unwrap_or(&model), sum_of(&agent["usage"]));
                }
            }
            None => add(0, &model, sum_of(if message["usage"].is_object() { &message["usage"] } else { &entry["usage"] })),
        }
    }
    let title = if paid.is_empty() { String::new() } else { crate::pi::sessions::about(file)?.0 };
    let project = crate::projects::home_of(&folder).unwrap_or_else(|| folder.clone());
    Some(Session {
        started: header["timestamp"].as_str().unwrap_or_default().to_owned(),
        project,
        is: Conversation { file: file.to_path_buf(), folder, title },
        paid,
    })
}

/// Pi's usage has its cost in parts, an agent's has the whole.
pub(crate) fn sum_of(usage: &Value) -> Sum {
    let cost = usage["cost"]["total"].as_f64().or(usage["cost"].as_f64()).unwrap_or(0.0);
    let parts = ["input", "output", "cacheRead", "cacheWrite"].iter().filter_map(|k| usage[k].as_u64()).sum();
    Sum { cost, tokens: parts }
}

fn sum_up(sessions: &[Arc<Session>], period: Period, today: i64) -> Report {
    let month = |day: i64| {
        let (y, m, _) = civil(day);
        y * 12 + i64::from(m)
    };
    let (count, bar_of): (i64, Box<dyn Fn(i64) -> i64>) = match period {
        Period::Week => (7, Box::new(|day| today - day)),
        Period::Month => (30, Box::new(|day| today - day)),
        Period::Year => (12, Box::new(|day| month(today) - month(day))),
    };
    let label = |back: i64| match period {
        Period::Year => {
            let first = month(today) - back - 1;
            let (year, month) = (first.div_euclid(12), first.rem_euclid(12) as u32 + 1);
            serial(year, month, 1).map_or_else(String::new, |d| date(d as f64, "mmmm yyyy"))
        }
        _ => date((today - back) as f64, "ddd d mmm"),
    };
    let mut report = Report { bars: (0..count).rev().map(|back| (label(back), Sum::default())).collect(), ..Report::default() };
    let mut seen = HashSet::new();
    let (mut projects, mut models) = (HashMap::<String, (PathBuf, Sum)>::new(), HashMap::<&str, Sum>::new());
    for s in sessions {
        let mut own = Sum::default();
        for p in &s.paid {
            let back = bar_of(p.day);
            // A fork starts after the conversation it copies: what they share is the first one's.
            if !seen.insert(p.id) || !(0..count).contains(&back) {
                continue;
            }
            report.bars[(count - 1 - back) as usize].1.add(p.sum);
            models.entry(&p.model).or_default().add(p.sum);
            own.add(p.sum);
        }
        if own != Sum::default() {
            report.total.add(own);
            // Windows does not tell cases apart: one project.
            let key = s.project.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
            projects.entry(key).or_insert_with(|| (s.project.clone(), Sum::default())).1.add(own);
            if s.is.file != Path::new("") {
                report.conversations.push((s.is.clone(), own));
            }
        }
    }
    report.projects = projects.into_values().collect();
    report.models = models.into_iter().map(|(m, sum)| (m.to_owned(), sum)).collect();
    fn dearest<T, K: Ord>(list: &mut [(T, Sum)], name: impl Fn(&T) -> K) {
        list.sort_by(|a, b| b.1.cost.total_cmp(&a.1.cost).then(b.1.tokens.cmp(&a.1.tokens)).then_with(|| name(&a.0).cmp(&name(&b.0))));
    }
    dearest(&mut report.projects, |p| p.clone());
    dearest(&mut report.models, |m| m.clone());
    dearest(&mut report.conversations, |c| c.file.clone());
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_review_counts_in_the_totals_and_in_the_day_but_is_no_conversation() {
        let dir = std::env::temp_dir().join(format!("pier-reviews-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        reviewed(&dir, Path::new("C:/work"), "p/big", Sum { cost: 0.5, tokens: 10 }).unwrap();
        reviewed(&dir, Path::new("C:/work"), "p/big", Sum { cost: 0.5, tokens: 10 }).unwrap();
        // The approval extension writes there too: what a conversation cost, and how far the user let it go.
        append(&dir.join("spent").join(crate::diag::today()), "1.25\nto 4").unwrap();
        assert_eq!(spent_today(&dir), (2.25, 4.0));

        let today = seconds(&format!("{}T00:00:00", crate::diag::today())).unwrap() / 86400 + EPOCH;
        let week = sum_up(&reviews(&dir), Period::Week, today);
        let both = Sum { cost: 1.0, tokens: 20 };
        assert_eq!((week.total, week.bars[6].1, &week.models[..]), (both, both, &[("p/big".to_owned(), both)][..]));
        assert!(week.projects.len() == 1 && week.conversations.is_empty(), "nothing to open");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fork_an_agent_and_midnight_are_counted_once_where_they_belong() {
        let dir = std::env::temp_dir().join(format!("pier-spending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let one = dir.join("--C--work--");
        std::fs::create_dir_all(&one).unwrap();
        let header = |at: &str, cwd: &str| format!(r#"{{"type":"session","timestamp":"{at}","cwd":"{cwd}"}}"#);
        let said = |id: &str, at: &str, model: &str, cost: f64| {
            format!(
                r#"{{"type":"message","id":"{id}","timestamp":"{at}","message":{{"role":"assistant","provider":"p","model":"{model}","usage":{{"input":90,"output":10,"totalTokens":100,"cost":{{"input":0,"total":{cost}}}}}}}}}"#
            )
        };
        let asked = r#"{"type":"message","message":{"role":"user","content":"Fix the login"}}"#.to_owned();
        let agents = r#"{"type":"message","id":"a3","timestamp":"2026-12-29T10:00:00.000Z","message":{"role":"toolResult","usage":{"cost":{"total":3}},"details":{"results":[{"model":"p/small","usage":{"input":5,"cost":1}},{"model":"p/big","usage":{"input":5,"cost":2}}]}}}"#;
        // 23:30 UTC on the 28th is the 29th an hour east.
        let first = said("a1", "2026-12-28T23:30:00.000Z", "big", 4.0);
        let write = |name: &str, lines: &[String]| std::fs::write(one.join(name), lines.join("\n") + "\n").unwrap();
        write("a.jsonl", &[header("2026-12-28T20:00:00.000Z", r"C:\\work"), asked.clone(), first.clone(), agents.to_owned()]);
        write(
            "b.jsonl",
            &[
                header("2026-12-29T12:00:00.000Z", r"c:\\Work"),
                asked,
                first,
                said("b1", "2026-12-29T12:01:00.000Z", "big", 0.5),
                r#"{"type":"compaction","id":"b2","timestamp":"2026-12-29T12:02:00.000Z","usage":{"input":7,"cost":{"total":0.25}}}"#
                    .into(),
                said("b0", "2026-11-02T12:00:00.000Z", "old", 9.0),
                r#"{"type":"message","id":"cut","usage""#.into(),
            ],
        );
        let mut cache = Cache::new();
        let sessions = read(&dir, 3600, &mut cache);
        let today = seconds("2026-12-29T00:00:00").unwrap() / 86400 + EPOCH;

        let week = sum_up(&sessions, Period::Week, today);
        assert_eq!((week.total.cost, week.bars.len()), (7.75, 7));
        assert_eq!(week.bars[6], ("Tue 29 Dec".into(), week.total), "all of it today, here");
        assert_eq!(week.projects.iter().map(|p| p.1.cost).collect::<Vec<_>>(), [7.75], "one project, however its case");
        let models: Vec<_> = week.models.iter().map(|(m, s)| (m.as_str(), s.cost)).collect();
        assert_eq!(models, [("p/big", 6.75), ("p/small", 1.0)]);
        let conversations: Vec<_> = week.conversations.iter().map(|(c, s)| (c.title.as_str(), s.cost)).collect();
        assert_eq!(conversations, [("Fix the login", 7.0), ("Fix the login", 0.75)], "what a fork copied is the first one's");

        let year = sum_up(&sessions, Period::Year, today);
        assert_eq!((year.total.cost, year.bars[10].clone().0, year.bars[10].1.cost), (16.75, "November 2026".into(), 9.0));
        assert_eq!((year.bars[0].0.as_str(), year.bars[11].0.as_str()), ("January 2026", "December 2026"));

        let kept = Arc::as_ptr(&sessions[0]);
        assert_eq!(Arc::as_ptr(&read(&dir, 3600, &mut cache)[0]), kept, "a file that did not change is not read again");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
