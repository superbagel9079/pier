//! Pier's motion, one system for the whole app: everything moves on the same spring, over one of four lengths
//! (`QUICK`, `LEAVE`, `SHOW`, `MOVE`; `THEME` for the window's colours). What is turned back midway keeps its speed and curves back, what opens over the
//! page fades out as it leaves, nothing waits for an animation (a click acts at once) and nothing moves by itself. None
//! at all when the Animations setting says so (by default, as Windows' "Animation effects" does).

use eframe::egui;
use pier::settings::Motion;
use std::sync::atomic::{AtomicBool, Ordering};

/// Windows asks for no animation.
static WINDOWS_STILL: AtomicBool = AtomicBool::new(false);
/// The Animations setting: On, Off, or Windows' (neither).
static ON: AtomicBool = AtomicBool::new(false);
static OFF: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    /// Off-screen previews and tests: every frame drawn as it ends. Each test's own: some look at the frames between.
    static STILL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether Pier draws without motion: everything lands at once.
pub fn reduced() -> bool {
    #[cfg(test)]
    if STILL.get() {
        return true;
    }
    OFF.load(Ordering::Relaxed) || (!ON.load(Ordering::Relaxed) && WINDOWS_STILL.load(Ordering::Relaxed))
}

/// Previews and tests draw what an animation ends on.
#[cfg(test)]
pub fn still(on: bool) {
    STILL.set(on);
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
    let time = if reduced() { 0.001 } else { QUICK };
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

/// What answers the hand: a light under the pointer, a press, a tick, a chevron.
pub const QUICK: f32 = 0.12;
/// What goes away: sooner than it came.
pub const LEAVE: f32 = 0.14;
/// What comes in: a menu, a dialog, a page.
pub const SHOW: f32 = 0.2;
/// What travels or makes room: a tab, a section, the light under a chosen option.
pub const MOVE: f32 = 0.28;
/// The whole window's colours: another theme, another gradient.
pub const THEME: f32 = 0.45;

/// The next picture of what moves for as long as Pi works: at once, or 30 a second when another window has the keyboard
/// (a game over Pier, or beside it, keeps the graphics card).
pub fn keep_moving(ctx: &egui::Context) {
    if ctx.input(|i| i.focused) {
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// `secs`, or nothing when motion is off.
pub fn length(secs: f32) -> f32 {
    if reduced() { 0.0 } else { secs }
}

/// How stiff the spring is: over a length `secs`, half the way takes a seventh of it and nine tenths four tenths; the rest
/// is a soft landing.
const STIFF: f32 = 10.0;

/// The spring's way from 0 to 1 when it starts at rest: off gently, fast, and in without going past.
pub fn eased(p: f32) -> f32 {
    let x = STIFF * p.clamp(0.0, 1.0);
    (1.0 - (1.0 + x) * (-x).exp()) / (1.0 - (1.0 + STIFF) * (-STIFF).exp())
}

/// 0 to 1 as `on` turns true, back as it turns false, over `secs`.
pub fn toggle(ctx: &egui::Context, id: egui::Id, on: bool, secs: f32) -> f32 {
    glide(ctx, id, if on { 1.0 } else { 0.0 }, secs)
}

/// A critically damped spring: where it left from and how fast, where it goes, since when, over how long.
#[derive(Clone, Copy)]
struct Glide {
    from: f32,
    speed: f32,
    to: f32,
    start: f64,
    secs: f32,
}

impl Glide {
    fn at_rest(at: f32) -> Self {
        Self { from: at, speed: 0.0, to: at, start: 0.0, secs: 0.0 }
    }

    /// Where it is, how fast it goes, and whether it is there.
    fn at(self, now: f64) -> (f32, f32, bool) {
        let t = (now - self.start).max(0.0) as f32;
        if t >= self.secs {
            return (self.to, 0.0, true);
        }
        let pace = STIFF / self.secs;
        let away = self.from - self.to;
        let push = self.speed / pace + away;
        let x = pace * t;
        let left = (away + push * x) * (-x).exp();
        (self.to + left, pace * (push * (-x).exp() - left), false)
    }
}

/// A value that moves to `target` over `secs`. A new target midway: it goes there from where it is, at the speed it has,
/// so nothing stops short or jerks. The first call lands on `target`.
pub fn glide(ctx: &egui::Context, id: egui::Id, target: f32, secs: f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let secs = length(secs);
    let (value, there) = ctx.data_mut(|d| {
        let g = d.get_temp_mut_or_insert_with(id, || Glide::at_rest(target));
        if secs == 0.0 {
            *g = Glide::at_rest(target);
        } else if g.to != target {
            let (from, speed, _) = g.at(now);
            *g = Glide { from, speed, to: target, start: now, secs };
        }
        let (value, _, there) = g.at(now);
        (value, there)
    });
    if !there {
        ctx.request_repaint();
    }
    value
}

/// The two ends of a light that goes from one option to another (`from`..`to` along its row): the end in front leaves
/// first, so it stretches on its way and draws itself back in.
pub fn stretch(ctx: &egui::Context, id: egui::Id, from: f32, to: f32) -> (f32, f32) {
    let ahead: f32 = ctx.data(|d| d.get_temp::<Glide>(id.with("from"))).map_or(from, |g| g.to);
    let (first, last) = if from < ahead { (SHOW, MOVE) } else { (MOVE, SHOW) };
    (glide(ctx, id.with("from"), from, first), glide(ctx, id.with("to"), to, last))
}

/// The glide `id` set at `value`: its next call moves from there, as if it had been there all along.
pub fn place(ctx: &egui::Context, id: egui::Id, value: f32) {
    ctx.data_mut(|d| d.insert_temp(id, Glide::at_rest(value)));
}

/// The glide `id` forgotten: its next call lands on its target, with no move.
pub fn land(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.remove::<Glide>(id));
}

/// How much of a text that arrives in packets shows (`flow`), in bytes.
#[derive(Clone, Copy)]
struct Flow {
    shown: f64,
    len: usize,
    /// Bytes a second.
    speed: f64,
    /// Where what was drawn last ends: a word that shows stays.
    cut: usize,
    at: f64,
    frame: u64,
}

impl Flow {
    /// Longer without a space, it is no word: a text in Chinese, an address.
    const WORD_MAX: usize = 40;

    /// Where to cut `text` at `now`: every packet is out within `SHOW` of its arrival, its last word once it is whole.
    fn step(&mut self, text: &str, now: f64) -> usize {
        let len = text.len();
        let end = self.len as f64;
        self.shown = (self.shown + self.speed * (now - self.at).max(0.0)).min(end);
        self.at = now;
        if len != self.len {
            // Never slower while some is left: what came before would be late.
            let least = if self.shown < end { self.speed } else { 0.0 };
            self.len = len;
            self.shown = self.shown.min(len as f64);
            self.speed = least.max((len as f64 - self.shown) / f64::from(SHOW));
        }
        // Whole words: one cut at the end of a line would jump to the next as it grows.
        let due = text.floor_char_boundary(self.shown as usize);
        let word = text[..due].rfind(char::is_whitespace).map_or(0, |at| text.ceil_char_boundary(at + 1));
        let cut = if due == len || due - word > Self::WORD_MAX { due } else { word };
        self.cut = text.floor_char_boundary(self.cut.max(cut));
        self.cut
    }
}

/// The part to show of `text`, which arrives in packets: they flow word by word instead of jumping in. `fresh`: it has just
/// begun, and comes from nothing; otherwise the first call shows all of it, as does one after frames without it.
pub fn flow<'a>(ctx: &egui::Context, id: egui::Id, text: &'a str, fresh: bool) -> &'a str {
    if reduced() {
        return text;
    }
    let (now, frame, len) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr(), text.len());
    let cut = ctx.data_mut(|d| {
        let kept = d.get_temp::<Flow>(id).filter(|f| f.frame + 1 >= frame);
        let mut f = kept.unwrap_or_else(|| {
            let from = if fresh { 0 } else { len };
            Flow { shown: from as f64, len: from, speed: 0.0, cut: from, at: now, frame }
        });
        let cut = f.step(text, now);
        f.frame = frame;
        d.insert_temp(id, f);
        cut
    });
    if cut < len {
        keep_moving(ctx);
    }
    &text[..cut]
}

/// When what `id` names came in sight: the first of the frames it has been drawn in without a break.
pub fn since(ctx: &egui::Context, id: egui::Id) -> f64 {
    let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    ctx.data_mut(|d| {
        let seen = d.get_temp_mut_or_insert_with(id, || (now, frame));
        if seen.1 + 1 < frame {
            seen.0 = now;
        }
        seen.1 = frame;
        seen.0
    })
}

/// 0 to 1, eased, each time what shows at `id` becomes another `key` (a page, a view). The first one is just there.
pub fn arrival(ctx: &egui::Context, id: egui::Id, key: impl egui::AsIdSalt) -> f32 {
    let (now, key) = (ctx.input(|i| i.time), egui::Id::NULL.with(key));
    let since = ctx.data_mut(|d| {
        let seen = d.get_temp_mut_or_insert_with(id, || (key, f64::NEG_INFINITY));
        if seen.0 != key {
            *seen = (key, now);
        }
        seen.1
    });
    entrance(ctx, since, SHOW)
}

/// As `arrival`, for views in a row or a list, `place` the one that shows: also how far off it still is, from the side it
/// came from (the next one from after, the one before from before).
pub fn arrival_along(ctx: &egui::Context, id: egui::Id, place: usize) -> (f32, f32) {
    let k = arrival(ctx, id, place);
    let side: f32 = ctx.data_mut(|d| {
        let seen = d.get_temp_mut_or_insert_with(id.with("side"), || (place, 0.0));
        if seen.0 != place {
            *seen = (place, if place > seen.0 { 1.0 } else { -1.0 });
        }
        seen.1
    });
    (k, side * COMES_FROM * (1.0 - k))
}

/// How far a page or a view comes from.
pub const COMES_FROM: f32 = 8.0;

/// How far the section `id` is unfolded, 0 to 1. The first call lands: a section first seen open is just open.
pub fn unfolded(ctx: &egui::Context, id: egui::Id, open: bool) -> f32 {
    glide(ctx, id.with("unfolded"), if open { 1.0 } else { 0.0 }, if open { MOVE } else { SHOW })
}

/// The section `id`, which `add` draws, unfolding as `open` turns true and folding back as it turns false: what is
/// under it slides along instead of jumping. Folding back, `add` may have nothing left to draw: its room still closes.
/// `follow`: when its height changes while it is open, it moves there too. Returns how far it is unfolded.
pub fn section(ui: &mut egui::Ui, id: egui::Id, open: bool, follow: bool, add: impl FnOnce(&mut egui::Ui)) -> f32 {
    let k = unfolded(ui.ctx(), id, open);
    if k == 0.0 && !open {
        return k;
    }
    let ctx = ui.ctx().clone();
    cut(ui, id, 0.0, k, add, |height| {
        // Its height as it was open: what is left to draw as it closes may be less.
        let kept = id.with("height");
        let full = if open { height } else { ctx.data(|d| d.get_temp(kept)).unwrap_or(height) };
        ctx.data_mut(|d| d.insert_temp(kept, full));
        k * if follow { glide(&ctx, id.with("follow"), full, MOVE) } else { full }
    });
    k
}

/// Draws `add` moved up by `up` points and at `opacity`, and shows only the first `seen(its height)` points of it, the
/// rest cut off and taking no room. Returns its whole height. Both heights count the space under it.
pub fn cut(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    up: f32,
    opacity: f32,
    add: impl FnOnce(&mut egui::Ui),
    seen: impl FnOnce(f32) -> f32,
) -> f32 {
    let from = super::style::paint_mark(ui);
    let room = ui.available_rect_before_wrap();
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(room.translate(egui::vec2(0.0, -up))));
    child.multiply_opacity(opacity);
    add(&mut child);
    let (drawn, gap) = (child.min_rect(), ui.spacing().item_spacing.y);
    let height = drawn.height() + gap;
    let shown = seen(height).max(0.0);
    let rect = egui::Rect::from_min_size(egui::pos2(drawn.left(), room.top()), egui::vec2(drawn.width(), (shown - gap).max(0.0)));
    if up != 0.0 || (shown - height).abs() > 0.01 {
        let only = egui::Rect::from_x_y_ranges(egui::Rangef::EVERYTHING, room.top()..=room.top() + shown);
        change(ui, from, |s| s.clip_rect = s.clip_rect.intersect(only));
    }
    ui.spacing_mut().item_spacing.y = shown - rect.height();
    ui.advance_cursor_after_rect(rect);
    ui.spacing_mut().item_spacing.y = gap;
    height
}

/// Moves what `ui`'s layer has painted since `from` (`style::paint_mark`) by `by`, still within `ui`'s clip: what answers the
/// pointer stays.
pub fn shift(ui: &egui::Ui, from: egui::layers::ShapeIdx, by: egui::Vec2) {
    if by != egui::Vec2::ZERO {
        change(ui, from, |s| {
            s.transform(egui::emath::TSTransform::from_translation(by));
            s.clip_rect = s.clip_rect.intersect(ui.clip_rect());
        });
    }
}

fn change(ui: &egui::Ui, from: egui::layers::ShapeIdx, how: impl Fn(&mut egui::epaint::ClippedShape)) {
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        for i in from.0..list.next_idx().0 {
            list.mutate_shape(egui::layers::ShapeIdx(i), &how);
        }
    });
}

/// A dialog over the window: it comes up a few points into place, growing a little, as egui fades it in.
pub fn dialog<R>(
    ctx: &egui::Context,
    id: egui::Id,
    area: Option<egui::Area>,
    frame: egui::Frame,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::ModalResponse<R> {
    let mut modal = egui::Modal::new(id).frame(egui::Frame::NONE);
    if let Some(area) = area {
        modal = modal.area(area);
    }
    let k = entrance(ctx, since(ctx, id.with("since")), SHOW);
    let shown = modal.show(ctx, |ui| {
        let from = super::style::paint_mark(ui);
        let shown = frame.show(ui, content);
        if k < 1.0 {
            let grown = grown(shown.response.rect.center(), k, 8.0);
            change(ui, from, |s| s.transform(grown));
        }
        shown.inner
    });
    leaves(ctx, shown.response.layer_id);
    shown
}

/// What was last drawn over the page (a menu, a dialog, a tip), kept to fade out once it is no longer drawn.
#[derive(Clone)]
struct Leaving {
    shapes: std::sync::Arc<Vec<egui::epaint::ClippedShape>>,
    frame: u64,
    gone: Option<f64>,
}

fn leaving_id() -> egui::Id {
    egui::Id::NULL.with("pier leaving")
}

/// Asked at each frame `layer` is drawn, once it is: on the first frame it is not, `fade_leaving` has it fade out. It
/// answers nothing meanwhile: only its picture is left.
pub fn leaves(ctx: &egui::Context, layer: egui::LayerId) {
    if reduced() {
        return;
    }
    let frame = ctx.cumulative_frame_nr();
    let Some(shapes) = ctx.graphics(|g| g.get(layer).map(|l| l.all_entries().cloned().collect::<Vec<_>>())) else { return };
    let kept = Leaving { shapes: shapes.into(), frame, gone: None };
    ctx.data_mut(|d| d.get_temp_mut_or_default::<std::collections::HashMap<egui::LayerId, Leaving>>(leaving_id()).insert(layer, kept));
}

/// Once everything of a frame is drawn: what was there on the last one and is not any more fades out in place.
pub fn fade_leaving(ctx: &egui::Context) {
    type All = std::collections::HashMap<egui::LayerId, Leaving>;
    let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let fading: Vec<(egui::LayerId, Leaving, f32)> = ctx.data_mut(|d| {
        let all = d.get_temp_mut_or_default::<All>(leaving_id());
        // Only what was there a frame ago: the page hidden or minimised meanwhile, it is long gone.
        all.retain(|_, l| !reduced() && l.gone.map_or(l.frame + 1 >= frame, |at| now - at < f64::from(LEAVE)));
        let gone = all.iter_mut().filter(|(_, l)| l.frame != frame);
        gone.map(|(layer, l)| (*layer, l.clone(), 1.0 - eased((now - *l.gone.get_or_insert(now)) as f32 / LEAVE))).collect()
    });
    for (layer, l, k) in fading {
        let painter = ctx.layer_painter(egui::LayerId::new(layer.order, layer.id.with("leaving")));
        for s in l.shapes.iter() {
            let mut shape = s.shape.clone();
            egui::epaint::shape_transform::adjust_colors(&mut shape, move |c| {
                if *c != egui::Color32::PLACEHOLDER {
                    *c = c.gamma_multiply(k);
                }
            });
            painter.with_clip_rect(s.clip_rect).add(shape);
        }
        ctx.request_repaint();
    }
}

/// What opens over the rest, `k` of the way: from a little smaller about `origin`, and `off` points away downwards.
pub fn grown(origin: egui::Pos2, k: f32, off: f32) -> egui::emath::TSTransform {
    use egui::emath::TSTransform;
    TSTransform::from_translation(origin.to_vec2() + egui::vec2(0.0, off * (1.0 - k)))
        * TSTransform::from_scaling(0.96 + 0.04 * k)
        * TSTransform::from_translation(-origin.to_vec2())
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

/// What lights under the pointer: comes in quickly, leaves slower, from wherever it was, so sweeping across a list leaves a
/// soft trail instead of blinking.
pub fn hover(ctx: &egui::Context, id: egui::Id, on: bool) -> f32 {
    glide(ctx, id, if on { 1.0 } else { 0.0 }, if on { QUICK } else { MOVE })
}

/// How far a control is pushed in, and back up a little slower.
pub fn pressed(ctx: &egui::Context, id: egui::Id, down: bool) -> f32 {
    glide(ctx, id, if down { 1.0 } else { 0.0 }, if down { QUICK } else { SHOW })
}

/// How far what came at `since` is in, over `secs`: 0 to 1.
pub fn entrance(ctx: &egui::Context, since: f64, secs: f32) -> f32 {
    let secs = length(secs);
    if secs == 0.0 {
        return 1.0;
    }
    let p = ((ctx.input(|i| i.time - since)) as f32 / secs).clamp(0.0, 1.0);
    if p < 1.0 {
        ctx.request_repaint();
    }
    eased(p)
}

#[cfg(test)]
mod tests {
    use super::{Flow, SHOW, WheelGlide};

    #[test]
    fn a_text_flows_and_no_packet_is_late() {
        let mut f = Flow { shown: 0.0, len: 0, speed: 0.0, cut: 0, at: 0.0, frame: 0 };
        // Packets of all sizes, at uneven times, drawn at 240 Hz: when each is due, and its end.
        let packets = [(0.0, 40), (0.03, 3), (0.05, 200), (0.06, 2), (0.21, 9), (0.9, 30), (1.0, 1)];
        let (mut len, mut due) = (0, Vec::new());
        let mut most = 0.0_f64;
        for frame in 0..360 {
            let now = f64::from(frame) / 240.0;
            while let Some((at, size)) = packets.get(due.len()).filter(|p| p.0 <= now) {
                len += size;
                due.push((at + f64::from(SHOW) + 1.0 / 240.0, len));
            }
            let before = f.shown;
            f.step(&"x".repeat(len), now);
            most = most.max(f.shown - before);
            assert!(f.shown >= before, "never back");
            for (by, end) in &due {
                assert!(now + 1e-6 < *by || f.shown + 0.01 >= *end as f64, "{end} due at {by}, {} at {now}", f.shown);
            }
        }
        assert!(due.len() == packets.len() && f.shown == len as f64);
        assert!(most < 8.0, "a packet of 200 comes in small steps: {most}");
    }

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
    fn the_spring_goes_one_way_from_nought_to_one() {
        let ps: Vec<f32> = (0..=100).map(|i| eased(i as f32 / 100.0)).collect();
        assert!(ps[0] == 0.0 && (ps[100] - 1.0).abs() < 1e-6 && ps.windows(2).all(|w| w[1] >= w[0]), "{ps:?}");
        assert!(ps[15] > 0.4 && ps[40] > 0.9, "quick to answer: {ps:?}");
    }

    #[test]
    fn a_glide_turned_back_midway_keeps_its_place_and_its_speed() {
        let g = Glide { from: 0.0, speed: 0.0, to: 100.0, start: 0.0, secs: 0.2 };
        let (at, speed, there) = g.at(0.04);
        assert!(!there && at > 30.0 && at < 90.0 && speed > 0.0, "{at} {speed}");
        let near = |a: f32, b: f32, by: f32| (a - b).abs() < by;
        assert!(near((g.at(0.0401).0 - g.at(0.0399).0) / 0.0002, speed, 30.0), "the speed is the way made");
        let back = Glide { from: at, speed, to: 0.0, start: 0.04, secs: 0.2 };
        assert!(near(back.at(0.04).0, at, 1e-3) && near(back.at(0.04).1, speed, 1e-2), "from there, at that speed");
        let way: Vec<f32> = (0..=200).map(|i| back.at(0.04 + f64::from(i) / 1000.0).0).collect();
        assert!(way.iter().all(|x| (0.0..100.0).contains(x)) && way[200] == 0.0, "never past either end: {way:?}");
    }

    #[test]
    fn what_closes_fades_out_and_is_gone() {
        use std::{cell::Cell, rc::Rc};
        let (open, seen) = (Rc::new(Cell::new(true)), Rc::new(Cell::new(0.0)));
        let (shown, out) = (Rc::clone(&open), Rc::clone(&seen));
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("tested"));
        let mut h = egui_kittest::Harness::builder().with_step_dt(1.0 / 120.0).build_ui(move |ui| {
            if shown.get() {
                ui.ctx().layer_painter(layer).rect_filled(
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(9.0, 9.0)),
                    0,
                    egui::Color32::WHITE,
                );
                leaves(ui.ctx(), layer);
            }
            fade_leaving(ui.ctx());
            let left = egui::LayerId::new(layer.order, layer.id.with("leaving"));
            let alpha = ui.ctx().graphics(|g| {
                g.get(left).and_then(|l| {
                    l.all_entries().next().map(|s| match &s.shape {
                        egui::Shape::Rect(r) => f32::from(r.fill.a()),
                        _ => 0.0,
                    })
                })
            });
            out.set(alpha.unwrap_or(0.0));
        });
        h.step();
        assert_eq!(seen.get(), 0.0, "still open: only itself");
        open.set(false);
        let alphas: Vec<f32> = (0..30)
            .map(|_| {
                h.step();
                seen.get()
            })
            .collect();
        assert!(alphas[0] > 200.0 && alphas.windows(2).all(|w| w[1] <= w[0]) && alphas[29] == 0.0, "{alphas:?}");
        assert!(!h.ctx.has_requested_repaint(), "gone, it asks for no more frames");
    }

    /// Where what is under a section is, frame by frame at 120 a second, as `open` goes through `states`.
    fn under_a_section(follow: bool, states: &[(bool, f32, usize)]) -> Vec<f32> {
        use std::{cell::Cell, rc::Rc};
        let state = Rc::new(Cell::new((false, 0.0)));
        let y = Rc::new(Cell::new(0.0));
        let (seen, out) = (Rc::clone(&state), Rc::clone(&y));
        let mut h = egui_kittest::Harness::builder().with_step_dt(1.0 / 120.0).build_ui(move |ui| {
            let (open, height) = seen.get();
            section(ui, egui::Id::NULL.with("tested"), open, follow, |ui| {
                // Nothing left to draw as it closes, as an approval just answered.
                if open {
                    ui.allocate_space(egui::vec2(50.0, height));
                }
            });
            out.set(ui.cursor().top());
        });
        let mut ys = vec![];
        for &(open, height, frames) in states {
            state.set((open, height));
            for _ in 0..frames {
                h.step();
                ys.push(y.get());
            }
            assert!(!h.ctx.has_requested_repaint() || frames < 40, "settled, it asks for no more frames");
        }
        ys
    }

    #[test]
    fn a_section_unfolds_and_folds_back_without_a_jump() {
        let ys = under_a_section(false, &[(false, 100.0, 2), (true, 100.0, 40), (false, 100.0, 40)]);
        let (closed, open) = (ys[1], ys[41]);
        assert!((open - closed - 100.0).abs() < 8.0, "{closed} {open}");
        assert!(ys[2..42].windows(2).all(|w| w[1] >= w[0]) && ys[42..].windows(2).all(|w| w[1] <= w[0]), "one way: {ys:?}");
        assert!(ys.windows(2).all(|w| (w[1] - w[0]).abs() < 30.0), "no jump: {ys:?}");
        assert_eq!(*ys.last().unwrap(), closed, "nothing left of it");
    }

    #[test]
    fn a_section_turns_back_from_where_it_is() {
        let ys = under_a_section(false, &[(false, 100.0, 2), (true, 100.0, 8), (false, 100.0, 40)]);
        assert!(ys.windows(2).all(|w| (w[1] - w[0]).abs() < 30.0), "{ys:?}");
        assert_eq!(*ys.last().unwrap(), ys[0]);
    }

    #[test]
    fn a_section_that_follows_moves_to_its_new_height() {
        let ys = under_a_section(true, &[(true, 40.0, 40), (true, 200.0, 40)]);
        assert!((ys[79] - ys[39] - 160.0).abs() < 0.1, "{ys:?}");
        assert!(ys[39..].windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 45.0), "{ys:?}");
    }

    #[test]
    fn with_motion_off_a_section_is_there_at_once() {
        still(true);
        let ys = under_a_section(true, &[(false, 100.0, 2), (true, 100.0, 40), (false, 100.0, 40)]);
        still(false);
        assert!(ys[2..42].iter().all(|y| *y == ys[41]) && ys[42..].iter().all(|y| *y == ys[0]), "{ys:?}");
    }
}
