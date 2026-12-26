//! Simple stroke font for the letters A–H, drawn with adjustable line thickness.


type Pt = (f32, f32);

fn arc(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<Pt> {
    (0..=n)
        .map(|i| {
            let t = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            (cx + rx * t.cos(), cy - ry * t.sin())
        })
        .collect()
}

/// Polylines for each letter in a unit box (y grows downward).
pub fn glyph(letter: usize) -> Vec<Vec<Pt>> {
    match letter {
        0 => vec![
            vec![(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)],
            vec![(0.22, 0.62), (0.78, 0.62)],
        ],
        1 => {
            let mut top = vec![(0.0, 0.5), (0.0, 0.0), (0.62, 0.0)];
            top.extend(arc(0.62, 0.25, 0.3, 0.25, 90.0, -90.0, 12));
            top.push((0.0, 0.5));
            let mut bot = vec![(0.0, 0.5), (0.0, 1.0), (0.66, 1.0)];
            bot.extend(arc(0.66, 0.75, 0.34, 0.25, -90.0, 90.0, 12));
            bot.push((0.0, 0.5));
            vec![top, bot]
        }
        2 => vec![arc(0.5, 0.5, 0.5, 0.5, 45.0, 315.0, 28)],
        3 => {
            let mut p = vec![(0.0, 1.0), (0.0, 0.0), (0.42, 0.0)];
            p.extend(arc(0.42, 0.5, 0.58, 0.5, 90.0, -90.0, 18));
            p.push((0.0, 1.0));
            vec![p]
        }
        4 => vec![
            vec![(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
            vec![(0.0, 0.5), (0.78, 0.5)],
        ],
        5 => vec![
            vec![(1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
            vec![(0.0, 0.5), (0.78, 0.5)],
        ],
        6 => {
            let mut p = arc(0.5, 0.5, 0.5, 0.5, 45.0, 350.0, 30);
            p.push((1.0, 0.54));
            p.push((0.55, 0.54));
            vec![p]
        }
        _ => vec![
            vec![(0.0, 0.0), (0.0, 1.0)],
            vec![(1.0, 0.0), (1.0, 1.0)],
            vec![(0.0, 0.5), (1.0, 0.5)],
        ],
    }
}

fn seg_dist(px: f32, py: f32, a: Pt, b: Pt) -> f32 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let (wx, wy) = (px - a.0, py - a.1);
    let l2 = vx * vx + vy * vy;
    let t = if l2 > 0.0 { ((wx * vx + wy * vy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (dx, dy) = (wx - t * vx, wy - t * vy);
    (dx * dx + dy * dy).sqrt()
}

/// Coverage mask (0..1) for one letter drawn in a `cell`×`cell` square.
/// `size` = letter height as a share of the cell, `bold` = line thickness as a share of the cell.
pub fn letter_stamp(letter: usize, cell: u32, size: f32, bold: f32) -> Vec<f32> {
    let c = cell as f32;
    let stroke = (bold * c).max(0.8);
    let half = stroke / 2.0;
    let gh = (size * c - stroke).max(1.0);
    let gw = gh * 0.72;
    let ox = (c - gw) / 2.0;
    let oy = (c - gh) / 2.0;
    let segs: Vec<(Pt, Pt)> = glyph(letter)
        .into_iter()
        .flat_map(|line| {
            line.windows(2)
                .map(|w| {
                    (
                        (ox + w[0].0 * gw, oy + w[0].1 * gh),
                        (ox + w[1].0 * gw, oy + w[1].1 * gh),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let mut out = vec![0f32; (cell * cell) as usize];
    for y in 0..cell {
        for x in 0..cell {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut d = f32::MAX;
            for &(a, b) in &segs {
                d = d.min(seg_dist(px, py, a, b));
            }
            out[(y * cell + x) as usize] = (half - d + 0.5).clamp(0.0, 1.0);
        }
    }
    out
}

pub fn disc_stamp(cell: u32, frac: f32) -> Vec<f32> {
    let c = cell as f32;
    let r = c * frac / 2.0;
    let mut out = vec![0f32; (cell * cell) as usize];
    for y in 0..cell {
        for x in 0..cell {
            let (dx, dy) = (x as f32 + 0.5 - c / 2.0, y as f32 + 0.5 - c / 2.0);
            out[(y * cell + x) as usize] = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
        }
    }
    out
}

