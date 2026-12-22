//! FSRS-6 の状態更新。式と既定値は open-spaced-repetition/fsrs-rs の `model_v6.rs`、
//! `inference_v6.rs` に合わせている。個人の履歴による最適化は、履歴が溜まってから検討する。

const W: [f32; 21] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835,
    0.0614, 0.2629, 1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542,
];
const S_MIN: f32 = 0.001;
const S_MAX: f32 = 36500.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    /// 想起確率が90%まで下がる日数
    pub stability: f32,
    pub difficulty: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
}

fn d0(rating: f32) -> f32 {
    W[4] - (W[5] * (rating - 1.0)).exp() + 1.0
}

pub fn retrievability(m: Memory, days: f32) -> f32 {
    let factor = 0.9f32.powf(-1.0 / W[20]) - 1.0;
    (days.max(0.0) / m.stability * factor + 1.0).powf(-W[20])
}

pub fn next(prev: Option<Memory>, days: f32, rating: Rating) -> Memory {
    let g = rating as u8 as f32;
    let Some(m) = prev else {
        return Memory {
            stability: W[rating as usize - 1],
            difficulty: d0(g).clamp(1.0, 10.0),
        };
    };
    let (s, d) = (m.stability, m.difficulty);
    let r = retrievability(m, days);
    let stability = if days < 1.0 {
        let inc = (W[17] * (g - 3.0 + W[18])).exp() * s.powf(-W[19]);
        s * if rating == Rating::Again {
            inc
        } else {
            inc.max(1.0)
        }
    } else if rating == Rating::Again {
        let cap = s / (W[17] * W[18]).exp();
        let new =
            W[11] * d.powf(-W[12]) * ((s + 1.0).powf(W[13]) - 1.0) * ((1.0 - r) * W[14]).exp();
        new.min(cap)
    } else {
        let hard = if rating == Rating::Hard { W[15] } else { 1.0 };
        let grow =
            W[8].exp() * (11.0 - d) * s.powf(-W[9]) * (((1.0 - r) * W[10]).exp() - 1.0) * hard;
        s * (grow + 1.0)
    };
    let moved = d - W[6] * (g - 3.0) * (10.0 - d) / 9.0;
    Memory {
        stability: stability.clamp(S_MIN, S_MAX),
        difficulty: (W[7] * d0(4.0) + (1.0 - W[7]) * moved).clamp(1.0, 10.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stability_is_the_90_percent_point() {
        let m = Memory {
            stability: 10.0,
            difficulty: 5.0,
        };
        assert!((retrievability(m, 10.0) - 0.9).abs() < 1e-4);
        assert_eq!(retrievability(m, 0.0), 1.0);
    }

    #[test]
    fn delayed_success_grows_and_failure_shrinks() {
        let first = next(None, 0.0, Rating::Good);
        assert!((first.stability - 2.3065).abs() < 1e-4);
        let ok = next(Some(first), 2.0, Rating::Good);
        let hard = next(Some(first), 2.0, Rating::Hard);
        let ng = next(Some(first), 2.0, Rating::Again);
        assert!(ok.stability > hard.stability && hard.stability > first.stability);
        assert!(ng.stability < first.stability);
        assert!(ng.difficulty > ok.difficulty);
    }

    #[test]
    fn later_success_is_worth_more() {
        let m = next(None, 0.0, Rating::Good);
        let early = next(Some(m), 1.0, Rating::Good);
        let late = next(Some(m), 5.0, Rating::Good);
        assert!(late.stability > early.stability);
    }
}
