//! A Word, Excel or PowerPoint file or a PDF, shown in the open file's page. It is read on a thread of its own; only what is
//! in sight is drawn.

use super::paper::{Paper, What};
use super::style::Tip;
use super::{icons, style};
use eframe::egui::{self, Color32, RichText, pos2, vec2};
use pier::document::{self, Kind, Rgb};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// The widest a page or a slide is drawn at its own size (100 %).
const PAGE: f32 = 900.0;
const ZOOMS: [f32; 9] = [0.5, 0.67, 0.8, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];
/// Between two pages.
const GAP: f32 = 14.0;

/// What the file holds, read.
enum Shown {
    /// A Word file or a PDF.
    Paper(Paper),
    Excel(super::sheet_view::View),
    PowerPoint(super::slides_view::View),
}

/// A picture of the file, made ready by a thread once it is in sight: a photo takes a tenth of a second.
pub(super) struct Picture {
    bytes: Arc<[u8]>,
    coming: Option<Receiver<egui::ColorImage>>,
    texture: Option<egui::TextureHandle>,
    seen: bool,
}

/// The pictures kept ready out of sight; past that, they are let go.
const PICTURES: usize = 16;
/// Their longest side, in pixels.
const SIDE: u32 = 2000;

impl Picture {
    /// `None` for what Pier cannot draw (drawings for a printer: WMF, EMF).
    pub(super) fn new(bytes: Arc<[u8]>) -> Option<Self> {
        let (w, h) = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
        (w > 0 && h > 0).then_some(Self { bytes, coming: None, texture: None, seen: false })
    }

    pub(super) fn texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        self.seen = true;
        if self.texture.is_none() {
            let coming = self.coming.get_or_insert_with(|| {
                let (tx, rx) = channel();
                let (bytes, ctx) = (self.bytes.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let Ok(image) = image::load_from_memory(&bytes) else { return };
                    let side = SIDE.min(ctx.input(|i| i.max_texture_side) as u32);
                    let image = if image.width().max(image.height()) > side { image.thumbnail(side, side) } else { image };
                    let _ = tx.send(pixels(&image.into_rgba8()));
                    ctx.request_repaint();
                });
                rx
            });
            if let Ok(image) = coming.try_recv() {
                self.texture = Some(ctx.load_texture("document picture", image, egui::TextureOptions::LINEAR));
                self.coming = None;
            }
        }
        self.texture.as_ref().map(egui::TextureHandle::id)
    }

    /// After each frame.
    pub(super) fn let_go<'a>(all: impl Iterator<Item = &'a mut Self>) {
        let mut ready: Vec<&mut Self> = all.filter(|p| p.seen || p.texture.is_some()).collect();
        let many = ready.iter().filter(|p| p.texture.is_some()).count() > PICTURES;
        for picture in &mut ready {
            if many && !picture.seen {
                picture.texture = None;
            }
            picture.seen = false;
        }
    }
}

/// The same, as its thread gives it: a window stays on the one it was made on.
enum New {
    Paper(What),
    Excel(Box<super::sheet_view::View>),
    PowerPoint(Box<super::slides_view::View>),
}

type Read = Result<(New, Arc<[u8]>), String>;

pub struct Document {
    path: PathBuf,
    /// The file as it was read, which the edits are made on, and as it is on the disk since the last save.
    base: Arc<[u8]>,
    disk: Arc<[u8]>,
    coming: Option<Receiver<Read>>,
    /// The one coming was not asked for: edits made meanwhile stay, and the page says so.
    unasked: bool,
    outrun: bool,
    shown: Option<Result<Shown, String>>,
    /// Its text, being read to be copied.
    copying: Option<Receiver<Result<String, String>>>,
    /// When it was copied, or why not.
    copied: Option<(f64, Result<(), String>)>,
    zoom: f32,
    /// The page in sight, from 0, and how many there are.
    at: (usize, usize),
}

impl Document {
    pub fn open(path: &Path) -> Self {
        let mut new = Self {
            path: path.to_owned(),
            base: Arc::default(),
            disk: Arc::default(),
            coming: None,
            unasked: false,
            outrun: false,
            shown: None,
            copying: None,
            copied: None,
            zoom: 1.0,
            at: (0, 0),
        };
        new.read(false);
        new
    }

    /// Whether the file changed under edits made while it was being read again; once.
    pub fn outrun(&mut self) -> bool {
        std::mem::take(&mut self.outrun)
    }

    /// Reads it again; what shows stays until then. `unasked`: only if nothing is typed meanwhile.
    pub fn read(&mut self, unasked: bool) {
        self.unasked = unasked;
        let (tx, rx) = channel();
        let path = self.path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read(&path));
        });
        self.coming = Some(rx);
    }

    /// Whether it holds edits that are not in the file.
    pub fn dirty(&self) -> bool {
        match &self.shown {
            Some(Ok(Shown::Paper(paper))) => paper.dirty(),
            Some(Ok(Shown::Excel(view))) => view.dirty(),
            Some(Ok(Shown::PowerPoint(view))) => view.dirty(),
            _ => false,
        }
    }

    /// Whether `bytes` are the file as it was last read or saved here.
    pub fn is_on_disk(&self, bytes: &[u8]) -> bool {
        *self.disk == *bytes
    }

    /// The whole file, with its edits.
    pub fn save(&self) -> Result<Vec<u8>, String> {
        if document::is_signed(&self.base) {
            return Err("It is signed, and a change would break the signature. Nothing is saved.".into());
        }
        self.edited()
    }

    fn edited(&self) -> Result<Vec<u8>, String> {
        match &self.shown {
            Some(Ok(Shown::Paper(paper))) => paper.save(&self.base),
            Some(Ok(Shown::Excel(view))) => view.save(&self.base),
            Some(Ok(Shown::PowerPoint(view))) => view.save(&self.base),
            _ => Err("There is nothing to save.".into()),
        }
    }

    /// `bytes`, from `save`, are on the disk.
    pub fn saved(&mut self, bytes: Vec<u8>) {
        self.disk = bytes.into();
        match &mut self.shown {
            Some(Ok(Shown::Paper(paper))) => paper.saved(),
            Some(Ok(Shown::Excel(view))) => view.saved(),
            Some(Ok(Shown::PowerPoint(view))) => view.saved(),
            _ => {}
        }
    }

    /// The Save button: false when the page is asked for its last letters first, and saves then.
    pub fn save_now(&self) -> bool {
        match &self.shown {
            Some(Ok(Shown::Paper(paper))) => {
                paper.ask_save();
                false
            }
            _ => true,
        }
    }

    pub fn paper(&mut self) -> Option<&mut Paper> {
        match &mut self.shown {
            Some(Ok(Shown::Paper(paper))) => Some(paper),
            _ => None,
        }
    }

    /// Whether it can be changed here.
    pub fn is_editable(&self) -> bool {
        matches!(&self.shown, Some(Ok(_))) && document::kind(&self.path) != Some(Kind::Pdf)
    }

    /// The file could not be read: held by another program, which writes it for now.
    pub fn failed(&self) -> bool {
        matches!(&self.shown, Some(Err(why)) if why.starts_with("Cannot read it"))
    }

    /// Takes what a thread read or copied. Before the head's buttons: they come together, none pushes another later.
    pub fn receive(&mut self, ui: &egui::Ui) {
        let soon = || ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        if let Some(coming) = self.coming.as_ref().map(Receiver::try_recv) {
            match coming {
                Ok(read) => {
                    self.coming = None;
                    if let Some(paper) = self.paper() {
                        paper.hear();
                    }
                    if self.unasked && self.dirty() {
                        self.outrun = true;
                        return;
                    }
                    let read = read.map(|(new, bytes)| {
                        (self.base, self.disk) = (bytes.clone(), bytes);
                        // At the same place as before.
                        match (self.shown.take(), new) {
                            (Some(Ok(Shown::Paper(mut old))), New::Paper(new)) => {
                                old.renew(new);
                                Shown::Paper(old)
                            }
                            (Some(Ok(Shown::Excel(old))), New::Excel(new)) => Shown::Excel(new.after(old)),
                            (Some(Ok(Shown::PowerPoint(old))), New::PowerPoint(new)) => Shown::PowerPoint(new.after(old)),
                            (_, New::Paper(new)) => Shown::Paper(Paper::new(new)),
                            (_, New::Excel(new)) => Shown::Excel(*new),
                            (_, New::PowerPoint(new)) => Shown::PowerPoint(*new),
                        }
                    });
                    self.shown = Some(read);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => soon(),
                Err(_) => {
                    self.shown = Some(Err("Pier could not read this file.".into()));
                    self.coming = None;
                }
            }
        }
        if let Some(copying) = &self.copying {
            match copying.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => soon(),
                got => {
                    let now = ui.input(|i| i.time);
                    let got = got.unwrap_or_else(|_| Err("Its text could not be read.".into()));
                    self.copied = Some((now, got.map(|text| ui.ctx().copy_text(text))));
                    self.copying = None;
                }
            }
        }
    }

    /// The buttons of the head, from right to left: copy, search, print, then the zoom of what has pages. `search`: the
    /// id of the file's search.
    pub fn tools(&mut self, ui: &mut egui::Ui, search: u64) {
        let now = ui.input(|i| i.time);
        let hint = match &self.copied {
            _ if self.copying.is_some() => "Reading the text…",
            Some((at, Ok(()))) if now - at < 2.0 => "Copied",
            Some((_, Err(why))) => why,
            _ => "Copy all the text",
        };
        let just = matches!(&self.copied, Some((at, Ok(()))) if now - at < 2.0);
        if just {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        }
        if style::icon_button(ui, if just { icons::CHECK } else { icons::COPY }, hint, false).clicked() && self.copying.is_none() {
            let (tx, rx) = channel();
            let path = self.path.clone();
            // As it shows, saved or not.
            let edited = self.dirty().then(|| self.edited());
            std::thread::spawn(move || {
                let bytes = edited.unwrap_or_else(|| document::bytes(&path));
                tx.send(bytes.and_then(|bytes| document::text_of(&path, bytes)))
            });
            (self.copying, self.copied) = (Some(rx), None);
        }
        let mut pages = None;
        if matches!(&self.shown, Some(Ok(_))) && style::icon_button(ui, icons::SEARCH, "Find in the file (Ctrl+F)", false).clicked() {
            super::search::open(ui.ctx(), search);
        }
        match &self.shown {
            Some(Ok(Shown::PowerPoint(_))) => {}
            Some(Ok(Shown::Paper(paper))) => {
                pages = paper.pages();
                if pages.is_none() {
                    return;
                }
                if style::icon_button(ui, icons::PRINTER, "Print", false).clicked() {
                    paper.print();
                }
                self.zoom = paper.zoom();
            }
            _ => return,
        }
        let before = self.zoom;
        ui.add_space(6.0);
        let flat = |text: &str, width: f32| egui::Button::new(RichText::new(text)).frame_when_inactive(false).min_size(vec2(width, 26.0));
        let step = |zoom: f32, up: bool| {
            let next = if up { ZOOMS.iter().find(|z| **z > zoom + 0.01) } else { ZOOMS.iter().rev().find(|z| **z < zoom - 0.01) };
            next.copied().unwrap_or(zoom)
        };
        if ui.add_enabled(self.zoom < ZOOMS[8], flat("+", 26.0)).tip("Zoom in (Ctrl + wheel)").clicked() {
            self.zoom = step(self.zoom, true);
        }
        if ui.add(flat(&format!("{:.0} %", self.zoom * 100.0), 52.0)).tip("Back to 100 %").clicked() {
            self.zoom = 1.0;
        }
        if ui.add_enabled(self.zoom > ZOOMS[0], flat("−", 26.0)).tip("Zoom out (Ctrl + wheel)").clicked() {
            self.zoom = step(self.zoom, false);
        }
        let zoom = self.zoom;
        if let (Some(count), Some(paper)) = (pages, self.paper()) {
            if paper.zoom() != zoom && zoom != before {
                paper.set_zoom(zoom);
            }
            if count > 1 {
                page_field(ui, paper, count);
            }
        } else if self.at.1 > 1 {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{} / {}", self.at.0 + 1, self.at.1)).small().color(style::theme(ui).dim));
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, search: u64) -> super::paper::Asked {
        let t = style::theme(ui);
        match &mut self.shown {
            None => {
                let rect = ui.available_rect_before_wrap();
                style::spinner(ui, egui::Rect::from_center_size(rect.center(), vec2(20.0, 20.0)), 20.0, t.dim);
            }
            Some(Err(why)) => {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(why.as_str()).color(t.dim));
                    if ui.add(style::button(ui, "Open with the system's app")).clicked() {
                        let _ = super::open_in_editor(&self.path);
                    }
                });
            }
            Some(Ok(Shown::Paper(paper))) => return paper.show(ui, search),
            Some(Ok(Shown::Excel(view))) => view.show(ui, &self.path, search),
            Some(Ok(Shown::PowerPoint(view))) => self.at = view.show(ui, &mut self.zoom, &self.path, search),
        }
        super::paper::Asked::default()
    }
}

/// "Page 3 / 12": a number typed goes to that page. Edge's reader does not say which one is in sight.
fn page_field(ui: &mut egui::Ui, paper: &mut Paper, count: usize) {
    let t = style::theme(ui);
    ui.add_space(6.0);
    ui.label(RichText::new(format!("/ {count}")).small().color(t.dim));
    let id = ui.scope_id().with("go to page");
    let mut typed: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let field = egui::TextEdit::singleline(&mut typed)
        .id(id)
        .hint_text("Page")
        .margin(egui::Margin::symmetric(4, 4))
        .desired_width(44.0)
        .align(egui::Align2::CENTER_CENTER);
    let r = ui.add(field).tip("Type a page's number, then Enter");
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        match typed.trim().parse::<usize>() {
            Ok(page) => {
                let page = page.clamp(1, count);
                typed = page.to_string();
                paper.go_to(page);
            }
            Err(_) => typed.clear(),
        }
    }
    ui.data_mut(|d| d.insert_temp(id, typed));
}

fn pixels(rgba: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
}

/// Reads the file, on a thread of its own.
fn read(path: &Path) -> Read {
    let bytes = document::bytes(path)?;
    let shown = document::roomy(|| {
        let zip = || document::zip::Zip::new(bytes.clone());
        Ok(match document::kind(path).ok_or("Not a document Pier reads.")? {
            Kind::Word => New::Paper(What::Word(document::page::read(&zip()?)?.into())),
            Kind::Excel => New::Excel(Box::new(super::sheet_view::View::new(document::sheet::read(&zip()?)?))),
            Kind::PowerPoint => New::PowerPoint(Box::new(super::slides_view::View::new(document::slides::read(&zip()?)?))),
            Kind::Pdf => {
                use document::pdf;
                pdf::start();
                pdf::keep();
                // One Windows cannot read may still show: its pages are not counted.
                New::Paper(What::Pdf(super::paper::address(path), pdf::Pdf::open(&bytes).map_or(0, |p| p.pages.len())))
            }
        })
    })?;
    Ok((shown, bytes.into()))
}

/// Pages one under the other, `draw` called for those in sight; the one being read, and how many there are.
pub(super) fn paged(
    ui: &mut egui::Ui,
    sizes: &[(f32, f32)],
    zoom: &mut f32,
    path: &Path,
    mut draw: impl FnMut(&mut egui::Ui, usize, egui::Rect),
) -> (usize, usize) {
    let room = ui.available_rect_before_wrap();
    let id = ui.scope_id().with(("document pages", path));
    if ui.rect_contains_pointer(room) {
        *zoom = (*zoom * ui.input(|i| i.zoom_delta())).clamp(ZOOMS[0], ZOOMS[8]);
    }
    // As wide as the room up to its own size, then by the zoom.
    let fit = (room.width() - 28.0).clamp(80.0, PAGE);
    let widest = sizes.iter().map(|s| s.0).fold(1.0, f32::max);
    let k = fit / widest * *zoom;
    let tall = |k: f32| sizes.iter().map(|s| s.1 * k + GAP).sum::<f32>() + GAP;
    let mut area = egui::ScrollArea::both().id_salt(id).auto_shrink(false);
    // What is in the middle stays there when it is made bigger, or the window wider.
    let before: (f32, egui::Vec2) = ui.data(|d| d.get_temp(id)).unwrap_or((k, egui::Vec2::ZERO));
    if before.0 != k && before.0 > 0.0 {
        let by = k / before.0;
        let half = room.size() / 2.0;
        // The gaps between the pages, and the margins beside, stay as they are.
        let mid = before.1 + half;
        let (mut top, mut gaps) = (GAP, GAP);
        for s in sizes {
            top += s.1 * before.0 + GAP;
            if top > mid.y {
                break;
            }
            gaps += GAP;
        }
        let wide = |k: f32| (widest * k + 28.0).max(room.width()) / 2.0;
        let mid = vec2(wide(k) + (mid.x - wide(before.0)) * by, (mid.y - gaps) * by + gaps);
        area = area.scroll_offset((mid - half).max(egui::Vec2::ZERO));
    }
    let mut read = 0;
    // White paper under a fade to the theme's colour looks dirty.
    ui.spacing_mut().scroll.fade.strength = 0.0;
    let out = area.show_viewport(ui, |ui, view| {
        let wide = (widest * k + 28.0).max(room.width());
        let (all, _) = ui.allocate_exact_size(vec2(wide, tall(k)), egui::Sense::hover());
        let mut y = all.top() + GAP;
        for (i, (w, h)) in sizes.iter().enumerate() {
            let rect = egui::Rect::from_min_size(pos2(all.center().x - w * k / 2.0, y), vec2(w * k, h * k));
            y = rect.bottom() + GAP;
            // The one being read: it reaches the upper part of the view.
            if rect.top() - all.top() < view.top() + view.height() * 0.35 {
                read = i;
            }
            if rect.bottom() - all.top() < view.top() - 40.0 {
                continue;
            }
            if rect.top() - all.top() > view.bottom() + 40.0 {
                break;
            }
            draw(ui, i, rect);
            let line = egui::Stroke::new(1.0, style::theme(ui).line);
            ui.painter().rect_stroke(rect, 0, line, egui::StrokeKind::Outside);
        }
    });
    style::scroll_rail(ui, &out, [true, true]);
    ui.data_mut(|d| d.insert_temp(id, (k, out.state.clamped_offset())));
    (read, sizes.len())
}

pub(super) fn color(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
