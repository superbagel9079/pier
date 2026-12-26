//! Pier's text measured as the window draws it, without opening a window: DirectX 12 with dual-source blending,
//! `egui_dual.wgsl`, glyphs from DirectWrite, this PC's settings (`%APPDATA%\pier\settings.json`, only read). Beside
//! it, the same words in the same colours and sizes drawn by DirectWrite into a bitmap (a Win32 app's DirectWrite
//! text, with this PC's ClearType settings) and by GDI (Windows' classic text).
//!
//! `cargo test --bin pier as_on_screen -- --ignored --nocapture`, then `target/ui-preview/screen-*.png`. Run it alone:
//! it turns on sub-pixel text for the whole test process.

use crate::app::PierApp;
use eframe::egui::{self, Color32};
use eframe::egui_wgpu;
use egui_kittest::Harness;
use image::{Rgba, RgbaImage};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::PCWSTR;

/// One line of the test card: its words, size in points, and colour.
struct Line {
    text: &'static str,
    points: f32,
    dim: bool,
}

const LINES: [Line; 6] = [
    Line { text: "Explain how this project is organised", points: 12.0, dim: true },
    Line { text: "Explain how this project is organised", points: 12.0, dim: false },
    Line { text: "What should Pi do? Shift+Enter for a new line", points: 14.0, dim: true },
    Line { text: "What should Pi do? Shift+Enter for a new line", points: 14.0, dim: false },
    Line { text: "any folder of this PC", points: 12.0, dim: true },
    Line { text: "Projects Skills Subscriptions", points: 14.0, dim: false },
];

/// Height of a line of the card, in pixels.
const ROW: u32 = 26;

/// The window's renderer: DirectX 12 with dual-source blending, egui-wgpu's default options (dithering on), as
/// `main.rs` asks for it.
fn window_renderer() -> egui_kittest::wgpu::WgpuTestRenderer {
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    let base = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut device = base(adapter);
        device.required_features |= adapter.features() & wgpu::Features::DUAL_SOURCE_BLENDING;
        device
    });
    let state = egui_kittest::wgpu::create_render_state(egui_wgpu::WgpuSetup::CreateNew(setup), egui_wgpu::RendererOptions::default());
    println!("adapter: {:?}, format {:?}", state.adapter.get_info().name, state.target_format);
    assert!(state.device.features().contains(wgpu::Features::DUAL_SOURCE_BLENDING), "no dual-source blending on this GPU");
    egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state)
}

/// The colours Pier drew with: text, secondary text, and the card under them.
#[derive(Clone, Copy, Default)]
struct Colors {
    fg: Color32,
    dim: Color32,
    card: Color32,
    ppp: f32,
}

/// The card drawn by Pier: each line on `card`, at whole pixels.
fn pier_card(settings: &pier::settings::Settings) -> (RgbaImage, Colors) {
    let colors = Rc::new(RefCell::new(Colors::default()));
    let seen = colors.clone();
    let settings = settings.clone();
    let mut harness = Harness::builder()
        .renderer(window_renderer())
        .with_size(egui::vec2(560.0, ROW as f32 * LINES.len() as f32 / 0.9 + 20.0))
        .build_ui(move |ui| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::app::style::apply(ui.ctx(), &settings);
            }
            ui.ctx().set_theme(egui::Theme::Dark);
            let t = crate::app::style::theme(ui);
            let ppp = ui.ctx().pixels_per_point();
            *seen.borrow_mut() = Colors { fg: t.fg, dim: t.dim, card: t.card, ppp };
            let painter = ui.ctx().layer_painter(egui::LayerId::background());
            painter.rect_filled(ui.ctx().content_rect(), 0, t.card);
            for (i, line) in LINES.iter().enumerate() {
                let at = egui::pos2(8.0, (i as u32 * ROW + 6) as f32) / ppp;
                let color = if line.dim { t.dim } else { t.fg };
                painter.text(at, egui::Align2::LEFT_TOP, line.text, egui::FontId::proportional(line.points), color);
            }
        });
    harness.run_steps(4);
    let image = harness.render().expect("rendered off screen");
    let c = *colors.borrow();
    (image, c)
}

/// `text` drawn by DirectWrite into a GDI bitmap as a Win32 app draws it: this PC's gamma, contrast and ClearType
/// level, in `mode`, on `bg`.
fn dwrite_reference(text: &str, ppem: f32, fg: Color32, bg: Color32, mode: DWRITE_RENDERING_MODE) -> RgbaImage {
    let font = std::path::PathBuf::from(std::env::var_os("WINDIR").expect("WINDIR")).join("Fonts/segoeui.ttf");
    let face = super::Drawer::new().expect("DirectWrite").face(&font).expect("Segoe UI");
    dwrite_text(text, &face, ppem, fg, bg, mode, None)
}

/// A face of a variable font file at the axis values `axes` (weight, optical size…).
fn variable_face(file: &str, axes: &[(DWRITE_FONT_AXIS_TAG, f32)]) -> IDWriteFontFace {
    use windows::core::Interface;
    let path = std::path::PathBuf::from(std::env::var_os("WINDIR").expect("WINDIR")).join("Fonts").join(file);
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    // SAFETY: DirectWrite calls with locals that outlive them.
    unsafe {
        let factory: IDWriteFactory6 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DirectWrite 6");
        let file = factory.CreateFontFileReference(PCWSTR(wide.as_ptr()), None).expect("the font file");
        let resource = factory.CreateFontResource(&file, 0).expect("a font resource");
        let mut ranges = vec![DWRITE_FONT_AXIS_RANGE::default(); resource.GetFontAxisCount() as usize];
        resource.GetFontAxisRanges(&mut ranges).expect("its axes");
        let mut values = vec![DWRITE_FONT_AXIS_VALUE::default(); ranges.len()];
        resource.GetDefaultFontAxisValues(&mut values).expect("its defaults");
        for v in &mut values {
            if let Some((_, value)) = axes.iter().find(|(tag, _)| *tag == v.axisTag) {
                v.value = *value;
            }
        }
        let tag = |t: DWRITE_FONT_AXIS_TAG| String::from_utf8_lossy(&t.0.to_le_bytes()).into_owned();
        let shown: Vec<String> =
            ranges.iter().zip(&values).map(|(r, v)| format!("{} {}..{} at {}", tag(r.axisTag), r.minValue, r.maxValue, v.value)).collect();
        println!("{}: {}", path.display(), shown.join(", "));
        resource.CreateFontFace(DWRITE_FONT_SIMULATIONS_NONE, &values).expect("an instance").cast().expect("a font face")
    }
}

/// `text` in `face` drawn by DirectWrite into a GDI bitmap as a Win32 app draws it: this PC's gamma and ClearType
/// level, its enhanced contrast or `contrast`, in `mode`, on `bg`.
fn dwrite_text(
    text: &str,
    face: &IDWriteFontFace,
    ppem: f32,
    fg: Color32,
    bg: Color32,
    mode: DWRITE_RENDERING_MODE,
    contrast: Option<f32>,
) -> RgbaImage {
    let (w, h) = (560u32, ROW);
    // SAFETY: plain DirectWrite and GDI calls on objects made here; the bitmap's bits are read within its size.
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DirectWrite");
        let target = factory.GetGdiInterop().unwrap().CreateBitmapRenderTarget(None, w, h).unwrap();
        target.SetPixelsPerDip(1.0).unwrap();
        let dc = target.GetMemoryDC();
        let bits = dib_bits(dc);
        fill(bits, w, h, bg);
        let sys = factory.CreateRenderingParams().unwrap();
        let contrast = contrast.unwrap_or_else(|| sys.GetEnhancedContrast());
        let params =
            factory.CreateCustomRenderingParams(sys.GetGamma(), contrast, sys.GetClearTypeLevel(), sys.GetPixelGeometry(), mode).unwrap();
        let codepoints: Vec<u32> = text.chars().map(u32::from).collect();
        let mut glyphs = vec![0u16; codepoints.len()];
        face.GetGlyphIndices(codepoints.as_ptr(), codepoints.len() as u32, glyphs.as_mut_ptr()).unwrap();
        let mut metrics = vec![DWRITE_GLYPH_METRICS::default(); glyphs.len()];
        face.GetGdiCompatibleGlyphMetrics(ppem, 1.0, None, false, glyphs.as_ptr(), glyphs.len() as u32, metrics.as_mut_ptr(), false)
            .unwrap();
        let mut font_metrics = DWRITE_FONT_METRICS::default();
        face.GetMetrics(&mut font_metrics);
        let per_unit = ppem / f32::from(font_metrics.designUnitsPerEm);
        let advances: Vec<f32> = metrics.iter().map(|m| (m.advanceWidth as f32 * per_unit).round()).collect();
        let run = DWRITE_GLYPH_RUN {
            fontFace: std::mem::ManuallyDrop::new(Some(face.clone())),
            fontEmSize: ppem,
            glyphCount: glyphs.len() as u32,
            glyphIndices: glyphs.as_ptr(),
            glyphAdvances: advances.as_ptr(),
            glyphOffsets: std::ptr::null(),
            isSideways: false.into(),
            bidiLevel: 0,
        };
        let baseline = 6.0 + (f32::from(font_metrics.ascent) * per_unit).round();
        target.DrawGlyphRun(8.0, baseline, DWRITE_MEASURING_MODE_GDI_CLASSIC, &run, &params, colorref(fg), None).unwrap();
        drop(std::mem::ManuallyDrop::into_inner(run.fontFace));
        read(bits, w, h)
    }
}

/// `text` drawn by GDI with ClearType, as Windows' classic controls draw theirs.
fn gdi_reference(text: &str, ppem: f32, fg: Color32, bg: Color32) -> RgbaImage {
    gdi_text(text, "Segoe UI", 400, CLEARTYPE_QUALITY, ppem, fg, bg).0
}

/// `text` drawn by GDI in the font `face` at `weight`, smoothed as `quality` asks; and the face GDI picked.
fn gdi_text(text: &str, face: &str, weight: i32, quality: FONT_QUALITY, ppem: f32, fg: Color32, bg: Color32) -> (RgbaImage, String) {
    let (w, h) = (560u32, ROW);
    // SAFETY: GDI calls on a memory DC and DIB made here; the bits are read within the DIB's size.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("a DIB");
        let old = SelectObject(dc, bitmap.into());
        let face: Vec<u16> = face.encode_utf16().chain(Some(0)).collect();
        let font = CreateFontW(
            -(ppem as i32),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            quality,
            0,
            PCWSTR(face.as_ptr()),
        );
        let old_font = SelectObject(dc, font.into());
        let _ = SetTextColor(dc, colorref(fg));
        let _ = SetBkColor(dc, colorref(bg));
        let _ = SetBkMode(dc, OPAQUE);
        let rect = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let _ = ExtTextOutW(dc, 8, 6, ETO_OPAQUE, Some(&rect), PCWSTR(wide.as_ptr()), wide.len() as u32, None);
        let _ = GdiFlush();
        let image = read(bits.cast(), w, h);
        let mut name = [0u16; 64];
        let n = GetTextFaceW(dc, Some(&mut name)).max(1) as usize - 1;
        let picked = String::from_utf16_lossy(&name[..n.min(name.len())]);
        SelectObject(dc, old_font);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        (image, picked)
    }
}

fn colorref(c: Color32) -> COLORREF {
    COLORREF(u32::from(c.r()) | u32::from(c.g()) << 8 | u32::from(c.b()) << 16)
}

/// The bits of the bitmap selected into `dc` (32-bit BGRA, top-down for DirectWrite's render target).
unsafe fn dib_bits(dc: HDC) -> *mut u8 {
    // SAFETY: `dc` is a memory DC with a DIB selected; GetObjectW fills `dib` within its size.
    unsafe {
        let bitmap = GetCurrentObject(dc, OBJ_BITMAP);
        let mut dib = DIBSECTION::default();
        GetObjectW(bitmap, std::mem::size_of::<DIBSECTION>() as i32, Some((&raw mut dib).cast()));
        dib.dsBm.bmBits.cast()
    }
}

unsafe fn fill(bits: *mut u8, w: u32, h: u32, c: Color32) {
    for i in 0..(w * h) as usize {
        // SAFETY: the caller's bitmap is w × h × 4 bytes.
        unsafe { std::ptr::copy_nonoverlapping([c.b(), c.g(), c.r(), 255].as_ptr(), bits.add(4 * i), 4) };
    }
}

unsafe fn read(bits: *const u8, w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        // SAFETY: the caller's bitmap is w × h × 4 bytes, top-down.
        let p = unsafe { std::slice::from_raw_parts(bits.add(4 * (y * w + x) as usize), 4) };
        Rgba([p[2], p[1], p[0], 255])
    })
}

/// How a piece of text reads: measured on its pixels against the text's colour and its background.
#[derive(Debug)]
struct Ink {
    /// Of pixels with any ink, the coverage reached by the darkest tenth: how full the strokes are drawn.
    peak: f32,
    /// Coverage weighted by itself: 1 when all the ink sits in full pixels, lower as it spreads into grey.
    crisp: f32,
    /// All the ink, in full pixels.
    ink: f32,
    /// Colour fringes: mean spread between channels on ink pixels, as a share of the text's contrast.
    fringe: f32,
    /// The ink's box, in pixels.
    width: u32,
    height: u32,
    /// Rows of the box whose ink is at least half full somewhere: the height strokes reach.
    x_height: u32,
}

fn luma(p: [u8; 3]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// The ink of `image` within `area` (x0, y0, x1, y1) of `fg` on `bg`; the box it fills, in `image`'s pixels.
fn measure(image: &RgbaImage, area: [u32; 4], fg: Color32, bg: Color32) -> (Ink, [u32; 4]) {
    let (lf, lb) = (luma([fg.r(), fg.g(), fg.b()]), luma([bg.r(), bg.g(), bg.b()]));
    let span = (lf - lb).abs().max(1.0);
    let mut covers = Vec::new();
    let (mut sum, mut sum2, mut fringe) = (0.0, 0.0, 0.0);
    let mut bounds = [u32::MAX, u32::MAX, 0, 0];
    let mut rows = std::collections::BTreeSet::new();
    for y in area[1]..area[3].min(image.height()) {
        for x in area[0]..area[2].min(image.width()) {
            let p = image.get_pixel(x, y).0;
            let c = ((luma([p[0], p[1], p[2]]) - lb) / (lf - lb)).clamp(-0.2, 1.3);
            if c > 0.06 {
                covers.push(c);
                sum += c;
                sum2 += c * c;
                let spread = f32::from(p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]));
                fringe += spread / span;
                bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x + 1), bounds[3].max(y + 1)];
                if c >= 0.5 {
                    rows.insert(y);
                }
            }
        }
    }
    covers.sort_by(f32::total_cmp);
    let n = covers.len().max(1);
    let peak = covers.get(n * 9 / 10).copied().unwrap_or(0.0);
    let ink = Ink {
        peak,
        crisp: if sum > 0.0 { sum2 / sum } else { 0.0 },
        ink: sum,
        fringe: fringe / n as f32,
        width: bounds[2].saturating_sub(bounds[0]),
        height: bounds[3].saturating_sub(bounds[1]),
        x_height: rows.len() as u32,
    };
    (ink, bounds)
}

/// Mean and largest difference of two crops' channels (0–255), over the size they share, top-left to top-left.
fn difference(a: &RgbaImage, b: &RgbaImage) -> (f32, u8) {
    let (w, h) = (a.width().min(b.width()), a.height().min(b.height()));
    let (mut sum, mut max, mut n) = (0u64, 0u8, 0u64);
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
            for c in 0..3 {
                let d = p[c].abs_diff(q[c]);
                sum += u64::from(d);
                max = max.max(d);
                n += 1;
            }
        }
    }
    (sum as f32 / n.max(1) as f32, max)
}

/// `parts` one under the other, each `zoom` times larger in whole pixels, on a mid grey.
fn stack(parts: &[RgbaImage], zoom: u32) -> RgbaImage {
    let width = parts.iter().map(|p| p.width()).max().unwrap_or(1) * zoom;
    let height = parts.iter().map(|p| p.height() * zoom + 6).sum::<u32>();
    let mut out = RgbaImage::from_pixel(width, height, Rgba([90, 90, 90, 255]));
    let mut top = 0;
    for part in parts {
        for (x, y, p) in part.enumerate_pixels() {
            for dy in 0..zoom {
                for dx in 0..zoom {
                    out.put_pixel(x * zoom + dx, top + y * zoom + dy, *p);
                }
            }
        }
        top += part.height() * zoom + 6;
    }
    out
}

fn crop(image: &RgbaImage, b: [u32; 4], margin: u32) -> RgbaImage {
    let (x0, y0) = (b[0].saturating_sub(margin), b[1].saturating_sub(margin));
    let (x1, y1) = ((b[2] + margin).min(image.width()), (b[3] + margin).min(image.height()));
    image::imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image()
}

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-preview");
    std::fs::create_dir_all(&dir).expect("target/ui-preview");
    dir
}

/// Pier's real pages through the window's renderer, with this PC's settings: the New conversation page, Settings.
fn pages(settings: &pier::settings::Settings) {
    let shots: [(&str, Option<&'static str>); 2] = [("screen-new", None), ("screen-settings", Some("appearance"))];
    for (name, page) in shots {
        let settings = settings.clone();
        let first = move |ctx: &egui::Context| {
            if let Some(key) = page {
                ctx.data_mut(|d| d.insert_temp(crate::app::settings_page::page_id(), key));
            }
        };
        let builder = Harness::builder().renderer(window_renderer());
        let mut harness = crate::app::preview::harness_with(builder, 1.0, egui::vec2(1280.0, 800.0), true, first, |app: &mut PierApp| {
            app.settings = settings;
            app.ws.recent = vec!["C:/work/blog".into()];
            app.settings_open = page.is_some();
        });
        // The wallpaper is read on another thread.
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(60));
            harness.run_steps(2);
        }
        let image = harness.render().expect("rendered off screen");
        image.save(out_dir().join(format!("{name}.png"))).expect("saved");
        println!("{name}: {}x{} px, {} px a point", image.width(), image.height(), harness.ctx.pixels_per_point());
    }
}

pub fn run() {
    let (settings, error) = pier::settings::load(&pier::settings::path());
    assert!(error.is_none(), "{error:?}");
    eframe::egui::epaint::text::set_subpixel_rgb(true);
    assert!(super::install(), "DirectWrite");
    let (card, c) = pier_card(&settings);
    card.save(out_dir().join("screen-card.png")).expect("saved");
    println!("{} px a point; fg {:?}, dim {:?}, card {:?}", c.ppp, c.fg, c.dim, c.card);
    println!(
        "{:<48} {:>5} {:>5} | {:>5} {:>5} {:>6} {:>6} {:>4} {:>3} {:>3} | {:>5} {:>4}",
        "", "px", "who", "peak", "crisp", "ink", "fringe", "w", "h", "xh", "vs DW", "max"
    );
    let mut parts = Vec::new();
    for (i, line) in LINES.iter().enumerate() {
        let color = if line.dim { c.dim } else { c.fg };
        let ppem = (line.points * c.ppp).round();
        let row = [0, i as u32 * ROW, card.width(), (i as u32 + 1) * ROW];
        let (pier_ink, b) = measure(&card, row, color, c.card);
        let pier_crop = crop(&card, b, 2);
        let mut row_parts = vec![pier_crop];
        let mut report = vec![("Pier", pier_ink)];
        for (who, image) in [
            ("DW", dwrite_reference(line.text, ppem, color, c.card, DWRITE_RENDERING_MODE_GDI_CLASSIC)),
            ("DWn", dwrite_reference(line.text, ppem, color, c.card, DWRITE_RENDERING_MODE_NATURAL)),
            ("GDI", gdi_reference(line.text, ppem, color, c.card)),
        ] {
            let (ink, b) = measure(&image, [0, 0, image.width(), image.height()], color, c.card);
            row_parts.push(crop(&image, b, 2));
            report.push((who, ink));
        }
        for (k, (who, ink)) in report.into_iter().enumerate() {
            // How far from DirectWrite's own pixels (classic, the mode Pier draws in), box to box.
            let off = difference(&row_parts[k], &row_parts[1]);
            println!(
                "{:<48} {:>5} {:>5} | {:>5.2} {:>5.2} {:>6.1} {:>6.2} {:>4} {:>3} {:>3} | {:>5.1} {:>4}",
                format!("{} ({})", line.text, if line.dim { "dim" } else { "fg" }),
                ppem,
                who,
                ink.peak,
                ink.crisp,
                ink.ink,
                ink.fringe,
                ink.width,
                ink.height,
                ink.x_height,
                off.0,
                off.1
            );
        }
        parts.extend(row_parts);
    }
    stack(&parts, 4).save(out_dir().join("screen-compare.png")).expect("saved");
    pages(&settings);
}

/// Lines of text drawn by Pier through the window's renderer, each on its background, `ROW` pixels apart; in Segoe UI
/// Semibold (Pier's `bold` family) if `semibold`. Sizes in points, at this PC's text size.
fn pier_lines(settings: &pier::settings::Settings, lines: &[(&'static str, f32, Color32, Color32)], semibold: bool) -> RgbaImage {
    let settings = settings.clone();
    let rows = lines.to_vec();
    let mut harness = Harness::builder()
        .renderer(window_renderer())
        .with_size(egui::vec2(640.0, ROW as f32 * rows.len() as f32 / 0.9 + 20.0))
        .build_ui(move |ui| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::app::style::apply(ui.ctx(), &settings);
            }
            ui.ctx().set_theme(egui::Theme::Dark);
            let ppp = ui.ctx().pixels_per_point();
            let painter = ui.ctx().layer_painter(egui::LayerId::background());
            let family = if semibold { crate::app::style::bold() } else { egui::FontFamily::Proportional };
            for (i, (text, points, color, bg)) in rows.iter().enumerate() {
                let top = (i as u32 * ROW) as f32;
                painter.rect_filled(egui::Rect::from_min_size(egui::pos2(0.0, top), egui::vec2(700.0, ROW as f32)) / ppp, 0, *bg);
                painter.text(
                    egui::pos2(8.0, top + 6.0) / ppp,
                    egui::Align2::LEFT_TOP,
                    *text,
                    egui::FontId::new(*points, family.clone()),
                    *color,
                );
            }
        });
    harness.run_steps(4);
    harness.render().expect("rendered off screen")
}

/// The words of the Models page drawn in other ways, to choose by eye at 100 % which reads sharpest: Pier as now
/// (as Windows draws Segoe UI), Pier in Semibold, Segoe UI Variable a little heavier, and Windows' grey smoothing. `target/ui-preview/fonts.png` (as on screen) and `fonts-zoom.png`.
pub fn fonts() {
    let (settings, _) = pier::settings::load(&pier::settings::path());
    eframe::egui::epaint::text::set_subpixel_rgb(true);
    assert!(super::install(), "DirectWrite");
    let (fg, dim, card, button) = (Color32::from_gray(236), Color32::from_gray(188), Color32::from_gray(27), Color32::from_gray(55));
    // In points: at 90 %, 14 pt is drawn at 13 px and 12 pt at 11 px.
    let lines: [(&str, f32, Color32, Color32); 4] = [
        ("+ Ollama   + LM Studio   + llama.cpp server   + vLLM", 14.0, fg, button),
        ("Subscriptions   Open Pi to sign in…", 14.0, fg, card),
        ("Claude Pro or Max, ChatGPT Plus or Pro, GitHub Copilot…:", 12.0, dim, card),
        ("A server on this PC (Ollama, LM Studio, llama.cpp, vLLM) or any", 12.0, dim, card),
    ];
    let px = |points: f32| (points * 0.9).round();
    let mut parts = Vec::new();
    println!("{:<3} {:<44} {:<32} {:>4} {:>5} {:>6} {:>5} {:>6}", "", "drawn by", "line", "px", "w", "full", "crisp", "ink");
    let add = |tag: &str, name: &str, rows: Vec<RgbaImage>, parts: &mut Vec<RgbaImage>| {
        parts.push(
            gdi_text(
                &format!("{tag}: {name}"),
                "Segoe UI Semibold",
                400,
                CLEARTYPE_QUALITY,
                12.0,
                Color32::from_gray(150),
                Color32::from_gray(12),
            )
            .0,
        );
        for (row, (text, points, color, bg)) in rows.into_iter().zip(lines) {
            let (ink, b) = measure(&row, [0, 0, row.width(), row.height()], color, bg);
            // Pixels lit on all three sub-pixels, nearly to the text's colour: how much of the ink fills whole pixels.
            let full = full_pixels(&row, b, color, bg);
            println!(
                "{tag:<3} {name:<44} {:<32} {:>4} {:>5} {:>6.3} {:>5.2} {:>6.1}",
                text.chars().take(32).collect::<String>(),
                px(points),
                ink.width,
                full as f32 / ink.ink.max(1.0),
                ink.crisp,
                ink.ink
            );
            parts.push(row);
        }
    };
    for (tag, name, semibold) in
        [("A", "Pier now: Segoe UI as Windows draws it", false), ("D", "Pier in Segoe UI Semibold (as Subscriptions)", true)]
    {
        let image = pier_lines(&settings, &lines, semibold);
        let rows = (0..lines.len() as u32)
            .map(|i| {
                let mut row = RgbaImage::from_pixel(560, ROW, image.get_pixel(1, i * ROW + 1).to_owned());
                let part = image::imageops::crop_imm(&image, 0, i * ROW, image.width().min(560), ROW).to_image();
                image::imageops::replace(&mut row, &part, 0, 0);
                row
            })
            .collect();
        add(tag, name, rows, &mut parts);
    }
    let variable = variable_face("SegUIVar.ttf", &[(DWRITE_FONT_AXIS_TAG_WEIGHT, 500.0)]);
    let rows = lines
        .iter()
        .map(|(text, points, color, bg)| dwrite_text(text, &variable, px(*points), *color, *bg, DWRITE_RENDERING_MODE_GDI_CLASSIC, None))
        .collect();
    add("E", "Segoe UI Variable, weight 500 (DirectWrite)", rows, &mut parts);
    let rows = lines
        .iter()
        .map(|(text, points, color, bg)| gdi_text(text, "Segoe UI", 400, ANTIALIASED_QUALITY, px(*points), *color, *bg).0)
        .collect();
    add("F", "Segoe UI, Windows' grey smoothing (GDI)", rows, &mut parts);
    let height = parts.iter().map(RgbaImage::height).sum();
    let mut sheet = RgbaImage::from_pixel(560, height, Rgba([12, 12, 12, 255]));
    let mut top = 0;
    for part in &parts {
        image::imageops::replace(&mut sheet, part, 0, i64::from(top));
        top += part.height();
    }
    sheet.save(out_dir().join("fonts.png")).expect("saved");
    let left = image::imageops::crop_imm(&sheet, 0, 0, 300, height).to_image();
    stack(&[left], 3).save(out_dir().join("fonts-zoom.png")).expect("saved");
}

/// Pixels of `b` whose three channels all reach 85 % of the way from `bg` to `fg`.
fn full_pixels(image: &RgbaImage, b: [u32; 4], fg: Color32, bg: Color32) -> u32 {
    let mut n = 0;
    for y in b[1]..b[3] {
        for x in b[0]..b[2] {
            let p = image.get_pixel(x, y).0;
            let lit = (0..3).all(|c| {
                let (f, g) = (f32::from(fg.to_array()[c]), f32::from(bg.to_array()[c]));
                (f32::from(p[c]) - g) / (f - g) >= 0.85
            });
            n += u32::from(lit);
        }
    }
    n
}

/// How an icon comes beside text in Pier: laid out in a row, in a button, painted.
const WAYS: [&str; 3] = ["row", "button", "painted"];
/// The icon's size and the text's, as Pier pairs them.
const PAIRS: [(f32, egui::TextStyle); 6] = [
    (12.0, egui::TextStyle::Small),
    (13.0, egui::TextStyle::Small),
    (14.0, egui::TextStyle::Small),
    (14.0, egui::TextStyle::Body),
    (16.0, egui::TextStyle::Body),
    (16.0, egui::TextStyle::Small),
];

/// How far, in pixels, the middle of an icon is under the middle of the capital beside it (over it: negative), for every
/// text size of the settings on screens of every scale, at three heights between two pixels each. The way, the pair,
/// the pixels a point, the gap.
pub fn level() -> Vec<(&'static str, usize, f32, f32)> {
    use crate::app::{icons, style};
    eframe::egui::epaint::text::set_subpixel_rgb(true);
    let mut out = Vec::new();
    for screen in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for size in pier::settings::TEXT_SIZES {
            let settings = pier::settings::Settings { text_size: size, ..Default::default() };
            type Spots = Vec<(&'static str, usize, egui::Rect, egui::Rect)>;
            let spots: Rc<RefCell<Spots>> = Rc::default();
            let seen = spots.clone();
            let mut harness =
                Harness::builder().renderer(window_renderer()).with_pixels_per_point(screen).with_size(egui::vec2(260.0, 2900.0)).build_ui(
                    move |ui| {
                        if ui.ctx().cumulative_pass_nr() == 0 {
                            style::apply(ui.ctx(), &settings);
                        }
                        ui.ctx().set_theme(egui::Theme::Dark);
                        ui.painter().rect_filled(ui.ctx().content_rect(), 0, Color32::BLACK);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        let mut spots = Vec::new();
                        for (p, (side, text)) in PAIRS.iter().enumerate() {
                            for _ in 0..3 {
                                ui.add_space(0.37); // between two pixels, another place each time
                                let icon = || style::image(icons::PLUS, *side).tint(Color32::WHITE);
                                let word = || egui::RichText::new("H").text_style(text.clone()).color(Color32::WHITE);
                                ui.horizontal(|ui| {
                                    let i = ui.add(icon()).rect;
                                    let w = ui.label(word()).rect;
                                    spots.push((WAYS[0], p, i, w));
                                });
                                let r = ui.add(egui::Button::image_and_text(icon(), word()).frame(false)).rect;
                                let i = egui::Rect::from_min_size(r.min, egui::vec2(side + 2.0, r.height()));
                                spots.push((WAYS[1], p, i, egui::Rect::from_min_max(egui::pos2(i.right() + 1.0, r.top()), r.max)));
                                let (r, _) = ui.allocate_exact_size(egui::vec2(60.0, 28.0), egui::Sense::hover());
                                let i = egui::Rect::from_min_size(r.min, egui::vec2(20.0, r.height()));
                                style::paint_icon(ui, icons::PLUS, i, *side, Color32::WHITE);
                                let g = ui.painter().layout_no_wrap("H".into(), text.resolve(ui.style()), Color32::WHITE);
                                let at = egui::pos2(r.left() + 26.0, r.center().y - g.size().y / 2.0);
                                let w = egui::Rect::from_min_size(at, g.size());
                                ui.painter().galley(at, g, Color32::WHITE);
                                spots.push((WAYS[2], p, i, w));
                            }
                        }
                        *seen.borrow_mut() = spots;
                    },
                );
            harness.run_steps(4);
            let ppp = harness.ctx.pixels_per_point();
            let image = harness.render().expect("rendered off screen");
            // The middle of the light in `r`, down the picture.
            let middle = |r: egui::Rect| {
                let (mut sum, mut at) = (0.0, 0.0);
                for y in (r.top() * ppp - 3.0).max(0.0) as u32..((r.bottom() * ppp + 3.0) as u32).min(image.height()) {
                    for x in (r.left() * ppp) as u32..((r.right() * ppp) as u32).min(image.width()) {
                        let light = luma([image[(x, y)][0], image[(x, y)][1], image[(x, y)][2]]);
                        sum += light;
                        at += light * (y as f32 + 0.5);
                    }
                }
                at / sum
            };
            out.extend(spots.borrow().iter().map(|(way, pair, i, w)| (*way, *pair, ppp, middle(*i) - middle(*w))));
        }
    }
    out
}

/// Each capital in a project's mark, at every size of mark, text and screen: the letter, the screen's scale, the mark's
/// side, and how many pixels the letter's middle is right of the mark's, and below it.
pub fn marks() -> Vec<(char, f32, f32, f32, f32)> {
    use crate::app::style;
    const SIDES: [f32; 5] = [14.0, 16.0, 20.0, 28.0, 44.0];
    eframe::egui::epaint::text::set_subpixel_rgb(true);
    let mut out = Vec::new();
    for screen in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for size in pier::settings::TEXT_SIZES {
            let settings = pier::settings::Settings { text_size: size, ..Default::default() };
            let spot = |i: usize, side: usize| {
                let at = egui::pos2(8.0 + side as f32 * 50.37, 8.0 + i as f32 * 50.37); // between two pixels
                egui::Rect::from_min_size(at, egui::Vec2::splat(SIDES[side]))
            };
            let mut harness =
                Harness::builder().renderer(window_renderer()).with_pixels_per_point(screen).with_size(egui::vec2(460.0, 2200.0)).build_ui(
                    move |ui| {
                        if ui.ctx().cumulative_pass_nr() == 0 {
                            style::apply(ui.ctx(), &settings);
                        }
                        ui.ctx().set_theme(egui::Theme::Dark);
                        ui.painter().rect_filled(ui.ctx().content_rect(), 0, Color32::BLACK);
                        for (i, letter) in ('A'..='Z').enumerate() {
                            for side in 0..SIDES.len() {
                                let grey = Some([90, 90, 90]);
                                style::paint_project_mark_as(ui.painter(), spot(i, side), &letter.to_string(), 0, grey, None, None);
                            }
                        }
                    },
                );
            harness.run_steps(4);
            let ppp = harness.ctx.pixels_per_point();
            let image = harness.render().expect("rendered off screen");
            for (i, letter) in ('A'..='Z').enumerate() {
                for (side, points) in SIDES.iter().enumerate() {
                    let r = spot(i, side);
                    // The mark's first pixel, and how many it takes: the ground of a black page.
                    let on = |x: u32, y: u32| image[(x, y)][1] > 30;
                    let (cx, cy) = ((r.center().x * ppp) as u32, (r.center().y * ppp) as u32);
                    let (left, top) = ((0..cx).rev().find(|x| !on(*x, cy)).unwrap() + 1, (0..cy).rev().find(|y| !on(cx, *y)).unwrap() + 1);
                    let n = (left..).find(|x| !on(*x, cy)).unwrap() - left;
                    let ground = f32::from(image[(left, top)][1]);
                    let light = |x: u32, y: u32| {
                        let p = image[(left + x, top + y)];
                        ((f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2])) / 3.0 - ground).max(0.0) / (255.0 - ground)
                    };
                    let columns: Vec<f32> = (0..n).map(|x| (0..n).map(|y| light(x, y)).fold(0.0, f32::max)).collect();
                    let rows: Vec<f32> = (0..n).map(|y| (0..n).map(|x| light(x, y)).fold(0.0, f32::max)).collect();
                    let off = |lines: &[f32]| style::ink_middle(lines) - n as f32 / 2.0;
                    out.push((letter, ppp, *points, off(&columns), off(&rows)));
                }
            }
        }
    }
    out
}
