//! A few seconds of another window, for a problem a still picture cannot show: only the pictures where something
//! changed, each with its time. Recorded on a thread of its own (`film/record.rs`) until the user leaves that window.

use crate::attach::Image;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

#[cfg(windows)]
mod record;
#[cfg(windows)]
pub use record::windows;

/// The pictures a film gives, at most: each is about 1,000 tokens.
const PICTURES: usize = 6;
/// What came more than this before the last change is left out: the problem is what the user has just shown.
const SECONDS: f32 = 5.0;
/// The longest a film goes on, when the user does not come back.
const LONGEST: f32 = 60.0;
/// The pictures held while filming (2.5 MB each at most), thinned as they come.
const HELD: usize = 32;
/// A picture's longer side: beyond, providers make it smaller themselves.
const SIDE: u32 = 1200;
/// The grid two pictures are compared on, cell by cell.
const GRID: (usize, usize) = (96, 54);

/// A window that can be filmed.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: isize,
    pub title: String,
}

/// Where a picture comes from in a film, said to Pi with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub title: String,
    /// Seconds from the film's start.
    pub at: f32,
}

impl Moment {
    /// "3.33 s", under its picture.
    pub fn time(&self) -> String {
        format!("{:.2} s", self.at)
    }

    /// The picture's name: its window and its time.
    pub fn name(&self) -> String {
        format!("{} · {}", crate::text::shorten(&self.title, 40), self.time())
    }
}

/// A picture of the window: RGB pixels, and what it looks like on the grid.
struct Frame {
    at: f32,
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    look: Vec<[u8; 3]>,
    /// How much changed at once, from the picture before it or to the one after.
    jump: u32,
    /// How much it came and went: far from the pictures on both sides, which are alike.
    blink: u32,
}

impl Frame {
    /// From a window's pixels as the graphics card gives them (BGRA, `stride` bytes a row), made smaller than `SIDE`.
    fn new(at: f32, bgra: &[u8], stride: usize, width: u32, height: u32) -> Self {
        let fit = (SIDE as f32 / width.max(height) as f32).min(1.0);
        let (w, h) = (((width as f32 * fit) as u32).max(1), ((height as f32 * fit) as u32).max(1));
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            let rows = span(y, h, height);
            for x in 0..w {
                let cols = span(x, w, width);
                let mut sum = [0u32; 3];
                for row in rows.clone() {
                    for p in bgra[row * stride + cols.start * 4..row * stride + cols.end * 4].as_chunks::<4>().0 {
                        sum = [sum[0] + u32::from(p[2]), sum[1] + u32::from(p[1]), sum[2] + u32::from(p[0])];
                    }
                }
                let n = (rows.len() * cols.len()) as u32;
                rgb.extend(sum.map(|s| (s / n) as u8));
            }
        }
        let mut look = Vec::with_capacity(GRID.0 * GRID.1);
        for y in 0..GRID.1 as u32 {
            for x in 0..GRID.0 as u32 {
                let (rows, cols) = (span(y, GRID.1 as u32, h), span(x, GRID.0 as u32, w));
                let n = (rows.len() * cols.len()) as u32;
                let mut sum = [0u32; 3];
                for row in rows {
                    let from = row * w as usize;
                    for p in rgb[(from + cols.start) * 3..(from + cols.end) * 3].as_chunks::<3>().0 {
                        sum = std::array::from_fn(|k| sum[k] + u32::from(p[k]));
                    }
                }
                look.push(sum.map(|s| (s / n) as u8));
            }
        }
        Self { at, width: w, height: h, rgb, look, jump: 0, blink: 0 }
    }

    /// How much differs from `other`: 0 when nothing the eye would see does.
    fn unlike(&self, other: &Self) -> u32 {
        let cell = |(a, b): (&[u8; 3], &[u8; 3])| (0..3).map(|k| u32::from(a[k].abs_diff(b[k]))).max().filter(|d| *d > 2).unwrap_or(0);
        self.look.iter().zip(&other.look).map(cell).sum()
    }
}

/// The pixels of a row `from` long that make pixel `i` of one `to` long: one at least.
fn span(i: u32, to: u32, from: u32) -> std::ops::Range<usize> {
    let at = |i: u32| (u64::from(i) * u64::from(from) / u64::from(to)) as usize;
    at(i)..at(i + 1).max(at(i) + 1)
}

/// The pictures of a film, in order: the last `SECONDS` before the last change.
#[derive(Default)]
struct Film(Vec<Frame>);

impl Film {
    /// Takes `frame` in, unless it shows what the one before does.
    fn add(&mut self, mut frame: Frame) {
        if let Some(last) = self.0.last_mut() {
            frame.jump = last.unlike(&frame);
            if frame.jump == 0 {
                return;
            }
            last.jump = last.jump.max(frame.jump);
        }
        if let [.., before, last] = &mut self.0[..] {
            last.blink = before.unlike(last).min(frame.jump).saturating_sub(before.unlike(&frame));
        }
        let from = frame.at - SECONDS;
        self.0.push(frame);
        // The first one kept is what the window looked like when those seconds began.
        while self.0.get(1).is_some_and(|second| second.at <= from) {
            self.0.remove(0);
        }
        self.thin(HELD);
    }

    /// Down to `most` pictures. What came and went the most stays, with how it was before and after; then what jumps, in
    /// half of them at most; the others are spread over the time. The first and the last stay.
    fn thin(&mut self, most: usize) {
        if self.0.len() <= most {
            return;
        }
        let mut jumps: Vec<u32> = self.0.iter().map(|f| f.jump).collect();
        jumps.sort_unstable();
        // More than twice what usually changes from a picture to the next, or it is only the pace of what moves.
        let sudden = (jumps[jumps.len() / 2] * 2).max(jumps[jumps.len() - 1 - most / 2]);
        while self.0.len() > most.max(2) {
            let gap = |i: &usize| self.0[i + 1].at - self.0[i - 1].at;
            let blink = (1..self.0.len() - 1).filter(|i| self.0[*i].blink > 0).max_by_key(|i| self.0[*i].blink);
            let inner = (1..self.0.len() - 1).filter(|i| blink.is_none_or(|b| i.abs_diff(b) > 1));
            let closest = |i: &usize, j: &usize| gap(i).total_cmp(&gap(j));
            let Some(i) = inner.clone().filter(|i| self.0[*i].jump <= sudden).min_by(closest).or_else(|| inner.clone().min_by(closest))
            else {
                return;
            };
            self.0.remove(i);
        }
    }

    /// The pictures to send, or why there are none.
    fn pictures(mut self, title: &str) -> Result<Vec<Image>, String> {
        if self.0.iter().all(|f| f.rgb.iter().all(|v| *v < 4)) {
            return Err(format!("Windows gave no picture of “{title}”. A game in full screen may need its windowed mode."));
        }
        self.thin(PICTURES);
        let start = self.0.last().map_or(0.0, |f| f.at - SECONDS).max(self.0[0].at);
        self.0
            .into_iter()
            .map(|f| {
                let at = (f.at - start).max(0.0);
                Image::from_film(f.width, f.height, &f.rgb, Moment { title: title.to_owned(), at })
            })
            .collect()
    }
}

/// What Pi is told of the pictures of films among `images`, which it gets in order.
pub fn said(images: &[Image]) -> Option<String> {
    let mut lines: Vec<String> = vec![];
    let mut i = 0;
    while let Some(first) = images.get(i) {
        let Some(film) = &first.film else {
            i += 1;
            continue;
        };
        // One film's pictures follow one another, later and later.
        let mut times = vec![film.at];
        while let Some(next) = images.get(i + times.len()).and_then(|n| n.film.as_ref())
            && next.title == film.title
            && next.at > times[times.len() - 1]
        {
            times.push(next.at);
        }
        let (from, to) = (i + 1, i + times.len());
        let which = if from == to { format!("Image {from} is") } else { format!("Images {from} to {to} are") };
        let times: Vec<String> = times.iter().map(|t| format!("{t:.2} s")).collect();
        lines.push(format!("({which} from a film of the window “{}”, where it changed: {}.)", film.title, times.join(", ")));
        i = to;
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// A sent message without what `said` added for Pi, and that as moments, each with the place of its picture.
pub fn unsaid(text: &str) -> (&str, Vec<(usize, Moment)>) {
    fn read(line: &str) -> Option<Vec<(usize, Moment)>> {
        let (which, rest) = line.strip_prefix("(Image")?.split_once(" from a film of the window “")?;
        let (title, times) = rest.strip_suffix(".)")?.rsplit_once("”, where it changed: ")?;
        let first = which.split(' ').find_map(|w| w.parse::<usize>().ok())?.checked_sub(1)?;
        let moment = |(i, time): (usize, &str)| {
            let at = time.strip_suffix(" s")?.parse().ok()?;
            Some((first + i, Moment { title: title.to_owned(), at }))
        };
        times.split(", ").enumerate().map(moment).collect()
    }
    let (mut words, mut moments) = (text.trim_end(), vec![]);
    loop {
        let start = words.rfind('\n').map_or(0, |at| at + 1);
        let Some(film) = read(&words[start..]) else { return (words, moments) };
        moments.splice(0..0, film);
        words = words[..start].trim_end();
    }
}

/// A film being made: dropped, it stops and gives nothing.
pub struct Filming {
    pub title: String,
    pub since: Instant,
    stop: Arc<AtomicBool>,
    done: Receiver<Result<Vec<Image>, String>>,
}

impl Filming {
    /// Brings `window` to the front and films it, until the user leaves it or `stop`.
    pub fn start(window: Window) -> Self {
        let Window { id, title } = window;
        Self::by(title.clone(), move |stop| record(id, stop).map_err(|e| format!("Cannot film “{title}”: {e}"))?.pictures(&title))
    }

    /// Made by `make`, on a thread of its own, until it is done or told to stop.
    pub fn by(title: String, make: impl FnOnce(&AtomicBool) -> Result<Vec<Image>, String> + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, done) = channel();
        let stopped = stop.clone();
        std::thread::spawn(move || tx.send(make(&stopped)));
        Self { title, since: Instant::now(), stop, done }
    }

    /// Ends the film now; its pictures come a moment later.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Whether the film was asked to end.
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Its pictures, once it has ended.
    pub fn pictures(&self) -> Option<Result<Vec<Image>, String>> {
        match self.done.try_recv() {
            Ok(done) => Some(done),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(format!("Cannot film “{}”", self.title))),
        }
    }
}

impl Drop for Filming {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
fn record(id: isize, stop: &AtomicBool) -> Result<Film, String> {
    record::record(id, stop).map_err(|e| e.message())
}

#[cfg(not(windows))]
fn record(_id: isize, _stop: &AtomicBool) -> Result<Film, String> {
    Err("only on Windows".into())
}

#[cfg(not(windows))]
pub fn windows() -> Vec<Window> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 320 × 180 dark window with a white 20-pixel square at `x`, or none.
    fn frame(at: f32, x: Option<usize>) -> Frame {
        let mut bgra = [30, 30, 30, 255].repeat(320 * 180);
        if let Some(x) = x {
            for y in 80..100 {
                bgra[(y * 320 + x) * 4..(y * 320 + x + 20) * 4].fill(255);
            }
        }
        Frame::new(at, &bgra, 320 * 4, 320, 180)
    }

    fn times(film: &Film) -> Vec<f32> {
        film.0.iter().map(|f| f.at).collect()
    }

    #[test]
    fn a_flash_is_kept_and_stillness_is_not() {
        let mut film = Film::default();
        for i in 0..200 {
            film.add(frame(i as f32 / 60.0, (i == 100).then_some(150)));
        }
        assert_eq!(times(&film), [0.0, 100.0 / 60.0, 101.0 / 60.0], "before, the flash, after");
    }

    #[test]
    fn a_flash_during_a_move_stays_when_the_film_is_thinned() {
        let mut film = Film::default();
        for i in 0..120 {
            // The square slides by 2 pixels a frame, and is gone in one of them.
            film.add(frame(i as f32 / 60.0, (i != 61).then_some(i * 2)));
        }
        assert!(film.0.len() <= HELD);
        film.thin(PICTURES);
        let kept = times(&film);
        assert_eq!(kept.len(), PICTURES);
        for i in 60..63 {
            assert!(kept.contains(&(i as f32 / 60.0)), "before, the flash, after: {kept:?}");
        }
        assert_eq!((kept[0], kept[5]), (0.0, 119.0 / 60.0), "its start and its end");
    }

    #[test]
    fn a_window_that_flickers_again_and_again_shows_it() {
        let mut film = Film::default();
        for i in 0..240 {
            film.add(frame(i as f32 / 60.0, (i % 30 != 15).then_some(150)));
        }
        film.thin(PICTURES);
        let kept = times(&film);
        let gone = (0..8).map(|n| (n * 30 + 15) as f32 / 60.0).filter(|at| kept.contains(at)).count();
        assert!(gone > 0, "no picture without the square: {kept:?}");
    }

    #[test]
    fn a_menu_opened_on_the_way_out_does_not_push_the_flash_away() {
        let mut film = Film::default();
        for i in 0..120 {
            // As above, then a large grey menu that stays.
            let mut bgra = [30, 30, 30, 255].repeat(320 * 180);
            let mut fill = |x: usize, y: std::ops::Range<usize>, wide: usize, grey: u8| {
                y.for_each(|y| bgra[(y * 320 + x) * 4..(y * 320 + x + wide) * 4].fill(grey));
            };
            if i != 61 {
                fill(i * 2, 80..100, 20, 255);
            }
            if i >= 100 {
                fill(80, 30..150, 160, 120);
            }
            film.add(Frame::new(i as f32 / 60.0, &bgra, 320 * 4, 320, 180));
        }
        film.thin(PICTURES);
        let kept = times(&film);
        assert!((60..63).all(|i| kept.contains(&(i as f32 / 60.0))), "before, the flash, after: {kept:?}");
    }

    #[test]
    fn a_steady_move_gives_pictures_all_along_it() {
        let mut film = Film::default();
        for i in 0..240 {
            film.add(frame(i as f32 / 60.0, Some(i)));
        }
        film.thin(PICTURES);
        let kept = times(&film);
        assert!(kept.windows(2).all(|w| (0.3..1.6).contains(&(w[1] - w[0]))), "{kept:?}");
    }

    #[test]
    fn only_the_last_seconds_before_the_last_change_are_kept() {
        let mut film = Film::default();
        for (at, x) in [(0.0, 10), (1.0, 40), (9.0, 70), (12.0, 100)] {
            film.add(frame(at, Some(x)));
        }
        // Back in Pier long after: nothing changed meanwhile, so nothing is lost.
        film.add(frame(40.0, Some(100)));
        assert_eq!(times(&film), [1.0, 9.0, 12.0], "how it was when the last 5 seconds began, then what changed");
        let images = film.pictures("Snake").unwrap();
        let at: Vec<f32> = images.iter().map(|i| i.film.as_ref().unwrap().at).collect();
        assert_eq!(at, [0.0, 2.0, 5.0]);
        assert_eq!(
            said(&images).unwrap(),
            "(Images 1 to 3 are from a film of the window “Snake”, where it changed: 0.00 s, 2.00 s, 5.00 s.)"
        );
        // One was taken out, and a screenshot comes first.
        let shot = Image::from_rgba(1, 1, &[255; 4]).unwrap();
        assert_eq!(said(std::slice::from_ref(&shot)), None);
        assert_eq!(said(&[shot, images[1].clone()]).unwrap(), "(Image 2 is from a film of the window “Snake”, where it changed: 2.00 s.)");
    }

    #[test]
    fn what_pi_is_told_of_a_film_is_read_back_and_never_the_users_words() {
        let picture = |title: &str, at: f32| Image::from_film(1, 1, &[9; 3], Moment { title: title.into(), at }).unwrap();
        let shot = Image::from_rgba(1, 1, &[255; 4]).unwrap();
        // A title may hold anything, the words around it too; a second film follows a screenshot.
        let images =
            [picture("“A”, where it changed: 1, 2", 0.0), picture("“A”, where it changed: 1, 2", 3.35), shot, picture("Snake", 1.5)];
        let films = said(&images).unwrap();
        let text = format!("why?\n(Image 1 is mine) \n\n{films}");
        let (words, moments) = unsaid(&text);
        assert_eq!(words, "why?\n(Image 1 is mine)");
        let sent: Vec<_> = images.iter().enumerate().filter_map(|(i, image)| Some((i, image.film.clone()?))).collect();
        assert_eq!(moments, sent);
        assert_eq!(unsaid(&films).0, "", "a film alone");
        assert_eq!(unsaid("no film"), ("no film", vec![]));
    }

    #[test]
    fn a_black_film_says_so_and_a_large_window_is_made_smaller() {
        let mut film = Film::default();
        film.add(Frame::new(0.0, &[0; 64 * 64 * 4], 64 * 4, 64, 64));
        assert!(film.pictures("Game").unwrap_err().contains("windowed mode"));
        // Rows longer than the picture, as the graphics card gives them.
        let big = Frame::new(0.0, &vec![200; (2400 * 4 + 64) * 1000], 2400 * 4 + 64, 2400, 1000);
        assert_eq!((big.width, big.height, big.rgb.len()), (1200, 500, 1200 * 500 * 3));
        assert!(big.rgb.iter().all(|v| *v == 200));
    }
}
