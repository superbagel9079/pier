//! Pier's motion: short and eased (80 to 200 ms, a quarter of a second for the theme), never in the way (a click acts
//! at once, mid-animation), and none at all when the Animations setting says so (by default, as Windows' "Animation
//! effects" does).

use eframe::egui;
use pier::settings::Motion;
use std::sync::atomic::{AtomicBool, Ordering};

/// Windows asks for no animation.
static WINDOWS_STILL: AtomicBool = AtomicBool::new(false);
/// The Animations setting: On, Off, or Windows' (neither).
static ON: AtomicBool = AtomicBool::new(false);
static OFF: AtomicBool = AtomicBool::new(false);
/// Off-screen previews and tests: every frame drawn as it ends.
static STILL: AtomicBool = AtomicBool::new(false);

/// Whether Pier draws without motion: everything lands at once.
pub fn reduced() -> bool {
    let wanted_still = OFF.load(Ordering::Relaxed) || (!ON.load(Ordering::Relaxed) && WINDOWS_STILL.load(Ordering::Relaxed));
    wanted_still || STILL.load(Ordering::Relaxed)
}

/// Previews and tests draw what an animation ends on.
#[cfg(test)]
pub fn still() {
    STILL.store(true, Ordering::Relaxed);
}

/// Once a frame: follows the Animations setting `choice`, and with it Windows' (Settings, Accessibility, Visual
/// effects), and gives egui's own fades (menus, help) the same length as Pier's.
pub fn refresh(ctx: &egui::Context, choice: Motion) {
    ON.store(choice == Motion::On, Ordering::Relaxed);
    OFF.store(choice == Motion::Off, Ordering::Relaxed);
    // Asked again each second: the setting may change while Pier is open.
    let now = ctx.input(|i| i.time);
    let due = ctx.data_mut(|d| {
        let last = d.get_temp_mut_or_insert_with(egui::Id::NULL.with("pier_motion_asked"), || f64::NEG_INFINITY);
        let due = now - *last >= 1.0;
        if due {
            *last = now;
        }
        due
    });
    if due {
        WINDOWS_STILL.store(!windows_animates(), Ordering::Relaxed);
    }
    let time = if reduced() { 0.001 } else { 0.12 };
    if ctx.global_style().animation_time != time {
        ctx.all_styles_mut(|s| s.animation_time = time);
    }
}

#[cfg(windows)]
fn windows_animates() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut on: i32 = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the local it is given.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
    ok == 0 || on != 0
}

#[cfg(not(windows))]
fn windows_animates() -> bool {
    true
}

/// `secs`, or nothing when motion is off.
pub fn length(secs: f32) -> f32 {
    if reduced() { 0.0 } else { secs }
}

/// Fast out, slow in: what enters and what moves.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// As `ease_out`, a little past the end and back: the switch's knob.
pub fn spring(t: f32) -> f32 {
    const OVER: f32 = 1.4;
    let u = t.clamp(0.0, 1.0) - 1.0;
    1.0 + (OVER + 1.0) * u.powi(3) + OVER * u.powi(2)
}

/// 0 to 1 as `on` turns true, back as it turns false, over `secs`, eased.
pub fn toggle(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32, easing: fn(f32) -> f32) -> f32 {
    let secs = length(secs);
    if secs == 0.0 {
        // Kept current, so motion coming back on starts from here.
        ctx.animate_bool_with_time(id, on, 0.0);
        return if on { 1.0 } else { 0.0 };
    }
    ctx.animate_bool_with_time_and_easing(id, on, secs, easing)
}

#[derive(Clone, Copy)]
struct Glide {
    from: f32,
    to: f32,
    start: f64,
}

impl Glide {
    fn at(self, now: f64, secs: f32) -> (f32, bool) {
        if secs <= 0.0 {
            return (self.to, true);
        }
        let p = ((now - self.start) as f32 / secs).clamp(0.0, 1.0);
        (self.from + (self.to - self.from) * ease_out(p), p >= 1.0)
    }
}

/// A value that moves to `target` over `secs`, eased, from wherever it was (a new target mid-way starts from there).
/// The first call lands on `target`.
pub fn glide(ctx: &egui::Context, id: egui::Id, target: f32, secs: f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let secs = length(secs);
    let (value, done) = ctx.data_mut(|d| {
        let g = d.get_temp_mut_or_insert_with(id, || Glide { from: target, to: target, start: now });
        if g.to != target {
            let (here, _) = g.at(now, secs);
            *g = Glide { from: here, to: target, start: now };
        }
        g.at(now, secs)
    });
    if !done {
        ctx.request_repaint();
    }
    value
}

/// The glide `id` set at `value`: its next call moves from there, as if it had been there all along.
pub fn place(ctx: &egui::Context, id: egui::Id, value: f32) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(id, Glide { from: value, to: value, start: now }));
}

/// The glide `id` forgotten: its next call lands on its target, with no move.
pub fn land(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.remove::<Glide>(id));
}

/// The wheel, without its jumps: what egui hands on moves at once (no added delay) up to a speed well above a quick
/// scroll; only a burst beyond it (a free-spinning wheel, thousands of points in a frame) is spread over the next
/// frames, easing out over a tenth of a second, instead of jumping there in one frame.
/// Called once per pass, before anything reads the wheel.
pub fn ease_wheel(ctx: &egui::Context) {
    let id = egui::Id::NULL.with("eased wheel");
    let mut g: WheelGlide = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    // The real time since the last frame: a late frame moves as far as the time that passed.
    let (given, dt, height) = ctx.input(|i| (i.smooth_scroll_delta, i.unstable_dt.clamp(0.001, 0.05), i.content_rect().height()));
    let out = g.step(given, dt, height);
    ctx.input_mut(|i| i.smooth_scroll_delta = out);
    // For the frame meter: what egui gave, and what went on.
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("wheel seen"), (given.y, out.y)));
    ctx.data_mut(|d| d.insert_temp(id, g));
    if g.left != egui::Vec2::ZERO {
        ctx.request_repaint();
    }
}

/// What the wheel asked for beyond what a frame takes, still to cover.
#[derive(Clone, Copy, Default, Debug)]
struct WheelGlide {
    left: egui::Vec2,
}

impl WheelGlide {
    /// Up to this speed, everything moves at once (points per second). A quick scroll measured at 240 Hz: about
    /// 9,000; a hard one, 50,000; a free-spinning wheel's burst, hundreds of thousands.
    const AT_ONCE: f32 = 24_000.0;
    /// Beyond it, what is left eases out over about this long (seconds).
    const SPREAD: f32 = 0.1;

    /// `given` more asked for, over a frame of `dt` seconds in a window `height` tall: how far to move now.
    fn step(&mut self, given: egui::Vec2, dt: f32, height: f32) -> egui::Vec2 {
        let mut out = egui::Vec2::ZERO;
        for d in 0..2 {
            // Turned the other way: what was left of the last spin goes.
            if given[d] * self.left[d] < 0.0 {
                self.left[d] = 0.0;
            }
            // No more than two screens ahead, or a long spin would keep going long after the hand stopped.
            self.left[d] = (self.left[d] + given[d]).clamp(-2.0 * height, 2.0 * height);
            let top = (Self::AT_ONCE * dt).max(self.left[d].abs() * dt / Self::SPREAD);
            out[d] = self.left[d].clamp(-top, top);
            self.left[d] -= out[d];
        }
        out
    }
}

/// What lights under the pointer: comes in quickly (120 ms), leaves slower (220 ms), from wherever it was, so
/// sweeping across a list leaves a soft trail instead of blinking.
pub fn hover(ctx: &egui::Context, id: egui::Id, on: bool) -> f32 {
    glide(ctx, id, if on { 1.0 } else { 0.0 }, if on { 0.12 } else { 0.22 })
}

/// How far an entrance that began at `since` has come after `delay` and over `secs`: 0 to 1, eased.
pub fn entrance(ctx: &egui::Context, since: f64, delay: f32, secs: f32) -> f32 {
    let secs = length(secs);
    if secs == 0.0 {
        return 1.0;
    }
    let age = ctx.input(|i| i.time - since) as f32 - delay;
    let p = (age / secs).clamp(0.0, 1.0);
    if p < 1.0 {
        ctx.request_repaint();
    }
    ease_out(p)
}

#[cfg(test)]
mod tests {
    use super::WheelGlide;

    #[test]
    fn a_quick_scroll_moves_at_once_and_a_burst_is_spread() {
        let dt = 1.0 / 240.0;
        let mut g = WheelGlide::default();
        // A quick scroll, 50 points a frame at 240 Hz: no delay at all.
        for _ in 0..20 {
            assert_eq!(g.step(egui::vec2(0.0, 50.0), dt, 1000.0).y, 50.0);
        }
        // A free-spinning wheel's burst: spread over frames, all of it, none of them a jump.
        let mut steps = vec![];
        for frame in 0..240 {
            let given = if frame == 0 { egui::vec2(0.0, 1800.0) } else { egui::Vec2::ZERO };
            steps.push(g.step(given, dt, 1000.0).y);
        }
        assert!((steps.iter().sum::<f32>() - 1800.0).abs() < 0.01, "all of it, no more");
        assert!(steps.iter().all(|s| *s < 120.0), "no jump: {steps:?}");
        assert!(steps.iter().filter(|s| **s > 0.0).count() < 60, "over a quarter second at most");
    }

    #[test]
    fn turning_the_wheel_back_drops_what_was_left() {
        let mut g = WheelGlide::default();
        g.step(egui::vec2(0.0, 600.0), 1.0 / 60.0, 900.0);
        let out = g.step(egui::vec2(0.0, -40.0), 1.0 / 60.0, 900.0);
        assert!(out.y <= 0.0 && g.left.y <= 0.0, "{out:?} {g:?}");
    }

    use super::*;

    #[test]
    fn easings_start_at_zero_and_end_at_one() {
        for f in [ease_out, spring] {
            assert!(f(0.0).abs() < 1e-6);
            assert!((f(1.0) - 1.0).abs() < 1e-6);
        }
        // The spring goes a little past the end on its way.
        assert!((0..100).any(|i| spring(i as f32 / 100.0) > 1.02));
        assert!((0..=100).all(|i| spring(i as f32 / 100.0) < 1.15));
    }

    #[test]
    fn a_glide_retargeted_midway_starts_from_where_it_is() {
        let g = Glide { from: 0.0, to: 100.0, start: 0.0 };
        let (half, done) = g.at(0.1, 0.2);
        assert!(!done && half > 50.0 && half < 100.0, "{half}");
        assert_eq!(g.at(0.3, 0.2), (100.0, true));
    }
}
