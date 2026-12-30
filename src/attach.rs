//! Images attached to a message: from a file (picked or dropped) or pasted from the clipboard, sent to Pi as base64.
//! Reading, PNG encoding and base64 run on a short thread, so a large screenshot never stalls the window.

use crate::pi::protocol::ImageContent;
use std::path::Path;

/// Larger images are refused rather than sent: they cost many tokens and providers reject them.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// File name, or "pasted image".
    pub name: String,
    /// Size of the image file, for display.
    pub bytes: usize,
    /// Ready to send: encoded once, when attached.
    pub content: ImageContent,
    /// A small copy to show before it is sent (THUMB at most on its longer side), RGBA; None when Pier cannot
    /// read it (damaged) or it came back from a refused message.
    pub thumb: Option<Thumb>,
    /// The film it is a picture of, and when in it.
    pub film: Option<crate::film::Moment>,
}

/// An image made small, to show: its size and RGBA pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Thumb {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The thumbnails' longer side, in pixels: sharp on a 2× screen at the composer's 64 points, and in a hover's 160.
pub const THUMB: u32 = 320;

impl Thumb {
    /// From an image's bytes as Pi keeps them (base64); `None` when they are not a picture Pier reads.
    pub fn from_base64(data: &str) -> Option<Self> {
        image::load_from_memory(&unbase64(data)?).ok().map(|i| thumb(&i))
    }
}

fn thumb(image: &image::DynamicImage) -> Thumb {
    let small = image.thumbnail(THUMB, THUMB).to_rgba8();
    Thumb { width: small.width(), height: small.height(), rgba: small.into_raw() }
}

/// A file or folder added to a message: named to Pi as `@path` (relative to the project when in it).
#[derive(Debug, Clone, PartialEq)]
pub struct Attached {
    /// The path as Pi gets it: `src/main.rs`, `docs/` for a folder, the whole path outside the project.
    pub name: String,
    pub folder: bool,
}

impl Attached {
    pub fn new(path: &Path, project: &Path, folder: bool) -> Self {
        let name = match path.strip_prefix(project) {
            // The project itself: `./`, not an empty name (which would read `@/`, the drive's root).
            Ok(p) if p.as_os_str().is_empty() => ".".to_owned(),
            Ok(p) => p.to_string_lossy().replace('\\', "/"),
            Err(_) => path.to_string_lossy().into_owned(),
        };
        let name = if folder && !name.ends_with('/') { format!("{name}/") } else { name };
        Self { name, folder }
    }

    /// By its whole path, for a message whose project is not settled yet (see `within`).
    pub fn whole(path: &Path, folder: bool) -> Self {
        let name = path.to_string_lossy().into_owned();
        Self { name: if folder { name + "/" } else { name }, folder }
    }

    /// The same file, named from `project` when it is in it.
    pub fn within(&self, project: &Path) -> Self {
        Self::new(Path::new(&self.name), project, self.folder)
    }

    /// `@path`, quoted when it has a space.
    pub fn mention(&self) -> String {
        if self.name.contains(char::is_whitespace) { format!("@\"{}\"", self.name) } else { format!("@{}", self.name) }
    }

    /// Its last part, for its chip: `main.rs`, `docs`.
    pub fn short(&self) -> &str {
        self.name.trim_end_matches('/').rsplit(['/', '\\']).next().unwrap_or(&self.name)
    }
}

/// Images being made ready (read, encoded) on threads of their own, and where they arrive.
pub struct Preparing {
    left: usize,
    tx: std::sync::mpsc::Sender<Result<Image, String>>,
    rx: std::sync::mpsc::Receiver<Result<Image, String>>,
    /// The window being filmed.
    film: Option<crate::film::Filming>,
    /// The pictures of the last film, given one by one.
    filmed: std::collections::VecDeque<Result<Image, String>>,
    /// The words being dictated.
    pub voice: Option<crate::voice::Voice>,
    /// The message box they go to was on screen at the last frame.
    pub seen: bool,
}

impl Default for Preparing {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        Self { left: 0, tx, rx, film: None, filmed: Default::default(), voice: None, seen: false }
    }
}

impl Preparing {
    pub fn add(&mut self, prepare: impl FnOnce() -> Result<Image, String> + Send + 'static) {
        self.left += 1;
        let ready = self.tx.clone();
        std::thread::spawn(move || {
            // Always an answer, even if preparing panics: the count would stay up, refusing every send and repainting.
            let prepared =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(prepare)).unwrap_or_else(|_| Err("cannot read the image".into()));
            let _ = ready.send(prepared);
        });
    }

    /// The next one made ready since last time.
    pub fn ready(&mut self) -> Option<Result<Image, String>> {
        if let Some(done) = self.film.as_ref().and_then(crate::film::Filming::pictures) {
            self.film = None;
            match done {
                Ok(images) => self.filmed.extend(images.into_iter().map(Ok)),
                Err(e) => self.filmed.push_back(Err(e)),
            }
        }
        if let Some(image) = self.filmed.pop_front() {
            return Some(image);
        }
        let image = self.rx.try_recv().ok()?;
        self.left -= 1;
        Some(image)
    }

    /// How many are still being made ready, a film for one, a dictation too.
    pub fn left(&self) -> usize {
        self.left + self.filmed.len() + usize::from(self.film.is_some()) + usize::from(self.talking())
    }

    /// Its pictures come once `film` ends; the film under way, if any, is given up.
    pub fn film(&mut self, film: crate::film::Filming) {
        self.film = Some(film);
    }

    /// The film under way, until it was asked to end.
    pub fn filming(&self) -> Option<&crate::film::Filming> {
        self.film.as_ref().filter(|f| !f.stopping())
    }

    /// Words are being dictated or written.
    pub fn talking(&self) -> bool {
        self.voice.as_ref().is_some_and(crate::voice::Voice::talking)
    }

    /// Before each frame: a microphone listens only while its message box is on screen. What was said is written.
    pub fn hush_unseen(&mut self) {
        if let Some(crate::voice::Voice::Talking(t)) = self.voice.as_ref().filter(|_| !self.seen) {
            t.finish();
        }
        self.seen = false;
    }

    /// Gives up the dictation under way. Says whether there was one.
    pub fn drop_words(&mut self) -> bool {
        self.talking() && self.voice.take().is_some()
    }

    /// Gives the film up: none of its pictures come.
    pub fn drop_film(&mut self) {
        self.film = None;
    }
}

/// The image type, read from the file's first bytes (an extension can lie).
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// A picture Pi can be sent (by its extension).
pub fn is_picture(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["png", "jpg", "jpeg", "gif", "webp"].contains(&ext.as_str())
}

fn too_big(name: &str, bytes: usize) -> String {
    format!("{name}: {} MB, more than {} MB", bytes / (1024 * 1024), MAX_BYTES / (1024 * 1024))
}

impl Image {
    fn new(name: String, mime: &'static str, data: &[u8]) -> Self {
        let thumb = image::load_from_memory(data).ok().map(|i| thumb(&i));
        Self {
            name,
            bytes: data.len(),
            content: ImageContent { kind: "image", data: base64(data), mime_type: mime.into() },
            thumb,
            film: None,
        }
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let name = crate::text::file_name(path);
        let size = std::fs::metadata(path).map_err(|e| format!("{name}: {e}"))?.len();
        if size > MAX_BYTES as u64 {
            return Err(too_big(&name, size as usize));
        }
        let data = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        let mime = sniff(&data).ok_or_else(|| format!("{name}: not a PNG, JPEG, GIF or WebP image"))?;
        Ok(Self::new(name, mime, &data))
    }

    /// A pasted image, as egui gives it: `width` × `height` RGBA pixels, encoded to PNG.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Self, String> {
        let mut data = Vec::new();
        let mut encoder = png::Encoder::new(&mut data, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().and_then(|mut w| w.write_image_data(rgba)).map_err(|e| format!("pasted image: {e}"))?;
        if data.len() > MAX_BYTES {
            return Err(too_big("pasted image", data.len()));
        }
        Ok(Self::new("pasted image".into(), "image/png", &data))
    }

    /// A picture of a film: `width` × `height` RGB pixels, encoded to JPEG (six of a game's would be 15 MB in PNG).
    pub fn from_film(width: u32, height: u32, rgb: &[u8], moment: crate::film::Moment) -> Result<Self, String> {
        let mut data = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 90)
            .encode(rgb, width, height, image::ExtendedColorType::Rgb8)
            .map_err(|e| format!("film: {e}"))?;
        let name = moment.name();
        Ok(Self { film: Some(moment), ..Self::new(name, "image/jpeg", &data) })
    }
}

/// The longest side of a picture the graphics card takes (Pier's device asks for no more): beyond, drawing it would
/// end Pier.
const SIDE_MAX: u32 = 8192;

/// An SVG drawn from what it holds alone (never a file or a server it names), and no wider or taller than the graphics
/// card takes once drawn at the screen's scale (4 at most).
fn safe_svg(bytes: &[u8]) -> Option<Vec<u8>> {
    use resvg::usvg;
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_data(bytes, &options).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let svg = tree.to_string(&usvg::WriteOptions::default());
    let fit = (SIDE_MAX as f32 / 4.0 / w.max(h)).min(1.0);
    let inside = svg.find("<svg")? + 4;
    let end = inside + svg[inside..].find('>')?;
    // The tree as written back has its width and height alone on the first tag.
    let size = format!(r#" width="{}" height="{}" viewBox="0 0 {w} {h}""#, (w * fit).max(1.0), (h * fit).max(1.0));
    let names = r#" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#;
    Some(format!("<svg{size}{names}{}", &svg[end..]).into_bytes())
}

/// A picture file's bytes, made smaller when it is too wide or tall to draw (a whole page's screenshot).
pub fn drawable(bytes: Vec<u8>) -> Vec<u8> {
    let read = || image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok();
    let Some((w, h)) = read().and_then(|r| r.into_dimensions().ok()) else {
        // Nothing drawn, rather than something that ends Pier or calls a server.
        return safe_svg(&bytes).unwrap_or_default();
    };
    if w <= SIDE_MAX && h <= SIDE_MAX {
        return bytes;
    }
    let small = read().and_then(|r| r.decode().ok()).map(|i| i.resize(SIDE_MAX, SIDE_MAX, image::imageops::FilterType::Triangle));
    let mut out = std::io::Cursor::new(Vec::new());
    match small.map(|i| i.write_to(&mut out, image::ImageFormat::Png)) {
        Some(Ok(())) => out.into_inner(),
        _ => Vec::new(), // cannot be read: nothing to draw, rather than too much
    }
}

/// The files and folders named at the start of a message (`@src/main.rs @"my docs/"`, as Pier puts them when it
/// sends the + menu's files), and the rest of the message.
pub fn leading_mentions(text: &str) -> (Vec<Attached>, &str) {
    let mut found = vec![];
    let mut rest = text.trim_start();
    while let Some(after) = rest.strip_prefix('@') {
        let (name, tail) = if let Some(quoted) = after.strip_prefix('"') {
            match quoted.find('"') {
                Some(end) => (&quoted[..end], &quoted[end + 1..]),
                None => break,
            }
        } else {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        // Only a whole mention: `@` alone, `@pi,` or `@x.` (a name in a sentence) are words.
        if name.is_empty()
            || name.ends_with([',', '.', ';', ':', '!', '?', ')'])
            || !tail.is_empty() && !tail.starts_with(char::is_whitespace)
        {
            break;
        }
        found.push(Attached { name: name.to_owned(), folder: name.ends_with('/') });
        rest = tail.trim_start();
    }
    (found, rest)
}

/// A message as a title: its words without the files named first nor what Pi is told of a film, or the names of those
/// files, or the window filmed, when it is only them.
pub fn titled(text: &str) -> String {
    let (text, films) = crate::film::unsaid(text);
    let (named, words) = leading_mentions(text);
    match films.first() {
        _ if !words.is_empty() => words.to_owned(),
        Some((_, film)) if named.is_empty() => format!("Film of “{}”", film.title),
        _ => named.iter().map(Attached::short).collect::<Vec<_>>().join(", "),
    }
}

/// Decodes standard base64 (padding and line breaks allowed); `None` on any other character.
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return None,
        };
        acc = acc << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Standard base64 with padding.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_too_tall_to_draw_is_made_smaller() {
        let png = |w, h| {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbImage::new(w, h).write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let size = |b: &[u8]| image::load_from_memory(b).map(|i| (i.width(), i.height())).unwrap();
        assert_eq!(size(&drawable(png(100, 9000))), (91, SIDE_MAX));
        let small = png(10, 10);
        assert_eq!(drawable(small.clone()), small, "as it is");
    }

    #[test]
    fn a_gif_and_a_webp_are_shown() {
        for (format, mime) in [(image::ImageFormat::Gif, "image/gif"), (image::ImageFormat::WebP, "image/webp")] {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(640, 320, image::Rgba([255, 0, 0, 255])).write_to(&mut out, format).unwrap();
            let bytes = out.into_inner();
            assert_eq!(sniff(&bytes), Some(mime));
            let sent = Image::new("picture".into(), mime, &bytes);
            let thumb = sent.thumb.expect(mime);
            assert_eq!((thumb.width, thumb.height, &thumb.rgba[..4]), (THUMB, THUMB / 2, &[255, 0, 0, 255][..]));
            assert_eq!(Thumb::from_base64(&sent.content.data), Some(thumb), "read again from the conversation");
            assert_eq!(drawable(bytes.clone()), bytes, "in the Files tab");
            assert!(Thumb::from_base64(&base64(&bytes[..20])).is_none(), "damaged");
        }
    }

    #[test]
    fn files_are_named_from_the_project_and_images_keep_a_thumbnail() {
        let project = Path::new("C:/work/app");
        let f = Attached::new(Path::new("C:/work/app/src/main.rs"), project, false);
        assert_eq!((f.name.as_str(), f.mention(), f.short()), ("src/main.rs", "@src/main.rs".to_owned(), "main.rs"));
        let d = Attached::new(Path::new("C:/work/app/my docs"), project, true);
        assert_eq!((d.mention(), d.short()), ("@\"my docs/\"".to_owned(), "my docs"));
        let out = Attached::new(Path::new("D:/elsewhere/notes.txt"), project, false);
        assert_eq!(out.name, "D:/elsewhere/notes.txt");
        // The project folder itself: `./`, never `@/` (the drive's root).
        assert_eq!(Attached::new(project, project, true).mention(), "@./");
        // A pasted image: its thumbnail fits in THUMB and keeps its proportions.
        let image = Image::from_rgba(800, 400, &vec![200; 800 * 400 * 4]).unwrap();
        let th = image.thumb.expect("a thumbnail");
        assert_eq!((th.width, th.height, th.rgba.len()), (THUMB, THUMB / 2, (THUMB * THUMB / 2 * 4) as usize));
        // As Pi gives it back: the same picture.
        assert_eq!(Thumb::from_base64(&image.content.data), Some(th));
        assert_eq!(unbase64(&base64(b"hello!?")).as_deref(), Some(&b"hello!?"[..]));
    }

    #[test]
    fn mentions_at_the_start_are_split_from_the_words() {
        let (found, rest) = leading_mentions("@src/main.rs @\"my docs/\"\n\nlook at these");
        assert_eq!(found.iter().map(|a| (a.name.as_str(), a.folder)).collect::<Vec<_>>(), [("src/main.rs", false), ("my docs/", true)]);
        assert_eq!(rest, "look at these");
        assert_eq!(leading_mentions("@pi, look").0.len(), 0, "a word, not a file");
        assert_eq!(leading_mentions("hi @a.rs"), (vec![], "hi @a.rs"));
        assert_eq!((titled("@a/b.rs\n\nfix it"), titled("@a/b.rs @docs/")), ("fix it".to_owned(), "b.rs, docs".to_owned()));
        let film = "(Image 1 is from a film of the window “Snake”, where it changed: 0.00 s.)";
        assert_eq!((titled(&format!("fix it \n\n{film}")), titled(film)), ("fix it".to_owned(), "Film of “Snake”".to_owned()));
    }

    #[test]
    fn base64_matches_the_standard_vectors() {
        for (input, expected) in
            [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")]
        {
            assert_eq!(base64(input.as_bytes()), expected, "{input:?}");
        }
        assert_eq!(base64(&[0xFF, 0xFE, 0x00]), "//4A");
    }

    #[test]
    fn pasted_pixels_become_a_png_and_files_are_checked() {
        let img = Image::from_rgba(2, 1, &[255, 0, 0, 255, 0, 255, 0, 255]).unwrap();
        assert_eq!(img.content.mime_type, "image/png");
        assert!(img.content.data.starts_with("iVBORw0KGgo"), "a PNG signature, in base64");

        let dir = std::env::temp_dir().join(format!("pier-attach-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("shot.png");
        let raw = [0x89, b'P', b'N', b'G', 1, 2, 3];
        std::fs::write(&png, raw).unwrap();
        let from_file = Image::from_file(&png).unwrap();
        assert_eq!((from_file.bytes, from_file.content.data), (raw.len(), base64(&raw)));
        let fake = dir.join("notes.png");
        std::fs::write(&fake, "just text").unwrap();
        assert!(Image::from_file(&fake).unwrap_err().contains("not a PNG"), "the content decides, not the extension");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_svg_too_big_or_naming_another_file_is_made_safe() {
        let svg = |w: u32, h: u32, body: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}">{body}</svg>"#
            )
        };
        let shape = r#"<rect width="10" height="10" fill="red"/>"#;
        let safe = String::from_utf8(drawable(svg(40_000, 20, shape).into())).unwrap();
        let tree = resvg::usvg::Tree::from_str(&safe, &Default::default()).unwrap();
        assert_eq!((tree.size().width(), tree.size().height().round()), (2048.0, 1.0), "drawn on a 4x screen it fits: {safe}");
        let picture = std::env::temp_dir().join(format!("pier-svg-{}.png", std::process::id()));
        image::RgbaImage::new(4, 4).save(&picture).unwrap();
        let named = svg(50, 50, &format!(r#"{shape}<image width="9" height="9" xlink:href="{}"/>"#, picture.display()));
        let safe = String::from_utf8(drawable(named.into())).unwrap();
        assert!(safe.contains("path") && !safe.contains("<image"), "{safe}");
        assert!(drawable(b"not a picture".to_vec()).is_empty());
        std::fs::remove_file(&picture).unwrap();
    }
}
