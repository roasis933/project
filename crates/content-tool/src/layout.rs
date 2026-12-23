//! 地図上の位置。分野ごとの島に置いてから、関係の線で引き寄せる。乱数を使わないので毎回同じ形になる。
use em_core::content::{Bundle, Content};

/// 島の並び（縦長の画面向けに2列）
const COLS: usize = 2;
const PITCH: (f32, f32) = (620., 650.);

pub fn place(b: &mut Bundle) -> Result<(), String> {
    let c = Content::new(b.clone())?;
    let n = c.concepts.len();
    let angle = 2.399_963_f32; // 黄金角
    let home = |d: usize| {
        let (col, row) = (d % COLS, d / COLS);
        let shift = if col == 1 { 150. } else { 0. };
        (col as f32 * PITCH.0, row as f32 * PITCH.1 + shift)
    };
    // 上位概念の中心を島の中に散らす
    let mut seat = vec![(0f32, 0f32); c.clusters.len()];
    for (d, dom) in c.domains.iter().enumerate() {
        let own: Vec<usize> = (0..c.clusters.len())
            .filter(|&k| c.clusters[k].domain == dom.id)
            .collect();
        let (hx, hy) = home(d);
        for (j, &k) in own.iter().enumerate() {
            let t = j as f32 / own.len() as f32 * std::f32::consts::TAU + d as f32;
            let r = if own.len() < 3 { 80. } else { 150. };
            seat[k] = (hx + t.cos() * r, hy + t.sin() * r);
        }
    }
    let mut p: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let (x, y) = seat[c.cluster_of[i]];
            let j = c.members[c.cluster_of[i]]
                .iter()
                .position(|&m| m == i)
                .unwrap_or(9) as f32;
            let r = 34. * (j + 0.5).sqrt();
            (x + (j * angle).cos() * r, y + (j * angle).sin() * r)
        })
        .collect();
    let rounds = 700;
    for step in 0..rounds {
        let cool = 1. - step as f32 / rounds as f32;
        let mut f = vec![(0f32, 0f32); n];
        for i in 0..n {
            for j in i + 1..n {
                let (dx, dy) = (p[i].0 - p[j].0, p[i].1 - p[j].1);
                let dist = (dx * dx + dy * dy).sqrt().max(1.);
                let same = c.domain_of[i] == c.domain_of[j];
                let min = if same { 78. } else { 150. };
                if dist < min {
                    let k = (min - dist) / dist * 0.35;
                    f[i].0 += dx * k;
                    f[i].1 += dy * k;
                    f[j].0 -= dx * k;
                    f[j].1 -= dy * k;
                }
            }
            let (sx, sy) = seat[c.cluster_of[i]];
            f[i].0 += (sx - p[i].0) * 0.06;
            f[i].1 += (sy - p[i].1) * 0.06;
        }
        for i in 0..n {
            for l in c.links[i].iter().filter(|l| l.outgoing) {
                let j = l.to;
                let k = if c.domain_of[i] == c.domain_of[j] {
                    0.03
                } else {
                    0.002
                };
                let (dx, dy) = ((p[j].0 - p[i].0) * k, (p[j].1 - p[i].1) * k);
                f[i].0 += dx;
                f[i].1 += dy;
                f[j].0 -= dx;
                f[j].1 -= dy;
            }
        }
        for i in 0..n {
            p[i].0 += f[i].0 * (0.3 + 0.7 * cool);
            p[i].1 += f[i].1 * (0.3 + 0.7 * cool);
        }
    }
    let x0 = p.iter().map(|v| v.0).fold(f32::MAX, f32::min);
    let y0 = p.iter().map(|v| v.1).fold(f32::MAX, f32::min);
    for (c, v) in b.concepts.iter_mut().zip(p) {
        c.x = (v.0 - x0).round();
        c.y = (v.1 - y0).round();
    }
    Ok(())
}
