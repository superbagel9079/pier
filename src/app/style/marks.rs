//! A project's mark: its letter, icon or picture on its colour.

use super::{Theme, bold, image, project_tone};
use crate::app::{folder_name, icons};
use eframe::egui::{self, Color32};

/// The colours a project's mark is picked among.
pub const PROJECT_COLORS: [[u8; 3]; 8] =
    [[124, 92, 255], [64, 140, 230], [40, 160, 120], [220, 130, 50], [210, 80, 120], [120, 120, 140], [200, 70, 60], [150, 160, 50]];

/// The icons a project may show instead of its letter: key (as kept), icon, what it says.
pub const PROJECT_ICONS: &[(&str, icons::Icon, &str)] = &[
    ("code", icons::FILE_CODE, "Code"),
    ("text", icons::FILE_TEXT, "Writing"),
    ("terminal", icons::TERMINAL, "Scripts"),
    ("cpu", icons::CPU, "Hardware"),
    ("branch", icons::GIT_BRANCH, "Repository"),
    ("zap", icons::ZAP, "Automation"),
    ("palette", icons::PALETTE, "Design"),
    ("bulb", icons::LIGHTBULB, "Ideas"),
    ("globe", icons::GLOBE, "Website"),
    ("database", icons::DATABASE, "Data"),
    ("server", icons::SERVER, "Server"),
    ("phone", icons::SMARTPHONE, "Mobile app"),
    ("game", icons::GAMEPAD_2, "Game"),
    ("music", icons::MUSIC, "Music"),
    ("camera", icons::CAMERA, "Photo"),
    ("film", icons::FILM, "Video"),
    ("book", icons::BOOK_OPEN, "Docs"),
    ("flask", icons::FLASK_CONICAL, "Experiment"),
    ("rocket", icons::ROCKET, "Launch"),
    ("bot", icons::BOT, "Bot"),
    ("brain", icons::BRAIN, "AI"),
    ("chart", icons::CHART_LINE, "Analytics"),
    ("cloud", icons::CLOUD, "Cloud"),
    ("lock", icons::LOCK, "Security"),
    ("cart", icons::SHOPPING_CART, "Shop"),
    ("briefcase", icons::BRIEFCASE, "Work"),
    ("school", icons::GRADUATION_CAP, "Learning"),
    ("puzzle", icons::PUZZLE, "Plugin"),
    ("package", icons::PACKAGE, "Library"),
    ("wrench", icons::WRENCH, "Tools"),
    ("pen", icons::PEN_TOOL, "Drawing"),
    ("house", icons::HOUSE, "Home"),
    ("map", icons::MAP, "Maps"),
    ("leaf", icons::LEAF, "Nature"),
    ("heart", icons::HEART, "Personal"),
    ("star", icons::STAR, "Favourite"),
    ("coffee", icons::COFFEE, "Side project"),
];

/// A mark for `name` with no look of its own (Pi's), painted in `rect`, with corners of `corner`.
pub fn paint_project_mark(painter: &egui::Painter, rect: egui::Rect, name: &str, corner: u8) {
    paint_project_mark_as(painter, rect, name, corner, None, None, None);
}

/// `folder`'s mark, as the user set it (its name, icon and colour), painted in `rect`.
pub fn paint_folder_mark(painter: &egui::Painter, rect: egui::Rect, folder: &std::path::Path, corner: u8) {
    let name = folder_name(folder);
    let look = pier::projects::look_of(&pier::git::project_of(folder));
    let picture = look.as_ref().and_then(pier::projects::Look::picture_path);
    paint_project_mark_as(
        painter,
        rect,
        &name,
        corner,
        look.as_ref().and_then(|l| l.color),
        look.as_ref().and_then(|l| l.icon.as_deref()),
        picture.as_deref(),
    );
}

/// A project's colour: the one it was given, else one picked from its name.
fn project_color(name: &str, given: Option<[u8; 3]>, t: &Theme) -> Color32 {
    let hash = name.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(usize::from(b)));
    project_tone(given.unwrap_or(PROJECT_COLORS[hash % 6]), t)
}

/// A mark as `paint_project_mark` draws it, its colour and icon given (the settings' preview of a change).
pub fn paint_project_mark_as(
    painter: &egui::Painter,
    rect: egui::Rect,
    name: &str,
    corner: u8,
    color: Option<[u8; 3]>,
    icon: Option<&str>,
    picture: Option<&std::path::Path>,
) {
    // On whole pixels about its middle, as the icons are (vendor/epaint): level with the name beside it.
    let px = painter.ctx().pixels_per_point();
    let side = (rect.height() * px).round() / px;
    let top = ((rect.center().y - side / 2.0) * px).round() / px;
    let rect = egui::Rect::from_min_size(egui::pos2((rect.left() * px).round() / px, top), egui::vec2(side, side));
    // The user's picture, filling the mark: over the colour and the icon.
    if let Some(texture) = picture.and_then(|p| project_picture(painter.ctx(), p)) {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.add(egui::epaint::RectShape::filled(rect, corner, Color32::WHITE).with_texture(texture.id(), uv));
        return;
    }
    let t = Theme::of(painter.ctx().global_style().visuals.dark_mode);
    painter.rect_filled(rect, corner, project_color(name, color, &t));
    if let Some((_, icon, _)) = icon.and_then(|k| PROJECT_ICONS.iter().find(|(key, ..)| *key == k)) {
        let size = egui::vec2(rect.width(), rect.width()) * 0.7;
        // Through the image loader (a painter has no `Ui` to paint an `Image` with); drawn once it is ready.
        if let Ok(egui::load::TexturePoll::Ready { texture }) = image(*icon, size.x).load_for_size(painter.ctx(), size) {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(texture.id, egui::Rect::from_center_size(rect.center(), size), uv, Color32::WHITE);
        }
        return;
    }
    let letter = name.trim_start_matches(['~', '/', '\\', '.']).chars().next().unwrap_or('?').to_uppercase().to_string();
    let font = egui::FontId::new(rect.height() * 0.625, bold());
    // Centred on the letter's ink, not on its line (which keeps room below for descenders and sets a capital off).
    let galley = painter.layout_no_wrap(letter, font, Color32::WHITE);
    let middle = letter_middle(painter.ctx(), &galley);
    // To a pixel of the screen, not a point: at 150 %, a point is a pixel and a half.
    painter.galley(((rect.center() - middle.to_vec2()).to_vec2() * px).round().to_pos2() / px, galley, Color32::WHITE);
}

/// The middle of the one letter of `galley` as the eye sees it. Its box holds columns ClearType barely tints, on one side
/// more than the other: taken whole, a T sat a pixel to the right.
fn letter_middle(ctx: &egui::Context, galley: &egui::Galley) -> egui::Pos2 {
    let Some((row, glyph)) = galley.rows.first().and_then(|r| Some((r, r.glyphs.first()?))) else { return galley.rect.center() };
    let bounds = row.visuals.mesh_bounds;
    if !bounds.is_positive() {
        return galley.rect.center();
    }
    let (min, max) = (glyph.uv_rect.min.map(usize::from), glyph.uv_rect.max.map(usize::from));
    // Read once a letter and size: the atlas is copied to be read.
    let id = egui::Id::NULL.with(("letter middle", glyph.chr, min, max, bounds.width().to_bits()));
    let found = ctx.data(|d| d.get_temp::<egui::Vec2>(id));
    let part = found.unwrap_or_else(|| {
        let atlas = ctx.fonts(|f| f.image());
        let light = |x: usize, y: usize| {
            atlas.pixels.get(y * atlas.size[0] + x).map_or(0.0, |p| (f32::from(p.r()) + f32::from(p.g()) + f32::from(p.b())) / 765.0)
        };
        let columns: Vec<f32> = (min[0]..max[0]).map(|x| (min[1]..max[1]).map(|y| light(x, y)).fold(0.0, f32::max)).collect();
        let rows: Vec<f32> = (min[1]..max[1]).map(|y| (min[0]..max[0]).map(|x| light(x, y)).fold(0.0, f32::max)).collect();
        let part = egui::vec2(ink_middle(&columns) / columns.len() as f32, ink_middle(&rows) / rows.len() as f32);
        ctx.data_mut(|d| d.insert_temp(id, part));
        part
    });
    row.pos + bounds.min.to_vec2() + part * bounds.size()
}

/// The middle of what is drawn in `lines` (each column's, or row's, brightest light, 0 to 1): a line barely lit counts
/// for barely a line.
pub fn ink_middle(lines: &[f32]) -> f32 {
    let most = lines.iter().fold(f32::EPSILON, |a, b| a.max(*b));
    let empty = |light: &mut dyn Iterator<Item = &f32>| {
        let mut seen = 0.0f32;
        light
            .map(|l| {
                seen = seen.max(l / most);
                1.0 - seen
            })
            .sum::<f32>()
    };
    (lines.len() as f32 + empty(&mut lines.iter()) - empty(&mut lines.iter().rev())) / 2.0
}

/// A project's picture as a texture, read once (a small PNG `import_picture` made); `None` when it can't be read.
fn project_picture(ctx: &egui::Context, path: &std::path::Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::NULL.with(("project picture", path));
    if let Some(found) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return found;
    }
    let texture = image::open(path).ok().map(|i| {
        let rgba = i.to_rgba8();
        let image = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
        ctx.load_texture("project picture", image, egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}
