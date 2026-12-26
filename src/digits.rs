//! The cards' count digits, by their look: for the counts Windows OCR doesn't read. Digits OCR did read (on this screen,
//! and on earlier ones, kept in `digits.json` in the data folder) are the templates; a digit is named when its picture is
//! close to one of them. `known_digits.json` holds the game's digits from the start, so a fresh install reads the ones
//! Windows OCR never does (a row with a "7", often): 1 to 7 as they were read on real screens, 0, 8 and 9 from the
//! game's own font.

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

/// The game's digits, in every install.
const BUILT_IN: &str = include_str!("known_digits.json");

/// The templates of a digits file: `{"7": ["<hex of W x H greys>", ...]}`.
fn templates(text: &str) -> Vec<(char, Vec<u8>)> {
    let Ok(serde_json::Value::Object(o)) = serde_json::from_str(text) else { return Vec::new() };
    let picture = |s: &str| s.as_bytes().chunks(2).filter_map(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()).collect::<Vec<u8>>();
    let mut out = Vec::new();
    for (k, v) in &o {
        let Some(c) = k.chars().next().filter(char::is_ascii_digit) else { continue };
        for p in v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(picture).filter(|p| p.len() == W * H) {
            out.push((c, p));
        }
    }
    out
}

pub struct Digits {
    file: Option<PathBuf>,
    built_in: Vec<(char, Vec<u8>)>,
    known: Vec<(char, Vec<u8>)>,
    changed: bool,
}

impl Digits {
    /// The templates kept in `<data>\digits.json` (none when there's no file), beside the built-in ones.
    pub fn load(data: Option<&Path>) -> Digits {
        let file = data.map(|d| d.join("digits.json"));
        let known = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| templates(&t))
            .unwrap_or_default();
        Digits { file, built_in: templates(BUILT_IN), known, changed: false }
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
            let (c, d) = self.known.iter().chain(&self.built_in).map(|(c, k)| (*c, diff(k, &g))).min_by(|a, b| a.1.total_cmp(&b.1))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_digits() {
        let known = templates(BUILT_IN);
        for c in '0'..='9' {
            assert!(known.iter().any(|k| k.0 == c), "no {c}");
        }
        // no digit's picture is close enough to another digit's to be taken for it
        for (a, x) in &known {
            for (b, y) in &known {
                assert!(a == b || diff(x, y) > CLOSE, "{a} looks like {b}: {}", diff(x, y));
            }
        }
        assert!(templates("not json").is_empty() && templates(r#"{"7": ["00"], "x": ["00"]}"#).is_empty());
    }

    /// What a PC learned before the built-in digits came still reads, is still added to, and stays its own file.
    #[test]
    fn learned_beside_built_in() {
        // a count box: the digits' pictures side by side on white
        let row = |pics: &[&Vec<u8>]| {
            let mut img = Image::new(Mode::L, pics.len() * (W + 6) + 6, H + 4, &[255]);
            for (i, p) in pics.iter().enumerate() {
                let mut one = Image::new(Mode::L, W, H, &[255]);
                one.data.copy_from_slice(p);
                img.paste(&one, (6 + i * (W + 6)) as i64, 2);
            }
            let b = (0, 0, img.width, img.height);
            (img, b)
        };
        let known = templates(BUILT_IN);
        let built_in = |c: char| &known.iter().find(|k| k.0 == c).unwrap().1;
        // looks no built-in digit has, so only the PC's own file can name them
        let own_7 = vec![0u8; W * H];
        let own_4: Vec<u8> = (0..W * H).map(|i| if i / W % 6 < 3 || i % W == 0 { 0 } else { 255 }).collect();

        let dir = std::env::temp_dir().join(format!("outings-digits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let hex: String = own_7.iter().map(|x| format!("{x:02x}")).collect();
        std::fs::write(dir.join("digits.json"), format!(r#"{{"7": ["{hex}"]}}"#)).unwrap();

        let mut d = Digits::load(Some(&dir));
        let (img, b) = row(&[&own_7, built_in('9'), built_in('0')]);
        assert_eq!(d.read(&img, b), Some(790));
        assert_eq!(Digits::load(None).read(&img, b), None);
        for c in '0'..='9' {
            let (img, b) = row(&[built_in(c)]);
            assert_eq!(d.read(&img, b), c.to_digit(10), "{c}");
        }

        let (img, b) = row(&[&own_4]);
        assert_eq!(d.read(&img, b), None);
        d.learn(&img, b, 4);
        d.save();
        let d = Digits::load(Some(&dir));
        assert_eq!(d.known.len(), 2, "the file keeps what was learned, not the built-in digits");
        let (img, b) = row(&[&own_4, &own_7, built_in('2')]);
        assert_eq!(d.read(&img, b), Some(472));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
