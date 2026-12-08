//! The backdrop picture: Windows' wallpaper or a file of the user's, made small and blurred on a thread of its own,
//! then drawn stretched over the window (`style::paint_background`) under a veil of the theme's background.

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// The picture's width once made small: blurred, it has no detail left that would need more.
const WIDTH: u32 = 96;
/// How often the file is looked at again (Windows' wallpaper changes, a slideshow, the file rewritten).
const CHECK: Duration = Duration::from_secs(3);

struct State {
    /// The setting's file (`None`: Windows' wallpaper) when last looked at.
    chosen: Option<Option<String>>,
    checked: Option<Instant>,
    /// The file and when it was last written, as last read (or being read).
    source: Option<(PathBuf, Option<SystemTime>)>,
    /// Read and blurred, waiting to become a texture.
    ready: Option<egui::ColorImage>,
    texture: Option<egui::TextureHandle>,
    /// The previews' own picture: nothing is read.
    #[cfg(test)]
    fixed: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    chosen: None,
    checked: None,
    source: None,
    ready: None,
    texture: None,
    #[cfg(test)]
    fixed: false,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The picture, blurred, once read; `None` meanwhile, or when there is none or it cannot be read.
/// `chosen`: the setting's file, `None` for Windows' wallpaper.
pub fn texture(ctx: &egui::Context, chosen: Option<&str>) -> Option<egui::TextureHandle> {
    let mut state = state();
    #[cfg(test)]
    if state.fixed {
        return state.texture.clone();
    }
    let now = Instant::now();
    let changed = state.chosen.as_ref().is_none_or(|c| c.as_deref() != chosen);
    if changed || state.checked.is_none_or(|at| now - at >= CHECK) {
        state.chosen = Some(chosen.map(str::to_owned));
        state.checked = Some(now);
        let path = chosen.map(PathBuf::from).or_else(wallpaper);
        let source = path.map(|p| {
            let written = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
            (p, written)
        });
        if source != state.source {
            state.source.clone_from(&source);
            if changed {
                // Another file: the last one's picture no longer stands for it.
                state.texture = None;
            }
            match source {
                Some((path, _)) => {
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let image = load(&path);
                        let mut state = self::state();
                        // Read too late: another file was chosen meanwhile.
                        if state.source.as_ref().is_some_and(|(p, _)| *p == path) {
                            match image {
                                Some(image) => state.ready = Some(image),
                                None => state.texture = None,
                            }
                            drop(state);
                            ctx.request_repaint();
                        }
                    });
                }
                None => state.texture = None,
            }
        }
    }
    if let Some(image) = state.ready.take() {
        state.texture = Some(ctx.load_texture("backdrop", image, egui::TextureOptions::LINEAR));
    }
    state.texture.clone()
}

/// The previews' picture, instead of the wallpaper of the machine they run on.
#[cfg(test)]
pub fn show(ctx: &egui::Context, image: image::RgbaImage) {
    let mut state = state();
    state.fixed = true;
    let image = soften(&image::DynamicImage::ImageRgba8(image));
    state.texture = Some(ctx.load_texture("backdrop", image, egui::TextureOptions::LINEAR));
}

/// `path`'s picture, made small and blurred; `None` if it is not a picture Pier reads (JPEG, PNG, BMP).
fn load(path: &Path) -> Option<egui::ColorImage> {
    let image = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    Some(soften(&image))
}

/// `image` made small and blurred.
fn soften(image: &image::DynamicImage) -> egui::ColorImage {
    let height = (WIDTH as f32 * image.height() as f32 / image.width().max(1) as f32).round().clamp(1.0, 4.0 * WIDTH as f32);
    let small = image.thumbnail_exact(WIDTH, height as u32).to_rgba8();
    let blurred = image::imageops::blur(&small, 2.5);
    let size = [blurred.width() as usize, blurred.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, blurred.as_raw())
}

/// Windows' wallpaper: the file the desktop names, or the copy Windows keeps of it (a slideshow's, Spotlight's).
#[cfg(windows)]
fn wallpaper() -> Option<PathBuf> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};
    let mut name = [0u16; 1024];
    // SAFETY: SPI_GETDESKWALLPAPER writes at most `name.len()` UTF-16 units, its end included, to the buffer it is given.
    let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, name.len() as u32, name.as_mut_ptr().cast(), 0) };
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    let named = (ok != 0 && len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&name[..len])));
    named.filter(|p| p.is_file()).or_else(|| {
        let copy = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
        copy.is_file().then_some(copy)
    })
}

#[cfg(not(windows))]
fn wallpaper() -> Option<PathBuf> {
    None
}
