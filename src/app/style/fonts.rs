//! The fonts Pier offers and how they are given to egui.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use pier::settings::Settings;
use std::path::Path;
use std::sync::Arc;

/// The family for semibold text (titles, Markdown's **strong**); it always exists, falling back to the regular fonts.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// The interface fonts Pier offers: name, file, its semibold's file (in Windows' Fonts folder).
const UI_FONTS: [(&str, &str, &str); 6] = [
    ("Segoe UI", "segoeui.ttf", "seguisb.ttf"),
    ("Arial", "arial.ttf", "arialbd.ttf"),
    ("Calibri", "calibri.ttf", "calibrib.ttf"),
    ("Verdana", "verdana.ttf", "verdanab.ttf"),
    ("Tahoma", "tahoma.ttf", "tahomabd.ttf"),
    ("Trebuchet MS", "trebuc.ttf", "trebucbd.ttf"),
];
/// The code fonts Pier offers: name, file.
const CODE_FONTS: [(&str, &str); 7] = [
    ("Cascadia Mono", "CascadiaMono.ttf"),
    // No file of its own: the interface's.
    (SAME_AS_UI, ""),
    ("JetBrains Mono", "JetBrainsMono-Regular.ttf"),
    ("Cascadia Code", "CascadiaCode.ttf"),
    ("Consolas", "consola.ttf"),
    ("Lucida Console", "lucon.ttf"),
    ("Courier New", "cour.ttf"),
];

/// The code font that is the interface font: code in the same letters as the rest.
const SAME_AS_UI: &str = "Interface font";

/// JetBrains Mono comes with Pier (SIL Open Font License, assets/fonts/JetBrainsMono-OFL.txt).
const JETBRAINS_MONO: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

fn fonts_folder() -> std::path::PathBuf {
    std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts")
}

/// A font file in Windows' Fonts folder, or in the user's own (fonts installed "for me only", as JetBrains Mono often is).
fn font_file(file: &str) -> std::path::PathBuf {
    let system = fonts_folder().join(file);
    let mine = std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Microsoft/Windows/Fonts").join(file));
    if let Some(mine) = mine.filter(|p| !system.is_file() && p.is_file()) {
        return mine;
    }
    // Not installed: the copy Pier brings, written once to its own folder (DirectWrite reads fonts from files).
    if file == "JetBrainsMono-Regular.ttf" && !system.is_file() {
        let ours =
            std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Pier/fonts").join(file);
        if !ours.is_file() {
            let _ = std::fs::create_dir_all(ours.with_file_name("")).and_then(|()| pier::files::write_atomic(&ours, JETBRAINS_MONO));
        }
        if ours.is_file() {
            return ours;
        }
    }
    system
}

/// The fonts of each list this PC has (interface, code); looked up once.
pub fn installed_fonts() -> &'static (Vec<&'static str>, Vec<&'static str>) {
    static FOUND: std::sync::OnceLock<(Vec<&str>, Vec<&str>)> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        let has = |file: &str| font_file(file).is_file();
        (
            UI_FONTS.iter().filter(|f| has(f.1)).map(|f| f.0).collect(),
            CODE_FONTS.iter().filter(|f| f.0 == SAME_AS_UI || has(f.1)).map(|f| f.0).collect(),
        )
    })
}

/// Segoe UI Emoji's size beside the text. No shift: epaint sets it on the middle of the line.
const EMOJI_SCALE: f32 = 0.9;

/// Windows' fonts hinted as Windows does: each horizontal stroke snapped to a whole row of pixels. egui's default
/// (symmetric rendering) left the bars of an E across two rows at 135 %, and every letter looked blurred.
fn crisp() -> egui::epaint::text::FontTweak {
    use egui::epaint::text::{HintingTarget, SmoothHinting};
    egui::epaint::text::FontTweak {
        hinting_target: HintingTarget::Smooth(SmoothHinting { light: true, symmetric_rendering: false, preserve_linear_metrics: false }),
        ..Default::default()
    }
}

fn fonts_set_id() -> egui::Id {
    egui::Id::NULL.with("fonts set")
}

/// Gives `ctx` its fonts (`fonts`).
pub fn set_fonts(ctx: &egui::Context, fonts: FontDefinitions) {
    ctx.set_fonts(fonts);
    ctx.data_mut(|d| *d.get_temp_mut_or_default::<u64>(fonts_set_id()) += 1);
}

/// How many times the fonts were set: a height kept from before the last one is of other letters.
pub fn fonts_set(ctx: &egui::Context) -> u64 {
    ctx.data(|d| d.get_temp(fonts_set_id())).unwrap_or_default()
}

/// A font's file as Windows shares it between programs, not a copy of Pier's own (15 MB, the emoji mostly).
fn mapped(file: &Path) -> Option<FontData> {
    let open = std::fs::File::open(file).ok()?;
    // SAFETY: Windows lets no program shorten or write over a file while it is mapped.
    Some(FontData::from_blob(Arc::new(unsafe { memmap2::Mmap::map(&open) }.ok()?), 0))
}

/// The interface and code fonts the settings name, when Windows has them (Segoe UI and Cascadia Mono otherwise);
/// egui's fonts stay as fallbacks.
pub fn fonts(s: &Settings) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let windows = fonts_folder();
    let proportional = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.insert(bold(), proportional);
    let ui = UI_FONTS.iter().find(|f| f.0 == s.ui_font).unwrap_or(&UI_FONTS[0]);
    let code = CODE_FONTS.iter().find(|f| f.0 == s.code_font).unwrap_or(&CODE_FONTS[0]);
    let mut files = Vec::new();
    for (name, file, family) in [
        ("ui", ui.1, FontFamily::Proportional),
        ("ui", ui.1, bold()),
        ("ui-semibold", ui.2, bold()),
        ("code", if code.0 == SAME_AS_UI { ui.1 } else { code.1 }, FontFamily::Monospace),
    ] {
        if !fonts.font_data.contains_key(name)
            && let Some(font) = mapped(&font_file(file))
        {
            fonts.font_data.insert(name.into(), Arc::new(font.tweak(crisp())));
        }
        if fonts.font_data.contains_key(name) {
            fonts.families.entry(family).or_default().insert(0, name.into());
            files.push((name.to_owned(), font_file(file)));
        }
    }
    // Windows draws these (sub-pixel text): the same files, under the same names.
    #[cfg(windows)]
    crate::app::dwrite::use_fonts(files);
    #[cfg(not(windows))]
    drop(files);
    // Colour emoji from Windows' own font, a little smaller than the text.
    if let Some(font) = mapped(&windows.join("seguiemj.ttf")) {
        let tweak = egui::epaint::text::FontTweak { scale: EMOJI_SCALE, ..Default::default() };
        fonts.font_data.insert("emoji".into(), Arc::new(font.tweak(tweak)));
        for family in [FontFamily::Proportional, FontFamily::Monospace, bold()] {
            fonts.families.entry(family).or_default().push("emoji".into());
        }
    }
    fonts
}
