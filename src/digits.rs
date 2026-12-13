//! The cards' count digits, by their look: for the counts Windows OCR doesn't read. Digits OCR did read (on this screen,
//! and on earlier ones, kept in `digits.json` in the data folder) are the templates; a digit is named when its picture is
//! close to one of them. A digit never read yet stays unknown.

use alogs_pil::{Filter, Image, Mode};
use std::path::{Path, PathBuf};

/// A digit's picture: black on white, W x H.
const W: usize = 12;
const H: usize = 18;
/// Most templates kept per digit.
const KEEP: usize = 4;
/// How close a picture must be to a template (mean difference per pixel, 0-255).
const CLOSE: f64 = 38.0;

/// The digits' pictures in a count box: dark text (below DARK) cut into glyphs by the white columns between them, each
/// cut to its own rows and scaled to W x H.
pub fn glyphs(img: &Image, (x0, y0, x1, y1): (usize, usize, usize, usize)) -> Vec<Vec<u8>> {
    const DARK: u8 = 170;
    if x1 <= x0 || y1 <= y0 {
        return Vec::new();
    }
    let g = img.crop_i(x0 as i64, y0 as i64, x1 as i64, y1 as i64).convert(Mode::L);
    let black = |x: usize, y: usize| g.data[y * g.width + x] < DARK;
    let cols: Vec<bool> = (0..g.width).map(|x| (0..g.height).any(|y| black(x, y))).collect();
    let mut out = Vec::new();
    let mut x = 0;
    while x < g.width {
        if !cols[x] {
            x += 1;
            continue;
        }
        let a = x;
        while x < g.width && cols[x] {
            x += 1;
        }
        let rows: Vec<usize> = (0..g.height).filter(|&y| (a..x).any(|xx| black(xx, y))).collect();
        let (Some(&t), Some(&b)) = (rows.first(), rows.last()) else { continue };
        // a speck isn't a digit
        if (b - t + 1) * 3 < g.height || x - a < 2 && b - t < 4 {
            continue;
        }
        let mut part = g.crop_i(a as i64, t as i64, x as i64, b as i64 + 1);
        for v in part.data.iter_mut() {
            *v = if *v < DARK { 0 } else { 255 };
        }
        // keep the shape's proportions: pad to W:H before scaling ("1" is narrow)
        let (pw, ph) = (part.width as f64, part.height as f64);
        let target_w = (ph * W as f64 / H as f64).max(pw).round() as usize;
        let mut padded = Image::new(Mode::L, target_w, part.height, &[255]);
        padded.paste(&part, ((target_w - part.width) / 2) as i64, 0);
        out.push(padded.resize(W, H, Some(Filter::Box)).data);
    }
    out
}

fn diff(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (*x as i32 - *y as i32).unsigned_abs() as f64).sum::<f64>() / a.len().max(1) as f64
}

pub struct Digits {
    file: Option<PathBuf>,
    known: Vec<(char, Vec<u8>)>,
    changed: bool,
}

impl Digits {
    /// The templates kept in `<data>\digits.json` (none when there's no file).
    pub fn load(data: Option<&Path>) -> Digits {
        let file = data.map(|d| d.join("digits.json"));
        let known = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.as_object().cloned())
            .map(|o| {
                o.into_iter()
                    .filter_map(|(k, v)| Some((k.chars().next()?, v)))
                    .filter(|(c, _)| c.is_ascii_digit())
                    .flat_map(|(c, v)| {
                        v.as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|x| x.as_str().map(|s| s.as_bytes().chunks(2).filter_map(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()).collect::<Vec<u8>>()))
                            .filter(|p| p.len() == W * H)
                            .map(move |p| (c, p))
                            .collect::<Vec<_>>()
                    })
                    .collect()
            })
            .unwrap_or_default();
        Digits { file, known, changed: false }
    }

    /// Learns a count OCR read: its digits and the box's glyphs, when there are as many of each.
    pub fn learn(&mut self, img: &Image, b: (usize, usize, usize, usize), count: u32) {
        let text = count.to_string();
        let gs = glyphs(img, b);
        if gs.len() != text.len() {
            return;
        }
        for (c, g) in text.chars().zip(gs) {
            let same: Vec<usize> = self.known.iter().enumerate().filter(|(_, k)| k.0 == c).map(|(i, _)| i).collect();
            if same.iter().any(|&i| diff(&self.known[i].1, &g) < 8.0) {
                continue; // already have one just like it
            }
            if same.len() >= KEEP {
                self.known.remove(same[0]);
            }
            self.known.push((c, g));
            self.changed = true;
        }
    }

    /// A count by its digits' look, or None when one of them is like no template.
    pub fn read(&self, img: &Image, b: (usize, usize, usize, usize)) -> Option<u32> {
        let gs = glyphs(img, b);
        if gs.is_empty() || gs.len() > 5 {
            return None;
        }
        let mut s = String::new();
        for g in gs {
            let (c, d) = self.known.iter().map(|(c, k)| (*c, diff(k, &g))).min_by(|a, b| a.1.total_cmp(&b.1))?;
            if d > CLOSE {
                return None;
            }
            s.push(c);
        }
        s.parse().ok()
    }

    /// Keeps what was learned in `digits.json`.
    pub fn save(&mut self) {
        let Some(f) = &self.file else { return };
        if !self.changed {
            return;
        }
        let mut o = serde_json::Map::new();
        for (c, p) in &self.known {
            let hex: String = p.iter().map(|x| format!("{x:02x}")).collect();
            o.entry(c.to_string()).or_insert_with(|| serde_json::Value::Array(vec![])).as_array_mut().unwrap().push(hex.into());
        }
        if crate::write_whole(f, serde_json::Value::Object(o).to_string().as_bytes()).is_ok() {
            self.changed = false;
        }
    }
}
