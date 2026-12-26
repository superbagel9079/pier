//! Pier's text drawn by Windows itself (DirectWrite), as Windows' own apps draw theirs: ClearType as GDI draws it
//! (strokes on whole pixels, sub-pixels across, no smoothing up and down), with the hints Microsoft tuned into Segoe
//! UI and the ClearType settings of this PC. Drawn by epaint, the same fonts looked soft beside every other window.
//!
//! Only Pier's own fonts (`style::fonts`: interface, its semibold, code) go through here; the rest (emoji, egui's
//! fallbacks) stay epaint's.

use eframe::egui::epaint::text::{ExternalGlyph, set_glyph_advances, set_glyph_rasterizer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::PCWSTR;

/// Each font's key in the font definitions, and its file.
static FILES: RwLock<Vec<(String, PathBuf)>> = RwLock::new(Vec::new());

/// The fonts drawn by Windows: called again when the settings change the fonts.
pub fn use_fonts(files: Vec<(String, PathBuf)>) {
    *FILES.write().unwrap_or_else(|e| e.into_inner()) = files;
}

/// Windows draws Pier's fonts from now on. False if DirectWrite cannot be had (epaint goes on drawing them).
pub fn install() -> bool {
    if DRAWER.with(|d| d.borrow().is_none()) {
        return false;
    }
    set_glyph_rasterizer(Some(Arc::new(|name: &str, glyph, ppem, x| draw(name, glyph, ppem, x))));
    set_glyph_advances(Some(Arc::new(|name: &str, glyph, ppem| advance(name, glyph, ppem))));
    true
}

/// How this PC wants ClearType: its strength, and which way its sub-pixels run.
struct Tuning {
    level: f32,
    bgr: bool,
}

/// A font's advances by glyph and size (its bits): on whole pixels, and as designed (see `advance`).
type Advances = HashMap<(u16, u32), Option<(f32, f32)>>;

struct Drawer {
    factory: IDWriteFactory,
    tuning: Tuning,
    faces: HashMap<PathBuf, Option<IDWriteFontFace>>,
    advances: HashMap<PathBuf, Advances>,
}

thread_local! {
    // DirectWrite's objects stay on the thread that made them: epaint draws glyphs on the UI thread.
    static DRAWER: RefCell<Option<Drawer>> = RefCell::new(Drawer::new());
}

impl Drawer {
    fn new() -> Option<Self> {
        // SAFETY: plain DirectWrite calls; every pointer passed lives through the call.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
            let params = factory.CreateRenderingParams().ok()?;
            let tuning =
                Tuning { level: params.GetClearTypeLevel().clamp(0.0, 1.0), bgr: params.GetPixelGeometry() == DWRITE_PIXEL_GEOMETRY_BGR };
            Some(Self { factory, tuning, faces: HashMap::new(), advances: HashMap::new() })
        }
    }

    fn face(&mut self, path: &Path) -> Option<IDWriteFontFace> {
        let factory = &self.factory;
        self.faces
            .entry(path.to_path_buf())
            .or_insert_with(|| {
                let wide: Vec<u16> = path.as_os_str().encode_wide_z();
                // SAFETY: `wide` ends in a 0 and outlives the call; the out-pointers are locals.
                unsafe {
                    let file = factory.CreateFontFileReference(PCWSTR(wide.as_ptr()), None).ok()?;
                    let mut supported = windows::core::BOOL(0);
                    let mut file_type = DWRITE_FONT_FILE_TYPE_UNKNOWN;
                    let mut face_type = DWRITE_FONT_FACE_TYPE_UNKNOWN;
                    let mut faces = 0;
                    file.Analyze(&mut supported, &mut file_type, Some(&mut face_type), &mut faces).ok()?;
                    if !supported.as_bool() {
                        return None;
                    }
                    factory.CreateFontFace(face_type, &[Some(file)], 0, DWRITE_FONT_SIMULATIONS_NONE).ok()
                }
            })
            .clone()
    }
}

trait WideZ {
    fn encode_wide_z(&self) -> Vec<u16>;
}

impl WideZ for std::ffi::OsStr {
    fn encode_wide_z(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().chain(std::iter::once(0)).collect()
    }
}

fn file(name: &str) -> Option<PathBuf> {
    FILES.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(n, _)| n == name).map(|(_, p)| p.clone())
}

/// Where GDI-compatible text goes on after `glyph` at `ppem`: its advance on whole pixels as Windows lays it out (the
/// font's hints widen small letters), and as designed. Only for classic text: natural text keeps the design's.
fn advance(name: &str, glyph: u16, ppem: f32) -> Option<(f32, f32)> {
    if !classic() {
        return None;
    }
    let path = file(name)?;
    DRAWER.with_borrow_mut(|drawer| {
        let drawer = drawer.as_mut()?;
        if let Some(known) = drawer.advances.get(&path).and_then(|a| a.get(&(glyph, ppem.to_bits()))) {
            return *known;
        }
        let face = drawer.face(&path)?;
        // SAFETY: one glyph's metrics into locals.
        let found = unsafe {
            let (mut whole, mut design, mut font) =
                (DWRITE_GLYPH_METRICS::default(), DWRITE_GLYPH_METRICS::default(), DWRITE_FONT_METRICS::default());
            face.GetMetrics(&mut font);
            let measured = face.GetGdiCompatibleGlyphMetrics(ppem, 1.0, None, false, &glyph, 1, &mut whole, false).is_ok()
                && face.GetDesignGlyphMetrics(&glyph, 1, &mut design, false).is_ok();
            let per_unit = ppem / f32::from(font.designUnitsPerEm.max(1));
            measured.then(|| ((whole.advanceWidth as f32 * per_unit).round(), design.advanceWidth as f32 * per_unit))
        };
        drawer.advances.entry(path).or_default().insert((glyph, ppem.to_bits()), found);
        found
    })
}

fn draw(name: &str, glyph: u16, ppem: f32, x: f32) -> Option<Option<ExternalGlyph>> {
    let path = file(name)?;
    DRAWER.with_borrow_mut(|drawer| {
        let drawer = drawer.as_mut()?;
        let face = drawer.face(&path)?;
        Some(rasterize(&drawer.factory, &drawer.tuning, face, glyph, ppem, x))
    })
}

/// GDI's ClearType, as Explorer and Windows' classic apps draw text: each stroke snapped to whole pixels, each letter
/// on a whole pixel. The browser's "natural" mode (`PIER_TEXT=natural`) keeps a stroke's exact width and place, so at
/// Pier's sizes a 1.3 px stem lay across two pixels with colour on both sides: softer than the rest of Windows.
fn classic() -> bool {
    static CLASSIC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CLASSIC.get_or_init(|| std::env::var("PIER_TEXT").is_ok_and(|v| v != "natural") || std::env::var_os("PIER_TEXT").is_none())
}
fn mode() -> DWRITE_RENDERING_MODE {
    if classic() { DWRITE_RENDERING_MODE_GDI_CLASSIC } else { DWRITE_RENDERING_MODE_NATURAL }
}
fn measuring() -> DWRITE_MEASURING_MODE {
    if classic() { DWRITE_MEASURING_MODE_GDI_CLASSIC } else { DWRITE_MEASURING_MODE_NATURAL }
}

/// One glyph as ClearType coverage; `None` when it covers nothing.
fn rasterize(factory: &IDWriteFactory, tuning: &Tuning, face: IDWriteFontFace, glyph: u16, ppem: f32, x: f32) -> Option<ExternalGlyph> {
    let advance = 0.0f32;
    let run = DWRITE_GLYPH_RUN {
        fontFace: std::mem::ManuallyDrop::new(Some(face)),
        fontEmSize: ppem,
        glyphCount: 1,
        glyphIndices: &glyph,
        glyphAdvances: &advance,
        glyphOffsets: std::ptr::null(),
        isSideways: false.into(),
        bidiLevel: 0,
    };
    // SAFETY: `run` and what it points at live through the calls; the buffer is as large as the bounds say.
    let drawn = unsafe {
        (|| {
            let analysis =
                factory.CreateGlyphRunAnalysis(&run, 1.0, None, mode(), measuring(), if classic() { 0.0 } else { x }, 0.0).ok()?;
            let bounds = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_CLEARTYPE_3x1).ok()?;
            let (width, height) = ((bounds.right - bounds.left).max(0) as usize, (bounds.bottom - bounds.top).max(0) as usize);
            if width == 0 || height == 0 {
                return None;
            }
            let mut bytes = vec![0u8; width * height * 3];
            analysis.CreateAlphaTexture(DWRITE_TEXTURE_CLEARTYPE_3x1, &bounds, &mut bytes).ok()?;
            Some((bounds, width, height, bytes))
        })()
    };
    drop(std::mem::ManuallyDrop::into_inner(run.fontFace));
    let (bounds, width, height, bytes) = drawn?;
    let rgb = tune(&bytes, tuning);
    if rgb.iter().all(|p| *p == [0; 3]) {
        return None;
    }
    Some(ExternalGlyph { width, height, rgb, left: bounds.left, top: bounds.top })
}

/// The PC's ClearType settings on raw coverage: its strength (towards grey) and the order of its sub-pixels. Its
/// contrast and gamma are the shader's: they depend on the text's colour (egui_dual.wgsl).
fn tune(bytes: &[u8], t: &Tuning) -> Vec<[u8; 3]> {
    bytes
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            let grey = (u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])) as f32 / 3.0;
            let mut out = [p[0], p[1], p[2]].map(|v| (grey + (f32::from(v) - grey) * t.level).round().clamp(0.0, 255.0) as u8);
            if t.bgr {
                out.swap(0, 2);
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod probe;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Pier's text through the window's own pipeline, beside DirectWrite's and GDI's: cargo test --bin pier as_on_screen -- --ignored --nocapture"]
    fn as_on_screen() {
        super::probe::run();
    }

    #[test]
    #[ignore = "the Models page's words in other fonts, as GDI draws them: cargo test --bin pier fonts_side_by_side -- --ignored --nocapture"]
    fn fonts_side_by_side() {
        super::probe::fonts();
    }

    #[test]
    #[ignore = "an icon level with its text at every text size and screen scale: cargo test --bin pier icons_are_level -- --ignored --nocapture"]
    fn icons_are_level_with_their_text_at_every_size() {
        let gaps = super::probe::level();
        let mut scales: Vec<f32> = gaps.iter().map(|g| g.2).collect();
        scales.sort_by(f32::total_cmp);
        scales.dedup();
        for s in &scales {
            print!("{s:.3} px a point:");
            for way in ["row", "button", "painted"] {
                let of: Vec<f32> = gaps.iter().filter(|g| g.2 == *s && g.0 == way).map(|g| g.3).collect();
                let (lo, hi) = of.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
                print!("  {way} {lo:+.2}..{hi:+.2} (mean {:+.2})", of.iter().sum::<f32>() / of.len() as f32);
            }
            println!();
        }
        let worst = gaps.iter().max_by(|a, b| a.3.abs().total_cmp(&b.3.abs())).unwrap();
        println!("worst: {worst:?}");
        let mut far: Vec<_> = gaps.iter().filter(|g| g.3.abs() > 0.7).collect();
        far.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!("{} of {} over 0.7: {far:.2?}", far.len(), gaps.len());
        assert!(worst.3.abs() <= 1.0, "an icon more than a pixel off: {worst:?}");
    }

    #[test]
    #[ignore = "a project's letter in the middle of its mark at every size: cargo test --bin pier letters_are_centred -- --ignored --nocapture"]
    fn letters_are_centred_in_their_mark_at_every_size() {
        let marks = super::probe::marks();
        // On whole pixels, a letter can be half a pixel off; the rest is the light of its edges, blended.
        let mut off: Vec<_> = marks.iter().filter(|m| m.3.abs().max(m.4.abs()) > 0.75).collect();
        off.sort_by(|a, b| b.3.abs().max(b.4.abs()).total_cmp(&a.3.abs().max(a.4.abs())));
        println!("{} of {} off: {:.2?}", off.len(), marks.len(), &off[..off.len().min(20)]);
        assert!(off.is_empty(), "a letter off the middle of its mark");
    }

    #[test]
    fn windows_draws_a_letter_of_segoe_ui() {
        let Some(windir) = std::env::var_os("WINDIR") else { return };
        let font = PathBuf::from(windir).join("Fonts/segoeui.ttf");
        if !font.is_file() {
            return;
        }
        use_fonts(vec![("ui".into(), font)]);
        // Glyph 0 is .notdef, a box: something is drawn, above the baseline.
        let g = draw("ui", 0, 14.0, 0.25).expect("Pier's font").expect("a box");
        assert!(g.width > 2 && g.height > 4 && g.top < 0, "{}x{} at {}", g.width, g.height, g.top);
        assert!(g.rgb.iter().any(|p| p.iter().any(|c| *c > 200)));
        assert!(draw("emoji", 0, 14.0, 0.0).is_none(), "a font Pier does not name is epaint's");
        if classic() {
            let (whole, design) = advance("ui", 0, 11.0).expect("an advance");
            assert!(whole == whole.round() && (whole - design).abs() < 2.0, "{whole} for {design}");
        }
    }

    #[test]
    fn the_sub_pixels_follow_the_screen() {
        let t = Tuning { level: 1.0, bgr: true };
        assert_eq!(tune(&[0, 128, 255], &t), [[255, 128, 0]], "red is on the right of a BGR screen");
        let grey = Tuning { level: 0.0, bgr: false };
        assert_eq!(tune(&[0, 120, 255], &grey), [[125, 125, 125]], "no ClearType: the same on all three");
    }
}
