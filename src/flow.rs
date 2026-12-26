//! Picture → color regions → letters laid out on a grid or along flowing contours → printable sheet.

use crate::font::{disc_stamp, letter_stamp};
use image::{imageops::FilterType, RgbImage, RgbaImage};
use std::collections::HashMap;

pub const LETTERS: [char; 8] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H'];

/// Working pixels per letter spacing.
const S: f32 = 10.0;
/// Default size of the small gap-filling letters relative to full-size ones.
pub const SMALL: f32 = 0.75;

// ---------------------------------------------------------------- color science

fn srgb_to_lin(c: f32) -> f32 {
    let c = c / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn rgb_to_lab(c: [u8; 3]) -> [f32; 3] {
    let r = srgb_to_lin(c[0] as f32);
    let g = srgb_to_lin(c[1] as f32);
    let b = srgb_to_lin(c[2] as f32);
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    let f = |t: f32| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

pub fn lab_to_rgb(l: [f32; 3]) -> [u8; 3] {
    let fy = (l[0] + 16.0) / 116.0;
    let fx = fy + l[1] / 500.0;
    let fz = fy - l[2] / 200.0;
    let finv = |t: f32| {
        let t3 = t * t * t;
        if t3 > 0.008856 {
            t3
        } else {
            (t - 16.0 / 116.0) / 7.787
        }
    };
    let x = finv(fx) * 0.95047;
    let y = finv(fy);
    let z = finv(fz) * 1.08883;
    let r = 3.2406 * x - 1.5372 * y - 0.4986 * z;
    let g = -0.9689 * x + 1.8758 * y + 0.0415 * z;
    let b = 0.0557 * x - 0.2040 * y + 1.0570 * z;
    let to = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let s = if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [to(r), to(g), to(b)]
}

fn d2(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    // light/dark and hue both matter; hue a little more so dark areas still split by color
    let dl = a[0] - b[0];
    let da = (a[1] - b[1]) * 1.15;
    let db = (a[2] - b[2]) * 1.15;
    dl * dl + da * da + db * db
}

fn nearest(c: &[f32; 3], centers: &[[f32; 3]]) -> usize {
    let mut best = 0;
    let mut bd = f32::MAX;
    for (j, m) in centers.iter().enumerate() {
        let dd = d2(c, m);
        if dd < bd {
            bd = dd;
            best = j;
        }
    }
    best
}

pub fn luma(c: &[u8; 3]) -> f32 {
    0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
}

/// Pick `k` representative colors (k-means in perceptual Lab space, deterministic).
///
/// Every picture area gets a fair say: colors are first bucketed so that one huge
/// smooth area (like a sky gradient) can't take all the colors from smaller,
/// darker areas (like grass and a road).
pub fn pick_palette(lab: &[[f32; 3]], k: usize) -> Vec<[u8; 3]> {
    let k = k.clamp(1, 8);
    if lab.is_empty() {
        return vec![[0, 0, 0]; k];
    }
    // Bucket colors (4 L × 8 a × 8 b units); weight each bucket by sqrt(count).
    let mut buckets: HashMap<(i32, i32, i32), ([f64; 3], f64)> = HashMap::new();
    let stride = (lab.len() / 60000).max(1);
    for c in lab.iter().step_by(stride) {
        let key = ((c[0] / 4.0) as i32, (c[1] / 8.0).floor() as i32, (c[2] / 8.0).floor() as i32);
        let e = buckets.entry(key).or_insert(([0.0; 3], 0.0));
        e.0[0] += c[0] as f64;
        e.0[1] += c[1] as f64;
        e.0[2] += c[2] as f64;
        e.1 += 1.0;
    }
    // ignore rare in-between colors (blurry edges), so every color is really used
    let total_n: f64 = buckets.values().map(|b| b.1).sum();
    let mut keys: Vec<_> = buckets
        .iter()
        .filter(|(_, b)| b.1 >= total_n * 0.0008)
        .map(|(k, _)| *k)
        .collect();
    if keys.len() < k {
        keys = buckets.keys().copied().collect();
    }
    keys.sort();
    let pts: Vec<([f32; 3], f32)> = keys
        .iter()
        .map(|key| {
            let (s, n) = buckets[key];
            (
                [(s[0] / n) as f32, (s[1] / n) as f32, (s[2] / n) as f32],
                (n as f32).powf(0.7),
            )
        })
        .collect();

    // start from the most common color, then keep adding the color most unlike
    // those chosen so far (so a small red flower still gets its own letter)
    let first = pts
        .iter()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        .unwrap()
        .0;
    let mut centers: Vec<[f32; 3]> = vec![first];
    let mut dist: Vec<f32> = pts.iter().map(|p| d2(&p.0, &first)).collect();
    while centers.len() < k {
        let (idx, _) = dist
            .iter()
            .enumerate()
            .map(|(i, d)| (i, d.sqrt() * pts[i].1.powf(0.25)))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .unwrap();
        let next = pts[idx].0;
        centers.push(next);
        for (i, p) in pts.iter().enumerate() {
            dist[i] = dist[i].min(d2(&p.0, &next));
        }
    }
    for round in 0..(50 + 20 * k) {
        // a color nobody uses gets swapped for the worst-matched color
        if round > 0 && round % 20 == 0 && round <= 20 * k {
            let mut weight = vec![0f32; k];
            for p in &pts {
                weight[nearest(&p.0, &centers)] += p.1;
            }
            let total: f32 = weight.iter().sum();
            if let Some(j) = (0..k).find(|&j| weight[j] < total * 0.004) {
                let worst = pts
                    .iter()
                    .max_by(|a, b| {
                        let ea = d2(&a.0, &centers[nearest(&a.0, &centers)]) * a.1;
                        let eb = d2(&b.0, &centers[nearest(&b.0, &centers)]) * b.1;
                        ea.partial_cmp(&eb).unwrap()
                    })
                    .unwrap();
                centers[j] = worst.0;
            }
        }
        let mut sum = vec![[0f64; 4]; k];
        for p in &pts {
            let j = nearest(&p.0, &centers);
            let w = p.1 as f64;
            sum[j][0] += p.0[0] as f64 * w;
            sum[j][1] += p.0[1] as f64 * w;
            sum[j][2] += p.0[2] as f64 * w;
            sum[j][3] += w;
        }
        let mut moved = 0.0;
        for (j, s) in sum.iter().enumerate() {
            if s[3] > 0.0 {
                let n = [(s[0] / s[3]) as f32, (s[1] / s[3]) as f32, (s[2] / s[3]) as f32];
                moved += d2(&n, &centers[j]);
                centers[j] = n;
            }
        }
        if moved < 0.01 && round >= 20 * k {
            break;
        }
    }
    let mut pal: Vec<[u8; 3]> = centers.iter().map(|c| lab_to_rgb(*c)).collect();
    pal.sort_by(|a, b| luma(b).partial_cmp(&luma(a)).unwrap());
    pal
}

// ---------------------------------------------------------------- layout

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Letters follow the edges of each color area in flowing rows (like classic flow art).
    Flow,
    /// Straight rows and columns.
    Grid,
}

#[derive(Clone, Copy)]
pub struct Dot {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub label: u8,
}

pub struct Art {
    /// Working picture size (pixels) and letter spacing in those pixels.
    pub ww: u32,
    pub wh: u32,
    pub s: f32,
    pub cols: u32,
    #[allow(dead_code)]
    pub rows: u32,
    pub lab: Vec<[f32; 3]>,
    pub dots: Vec<Dot>,
}

impl Art {
    /// `boost` (0..2) stretches light/dark contrast and makes colors more vivid.
    pub fn prepare(img: &RgbImage, cols: u32, boost: f32) -> Art {
        let (w, h) = img.dimensions();
        let ww = (cols as f32 * S) as u32;
        let wh = ((ww as f32 * h as f32 / w.max(1) as f32).round() as u32).max(S as u32);
        let small = image::imageops::resize(img, ww, wh, FilterType::Triangle);
        // light blur so photo grain doesn't speckle the color areas
        let small = image::imageops::blur(&small, 0.6);
        let mut lab: Vec<[f32; 3]> = small.pixels().map(|p| rgb_to_lab([p[0], p[1], p[2]])).collect();
        if boost > 0.0 && !lab.is_empty() {
            // Spread the brightness levels out evenly (histogram equalization), so a
            // dark half of a photo (road, grass, trees all in deep shade) gets as many
            // distinct shades as the bright sky. Colors brightened this way get their
            // color strength raised too, so a shaded brown road reads as brown.
            // Local contrast first: a shape that is lighter than what surrounds it
            // (a sunlit road through dark grass) is made more so.
            let big = (ww.max(wh) as f32 / 14.0).max(2.0) as usize;
            let ls: Vec<f32> = lab.iter().map(|c| c[0]).collect();
            let around = box_blur(&ls, ww as usize, wh as usize, big, 3);
            let amount = 0.9 * boost.min(2.0);
            for (c, a) in lab.iter_mut().zip(&around) {
                let l0 = c[0];
                let l1 = (l0 + (l0 - a) * amount).clamp(0.0, 100.0);
                let lift = ((l1 + 6.0) / (l0 + 6.0)).clamp(0.7, 2.0).powf(0.6);
                c[0] = l1;
                c[1] *= lift;
                c[2] *= lift;
            }
            let mut hist = [0f32; 256];
            for c in &lab {
                hist[((c[0] / 100.0 * 255.0) as usize).min(255)] += 1.0;
            }
            let total: f32 = hist.iter().sum();
            let mut cdf = [0f32; 256];
            let mut acc = 0.0;
            for (i, h) in hist.iter().enumerate() {
                acc += h;
                cdf[i] = acc / total;
            }
            let k = (0.6 * boost).clamp(0.0, 1.0);
            let chroma = 1.0 + 0.25 * boost;
            for c in &mut lab {
                let l0 = c[0];
                let eq = 3.0 + 94.0 * cdf[((l0 / 100.0 * 255.0) as usize).min(255)];
                let l1 = l0 + (eq - l0) * k;
                let lift = ((l1 + 6.0) / (l0 + 6.0)).clamp(0.7, 3.0).powf(0.8);
                c[0] = l1.clamp(0.0, 100.0);
                c[1] *= chroma * lift;
                c[2] *= chroma * lift;
            }
        }
        Art {
            ww,
            wh,
            s: S,
            cols,
            rows: ((wh as f32 / S).round() as u32).max(1),
            lab,
            dots: Vec::new(),
        }
    }

    pub fn counts(&self) -> [usize; 8] {
        let mut c = [0usize; 8];
        for d in &self.dots {
            c[d.label as usize] += 1;
        }
        c
    }

    /// Label every working pixel with its nearest palette color, then smooth the areas.
    fn label_map(&self, palette: &[[u8; 3]], cleanup: u32) -> Vec<u8> {
        let pl: Vec<[f32; 3]> = palette.iter().map(|c| rgb_to_lab(*c)).collect();
        let labels: Vec<u8> = self.lab.iter().map(|c| nearest(c, &pl) as u8).collect();
        let radius = match cleanup {
            0 => 1.0,
            1 => 0.25 * self.s,
            2 => 0.6 * self.s,
            _ => 1.0 * self.s,
        };
        mode_filter(&labels, self.ww, self.wh, palette.len(), radius.round() as i32)
    }

    /// `blend` (0..1): how much neighbouring dots mix two colors where the picture fades.
    /// `small` is the size of the gap-filling letters relative to full-size ones.
    #[allow(clippy::too_many_arguments)]
    pub fn apply(&mut self, palette: &[[u8; 3]], cleanup: u32, layout: Layout, fill_gaps: bool, blend: f32, small: f32) {
        let labels = self.label_map(palette, cleanup);
        self.dots = match layout {
            Layout::Grid => self.grid_dots(&labels),
            Layout::Flow => self.flow_dots(&labels, fill_gaps, small),
        };
        if blend > 0.0 {
            self.blend_colors(palette, blend);
        }
    }

    /// Average picture color under a dot.
    fn dot_color(&self, d: &Dot) -> [f32; 3] {
        let r = d.r.max(1.0);
        let (w, h) = (self.ww as i32, self.wh as i32);
        let mut sum = [0f32; 3];
        let mut n = 0.0;
        for y in (d.y - r).floor() as i32..=(d.y + r).ceil() as i32 {
            for x in (d.x - r).floor() as i32..=(d.x + r).ceil() as i32 {
                if x < 0 || y < 0 || x >= w || y >= h {
                    continue;
                }
                let (dx, dy) = (x as f32 + 0.5 - d.x, y as f32 + 0.5 - d.y);
                if dx * dx + dy * dy > r * r {
                    continue;
                }
                let c = self.lab[(y * w + x) as usize];
                sum[0] += c[0];
                sum[1] += c[1];
                sum[2] += c[2];
                n += 1.0;
            }
        }
        if n == 0.0 {
            let i = (d.y as i32).clamp(0, h - 1) * w + (d.x as i32).clamp(0, w - 1);
            return self.lab[i as usize];
        }
        [sum[0] / n, sum[1] / n, sum[2] / n]
    }

    /// Error diffusion over the (irregular) dots: where the picture sits between two
    /// palette colors, neighbouring dots alternate so the eye mixes them.
    fn blend_colors(&mut self, palette: &[[u8; 3]], blend: f32) {
        let pl: Vec<[f32; 3]> = palette.iter().map(|c| rgb_to_lab(*c)).collect();
        let n = self.dots.len();
        let cols: Vec<[f32; 3]> = self.dots.iter().map(|d| self.dot_color(d)).collect();
        let s = self.s;
        let mut order: Vec<usize> = (0..n).collect();
        // serpentine rows of about one letter height
        order.sort_by(|&a, &b| {
            let (da, db) = (&self.dots[a], &self.dots[b]);
            let (ra, rb) = ((da.y / s).floor() as i32, (db.y / s).floor() as i32);
            ra.cmp(&rb).then_with(|| {
                let o = da.x.partial_cmp(&db.x).unwrap();
                if ra % 2 == 0 { o } else { o.reverse() }
            })
        });
        let key = |x: f32, y: f32| ((x / s).floor() as i32, (y / s).floor() as i32);
        let mut hash: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, d) in self.dots.iter().enumerate() {
            hash.entry(key(d.x, d.y)).or_default().push(i);
        }
        let mut done = vec![false; n];
        let mut err = vec![[0f32; 3]; n];
        let reach = 1.7 * s;
        for &i in &order {
            done[i] = true;
            let e0 = err[i];
            let c = [
                (cols[i][0] + e0[0] * blend).clamp(0.0, 100.0),
                cols[i][1] + e0[1] * blend,
                cols[i][2] + e0[2] * blend,
            ];
            let j = nearest(&c, &pl);
            self.dots[i].label = j as u8;
            let e = [c[0] - pl[j][0], c[1] - pl[j][1], c[2] - pl[j][2]];
            let (x, y) = (self.dots[i].x, self.dots[i].y);
            let (kx, ky) = key(x, y);
            let mut nb: Vec<(usize, f32)> = Vec::new();
            for dy in -2..=2 {
                for dx in -2..=2 {
                    if let Some(v) = hash.get(&(kx + dx, ky + dy)) {
                        for &m in v {
                            if done[m] {
                                continue;
                            }
                            let dd = ((self.dots[m].x - x).powi(2) + (self.dots[m].y - y).powi(2)).sqrt();
                            if dd < reach {
                                nb.push((m, 1.0 / dd.max(0.5 * s)));
                            }
                        }
                    }
                }
            }
            let total: f32 = nb.iter().map(|p| p.1).sum();
            if total > 0.0 {
                for (m, wgt) in nb {
                    let f = wgt / total;
                    for k in 0..3 {
                        err[m][k] = (err[m][k] + e[k] * f).clamp(-45.0, 45.0);
                    }
                }
            }
        }
    }

    fn grid_dots(&self, labels: &[u8]) -> Vec<Dot> {
        let mut out = Vec::new();
        let rows = (self.wh as f32 / self.s).floor().max(1.0) as u32;
        for r in 0..rows {
            for c in 0..self.cols {
                let x = (c as f32 + 0.5) * self.s;
                let y = (r as f32 + 0.5) * self.s;
                let i = (y as u32).min(self.wh - 1) * self.ww + (x as u32).min(self.ww - 1);
                out.push(Dot { x, y, r: self.s / 2.0, label: labels[i as usize] });
            }
        }
        out
    }

    fn flow_dots(&self, labels: &[u8], fill_gaps: bool, small: f32) -> Vec<Dot> {
        let (w, h) = (self.ww as usize, self.wh as usize);
        let s = self.s;
        // distance from every pixel to the nearest edge of its color area (or the paper edge)
        let mut seed = vec![f32::INFINITY; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let l = labels[i];
                let edge = x == 0
                    || y == 0
                    || x == w - 1
                    || y == h - 1
                    || labels[i - 1] != l
                    || labels[i + 1] != l
                    || labels[i - w] != l
                    || labels[i + w] != l;
                if edge {
                    seed[i] = 0.0;
                }
            }
        }
        let dist: Vec<f32> = edt(&seed, w, h).into_iter().map(|d| d.sqrt() + 0.5).collect();

        let mut placed: Vec<Dot> = Vec::new();
        let mut hash: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        let key = |x: f32, y: f32| ((x / s).floor() as i32, (y / s).floor() as i32);
        // free space around (x,y): distance to the nearest placed letter's rim
        let clearance = |placed: &Vec<Dot>, hash: &HashMap<(i32, i32), Vec<usize>>, x: f32, y: f32| {
            let (kx, ky) = key(x, y);
            let mut c = f32::INFINITY;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(v) = hash.get(&(kx + dx, ky + dy)) {
                        for &j in v {
                            let d = &placed[j];
                            let dd = ((d.x - x).powi(2) + (d.y - y).powi(2)).sqrt() - d.r;
                            c = c.min(dd);
                        }
                    }
                }
            }
            c
        };

        // candidate points on a fine lattice
        let step = (s / 4.0).max(1.0);
        let mut cands: Vec<(u8, f32, f32, f32)> = Vec::new(); // (ring bucket, x, y, dist)
        let mut y = step / 2.0;
        while y < h as f32 {
            let mut x = step / 2.0;
            while x < w as f32 {
                let d = dist[(y as usize) * w + x as usize];
                // rows of letters sit at s/2, 3s/2, 5s/2 … from each area's edge
                let t = d / s - 0.5;
                let e = (t - t.round()).abs();
                cands.push(((e * 10.0) as u8, x, y, d));
                x += step;
            }
            y += step;
        }
        // ring points first (raster order inside each bucket walks along the rings)
        cands.sort_by(|a, b| a.0.cmp(&b.0));

        let r_main = s / 2.0;
        for &(e, x, y, d) in &cands {
            if e > 3 || d < 0.42 * s {
                continue;
            }
            if clearance(&placed, &hash, x, y) >= r_main * 0.97 {
                hash.entry(key(x, y)).or_default().push(placed.len());
                placed.push(Dot { x, y, r: r_main, label: 0 });
            }
        }
        // second pass: anything that still fits a full-size letter
        for &(_, x, y, d) in &cands {
            if d < 0.42 * s {
                continue;
            }
            if clearance(&placed, &hash, x, y) >= r_main * 0.97 {
                hash.entry(key(x, y)).or_default().push(placed.len());
                placed.push(Dot { x, y, r: r_main, label: 0 });
            }
        }
        if fill_gaps {
            // one fixed small size tucks into the gaps between rows and along edges,
            // so the page has exactly two letter sizes: full and small
            let r_small = small.clamp(0.4, 0.95) * r_main;
            for &(_, x, y, d) in &cands {
                let c = clearance(&placed, &hash, x, y);
                if c >= r_small && d + 0.15 * s >= r_small {
                    hash.entry(key(x, y)).or_default().push(placed.len());
                    placed.push(Dot { x, y, r: r_small, label: 0 });
                }
            }
        }
        for d in &mut placed {
            let i = (d.y as usize).min(h - 1) * w + (d.x as usize).min(w - 1);
            d.label = labels[i];
        }
        placed
    }
}

/// Majority filter in a square window, so tiny specks join their surroundings.
fn mode_filter(labels: &[u8], w: u32, h: u32, k: usize, r: i32) -> Vec<u8> {
    if r <= 0 {
        return labels.to_vec();
    }
    let (w, h) = (w as usize, h as usize);
    let mut best = vec![0u32; w * h];
    let mut out = labels.to_vec();
    let mut integ = vec![0u32; (w + 1) * (h + 1)];
    for l in 0..k as u8 {
        for y in 0..h {
            let mut row = 0u32;
            for x in 0..w {
                row += (labels[y * w + x] == l) as u32;
                integ[(y + 1) * (w + 1) + x + 1] = integ[y * (w + 1) + x + 1] + row;
            }
        }
        for y in 0..h {
            let y0 = (y as i32 - r).max(0) as usize;
            let y1 = ((y as i32 + r + 1) as usize).min(h);
            for x in 0..w {
                let x0 = (x as i32 - r).max(0) as usize;
                let x1 = ((x as i32 + r + 1) as usize).min(w);
                let n = integ[y1 * (w + 1) + x1] + integ[y0 * (w + 1) + x0]
                    - integ[y0 * (w + 1) + x1]
                    - integ[y1 * (w + 1) + x0];
                // ties keep the pixel's own color
                let own = labels[y * w + x] == l;
                if n > best[y * w + x] || (n == best[y * w + x] && own) {
                    best[y * w + x] = n;
                    out[y * w + x] = l;
                }
            }
        }
    }
    out
}

/// Exact squared Euclidean distance transform (Felzenszwalb & Huttenlocher).
fn edt(f: &[f32], w: usize, h: usize) -> Vec<f32> {
    fn pass(f: &[f32], n: usize) -> Vec<f32> {
        let mut d = vec![0f32; n];
        let mut v = vec![0usize; n];
        let mut z = vec![0f32; n + 1];
        let mut k = 0usize;
        z[0] = f32::NEG_INFINITY;
        z[1] = f32::INFINITY;
        let mut first = None;
        for q in 0..n {
            if f[q].is_finite() {
                first = Some(q);
                break;
            }
        }
        let Some(q0) = first else {
            return vec![f32::INFINITY; n];
        };
        v[0] = q0;
        for q in (q0 + 1)..n {
            if !f[q].is_finite() {
                continue;
            }
            loop {
                let p = v[k];
                let sp = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * q as f32 - 2.0 * p as f32);
                if sp <= z[k] && k > 0 {
                    k -= 1;
                } else {
                    k += 1;
                    v[k] = q;
                    z[k] = sp;
                    z[k + 1] = f32::INFINITY;
                    break;
                }
            }
        }
        k = 0;
        for q in 0..n {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let p = v[k];
            let dq = q as f32 - p as f32;
            d[q] = dq * dq + f[p];
        }
        d
    }
    let mut tmp = vec![0f32; w * h];
    let mut col = vec![0f32; h];
    for x in 0..w {
        for y in 0..h {
            col[y] = f[y * w + x];
        }
        let d = pass(&col, h);
        for y in 0..h {
            tmp[y * w + x] = d[y];
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let d = pass(&tmp[y * w..(y + 1) * w], w);
        out[y * w..(y + 1) * w].copy_from_slice(&d);
    }
    out
}

// ---------------------------------------------------------------- sheet rendering

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Black-and-white letters, ready to print.
    Letters,
    /// Letters on a pale tint of their color (to check the result).
    Hint,
    /// Colored dots only: what the finished artwork will look like.
    Finished,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Style {
    pub size: f32,
    pub bold: f32,
    pub ink: u8,
    pub guides: bool,
    pub view: View,
}

pub(crate) fn blend(img: &mut RgbaImage, x: i64, y: i64, col: [u8; 3], a: f32) {
    if a <= 0.0 || x < 0 || y < 0 || x >= img.width() as i64 || y >= img.height() as i64 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    for i in 0..3 {
        p[i] = (p[i] as f32 * (1.0 - a) + col[i] as f32 * a).round() as u8;
    }
}

pub(crate) fn stamp(img: &mut RgbaImage, mask: &[f32], cell: u32, x0: i64, y0: i64, col: [u8; 3]) {
    for y in 0..cell {
        for x in 0..cell {
            blend(img, x0 + x as i64, y0 + y as i64, col, mask[(y * cell + x) as usize]);
        }
    }
}

fn ring_stamp(cell: u32, width: f32) -> Vec<f32> {
    let c = cell as f32;
    let r = c / 2.0 - width / 2.0 - 0.5;
    let mut out = vec![0f32; (cell * cell) as usize];
    for y in 0..cell {
        for x in 0..cell {
            let (dx, dy) = (x as f32 + 0.5 - c / 2.0, y as f32 + 0.5 - c / 2.0);
            let d = ((dx * dx + dy * dy).sqrt() - r).abs();
            out[(y * cell + x) as usize] = (width / 2.0 - d + 0.5).clamp(0.0, 1.0);
        }
    }
    out
}

/// Draw the letters into `img`, scaling working pixels by `scale`, offset by (ox, oy).
pub fn draw_art(img: &mut RgbaImage, ox: f32, oy: f32, scale: f32, art: &Art, palette: &[[u8; 3]], st: &Style) {
    let ink = [st.ink; 3];
    let mut letters: HashMap<(usize, u32), Vec<f32>> = HashMap::new();
    let mut discs: HashMap<u32, Vec<f32>> = HashMap::new();
    let mut rings: HashMap<u32, Vec<f32>> = HashMap::new();
    let ring_w = (art.s * scale / 40.0).max(1.0);
    for d in &art.dots {
        let cell = ((2.0 * d.r * scale).round() as u32).max(2);
        let x0 = (ox + d.x * scale - cell as f32 / 2.0).round() as i64;
        let y0 = (oy + d.y * scale - cell as f32 / 2.0).round() as i64;
        let l = (d.label as usize).min(palette.len() - 1);
        let col = palette[l];
        match st.view {
            View::Finished => {
                let m = discs.entry(cell).or_insert_with(|| disc_stamp(cell, 0.96));
                stamp(img, m, cell, x0, y0, col);
                continue;
            }
            View::Hint => {
                let t = [
                    (255.0 - (255.0 - col[0] as f32) * 0.5) as u8,
                    (255.0 - (255.0 - col[1] as f32) * 0.5) as u8,
                    (255.0 - (255.0 - col[2] as f32) * 0.5) as u8,
                ];
                let m = discs.entry(cell).or_insert_with(|| disc_stamp(cell, 0.96));
                stamp(img, m, cell, x0, y0, t);
            }
            View::Letters => {}
        }
        if st.guides {
            let m = rings.entry(cell).or_insert_with(|| ring_stamp(cell, ring_w));
            stamp(img, m, cell, x0, y0, [200, 200, 200]);
        }
        let m = letters
            .entry((l, cell))
            .or_insert_with(|| letter_stamp(l, cell, st.size, st.bold));
        stamp(img, m, cell, x0, y0, ink);
    }
}


#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    Letter,
    A4,
}

pub const DPI: f32 = 300.0;

impl Paper {
    /// Page size in pixels at 300 DPI, portrait.
    pub fn px(self) -> (u32, u32) {
        match self {
            Paper::Letter => (2550, 3300),
            Paper::A4 => (2480, 3508),
        }
    }
}

pub struct PageLayout {
    pub w: u32,
    pub h: u32,
    /// Page pixels per working pixel.
    pub scale: f32,
    /// Size of a full letter dot on the page, in page pixels.
    pub cell: f32,
    pub ox: f32,
    pub oy: f32,
}

const MARGIN: u32 = 120;
/// Height of the color key row at the top of the page (plus the gap below it).
const KEY_H: u32 = 150;

pub fn page_layout(art: &Art, paper: Paper) -> PageLayout {
    let (pw, ph) = paper.px();
    // always a normal upright page; wide pictures are turned to fit (see `upright`)
    let (w, h) = (pw, ph);
    let aw = (w - 2 * MARGIN) as f32;
    let ah = (h - 2 * MARGIN - KEY_H) as f32;
    let scale = (aw / art.ww as f32).min(ah / art.wh as f32);
    let gw = art.ww as f32 * scale;
    let gh = art.wh as f32 * scale;
    let ox = (w as f32 - gw) / 2.0;
    // letters start right under the key, like a printed flow art page
    let _ = gh;
    let oy = (MARGIN + KEY_H) as f32;
    PageLayout {
        w,
        h,
        scale,
        cell: art.s * scale,
        ox,
        oy,
    }
}

/// Full printable page: color key across the top, then the letters.
pub fn render_page(art: &Art, palette: &[[u8; 3]], names: &[String], st: &Style, paper: Paper) -> RgbaImage {
    let lay = page_layout(art, paper);
    let mut img = RgbaImage::from_pixel(lay.w, lay.h, image::Rgba([255, 255, 255, 255]));
    let gw = art.ww as f32 * lay.scale;
    // empty circles on the sheet to be colored; filled only on the answer key
    let fill = st.view == View::Finished;
    crate::key::draw_key(&mut img, palette, names, lay.ox, lay.ox + gw, MARGIN as f32, fill);
    draw_art(&mut img, lay.ox, lay.oy, lay.scale, art, palette, st);
    img
}

/// Repeated box blur (≈ gaussian) of a single-channel image with radius `r`.
fn box_blur(src: &[f32], w: usize, h: usize, r: usize, passes: usize) -> Vec<f32> {
    let mut a = src.to_vec();
    let mut b = vec![0f32; w * h];
    for _ in 0..passes {
        // horizontal
        for y in 0..h {
            let row = &a[y * w..(y + 1) * w];
            let mut pre = vec![0f32; w + 1];
            for x in 0..w {
                pre[x + 1] = pre[x] + row[x];
            }
            for x in 0..w {
                let x0 = x.saturating_sub(r);
                let x1 = (x + r + 1).min(w);
                b[y * w + x] = (pre[x1] - pre[x0]) / (x1 - x0) as f32;
            }
        }
        // vertical
        let mut pre = vec![0f32; h + 1];
        for x in 0..w {
            for y in 0..h {
                pre[y + 1] = pre[y] + b[y * w + x];
            }
            for y in 0..h {
                let y0 = y.saturating_sub(r);
                let y1 = (y + r + 1).min(h);
                a[y * w + x] = (pre[y1] - pre[y0]) / (y1 - y0) as f32;
            }
        }
    }
    a
}

/// Turn a wide (landscape) picture a quarter turn so it fills an upright page.
pub fn upright(img: &RgbImage, rotate: bool) -> std::borrow::Cow<'_, RgbImage> {
    if rotate && img.width() > img.height() {
        std::borrow::Cow::Owned(image::imageops::rotate90(img))
    } else {
        std::borrow::Cow::Borrowed(img)
    }
}
