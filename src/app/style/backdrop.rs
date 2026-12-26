//! What lies behind everything: the background colour, and over it the gradient or the picture.

use super::theme::{Theme, is_dark, mix, progress, theme};
use crate::app::motion;
use eframe::egui::{self, Color32};
use pier::settings::{Backdrop, Gradient, Settings};
use std::sync::Arc;

/// The gradient being replaced (the settings it was drawn with), and since when.
pub(super) static GRADIENT_FROM: std::sync::Mutex<Option<(Settings, std::time::Instant)>> = std::sync::Mutex::new(None);

/// A place for the backdrop on the window's background layer, taken first so that it lies under every panel;
/// `paint_background` fills it once the panels are laid out.
pub fn backdrop(ui: &egui::Ui) -> egui::layers::ShapeIdx {
    ui.ctx().layer_painter(egui::LayerId::background()).add(egui::Shape::Noop)
}

/// The window's backdrop: the background colour, and over `lit` (the whole window, or only the conversation when it
/// does not go around) the gradient (dithered, and drifting if asked) or the picture.
/// `see_through`: the window was made see-through when it opened, so the material shows under what is not opaque.
pub fn paint_background(ui: &egui::Ui, at: egui::layers::ShapeIdx, s: &Settings, lit: egui::Rect, see_through: bool) {
    let t = theme(ui);
    let window = ui.ctx().content_rect();
    // Over a material, the background and its gradient keep the Opacity setting's share; the cards stay opaque.
    // Only a gradient goes over a see-through window: a picture covers what lies behind anyway.
    let keep = if see_through && s.material.see_through() && s.backdrop == Backdrop::Gradient {
        f32::from(s.opacity.clamp(20, 100)) / 100.0
    } else {
        1.0
    };
    // A new gradient comes in over the one it replaces.
    let old = GRADIENT_FROM
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|(old, start)| Some((old.clone(), progress(*start)?)));
    let mut shapes = vec![egui::Shape::rect_filled(window, 0, t.bg.gamma_multiply(keep))];
    let layers = match &old {
        Some((old, k)) => vec![(old, keep * (1.0 - k)), (s, keep * k)],
        None => vec![(s, keep)],
    };
    let ctx = ui.ctx();
    for (layer, (s, share)) in layers.into_iter().enumerate() {
        // The picture once read; the gradient meanwhile.
        if s.backdrop == Backdrop::Picture
            && let Some(texture) = crate::app::picture::texture(ctx, s.backdrop_image.as_deref())
        {
            // Windows' wallpaper: the part of it behind the window, as if Pier were a pane of frosted glass on the desktop.
            let behind = s.backdrop_image.is_none().then(|| crate::app::picture::behind_window(texture.size())).flatten();
            let shown =
                t.over_picture(s.gradient_intensity).map_or_else(|| picture_share(is_dark(&t), s.gradient_intensity), |(shown, _)| shown);
            let tint = Color32::WHITE.gamma_multiply(share * shown);
            shapes.push(match behind {
                Some(uv) => {
                    // `lit` may be only part of the window (the conversation): its part of the window's share.
                    let f = |p: egui::Pos2| {
                        egui::pos2(
                            uv.left() + uv.width() * (p.x - window.left()) / window.width().max(1.0),
                            uv.top() + uv.height() * (p.y - window.top()) / window.height().max(1.0),
                        )
                    };
                    egui::Shape::image(texture.id(), lit, egui::Rect::from_min_max(f(lit.min), f(lit.max)), tint)
                }
                None => picture(&texture, lit, tint),
            });
            continue;
        }
        let drifting = s.gradient_drift && s.gradient != Gradient::Off && !motion::reduced();
        let time = drifting.then(|| {
            // A tenth of a second is under a pixel of the light's way: the light moves in tenths.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            ctx.input(|i| (i.time * 10.0).floor() / 10.0)
        });
        let dithered = s.dither && s.gradient != Gradient::Off;
        // 129 × 129 points: built again only when something it shows changes, not at each frame of a scroll.
        let key = GradientKey {
            lit,
            time,
            share,
            ppp: ctx.pixels_per_point(),
            colors: [t.bg, t.accent, t.link, t.fg],
            gradient: (s.gradient, s.gradient_intensity, s.gradient_colors, dithered),
        };
        let id = egui::Id::NULL.with(("gradient mesh", layer));
        let kept = ctx.data(|d| d.get_temp::<(GradientKey, Arc<egui::Mesh>)>(id)).filter(|(k, _)| *k == key);
        let gradient = kept.map_or_else(
            || {
                // Cells of a dozen pixels or so: the bends between their straight blends stay under what the eye catches.
                let mut gradient = gradient_mesh_at(&t, s, lit, 128, 0.0, time);
                for v in &mut gradient.vertices {
                    v.color = v.color.gamma_multiply(share);
                }
                if dithered {
                    dither(ctx, &mut gradient, &t);
                }
                let gradient = Arc::new(gradient);
                ctx.data_mut(|d| d.insert_temp(id, (key, gradient.clone())));
                gradient
            },
            |(_, gradient)| gradient,
        );
        shapes.push(gradient.into());
    }
    ctx.layer_painter(egui::LayerId::background()).set(at, egui::Shape::Vec(shapes));
}

/// Everything the window's gradient mesh is made from.
#[derive(Clone, PartialEq)]
struct GradientKey {
    lit: egui::Rect,
    time: Option<f64>,
    share: f32,
    ppp: f32,
    colors: [Color32; 4],
    gradient: (Gradient, u8, Option<[[u8; 3]; 2]>, bool),
}

/// How much of the picture shows through the theme's veil: from the Intensity setting, less over a light background
/// (a picture lit up to white turns grey).
pub(super) fn picture_share(dark: bool, intensity: u8) -> f32 {
    let amount = f32::from(intensity) / 100.0;
    if dark { (0.1 + 1.2 * amount).min(0.85) } else { (0.08 + 0.8 * amount).min(0.6) }
}

/// `texture` over `rect`, covering it: cut to its proportions, centred.
fn picture(texture: &egui::TextureHandle, rect: egui::Rect, tint: Color32) -> egui::Shape {
    let [w, h] = texture.size();
    let (image, area) = (w as f32 / h.max(1) as f32, rect.aspect_ratio());
    let uv = if image > area {
        let part = area / image;
        egui::Rect::from_min_max(egui::pos2((1.0 - part) / 2.0, 0.0), egui::pos2((1.0 + part) / 2.0, 1.0))
    } else {
        let part = image / area;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - part) / 2.0), egui::pos2(1.0, (1.0 + part) / 2.0))
    };
    egui::Shape::image(texture.id(), rect, uv, tint)
}

/// Where the light at `(u, v)` has drifted to `time` seconds in: the window's plane bent by two slow waves (47 and
/// 59 seconds), not at all at the start; a few hundredths of the window at most.
fn drift(u: f32, v: f32, time: f64) -> (f32, f32) {
    use std::f64::consts::TAU;
    let (a, b) = ((time / 47.0).fract() * TAU, (time / 59.0).fract() * TAU);
    let (a, b) = (a as f32, b as f32);
    let du = 0.06 * ((a + 2.0 * v).sin() - (2.0 * v).sin());
    let dv = 0.05 * ((b + 1.7 * u).sin() - (1.7 * u).sin());
    (u + du, v + dv)
}

/// The gradient's two colours: the theme's (its accent and its links' colour), or the two of the settings.
fn gradient_colors(t: &Theme, s: &Settings) -> (Color32, Color32) {
    let theirs = if t.link == t.accent { (t.accent, t.fg) } else { (t.accent, t.link) };
    s.gradient_colors.map_or(theirs, |[a, b]| (Color32::from_rgb(a[0], a[1], a[2]), Color32::from_rgb(b[0], b[1], b[2])))
}

/// `style`'s light at `(u, v)` (0 to 1 across and down the window): how much (0 to 1), and which of its two colours
/// (0: the first, 1: the second).
fn gradient_light(style: Gradient, u: f32, v: f32) -> (f32, f32) {
    let blob = |x: f32, y: f32, rx: f32, ry: f32| (-(((u - x) / rx).powi(2) + ((v - y) / ry).powi(2))).exp();
    let band = |d: f32, width: f32| (-(d / width).powi(2)).exp();
    match style {
        Gradient::Off => (0.0, 0.0),
        // Light at the top right and, a little less, at the bottom left; the other corners dark.
        Gradient::Aurora => (u * (1.0 - v) + 0.85 * (1.0 - u) * v, v),
        Gradient::Mesh => {
            let (a, b, c) = (blob(0.15, 0.2, 0.4, 0.45), blob(0.85, 0.3, 0.35, 0.4), blob(0.45, 0.95, 0.45, 0.35));
            ((a + b + c).min(1.0), (b + 0.5 * c) / (a + b + c + 1e-3))
        }
        Gradient::Linear => (1.0 - (u + v) / 2.0, u),
        Gradient::Glow => (blob(0.5, -0.05, 0.35, 0.3), u),
        Gradient::Dusk => (band(1.0 - v, 0.35), u),
        Gradient::Horizon => (band(u, 0.2).max(band(1.0 - u, 0.2)), v),
        Gradient::Halo => (blob(0.5, 0.42, 0.22, 0.16), u),
        Gradient::Corners => {
            let corner = |x, y| blob(x, y, 0.3, 0.35);
            (corner(0.0, 0.0).max(corner(1.0, 0.0)).max(corner(0.0, 1.0)).max(corner(1.0, 1.0)), u)
        }
        Gradient::Dawn => (band(v, 0.4) * (0.6 + 0.4 * band(u - 0.5, 0.45)), u),
        Gradient::Prism => ((band(u - v, 0.22) + 0.6 * band(u - v - 0.55, 0.12) + 0.6 * band(u - v + 0.55, 0.12)).min(1.0), v),
        Gradient::Tide => {
            let wave = 0.86 + 0.05 * (u * std::f32::consts::TAU * 1.2).sin();
            ((band(v - wave, 0.08) + 0.35 * band(1.0 - v, 0.12)).min(1.0), u)
        }
    }
}

/// The gradient over `rect` as a mesh of `n` × `n` cells, at least as strong as `least` (the small tiles of the settings
/// must show their style however faint the window's is).
pub fn gradient_mesh(t: &Theme, s: &Settings, rect: egui::Rect, n: usize, least: f32) -> egui::Mesh {
    gradient_mesh_at(t, s, rect, n, least, None)
}

/// The gradient as `gradient_mesh` draws it, its light drifted to `time` seconds in if given.
fn gradient_mesh_at(t: &Theme, s: &Settings, rect: egui::Rect, n: usize, least: f32, time: Option<f64>) -> egui::Mesh {
    let (first, second) = gradient_colors(t, s);
    // A dark background takes light; a light one would turn grey with as much, so it takes a quarter.
    let strength = (f32::from(s.gradient_intensity) / 100.0 * if is_dark(t) { 1.0 } else { 0.25 }).max(least);
    let mut mesh = egui::Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let (lu, lv) = time.map_or((u, v), |time| drift(u, v, time));
            let (amount, which) = gradient_light(s.gradient, lu, lv);
            let color = mix(t.bg, mix(first, second, which), (amount * strength).min(1.0));
            mesh.colored_vertex(rect.lerp_inside(egui::vec2(u, v)), color);
        }
    }
    let at = |i: usize, j: usize| (j * (n + 1) + i) as u32;
    for j in 0..n {
        for i in 0..n {
            mesh.add_triangle(at(i, j), at(i + 1, j), at(i + 1, j + 1));
            mesh.add_triangle(at(i, j), at(i + 1, j + 1), at(i, j + 1));
        }
    }
    mesh
}

/// Draws `mesh` (the gradient) through a tile of noise, one texel per screen pixel, so the rounding to 8 bits falls
/// either way from pixel to pixel and the gradient shows no bands. Each texel is white with an alpha just under one:
/// premultiplied, the blend gives the gradient's colour plus that small share of the background painted under it, a
/// noise added before the rounding and as large wherever the gradient is light or dark. It is worth about a colour
/// level and a half: a larger share of a dark background, a smaller of a light one.
fn dither(ctx: &egui::Context, mesh: &mut egui::Mesh, t: &Theme) {
    const SIZE: usize = 64;
    let level = (u16::from(t.bg.r()) + u16::from(t.bg.g()) + u16::from(t.bg.b())) as f32 / 3.0;
    let depth = dither_depth(level);
    let id = egui::Id::NULL.with(("dither", depth));
    let texture = ctx.data_mut(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let pixels = (0..SIZE * SIZE)
            .map(|i| {
                let alpha = 255 - (noise(i % SIZE, i / SIZE) * f32::from(depth)).round() as u8;
                Color32::from_rgba_premultiplied(255, 255, 255, alpha)
            })
            .collect();
        let image = egui::ColorImage::new([SIZE, SIZE], pixels);
        let texture = ctx.load_texture("dither", image, egui::TextureOptions::NEAREST_REPEAT);
        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    let texels = ctx.pixels_per_point() / SIZE as f32;
    mesh.texture_id = texture.id();
    for v in &mut mesh.vertices {
        v.uv = (v.pos.to_vec2() * texels).to_pos2();
    }
}

/// How far under opaque the dither's texels go, in 255ths, over a background of `level` (0 to 255): a colour level
/// and a half of it, at least one.
fn dither_depth(level: f32) -> u8 {
    (1.5 * 255.0 / level.max(8.0)).round().clamp(1.0, 24.0) as u8
}

/// A pixel's own noise, 0 to 1, with no pattern across or down (a hash of its place): for textures drawn one texel a
/// pixel and wider than a tile (the veil, the picture), where the interleaved noise's slow drift down a column showed
/// as stripes.
pub fn white_noise(x: usize, y: usize) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ 0x9E37_79B9;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Interleaved gradient noise (Jimenez, 2014) at a texel, 0 to 1: no pattern the eye picks up, unlike a Bayer matrix.
fn noise(x: usize, y: usize) -> f32 {
    (52.982_918_f32 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract()).fract()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_drifts_a_little_from_where_it_starts() {
        assert_eq!(drift(0.3, 0.7, 0.0), (0.3, 0.7), "at the start, where the style puts it");
        for time in [5.0, 20.0, 40.0, 1e6] {
            let (u, v) = drift(0.3, 0.7, time);
            assert!((u - 0.3).abs() <= 0.12 && (v - 0.7).abs() <= 0.1, "{time} s: ({u}, {v})");
        }
        assert_ne!(drift(0.3, 0.7, 20.0), (0.3, 0.7), "it moves");
    }

    #[test]
    fn the_dither_is_a_level_and_a_half_over_any_background() {
        for level in [20.0, 60.0, 128.0, 240.0] {
            let added = level * f32::from(super::dither_depth(level)) / 255.0;
            assert!((1.0..=2.0).contains(&added), "{level}: {added}");
        }
        let all: Vec<f32> = (0..64).flat_map(|y| (0..64).map(move |x| super::noise(x, y))).collect();
        assert!(all.iter().all(|n| (0.0..1.0).contains(n)));
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        assert!((0.45..0.55).contains(&mean), "{mean}");
    }
}
