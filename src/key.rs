//! The color key printed across the top of the page: [NAME] (dot) LETTER for each color.

use crate::flow::{blend, rgb_to_lab, stamp};
use crate::font::{disc_stamp, letter_stamp};
use ab_glyph::{Font, FontRef, ScaleFont};
use image::RgbaImage;

const KEY_FONT: &[u8] = include_bytes!("../packaging/DejaVuSans-Bold.ttf");

fn key_font() -> FontRef<'static> {
    FontRef::try_from_slice(KEY_FONT).expect("bundled font")
}

fn text_width(font: &FontRef, text: &str, px: f32) -> f32 {
    let f = font.as_scaled(px);
    let mut w = 0.0;
    let mut prev = None;
    for ch in text.chars() {
        let id = f.glyph_id(ch);
        if let Some(p) = prev {
            w += f.kern(p, id);
        }
        w += f.h_advance(id);
        prev = Some(id);
    }
    w
}

/// Draw text with its top-left at (x, y); `px` is the font size in pixels.
fn draw_text(img: &mut RgbaImage, font: &FontRef, text: &str, x: f32, y: f32, px: f32, col: [u8; 3]) {
    let f = font.as_scaled(px);
    let base = y + f.ascent();
    let mut cx = x;
    let mut prev = None;
    for ch in text.chars() {
        let id = f.glyph_id(ch);
        if let Some(p) = prev {
            cx += f.kern(p, id);
        }
        let g = id.with_scale_and_position(px, ab_glyph::point(cx, base));
        if let Some(o) = font.outline_glyph(g) {
            let b = o.px_bounds();
            o.draw(|gx, gy, c| {
                blend(img, b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64, col, c);
            });
        }
        cx += f.h_advance(id);
        prev = Some(id);
    }
}

/// Outline of a rounded rectangle.
#[allow(clippy::too_many_arguments)]
fn rrect_outline(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, col: [u8; 3]) {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (hx, hy) = (w / 2.0 - t / 2.0, h / 2.0 - t / 2.0);
    let r = r.min(hx).min(hy);
    for py in (y - 2.0) as i64..(y + h + 2.0) as i64 {
        for px in (x - 2.0) as i64..(x + w + 2.0) as i64 {
            let qx = (px as f32 + 0.5 - cx).abs() - (hx - r);
            let qy = (py as f32 + 0.5 - cy).abs() - (hy - r);
            let sd = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            let a = (t / 2.0 - sd.abs() + 0.5).clamp(0.0, 1.0);
            blend(img, px, py, col, a);
        }
    }
}

/// Color family (one plain word) for a color, from its perceptual (Lab) hue.
fn family(c: [u8; 3]) -> (&'static str, f32) {
    let lab = rgb_to_lab(c);
    let l = lab[0];
    let chroma = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
    let h = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
    if l < 20.0 || (l < 30.0 && chroma < 20.0) {
        return ("BLACK", l);
    }
    if chroma < 8.0 {
        return (if l > 93.0 { "WHITE" } else { "GRAY" }, l);
    }
    let f = match h {
        h if !(25.0..335.0).contains(&h) => {
            if l > 58.0 || chroma < 40.0 { "PINK" } else { "RED" }
        }
        h if h < 45.0 => {
            if l < 45.0 && chroma < 45.0 {
                "BROWN"
            } else if l > 70.0 {
                "PEACH"
            } else {
                "RED"
            }
        }
        h if h < 75.0 => {
            if l < 55.0 {
                "BROWN"
            } else if l > 78.0 && chroma < 40.0 {
                "PEACH"
            } else if chroma < 30.0 {
                "TAN"
            } else {
                "ORANGE"
            }
        }
        h if h < 102.0 => {
            if l < 50.0 {
                // dark yellows look brown (warmer) or olive green (cooler)
                if h < 88.0 { "BROWN" } else { "GREEN" }
            } else if chroma < 30.0 {
                "TAN"
            } else {
                "YELLOW"
            }
        }
        h if h < 185.0 => "GREEN",
        h if h < 285.0 => "BLUE",
        _ => "PURPLE",
    };
    (f, l)
}

/// Plain marker names for a whole palette, e.g. ["LIGHT PINK", "PINK", "DARK PINK"].
/// Colors in the same family are told apart by how light they are, so no two
/// colors get the same name.
pub fn palette_names(palette: &[[u8; 3]]) -> Vec<String> {
    let fams: Vec<(&str, f32)> = palette.iter().map(|c| family(*c)).collect();
    let mut names = vec![String::new(); palette.len()];
    let mut done = vec![false; palette.len()];
    for i in 0..palette.len() {
        if done[i] {
            continue;
        }
        let fam = fams[i].0;
        let mut group: Vec<usize> = (0..palette.len()).filter(|&j| fams[j].0 == fam).collect();
        group.sort_by(|&a, &b| fams[b].1.partial_cmp(&fams[a].1).unwrap()); // light → dark
        for &j in &group {
            done[j] = true;
        }
        let shadeable = !matches!(fam, "BLACK" | "WHITE");
        let prefixes: Vec<&str> = match group.len() {
            1 => {
                let l = fams[group[0]].1;
                let plain = matches!(fam, "BROWN" | "TAN" | "PEACH" | "GRAY" | "YELLOW");
                vec![if !shadeable || plain {
                    ""
                } else if l > 80.0 {
                    "LIGHT"
                } else if l < 35.0 {
                    "DARK"
                } else {
                    ""
                }]
            }
            2 => {
                let (la, lb) = (fams[group[0]].1, fams[group[1]].1);
                if lb < 45.0 {
                    vec![if la > 55.0 { "LIGHT" } else { "" }, "DARK"]
                } else {
                    let _ = la;
                    vec!["LIGHT", ""]
                }
            }
            3 => vec!["LIGHT", "", "DARK"],
            4 => vec!["PALE", "LIGHT", "", "DARK"],
            _ => {
                let mut v = vec!["PALE", "LIGHT", "", "DARK", "DEEP"];
                while v.len() < group.len() {
                    v.push("DEEP");
                }
                v
            }
        };
        for (k, &j) in group.iter().enumerate() {
            let p = if shadeable { prefixes[k] } else { "" };
            names[j] = if p.is_empty() { fam.to_string() } else { format!("{p} {fam}") };
        }
    }
    // last resort: number any names that still repeat
    for i in 0..names.len() {
        let mut n = 2;
        for j in (i + 1)..names.len() {
            if names[j] == names[i] {
                names[j] = format!("{} {n}", names[i]);
                n += 1;
            }
        }
    }
    names
}

/// Name for a single color on its own.
#[allow(dead_code)]
pub fn color_name(c: [u8; 3]) -> String {
    palette_names(&[c]).remove(0)
}

fn split_lines(name: &str) -> Vec<String> {
    let words: Vec<&str> = name.split_whitespace().collect();
    match words.len() {
        0 => vec![],
        1 => vec![words[0].to_uppercase()],
        n => {
            let half = n.div_ceil(2);
            vec![words[..half].join(" ").to_uppercase(), words[half..].join(" ").to_uppercase()]
        }
    }
}

/// Draw the key centered between `left` and `right`, with its top at `top`.
/// With `fill` false the circles stay empty, for the person to color in with their own marker.
pub fn draw_key(img: &mut RgbaImage, palette: &[[u8; 3]], names: &[String], left: f32, right: f32, top: f32, fill: bool) {
    let font = key_font();
    // the key always prints solid black, whatever gray the letter grid uses
    let dark = [0, 0, 0];
    let (fpx, dot, pad, gap) = (30.0f32, 76.0f32, 14.0f32, 46.0f32);
    let lines: Vec<Vec<String>> = (0..palette.len())
        .map(|i| names.get(i).map(|n| split_lines(n)).unwrap_or_default())
        .collect();
    let tag_w = |ls: &Vec<String>, s: f32| -> f32 {
        if ls.is_empty() {
            0.0
        } else {
            ls.iter().map(|t| text_width(&font, t, fpx * s)).fold(0.0, f32::max) + 2.0 * pad * s
        }
    };
    let entry_w = |i: usize, s: f32| -> f32 {
        let t = tag_w(&lines[i], s);
        t + if t > 0.0 { 12.0 * s } else { 0.0 } + dot * s + 10.0 * s + dot * 0.8 * s
    };
    let total = |s: f32| -> f32 {
        (0..palette.len()).map(|i| entry_w(i, s)).sum::<f32>() + gap * s * palette.len().saturating_sub(1) as f32
    };
    let avail = right - left;
    // shrink to fit the page width when there are many colors
    let s = (avail / total(1.0)).min(1.0);
    let mut x = left + (avail - total(s)) / 2.0;
    let h = dot * s;
    for (i, col) in palette.iter().enumerate() {
        let tw = tag_w(&lines[i], s);
        if tw > 0.0 {
            let n = lines[i].len() as f32;
            let lh = fpx * s * 1.08;
            rrect_outline(img, x, top, tw, h, 12.0 * s, 4.0 * s, dark);
            let ty = top + (h - lh * n) / 2.0;
            for (k, t) in lines[i].iter().enumerate() {
                let w = text_width(&font, t, fpx * s);
                draw_text(img, &font, t, x + (tw - w) / 2.0, ty + k as f32 * lh, fpx * s, dark);
            }
            x += tw + 12.0 * s;
        }
        let ds = h.round() as u32;
        let inner = if fill { *col } else { [255, 255, 255] };
        stamp(img, &disc_stamp(ds, 1.0), ds, x.round() as i64, top.round() as i64, dark);
        stamp(img, &disc_stamp(ds, 0.92), ds, x.round() as i64, top.round() as i64, inner);
        x += dot * s + 10.0 * s;
        let letter = letter_stamp(i, ds, 0.82, 0.13);
        stamp(img, &letter, ds, x.round() as i64, top.round() as i64, dark);
        x += dot * 0.8 * s + gap * s;
    }
}
