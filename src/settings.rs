//! Pier's settings, in `%APPDATA%\pier\settings.json`. Changed from the Settings page; every field has a default, so
//! a missing file or a missing key is fine, and a key from a newer Pier is ignored.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Dark,
    Light,
}

/// Pier's style: colors, how buttons and cards are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Look {
    /// Pier dark / Pier light: tints instead of frames, the text colour as accent.
    Pier,
    /// Neutral greys, flat buttons, hairline borders.
    Graphite,
    /// Warm paper and ink, soft cards.
    Paper,
    /// Blue-black, one violet accent.
    Midnight,
    // Editors' palettes, each with its own light or dark sibling.
    Nord,
    Catppuccin,
    Gruvbox,
    TokyoNight,
    RosePine,
    Everforest,
    Solarized,
    Github,
    // Added later: kept after the others, as the settings keep a look by its place.
    Dracula,
    OneDark,
    Kanagawa,
    Ayu,
    Monokai,
    Flexoki,
}

/// The soft light behind the window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gradient {
    Off,
    Aurora,
    Mesh,
    Linear,
    Glow,
    Dusk,
    Horizon,
    Halo,
    Corners,
    Dawn,
    Prism,
    Tide,
}

/// What lies behind Pier's panels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Backdrop {
    Gradient,
    /// Windows' wallpaper, or a picture of the user's, blurred and veiled by the theme.
    Picture,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corners {
    Square,
    Slight,
    Round,
}

impl Corners {
    pub fn radius(self) -> u8 {
        match self {
            Corners::Square => 0,
            Corners::Slight => 4,
            Corners::Round => 8,
        }
    }
}

/// What lies behind Pier's window: its own colour, or (Windows 11) the desktop or Windows' materials through it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Material {
    /// Opaque: the theme's background.
    Solid,
    /// The desktop shows through, at the window's opacity.
    Clear,
    /// Windows 11's Mica, once offered: read as Solid now (the Picture backdrop shows the wallpaper behind the window).
    #[serde(alias = "micaAlt")]
    Mica,
    /// Windows 11's Acrylic, once offered: read as Solid now.
    Acrylic,
}

impl Material {
    /// The window must be made see-through when it opens: every material but Solid.
    pub fn see_through(self) -> bool {
        self == Material::Clear
    }
}

/// Whether Pier's controls, menus and theme changes move.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Motion {
    /// As Windows' "Animation effects" says.
    System,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Renderer {
    /// DirectX 12, falling back to OpenGL when it does not start.
    Wgpu,
    /// Less memory; froze one PC on resize (Intel Arc driver).
    OpenGl,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub look: Look,
    pub theme: Theme,
    /// Percent of the normal size.
    pub text_size: u16,
    /// Text drawn per sub-pixel (red, green, blue), as Windows' ClearType: sharper on a 100 % screen. From the next start.
    pub subpixel_text: bool,
    pub corners: Corners,
    /// Hover help lets a little of what is behind it through, rather than cover it.
    pub translucent_tips: bool,
    /// The conversations column folded, the pointer on the rail brings the whole column over the page, rather than one
    /// project's list beside its mark.
    pub peek_column: bool,
    pub motion: Motion,
    /// A finished run's steps fold into one line.
    pub fold_runs: bool,
    /// A file's long lines wrap at the pane's edge, rather than scroll sideways.
    pub wrap_files: bool,
    /// Ctrl+Enter sends and Enter makes a new line (instead of the other way round).
    pub send_with_ctrl_enter: bool,
    /// A dictation that ends on a pause is sent, with what the box holds.
    pub dictation_sends: bool,
    pub flash_when_done: bool,
    pub flash_when_approval: bool,
    /// Windows does not sleep while Pi works.
    pub keep_awake: bool,
    /// An unanswered approval is denied after this many seconds; 0: never. "autoDenySecs", its first name in the file,
    /// is not read: every file saved then holds the old default, one minute.
    #[serde(rename = "denyAfterSecs")]
    pub auto_deny_secs: u64,
    /// Dollars a conversation may cost, and all of them in a day, before Pi asks to go on; 0: no limit. The approval
    /// extension reads both in the file.
    pub conversation_limit: f64,
    pub day_limit: f64,
    /// Keys and passwords are blanked in what Pi's tools give back, before the model gets it. The approval extension
    /// reads it in the file too.
    pub hide_secrets: bool,
    pub restore_points_days: u64,
    pub renderer: Renderer,
    /// Links, file names, what is chosen: the theme's own (`None`) or this colour for every theme.
    pub accent: Option<[u8; 3]>,
    /// The accent taken from the backdrop picture (Windows' wallpaper or `backdrop_image`), as pywal and matugen do;
    /// over `accent`.
    pub accent_from_picture: bool,
    pub gradient: Gradient,
    /// Percent: from a hint of colour to vivid.
    pub gradient_intensity: u8,
    /// The gradient's two colours; `None`: the accent's.
    pub gradient_colors: Option<[[u8; 3]; 2]>,
    /// The gradient is drawn through a faint noise, a colour level either way, so it shows no bands.
    pub dither: bool,
    /// The gradient's light drifts, slowly (with Animations on).
    pub gradient_drift: bool,
    /// What lies behind Pier's panels: the gradient, or a picture blurred and veiled by the theme.
    pub backdrop: Backdrop,
    /// The picture's file; `None`: Windows' wallpaper.
    pub backdrop_image: Option<String>,
    /// What shows behind the window; anything but Solid needs a restart to take effect from Solid, or back.
    pub material: Material,
    /// Percent of the window's background kept over the material (Solid ignores it).
    pub opacity: u8,
    /// The gradient behind the rail, the conversations, Details and the bars too, not only the conversation.
    pub gradient_around: bool,
    pub ui_font: String,
    pub code_font: String,
    /// What Pier writes down (Settings › Diagnostics).
    pub log_level: crate::diag::Level,
    /// Log files older than this many days are deleted when Pier starts.
    pub log_days: u64,
    /// Draw time and the gaps between frames, in a corner.
    pub frame_meter: bool,
    /// How often Pier looks for updates by itself (it only looks).
    pub update_check: crate::updates::Every,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            look: Look::Pier,
            theme: Theme::System,
            text_size: 100,
            subpixel_text: true,
            corners: Corners::Square,
            translucent_tips: false,
            peek_column: false,
            motion: Motion::System,
            fold_runs: true,
            wrap_files: true,
            send_with_ctrl_enter: false,
            dictation_sends: false,
            flash_when_done: true,
            flash_when_approval: true,
            keep_awake: true,
            auto_deny_secs: 0,
            conversation_limit: 0.0,
            day_limit: 0.0,
            hide_secrets: true,
            restore_points_days: 30,
            renderer: Renderer::Wgpu,
            accent: None,
            accent_from_picture: false,
            gradient: Gradient::Aurora,
            gradient_intensity: 21,
            gradient_colors: None,
            dither: true,
            gradient_drift: true,
            backdrop: Backdrop::Gradient,
            backdrop_image: None,
            material: Material::Solid,
            opacity: 80,
            gradient_around: true,
            ui_font: "Segoe UI".into(),
            code_font: "JetBrains Mono".into(),
            log_level: crate::diag::Level::Normal,
            log_days: 7,
            frame_meter: false,
            update_check: crate::updates::Every::Week,
        }
    }
}

/// The values the page offers; a hand-edited file may hold others, which still work.
pub const TEXT_SIZES: [u16; 4] = [90, 100, 110, 125];
pub const AUTO_DENY: [u64; 4] = [30, 60, 120, 0];
pub const SPEND_LIMITS: [f64; 8] = [0.1, 0.5, 1.0, 5.0, 10.0, 20.0, 50.0, 0.0];
pub const RESTORE_DAYS: [u64; 3] = [7, 30, 90];
pub const LOG_DAYS: [u64; 3] = [1, 7, 30];

/// The auto-deny delay new Pi processes get (they read it from `PIER_APPROVAL_TIMEOUT_MS`); set from the settings.
pub static APPROVAL_TIMEOUT_MS: AtomicU64 = AtomicU64::new(0);

/// `wrap_files`, where the file view reads it and its toggle changes it (the app saves the change).
pub static WRAP_FILES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

impl Settings {
    /// Pushes what the core reads to where it reads it.
    pub fn publish(&self) {
        APPROVAL_TIMEOUT_MS.store(self.auto_deny_secs.saturating_mul(1000), Ordering::Relaxed);
        WRAP_FILES.store(self.wrap_files, Ordering::Relaxed);
        crate::diag::set_level(self.log_level);
    }
}

pub fn path() -> PathBuf {
    crate::files::data_dir().join("settings.json")
}

/// No file: the defaults. A broken file: the defaults and the error to show; the file is copied aside first, as the
/// next save writes over it.
pub fn load(path: &Path) -> (Settings, Option<String>) {
    match crate::files::read_json::<Settings>(path) {
        Ok(None) => (Settings::default(), None),
        Ok(Some(mut s)) => {
            // Mica and Acrylic are no longer offered: Solid, as they now draw.
            if matches!(s.material, Material::Mica | Material::Acrylic) {
                s.material = Material::Solid;
            }
            (s, None)
        }
        Err(e) => (Settings::default(), Some(e.why)),
    }
}

/// Saves what changed from `before` to `now` over the file as it is: another Pier window may have changed the rest.
pub fn save_changes(path: &Path, before: &Settings, now: &Settings) -> Result<(), String> {
    let object = |s: &Settings| serde_json::to_value(s).map_err(|e| e.to_string());
    let (serde_json::Value::Object(before), serde_json::Value::Object(now)) = (object(before)?, object(now)?) else {
        return Err("settings not saved".into());
    };
    // A file Pier cannot read whole (one value it does not know) is replaced: `load` has copied it aside.
    let good = |m: &serde_json::Map<String, serde_json::Value>| Settings::deserialize(serde_json::Value::Object(m.clone())).is_ok();
    let file = match crate::files::read_json::<serde_json::Map<_, _>>(path) {
        Err(e) if e.held => return Err(format!("settings not saved: {}", e.why)),
        read => read.ok().flatten(),
    };
    let mut file = file.filter(good).unwrap_or_else(|| now.clone());
    file.extend(now.into_iter().filter(|(k, v)| before.get(k) != Some(v)));
    write(path, &file)
}

fn write(path: &Path, settings: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    crate::files::write_atomic(path, text.as_bytes()).map_err(|e| format!("settings not saved: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mica_alt_once_chosen_is_read_as_mica() {
        assert_eq!(serde_json::from_str::<Material>("\"micaAlt\"").unwrap(), Material::Mica);
    }

    #[test]
    fn saved_settings_come_back_and_gaps_take_the_defaults() {
        let dir = std::env::temp_dir().join(format!("pier-settings-{}", std::process::id()));
        let p = dir.join("settings.json");
        assert_eq!(load(&p), (Settings::default(), None), "no file: defaults, no error");

        let s = Settings { theme: Theme::Light, auto_deny_secs: 120, renderer: Renderer::OpenGl, ..Default::default() };
        write(&p, &s).unwrap();
        assert_eq!(load(&p), (s, None));

        std::fs::write(&p, r#"{"textSize":125,"fromANewerPier":true}"#).unwrap();
        assert_eq!(load(&p).0, Settings { text_size: 125, ..Default::default() });

        std::fs::write(&p, r#"{"autoDenySecs":60}"#).unwrap();
        assert_eq!(load(&p).0.auto_deny_secs, 0, "the old default, saved in every file, is not a choice");

        std::fs::write(&p, "\u{feff}{\"textSize\":110}").unwrap();
        assert_eq!(load(&p).0.text_size, 110, "a byte order mark first (PowerShell 5.1) is read");

        std::fs::write(&p, "{ not json").unwrap();
        let (s, err) = load(&p);
        assert_eq!(s, Settings::default());
        assert!(err.unwrap().contains("invalid"));
        let kept = std::fs::read_to_string(dir.join("settings.invalid.json")).unwrap();
        assert_eq!(kept, "{ not json", "copied aside before the next save writes over it");
        // Written by `>` in PowerShell 5.1: UTF-16.
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("{\"textSize\":110}".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        std::fs::write(&p, &utf16).unwrap();
        assert!(load(&p).1.is_some());
        assert_eq!(std::fs::read(dir.join("settings.invalid.json")).unwrap(), utf16, "kept aside too");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_windows_keep_each_others_changes() {
        let dir = std::env::temp_dir().join(format!("pier-settings-two-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        let start = Settings::default();
        write(&p, &start).unwrap();
        save_changes(&p, &start, &Settings { text_size: 90, ..start.clone() }).unwrap();
        save_changes(&p, &start, &Settings { wrap_files: !start.wrap_files, ..start.clone() }).unwrap();
        assert_eq!(load(&p).0, Settings { text_size: 90, wrap_files: !start.wrap_files, ..start.clone() });
        std::fs::write(&p, r#"{"theme":"unknown to this Pier"}"#).unwrap();
        save_changes(&p, &start, &Settings { text_size: 110, ..start.clone() }).unwrap();
        assert_eq!(load(&p), (Settings { text_size: 110, ..start }, None), "a value it cannot read does not stay in the way");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
