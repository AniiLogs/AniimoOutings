//! Reading the game's Trip Rewards screen (the panel the game calls HomeCampDispatchRewards): what Aniimo bring back
//! from an Outing.
//!
//! The screen, top to bottom: the title "Trip Rewards" and the place under it ("RV Park: Sea of Flowers"); one row per
//! Aniimo sent, its portrait with its skill badges under it on the left and its reward cards to the right (each card the
//! item's art over a colour that is the item's quality, its count on a white band below); "Camping: 20h 0m" (the trip
//! just made, as "Send Again" would repeat it) over the two buttons "Confirm" and "Send Again".
//!
//! Positions are in the units of a 16:9 picture 1125 pixels high, from the middle of the picture across and from its
//! top down (`Geo`): the game lays its UI out by the height. The cards are found by their white count bands rather than
//! from fixed places, so a row with fewer or more cards, or fewer rows, still reads.

use alogs_pil::{Filter, Image, Mode};

/// Fingerprint size: SIZE x SIZE RGB, as the site's reference is made (outing-ref.json "size").
pub const SIZE: usize = 16;

/// A card in reference units (a 2000 x 1125 picture): 120 wide, 133.3 apart, its art 121 high over a white band 30 high.
const CARD_W: f64 = 120.0;
const ART_H: f64 = 121.0;
const BAND_H: f64 = 30.0;
/// The window read of a portrait (x, y below the card row's top, side), in reference units. The site's reference cuts the
/// same window out of each head picture drawn 152 across centred at (636, 74): x 44-108, y 32-96 of the 152.
pub const PORTRAIT: (f64, f64, f64) = (604.0, 30.0, 64.0);
/// Where the item's icon sits on a card (x, y from the card's top-left, side): the whole icon, as the site's reference
/// has it. Found by matching the game's own icons on a real screen (`tests::calibrate`).
const ICON_X: f64 = 1.0;
const ICON_Y: f64 = 6.0;
const ICON_SIDE: f64 = 117.0;

/// Reference units to this picture's pixels.
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    cx: f64,
    u: f64,
}

impl Geo {
    pub fn of(img: &Image) -> Geo {
        Geo { cx: img.width as f64 / 2.0, u: img.height as f64 / 1125.0 }
    }
    pub fn x(&self, x: f64) -> f64 {
        self.cx + (x - 1000.0) * self.u
    }
    pub fn y(&self, y: f64) -> f64 {
        y * self.u
    }
    pub fn len(&self, d: f64) -> f64 {
        d * self.u
    }
    /// A box in reference units to pixels (x0, y0, x1, y1), kept inside the picture.
    pub fn rect(&self, img: &Image, x0: f64, y0: f64, x1: f64, y1: f64) -> (usize, usize, usize, usize) {
        let cl = |v: f64, m: usize| v.round().clamp(0.0, m as f64) as usize;
        (cl(self.x(x0), img.width), cl(self.y(y0), img.height), cl(self.x(x1), img.width), cl(self.y(y1), img.height))
    }
}

fn px(img: &Image, x: usize, y: usize) -> [u8; 3] {
    let b = img.mode.bands();
    let i = (y * img.width + x) * b;
    [img.data[i], img.data[i + 1], img.data[i + 2]]
}

fn white(p: [u8; 3]) -> bool {
    let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
    lo >= 222 && hi - lo <= 28
}

/// How much of a horizontal line (pixels) is white.
fn white_share(img: &Image, y: usize, x0: usize, x1: usize) -> f64 {
    if x1 <= x0 || y >= img.height {
        return 0.0;
    }
    let n = (x0..x1.min(img.width)).filter(|&x| white(px(img, x, y))).count();
    n as f64 / (x1 - x0) as f64
}

/// The cheap look made about once a second: are the two white buttons "Confirm" and "Send Again" where this screen has
/// them, with the gap between them not white? Takes the whole picture or just the band `probe_area` asks for.
pub fn buttons_show(img: &Image, top: f64) -> bool {
    // the band read starts at `top` (a share of the picture's height): put it back in place
    let full_h = if top > 0.0 { img.height as f64 / (PROBE.1 - top) } else { img.height as f64 };
    let g = Geo { cx: img.width as f64 / 2.0, u: full_h / 1125.0 };
    let off = top * full_h;
    let y = |ry: f64| (g.y(ry) - off).round().max(0.0) as usize;
    let xs = |a: f64, b: f64| (g.x(a).round().max(0.0) as usize, g.x(b).round().max(0.0) as usize);
    let mut lines = 0;
    for ry in [975.0, 982.0, 996.0, 1003.0] {
        let yy = y(ry);
        if yy >= img.height {
            return false;
        }
        // Confirm: right of its icon and text; Send Again: the same (the texts sit in the middle of each pill)
        let (a0, a1) = xs(860.0, 935.0);
        let (b0, b1) = xs(1320.0, 1375.0);
        let (c0, c1) = xs(670.0, 720.0);
        let (g0, g1) = xs(970.0, 1030.0);
        if white_share(img, yy, a0, a1) > 0.9 && white_share(img, yy, b0, b1) > 0.9 && white_share(img, yy, c0, c1) > 0.9 && white_share(img, yy, g0, g1) < 0.2 {
            lines += 1;
        }
    }
    lines >= 3
}

/// The band (shares of the picture: x0, y0, x1, y1) the cheap look reads.
pub const PROBE: (f64, f64) = (0.855, 0.905);

/// One reward card as read.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// In picture pixels.
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    /// The card's colour: "blue", "purple", "orange", "green", "grey" or "gold" (the item's quality), and its RGB.
    pub colour: &'static str,
    pub rgb: [u8; 3],
    /// The icon's fingerprint: SIZE x SIZE RGB.
    pub fp: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The card row's top (picture pixels).
    pub top: usize,
    pub cards: Vec<Card>,
    /// The portrait's fingerprint (SIZE x SIZE RGB) and the badges' (one per badge found).
    pub portrait_fp: Vec<u8>,
    pub badges: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub rows: Vec<Row>,
}

/// Card colours (measured on the game's cards, the art's top corners): quality 3 blue, 4 purple, 5 orange
/// (item_data.quality of the items on a real screen); green, grey and gold are guesses kept apart.
fn colour_name(p: [u8; 3]) -> &'static str {
    let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    if hi - lo < 30 {
        return "grey";
    }
    if b >= r && b >= g {
        if r > g + 20 { "purple" } else { "blue" }
    } else if r >= g && r >= b {
        if b > g { "purple" } else if g > 170 && r > 220 && b < 120 && g * 100 / r.max(1) > 80 { "gold" } else { "orange" }
    } else {
        "green"
    }
}

fn mean(img: &Image, x0: usize, y0: usize, x1: usize, y1: usize) -> [u8; 3] {
    let mut s = [0u64; 3];
    let mut n = 0u64;
    for y in y0..y1.min(img.height) {
        for x in x0..x1.min(img.width) {
            let p = px(img, x, y);
            for k in 0..3 {
                s[k] += p[k] as u64;
            }
            n += 1;
        }
    }
    if n == 0 {
        return [0, 0, 0];
    }
    [(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8]
}

/// A box of the picture (pixels) as SIZE x SIZE RGB.
pub fn fingerprint(img: &Image, x0: usize, y0: usize, x1: usize, y1: usize) -> Vec<u8> {
    let part = img.crop_i(x0 as i64, y0 as i64, x1 as i64, y1 as i64).convert(Mode::Rgb);
    part.resize(SIZE, SIZE, Some(Filter::Box)).data
}

/// White runs on line y between x0 and x1 as wide as a card's band: (start, end).
fn band_runs(img: &Image, g: &Geo, y: usize, x0: usize, x1: usize) -> Vec<(usize, usize)> {
    let (lo, hi) = (g.len(CARD_W * 0.85), g.len(CARD_W * 1.08));
    let mut out = Vec::new();
    let mut start = None;
    for x in x0..=x1.min(img.width) {
        let w = x < x1.min(img.width) && white(px(img, x, y));
        match (w, start) {
            (true, None) => start = Some(x),
            (false, Some(s)) => {
                let len = (x - s) as f64;
                if len >= lo && len <= hi {
                    out.push((s, x));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// The rows and cards of a Trip Rewards screen, or None when the picture doesn't have them.
pub fn layout(img: &Image) -> Option<Layout> {
    let g = Geo::of(img);
    let (x0, _, x1, _) = g.rect(img, 700.0, 0.0, 1850.0, 0.0);
    let (y0, y1) = (g.y(285.0) as usize, (g.y(900.0) as usize).min(img.height));
    // lines with card-wide white runs, grouped into bands
    let mut bands: Vec<(usize, usize, Vec<(usize, usize)>)> = Vec::new();
    for y in y0..y1 {
        let runs = band_runs(img, &g, y, x0, x1);
        if runs.is_empty() {
            continue;
        }
        match bands.last_mut() {
            Some(b) if (y as f64) - (b.1 as f64) <= g.len(BAND_H) => {
                b.1 = y;
                for r in runs {
                    // one card per place: of overlapping runs (a digit cut one short), the widest
                    match b.2.iter_mut().find(|q| q.0 < r.1 && r.0 < q.1) {
                        Some(q) if r.1 - r.0 > q.1 - q.0 => *q = r,
                        Some(_) => {}
                        None => b.2.push(r),
                    }
                }
            }
            _ => bands.push((y, y, runs)),
        }
    }
    let mut rows = Vec::new();
    for (top_line, _, mut runs) in bands {
        runs.sort();
        // the first card sits at x 751 on every row
        if runs.is_empty() || (runs[0].0 as f64 - g.x(751.0)).abs() > g.len(14.0) {
            continue;
        }
        let card_top = (top_line as f64 - g.len(ART_H)).round().max(0.0) as usize;
        let mut cards = Vec::new();
        for (a, b) in runs {
            let (w, h) = (b - a, g.len(ART_H + BAND_H).round() as usize);
            // its colour: the art's two top corners, inside the rounded edge
            let m = g.len(6.0).round() as usize;
            let s = g.len(10.0).round() as usize;
            let c1 = mean(img, a + m, card_top + m, a + m + s, card_top + m + s);
            let c2 = mean(img, b - m - s, card_top + m, b - m, card_top + m + s);
            let rgb = [((c1[0] as u16 + c2[0] as u16) / 2) as u8, ((c1[1] as u16 + c2[1] as u16) / 2) as u8, ((c1[2] as u16 + c2[2] as u16) / 2) as u8];
            let colour = colour_name(rgb);
            if colour == "grey" && rgb[0] < 200 {
                continue; // not a card: the art's corners are background
            }
            let ix = (a as f64 + g.len(ICON_X)).round() as usize;
            let iy = (card_top as f64 + g.len(ICON_Y)).round() as usize;
            let side = g.len(ICON_SIDE).round() as usize;
            cards.push(Card { x: a, y: card_top, w, h, colour, rgb, fp: fingerprint(img, ix, iy, ix + side, iy + side) });
        }
        if cards.is_empty() {
            continue;
        }
        // the portrait: the inside of the hexagon left of the cards, 64 across (the head is drawn 152 across, centred
        // at x 636, 74 below the card row's top, and clipped by the hexagon: PORTRAIT; found by matching the game's
        // own head pictures, portrait_calibration)
        let top_ref = card_top as f64 / g.u;
        let (px0, py0, px1, py1) = g.rect(img, PORTRAIT.0, top_ref + PORTRAIT.1, PORTRAIT.0 + PORTRAIT.2, top_ref + PORTRAIT.1 + PORTRAIT.2);
        let portrait_fp = fingerprint(img, px0, py0, px1, py1);
        let badges = count_badges(img, &g, top_ref);
        rows.push(Row { top: card_top, cards, portrait_fp, badges });
    }
    (!rows.is_empty()).then_some(Layout { rows })
}

/// The skill badges under a portrait: coloured discs about 30 apart on a dark pill, centred under the portrait (x 636),
/// 118 below the card row's top. They overlap, so they are counted by the pill's width: from the middle out to where
/// the dull background starts on each side.
fn count_badges(img: &Image, g: &Geo, top_ref: f64) -> usize {
    let y = g.y(top_ref + 118.0).round() as usize;
    if y >= img.height {
        return 0;
    }
    let background = |x: usize| {
        let p = px(img, x, y);
        let (hi, lo) = (p[0].max(p[1]).max(p[2]) as i32, p[0].min(p[1]).min(p[2]) as i32);
        let lum = (p[0] as i32 + p[1] as i32 + p[2] as i32) / 3;
        hi - lo < 60 && (95..190).contains(&lum)
    };
    let run = g.len(5.0).round().max(2.0) as usize;
    let mid = g.x(636.0).round() as usize;
    let reach = g.len(110.0).round() as usize;
    let edge = |dir: i64| -> Option<usize> {
        let mut quiet = 0;
        for k in 0..reach {
            let x = mid as i64 + dir * k as i64;
            if x < 0 || x as usize >= img.width {
                return None;
            }
            if background(x as usize) {
                quiet += 1;
                if quiet >= run {
                    return Some(k + 1 - run);
                }
            } else {
                quiet = 0;
            }
        }
        None
    };
    let (Some(l), Some(r)) = (edge(-1), edge(1)) else { return 0 };
    // the badges sit centred under the portrait: the farther edge counts for both sides, as a pale badge (a beige disc)
    // at one end can pass for the background
    let width = 2.0 * l.max(r) as f64 / g.u;
    ((width - 2.0) / 30.5).round().max(0.0) as usize
}

/// The parts of the picture that are this screen's own (pixels: x0, y0, x1, y1): the title and place, each row's
/// portrait, badges and cards, the trip line and the buttons. Everything else (the world behind, name tags, other
/// windows) is left out of the picture that is sent.
pub fn own_parts(img: &Image, l: &Layout) -> Vec<(usize, usize, usize, usize)> {
    let g = Geo::of(img);
    let mut parts = vec![g.rect(img, 700.0, 168.0, 1300.0, 272.0), g.rect(img, 600.0, 920.0, 1400.0, 1028.0)];
    for r in &l.rows {
        let top = r.top as f64 / g.u;
        let right = r.cards.iter().map(|c| c.x + c.w).max().unwrap_or(0) as f64;
        let right_ref = (right - g.cx) / g.u + 1000.0;
        parts.push(g.rect(img, 566.0, top - 4.0, right_ref + 6.0, top + ART_H + BAND_H + 6.0));
    }
    parts
}

/// The picture to send: only `own_parts`, the rest dark, scaled to at most 1080 pixels high.
pub fn masked(img: &Image, parts: &[(usize, usize, usize, usize)]) -> Image {
    let mut out = Image::new(Mode::Rgb, img.width, img.height, &[24, 24, 28]);
    let src = img.convert(Mode::Rgb);
    for &(x0, y0, x1, y1) in parts {
        if x1 > x0 && y1 > y0 {
            out.paste(&src.crop_i(x0 as i64, y0 as i64, x1 as i64, y1 as i64), x0 as i64, y0 as i64);
        }
    }
    if out.height > 1080 {
        let w = (out.width as f64 * 1080.0 / out.height as f64).round() as usize;
        out = out.resize(w, 1080, Some(Filter::Lanczos));
    }
    out
}

/// Text boxes to read (pixels): the title, the place, the trip line.
pub fn title_box(img: &Image) -> (usize, usize, usize, usize) {
    Geo::of(img).rect(img, 760.0, 172.0, 1240.0, 234.0)
}
pub fn place_box(img: &Image) -> (usize, usize, usize, usize) {
    Geo::of(img).rect(img, 700.0, 232.0, 1300.0, 268.0)
}
pub fn trip_box(img: &Image) -> (usize, usize, usize, usize) {
    Geo::of(img).rect(img, 1060.0, 924.0, 1380.0, 960.0)
}
/// A card's count, on its white band (pixels).
pub fn count_box(img: &Image, c: &Card) -> (usize, usize, usize, usize) {
    let g = Geo::of(img);
    let y0 = c.y as f64 + g.len(ART_H + 2.0);
    let pad = g.len(8.0);
    (
        (c.x as f64 + pad).round() as usize,
        y0.round() as usize,
        (c.x as f64 + c.w as f64 - pad).round() as usize,
        (y0 + g.len(BAND_H - 4.0)).round().min(img.height as f64) as usize,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Real screens kept outside the repository (players' pictures are never committed): set OUTINGS_SHOTS to a
    /// folder of them.
    pub fn shot(name: &str) -> Option<Image> {
        let dir = PathBuf::from(std::env::var("OUTINGS_SHOTS").ok()?);
        Image::open_png(&dir.join(name))
    }

    /// Masked NCC of a picture part against an RGBA icon of the same size (only the icon's solid pixels count).
    pub fn ncc(part: &[u8], icon: &[u8]) -> f64 {
        let (mut sa, mut sb, mut n) = (0.0, 0.0, 0.0);
        for (p, q) in part.chunks(3).zip(icon.chunks(4)) {
            if q[3] >= 200 {
                for k in 0..3 {
                    sa += p[k] as f64;
                    sb += q[k] as f64;
                    n += 1.0;
                }
            }
        }
        if n < 30.0 {
            return -1.0;
        }
        let (ma, mb) = (sa / n, sb / n);
        let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
        for (p, q) in part.chunks(3).zip(icon.chunks(4)) {
            if q[3] >= 200 {
                for k in 0..3 {
                    let (a, b) = (p[k] as f64 - ma, q[k] as f64 - mb);
                    num += a * b;
                    da += a * a;
                    db += b * b;
                }
            }
        }
        num / (da.sqrt() * db.sqrt()).max(1e-9)
    }

    /// Where the icon sits on a card: tries offsets and sizes of the game's own icon on a real screen's cards.
    /// OUTINGS_ICONS: a folder with the icons as the reference tool writes them (ui_item_<id>.png).
    #[test]
    fn calibrate() {
        let (Some(img), Ok(icons)) = (shot("ex1.png"), std::env::var("OUTINGS_ICONS")) else { return };
        let l = layout(&img).unwrap();
        let g = Geo::of(&img);
        // (row, card, icon): Spiked Herb, Chromaflare Peony, the egg's icon
        for (r, c, name) in [(0, 0, "ui_item_4010129"), (0, 1, "ui_item_4010124"), (1, 4, "ui_item_560312"), (0, 3, "ui_item_4010123")] {
            let icon = Image::open_png(&PathBuf::from(&icons).join(format!("{name}.png"))).unwrap().convert(Mode::Rgba);
            let card = &l.rows[r].cards[c];
            let mut best = (-2.0, 0.0, 0.0, 0.0);
            for side in (80..=124).step_by(2) {
                let s = g.len(side as f64).round() as usize;
                let ic = icon.resize(s, s, Some(Filter::Box));
                for dy in (-6..=30).step_by(2) {
                    for dx in (-6..=30).step_by(2) {
                        let x = (card.x as f64 + g.len(dx as f64)).round() as i64;
                        let y = (card.y as f64 + g.len(dy as f64)).round() as i64;
                        let part = img.crop_i(x, y, x + s as i64, y + s as i64).convert(Mode::Rgb);
                        let v = ncc(&part.data, &ic.data);
                        if v > best.0 {
                            best = (v, dx as f64, dy as f64, side as f64);
                        }
                    }
                }
            }
            eprintln!("{name}: ncc {:.3} at dx {} dy {} side {}", best.0, best.1, best.2, best.3);
        }
    }

    #[test]
    fn colours() {
        assert_eq!(colour_name([67, 131, 212]), "blue");
        assert_eq!(colour_name([221, 155, 82]), "orange");
        assert_eq!(colour_name([180, 100, 220]), "purple");
        assert_eq!(colour_name([140, 140, 140]), "grey");
    }

    #[test]
    fn example_screen() {
        let Some(img) = shot("ex1.png") else { return };
        let top = PROBE.0;
        let band = img.crop_i(0, (img.height as f64 * top) as i64, img.width as i64, (img.height as f64 * PROBE.1) as i64);
        assert!(buttons_show(&band, top), "the buttons in the band");
        assert!(buttons_show(&img, 0.0), "the buttons in the whole picture");
        let l = layout(&img).expect("a layout");
        for r in &l.rows {
            eprintln!("row {} {:?}", r.top, r.cards.iter().map(|c| (c.x, c.w, c.colour, c.rgb)).collect::<Vec<_>>());
        }
        let counts: Vec<usize> = l.rows.iter().map(|r| r.cards.len()).collect();
        assert_eq!(counts, vec![4, 5, 4]);
        let colours: Vec<Vec<&str>> = l.rows.iter().map(|r| r.cards.iter().map(|c| c.colour).collect()).collect();
        assert_eq!(colours[0], vec!["blue", "orange", "purple", "purple"]);
        assert_eq!(colours[1], vec!["blue", "purple", "purple", "orange", "orange"]);
        assert_eq!(colours[2], vec!["purple", "orange", "blue", "purple"]);
        let badges: Vec<usize> = l.rows.iter().map(|r| r.badges).collect();
        assert_eq!(badges, vec![3, 4, 3]);
        let out = masked(&img, &own_parts(&img, &l));
        // the name tag at the left edge is gone
        let g = Geo::of(&out);
        let (x0, y0, x1, y1) = g.rect(&out, 10.0, 340.0, 170.0, 362.0);
        for y in y0..y1 {
            for x in x0..x1 {
                assert_eq!(px(&out, x, y), [24, 24, 28]);
            }
        }
        if let Ok(dir) = std::env::var("OUTINGS_SHOTS") {
            out.save_png(&PathBuf::from(dir).join("ex1-masked.png")).unwrap();
        }
    }
}

#[cfg(test)]
mod portrait_calibration {
    use super::tests::{ncc, shot};
    use super::*;

    /// Which head picture and where: every Aniimo head (OUTINGS_ICONS, ui_pethead_*.png) at sizes and offsets around
    /// the hexagon, on half-size pictures to keep it quick.
    #[test]
    fn calibrate_portraits() {
        let (Some(img), Ok(icons)) = (shot("ex1.png"), std::env::var("OUTINGS_ICONS")) else { return };
        let l = layout(&img).unwrap();
        let g = Geo::of(&img);
        let heads: Vec<(String, Image)> = std::fs::read_dir(&icons)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("ui_pethead_"))
            .map(|e| (e.file_name().to_string_lossy().to_string(), Image::open_png(&e.path()).unwrap().convert(Mode::Rgba)))
            .collect();
        for r in &l.rows {
            let top = r.top as f64 / g.u;
            let mut best: Vec<(f64, String, f64, f64, f64)> = Vec::new();
            for (name, head) in &heads {
                let mut b = (-2.0, 0.0, 0.0, 0.0);
                // the hexagon's inside, 64 across, at (636, top + 62): the head is drawn larger and clipped
                let (wx0, wy0, w) = (636.0 - 32.0, top + 30.0, 64.0);
                let k = 32usize;
                let part = img.crop(g.x(wx0), g.y(wy0), g.x(wx0 + w), g.y(wy0 + w)).resize(k, k, Some(Filter::Box)).convert(Mode::Rgb);
                for side in (96..=200).step_by(8) {
                    for dy in (-24..=24).step_by(4) {
                        for dx in (-16..=16).step_by(4) {
                            let (sx0, sy0) = (636.0 + dx as f64 - side as f64 / 2.0, top + 66.0 + dy as f64 - side as f64 / 2.0);
                            let f = head.width as f64 / side as f64;
                            let ic = head.crop((wx0 - sx0) * f, (wy0 - sy0) * f, (wx0 + w - sx0) * f, (wy0 + w - sy0) * f).resize(k, k, Some(Filter::Box));
                            let v = ncc(&part.data, &ic.data);
                            if v > b.0 {
                                b = (v, dx as f64, dy as f64, side as f64);
                            }
                        }
                    }
                }
                best.push((b.0, name.clone(), b.1, b.2, b.3));
            }
            best.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            eprintln!("row {}: {:?}", r.top, &best[..4]);
        }
    }
}
