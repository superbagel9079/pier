//! PDF files, with what Windows has: `Windows.Data.Pdf` draws the pages, its search filter gives their text, its OCR reads
//! the scanned ones, and WebView2 prints a new one from Markdown.

use super::source::{self, Block, Look, Run, escape};
use super::word::{numbers, tint};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapPixelFormat};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Storage::IndexServer::{
    CHUNK_TEXT, FILTER_E_END_OF_CHUNKS, IFILTER_INIT_CANON_PARAGRAPHS, IFILTER_INIT_HARD_LINE_BREAKS, IFilter, STAT_CHUNK,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{GUID, Interface, PWSTR, Result};

/// Windows' own search filter for PDF (Windows.Data.Pdf.dll).
const FILTER: GUID = GUID::from_u128(0x6C337B26_3E38_4F98_813B_FBA18BAB64F5);
/// Scanned pages read at most: each takes a good part of a second.
const SCANNED: u32 = 40;

pub struct Pdf {
    document: PdfDocument,
    /// The width and height of each page, in points.
    pub pages: Vec<(f32, f32)>,
    /// Windows draws this many times the width asked: the screen's own scale.
    scale: f32,
}

/// One empty page.
const EMPTY: &[u8] = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 9 9]>>endobj\nxref\n0 4\n0000000000 65535 f \n0000000009 00000 n \n0000000052 00000 n \n0000000101 00000 n \ntrailer<</Size 4/Root 1 0 R>>\nstartxref\n160\n%%EOF";

/// A thread that uses this module calls it first.
pub fn start() {
    // SAFETY: a thread already started otherwise answers with an error, which is no matter here.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}

/// Before a window shows a PDF. With its last PDF gone, Windows lets go of the graphics drivers, and Pier, which draws
/// with them too, failed as it closed: one empty page stays open until the end.
pub fn keep() {
    static KEPT: std::sync::Once = std::sync::Once::new();
    KEPT.call_once(|| std::mem::forget(Pdf::open(EMPTY)));
}

fn stream(bytes: &[u8]) -> Result<InMemoryRandomAccessStream> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    Ok(stream)
}

impl Pdf {
    pub fn open(bytes: &[u8]) -> std::result::Result<Self, String> {
        let open = || -> Result<Self> {
            let document = PdfDocument::LoadFromStreamAsync(&stream(bytes)?)?.join()?;
            let size = |i| document.GetPage(i)?.Size().map(|s| (s.Width.max(1.0), s.Height.max(1.0)));
            let pages = (0..document.PageCount()?).map(size).collect::<Result<Vec<_>>>()?;
            let mut pdf = Self { document, pages, scale: 1.0 };
            let bmp = if pdf.pages.is_empty() { vec![] } else { pdf.draw(0, 100)? };
            // A BMP file's width is at its 18th byte.
            let width = bmp.get(18..22).map_or(100, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            pdf.scale = (width as f32 / 100.0).max(0.1);
            Ok(pdf)
        };
        open().map_err(|e| match e.code().0 as u32 {
            // ERROR_WRONG_PASSWORD
            0x8007_052B => "Protected with a password.".into(),
            _ => "Windows cannot read this PDF: it may be damaged.".into(),
        })
    }

    /// Page `i`, about `width` pixels wide, as a BMP file.
    pub fn draw(&self, i: u32, width: u32) -> Result<Vec<u8>> {
        let out = InMemoryRandomAccessStream::new()?;
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth((width as f32 / self.scale).round().max(1.0) as u32)?;
        options.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?; // the fastest to write, and to read back
        self.document.GetPage(i)?.RenderWithOptionsToStreamAsync(&out, &options)?.join()?;
        let size = out.Size()? as u32;
        let reader = DataReader::CreateDataReader(&out.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.join()?;
        let mut bytes = vec![0; size as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    }

    /// The words Windows sees on page `i`, a line each.
    fn seen(&self, engine: &OcrEngine, i: u32) -> Result<String> {
        let (w, h) = self.pages[i as usize];
        // Letters of a page read best when it is about 2,000 dots wide; its own limit is above.
        let most = OcrEngine::MaxImageDimension()? as f32;
        let width = 2000f32.min(most).min(most * w / h);
        let picture = stream(&self.draw(i, width as u32)?)?;
        let bitmap = BitmapDecoder::CreateAsync(&picture)?.join()?;
        let bitmap = bitmap.GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?.join()?;
        let mut out = String::new();
        for line in engine.RecognizeAsync(&bitmap)?.join()?.Lines()? {
            out.push_str(&line.Text()?.to_string());
            out.push('\n');
        }
        Ok(out)
    }
}

/// The text written in the file, a piece for each page that has some.
fn written(bytes: &[u8]) -> Result<Vec<String>> {
    let mut pages = vec![];
    // SAFETY: COM as its documentation says; every buffer outlives its call.
    unsafe {
        let init: IInitializeWithStream = CoCreateInstance(&FILTER, None, CLSCTX_INPROC_SERVER)?;
        init.Initialize(&SHCreateMemStream(Some(bytes)).ok_or_else(windows::core::Error::empty)?, 0)?;
        let filter: IFilter = init.cast()?;
        let mut flags = 0;
        filter.Init((IFILTER_INIT_CANON_PARAGRAPHS.0 | IFILTER_INIT_HARD_LINE_BREAKS.0) as u32, &[], &raw mut flags);
        let mut buffer = vec![0u16; 8192];
        loop {
            let mut chunk = STAT_CHUNK::default();
            let code = filter.GetChunk(&raw mut chunk);
            if code == FILTER_E_END_OF_CHUNKS.0 || code < 0 {
                break;
            }
            if chunk.flags.0 & CHUNK_TEXT.0 == 0 {
                continue;
            }
            let mut text = vec![];
            loop {
                let mut n = buffer.len() as u32;
                let code = filter.GetText(&raw mut n, PWSTR(buffer.as_mut_ptr()));
                if code < 0 || n == 0 {
                    break;
                }
                text.extend(buffer[..n as usize].iter().filter(|c| **c != 0));
            }
            pages.push(String::from_utf16_lossy(&text).trim().to_owned());
        }
    }
    Ok(pages)
}

/// Words run into one another, as in some PDFs, whose spaces are only a gap between letters.
fn is_glued(text: &str) -> bool {
    let (mut letters, mut long) = (0, 0);
    for word in text.split_whitespace() {
        let n = word.chars().count();
        letters += n;
        // Not an address, a path, a key or code: those are long by nature, and must be read as they are.
        let words = !word.chars().any(|c| c.is_ascii_digit() || "/\\_=<>".contains(c));
        long += if n > 22 && words { n } else { 0 };
    }
    long * 5 > letters
}

/// The text of a PDF for Pi: each page after a line that says which.
pub fn text(bytes: &[u8]) -> std::result::Result<String, String> {
    let pdf = Pdf::open(bytes)?;
    let count = pdf.pages.len();
    let mut pages = written(bytes).unwrap_or_default();
    if pages.len() != count {
        // Which page has none is not said: all of them are looked at, unless the whole has its text.
        let all = pages.join("\n\n");
        if all.chars().count() > 200 * count && !is_glued(&all) {
            return Ok(all);
        }
        pages = vec![String::new(); count];
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok();
    let mut out = String::new();
    let (mut seen, mut skipped) = (0, vec![]);
    for (i, page) in pages.iter_mut().enumerate() {
        if page.chars().count() < 20 || is_glued(page) {
            if seen < SCANNED {
                seen += 1;
                if let Some(text) = engine.as_ref().and_then(|e| pdf.seen(e, i as u32).ok()).filter(|t| t.len() > page.len() / 2) {
                    *page = text;
                }
            } else if page.trim().is_empty() {
                skipped.push(i + 1);
            }
        }
        out.push_str(&format!("[page {}]\n{}\n\n", i + 1, page.trim()));
    }
    if let (Some(first), Some(last)) = (skipped.first(), skipped.last()) {
        out.push_str(&format!(
            "(Pages {first} to {last}, those with no text above: scanned, not read. Pages past {SCANNED} scanned ones are left out.)\n"
        ));
    }
    Ok(out)
}

// ----------------------------------------------------------------------------------------------------------------- making

/// The page WebView2 prints.
fn html(look: &Look, blocks: &[Block], base: &Path, left: &mut Vec<String>) -> String {
    let words = |words: &[Run]| -> String {
        let one = |run: &Run| {
            let mut text = escape(&run.text).replace('\n', "<br>");
            for (on, tag) in [(run.code, "code"), (run.bold, "b"), (run.italic, "i"), (run.strike, "s")] {
                if on {
                    text = format!("<{tag}>{text}</{tag}>");
                }
            }
            match run.link.as_deref().filter(|l| ["http://", "https://", "mailto:"].iter().any(|s| l.starts_with(s))) {
                Some(link) => format!(r#"<a href="{}">{text}</a>"#, escape(link)),
                None => text,
            }
        };
        words.iter().map(one).collect()
    };
    let mut body = String::new();
    if !look.title.is_empty() {
        body.push_str(&format!("<h1 class=title>{}</h1>", escape(&look.title)));
        if !look.subtitle.is_empty() {
            body.push_str(&format!("<p class=sub>{}</p>", escape(&look.subtitle)));
        }
    }
    // The lists open: which, and whether each has numbers.
    let mut open: Vec<(usize, bool)> = vec![];
    let close = |body: &mut String, open: &mut Vec<(usize, bool)>, to: usize| {
        while open.len() > to {
            body.push_str(if open.pop().is_some_and(|(_, numbers)| numbers) { "</li></ol>" } else { "</li></ul>" });
        }
    };
    for block in blocks {
        if let Block::Item { depth, list, number, words: w } = block {
            let depth = usize::from(*depth) + 1;
            let keep = if open.get(depth - 1).is_some_and(|(l, _)| l != list) { depth - 1 } else { depth };
            close(&mut body, &mut open, keep);
            if open.len() == depth {
                body.push_str("</li><li>");
            }
            while open.len() < depth {
                match number {
                    Some(n) => body.push_str(&format!("<ol start={n}><li>")),
                    None => body.push_str("<ul><li>"),
                }
                open.push((*list, number.is_some()));
            }
            body.push_str(&words(w));
            continue;
        }
        close(&mut body, &mut open, 0);
        match block {
            Block::Heading(n, w) => body.push_str(&format!("<h{n}>{}</h{n}>", words(w))),
            Block::Paragraph(w) => body.push_str(&format!("<p>{}</p>", words(w))),
            Block::Quote(w) => body.push_str(&format!("<blockquote>{}</blockquote>", words(w))),
            Block::Code { text, .. } => body.push_str(&format!("<pre>{}</pre>", escape(text))),
            Block::Rule => body.push_str("<hr>"),
            Block::PageBreak => body.push_str("<div class=new></div>"),
            Block::Table(rows) => {
                let numbers = numbers(rows);
                // A table never goes past the page: many columns are smaller, and break a word if need be.
                let wide = numbers.len() > 8;
                let side = |c: usize, cell: &[Run]| {
                    let long = wide || source::plain(cell).split_whitespace().any(|w| w.chars().count() > 24);
                    [" class=\"\"", " class=\"n\"", " class=\"w\"", " class=\"n w\""][usize::from(numbers[c]) + 2 * usize::from(long)]
                };
                for (r, row) in rows.iter().enumerate() {
                    let tag = if r == 0 { "th" } else { "td" };
                    body.push_str(
                        ["<tbody><tr>", if wide { "<table class=many><thead><tr>" } else { "<table><thead><tr>" }, "<tr>"][if r == 0 {
                            1
                        } else if r == 1 {
                            0
                        } else {
                            2
                        }],
                    );
                    for (c, cell) in row.iter().enumerate() {
                        body.push_str(&format!("<{tag}{}>{}</{tag}>", side(c, cell), words(cell)));
                    }
                    body.push_str(if r == 0 { "</tr></thead>" } else { "</tr>" });
                }
                body.push_str("</tbody></table>");
            }
            Block::Picture { path, alt } => match source::picture(path, base) {
                Ok(p) => {
                    let note = if alt.is_empty() { String::new() } else { format!("<figcaption>{}</figcaption>", escape(alt)) };
                    let data = crate::attach::base64(&p.bytes);
                    body.push_str(&format!(r#"<figure><img src="data:image/{};base64,{data}">{note}</figure>"#, p.ext));
                }
                Err(why) => left.push(why),
            },
            Block::Item { .. } => {}
        }
    }
    close(&mut body, &mut open, 0);
    let (accent, light) = (look.accent(), tint(look.accent(), 0.86));
    let font = escape(look.font.as_deref().unwrap_or("Segoe UI")).replace(['\'', '\\'], "");
    format!(
        "<!DOCTYPE html><meta charset=utf-8><title>{}</title><style>\
         body{{font:10.5pt/1.5 '{font}',sans-serif;color:#1b232c;margin:0;overflow-wrap:break-word}}\
         h1,h2,h3,h4{{color:#{accent};line-height:1.25;break-after:avoid;margin:1.3em 0 .4em}}\
         h1{{font-size:18pt}}h2{{font-size:14.5pt}}h3{{font-size:12.5pt}}h4{{font-size:11pt}}\
         .title{{font-size:27pt;color:#1b232c;margin:0 0 .15em}}.sub{{font-size:13pt;color:#5f6b78;margin:0 0 1.8em}}\
         p{{margin:0 0 .7em}}ul,ol{{margin:0 0 .8em;padding-left:1.5em}}li{{margin:.15em 0}}li ul,li ol{{margin:0}}\
         a{{color:#{accent}}}code,pre{{font:9pt/1.45 Consolas,monospace;background:#f3f5f7}}code{{padding:.1em .3em;border-radius:3px}}\
         pre{{padding:.8em 1em;white-space:pre-wrap;border-radius:4px}}\
         blockquote{{margin:0 0 .8em;padding-left:.9em;border-left:3px solid #{accent};color:#4a5562;font-style:italic}}\
         table{{border-collapse:collapse;width:100%;margin:.3em 0 1.1em;font-size:9.5pt}}\
         th{{background:#{light};text-align:left}}th,td{{padding:.4em .6em;border-bottom:1px solid #c8cdd3;vertical-align:top}}\
         .n{{text-align:right}}.w{{overflow-wrap:anywhere}}.many{{font-size:7.5pt}}.many th,.many td{{padding:.3em .4em}}tr,figure{{break-inside:avoid}}thead{{display:table-header-group}}\
         figure{{margin:0 0 1em;text-align:center}}img{{max-width:100%;max-height:170mm}}figcaption{{color:#5f6b78;font-size:9pt}}\
         hr{{border:0;border-top:1px solid #c8cdd3;margin:1.2em 0}}.new{{break-after:page}}\
         *{{-webkit-print-color-adjust:exact}}</style>{body}",
        escape(&look.title)
    )
}

/// The PDF made of `blocks`; what could not go in is said in `left`. Runs a page nobody sees: its thread waits.
pub fn make(look: &Look, blocks: &[Block], base: &Path, left: &mut Vec<String>) -> std::result::Result<Vec<u8>, String> {
    print(&html(look, blocks, base, left), look)
}

fn print(html: &str, look: &Look) -> std::result::Result<Vec<u8>, String> {
    use raw_window_handle::{RawWindowHandle, Win32WindowHandle, WindowHandle};
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, CoTaskMemPWSTR};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
    };
    use wry::WebViewExtWindows;

    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: a plain window of a class Windows has, never shown, closed below.
    let window = unsafe {
        let none = std::ptr::null_mut();
        CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 800, 600, none, none, none, std::ptr::null())
    };
    let Some(handle) = std::num::NonZeroIsize::new(window as isize) else { return Err("Windows gave no window to print from.".into()) };
    // SAFETY: the window lives until the end of this function.
    let parent = unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(handle))) };
    // What a run stopped as it printed left behind.
    for old in std::env::temp_dir().read_dir().into_iter().flatten().flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if old.file_name().to_string_lossy().starts_with("pier-print-") && age.is_some_and(|a| a > Duration::from_secs(600)) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    // WebView2 wants a folder of its own.
    let data = std::env::temp_dir().join(format!("pier-print-{}", std::process::id()));
    let mut context = wry::WebContext::new(Some(data.clone()));
    let loaded = Rc::new(RefCell::new(false));
    // `with_html` takes 2 MB: a page with pictures comes through an address of its own.
    let (page, seen) = (html.as_bytes().to_vec(), loaded.clone());
    let view = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("pier".into(), move |_, _| {
            wry::http::Response::builder().header("Content-Type", "text/html").body(page.clone().into()).unwrap()
        })
        // `localhost`: any other name is looked up on the network.
        .with_url("pier://localhost")
        .with_incognito(true)
        .with_visible(false)
        .with_focused(false)
        // Nothing but this page: no script is in it, and no address outside is reached.
        .with_javascript_disabled()
        .with_navigation_handler(|url| url.starts_with("http://pier.") || url.starts_with("pier:"))
        .with_on_page_load_handler(move |event, _| *seen.borrow_mut() |= matches!(event, wry::PageLoadEvent::Finished))
        .build(&parent)
        .map_err(|e| format!("WebView2 did not start: {e}"));
    let end = Instant::now() + Duration::from_secs(60);
    let wait = |until: &dyn Fn() -> bool| {
        while !until() && Instant::now() < end {
            // SAFETY: the plain message loop of a thread that has a window.
            unsafe {
                let mut message: MSG = std::mem::zeroed();
                while PeekMessageW(&raw mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&raw const message);
                    DispatchMessageW(&raw const message);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        until()
    };
    let printed: Rc<RefCell<Option<std::result::Result<String, String>>>> = Rc::default();
    let result = view.and_then(|view| {
        if !wait(&|| *loaded.borrow()) {
            return Err("The page did not load.".into());
        }
        let (w, h) = if look.letter { (8.5, 11.0) } else { (8.27, 11.69) };
        let number = r#"<div style=\"font-size:8pt;color:#7a8592;width:100%;text-align:center\"><span class=\"pageNumber\"></span></div>"#;
        let asked = format!(
            r#"{{"printBackground":true,"landscape":{},"paperWidth":{w},"paperHeight":{h},"marginTop":0.75,"marginBottom":0.8,"marginLeft":0.8,"marginRight":0.8,"displayHeaderFooter":true,"headerTemplate":"<span></span>","footerTemplate":"{number}","generateDocumentOutline":true,"generateTaggedPDF":true}}"#,
            look.landscape
        );
        let answer = printed.clone();
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |code, json| {
            *answer.borrow_mut() = Some(code.map(|()| json).map_err(|e| e.to_string()));
            Ok(())
        }));
        let (name, asked) = (CoTaskMemPWSTR::from("Page.printToPDF"), CoTaskMemPWSTR::from(asked.as_str()));
        // SAFETY: both texts live through the call.
        unsafe { view.webview().CallDevToolsProtocolMethod(*name.as_ref().as_pcwstr(), *asked.as_ref().as_pcwstr(), &handler) }
            .map_err(|e| format!("WebView2 did not print: {e}"))?;
        if !wait(&|| printed.borrow().is_some()) {
            return Err("Printing took too long.".into());
        }
        let json = printed.borrow_mut().take().unwrap_or(Err(String::new())).map_err(|e| format!("WebView2 did not print: {e}"))?;
        let value: serde_json::Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        value["data"].as_str().and_then(crate::attach::unbase64).ok_or_else(|| "WebView2 gave no PDF.".to_owned())
    });
    drop(context);
    // SAFETY: made above, on this thread.
    unsafe { DestroyWindow(window) };
    // Held by WebView2 for a moment still.
    for _ in 0..20 {
        if std::fs::remove_dir_all(&data).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_after_another_is_its_own() {
        let page = html(&Look::default(), &source::blocks("- a\n  - b\n\n1. first\n2. second\n"), Path::new("."), &mut vec![]);
        assert!(page.ends_with("<ul><li>a<ul><li>b</li></ul></li></ul><ol start=1><li>first</li><li>second</li></ol>"), "{page}");
    }

    #[test]
    fn long_keys_are_not_glued_words() {
        assert!(!is_glued(&"file0: 6b86b273ff34fce19d6b804eff5a3f5747ada4eaa22f1d49c01e52ddb7875b4b\n".repeat(5)));
        assert!(!is_glued("https://example.com/a/very/long/address and C:\\Some\\Folder\\With\\A\\Name"));
        assert!(is_glued("Thesewordsareallgluedtogether andthesewordsaregluedtoo"));
    }

    #[test]
    fn a_pdf_is_printed_drawn_and_read() {
        let text = "# Tea\n\nGreen tea is **good** for you, and this page says so.\n\n1. One\n   - in\n2. Two\n\n|Tea|Price|\n|-|-|\n|Mint|3|\n\n\\newpage\n\n## Second page\n\nWith words on it, enough of them to be read.\n";
        let pdf = make(&Look::default(), &source::blocks(text), Path::new("."), &mut vec![]).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        start();
        assert_eq!(Pdf::open(EMPTY).unwrap().pages.len(), 1);
        let file = Pdf::open(&pdf).unwrap();
        assert_eq!(file.pages.len(), 2);
        let page = image::load_from_memory(&file.draw(0, 400).unwrap()).unwrap();
        assert!(page.width().abs_diff(400) < 3, "{}", page.width());
        let said = super::text(&pdf).unwrap();
        assert!(said.starts_with("[page 1]\n") && said.contains("Green tea is good") && said.contains("[page 2]\nSecond page"), "{said}");
        // What is only a picture is read too.
        let engine = OcrEngine::TryCreateFromUserProfileLanguages();
        if let Ok(engine) = engine {
            assert!(file.seen(&engine, 0).unwrap().contains("Green tea"));
        }
        assert!(Pdf::open(b"%PDF-1.4 no").is_err());
    }

    /// `PIER_PDF=file cargo test --lib real_pdf -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the file PIER_PDF names"]
    fn real_pdf() {
        start();
        for file in std::env::var("PIER_PDF").unwrap().split(';') {
            let bytes = std::fs::read(file).unwrap();
            let t = Instant::now();
            let pdf = Pdf::open(&bytes).unwrap();
            let opened = t.elapsed();
            pdf.draw(0, 1200).unwrap();
            let drawn = t.elapsed() - opened;
            let raw = written(&bytes).unwrap_or_default();
            let t = Instant::now();
            let said = text(&bytes).unwrap();
            println!(
                "{file}: {} pages, opened {opened:?}, a page {drawn:?}, {} pieces, {} glued, text {:?}, {} letters",
                pdf.pages.len(),
                raw.len(),
                raw.iter().filter(|p| is_glued(p)).count(),
                t.elapsed(),
                said.len()
            );
            std::fs::write(format!("{file}.said.txt"), said).unwrap();
            let engine = OcrEngine::TryCreateFromUserProfileLanguages().unwrap();
            std::fs::write(format!("{file}.seen.txt"), pdf.seen(&engine, 0).unwrap()).unwrap();
        }
    }
}
