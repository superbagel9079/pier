//! Conversations in panes: one, or up to four beside and above one another, each showing the conversation chosen for
//! it. A conversation's tab, or a pane's head, is taken by the pointer and follows it as if held; dropped on a pane's
//! edge it opens there, on its middle it takes that pane's place, and the other panes move aside meanwhile.

use super::style::Tip;
use super::{PierApp, icons, menu, motion, status_bar, style};
use eframe::egui::{self, Pos2, Rect, Vec2, emath::Rot2, pos2, vec2};

/// The most panes shown at once: past four, each conversation is too narrow to read.
pub const MOST: usize = 4;
/// A pane's head: the dot, the title, ×; taken to move the pane.
const HEAD: f32 = 30.0;
/// How long the panes take to move to a new layout.
const MOVE: f32 = 0.24;

/// The panes, as cuts of the room in two.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// A pane, showing the conversation of this tab id.
    Leaf(u64),
    /// `a` left of `b` (`across`) or above it; `ratio` is `a`'s share.
    Split { across: bool, ratio: f32, a: Box<Node>, b: Box<Node> },
}

/// The least a pane gets where the room allows: a conversation's composer fits, a page's bar too.
const MIN_W: f32 = 340.0;
const MIN_H: f32 = 220.0;

impl Node {
    /// The least room for every pane in it: MIN_W across and MIN_H down each.
    fn least(&self) -> Vec2 {
        match self {
            Node::Leaf(_) => vec2(MIN_W, MIN_H),
            Node::Split { across, a, b, .. } => {
                let (a, b) = (a.least(), b.least());
                if *across { vec2(a.x + b.x, a.y.max(b.y)) } else { vec2(a.x.max(b.x), a.y + b.y) }
            }
        }
    }

    /// Each pane at least MIN_W across and MIN_H down in `room` (shared alike where even that does not fit).
    fn fit(&mut self, room: Vec2) {
        if let Node::Split { across, ratio, a, b } = self {
            let (la, lb) = (a.least(), b.least());
            let (span, la, lb) = if *across { (room.x, la.x, lb.x) } else { (room.y, la.y, lb.y) };
            *ratio = if la + lb > span { la / (la + lb) } else { ratio.min(1.0 - lb / span).max(la / span) };
            let (ra, rb) = if *across {
                (vec2(room.x * *ratio, room.y), vec2(room.x * (1.0 - *ratio), room.y))
            } else {
                (vec2(room.x, room.y * *ratio), vec2(room.x, room.y * (1.0 - *ratio)))
            };
            a.fit(ra);
            b.fit(rb);
        }
    }

    /// Whether `room` is too small for this layout's panes side by side or above one another.
    fn cramped(&self, room: Vec2) -> bool {
        let least = self.least() * 0.8;
        matches!(self, Node::Split { .. }) && (room.x < least.x || room.y < least.y)
    }
}

/// Where on a pane something is dropped: an edge opens it there, the middle takes the pane's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Left,
    Right,
    Top,
    Bottom,
    Middle,
}

impl Node {
    fn split(across: bool, ratio: f32, a: Node, b: Node) -> Node {
        Node::Split { across, ratio, a: Box::new(a), b: Box::new(b) }
    }

    /// The conversations shown, left to right and top to bottom.
    pub fn leaves(&self) -> Vec<u64> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect(&self, out: &mut Vec<u64>) {
        match self {
            Node::Leaf(id) => out.push(*id),
            Node::Split { a, b, .. } => {
                a.collect(out);
                b.collect(out);
            }
        }
    }

    pub fn contains(&self, id: u64) -> bool {
        self.leaves().contains(&id)
    }

    /// Without `id`'s pane: its neighbour takes its room. None when it was the only one.
    pub fn without(self, id: u64) -> Option<Node> {
        match self {
            Node::Leaf(x) => (x != id).then_some(Node::Leaf(x)),
            Node::Split { across, ratio, a, b } => match (a.without(id), b.without(id)) {
                (Some(a), Some(b)) => Some(Node::split(across, ratio, a, b)),
                (Some(n), None) | (None, Some(n)) => Some(n),
                (None, None) => None,
            },
        }
    }

    fn map(&mut self, f: &impl Fn(u64) -> u64) {
        match self {
            Node::Leaf(id) => *id = f(*id),
            Node::Split { a, b, .. } => {
                a.map(f);
                b.map(f);
            }
        }
    }

    /// `to` shown where `from` was.
    pub fn replace(&mut self, from: u64, to: u64) {
        self.map(&|id| if id == from { to } else { id });
    }

    /// The two conversations change panes.
    pub fn swap(&mut self, x: u64, y: u64) {
        self.map(&|id| {
            if id == x {
                y
            } else if id == y {
                x
            } else {
                id
            }
        });
    }

    /// `id` opened beside `on`, on its `zone` side, sharing its room.
    fn open_at(&mut self, on: u64, zone: Zone, id: u64) {
        match self {
            Node::Leaf(x) if *x == on => {
                let (across, first) = match zone {
                    Zone::Left => (true, true),
                    Zone::Right => (true, false),
                    Zone::Top => (false, true),
                    Zone::Bottom | Zone::Middle => (false, false),
                };
                let (a, b) = if first { (id, on) } else { (on, id) };
                *self = Node::split(across, 0.5, Node::Leaf(a), Node::Leaf(b));
            }
            Node::Leaf(_) => {}
            Node::Split { a, b, .. } => {
                a.open_at(on, zone, id);
                b.open_at(on, zone, id);
            }
        }
    }

    /// The panes once `id` (shown already or not) is dropped on `on`'s pane at `zone`. As they are when that changes
    /// nothing or would make a fifth pane.
    pub fn dropped(&self, id: u64, on: u64, zone: Zone) -> Node {
        if id == on || !self.contains(on) {
            return self.clone();
        }
        let mut out = self.clone();
        if zone == Zone::Middle {
            if out.contains(id) {
                out.swap(id, on);
            } else {
                out.replace(on, id);
            }
            return out;
        }
        let Some(mut out) = out.without(id) else { return self.clone() };
        if out.leaves().len() >= MOST {
            return self.clone();
        }
        out.open_at(on, zone, id);
        out
    }

    /// Each pane's part of `room`.
    pub fn shares(&self, room: Rect, out: &mut Vec<(u64, Rect)>) {
        match self {
            Node::Leaf(id) => out.push((*id, room)),
            Node::Split { across, ratio, a, b } => {
                let (ra, rb) = cut(room, *across, *ratio);
                a.shares(ra, out);
                b.shares(rb, out);
            }
        }
    }

    /// The lines between panes: the path to their cut (false: `a`, true: `b`), its room, and whether it is upright.
    fn cuts(&self, room: Rect, path: &mut Vec<bool>, out: &mut Vec<(Vec<bool>, Rect, bool, f32)>) {
        if let Node::Split { across, ratio, a, b } = self {
            out.push((path.clone(), room, *across, *ratio));
            let (ra, rb) = cut(room, *across, *ratio);
            path.push(false);
            a.cuts(ra, path, out);
            path.pop();
            path.push(true);
            b.cuts(rb, path, out);
            path.pop();
        }
    }

    fn set_ratio(&mut self, path: &[bool], to: f32) {
        match (self, path.split_first()) {
            (Node::Split { ratio, .. }, None) => *ratio = to,
            (Node::Split { a, b, .. }, Some((&right, rest))) => (if right { b } else { a }).set_ratio(rest, to),
            (Node::Leaf(_), _) => {}
        }
    }

    /// The arrangement alone, not who is where nor the shares: what a preset is compared on.
    fn shape(&self) -> String {
        match self {
            Node::Leaf(_) => "o".into(),
            Node::Split { across, a, b, .. } => format!("({}{}{})", if *across { '|' } else { '-' }, a.shape(), b.shape()),
        }
    }
}

fn cut(room: Rect, across: bool, ratio: f32) -> (Rect, Rect) {
    if across {
        let x = room.left() + room.width() * ratio;
        (room.with_max_x(x), room.with_min_x(x))
    } else {
        let y = room.top() + room.height() * ratio;
        (room.with_max_y(y), room.with_min_y(y))
    }
}

/// Which part of `pane` the point `p` is over: an edge near it, the middle farther in.
pub fn zone(pane: Rect, p: Pos2) -> Zone {
    let u = (p.x - pane.left()) / pane.width().max(1.0);
    let v = (p.y - pane.top()) / pane.height().max(1.0);
    let edges = [(u, Zone::Left), (1.0 - u, Zone::Right), (v, Zone::Top), (1.0 - v, Zone::Bottom)];
    let (near, edge) = edges.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).expect("four edges");
    if near < 0.28 { edge } else { Zone::Middle }
}

/// The layouts offered in the head's menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    One,
    Columns,
    Rows,
    OneAndTwo,
    Four,
}

impl Preset {
    pub const ALL: [Preset; 5] = [Preset::One, Preset::Columns, Preset::Rows, Preset::OneAndTwo, Preset::Four];

    pub fn count(self) -> usize {
        match self {
            Preset::One => 1,
            Preset::Columns | Preset::Rows => 2,
            Preset::OneAndTwo => 3,
            Preset::Four => 4,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Preset::One => "One conversation",
            Preset::Columns => "Side by side",
            Preset::Rows => "One above the other",
            Preset::OneAndTwo => "One large, two stacked",
            Preset::Four => "Four",
        }
    }

    fn icon(self) -> icons::Icon {
        match self {
            Preset::One => icons::SQUARE,
            Preset::Columns => icons::COLUMNS_2,
            Preset::Rows => icons::ROWS_2,
            Preset::OneAndTwo => icons::LAYOUT_PANEL_LEFT,
            Preset::Four => icons::LAYOUT_GRID,
        }
    }

    /// The layout with `ids` in it, in order; `ids` holds `count()` of them at least.
    pub fn build(self, ids: &[u64]) -> Node {
        let leaf = |i: usize| Node::Leaf(ids[i]);
        match self {
            Preset::One => leaf(0),
            Preset::Columns => Node::split(true, 0.5, leaf(0), leaf(1)),
            Preset::Rows => Node::split(false, 0.5, leaf(0), leaf(1)),
            Preset::OneAndTwo => Node::split(true, 0.55, leaf(0), Node::split(false, 0.5, leaf(1), leaf(2))),
            Preset::Four => Node::split(false, 0.5, Node::split(true, 0.5, leaf(0), leaf(1)), Node::split(true, 0.5, leaf(2), leaf(3))),
        }
    }
}

/// Something taken by the pointer: it follows a little behind, as if held, and leans the way it is pulled.
pub struct Ghost {
    /// Its top left corner, now.
    pos: Pos2,
    pub size: Vec2,
    /// Where the pointer holds it, from its top left corner.
    grab: Vec2,
    /// Its lean, in radians, clockwise.
    tilt: f32,
    /// Let go: when, and where it settles.
    dropped: Option<(f64, Pos2)>,
}

/// How long a let-go ghost takes to settle and fade.
const SETTLE: f32 = motion::MOVE;

impl Ghost {
    /// Taken from `from` at `pointer`, drawn `size` big and held at the same place in proportion.
    pub fn lift(from: Rect, pointer: Pos2, size: Vec2) -> Self {
        let at = ((pointer - from.min) / from.size().max(Vec2::splat(1.0))).clamp(Vec2::ZERO, Vec2::splat(1.0));
        let grab = at * size;
        Self { pos: pointer - grab, size, grab, tilt: 0.0, dropped: None }
    }

    pub fn rect(&self) -> Rect {
        Rect::from_min_size(self.pos, self.size)
    }

    pub fn is_dropped(&self) -> bool {
        self.dropped.is_some()
    }

    /// Let go: it slides to `to` (its top left corner) as it fades.
    pub fn drop_at(&mut self, ctx: &egui::Context, to: Pos2) {
        if self.dropped.is_none() {
            self.dropped = Some((ctx.input(|i| i.time), to));
        }
    }

    /// One frame on: toward the pointer (`pointer`), or where it settles. Its opacity, or None once gone.
    pub fn step(&mut self, ctx: &egui::Context, pointer: Option<Pos2>) -> Option<f32> {
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.clamp(0.001, 0.05)));
        let (target, alpha) = match self.dropped {
            Some((since, to)) => {
                let p = ((now - since) as f32 / motion::length(SETTLE).max(1e-3)).clamp(0.0, 1.0);
                if p >= 1.0 || motion::reduced() {
                    return None;
                }
                (to, 1.0 - motion::eased(p))
            }
            None => (pointer.map_or(self.pos, |p| p - self.grab), 1.0),
        };
        ctx.request_repaint();
        if motion::reduced() {
            self.pos = target;
            self.tilt = 0.0;
            return Some(alpha);
        }
        // Critically damped toward the target: quick, never past it.
        let k = 1.0 - (-dt * 22.0).exp();
        let step = (target - self.pos) * k;
        self.pos += step;
        // Pulled sideways, it leans that way, up to 4 degrees; still, it rights itself.
        let lean = (step.x / dt / 2400.0).clamp(-1.0, 1.0) * 0.07;
        self.tilt += (lean - self.tilt) * (1.0 - (-dt * 12.0).exp());
        Some(alpha)
    }

    /// Its card, lifted (a shadow under it) and leaning, on top of everything; `content` draws on it with the same
    /// lean.
    pub fn paint(&self, ctx: &egui::Context, alpha: f32, content: impl FnOnce(&egui::Painter, &Turn)) {
        let mut painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::NULL.with("pier lift")));
        painter.set_opacity(alpha);
        let t = style::Theme::of(ctx.global_style().visuals.dark_mode);
        let rect = self.rect();
        let turn = Turn { center: rect.center(), rot: Rot2::from_angle(self.tilt) };
        let r = 8.0;
        for (grow, down, a) in [(10.0, 10.0, 0.05), (5.0, 6.0, 0.08), (1.5, 2.0, 0.12)] {
            let shadow = rect.expand(grow).translate(vec2(0.0, down));
            painter.add(turn.card(shadow, r + grow, egui::Color32::from_black_alpha((a * 255.0) as u8), egui::Stroke::NONE));
        }
        let fill = t.card.to_opaque();
        painter.add(turn.card(rect, r, fill, egui::Stroke::new(1.0, t.tint(t.accent, 0.6))));
        content(&painter, &turn);
    }
}

/// A lean about a center: what is drawn on a ghost turns with it.
pub struct Turn {
    pub center: Pos2,
    rot: Rot2,
}

impl Turn {
    pub fn at(&self, p: Pos2) -> Pos2 {
        self.center + self.rot * (p - self.center)
    }

    /// A rounded rectangle, turned.
    pub fn card(&self, rect: Rect, radius: f32, fill: egui::Color32, stroke: egui::Stroke) -> egui::Shape {
        let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
        let mut points = Vec::with_capacity(28);
        let corners = [
            (pos2(rect.right() - radius, rect.top() + radius), -90.0_f32),
            (pos2(rect.right() - radius, rect.bottom() - radius), 0.0),
            (pos2(rect.left() + radius, rect.bottom() - radius), 90.0),
            (pos2(rect.left() + radius, rect.top() + radius), 180.0),
        ];
        for (c, start) in corners {
            for i in 0..=6 {
                let a = (start + 90.0 * i as f32 / 6.0).to_radians();
                points.push(self.at(c + vec2(a.cos(), a.sin()) * radius));
            }
        }
        egui::Shape::convex_polygon(points, fill, stroke)
    }

    /// `galley` with its top left corner at `at`, turned.
    pub fn text(&self, painter: &egui::Painter, galley: std::sync::Arc<egui::Galley>, at: Pos2, color: egui::Color32) {
        let shape = egui::epaint::TextShape::new(self.at(at), galley, color).with_angle(self.rot.angle());
        painter.add(shape);
    }
}

/// A conversation taken by the pointer, from its tab or its pane's head.
pub struct Lift {
    pub tab: u64,
    pub title: String,
    pub ghost: Ghost,
}

/// The conversation's card that follows the pointer: its title, and lines for its messages.
fn paint_conversation(ctx: &egui::Context, lift: &Lift, alpha: f32) {
    let t = style::Theme::of(ctx.global_style().visuals.dark_mode);
    let rect = lift.ghost.rect();
    lift.ghost.paint(ctx, alpha, |painter, turn| {
        let font = egui::FontId::proportional(13.0);
        let room = rect.width() - 40.0;
        let mut job = egui::text::LayoutJob::single_section(lift.title.clone(), egui::TextFormat::simple(font, t.fg));
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let galley = painter.layout_job(job);
        let row = rect.top() + 15.0;
        painter.add(turn.card(Rect::from_center_size(pos2(rect.left() + 16.0, row), Vec2::splat(6.0)), 3.0, t.accent, egui::Stroke::NONE));
        turn.text(painter, galley.clone(), pos2(rect.left() + 26.0, row - galley.size().y / 2.0), t.fg);
        let line = |y: f32, from: f32, to: f32| {
            let r = Rect::from_min_max(pos2(rect.left() + rect.width() * from, y), pos2(rect.left() + rect.width() * to, y + 6.0));
            painter.add(turn.card(r, 3.0, t.wash(0.10), egui::Stroke::NONE));
        };
        let mut y = rect.top() + 36.0;
        for (from, to) in [(0.55, 0.92), (0.08, 0.80), (0.08, 0.66), (0.08, 0.74), (0.55, 0.92), (0.08, 0.70)] {
            if y + 6.0 > rect.bottom() - 10.0 {
                break;
            }
            line(y, from, to);
            y += 16.0;
        }
    });
}

/// A pane's part of the window: its share of `room`, a hairline's gap off its right and bottom unless at the edge.
fn on_screen(room: Rect, share: Rect) -> Rect {
    let x = |f: f32| (room.left() + room.width() * f).round();
    let y = |f: f32| (room.top() + room.height() * f).round();
    let right = if share.max.x < 0.999 { x(share.max.x) - 1.0 } else { room.right() };
    let bottom = if share.max.y < 0.999 { y(share.max.y) - 1.0 } else { room.bottom() };
    Rect::from_min_max(pos2(x(share.min.x), y(share.min.y)), pos2(right, bottom))
}

/// The id of the line, dragged to resize, of the cut at `path`.
fn cut_id(path: &[bool]) -> egui::Id {
    egui::Id::NULL.with(("pane cut", path.to_vec()))
}

/// A pane's share as it moves to `to` over `secs`.
fn glided(ctx: &egui::Context, id: u64, to: Rect, secs: f32) -> Rect {
    let g = |k: &str, v: f32| motion::glide(ctx, egui::Id::NULL.with(("pane share", id, k)), v, secs);
    Rect::from_min_max(pos2(g("x0", to.min.x), g("y0", to.min.y)), pos2(g("x1", to.max.x), g("y1", to.max.y)))
}

/// A new pane comes in from the edge it is against, as the others make room: from nothing there, so no two panes
/// ever overlap on the way. Not against an edge (or alone): it lands.
fn arrive(ctx: &egui::Context, id: u64, to: Rect) {
    let (left, right) = (to.min.x <= 0.001, to.max.x >= 0.999);
    let (top, bottom) = (to.min.y <= 0.001, to.max.y >= 0.999);
    let mut from = to;
    if right && !left {
        from.min.x = 1.0;
    } else if left && !right {
        from.max.x = 0.0;
    } else if bottom && !top {
        from.min.y = 1.0;
    } else if top && !bottom {
        from.max.y = 0.0;
    } else {
        return land(ctx, id);
    }
    for (k, v) in [("x0", from.min.x), ("y0", from.min.y), ("x1", from.max.x), ("y1", from.max.y)] {
        motion::place(ctx, egui::Id::NULL.with(("pane share", id, k)), v);
    }
}

/// Lands a pane's share where it is going, with no move: it was not in sight.
fn land(ctx: &egui::Context, id: u64) {
    for k in ["x0", "y0", "x1", "y1"] {
        motion::land(ctx, egui::Id::NULL.with(("pane share", id, k)));
    }
}

const UNIT: Rect = Rect { min: Pos2::ZERO, max: pos2(1.0, 1.0) };

impl PierApp {
    /// The panes as they are: the one chosen, else the active conversation alone.
    pub(super) fn layout(&self) -> Node {
        let active = self.ws.tabs.get(self.ws.active).map_or(0, |t| t.id);
        self.panes.clone().unwrap_or(Node::Leaf(active))
    }

    /// Keeps the panes to open conversations, and the active one among them: chosen from the tabs, it takes the place
    /// of the pane that was active.
    fn sync_panes(&mut self) {
        let Some(mut node) = self.panes.take() else { return };
        for id in node.leaves() {
            if !self.is_conversation(id) && self.file_index(id).is_none() && self.browsers.index(id).is_none() {
                match node.without(id) {
                    Some(n) => node = n,
                    None => return,
                }
            }
        }
        let Some(active) = self.ws.tabs.get(self.ws.active).map(|t| t.id) else { return };
        if !node.contains(active) {
            if node.contains(self.pane_focus) {
                node.replace(self.pane_focus, active);
            } else if let Some(i) = node.leaves().iter().find_map(|&id| self.ws.tabs.iter().position(|t| t.id == id)) {
                // The active pane's conversation was closed: the first conversation shown is active now.
                self.ws.active = i;
            } else if node.leaves().len() < MOST {
                // Files alone: the active conversation comes back beside them.
                node = Node::split(true, 0.5, Node::Leaf(active), node);
            } else {
                node.replace(node.leaves()[0], active);
            }
        }
        self.pane_focus = self.ws.tabs[self.ws.active].id;
        if node.leaves().len() > 1 {
            self.panes = Some(node);
        }
    }

    /// `id`, from a tab's menu, opened on `zone` of the active pane.
    pub(super) fn open_in_pane(&mut self, id: u64, zone: Zone) {
        let base = self.layout();
        self.panes = Some(base.dropped(id, self.pane_focus_id(), zone));
        self.uncover();
        self.show_lone(id);
    }

    /// The pane to show when there is room for one only: the one asked for last.
    pub(super) fn show_lone(&mut self, id: u64) {
        self.lone = Some((id, self.pane_focus_id()));
    }

    /// A browser tab shown: beside the active conversation, on its right (in the last pane when four show already).
    pub(super) fn show_browser(&mut self, id: u64) {
        self.uncover();
        self.show_lone(id);
        if self.ws.tabs.is_empty() || self.in_pane(id) {
            return;
        }
        self.open_in_pane(id, Zone::Right);
        if !self.in_pane(id) {
            let mut node = self.layout();
            let active = self.pane_focus_id();
            if let Some(&last) = node.leaves().iter().rev().find(|&&l| l != active) {
                node.replace(last, id);
                self.panes = Some(node);
            }
        }
    }

    /// Pi asked for the browser: its tab is there, and what the user is on stays. The pane opens in `show_panes`.
    pub(super) fn browser_for_pi(&mut self) {
        if self.ws.tabs.is_empty() {
            return;
        }
        let page = self.browsers.open_for_pi();
        self.browser_due = self.ws.tabs.iter().find(|t| super::browser::driving(t)).map(|t| (t.id, page));
    }

    /// A new browser tab, beside the active conversation, its address field ready to type in.
    pub(super) fn new_browser(&mut self, ctx: &egui::Context) {
        let id = self.browsers.open("");
        ctx.memory_mut(|m| m.request_focus(super::browser::address_id(id)));
        self.show_browser(id);
    }

    pub(super) fn close_browser(&mut self, id: u64) {
        self.close_pane(id);
        self.browsers.close(id);
    }

    /// `id`'s pane closed, its neighbour taking the room.
    pub(super) fn close_pane(&mut self, id: u64) {
        self.panes = self.panes.take().and_then(|n| n.without(id));
    }

    /// What can be shown in a pane: the conversations, then the open files.
    fn choices(&self, visuals: &egui::Visuals) -> Vec<Shown> {
        let talks = self.ws.tabs.iter().map(|t| Shown {
            id: t.id,
            title: t.title(),
            icon: icons::MESSAGE_SQUARE,
            dot: Some(status_bar::state_style(t.t.state(), visuals).1),
        });
        let files = self.files.iter().map(|f| Shown {
            id: file_id(&f.path),
            title: f.name(),
            icon: super::files_view::file_icon(&f.path),
            dot: None,
        });
        let pages = self.browsers.pages.iter().map(|p| Shown { id: p.id, title: p.title(), icon: icons::GLOBE, dot: None });
        talks.chain(files).chain(pages).collect()
    }

    fn is_conversation(&self, id: u64) -> bool {
        self.ws.tabs.iter().any(|t| t.id == id)
    }

    fn file_index(&self, id: u64) -> Option<usize> {
        self.files.iter().position(|f| file_id(&f.path) == id)
    }

    /// Makes the conversation `id` the active one, in its pane; a file or a page leaves things as they are.
    fn focus_tab(&mut self, id: u64) {
        if let Some(i) = self.ws.tabs.iter().position(|t| t.id == id) {
            self.ws.active = i;
            self.pane_focus = id;
        }
    }

    fn pane_focus_id(&self) -> u64 {
        self.ws.tabs.get(self.ws.active).map_or(0, |t| t.id)
    }

    /// Whether `id` shows in a pane beside others.
    pub(super) fn in_pane(&self, id: u64) -> bool {
        self.panes.as_ref().is_some_and(|n| n.contains(id))
    }

    /// The count of panes shown.
    pub(super) fn pane_count(&self) -> usize {
        self.panes.as_ref().map_or(1, |n| n.leaves().len())
    }

    /// A conversation's tab taken by the pointer.
    pub(super) fn lift_tab(&mut self, id: u64, title: String, from: Rect, pointer: Pos2) {
        let ghost = Ghost::lift(from, pointer, vec2(260.0, 150.0));
        self.lift = Some(Lift { tab: id, title, ghost });
    }

    /// The layout menu, in the head: the presets, with the conversations shown first.
    pub(super) fn layout_menu(&mut self, ui: &mut egui::Ui) {
        let t = style::theme(ui);
        let button = egui::Button::image(style::image(icons::LAYOUT_GRID, 16.0).tint(t.dim).alt_text("Layout"))
            .frame_when_inactive(false)
            .min_size(egui::vec2(28.0, 28.0));
        ui.spacing_mut().button_padding = egui::vec2(6.0, 6.0);
        let shape = self.layout().shape();
        let mut chosen = None;
        let (response, _) = menu::show(ui, button, |ui| {
            ui.set_min_width(240.0);
            menu::heading(ui, "Layout");
            for preset in Preset::ALL.into_iter().filter(|p| p.count() <= self.ws.tabs.len()) {
                let on = preset.build(&[0, 0, 0, 0]).shape() == shape;
                if menu::Item::new(preset.label()).icon(preset.icon()).chosen(on).show(ui).clicked() {
                    chosen = Some(preset);
                    ui.close();
                }
            }
            menu::separator(ui);
            menu::note(ui, "Drag a tab onto a conversation: to an edge to open it there, to the middle to swap.");
        });
        response.tip("Layout");
        if let Some(preset) = chosen {
            // The active conversation first (the large pane), then those shown, then the other tabs in order.
            let active = self.pane_focus_id();
            let mut ids = vec![active];
            ids.extend(self.layout().leaves().into_iter().filter(|&id| id != active));
            let n = self.ws.tabs.len();
            ids.extend((1..n).map(|k| self.ws.tabs[(self.ws.active + k) % n].id).filter(|id| !ids.contains(id)).collect::<Vec<_>>());
            self.panes = Some(preset.build(&ids));
            self.uncover();
        }
    }

    /// The conversations in their panes, and what is being moved between them.
    pub(super) fn show_panes(&mut self, ui: &mut egui::Ui) {
        self.sync_panes();
        let active = self.pane_focus_id();
        if let Some((_, page)) = self.browser_due.take_if(|(conversation, _)| *conversation == active)
            && self.browsers.index(page).is_some()
            && !self.in_pane(page)
        {
            // Four panes stay as they are: the page then waits in its tab.
            self.panes = Some(self.layout().dropped(page, active, Zone::Right));
        }
        let ctx = ui.ctx().clone();
        let room = ui.available_rect_before_wrap();
        let base = self.layout();
        let mut shares = Vec::new();
        base.shares(UNIT, &mut shares);
        let (pointer, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        // Where the conversation held would land: the pane under the pointer and its part.
        let held = self.lift.as_ref().filter(|l| !l.ghost.is_dropped()).map(|l| l.tab);
        let mut plan = None;
        if let (Some(id), Some(p)) = (held, pointer)
            && room.contains(p)
            && let Some((on, pane)) = shares.iter().map(|(on, s)| (*on, on_screen(room, *s))).find(|(_, r)| r.contains(p))
        {
            let after = base.dropped(id, on, zone(pane, p));
            // A conversation stays in sight: files go beside one.
            if after != base && after.leaves().iter().any(|&x| self.is_conversation(x)) {
                plan = Some(after);
            }
        }
        if let (Some(id), false) = (held, down) {
            // Let go: over a pane, it lands there; anywhere else, nothing moves.
            if let Some(after) = plan.take() {
                let mut landed = Vec::new();
                after.shares(UNIT, &mut landed);
                let to = landed.iter().find(|(x, _)| *x == id).map(|(_, s)| on_screen(room, *s));
                self.focus_tab(id);
                self.panes = Some(after);
                if let (Some(lift), Some(to)) = (self.lift.as_mut(), to) {
                    let at = to.center() - lift.ghost.size / 2.0;
                    lift.ghost.drop_at(&ctx, at);
                }
                self.sync_panes();
            }
        }
        let mut shown = plan.clone().unwrap_or_else(|| self.layout());
        // Too little room for the panes side by side: one alone (the last asked for, else the active one), its head
        // still there to choose another; the others wait in their tabs too.
        let heads = shown.leaves().len() > 1;
        let cramped = plan.is_none() && shown.cramped(room.size());
        if cramped {
            let leaves = shown.leaves();
            let active = self.pane_focus_id();
            // An approval shows on its conversation only: it comes back in front while one waits.
            let waits = self.ws.active_tab().is_some_and(|t| !t.t.approvals().is_empty());
            let asked = self.lone.filter(|(id, when)| !waits && *when == active && leaves.contains(id)).map(|(id, _)| id);
            shown = Node::Leaf(asked.unwrap_or(if leaves.contains(&active) { active } else { leaves[0] }));
        }
        shown.fit(room.size());
        let many = shown.leaves().len() > 1;
        let mut cuts = Vec::new();
        shown.cuts(UNIT, &mut Vec::new(), &mut cuts);
        let resizing = cuts.iter().any(|(path, ..)| ctx.is_being_dragged(cut_id(path)));
        let secs = if resizing { 0.0 } else { MOVE };
        let mut placed = Vec::new();
        shown.shares(UNIT, &mut placed);
        let seen: Vec<u64> = ctx.data_mut(|d| d.get_temp(egui::Id::NULL.with("panes seen")).unwrap_or_default());
        // Another conversation in the only pane: its text fades in, the composer stays put.
        if let ([was], [(now, _)]) = (seen.as_slice(), placed.as_slice())
            && was != now
        {
            motion::place(&ctx, super::transcript_view::fade_id(*now), 0.0);
        }
        let t = style::theme(ui);
        let active = self.pane_focus_id();
        let hovered = pointer
            .and_then(|p| placed.iter().find(|(_, s)| on_screen(room, *s).contains(p)))
            .map(|(id, _)| *id)
            .filter(|&id| self.is_conversation(id) || self.file_index(id).is_some());
        let choices = self.choices(ui.visuals());
        super::search::keys_to(&ctx, if many { hovered.or(Some(active)) } else { None });
        let talks = self.layout().leaves().into_iter().filter(|&id| self.is_conversation(id)).count();
        let (mut focus, mut close, mut choose, mut lift, mut compared) = (None, None, None, None, None);
        // The keyboard went on to another conversation's editor (Tab): what the keys do is that one's. Seen at the frame
        // after: egui moves the focus while it draws.
        let typing = ctx.memory(|m| m.focused()).and_then(|f| placed.iter().map(|p| p.0).find(|&id| super::composer::editor_id(id) == f));
        let typing_id = egui::Id::NULL.with("pane typed in");
        if ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<Option<u64>>(typing_id), typing)) != typing {
            focus = typing;
        }
        let rects: Vec<Rect> = placed
            .iter()
            .map(|(id, share)| {
                if !seen.contains(id) {
                    // Panes were in sight: this one comes in beside them. None (Pier opening): it is just there.
                    if seen.is_empty() || resizing {
                        land(&ctx, *id);
                    } else {
                        arrive(&ctx, *id, *share);
                    }
                }
                on_screen(room, glided(&ctx, *id, *share, secs))
            })
            .collect();
        // While panes move, a page (a window over Pier's) would sit where its pane is going, over the others: it shows
        // once they are in place.
        let moving = placed.iter().zip(&rects).any(|((_, share), r)| {
            let to = on_screen(room, *share);
            (r.min - to.min).length() > 0.5 || (r.max - to.max).length() > 0.5
        });
        for ((id, _), rect) in placed.iter().zip(rects.iter().copied()) {
            if rect.right() < room.right() - 0.5 {
                ui.painter().vline(rect.right() + 0.5, rect.y_range(), egui::Stroke::new(1.0, t.line));
            }
            if rect.bottom() < room.bottom() - 0.5 {
                ui.painter().hline(rect.x_range(), rect.bottom() + 0.5, egui::Stroke::new(1.0, t.line));
            }
            // The one held, while it would land here: its place, lit.
            if held == Some(*id) && plan.is_some() {
                let slot = rect.shrink(6.0);
                ui.painter().rect(
                    slot,
                    style::radius(ui),
                    t.tint(t.accent, 0.10),
                    egui::Stroke::new(1.5, t.tint(t.accent, 0.7)),
                    egui::StrokeKind::Inside,
                );
                continue;
            }
            let Some(me) = choices.iter().find(|c| c.id == *id) else { continue };
            let talk = self.ws.tabs.iter().position(|t| t.id == *id);
            if talk.is_some()
                && ui.input(|inp| inp.pointer.primary_pressed())
                // On the pane itself, not on a menu or a question over it.
                && pointer.is_some_and(|p| rect.contains(p) && ctx.layer_id_at(p).is_none_or(|l| l == ui.layer_id()))
            {
                focus = Some(*id);
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt(("pane", *id)), |ui| {
                ui.shrink_clip_rect(rect);
                // The one held stays behind, faint, until it lands.
                if held == Some(*id) {
                    ui.set_opacity(0.35);
                }
                if heads {
                    // Closing the only conversation would bring it back at once: a conversation stays in sight.
                    let closable = talk.is_none() || talks > 1;
                    match pane_head(ui, me, *id == active, closable, &choices) {
                        Head::Close => close = Some(*id),
                        Head::Choose(to) => choose = Some((*id, to)),
                        Head::Lift(from, at) => lift = Some((*id, from, at)),
                        Head::None => {}
                    }
                }
                if let Some(i) = talk {
                    if let Some(pick) = super::compare::bar(ui, &self.compared, &self.ws, &self.files, *id, |id| self.in_pane(id)) {
                        compared = Some(pick);
                    }
                    PierApp::conversation(&mut self.ws.tabs[i], ui, &self.settings, i == self.ws.active, &mut self.schedule);
                } else if let Some(j) = self.file_index(*id) {
                    // Pi's changes to it, from a conversation in its folder (the active one first).
                    let folder = self.files[j].folder.clone();
                    let tab = self
                        .ws
                        .tabs
                        .get(self.ws.active)
                        .filter(|t| pier::recent::same(&t.folder, &folder))
                        .or_else(|| self.ws.tabs.iter().find(|t| pier::recent::same(&t.folder, &folder)));
                    let diffs = tab.map(|t| super::files_view::pi_diffs(t.t.entries(), &t.folder, &self.files[j].path)).unwrap_or_default();
                    // Escape does not close it here: Escape is the other panes' too; its × does.
                    super::files_view::show(&mut self.files[j], ui, &diffs, false);
                } else if let Some(k) = self.browsers.index(*id) {
                    // Pi drives every page of the browser: the band shows on each.
                    let driver = self.ws.tabs.iter().position(super::browser::driving).or_else(|| {
                        // Paused, Pi may do something else meanwhile: the way to go on stays.
                        self.ws.tabs.iter().position(|t| super::browser::paused() && t.t.state().is_running())
                    });
                    let title = driver.map(|i| self.ws.tabs[i].title());
                    match super::browser::show(&mut self.browsers.pages[k], ui, title.as_deref(), !moving) {
                        super::browser::Asked::Stop => {
                            if let Some(i) = driver {
                                self.ws.tabs[i].stop();
                            }
                        }
                        super::browser::Asked::Pause(on) => super::browser::pause(on),
                        super::browser::Asked::Tell(words) => {
                            let tab = &mut self.ws.tabs[self.ws.active];
                            if !tab.input.is_empty() && !tab.input.ends_with('\n') {
                                tab.input.push('\n');
                            }
                            let editor = super::composer::editor_id(tab.id);
                            super::composer::type_in(tab, ui, editor, &words);
                            self.lone = None; // the message box in sight
                        }
                        super::browser::Asked::Nothing => {}
                    }
                }
            });
        }
        ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("panes seen"), placed.iter().map(|(id, _)| *id).collect::<Vec<u64>>()));
        if held.is_none() {
            self.resize_cuts(ui, room, &cuts);
        }
        if let Some(id) = focus {
            self.focus_tab(id);
        }
        if let Some(pick) = compared {
            self.compared(&ctx, pick);
        }
        if let Some((_, to)) = choose
            && cramped
            && self.in_pane(to)
        {
            self.focus_tab(to);
            self.show_lone(to);
        } else if let Some((id, to)) = choose {
            if let Some(panes) = self.panes.as_mut() {
                if panes.contains(to) { panes.swap(id, to) } else { panes.replace(id, to) }
            }
            self.focus_tab(to);
            self.sync_panes();
            if cramped {
                self.show_lone(to);
            }
        }
        if let Some(id) = close {
            self.close_pane(id);
        }
        if let Some((id, from, at)) = lift
            && let Some(me) = choices.iter().find(|c| c.id == id)
        {
            let size = (from.size() * 0.5).clamp(vec2(220.0, 130.0), vec2(380.0, 260.0));
            self.lift = Some(Lift { tab: id, title: me.title.clone(), ghost: Ghost::lift(from, at, size) });
        }
    }

    /// The lines between panes move with the pointer.
    fn resize_cuts(&mut self, ui: &egui::Ui, room: Rect, cuts: &[(Vec<bool>, Rect, bool, f32)]) {
        for (path, node, across, ratio) in cuts {
            let node = on_screen(room, *node);
            let handle = if *across {
                let x = node.left() + node.width() * ratio;
                Rect::from_x_y_ranges(x - 4.0..=x + 3.0, node.y_range())
            } else {
                let y = node.top() + node.height() * ratio;
                Rect::from_x_y_ranges(node.x_range(), y - 4.0..=y + 3.0)
            };
            let r = ui.interact(handle, cut_id(path), egui::Sense::DRAG);
            let icon = if *across { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
            if r.hovered() || r.dragged() {
                ui.ctx().set_cursor_icon(icon);
            }
            if r.dragged()
                && let Some(p) = r.interact_pointer_pos()
                && let Some(panes) = self.panes.as_mut()
            {
                let to = if *across { (p.x - node.left()) / node.width() } else { (p.y - node.top()) / node.height() };
                // Each side keeps room for a conversation's composer.
                let (span, least) = if *across { (node.width(), MIN_W) } else { (node.height(), MIN_H) };
                let least = (least / span.max(1.0)).clamp(0.2, 0.5);
                panes.set_ratio(path, to.clamp(least, 1.0 - least));
            }
        }
    }

    /// Once a frame, after everything: the conversation held follows the pointer; let go anywhere but on a pane, it
    /// fades where it is.
    pub(super) fn drive_lift(&mut self, ctx: &egui::Context) {
        let Some(lift) = self.lift.as_mut() else { return };
        let (pointer, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        if !down && !lift.ghost.is_dropped() {
            let here = lift.ghost.rect().min;
            lift.ghost.drop_at(ctx, here);
        }
        if !lift.ghost.is_dropped() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        match lift.ghost.step(ctx, pointer) {
            Some(alpha) => paint_conversation(ctx, lift, alpha),
            None => self.lift = None,
        }
    }
}

enum Head {
    None,
    Close,
    Choose(u64),
    /// Taken by its head: the pane's rect and where the pointer held it.
    Lift(Rect, Pos2),
}

/// A pane's head: the state's dot, the title (a click lists the conversations to show here instead), and ×. Taken by
/// the pointer, it carries the pane away.
fn pane_head(ui: &mut egui::Ui, me: &Shown, active: bool, closable: bool, choices: &[Shown]) -> Head {
    let t = style::theme(ui);
    let pane = ui.max_rect();
    let (rect, head) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD), egui::Sense::click_and_drag());
    let close_rect = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(22.0, 22.0));
    let sense = if closable { egui::Sense::click() } else { egui::Sense::hover() };
    let close = ui.interact(close_rect, ui.make_persistent_id("pane close"), sense);
    head.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}, show something else here", me.title)));
    close.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, closable, format!("Close the pane of {}", me.title)));
    let lit = style::hover_fade(ui, &head, head.hovered() && !close.hovered());
    if lit > 0.0 {
        ui.painter().rect_filled(rect.shrink2(vec2(4.0, 2.0)), style::radius(ui), t.wash(0.04 * lit));
    }
    // A conversation's state as a dot; a file's icon.
    let left = rect.left() + 28.0;
    let room = close_rect.left() - 26.0 - left;
    let font = egui::TextStyle::Small.resolve(ui.style());
    let cut = if me.dot.is_none() { style::file_name } else { style::faded };
    let g = cut(ui, &me.title, font.clone(), if active { t.fg } else { t.dim }, room);
    let width = g.size().x.min(room);
    let cut = ui.painter().layout_no_wrap(me.title.clone(), font.clone(), t.fg).size().x > room;
    let middle = rect.center().y;
    ui.painter().galley(pos2(left, middle - g.size().y / 2.0), g, t.fg);
    let spot = pos2(rect.left() + 18.0, middle);
    match me.dot {
        Some(color) => {
            ui.painter().circle_filled(spot, 3.0, color);
        }
        None => style::paint_icon(ui, me.icon, Rect::from_center_size(spot, vec2(14.0, 14.0)), 13.0, t.dim),
    }
    let chevron = Rect::from_center_size(pos2(left + width + 10.0, middle), vec2(12.0, 12.0));
    style::paint_icon(ui, icons::CHEVRON_DOWN, chevron, 12.0, t.dim);
    style::focus_ring(ui, &head, rect.shrink2(vec2(4.0, 2.0)));
    if closable {
        if close.hovered() {
            ui.painter().rect_filled(close_rect, style::radius(ui), t.wash(0.10));
        }
        style::paint_icon(ui, icons::X, close_rect, 14.0, if close.hovered() { t.fg } else { t.dim });
        style::focus_ring(ui, &close, close_rect);
    }
    // The × lies on the head, which is under the pointer there too: the × alone says what a click does.
    let on_close = closable && close.hovered();
    let close = closable && close.on_hover_cursor(egui::CursorIcon::PointingHand).tip("Close this pane").clicked();
    if head.hovered() && !head.dragged() && !on_close {
        // A hand over the title, which looks like the menu it opens; the empty rest is where the pane is taken from.
        let on_title = head.hover_pos().is_some_and(|p| p.x <= chevron.right() + 6.0);
        ui.ctx().set_cursor_icon(if on_title { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Grab });
    }
    if head.drag_started()
        && let Some(at) = head.interact_pointer_pos()
    {
        return Head::Lift(pane, at);
    }
    if !on_close {
        // Under the title, not under the middle of the pane; the title said again only when it is cut short.
        let mut at = head.clone();
        at.rect = Rect::from_x_y_ranges(rect.left()..=chevron.right(), rect.y_range());
        let help = "Click to show something else here; drag to move the pane";
        at.tip(if cut { format!("{}\n{help}", me.title) } else { help.to_owned() });
    }
    let mut chosen = None;
    menu::under(ui, head, |ui| {
        ui.set_min_width(220.0);
        menu::heading(ui, "Show here");
        style::scrolled(ui, egui::ScrollArea::vertical().max_height(360.0), [false, true], |ui| {
            for other in choices {
                if menu::Item::new(&other.title).icon(other.icon).chosen(other.id == me.id).show(ui).clicked() {
                    chosen = Some(other.id);
                    ui.close();
                }
            }
        });
    });
    if close {
        Head::Close
    } else if let Some(to) = chosen.filter(|&to| to != me.id) {
        Head::Choose(to)
    } else {
        Head::None
    }
}

/// What a pane can show: a conversation, or an open file.
struct Shown {
    id: u64,
    title: String,
    icon: icons::Icon,
    /// A conversation's state colour; None for a file.
    dot: Option<egui::Color32>,
}

/// An open file's id among the panes' (its tab's).
pub fn file_id(path: &std::path::Path) -> u64 {
    egui::Id::NULL.with(("file_tab", path)).value()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(id: u64) -> Node {
        Node::Leaf(id)
    }

    #[test]
    fn panes_fit_a_room_of_exactly_their_least_size() {
        // The least shares then add up to a hair over the whole, in f32: `clamp` would panic.
        for (across, room) in [(true, vec2(1020.0, 900.0)), (false, vec2(900.0, 660.0))] {
            for left in [true, false] {
                let two = Node::split(across, 0.5, leaf(1), leaf(2));
                let mut node = if left { Node::split(across, 0.5, two, leaf(3)) } else { Node::split(across, 0.5, leaf(3), two) };
                node.fit(room);
                assert!(!node.cramped(room));
            }
        }
    }

    #[test]
    fn a_panes_title_and_cross_show_a_hand_the_rest_a_grab() {
        let mut harness = egui_kittest::Harness::builder().with_size(vec2(300.0, 100.0)).build_ui(|ui| {
            if !style::fonts_ready(ui) {
                return;
            }
            let me = Shown { id: 1, title: "test".into(), icon: icons::GLOBE, dot: None };
            let (rect, _) = ui.allocate_exact_size(vec2(200.0, HEAD), egui::Sense::hover());
            ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("head"), rect));
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| pane_head(ui, &me, true, true, &[]));
        });
        harness.run();
        let rect: Rect = harness.ctx.data(|d| d.get_temp(egui::Id::NULL.with("head"))).unwrap();
        let hand = egui::CursorIcon::PointingHand;
        for (x, cursor) in [(rect.left() + 35.0, hand), (rect.right() - 50.0, egui::CursorIcon::Grab), (rect.right() - 18.0, hand)] {
            harness.event(egui::Event::PointerMoved(pos2(x, rect.center().y)));
            harness.run_steps(3);
            assert_eq!(harness.output().platform_output.cursor_icon, cursor);
        }
    }

    #[test]
    fn a_tab_dropped_on_an_edge_opens_on_that_side() {
        let one = leaf(1);
        assert_eq!(one.dropped(2, 1, Zone::Right), Node::split(true, 0.5, leaf(1), leaf(2)));
        assert_eq!(one.dropped(2, 1, Zone::Left), Node::split(true, 0.5, leaf(2), leaf(1)));
        assert_eq!(one.dropped(2, 1, Zone::Top), Node::split(false, 0.5, leaf(2), leaf(1)));
        assert_eq!(one.dropped(2, 1, Zone::Bottom), Node::split(false, 0.5, leaf(1), leaf(2)));
    }

    #[test]
    fn dropped_in_the_middle_it_takes_the_place_or_swaps() {
        let two = Preset::Columns.build(&[1, 2]);
        assert_eq!(two.dropped(3, 2, Zone::Middle), Preset::Columns.build(&[1, 3]));
        assert_eq!(two.dropped(1, 2, Zone::Middle), Preset::Columns.build(&[2, 1]));
    }

    #[test]
    fn a_pane_moved_leaves_its_room_to_its_neighbour() {
        // 1 | (2 over 3): 3 taken to 1's left edge.
        let three = Preset::OneAndTwo.build(&[1, 2, 3]);
        let after = three.dropped(3, 1, Zone::Left);
        assert_eq!(after.leaves(), vec![3, 1, 2]);
        assert_eq!(after.shape(), "(|(|oo)o)");
    }

    #[test]
    fn never_more_than_four_panes() {
        let four = Preset::Four.build(&[1, 2, 3, 4]);
        assert_eq!(four.dropped(5, 1, Zone::Right), four);
        // Moving one of them stays allowed.
        assert_ne!(four.dropped(4, 1, Zone::Right), four);
        assert_eq!(four.dropped(4, 1, Zone::Right).leaves().len(), 4);
    }

    #[test]
    fn closing_a_pane_collapses_its_cut() {
        let three = Preset::OneAndTwo.build(&[1, 2, 3]);
        assert_eq!(three.clone().without(2), Some(Preset::Columns.build(&[1, 3]).with_ratio(0.55)));
        assert_eq!(leaf(1).without(1), None);
    }

    #[test]
    fn the_middle_of_a_pane_swaps_and_its_edges_open() {
        let pane = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
        assert_eq!(zone(pane, pos2(50.0, 50.0)), Zone::Middle);
        assert_eq!(zone(pane, pos2(5.0, 50.0)), Zone::Left);
        assert_eq!(zone(pane, pos2(95.0, 40.0)), Zone::Right);
        assert_eq!(zone(pane, pos2(50.0, 3.0)), Zone::Top);
        assert_eq!(zone(pane, pos2(50.0, 97.0)), Zone::Bottom);
    }

    #[test]
    fn shares_cover_the_room() {
        let mut out = Vec::new();
        Preset::Four.build(&[1, 2, 3, 4]).shares(UNIT, &mut out);
        let area: f32 = out.iter().map(|(_, r)| r.area()).sum();
        assert!((area - 1.0).abs() < 1e-5);
    }

    impl Node {
        fn with_ratio(mut self, to: f32) -> Node {
            if let Node::Split { ratio, .. } = &mut self {
                *ratio = to;
            }
            self
        }
    }
}
