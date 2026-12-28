//! A Word file or a PDF, drawn by WebView2 in a window of its own over the file's page: Word's as real pages one can type
//! in (document/page.rs), a PDF by Edge's own reader. This browser is apart from the one of the sites (browser.rs): no
//! site, and no debugging port, reaches an open file.

use super::browser::Window;
use super::style;
use eframe::egui;
use pier::document::page::Page;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// What the window shows.
pub enum What {
    Word(Arc<Page>),
    /// Its address, and how many pages it has.
    Pdf(String, usize),
}

pub struct Paper {
    window: Window,
    /// What the window serves now.
    what: Arc<Mutex<What>>,
    /// To be loaded, or loaded again.
    stale: bool,
    failed: Option<String>,
    /// Counts the readings of the file: the page of an earlier one is no longer listened to.
    reading: Arc<AtomicU64>,
    /// What the page said since the last frame.
    heard: Arc<Mutex<Vec<String>>>,
    /// Something changed in it, which it is about to tell.
    typing: bool,
    asked: Asked,
    /// Pier's keys pressed in it.
    keys: Vec<egui::Event>,
    /// Ctrl+W is one of them: it closes this file, not what has the keyboard in Pier.
    pub close: bool,
    /// The edits made in it, as it writes them, and those that are in the file.
    edits: Option<String>,
    saved: Option<String>,
    /// The page's colours, as last told, and for when it is loaded again.
    colors: Arc<Mutex<String>>,
    /// The words WebView2 was last asked to find, and what it found.
    sought: String,
    found: Arc<Mutex<Found>>,
    /// The search was closed: the page has the keyboard again.
    refocus: bool,
    /// The page of a PDF to load it at, from 1.
    at: usize,
}

/// How many times the words are in the file, and which one is shown, from 0.
#[derive(Clone, Copy, Default)]
struct Found {
    count: usize,
    current: usize,
}

/// What the user asked for in the page.
#[derive(Default)]
pub struct Asked {
    pub save: bool,
    pub escape: bool,
    pub find: bool,
}

/// The browser of the open files.
#[derive(Default)]
pub struct Papers {
    #[cfg(windows)]
    context: Option<wry::WebContext>,
    #[cfg(windows)]
    warm: Option<Warm>,
    /// Pier's keys pressed in a page, for the next frame.
    pub keys: Vec<egui::Event>,
}

/// Starting WebView2 takes half a second, during which Pier would not answer: a thread does it, with a view that nobody
/// sees, and holds it until a file has its own.
#[cfg(windows)]
struct Warm {
    ready: std::sync::mpsc::Receiver<()>,
    _hold: std::sync::mpsc::Sender<()>,
}

/// The same for all the views of the folder: WebView2 refuses others.
#[cfg(windows)]
const ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,CalculateNativeWinOcclusion --deny-permission-prompts";

#[cfg(windows)]
impl Warm {
    fn start(ctx: &egui::Context) -> Self {
        let (tell, ready) = std::sync::mpsc::channel();
        let (_hold, held) = std::sync::mpsc::channel::<()>();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            use raw_window_handle::{RawWindowHandle, Win32WindowHandle, WindowHandle};
            use windows_sys::Win32::UI::WindowsAndMessaging as win;
            use wry::WebViewBuilderExtWindows;
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let none = std::ptr::null_mut();
            // SAFETY: a window for messages only, of a class Windows has, closed below.
            let window = unsafe {
                win::CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 9, 9, win::HWND_MESSAGE, none, none, std::ptr::null())
            };
            if let Some(handle) = std::num::NonZeroIsize::new(window as isize) {
                // SAFETY: the window lives until the end of this thread.
                let parent = unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(handle))) };
                let mut context = wry::WebContext::new(Some(super::browser::files_folder()));
                // Why it fails is told by the file's own view.
                let _view = wry::WebViewBuilder::new_with_web_context(&mut context)
                    .with_html("")
                    .with_visible(false)
                    .with_focused(false)
                    .with_incognito(true)
                    .with_additional_browser_args(ARGS)
                    .with_browser_extensions_enabled(false)
                    .build(&parent);
                let _ = tell.send(());
                ctx.request_repaint();
                while held.recv_timeout(std::time::Duration::from_millis(20)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    // SAFETY: the plain message loop of a thread that has a window.
                    unsafe {
                        let mut message: win::MSG = std::mem::zeroed();
                        while win::PeekMessageW(&raw mut message, none, 0, 0, win::PM_REMOVE) != 0 {
                            win::TranslateMessage(&raw const message);
                            win::DispatchMessageW(&raw const message);
                        }
                    }
                }
            }
            // SAFETY: made above, on this thread.
            unsafe { win::DestroyWindow(window) };
        });
        Self { ready, _hold }
    }
}

impl Papers {
    /// The windows of the files where their panes drew them, after the frame is drawn.
    #[cfg(windows)]
    pub fn follow<'a>(&mut self, ctx: &egui::Context, frame: &eframe::Frame, covered: bool, papers: impl Iterator<Item = &'a mut Paper>) {
        let over = super::browser::over(ctx);
        let mut any = false;
        for paper in papers {
            any = true;
            paper.hear();
            self.keys.append(&mut paper.keys);
            paper.follow(self, ctx, frame, covered, &over);
        }
        if self.context.is_some() || !any {
            self.warm = None;
        }
        if !any && self.context.take().is_some() {
            std::thread::spawn(super::browser::clear_old_folders);
        }
    }

    #[cfg(not(windows))]
    pub fn follow<'a>(&mut self, _: &egui::Context, _: &eframe::Frame, _: bool, _: impl Iterator<Item = &'a mut Paper>) {}
}

/// Pier's keys (mod.rs, palette.rs, approvals.rs) that page.js gives back, and no other.
fn pier_key(name: &str, alt: bool) -> Option<egui::Key> {
    use egui::Key::*;
    let key = egui::Key::from_name(if name.len() == 1 { name.to_uppercase() } else { name.to_owned() }.as_str())?;
    let ours: &[egui::Key] = if alt { &[Y, A, N] } else { &[W, T, K, Comma, Tab, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9] };
    ours.contains(&key).then_some(key)
}

/// `path` as a `file:` address, as the browser writes it.
pub fn address(path: &Path) -> String {
    let path = path.to_string_lossy();
    let path = path.strip_prefix(r"\\?\UNC").map(|p| format!(r"\{p}")).unwrap_or(path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned());
    // A folder shared on the network starts with its computer's name.
    let mut out = String::from(if path.starts_with(r"\\") { "file:" } else { "file:///" });
    for b in path.replace('\\', "/").bytes() {
        if b.is_ascii_alphanumeric() || b"/:-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl Paper {
    pub fn new(what: What) -> Self {
        Self {
            window: Window::default(),
            what: Arc::new(Mutex::new(what)),
            stale: true,
            failed: None,
            reading: Arc::default(),
            heard: Arc::default(),
            typing: false,
            asked: Asked::default(),
            keys: vec![],
            close: false,
            edits: None,
            saved: None,
            colors: Arc::default(),
            sought: String::new(),
            found: Arc::default(),
            refocus: false,
            at: 1,
        }
    }

    /// How many pages the PDF has; `None` for a Word file.
    pub fn pages(&self) -> Option<usize> {
        match &*self.what.lock().unwrap_or_else(|e| e.into_inner()) {
            What::Word(_) => None,
            What::Pdf(_, pages) => Some(*pages),
        }
    }

    /// Loads the PDF at one of its pages, from 1: Edge's reader goes to a page only as it opens.
    pub fn go_to(&mut self, page: usize) {
        (self.at, self.stale) = (page, true);
    }

    /// The file read again: shown in the same window, at the same place.
    pub fn renew(&mut self, what: What) {
        *self.what.lock().unwrap_or_else(|e| e.into_inner()) = what;
        // Its edits name places in the file as it was.
        self.reading.fetch_add(1, Ordering::Relaxed);
        self.heard.lock().unwrap_or_else(|e| e.into_inner()).clear();
        (self.stale, self.typing, self.edits, self.saved, self.at) = (true, false, None, None, 1);
    }

    pub fn dirty(&self) -> bool {
        self.typing || self.edits != self.saved
    }

    pub fn save(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        pier::document::page::save(bytes, self.edits.as_deref().unwrap_or("{}"))
    }

    pub fn saved(&mut self) {
        self.saved.clone_from(&self.edits);
    }

    fn script(&self, _js: &str) {
        #[cfg(windows)]
        if let Some(view) = &self.window.view {
            let _ = view.evaluate_script(_js);
        }
    }

    /// How big the PDF shows: 1, its own size.
    pub fn zoom(&self) -> f32 {
        #[cfg(windows)]
        if let Some(view) = &self.window.view {
            use wry::WebViewExtWindows;
            let mut zoom = 1.0;
            // SAFETY: a COM call on the page's live controller, writing a number.
            let _ = unsafe { view.controller().ZoomFactor(&mut zoom) };
            return zoom as f32;
        }
        1.0
    }

    pub fn set_zoom(&self, _zoom: f32) {
        #[cfg(windows)]
        if let Some(view) = &self.window.view {
            let _ = view.zoom(f64::from(_zoom));
        }
    }

    /// The browser's own page to choose the printer.
    pub fn print(&self) {
        #[cfg(windows)]
        if let Some(view) = &self.window.view {
            use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER, ICoreWebView2_16};
            use windows_core::Interface;
            use wry::WebViewExtWindows;
            // SAFETY: a COM call on the live page.
            let _ =
                view.webview().cast::<ICoreWebView2_16>().and_then(|w| unsafe { w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) });
        }
    }

    /// Pier's search bar over the page; WebView2 looks for its words and tints them.
    fn search(&mut self, ui: &mut egui::Ui, id: u64, room: egui::Rect) {
        use super::search;
        let ctx = ui.ctx().clone();
        let mut find = search::get(&ctx, id);
        if self.stale || self.asked.escape {
            // Loaded again, the page has nothing tinted.
            self.asked.escape &= !find.open;
            find.open = false;
        }
        if std::mem::take(&mut self.asked.find) {
            search::open(&ctx, id);
            find = search::get(&ctx, id);
        }
        let before = self.found.lock().unwrap_or_else(|e| e.into_inner()).current;
        find.current = before;
        search::set(&ctx, id, find);
        let found = self.found.clone();
        let find = search::bar(ui, id, "Find in the file", false, room, |words| {
            self.seek(&ctx, words.trim());
            found.lock().unwrap_or_else(|e| e.into_inner()).count
        });
        if find.jump {
            search::jumped(&ctx, id);
            let next = {
                let mut found = self.found.lock().unwrap_or_else(|e| e.into_inner());
                found.current = find.current;
                find.current == (before + 1) % found.count.max(1)
            };
            self.step(next);
        }
        if !find.open && !self.sought.is_empty() {
            self.seek(&ctx, "");
            self.refocus = !self.stale;
        }
    }

    /// Looks for `words`, unless it already does; nothing when empty.
    fn seek(&mut self, ctx: &egui::Context, words: &str) {
        if self.sought == words {
            return;
        }
        self.sought = words.to_owned();
        if words.is_empty() {
            *self.found.lock().unwrap_or_else(|e| e.into_inner()) = Found::default();
        }
        #[cfg(windows)]
        if let Some(view) = &self.window.view {
            // An old WebView2 has no search: the bar says "none".
            let _ = seek(view, words, &self.found, ctx);
        }
        #[cfg(not(windows))]
        let _ = ctx;
    }

    /// To the next match, or the one before.
    fn step(&self, _next: bool) {
        #[cfg(windows)]
        if let Some(find) = self.window.view.as_ref().and_then(|v| finder(v).ok()) {
            // SAFETY: a COM call on the live page's search.
            let _ = unsafe { if _next { find.FindNext() } else { find.FindPrevious() } };
        }
    }

    /// Asks the page for its last letters, then to save.
    pub fn ask_save(&self) {
        self.script("pier.save()");
    }

    /// Takes in what the page said, shown or not: its last words come after it is closed.
    pub fn hear(&mut self) {
        for said in std::mem::take(&mut *self.heard.lock().unwrap_or_else(|e| e.into_inner())) {
            let Ok(said) = serde_json::from_str::<serde_json::Value>(&said) else { continue };
            match said["k"].as_str().unwrap_or_default() {
                "typing" => self.typing = true,
                "edits" => (self.typing, self.edits) = (false, said["v"].as_str().map(str::to_owned)),
                "save" => self.asked.save = true,
                "escape" => self.asked.escape = true,
                "find" => {
                    self.asked.find = true;
                    #[cfg(windows)]
                    self.window.give_back();
                }
                "key" => {
                    let is = |name: &str| said[name] == true;
                    if let Some(key) = said["key"].as_str().and_then(|k| pier_key(k, is("alt"))) {
                        let mut modifiers = if is("alt") { egui::Modifiers::ALT } else { egui::Modifiers::CTRL | egui::Modifiers::COMMAND };
                        modifiers.shift = is("shift");
                        self.close |= key == egui::Key::W;
                        self.keys.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
                        // What it opens has the keyboard; after an answer to Pi, one goes on typing.
                        #[cfg(windows)]
                        if !is("alt") {
                            self.window.give_back();
                        }
                    }
                }
                "link" => {
                    if let Some(to) = said["to"].as_str().filter(|to| super::linkable(to)) {
                        super::open_link(to);
                    }
                }
                _ => {}
            }
        }
    }

    /// `search`: the id of the file's search.
    pub fn show(&mut self, ui: &mut egui::Ui, search: u64) -> Asked {
        let t = style::theme(ui);
        self.hear();
        let mut under = ui.available_rect_before_wrap();
        if self.pages().is_none() {
            // Not over the page's own bar.
            under.min.y += 38.0;
        }
        self.search(ui, search, under);
        let asked = std::mem::take(&mut self.asked);
        let hex = |c: egui::Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
        // The window has a colour of its own: what is see-through in Pier is laid on the theme's background there.
        let on = |c: egui::Color32| hex(t.bg.blend(c));
        let colors = format!(
            r#"{{"bg":"{}","card":"{}","fg":"{}","dim":"{}","line":"{}","accent":"{}","hover":"{}","dark":{}}}"#,
            on(t.wash(0.03)),
            on(t.card),
            hex(t.fg),
            hex(t.dim),
            on(t.line),
            hex(t.accent),
            on(t.wash(0.09)),
            ui.visuals().dark_mode
        );
        let is_new = *self.colors.lock().unwrap_or_else(|e| e.into_inner()) != colors;
        if is_new {
            self.script(&format!("window.pier&&pier.colors({colors})"));
            *self.colors.lock().unwrap_or_else(|e| e.into_inner()) = colors;
        }
        let room = ui.available_rect_before_wrap();
        let radius = style::radius(ui).min(8);
        ui.painter().rect_filled(room, radius, t.wash(0.03));
        ui.allocate_rect(room, egui::Sense::hover());
        if let Some(why) = &self.failed {
            ui.painter().text(room.center(), egui::Align2::CENTER_CENTER, why, egui::FontId::proportional(13.0), t.dim);
            return asked;
        }
        #[cfg(windows)]
        if self.window.view.is_none() {
            style::spinner(ui, egui::Rect::from_center_size(room.center(), egui::vec2(20.0, 20.0)), 20.0, t.dim);
        }
        // Moving panes or another tab over it: `follow` hides what is not drawn.
        self.window.rect = Some(room.intersect(ui.clip_rect()));
        self.window.radius = f32::from(radius);
        asked
    }

    #[cfg(windows)]
    fn follow(&mut self, papers: &mut Papers, ctx: &egui::Context, frame: &eframe::Frame, covered: bool, over: &[egui::Rect]) {
        let shown = self.window.rect.filter(|r| r.width() > 8.0 && r.height() > 8.0);
        if let Some(r) = shown.filter(|_| self.stale && self.failed.is_none()) {
            if papers.context.is_none() {
                let warm = papers.warm.get_or_insert_with(|| Warm::start(ctx));
                if warm.ready.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                    self.window.rect = None;
                    return;
                }
            }
            let url = match &*self.what.lock().unwrap_or_else(|e| e.into_inner()) {
                What::Word(_) => format!("http://pier.localhost/?{}", self.reading.load(Ordering::Relaxed)),
                // Without Edge's bar (Pier has its own), as wide as the pane, and still when it changes. An address that
                // differs only after the `#` would not be loaded again: the number does it.
                What::Pdf(url, _) => {
                    let n = self.reading.fetch_add(1, Ordering::Relaxed);
                    format!("{url}?{n}#toolbar=0&view=FitH&page={}", self.at)
                }
            };
            self.stale = false;
            match &self.window.view {
                Some(view) => {
                    let _ = view.load_url(&url);
                }
                None => {
                    let context = papers.context.get_or_insert_with(|| wry::WebContext::new(Some(super::browser::files_folder())));
                    match self.build(ctx, frame, context, r, &url) {
                        Ok(view) => {
                            super::browser::wake_on_focus(&view, ctx);
                            let _ = listen(&view, &self.heard, &self.found, ctx);
                            self.window.view = Some(view);
                        }
                        Err(e) => {
                            pier::diag::error(pier::diag::Source::Browser, format!("WebView2 did not start for a file: {e}"));
                            self.failed = Some("WebView2 (part of Windows) did not start: this file cannot show here.".into());
                        }
                    }
                }
            }
        }
        self.window.follow(ctx, covered, over);
        if std::mem::take(&mut self.refocus)
            && let Some(view) = &self.window.view
        {
            let _ = view.focus();
        }
    }

    #[cfg(windows)]
    fn build(
        &self,
        ctx: &egui::Context,
        frame: &eframe::Frame,
        context: &mut wry::WebContext,
        r: egui::Rect,
        url: &str,
    ) -> wry::Result<wry::WebView> {
        use wry::WebViewBuilderExtWindows;
        use wry::dpi::{PhysicalPosition, PhysicalSize};
        let ppp = ctx.pixels_per_point();
        let is_pdf = url.starts_with("file:");
        let tell = {
            let (heard, repaint) = (self.heard.clone(), ctx.clone());
            move |said: String| {
                heard.lock().unwrap_or_else(|e| e.into_inner()).push(said);
                repaint.request_repaint();
            }
        };
        let link = |tell: &dyn Fn(String), to: &str| tell(serde_json::json!({"k": "link", "to": to}).to_string());
        let (mine, tell_nav, tell_popup) = (url.to_owned(), tell.clone(), tell.clone());
        let what = self.what.clone();
        let colors = self.colors.clone();
        // Whether an address is the page of the file as last read: not that of before, by "Back".
        let (reading, listened) = (self.reading.clone(), self.reading.clone());
        let is_now = |to: &str, reading: &AtomicU64| {
            to.strip_prefix("http://pier.localhost/?").is_some_and(|n| n.parse() == Ok(reading.load(Ordering::Relaxed)))
        };
        let dark = ctx.global_style().visuals.dark_mode;
        let bg = ctx.global_style().visuals.panel_fill;
        wry::WebViewBuilder::new_with_web_context(context)
            .with_custom_protocol("pier".into(), move |_, request| {
                let what = what.lock().unwrap_or_else(|e| e.into_inner());
                let found = match &*what {
                    What::Word(page) => page.part(request.uri().path(), &colors.lock().unwrap_or_else(|e| e.into_inner())),
                    What::Pdf(..) => None,
                };
                let answer = wry::http::Response::builder();
                match found {
                    Some((kind, body)) => answer
                        .header("Content-Type", kind)
                        .header("Content-Security-Policy", pier::document::page::POLICY)
                        .header("Cache-Control", "no-store")
                        .body(body.into()),
                    None => answer.status(404).body(vec![].into()),
                }
                .unwrap_or_default()
            })
            .with_url(url)
            .with_bounds(wry::Rect {
                position: PhysicalPosition::new((r.left() * ppp) as i32, (r.top() * ppp) as i32).into(),
                size: PhysicalSize::new((r.width() * ppp) as u32, (r.height() * ppp) as u32).into(),
            })
            .with_visible(false)
            .with_focused(false)
            .with_background_color((bg.r(), bg.g(), bg.b(), 255))
            .with_theme(if dark { wry::Theme::Dark } else { wry::Theme::Light })
            .with_incognito(true)
            .with_devtools(cfg!(debug_assertions))
            .with_hotkeys_zoom(true)
            // For Ctrl+F; page.js keeps the others (reload, print) from the browser.
            .with_browser_accelerator_keys(true)
            .with_navigation_handler(move |to| {
                // After the `?`: how it is shown.
                let file = |url: &str| url.split(['?', '#']).next().unwrap_or_default().to_lowercase();
                let ours = if is_pdf { file(&to) == file(&mine) } else { is_now(&to, &reading) };
                // Edge's reader is a page inside the page.
                if !ours && !to.starts_with("edge") && !to.starts_with("chrome-extension:") && to != "about:blank" {
                    link(&tell_nav, &to);
                    return false;
                }
                true
            })
            .with_new_window_req_handler(move |to, _| {
                link(&tell_popup, &to);
                wry::NewWindowResponse::Deny
            })
            .with_ipc_handler(move |request| {
                if is_now(&request.uri().to_string(), &listened) {
                    tell(request.body().clone());
                }
            })
            .with_additional_browser_args(ARGS)
            .with_browser_extensions_enabled(false)
            .build_as_child(frame)
    }
}

#[cfg(windows)]
fn finder(view: &wry::WebView) -> windows_core::Result<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Find> {
    use windows_core::Interface;
    use wry::WebViewExtWindows;
    // SAFETY: a COM call on the live page.
    unsafe { view.webview().cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_28>()?.Find() }
}

/// What WebView2's search has found so far, into `found`.
#[cfg(windows)]
fn note(
    find: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Find,
    found: &Mutex<Found>,
    ctx: &egui::Context,
) -> windows_core::Result<()> {
    let (mut count, mut current) = (0, 0);
    // SAFETY: COM calls on the live search, writing numbers.
    unsafe {
        find.MatchCount(&mut count)?;
        find.ActiveMatchIndex(&mut current)?;
    }
    let (count, current) = (count.max(0) as usize, (current - 1).max(0) as usize);
    *found.lock().unwrap_or_else(|e| e.into_inner()) = Found { count, current };
    ctx.request_repaint();
    Ok(())
}

/// Has WebView2 look for `words` in the page, without its own bar; `listen` hears the rest.
#[cfg(windows)]
fn seek(view: &wry::WebView, words: &str, found: &Arc<Mutex<Found>>, ctx: &egui::Context) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment15;
    use windows_core::Interface;
    use wry::WebViewExtWindows;
    let find = finder(view)?;
    // SAFETY: COM calls on the live page and its search, which keeps the handler.
    unsafe {
        find.Stop()?;
        if words.is_empty() {
            return Ok(());
        }
        let options = view.environment().cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
        let term = webview2_com::CoTaskMemPWSTR::from(words);
        options.SetFindTerm(*term.as_ref().as_pcwstr())?;
        options.SetShouldHighlightAllMatches(true)?;
        options.SetSuppressDefaultFindDialog(true)?;
        let (started, found, ctx) = (find.clone(), found.clone(), ctx.clone());
        find.Start(&options, &webview2_com::FindStartCompletedHandler::create(Box::new(move |_| note(&started, &found, &ctx))))
    }
}

/// What the page's search finds goes in `found`; Ctrl+F and F3 in the page open Pier's search, not the browser's.
#[cfg(windows)]
fn listen(
    view: &wry::WebView,
    heard: &Arc<Mutex<Vec<String>>>,
    found: &Arc<Mutex<Found>>,
    ctx: &egui::Context,
) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, ICoreWebView2Find};
    use webview2_com::{AcceleratorKeyPressedEventHandler, ZoomFactorChangedEventHandler};
    use webview2_com::{FindActiveMatchIndexChangedEventHandler, FindMatchCountChangedEventHandler};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_F, VK_F3, VK_MENU, VK_SHIFT};
    use wry::WebViewExtWindows;
    // An old WebView2 has none: its own bar stays.
    let find = finder(view)?;
    let changed = {
        let (found, ctx) = (found.clone(), ctx.clone());
        move |find: Option<ICoreWebView2Find>| find.map_or(Ok(()), |find| note(&find, &found, &ctx))
    };
    let (heard, ctx, zoomed, count) = (heard.clone(), ctx.clone(), ctx.clone(), changed.clone());
    let keys = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut kind, mut key) = (Default::default(), 0);
        // SAFETY: COM calls on the live event, and the state of three keys.
        unsafe {
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut key)?;
            let held = |key: u16| GetKeyState(i32::from(key)) < 0;
            let find = key == u32::from(VK_F) && held(VK_CONTROL) && !held(VK_MENU) && !held(VK_SHIFT);
            if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && (find || key == u32::from(VK_F3)) {
                args.SetHandled(true)?;
                heard.lock().unwrap_or_else(|e| e.into_inner()).push(r#"{"k":"find"}"#.into());
                ctx.request_repaint();
            }
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: COM calls on the live page, which keeps the handlers.
    unsafe {
        find.add_MatchCountChanged(&FindMatchCountChangedEventHandler::create(Box::new(move |find, _| count(find))), &mut token)?;
        find.add_ActiveMatchIndexChanged(
            &FindActiveMatchIndexChangedEventHandler::create(Box::new(move |find, _| changed(find))),
            &mut token,
        )?;
        view.controller().add_AcceleratorKeyPressed(&keys, &mut token)?;
        // Ctrl and the wheel in the page: the head says how much.
        let zoomed = ZoomFactorChangedEventHandler::create(Box::new(move |_, _| {
            zoomed.request_repaint();
            Ok(())
        }));
        view.controller().add_ZoomFactorChanged(&zoomed, &mut token)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_path_is_an_address() {
        assert_eq!(super::address(std::path::Path::new(r"C:\Été 1\a#b%.pdf")), "file:///C:/%C3%89t%C3%A9%201/a%23b%25.pdf");
        for shared in [r"\\pc\docs\a.pdf", r"\\?\UNC\pc\docs\a.pdf"] {
            assert_eq!(super::address(std::path::Path::new(shared)), "file://pc/docs/a.pdf");
        }
        assert_eq!(super::address(std::path::Path::new(r"\\?\c:\a.pdf")), "file:///c:/a.pdf");
    }

    #[test]
    fn a_page_gives_back_piers_keys_and_its_last_words() {
        let mut paper = super::Paper::new(super::What::Pdf(String::new(), 1));
        let say = |paper: &super::Paper, what: &str| paper.heard.lock().unwrap().push(what.to_owned());
        for key in ["w", ",", "Tab", "1"] {
            assert!(super::pier_key(key, false).is_some(), "{key}");
        }
        say(&paper, r#"{"k":"key","key":"y","alt":true}"#);
        say(&paper, r#"{"k":"key","key":"y","alt":false}"#);
        say(&paper, r#"{"k":"typing"}"#);
        paper.hear();
        assert!(paper.keys.len() == 1 && paper.dirty());
        // Typed, then taken back.
        say(&paper, r#"{"k":"edits","v":null}"#);
        paper.hear();
        assert!(!paper.dirty());
        say(&paper, r#"{"k":"edits","v":"{}"}"#);
        paper.hear();
        assert!(paper.dirty());
        paper.renew(super::What::Pdf(String::new(), 1));
        assert!(!paper.dirty() && paper.reading.load(super::Ordering::Relaxed) == 1);
        // Ctrl+F in the page is for Pier's search; made again, a PDF is at its first page.
        say(&paper, r#"{"k":"find"}"#);
        paper.hear();
        paper.go_to(3);
        assert!(paper.asked.find && paper.stale && paper.at == 3);
        paper.renew(super::What::Pdf(String::new(), 1));
        assert!(paper.at == 1);
    }
}
