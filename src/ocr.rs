//! Windows' own OCR (Windows.Media.Ocr), for the screen's words and numbers: the title, the place, the trip line and
//! the cards' counts. English when Windows has it (the words are matched on the site in English), else the player's
//! own OCR language.

use alogs_pil::{Filter, Image, Mode};

/// Light words on this screen are at least this bright (grey, 0-255), most of the time (`read_light`).
const LIGHT: u8 = 205;

#[cfg(windows)]
pub struct Ocr {
    engine: windows::Media::Ocr::OcrEngine,
    max_dim: u32,
    pub language: String,
}

#[cfg(windows)]
impl Ocr {
    pub fn new() -> Option<Ocr> {
        use windows::Globalization::Language;
        use windows::Media::Ocr::OcrEngine;
        use windows::core::HSTRING;
        let engine = Language::CreateLanguage(&HSTRING::from("en-US"))
            .and_then(|l| OcrEngine::TryCreateFromLanguage(&l))
            .ok()
            .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())?;
        let language = engine.RecognizerLanguage().and_then(|l| l.LanguageTag()).map(|t| t.to_string()).unwrap_or_default();
        Some(Ocr { engine, max_dim: OcrEngine::MaxImageDimension().unwrap_or(4096), language })
    }

    /// The text of a grey picture, its lines joined with " / ".
    fn grey(&self, img: &Image) -> String {
        use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
        use windows::Storage::Streams::DataWriter;
        let (w, h) = (img.width as u32, img.height as u32);
        if w == 0 || h == 0 || w > self.max_dim || h > self.max_dim {
            return String::new();
        }
        let run = || -> windows::core::Result<String> {
            let writer = DataWriter::new()?;
            writer.WriteBytes(&img.data)?;
            let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Gray8, w as i32, h as i32, BitmapAlphaMode::Ignore)?;
            let result = self.engine.RecognizeAsync(&bitmap)?.join()?;
            let mut lines = Vec::new();
            for line in result.Lines()? {
                lines.push(line.Text()?.to_string());
            }
            Ok(lines.join(" / "))
        };
        run().unwrap_or_default().replace(['\t', '\r', '\n'], " ").trim().to_string()
    }

    /// The light words in a box of the picture (made dark on light, grown to about 60 pixels high, as Windows OCR reads
    /// small text badly), read again with darker and lighter cuts until `right` knows them: over a dark world
    /// the place's name is drawn dimmer (its strokes fell apart at LIGHT, "Par / oldf-" for "RV Park: Rosy Mirelands").
    /// The first reading when none is right.
    pub fn read_light(&self, img: &Image, (x0, y0, x1, y1): (usize, usize, usize, usize), right: impl Fn(&str) -> bool) -> String {
        if x1 <= x0 || y1 <= y0 {
            return String::new();
        }
        let part = img.crop_i(x0 as i64, y0 as i64, x1 as i64, y1 as i64).convert(Mode::L);
        let mut first = String::new();
        for light in [LIGHT, 185, 165, 145, 225] {
            let text = self.grey(&prepare(&part, Some(light), 60.0));
            if right(&text) {
                return text;
            }
            if first.is_empty() {
                first = text;
            }
        }
        first
    }

    /// Several boxes read as one line (each card's count), joined by a drawn "+": Windows OCR finds no line in single
    /// digits set apart, and runs them together when they're close, but reads a sum such as "5+3+1+5".
    pub fn read_line(&self, img: &Image, boxes: &[(usize, usize, usize, usize)], height: f64) -> String {
        let parts: Vec<Image> = boxes
            .iter()
            .filter(|b| b.2 > b.0 && b.3 > b.1)
            .map(|&(x0, y0, x1, y1)| trim(&prepare(&img.crop_i(x0 as i64, y0 as i64, x1 as i64, y1 as i64).convert(Mode::L), None, height)))
            .collect();
        if parts.is_empty() {
            return String::new();
        }
        let h = parts.iter().map(|p| p.height).max().unwrap_or(0);
        // the digits' height: the rows with black in any part
        let rows: Vec<usize> = (0..h).filter(|&y| parts.iter().any(|p| y < p.height && (0..p.width).any(|x| p.data[y * p.width + x] == 0))).collect();
        let (top, bottom) = (rows.first().copied().unwrap_or(0), rows.last().copied().unwrap_or(h));
        let dh = (bottom - top + 1).max(8);
        let arm = dh * 55 / 100;
        let thick = (dh / 9).max(2);
        let gap = dh / 4;
        let plus_w = arm + 2 * gap;
        let w: usize = parts.iter().map(|p| p.width).sum::<usize>() + plus_w * parts.len().saturating_sub(1) + 2 * gap;
        let mut line = Image::new(Mode::L, w, h, &[255]);
        let mut x = gap;
        let mid = (top + bottom) / 2;
        for (i, p) in parts.iter().enumerate() {
            if i > 0 {
                let cx = x + plus_w / 2;
                for yy in mid.saturating_sub(arm / 2)..(mid + arm / 2).min(h) {
                    for xx in cx.saturating_sub(thick / 2)..cx + thick - thick / 2 {
                        line.data[yy * w + xx] = 0;
                    }
                }
                for yy in mid.saturating_sub(thick / 2)..(mid + thick - thick / 2).min(h) {
                    for xx in cx.saturating_sub(arm / 2)..cx + arm / 2 {
                        line.data[yy * w + xx] = 0;
                    }
                }
                x += plus_w;
            }
            line.paste(p, x as i64, 0);
            x += p.width;
        }
        let m = 16;
        let mut out = Image::new(Mode::L, w + 2 * m, h + 2 * m, &[255]);
        out.paste(&line, m as i64, m as i64);
        if let Ok(dir) = std::env::var("OUTINGS_DEBUG") {
            let _ = out.save_png(&std::path::Path::new(&dir).join(format!("line-{}-{height}.png", boxes[0].1)));
        }
        self.grey(&out)
    }
}

/// The black part of a prepared picture across (its full height kept, a few pixels of white each side).
fn trim(p: &Image) -> Image {
    let cols: Vec<usize> = (0..p.width).filter(|&x| (0..p.height).any(|y| p.data[y * p.width + x] == 0)).collect();
    let (Some(&a), Some(&b)) = (cols.first(), cols.last()) else { return p.clone() };
    let m = 6;
    p.crop_i(a.saturating_sub(m) as i64, 0, (b + 1 + m).min(p.width) as i64, p.height as i64)
}

/// Black text on white, about 60 pixels high, with a white margin. The screen's light words (white with a dark edge,
/// over the blurred world) are the pixels above `light`; its dark numbers (on the cards' white bands, no `light`) those
/// below `DARK`.
fn prepare(part: &Image, light: Option<u8>, height: f64) -> Image {
    const DARK: u8 = 170;
    let scale = (height / part.height.max(1) as f64).clamp(0.5, 4.0);
    let (w, h) = ((part.width as f64 * scale).round() as usize, (part.height as f64 * scale).round() as usize);
    let mut g = part.resize(w.max(1), h.max(1), Some(Filter::Bicubic));
    for v in g.data.iter_mut() {
        let text = light.map_or(*v < DARK, |l| *v >= l);
        *v = if text { 0 } else { 255 };
    }
    let m = 16;
    let mut out = Image::new(Mode::L, g.width + 2 * m, g.height + 2 * m, &[255]);
    out.paste(&g, m as i64, m as i64);
    if let Ok(dir) = std::env::var("OUTINGS_DEBUG") {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let _ = out.save_png(&std::path::Path::new(&dir).join(format!("ocr-{}.png", N.fetch_add(1, Ordering::Relaxed))));
    }
    out
}

#[cfg(not(windows))]
pub struct Ocr {
    pub language: String,
}

#[cfg(not(windows))]
impl Ocr {
    pub fn new() -> Option<Ocr> {
        None
    }
    pub fn read_light(&self, _: &Image, _: (usize, usize, usize, usize), _: impl Fn(&str) -> bool) -> String {
        String::new()
    }
    pub fn read_line(&self, _: &Image, _: &[(usize, usize, usize, usize)], _: f64) -> String {
        String::new()
    }
}
