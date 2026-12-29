//! A browser in a pane, beside a conversation: WebView2 (Edge's engine, part of Windows) as a child window of
//! Pier's, kept where its pane is. Isolated: a private profile forgotten when it closes, Chromium's sandbox around
//! the pages, no local files, no local network but this computer's, no downloads, no camera, microphone or location.
//!
//! The page is a window over Pier's: nothing Pier paints can go over it. So it hides while a menu is open or a
//! tab is being moved, and shows again after. A hidden page is not drawn, and Pi's clicks and pictures wait for it to
//! be: while Pi uses it, it goes beside Pier's window instead, out of sight.

use super::style::Tip;
use super::{icons, menu, style};
use eframe::egui::{self, RichText};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

// ----------------------------------------------------------------------------------------------- Pi at the wheel
//
// Pi's `pier-browser` server (Playwright) reaches the page through Chromium's debugging protocol. WebView2 opens it on
// a port of this computer only, once a page exists. Pier listens on a port of its own from the start (Pi learns it as
// PIER_BROWSER): a connection there opens a browser tab when there is none, waits for WebView2, then is relayed.

/// WebView2's debugging port, once its first page is made (0 before).
static DEBUG_PORT: AtomicU16 = AtomicU16::new(0);
/// Pi asked for the browser: a tab is to open.
static WANTED: AtomicBool = AtomicBool::new(false);
/// WebView2 did not start: Pi does not wait for it.
static FAILED: AtomicBool = AtomicBool::new(false);
/// How many of Pi's connections are open.
static CONNECTED: AtomicUsize = AtomicUsize::new(0);
/// The user has the page: they clicked in it while Pi worked, or pressed Pause. Pi's next gesture waits.
static PAUSED: AtomicBool = AtomicBool::new(false);
/// Pi works in the page now; and the user points at something for it (`PICK`): their click is not to take the page.
static DRIVEN: AtomicBool = AtomicBool::new(false);
static PICKING: AtomicBool = AtomicBool::new(false);
/// The windows of the pages in sight, to know a click in them.
static IN_SIGHT: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// To wake the window from the relay's threads.
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Listens for Pi on a port of this computer; its address for `PIER_BROWSER`. Before any Pi starts.
pub fn serve() -> Option<String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || relay(stream));
        }
    });
    #[cfg(windows)]
    std::thread::spawn(watch_mouse);
    Some(format!("http://127.0.0.1:{port}"))
}

/// Sees the user click in a page Pi works in. Pi's own clicks go through the debugging protocol: the mouse does not
/// move, so what the button of the real one says is the user's.
#[cfg(windows)]
fn watch_mouse() {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, IsChild, WindowFromPoint};
    loop {
        let is_on = DRIVEN.load(Ordering::Relaxed) && !paused() && !PICKING.load(Ordering::Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(if is_on { 25 } else { 250 }));
        if !is_on {
            continue;
        }
        // SAFETY: plain calls; a window that is gone is no child of another.
        let taken = unsafe {
            let is_down = |key: u16| GetAsyncKeyState(i32::from(key)) < 0;
            let mut at = POINT { x: 0, y: 0 };
            (is_down(VK_LBUTTON) || is_down(VK_RBUTTON)) && GetCursorPos(&raw mut at) != 0 && {
                let under = WindowFromPoint(at);
                IN_SIGHT
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .any(|&page| page == under as isize || IsChild(page as _, under) != 0)
            }
        };
        if taken {
            pause(true);
        }
    }
}

/// Whether the user has the page, and Pi waits.
pub fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

pub fn pause(on: bool) {
    if PAUSED.swap(on, Ordering::Relaxed) != on {
        wake();
    }
}

/// `driven`: Pi works in the page now. `running`: a conversation works that may use it; none does, the page is free.
pub fn turn(driven: bool, running: bool) {
    DRIVEN.store(driven, Ordering::Relaxed);
    if !running {
        pause(false);
    }
}

/// Whether a connection is Pi asking for its turn (`GET /pier/turn`, from its extension) and not one for WebView2; it is
/// answered here: `go`, `back` once the user gave the page back, or `wait` to be asked again (at once with `?now`).
/// Or its pointer asking whether it moves (`GET /pier/moves`): as Pier's own setting says, not as Windows' alone.
fn is_turn(from: &mut std::net::TcpStream, paused: &AtomicBool) -> bool {
    use std::time::{Duration, Instant};
    let asks = |bytes: &[u8]| bytes.strip_prefix(b"GET /pier/turn").and_then(|rest| rest.first().map(|c| *c == b'?'));
    let mut first = [0; 16];
    let start = Instant::now();
    let _ = from.set_read_timeout(Some(Duration::from_secs(5)));
    // The first bytes may come in pieces; a client of the debugging protocol always speaks first.
    let read = loop {
        match from.peek(&mut first) {
            Ok(n) if n > 0 && n < first.len() && start.elapsed() < Duration::from_secs(2) => std::thread::sleep(Duration::from_millis(5)),
            Ok(n) => break n,
            Err(_) => break 0,
        }
    };
    let _ = from.set_read_timeout(None);
    if first[..read].starts_with(b"GET /pier/moves") {
        reply(from, if super::motion::reduced() { "no" } else { "yes" });
        return true;
    }
    let Some(now) = asks(&first[..read]) else { return false };
    let paused = || paused.load(Ordering::Relaxed);
    let was = paused();
    while !now && paused() && start.elapsed() < Duration::from_secs(50) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let said = if paused() {
        "wait"
    } else if was {
        "back"
    } else {
        "go"
    };
    reply(from, said);
    true
}

fn reply(from: &mut std::net::TcpStream, said: &str) {
    use std::io::Write;
    let _ =
        write!(from, "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}", said.len());
    // What was asked is read before closing: Windows drops an answer whose question was left unread.
    let _ = from.shutdown(std::net::Shutdown::Write);
    let _ = from.set_read_timeout(Some(std::time::Duration::from_secs(1)));
    let _ = std::io::copy(from, &mut std::io::sink());
}

/// The window, for the relay to wake it. On the first frame.
pub fn attach(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
}

/// Whether Pi asked for the browser since the last time this was asked.
pub fn wanted() -> bool {
    WANTED.swap(false, Ordering::Relaxed)
}

/// Whether Pi is connected to the browser.
pub fn connected() -> bool {
    CONNECTED.load(Ordering::Relaxed) > 0
}

fn wake() {
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

fn request_id() -> egui::Id {
    egui::Id::NULL.with("address open request")
}

/// Asks the window to open `address` in Pier's browser.
pub fn request(ctx: &egui::Context, address: &str) {
    ctx.data_mut(|d| d.insert_temp(request_id(), address.to_owned()));
}

/// The address asked for this frame, if any.
pub fn take_request(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp(request_id()))
}

/// One connection of Pi's: WebView2 started if need be, then the bytes both ways.
fn relay(mut from: std::net::TcpStream) {
    use std::time::{Duration, Instant};
    if is_turn(&mut from, &PAUSED) {
        return;
    }
    let start = Instant::now();
    let mut asked = false;
    let to = loop {
        let port = DEBUG_PORT.load(Ordering::Relaxed);
        if port != 0
            && let Ok(to) = std::net::TcpStream::connect(("127.0.0.1", port))
        {
            break to;
        }
        // No browser yet, or not any more (its last tab closed): Pier opens one.
        if !asked {
            asked = true;
            pier::diag::info(pier::diag::Source::Browser, "Pi connected; no page open, opening one");
            FAILED.store(false, Ordering::Relaxed);
            WANTED.store(true, Ordering::Relaxed);
            wake();
        } else if FAILED.load(Ordering::Relaxed) {
            return;
        }
        if start.elapsed() > Duration::from_secs(20) {
            pier::diag::error(pier::diag::Source::Browser, "no page could take Pi's connection in 20 s: is a conversation open?");
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let (Ok(from2), Ok(to2)) = (from.try_clone(), to.try_clone()) else { return };
    let pipe = |mut a: std::net::TcpStream, mut b: std::net::TcpStream| {
        let _ = std::io::copy(&mut a, &mut b);
        let _ = b.shutdown(std::net::Shutdown::Write);
    };
    CONNECTED.fetch_add(1, Ordering::Relaxed);
    wake();
    std::thread::spawn(move || pipe(from2, to));
    pipe(to2, from);
    CONNECTED.fetch_sub(1, Ordering::Relaxed);
}

/// A free port of this computer, for WebView2's debugging protocol.
#[cfg(windows)]
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(9333)
}

/// Whether Pi is driving the browser in this conversation: running, its last step one of the browser's tools.
pub fn driving(tab: &pier::workspace::Tab) -> bool {
    use pier::session::state::State;
    use pier::session::transcript::{Kind, browser_action, tool_name};
    // Running, or waiting for the user's answer to one of its steps.
    if !matches!(tab.t.state(), State::Running | State::Blocked) {
        return false;
    }
    let Some(step) = tab.t.entries().iter().rev().find(|e| e.kind == Kind::Tool) else { return false };
    browser_action(tool_name(&step.text)).is_some()
}

/// What the page said last, from WebView2's own thread of events.
#[derive(Default)]
struct Seen {
    url: String,
    title: String,
    loading: bool,
    /// An address refused, to say so.
    blocked: Option<String>,
    /// A page asked for a new window: it opens here instead.
    popup: Option<String>,
    /// The user points at an element of the page (`PICK` runs in it), then what they chose, in words.
    picking: bool,
    picked: Option<String>,
}

/// Where a page's window is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Place {
    /// Not drawn: it uses nothing.
    #[default]
    Hidden,
    /// Beside Pier's window, out of sight, drawn all the same: Pi works in it.
    Aside,
    /// In its pane.
    Shown,
}

/// Where a page goes: in its pane when `drawn` there this frame and nothing is over it; else `used` by Pi, or not.
#[cfg_attr(not(windows), allow(dead_code))]
fn place(drawn: bool, covered: bool, blank: bool, used: bool) -> Place {
    if drawn && !covered && !blank {
        Place::Shown
    } else if used {
        Place::Aside
    } else {
        Place::Hidden
    }
}

/// A page's own window, laid over Pier's: a site's, or an open file's (document_view.rs).
#[derive(Default)]
pub struct Window {
    /// Where the page shows this frame (None: not shown).
    pub rect: Option<egui::Rect>,
    /// Its card's corner radius, in points: the page is cut to it.
    pub radius: f32,
    #[cfg(windows)]
    place: Place,
    /// The holes cut in the page for what Pier shows over it (menus, tips), in its own pixels, as last set.
    #[cfg(windows)]
    holes: (Vec<[i32; 4]>, [i32; 2]),
    #[cfg(windows)]
    pub view: Option<wry::WebView>,
    /// It has the keyboard, or had it when the user went to another program; and whether Pier's own window had it.
    #[cfg(windows)]
    keyboard: (bool, bool),
}

#[cfg(windows)]
impl Window {
    /// The keyboard to Pier.
    pub fn give_back(&mut self) {
        if let Some(view) = &self.view {
            let _ = view.focus_parent();
        }
        self.keyboard.0 = false;
    }

    /// Back from another program, Windows gives the keyboard to Pier's window: the page that had it has it again.
    fn keep_keyboard(&mut self, ctx: &egui::Context) {
        use windows_sys::Win32::UI::{Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::GetParent, WindowsAndMessaging::IsChild};
        let Some(view) = self.view.as_ref().filter(|_| self.place == Place::Shown) else { return self.keyboard.0 = false };
        let Some(hwnd) = holder(view) else { return };
        // SAFETY: plain calls; a window that is gone is no child of another.
        let (is_in, elsewhere) = unsafe {
            let focus = GetFocus();
            // None while another program has it.
            (IsChild(hwnd, focus) != 0, !focus.is_null() && focus != GetParent(hwnd))
        };
        let mine = ctx.input(|i| i.focused);
        if is_in {
            self.keyboard.0 = true;
        } else if mine && !self.keyboard.1 && self.keyboard.0 {
            let _ = view.focus();
        } else if mine || elsewhere {
            // In Pier, or in another page beside.
            self.keyboard.0 = false;
        }
        self.keyboard.1 = mine;
    }

    /// Out of sight, drawn or not: `place` is not `Shown`.
    fn put_away(&mut self, place: Place) {
        let Some(view) = self.view.as_ref().filter(|_| self.place != place) else { return };
        if place == Place::Aside
            && let Ok(mut bounds) = view.bounds()
        {
            // Its size stays: the page Pi works in does not change under it.
            let width = bounds.size.to_physical::<i32>(1.0).width;
            bounds.position = wry::dpi::PhysicalPosition::new(-width - 1, 0).into();
            // Hidden first: Windows then gives Pier the keyboard back, else what is typed would go on into the page.
            let _ = view.set_visible(false);
            let _ = view.set_bounds(bounds);
        }
        let _ = view.set_visible(place == Place::Aside);
        self.place = place;
    }

    /// At `r` when `place` is `Shown`, less what Pier draws `over` it, else out of sight.
    fn lay(&mut self, ctx: &egui::Context, place: Place, r: Option<egui::Rect>, over: &[egui::Rect]) {
        use wry::dpi::{PhysicalPosition, PhysicalSize};
        let ppp = ctx.pixels_per_point();
        match (r, &self.view) {
            (Some(r), Some(view)) if place == Place::Shown => {
                let bounds = wry::Rect {
                    position: PhysicalPosition::new((r.left() * ppp).round() as i32, (r.top() * ppp).round() as i32).into(),
                    size: PhysicalSize::new((r.width() * ppp).round() as u32, (r.height() * ppp).round() as u32).into(),
                };
                let _ = view.set_bounds(bounds);
                let holes: Vec<[i32; 4]> = over
                    .iter()
                    .filter(|o| o.intersects(r))
                    .map(|o| {
                        let o = o.expand(2.0);
                        let px = |v: f32| (v * ppp).round() as i32;
                        [px(o.left() - r.left()), px(o.top() - r.top()), px(o.right() - r.left()), px(o.bottom() - r.top())]
                    })
                    .collect();
                let size = [(r.width() * ppp).round() as i32, (r.height() * ppp).round() as i32];
                // Set again when the holes or the page's size change.
                if holes != self.holes.0 || size != self.holes.1 {
                    cut(view, size, (self.radius * ppp).round() as i32, &holes);
                    self.holes = (holes, size);
                }
                let _ = view.set_visible(true);
                self.place = place;
            }
            _ => self.put_away(place),
        }
        // A click in Pier takes the keyboard back from the page.
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.give_back();
        }
        self.keep_keyboard(ctx);
    }

    /// A file's window, after the frame is drawn: where its pane drew it, hidden when not drawn or `covered`.
    pub fn follow(&mut self, ctx: &egui::Context, covered: bool, over: &[egui::Rect]) {
        let rect = self.rect.take().filter(|r| r.width() > 8.0 && r.height() > 8.0);
        self.lay(ctx, place(rect.is_some(), covered, false, false), rect, over);
    }
}

/// What Pier shows above the panes (menus, tips): cut out of the pages under it.
#[cfg(windows)]
pub fn over(ctx: &egui::Context) -> Vec<egui::Rect> {
    ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|l| matches!(l.order, egui::Order::Foreground | egui::Order::Tooltip | egui::Order::Debug))
            .filter_map(|l| m.area_rect(l.id))
            .collect()
    })
}

/// One browser tab.
pub struct Page {
    pub id: u64,
    /// The address field, as typed or as the page is.
    address: String,
    window: Window,
    seen: Arc<Mutex<Seen>>,
    /// The address to open once the view exists.
    start: Option<String>,
    /// The view could not be made: tried again when an address is entered, not at every frame.
    #[cfg_attr(not(windows), allow(dead_code))]
    failed: bool,
    /// Pi waits for it: its view is made even if no pane shows it.
    #[cfg_attr(not(windows), allow(dead_code))]
    for_pi: bool,
}

impl Page {
    pub fn title(&self) -> String {
        let seen = self.seen();
        if !seen.title.trim().is_empty() {
            seen.title.clone()
        } else if let Some(host) = host(&seen.url) {
            host.to_owned()
        } else {
            "New page".into()
        }
    }

    pub fn url(&self) -> String {
        self.seen().url.clone()
    }

    /// Where it is, or is about to be.
    fn going(&self) -> String {
        self.start.clone().unwrap_or_else(|| self.url())
    }

    /// Nothing opened in it yet: its window stays hidden, Pier's own card shows instead of a block of one colour.
    fn blank(&self) -> bool {
        matches!(self.seen().url.as_str(), "" | "about:blank")
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Goes to what was typed: an address, or a search.
    fn go(&mut self, typed: &str) {
        let url = target(typed);
        if let Err(why) = allowed(&url) {
            pier::diag::info(pier::diag::Source::Browser, format!("blocked: {why}: {}", site(&url)));
            self.seen().blocked = Some(format!("{why}: {url}"));
            return;
        }
        self.address = url.clone();
        self.failed = false;
        #[cfg(windows)]
        match &self.window.view {
            Some(view) => {
                let _ = view.load_url(&url);
            }
            None => self.start = Some(url),
        }
        #[cfg(not(windows))]
        {
            self.start = Some(url);
        }
    }

    fn script(&self, _js: &str) {
        #[cfg(windows)]
        if let Some(view) = &self.window.view {
            let _ = view.evaluate_script(_js);
        }
    }
}

/// The open browser tabs, and WebView2's shared profile folder.
#[derive(Default)]
pub struct Browsers {
    pub pages: Vec<Page>,
    #[cfg(windows)]
    context: Option<wry::WebContext>,
    /// WebView2's debugging port, for every page (one environment).
    #[cfg(windows)]
    port: u16,
    count: u64,
}

impl Browsers {
    /// A new tab, opening `url` (an empty address: a blank page). Its id.
    pub fn open(&mut self, url: &str) -> u64 {
        self.count += 1;
        let id = egui::Id::NULL.with(("browser", self.count, std::process::id())).value();
        let mut page =
            Page { id, address: String::new(), window: Window::default(), seen: Arc::default(), start: None, failed: false, for_pi: false };
        if !url.trim().is_empty() {
            page.go(url);
        }
        self.pages.push(page);
        id
    }

    pub fn index(&self, id: u64) -> Option<usize> {
        self.pages.iter().position(|p| p.id == id)
    }

    /// The tab already on `address`'s site goes there, else a new one. Its id.
    pub fn visit(&mut self, address: &str) -> u64 {
        match self.pages.iter_mut().find(|p| origin(&p.going()) == origin(address)) {
            Some(page) => {
                page.go(address);
                page.id
            }
            None => self.open(address),
        }
    }

    /// The first tab, or a new one, made for Pi whether a pane shows it or not. Its id.
    pub fn open_for_pi(&mut self) -> u64 {
        if self.pages.is_empty() {
            self.open("");
        }
        let page = &mut self.pages[0];
        page.for_pi = true;
        page.failed = false;
        page.id
    }

    pub fn close(&mut self, id: u64) {
        self.pages.retain(|p| p.id != id);
        // The last page gone, WebView2 ends; the next page starts it again, on the same port: Pi was told it at its start.
        if self.pages.is_empty() {
            pier::diag::info(pier::diag::Source::Browser, "last page closed: the browser stops");
            DEBUG_PORT.store(0, Ordering::Relaxed);
            #[cfg(windows)]
            {
                self.context = None;
            }
        }
    }

    /// Makes the view of page `k`, at `r`. False when it cannot be.
    #[cfg(windows)]
    fn make(&mut self, k: usize, ctx: &egui::Context, frame: &eframe::Frame, r: egui::Rect) -> bool {
        let page = &mut self.pages[k];
        page.for_pi = false;
        if page.failed {
            return false;
        }
        let context = self.context.get_or_insert_with(|| wry::WebContext::new(Some(data_folder())));
        if self.port == 0 {
            self.port = free_port();
            std::thread::spawn(clear_old_folders);
        }
        match build(ctx, frame, context, page, r, ctx.pixels_per_point(), self.port) {
            Ok(view) => {
                wake_on_focus(&view, ctx);
                page.window.view = Some(view);
                page.start = None;
                pier::diag::info(pier::diag::Source::Browser, format!("page opened, Pi reaches it on port {}", self.port));
                DEBUG_PORT.store(self.port, Ordering::Relaxed);
                true
            }
            Err(e) => {
                pier::diag::error(pier::diag::Source::Browser, format!("WebView2 did not start: {e}"));
                page.seen().blocked = Some(format!("The browser could not start: {e}"));
                page.failed = true;
                FAILED.store(true, Ordering::Relaxed);
                false
            }
        }
    }

    /// The pages no pane shows, also while Pier's window is minimized: made if Pi waits for one, drawn while Pi uses the
    /// browser (`used`), hidden else.
    #[cfg(windows)]
    pub fn tend(&mut self, ctx: &egui::Context, frame: &eframe::Frame, used: bool) {
        let minimized = ctx.input(|i| i.viewport().minimized) == Some(true);
        for k in 0..self.pages.len() {
            if self.pages[k].for_pi && self.pages[k].window.view.is_none() {
                let size = egui::vec2(1280.0, 800.0);
                self.make(k, ctx, frame, egui::Rect::from_min_size(egui::pos2(-size.x, 0.0), size));
            }
            let page = &mut self.pages[k];
            let popup = page.seen().popup.take();
            if let (Some(url), Some(view)) = (popup, &page.window.view) {
                let _ = view.load_url(&url);
            }
            // One in its pane is `sync`'s, while there are frames.
            if page.window.place != Place::Shown || minimized {
                page.window.put_away(place(false, false, false, used));
            }
        }
    }

    #[cfg(not(windows))]
    pub fn tend(&mut self, _ctx: &egui::Context, _frame: &eframe::Frame, _used: bool) {}

    /// Places each page where its pane drew it, out of sight when not drawn or when something must show over it
    /// (`covered`); makes the views not made yet. After the frame is drawn.
    #[cfg(windows)]
    pub fn sync(&mut self, ctx: &egui::Context, frame: &eframe::Frame, covered: bool, used: bool) {
        let over = over(ctx);
        for k in 0..self.pages.len() {
            let rect = self.pages[k].window.rect.take().filter(|r| r.width() > 8.0 && r.height() > 8.0);
            if self.pages[k].window.view.is_none() && !rect.is_some_and(|r| self.make(k, ctx, frame, r)) {
                continue;
            }
            let page = &mut self.pages[k];
            let place = place(rect.is_some(), covered, page.blank(), used);
            page.window.lay(ctx, place, rect, &over);
        }
        let shown = self.pages.iter().filter(|p| p.window.place == Place::Shown);
        *IN_SIGHT.lock().unwrap_or_else(|e| e.into_inner()) =
            shown.filter_map(|p| holder(p.window.view.as_ref()?)).map(|hwnd| hwnd as isize).collect();
        PICKING.store(self.pages.iter().any(|p| p.seen().picking), Ordering::Relaxed);
    }

    #[cfg(not(windows))]
    pub fn sync(&mut self, _ctx: &egui::Context, _frame: &eframe::Frame, _covered: bool, _used: bool) {
        for page in &mut self.pages {
            page.window.rect = None;
        }
    }
}

/// The window wry made to hold the page: the controller's parent.
#[cfg(windows)]
fn holder(view: &wry::WebView) -> Option<windows_sys::Win32::Foundation::HWND> {
    use wry::WebViewExtWindows;
    let mut parent = Default::default();
    // SAFETY: a COM call on the page's live controller, writing a window handle.
    unsafe { view.controller().ParentWindow(&mut parent) }.ok()?;
    Some(parent.0 as _)
}

/// A frame when the page takes the keyboard, for `keep_keyboard`: Pier sees nothing of a click in it.
#[cfg(windows)]
pub fn wake_on_focus(view: &wry::WebView, ctx: &egui::Context) {
    use wry::WebViewExtWindows;
    let ctx = ctx.clone();
    let wake = webview2_com::FocusChangedEventHandler::create(Box::new(move |_, _| {
        ctx.request_repaint();
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: a COM call on the page's live controller, which keeps the handler.
    let _ = unsafe { view.controller().add_GotFocus(&wake, &mut token) };
}

/// Gives the page's window its shape: its card's rounded corners (`round`, pixels) and its whole `size`, less `holes`,
/// where what Pier draws shows through.
#[cfg(windows)]
fn cut(view: &wry::WebView, size: [i32; 2], round: i32, holes: &[[i32; 4]]) {
    use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_DIFF, SetWindowRgn};
    let Some(hwnd) = holder(view) else { return };
    // SAFETY: plain GDI calls; the region given to SetWindowRgn is the system's from then on, the others are deleted.
    unsafe {
        // The ellipse's size, and one past the edge: GDI leaves out the right and bottom ones.
        let region = if round > 0 {
            CreateRoundRectRgn(0, 0, size[0] + 1, size[1] + 1, 2 * round, 2 * round)
        } else {
            CreateRectRgn(0, 0, size[0], size[1])
        };
        for h in holes {
            let hole = CreateRectRgn(h[0], h[1], h[2], h[3]);
            CombineRgn(region, region, hole, RGN_DIFF);
            DeleteObject(hole);
        }
        SetWindowRgn(hwnd, region, 1);
    }
}

#[cfg(windows)]
fn pier_folder() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Pier")
}

/// WebView2's folder: its environment needs one, even private (a private profile writes nothing that stays). One per
/// Pier window: WebView2 shares one browser per folder, and refuses a second start on another port.
#[cfg(windows)]
fn data_folder() -> std::path::PathBuf {
    pier_folder().join(format!("Browser-{}", std::process::id()))
}

/// The one of the open files: a browser of their own, that no site and no debugging port reaches.
#[cfg(windows)]
pub fn files_folder() -> std::path::PathBuf {
    pier_folder().join(format!("Browser-files-{}", std::process::id()))
}

/// Deletes the folders left by the windows closed since (WebView2 still holds a folder when its window closes).
#[cfg(windows)]
pub fn clear_old_folders() {
    let mine = [data_folder(), files_folder()];
    for entry in std::fs::read_dir(pier_folder()).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        let id = name.strip_prefix("Browser").map(|n| n.trim_start_matches("-files").trim_start_matches('-').trim_end_matches(".old"));
        let ours = id.is_some_and(|id| id.is_empty() || id.parse::<u32>().is_ok());
        if !ours || mine.contains(&path) {
            continue;
        }
        // Windows refuses to rename a folder whose files are in use: another window's is left alone, whole.
        let old = if name.ends_with(".old") { path.clone() } else { path.with_file_name(format!("{name}.old")) };
        if old == path || std::fs::rename(&path, &old).is_ok() {
            let _ = std::fs::remove_dir_all(&old); // else tried again next time
        }
    }
}

#[cfg(windows)]
fn build(
    ctx: &egui::Context,
    frame: &eframe::Frame,
    context: &mut wry::WebContext,
    page: &mut Page,
    r: egui::Rect,
    ppp: f32,
    port: u16,
) -> wry::Result<wry::WebView> {
    use wry::WebViewBuilderExtWindows;
    use wry::dpi::{PhysicalPosition, PhysicalSize};
    let bg = ctx.global_style().visuals.panel_fill;
    let (seen, repaint) = (page.seen.clone(), ctx.clone());
    let on_nav = move |url: String| match allowed(&url) {
        Ok(()) => true,
        Err(why) => {
            pier::diag::info(pier::diag::Source::Browser, format!("blocked: {why}: {}", site(&url)));
            seen.lock().unwrap_or_else(|e| e.into_inner()).blocked = Some(format!("{why}: {url}"));
            repaint.request_repaint();
            false
        }
    };
    let (seen, repaint) = (page.seen.clone(), ctx.clone());
    let on_load = move |event: wry::PageLoadEvent, url: String| {
        let mut s = seen.lock().unwrap_or_else(|e| e.into_inner());
        s.loading = matches!(event, wry::PageLoadEvent::Started);
        s.picking &= !s.loading; // the script that waited for the click is gone
        if !s.loading {
            pier::diag::info(pier::diag::Source::Browser, format!("loaded {}", site(&url)));
        }
        s.url = url;
        repaint.request_repaint();
    };
    let (seen, repaint) = (page.seen.clone(), ctx.clone());
    let on_title = move |title: String| {
        seen.lock().unwrap_or_else(|e| e.into_inner()).title = title;
        repaint.request_repaint();
    };
    let (seen, repaint) = (page.seen.clone(), ctx.clone());
    let on_popup = move |url: String, _: wry::NewWindowFeatures| {
        seen.lock().unwrap_or_else(|e| e.into_inner()).popup = Some(url);
        repaint.request_repaint();
        wry::NewWindowResponse::Deny
    };
    let (seen, repaint) = (page.seen.clone(), ctx.clone());
    let on_word = move |word: wry::http::Request<String>| {
        let mut s = seen.lock().unwrap_or_else(|e| e.into_inner());
        // Any page can speak here: it is heard only when the user points at something in it.
        if std::mem::take(&mut s.picking) {
            s.picked = picked(word.body());
            repaint.request_repaint();
        }
    };
    let (seen, repaint) = (page.seen.clone(), ctx.clone());
    let on_download = move |url: String, _: &mut std::path::PathBuf| {
        pier::diag::info(pier::diag::Source::Browser, format!("download refused: {}", site(&url)));
        seen.lock().unwrap_or_else(|e| e.into_inner()).blocked = Some(format!("Downloads are off in Pier's browser: {url}"));
        repaint.request_repaint();
        false
    };
    let start = page.start.clone().unwrap_or_else(|| "about:blank".into());
    wry::WebViewBuilder::new_with_web_context(context)
        .with_url(start)
        .with_bounds(wry::Rect {
            position: PhysicalPosition::new((r.left() * ppp) as i32, (r.top() * ppp) as i32).into(),
            size: PhysicalSize::new((r.width() * ppp) as u32, (r.height() * ppp) as u32).into(),
        })
        // Shown by `sync`, once it has something to show.
        .with_visible(false)
        // Pi may open it while the user types elsewhere.
        .with_focused(false)
        .with_background_color((bg.r(), bg.g(), bg.b(), 255))
        // Forgotten when it closes: no cookie, no history, no cache stays.
        .with_incognito(true)
        // F12 opens them, in a window of their own.
        .with_devtools(true)
        .with_hotkeys_zoom(true)
        .with_autoplay(false)
        .with_navigation_handler(on_nav)
        .with_on_page_load_handler(on_load)
        .with_document_title_changed_handler(on_title)
        .with_new_window_req_handler(on_popup)
        .with_ipc_handler(on_word)
        .with_download_started_handler(on_download)
        // Edge's defaults but SmartScreen kept on; no site may ask for the camera, the microphone or the location.
        // Drawn as usual behind another window (a game): as Playwright starts its own Chromium.
        .with_additional_browser_args(format!(
            "--disable-features=msWebOOUI,msPdfOOUI,CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows \
             --disable-renderer-backgrounding --deny-permission-prompts --remote-debugging-port={port}"
        ))
        .with_browser_extensions_enabled(false)
        .build_as_child(frame)
}

/// What the address field leads to: an address as typed, a host given https, else a search.
pub fn target(typed: &str) -> String {
    let t = typed.trim();
    if t.is_empty() {
        return "about:blank".into();
    }
    if t.contains("://") || t == "about:blank" {
        return t.to_owned();
    }
    let host = t.split(['/', ':']).next().unwrap_or("");
    if !t.contains(' ') && (local(host) || host.contains('.')) {
        let scheme = if local(host) { "http" } else { "https" };
        return format!("{scheme}://{t}");
    }
    let query: String = t
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("https://duckduckgo.com/?q={query}")
}

/// What the log says of a page: its site alone. The address can hold a sign-in code or what was searched, and the
/// browser promises to forget.
fn site(url: &str) -> &str {
    host(url).unwrap_or(url.split(':').next().unwrap_or_default())
}

/// This computer: what the browser may reach of what is not on the internet (a project's dev server).
fn local(host: &str) -> bool {
    let h = host.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    h == "localhost" || h.ends_with(".localhost") || h == "::1" || h.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}

/// Whether `url` is a page of this computer.
pub fn is_local(url: &str) -> bool {
    allowed(url).is_ok() && host(url).is_some_and(local)
}

/// `https://a.dev:80` of `https://a.dev:80/x`.
fn origin(url: &str) -> &str {
    url.match_indices('/').nth(2).map_or(url, |(end, _)| &url[..end])
}

/// An address's host. A `\` ends it as a `/` does, as browsers read it: `http://a.com\@localhost` leads to a.com.
fn host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '\\', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let host = if authority.starts_with('[') { authority.split_inclusive(']').next()? } else { authority.split(':').next()? };
    (!host.is_empty()).then_some(host)
}

/// Whether the browser may open `url`, else why not: the web and this computer only.
pub fn allowed(url: &str) -> Result<(), &'static str> {
    if url == "about:blank" {
        return Ok(());
    }
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err("Only web addresses open here");
    }
    let Some(host) = host(url) else { return Err("No address") };
    if local(host) {
        return Ok(());
    }
    // `nas.local.` is `nas.local`.
    let h = host.trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    if let Ok(ip) = h.parse::<std::net::IpAddr>() {
        let private = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
                    || v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1])
            }
            std::net::IpAddr::V6(v6) => {
                let first = v6.segments()[0];
                v6.is_unspecified() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80 || v6.to_ipv4_mapped().is_some()
            }
        };
        return if private { Err("The local network is off in Pier's browser") } else { Ok(()) };
    }
    // A name with no dot, one of the local network's, or a public name that only spells an address (192.168.1.1.nip.io):
    // a machine of the local network. An address in another writing (192.168.257, 0x7f.0.0.1) ends in a number, which no
    // name does.
    const LOCAL: [&str; 8] = [".local", ".lan", ".internal", ".home.arpa", ".corp", ".nip.io", ".sslip.io", ".xip.io"];
    let last = h.rsplit('.').next().unwrap_or_default();
    let number = last.starts_with("0x") || last.bytes().all(|b| b.is_ascii_digit());
    if !h.contains('.') || number || LOCAL.iter().any(|s| h.ends_with(s)) {
        return Err("The local network is off in Pier's browser");
    }
    Ok(())
}

/// Lets the user point at an element of the page: it is framed under the pointer, a click chooses it (the page does not
/// see that click), Escape gives up. Run again, it stops.
const PICK: &str = r#"(() => {
  const key = Symbol.for('pier.pick');
  if (window[key]) return window[key](null);
  const host = document.createElement('div');
  host.popover = 'manual';
  Object.assign(host.style, { all: 'initial', position: 'fixed', inset: '0', width: 'auto', height: 'auto', margin: '0', padding: '0', border: '0', background: 'none', pointerEvents: 'none', zIndex: '2147483647' });
  const root = host.attachShadow({ mode: 'closed' });
  const make = (style) => { const el = document.createElement('div'); Object.assign(el.style, { position: 'absolute', display: 'none', ...style }); root.append(el); return el; };
  const frame = make({ boxSizing: 'border-box', border: '2px solid #4c8dff', borderRadius: '4px', background: 'rgba(76,141,255,.12)' });
  const label = make({ padding: '2px 6px', borderRadius: '6px', background: '#1d2430', color: '#fff', font: '12px/16px system-ui, sans-serif', whiteSpace: 'nowrap' });
  const cursor = new CSSStyleSheet();
  cursor.replaceSync('* { cursor: crosshair !important }');
  document.documentElement.append(host);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, cursor];
  try { host.showPopover(); } catch {}
  let on = null;
  const only = (selector) => { try { return document.querySelectorAll(selector).length === 1; } catch { return false; } };
  const path = (el) => {
    let tail = '';
    for (let e = el; e && e !== document.documentElement; e = e.parentElement) {
      const tag = CSS.escape(e.localName);
      const test = e.getAttribute('data-testid');
      const names = [e.id && `#${CSS.escape(e.id)}`, test && `[data-testid="${CSS.escape(test)}"]`, ...[...e.classList].slice(0, 4).map((c) => `${tag}.${CSS.escape(c)}`), tag];
      for (const name of names) if (name && only(name + tail)) return name + tail;
      const same = [...(e.parentElement?.children ?? [])].filter((s) => s.localName === e.localName);
      tail = ` > ${tag}${same.length > 1 ? `:nth-of-type(${same.indexOf(e) + 1})` : ''}${tail}`;
      if (only(tail.slice(3))) return tail.slice(3);
    }
    return tail.slice(3);
  };
  const words = (el) => (el.getAttribute('aria-label') || el.getAttribute('alt') || el.getAttribute('placeholder') || (el.localName === 'input' && ['button', 'submit'].includes(el.type) && el.value) || el.innerText || '').trim().replace(/\s+/g, ' ').slice(0, 60);
  const look = (x, y) => {
    on = document.elementFromPoint(x, y);
    const b = on?.getBoundingClientRect();
    frame.style.display = label.style.display = b ? 'block' : 'none';
    if (!b) return;
    Object.assign(frame.style, { left: `${b.x}px`, top: `${b.y}px`, width: `${b.width}px`, height: `${b.height}px` });
    label.textContent = `${on.localName}  ${Math.round(b.width)} × ${Math.round(b.height)}`;
    label.style.left = `${Math.max(4, Math.min(b.x, innerWidth - label.offsetWidth - 4))}px`;
    label.style.top = `${b.y > 26 ? b.y - 24 : Math.min(b.bottom + 4, innerHeight - 24)}px`;
  };
  const events = ['pointermove', 'pointerdown', 'pointerup', 'mousedown', 'mouseup', 'click', 'auxclick', 'contextmenu', 'keydown', 'scroll'];
  const end = (said) => {
    for (const e of events) removeEventListener(e, heard, true);
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => s !== cursor);
    host.remove();
    delete window[key];
    window.ipc.postMessage(JSON.stringify(said));
  };
  const heard = (e) => {
    if (e.type === 'scroll') { frame.style.display = label.style.display = 'none'; return; }
    if (e.type === 'pointermove') return look(e.clientX, e.clientY);
    if (e.type === 'keydown' && e.key !== 'Escape') return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.type === 'keydown') return end(null);
    if (e.type !== 'click') return;
    look(e.clientX, e.clientY);
    end(on && { tag: on.localName, words: words(on), path: path(on) });
  };
  for (const e of events) addEventListener(e, heard, { capture: true, passive: false });
  window[key] = end;
})()"#;

/// The element `PICK` says was chosen, in words for the message; None when none was. The page wrote it: kept short, on
/// one line, and between its own marks.
fn picked(said: &str) -> Option<String> {
    let said: serde_json::Value = serde_json::from_str(said).ok()?;
    let part = |name: &str, most: usize| -> String {
        let plain = said[name].as_str().unwrap_or_default().chars().map(|c| if c.is_whitespace() { ' ' } else { c });
        plain.filter(|c| !c.is_control() && *c != '`').take(most).collect()
    };
    let (tag, words, path) = (part("tag", 40), part("words", 60).replace('"', "'"), part("path", 300));
    if tag.is_empty() || path.is_empty() {
        return None;
    }
    let named = if words.is_empty() { String::new() } else { format!(" \"{words}\"") };
    Some(format!("the {tag}{named} (`{path}`)"))
}

pub(super) fn address_id(id: u64) -> egui::Id {
    egui::Id::NULL.with(("browser address", id))
}

/// What the user asked of the window from a browser pane.
pub(super) enum Asked {
    Nothing,
    /// To stop the Pi that drives it.
    Stop,
    /// Pi waits (true), or goes on.
    Pause(bool),
    /// To add these words to the message.
    Tell(String),
}

/// A browser pane's bar (back, forward, reload, the address, the isolation badge), then the page's room.
/// `driver`: the conversation whose Pi drives the page now.
/// `settled`: the panes are in place (while they move, the page hides).
pub(super) fn show(page: &mut Page, ui: &mut egui::Ui, driver: Option<&str>, settled: bool) -> Asked {
    let (mut asked, mut tell) = (Asked::Nothing, false);
    let t = style::theme(ui);
    let (url, loading, blocked, picking, picked) = {
        let mut s = page.seen();
        (s.url.clone(), s.loading, s.blocked.clone(), s.picking, s.picked.take())
    };
    let going = page.going();
    let field_id = address_id(page.id);
    let editing = ui.memory(|m| m.has_focus(field_id));
    if !editing && !url.is_empty() && url != "about:blank" {
        page.address = url.clone();
    }
    // The pane: the page never goes past it, whatever the bar does.
    let pane = ui.max_rect().intersect(ui.clip_rect());
    // Ctrl+L, as in any browser.
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::L)) {
        ui.memory_mut(|m| m.request_focus(field_id));
    }
    // A narrow pane keeps the address: the badge's word goes first, then the user's own browser, forward, the message, reload.
    let width = ui.available_width();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing.x = 2.0;
        if style::icon_button(ui, icons::ARROW_LEFT, "Back", false).clicked() {
            page.script("history.back()");
        }
        if width >= 340.0 && style::icon_button(ui, icons::ARROW_RIGHT, "Forward", false).clicked() {
            page.script("history.forward()");
        }
        let (icon, hint) = if loading { (icons::X, "Stop") } else { (icons::ROTATE_CW, "Reload") };
        if width >= 290.0 && style::icon_button(ui, icon, hint, false).clicked() {
            page.script(if loading { "window.stop()" } else { "location.reload()" });
        }
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            isolation(ui, width < 400.0);
            if width >= 300.0
                && !matches!(going.as_str(), "" | "about:blank")
                && style::icon_button(ui, icons::PAPERCLIP, "Add this page to the message", false).clicked()
            {
                tell = true;
            }
            if width >= 320.0 && !page.blank() && style::icon_button(ui, icons::CROSSHAIR, "Point at something for Pi", picking).clicked() {
                page.seen().picking = true;
                page.script(PICK);
                #[cfg(windows)]
                if let Some(view) = page.window.view.as_ref().filter(|_| !picking) {
                    let _ = view.focus(); // for Escape
                }
            }
            if width >= 360.0
                && super::linkable(&going)
                && style::icon_button(ui, icons::EXTERNAL_LINK, "Open in your browser", false).clicked()
            {
                super::open_link(&going);
            }
            ui.add_space(4.0);
            let field = egui::TextEdit::singleline(&mut page.address)
                .id(field_id)
                .hint_text("Search or type an address")
                .desired_width(ui.available_width())
                .margin(egui::vec2(10.0, 5.0));
            let r = ui.add_sized(egui::vec2(ui.available_width().max(24.0), 28.0), field);
            if r.gained_focus()
                && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), field_id)
            {
                // The whole address chosen, to type another over it.
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(page.address.chars().count()),
                )));
                state.store(ui.ctx(), field_id);
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let typed = page.address.clone();
                page.go(&typed);
            }
        });
    });
    ui.add_space(6.0);
    if let Some(why) = blocked
        && style::notice(ui, t.yellow, &why, |ui| style::icon_button(ui, icons::X, "Dismiss", false).clicked())
    {
        page.seen().blocked = None;
    }
    if let Some(title) = driver {
        // Pi at the wheel: whose, and the way to take the page for a moment, or for good.
        let waits = paused();
        let band = egui::Frame::new().fill(t.tint(t.accent, 0.14)).inner_margin(egui::Margin::symmetric(12, 5));
        band.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(style::image(if waits { icons::PAUSE } else { icons::BOT }, 14.0).tint(t.accent));
                // The buttons first, on the right: the conversation's name gets what is left, cut short.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut press = |word: &str, hint: &str| {
                        let b = egui::Button::new(RichText::new(word).small().color(t.accent)).frame_when_inactive(false);
                        ui.add(b).tip(hint).clicked()
                    };
                    if press("Stop", "Ends what Pi is doing") {
                        asked = Asked::Stop;
                    }
                    if waits && press("Continue", "Pi looks at the page again, then goes on") {
                        asked = Asked::Pause(false);
                    } else if !waits && press("Pause", "Pi waits, and keeps its work. A click in the page does it too") {
                        asked = Asked::Pause(true);
                    }
                    let said = if waits { format!("The page is yours, Pi waits · {title}") } else { format!("Pi is driving · {title}") };
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(said).small().color(t.accent)).truncate());
                    });
                });
            });
        });
    }
    // The page on a card, as a file's text is: the window's own backdrop around it, its corners rounded.
    let room = ui.available_rect_before_wrap();
    let content = egui::Rect::from_min_max(room.min + egui::vec2(10.0, 2.0), room.max - egui::vec2(10.0, 10.0));
    let radius = style::radius(ui).min(8);
    ui.painter().rect_filled(content, radius, t.wash(0.03));
    if loading {
        // A short bar running along the top while the page loads.
        let time = ui.input(|i| i.time) as f32;
        let x = content.left() + (time * 0.7).fract() * (content.width() + 120.0) - 120.0;
        let bar = egui::Rect::from_min_max(
            egui::pos2(x.max(content.left()), content.top()),
            egui::pos2((x + 120.0).min(content.right()), content.top() + 2.0),
        );
        ui.painter().rect_filled(bar, 0, t.accent);
        ui.ctx().request_repaint();
    }
    ui.allocate_rect(room, egui::Sense::hover());
    page.window.rect = settled.then(|| content.intersect(pane));
    page.window.radius = f32::from(radius);
    if tell || picked.is_some() {
        #[cfg(windows)]
        page.window.give_back();
        // The page's own pixels are the screen's scale, without Pier's text size.
        let scale = ui.pixels_per_point() / ui.ctx().native_pixels_per_point().unwrap_or(1.0);
        asked = Asked::Tell(words_for(&going, content.size() * scale, picked.as_deref()));
    }
    asked
}

/// What a message says of the page the user speaks of. Pi, which uses the same browser, looks at it by itself.
fn words_for(url: &str, size: egui::Vec2, picked: Option<&str>) -> String {
    let part = picked.map(|p| format!(", {p}")).unwrap_or_default();
    format!("On {url} ({:.0} × {:.0}){part}: ", size.x, size.y)
}

/// The badge saying the page is apart, and what that means.
/// `compact`: the shield alone, in a narrow pane.
fn isolation(ui: &mut egui::Ui, compact: bool) {
    let t = style::theme(ui);
    let word = if compact { "" } else { "Isolated" };
    let button = egui::Button::image_and_text(style::image(icons::SHIELD, 13.0).tint(t.green), RichText::new(word).small().color(t.green))
        .fill(t.tint(t.green, 0.14))
        .corner_radius(style::radius(ui));
    let (r, _) = menu::show(ui, button, |ui| {
        ui.set_min_width(320.0);
        menu::heading(ui, "Isolated browser");
        for line in [
            "A private profile, forgotten when its last tab closes",
            "Nothing shared with Firefox or your other browsers",
            "Pages run in Chromium's sandbox",
            "No local files, no local network but localhost",
            "No downloads",
            "No camera, microphone or location",
        ] {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.add(style::image(icons::CHECK, 13.0).tint(t.green));
                ui.label(RichText::new(line).small());
                ui.add_space(16.0);
            });
        }
    });
    r.tip("What this browser keeps apart");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_becomes_an_address_or_a_search() {
        assert_eq!(target("example.com"), "https://example.com");
        assert_eq!(target("localhost:5173"), "http://localhost:5173");
        assert_eq!(target("127.0.0.1:8080/x"), "http://127.0.0.1:8080/x");
        assert_eq!(target("https://a.b/c"), "https://a.b/c");
        assert_eq!(target("rust egui"), "https://duckduckgo.com/?q=rust+egui");
        assert_eq!(target(""), "about:blank");
    }

    #[test]
    fn the_log_says_the_site_and_not_the_address() {
        assert_eq!(site("https://app.example/callback?code=abc#t"), "app.example");
        assert_eq!(site("about:blank"), "about");
    }

    #[test]
    fn only_the_web_and_this_computer_open() {
        for ok in [
            "https://example.com/a",
            "http://localhost:3000",
            "http://127.0.0.1:5173/",
            "http://[::1]:8000",
            "https://8.8.8.8",
            "about:blank",
        ] {
            assert!(allowed(ok).is_ok(), "{ok}");
        }
        for no in [
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,x",
            "http://192.168.1.1",
            "http://10.0.0.2:8080",
            "http://172.20.0.1",
            "http://169.254.169.254/latest",
            "http://router",
            "http://nas.local",
            "http://[fe80::1]",
            "http://[::ffff:192.168.0.1]",
            "http://0.0.0.0:80",
            "http://nas.local.",
            "http://192.168.1.1.",
            "http://192.168.257",
            "http://0xc0.0xa8.0.0x1",
            "http://192.168.1.1.nip.io",
            "http://127.foo.lan",
        ] {
            assert!(allowed(no).is_err(), "{no}");
        }
        assert_eq!(host("https://user@site.com:8443/x"), Some("site.com"));
    }

    #[test]
    fn a_page_of_this_computer_is_told_from_one_that_pretends() {
        for yes in ["http://localhost:5173/a", "http://127.0.0.1", "http://app.localhost", "http://[::1]:80"] {
            assert!(is_local(yes), "{yes}");
        }
        for no in [
            "http://localhost@evil.com",
            r"http://evil.com\@localhost",
            "http://localhost.evil.com",
            "https://evil.com/?http://localhost",
            "file://localhost/c$/x",
            "about:blank",
        ] {
            assert!(!is_local(no), "{no}");
        }
    }

    #[test]
    fn a_page_out_of_sight_is_drawn_only_while_pi_uses_it() {
        assert_eq!(place(true, false, false, false), Place::Shown);
        assert_eq!(place(true, false, false, true), Place::Shown);
        for (drawn, covered, blank) in [(false, false, false), (true, true, false), (true, false, true)] {
            assert_eq!(place(drawn, covered, blank, true), Place::Aside);
            assert_eq!(place(drawn, covered, blank, false), Place::Hidden);
        }
    }

    #[test]
    fn pi_asks_once_and_hears_at_once_that_the_browser_cannot_start() {
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut pi = std::net::TcpStream::connect(door.local_addr().unwrap()).unwrap();
        std::io::Write::write_all(&mut pi, b"GET /json/version HTTP/1.1\r\n\r\n").unwrap();
        let (stream, _) = door.accept().unwrap();
        let start = std::time::Instant::now();
        let waiting = std::thread::spawn(move || relay(stream));
        while !wanted() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert!(!wanted(), "asked once");
        FAILED.store(true, Ordering::Relaxed);
        waiting.join().unwrap();
        assert!(start.elapsed().as_secs() < 10, "not the whole wait");
    }

    #[test]
    fn a_link_opens_in_the_tab_of_its_site() {
        let mut browsers = Browsers::default();
        let app = browsers.visit("http://localhost:5173");
        assert_eq!(browsers.visit("http://localhost:5173/about"), app);
        assert_eq!(browsers.pages[0].going(), "http://localhost:5173/about");
        assert_ne!(browsers.visit("http://localhost:3000/"), app);
    }

    #[test]
    fn what_the_user_points_at_is_said_on_one_line_whatever_the_page_wrote() {
        let said = picked(r##"{"tag":"button","words":"Save\nnow \"`x`\"","path":"#save > b"}"##).unwrap();
        assert_eq!(said, "the button \"Save now 'x'\" (`#save > b`)");
        assert_eq!(
            words_for("http://localhost/", egui::vec2(800.0, 600.0), Some(&said)),
            "On http://localhost/ (800 × 600), the button \"Save now 'x'\" (`#save > b`): "
        );
        assert_eq!(picked("null"), None, "given up");
        assert_eq!(picked("not json"), None);
        assert!(picked(&format!(r#"{{"tag":"p","words":"","path":"{}"}}"#, "a".repeat(5000))).unwrap().len() < 400);
    }

    #[test]
    fn pi_waits_while_the_user_has_the_page() {
        use std::io::{Read, Write};
        static HELD: AtomicBool = AtomicBool::new(false);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || assert!(is_turn(&mut { stream }, &HELD)));
            }
        });
        let ask = move |path: &str| {
            let mut to = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(to, "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
            let mut said = String::new();
            to.read_to_string(&mut said).unwrap();
            said.rsplit("\r\n").next().unwrap().to_owned()
        };
        assert_eq!(ask("/pier/turn"), "go");
        assert!(["yes", "no"].contains(&ask("/pier/moves").as_str()));
        HELD.store(true, Ordering::Relaxed);
        assert_eq!(ask("/pier/turn?now"), "wait");
        let waits = std::thread::spawn(move || ask("/pier/turn"));
        std::thread::sleep(std::time::Duration::from_secs(1)); // asked by then, on a busy computer too
        assert!(!waits.is_finished());
        HELD.store(false, Ordering::Relaxed);
        assert_eq!(waits.join().unwrap(), "back");
    }

    /// A page of WebView2 in a window never shown, for `extension/check-browser.mjs` to drive: it starts this test, with the
    /// port in `PIER_PORT`, and stops it.
    #[test]
    #[ignore = "started by extension/check-browser.mjs"]
    #[cfg(windows)]
    fn a_page_nobody_sees() {
        use raw_window_handle::{RawWindowHandle, Win32WindowHandle, WindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DispatchMessageW, GetMessageW, MSG, WS_EX_NOACTIVATE};
        use wry::WebViewBuilderExtWindows;
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let none = std::ptr::null_mut();
        // SAFETY: a plain window of a class Windows has, never shown.
        let window = unsafe {
            CreateWindowExW(WS_EX_NOACTIVATE, class.as_ptr(), std::ptr::null(), 0, 0, 0, 900, 700, none, none, none, std::ptr::null())
        };
        let handle = Win32WindowHandle::new(std::num::NonZeroIsize::new(window as isize).unwrap());
        // SAFETY: the window lives as long as this process.
        let parent = unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) };
        let mut context = wry::WebContext::new(Some(std::env::var_os("PIER_DATA").unwrap().into()));
        let port = std::env::var("PIER_PORT").unwrap();
        let _view = wry::WebViewBuilder::new_with_web_context(&mut context)
            .with_url("about:blank")
            .with_focused(false)
            .with_additional_browser_args(format!(
                "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --remote-debugging-port={port}"
            ))
            .build(&parent)
            .unwrap();
        // SAFETY: the plain message loop of a thread that has a window.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&raw mut message, none, 0, 0) > 0 {
                DispatchMessageW(&raw const message);
            }
        }
    }
}
