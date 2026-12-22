//! 概念ごとの紋。IDから決まる4枚の図形で、想起の実績に応じて1枚ずつ塗られる。

enum Seg {
    M(f32, f32),
    L(f32, f32),
    /// 半径, 時計回りか, 終点
    A(f32, bool, f32, f32),
}
use Seg::*;

/// 50×50 の升目に収まる図形
const SHAPES: [&[Seg]; 8] = [
    &[M(0., 0.), L(50., 0.), A(50., true, 0., 50.)],
    &[M(0., 0.), L(50., 0.), L(0., 50.)],
    &[
        M(0., 0.),
        L(50., 0.),
        L(50., 25.),
        A(25., true, 25., 50.),
        A(25., true, 0., 25.),
    ],
    &[M(25., 0.), A(25., true, 25., 50.), A(25., true, 25., 0.)],
    &[
        M(0., 0.),
        L(25., 0.),
        A(25., true, 50., 25.),
        L(50., 50.),
        L(25., 50.),
        A(25., true, 0., 25.),
    ],
    &[
        M(50., 0.),
        A(50., true, 0., 50.),
        L(0., 25.),
        A(25., false, 25., 0.),
    ],
    &[
        M(0., 0.),
        L(50., 0.),
        L(50., 25.),
        L(25., 25.),
        L(25., 50.),
        L(0., 50.),
    ],
    &[M(25., 0.), L(50., 25.), L(25., 50.), L(0., 25.)],
];

pub const SHAPE_COUNT: u8 = SHAPES.len() as u8;

/// `shape` を90度単位で回し、(ox, oy) に置いた SVG パス
pub fn tile_path(shape: u8, rot: u8, ox: f32, oy: f32) -> String {
    let turn = |x: f32, y: f32| {
        let (mut x, mut y) = (x, y);
        for _ in 0..rot % 4 {
            (x, y) = (50. - y, x);
        }
        (x + ox, y + oy)
    };
    let mut d = String::new();
    for s in SHAPES[shape as usize % SHAPES.len()] {
        d += &match *s {
            M(x, y) => {
                let (x, y) = turn(x, y);
                format!("M{x} {y}")
            }
            L(x, y) => {
                let (x, y) = turn(x, y);
                format!("L{x} {y}")
            }
            A(r, cw, x, y) => {
                let (x, y) = turn(x, y);
                format!("A{r} {r} 0 0 {} {x} {y}", cw as u8)
            }
        };
    }
    d + "Z"
}

/// 100×100 に収まる4枚のパス
pub fn emblem(id: &str) -> [String; 4] {
    // FNV-1a。実行環境やRustの版が変わっても同じ紋になるよう自前で固定する。
    let mut h: u64 = 0xcbf29ce484222325;
    for b in id.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    h ^= h >> 29;
    std::array::from_fn(|i| {
        let v = (h >> (i * 8)) as u8;
        tile_path(
            v % SHAPE_COUNT,
            (v >> 3) % 4,
            (i % 2) as f32 * 50.,
            (i / 2) as f32 * 50.,
        )
    })
}
