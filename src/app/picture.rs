//! The backdrop picture: Windows' wallpaper or a file of the user's, made small and blurred on a thread of its own,
//! then drawn stretched over the window (`style::paint_background`) under a veil of the theme's background.

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// The picture's width once made small: blurred, it has no detail left that would need more.
const WIDTH: u32 = 96;
/// The width it is drawn back up to, smoothly, before the GPU stretches it over the window.
const SMOOTH_WIDTH: u32 = 640;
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
                                Some((image, colour)) => {
                                    super::style::set_picture(colour, Some(range(&image)));
                                    state.ready = Some(image);
                                }
                                None => {
                                    state.texture = None;
                                    super::style::set_picture(None, None);
                                }
                            }
                            drop(state);
                            ctx.request_repaint();
                        }
                    });
                }
                None => {
                    state.texture = None;
                    super::style::set_picture(None, None);
                }
            }
        }
    }
    if let Some(image) = state.ready.take() {
        state.texture = Some(ctx.load_texture("backdrop", image, egui::TextureOptions::LINEAR));
    }
    state.texture.clone()
}

/// The machine's wallpaper, read whole (a preview of it).
#[cfg(test)]
pub fn own_wallpaper() -> Option<image::RgbaImage> {
    Some(image::open(wallpaper()?).ok()?.to_rgba8())
}

/// The previews' picture, instead of the wallpaper of the machine they run on.
#[cfg(test)]
pub fn show(ctx: &egui::Context, image: image::RgbaImage) {
    let mut state = state();
    state.fixed = true;
    let image = image::DynamicImage::ImageRgba8(image);
    let colour = colour(&image);
    let image = soften(&image);
    super::style::set_picture(colour, Some(range(&image)));
    state.texture = Some(ctx.load_texture("backdrop", image, egui::TextureOptions::LINEAR));
}

/// `path`'s picture, made small and blurred, and its colour; `None` if it is not a picture Pier reads (JPEG, PNG,
/// BMP).
fn load(path: &Path) -> Option<(egui::ColorImage, Option<[u8; 3]>)> {
    let image = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    Some((soften(&image), colour(&image)))
}

/// The picture's colour, as pywal and matugen take one: its pixels sorted by hue into 24 bins, each weighed by how
/// many it holds and how vivid they are; the heaviest bin's average. `None` for a grey picture (nothing to take).
pub fn colour(image: &image::DynamicImage) -> Option<[u8; 3]> {
    let small = image.thumbnail(64, 64).to_rgb8();
    let mut bins = [(0.0_f32, [0.0_f32; 3]); 24];
    for p in small.pixels() {
        let c = egui::Color32::from_rgb(p[0], p[1], p[2]);
        let (h, s, l) = super::style::to_hsl(c);
        // Vivid and neither near black nor near white: how much a pixel says of the picture's colour.
        let weight = s * (1.0 - (2.0 * l - 1.0).abs());
        if weight < 0.08 {
            continue;
        }
        let bin = &mut bins[((h / 15.0) as usize).min(23)];
        bin.0 += weight;
        for k in 0..3 {
            bin.1[k] += f32::from(p[k]) * weight;
        }
    }
    let total: f32 = bins.iter().map(|b| b.0).sum();
    // Neighbouring bins count with the heaviest: a hue split by a bin's edge is still one colour.
    let score = |i: usize| bins[i].0 + 0.5 * (bins[(i + 23) % 24].0 + bins[(i + 1) % 24].0);
    let best = (0..24).max_by(|&a, &b| score(a).total_cmp(&score(b)))?;
    let (weight, sum) = bins[best];
    // Too little colour in the whole picture: a grey one.
    if weight <= 0.0 || total < small.pixels().len() as f32 * 0.02 {
        return None;
    }
    Some(sum.map(|v| (v / weight).round().clamp(0.0, 255.0) as u8))
}

/// The greys as light as `image`'s darkest and lightest parts, but for a hundredth of it at each end.
fn range(image: &egui::ColorImage) -> [u8; 2] {
    let mut count = [0usize; 256];
    for p in &image.pixels {
        let [r, g, b] = [p.r(), p.g(), p.b()].map(|v| f32::from(v).powi(2));
        count[(0.2126 * r + 0.7152 * g + 0.0722 * b).sqrt().round().min(255.0) as usize] += 1;
    }
    let few = image.pixels.len() / 100;
    let end = |mut levels: Box<dyn Iterator<Item = usize>>| {
        let mut seen = 0;
        levels.by_ref().find(|&l| {
            seen += count[l];
            seen > few
        })
    };
    [end(Box::new(0..256)).unwrap_or(0) as u8, end(Box::new((0..256).rev())).unwrap_or(255) as u8]
}

/// `image` made small and blurred, then drawn back up smoothly with a touch of noise. Stretched as it was (96 pixels
/// over a whole window), the GPU's straight-line blend from texel to texel showed as faint lines a few dozen pixels
/// apart, and the 8-bit steps of a soft blur as bands.
fn soften(image: &image::DynamicImage) -> egui::ColorImage {
    let mut smooth = smoothed(image);
    // About a colour level of noise, so the rounding to 8 bits falls either way from pixel to pixel.
    for (x, y, p) in smooth.enumerate_pixels_mut() {
        let n = super::style::white_noise(x as usize, y as usize) - 0.5;
        for c in &mut p.0[..3] {
            *c = (f32::from(*c) + n * 1.5).round().clamp(0.0, 255.0) as u8;
        }
    }
    let size = [smooth.width() as usize, smooth.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, smooth.as_raw())
}

/// `image` made small, blurred, and drawn back up smoothly (`soften` without its noise).
fn smoothed(image: &image::DynamicImage) -> image::RgbaImage {
    let ratio = image.height() as f32 / image.width().max(1) as f32;
    let height = (WIDTH as f32 * ratio).round().clamp(1.0, 4.0 * WIDTH as f32);
    let small = image.thumbnail_exact(WIDTH, height as u32).to_rgba8();
    let blurred = image::imageops::blur(&small, 2.5);
    // Up to a size the screen magnifies only a few times, then blurred again there over about a small pixel's width:
    // `image`'s Gaussian resize is narrow (σ ½ pixel), and left each small pixel a soft bump of its own, which showed
    // as stripes a small pixel wide (17 points on a wide window) wherever the picture had detail.
    let up_h = (SMOOTH_WIDTH as f32 * ratio).round().clamp(1.0, 4.0 * SMOOTH_WIDTH as f32) as u32;
    let up = image::imageops::resize(&blurred, SMOOTH_WIDTH, up_h, image::imageops::FilterType::Triangle);
    image::imageops::blur(&up, SMOOTH_WIDTH as f32 / WIDTH as f32 * 0.6)
}

/// The window's inside and its monitor, in screen pixels: x, y, width, height.
pub struct Geometry {
    pub client: [i32; 4],
    pub monitor: [i32; 4],
}

#[cfg(windows)]
pub fn geometry() -> Option<Geometry> {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    let hwnd = super::window::hwnd()?;
    #[cfg(test)]
    let _ = &hwnd;
    let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut origin = POINT { x: 0, y: 0 };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..unsafe { std::mem::zeroed() } };
    // SAFETY: Pier's own live window; each call writes into a local that outlives it.
    let ok = unsafe {
        GetClientRect(hwnd, &mut client) != 0
            && ClientToScreen(hwnd, &mut origin) != 0
            && GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) != 0
    };
    let m = info.rcMonitor;
    (ok && m.right > m.left && m.bottom > m.top).then(|| Geometry {
        client: [origin.x, origin.y, client.right - client.left, client.bottom - client.top],
        monitor: [m.left, m.top, m.right - m.left, m.bottom - m.top],
    })
}

#[cfg(not(windows))]
pub fn geometry() -> Option<Geometry> {
    None
}

/// Where Pier's window lies on Windows' wallpaper, as a share of the picture (0 to 1 each way): the part of the
/// wallpaper behind the window, as the desktop lays it on the monitor (filling it, or stretched). `size`: the picture's.
pub fn behind_window(size: [usize; 2]) -> Option<egui::Rect> {
    let g = geometry()?;
    let [mx, my, mw, mh] = g.monitor.map(|v| v as f32);
    let [cx, cy, cw, ch] = g.client.map(|v| v as f32);
    // The monitor on the picture: all of it when stretched, else its middle at the monitor's proportions.
    let (iw, ih) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let screen = if stretched() {
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
    } else {
        let (image, monitor) = (iw / ih, mw / mh);
        if image > monitor {
            let part = monitor / image;
            egui::Rect::from_min_max(egui::pos2((1.0 - part) / 2.0, 0.0), egui::pos2((1.0 + part) / 2.0, 1.0))
        } else {
            let part = image / monitor;
            egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - part) / 2.0), egui::pos2(1.0, (1.0 + part) / 2.0))
        }
    };
    let at = |x: f32, y: f32| egui::pos2(screen.left() + screen.width() * (x - mx) / mw, screen.top() + screen.height() * (y - my) / mh);
    Some(egui::Rect::from_min_max(at(cx, cy), at(cx + cw, cy + ch)))
}

/// Whether Windows stretches the wallpaper over the screen (its "Stretch" fit) rather than filling it.
#[cfg(windows)]
fn stretched() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(r"Control Panel\Desktop"), wide("WallpaperStyle"));
    let mut style = [0u16; 8];
    let mut size = (style.len() * 2) as u32;
    // SAFETY: reads one short string into a local buffer whose size is given; the names are NUL-terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            style.as_mut_ptr().cast(),
            &mut size,
        )
    };
    status == 0 && String::from_utf16_lossy(&style[..style.iter().position(|&c| c == 0).unwrap_or(0)]) == "2"
}

#[cfg(not(windows))]
fn stretched() -> bool {
    false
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

#[cfg(test)]
mod tests {
    use super::colour;

    #[test]
    fn a_pictures_colour_is_its_most_vivid_and_common_hue() {
        // Mostly a dull dark blue-grey, a large patch of orange: the orange is the colour.
        let image =
            image::RgbaImage::from_fn(
                100,
                60,
                |x, _| if x < 40 { image::Rgba([230, 120, 40, 255]) } else { image::Rgba([40, 44, 52, 255]) },
            );
        let [r, g, b] = colour(&image::DynamicImage::ImageRgba8(image)).expect("a colour");
        assert!(r > 200 && g > 90 && g < 150 && b < 70, "{r} {g} {b}");
        // Greys only: nothing to take.
        let grey = image::RgbaImage::from_fn(50, 50, |x, y| image::Rgba([(x * 5) as u8, (x * 5) as u8, (x * 5 + y % 2) as u8, 255]));
        assert_eq!(colour(&image::DynamicImage::ImageRgba8(grey)), None);
    }
}
