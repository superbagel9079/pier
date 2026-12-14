//! Everything related to text, fonts, text layout, cursors etc.

pub mod cursor;
mod face_store;
mod family;
mod font_data;
mod font_definitions;
mod font_face;
mod font_id;
mod font_provider;
mod font_tweak;
mod fonts;
mod galley_cache;
mod glyph_atlas;
mod glyph_rasterizer;
mod index;
mod styled_metrics;
mod text_layout;
mod text_layout_types;
mod unicode;

pub use {
    font_data::{Blob, FontData, FontVariationAxis},
    font_definitions::{FontDefinitions, FontInsert, FontPriority, InsertFontFamily},
    font_id::{FontFamily, FontId},
    font_provider::{FallbackRequest, FontProvider},
    font_tweak::{FontTweak, HintingTarget, SmoothHinting},
    fonts::{Fonts, FontsView, MAX_GLYPH_SIZE, MissingGlyphPolicy, ViewportKey},
    glyph_rasterizer::{
        GlyphBitmap, GlyphRasterizer, GlyphRasterizerRequest, RasterizedGlyph,
        has_emoji_presentation,
    },
    index::{ByteIndex, ByteRange, ByteRangeExt, CharIndex, CharRange, CharRangeExt},
    text_layout_types::*,
};

/// Pier: draw coverage glyphs per sub-pixel (red, green, blue), as ClearType does.
///
/// Such a glyph is stored in the atlas as `(r, g, b, 0)`: an alpha of zero with color, which no premultiplied color
/// is, so a renderer can tell it apart. Only a renderer that blends each channel on its own (dual-source blending, see
/// Pier's egui-wgpu) may turn this on; any other would add the glyph's light instead of covering.
static SUBPIXEL_RGB: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Pier: turn sub-pixel glyphs on or off. Set it before any text is drawn: glyphs already in the atlas stay as they are.
pub fn set_subpixel_rgb(on: bool) {
    SUBPIXEL_RGB.store(on, core::sync::atomic::Ordering::Relaxed);
}

/// Pier: are glyphs drawn per sub-pixel?
pub fn subpixel_rgb() -> bool {
    SUBPIXEL_RGB.load(core::sync::atomic::Ordering::Relaxed)
}

/// Pier: a glyph drawn by someone else (the system's own text rasterizer), as sub-pixel coverage.
pub struct ExternalGlyph {
    pub width: usize,
    pub height: usize,
    /// Red, green, blue coverage of each pixel, row by row.
    pub rgb: Vec<[u8; 3]>,
    /// From the glyph's origin on its baseline to the bitmap's top-left, in physical pixels (y down).
    pub left: i32,
    pub top: i32,
}

/// Pier: draws a glyph of the font named `name` (its key in the font definitions): its id, its size in pixels, its
/// origin's offset across a pixel. `None`: not drawn here, epaint draws it; `Some(None)`: nothing to draw (a space).
pub type SystemGlyphs = dyn Fn(&str, u16, f32, f32) -> Option<Option<ExternalGlyph>> + Send + Sync;

static EXTERNAL: std::sync::RwLock<Option<std::sync::Arc<SystemGlyphs>>> = std::sync::RwLock::new(None);

/// Pier: who draws the sub-pixel glyphs of the fonts it knows; `None`: epaint. Set before any text is drawn.
pub fn set_glyph_rasterizer(r: Option<std::sync::Arc<SystemGlyphs>>) {
    *EXTERNAL.write().unwrap_or_else(|e| e.into_inner()) = r;
}

pub(crate) fn glyph_rasterizer() -> Option<std::sync::Arc<SystemGlyphs>> {
    EXTERNAL.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Pier: how far the system's own text moves on after a glyph of the font named `name` (its id, its size in pixels),
/// for glyphs drawn on whole pixels (Windows' GDI-compatible layout): `(whole, design)`, its advance on whole pixels
/// and its advance as designed, unhinted, in pixels. `None`: epaint's own advances, at sub-pixel positions.
///
/// A glyph hinted for whole pixels is drawn wider than its design at small sizes: at the design's advances the
/// letters ran into each other here and left gaps there.
pub type SystemAdvances = dyn Fn(&str, u16, f32) -> Option<(f32, f32)> + Send + Sync;

static ADVANCES: std::sync::RwLock<Option<std::sync::Arc<SystemAdvances>>> = std::sync::RwLock::new(None);

/// Pier: where the glyphs of the fonts it knows are placed (with sub-pixel text); `None`: epaint. Set before any text
/// is laid out: galleys already laid out keep their places.
pub fn set_glyph_advances(a: Option<std::sync::Arc<SystemAdvances>>) {
    *ADVANCES.write().unwrap_or_else(|e| e.into_inner()) = a;
}

pub(crate) fn glyph_advances() -> Option<std::sync::Arc<SystemAdvances>> {
    if !subpixel_rgb() {
        return None;
    }
    ADVANCES.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Suggested character to use to replace those in password text fields.
pub const PASSWORD_REPLACEMENT_CHAR: char = '•';

/// Controls how we render text
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct TextOptions {
    /// Maximum size of the font texture.
    pub max_texture_side: usize,

    /// Controls how to convert glyph colors when writing to the font atlas.
    pub color_transfer_function: crate::FontColorTransferFunction,

    /// Whether to enable font hinting
    ///
    /// (round some font coordinates to pixels for sharper text).
    ///
    /// Default is `true`.
    pub font_hinting: bool,

    /// Enable sub-pixel binning for glyphs.
    ///
    /// Sub-pixel binning renders each glyph at up to four fractional horizontal offsets,
    /// giving more even kerning at the cost of more atlas space.
    ///
    /// It also lead to text looking more blurry.
    ///
    /// This is always disabled for CJK characters (which have too many unique glyphs).
    ///
    /// Can be overridden per font with [`FontTweak::subpixel_binning`].
    ///
    /// Default: `true`.
    pub subpixel_binning: bool,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self {
            max_texture_side: 2048, // Small but portable
            color_transfer_function: crate::FontColorTransferFunction::default(),
            font_hinting: true,
            subpixel_binning: true,
        }
    }
}
