//! 次の1枚を選ぶ。数値は仮置きで、実際の履歴を見て調整する前提。
use crate::content::Content;
use crate::progress::{Progress, RETRIES};

pub struct Tuning {
    /// 答えられなかった概念を同じ日に再出題するまでに挟む枚数。1回目、2回目。
    pub relearn_gaps: [usize; RETRIES as usize],
    /// 再出題のあと、次の再出題までに必ず挟む枚数。知らない語ばかりでも先へ進めるようにする。
    pub relearn_spacing: usize,
    /// 復習待ちがこの枚数のとき、復習と新規が半々になる
    pub balance: f32,
    /// 復習がこの回数続いたら新規を挟む
    pub max_reviews_in_row: usize,
    /// 復習がどれだけ溜まっても、残りは新規に回す
    pub max_review_share: f32,
}
impl Default for Tuning {
    fn default() -> Self {
        Self {
            relearn_gaps: [5, 14],
            relearn_spacing: 2,
            balance: 4.,
            max_reviews_in_row: 3,
            max_review_share: 0.65,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// 利用者が関連から自分で選んだ
    Wished,
    Relearn,
    Due,
    /// 直前の概念とつながる新規
    Linked,
    Fresh,
    /// 期日前の先取り
    Ahead,
}

/// 始めたばかりのとき、身近な語を優先する枚数
const EASY_CARDS: usize = 5;

/// Knowledge Index の重要度ごとの、新規の出やすさ。先頭は重要度が不明なもの。
const RANK_WEIGHT: [f32; 6] = [1., 0.25, 0.4, 0.7, 1., 1.5];

struct Rng(u64);
impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

pub struct Session {
    /// このセッションで選んだ順
    pub shown: Vec<(usize, Why)>,
    pub wish: Option<usize>,
    pub tuning: Tuning,
    rng: Rng,
}

impl Session {
    pub fn new(seed: u64) -> Self {
        Self {
            shown: vec![],
            wish: None,
            tuning: Tuning::default(),
            rng: Rng(seed | 1),
        }
    }

    fn recent(&self, i: usize, n: usize) -> bool {
        self.shown.iter().rev().take(n).any(|s| s.0 == i)
    }

    /// 選んだ概念を `shown` に積んで返す。今日の分が尽きたら None。`ahead` なら先取りする。
    pub fn next(
        &mut self,
        c: &Content,
        p: &Progress,
        today: i32,
        ahead: bool,
    ) -> Option<(usize, Why)> {
        let pick = self.choose(c, p, today, ahead)?;
        self.shown.push(pick);
        Some(pick)
    }

    fn choose(
        &mut self,
        c: &Content,
        p: &Progress,
        today: i32,
        ahead: bool,
    ) -> Option<(usize, Why)> {
        let last = self.shown.last().map(|s| s.0);
        if let Some(i) = self.wish.take()
            && Some(i) != last
        {
            return Some((i, Why::Wished));
        }
        let gap = self.tuning.relearn_gaps[0];
        let live: Vec<usize> = (0..c.concepts.len())
            .filter(|&i| !c.concepts[i].retired && Some(i) != last)
            .collect();
        let recall = |i: usize| p.states[i].map_or(0., |s| s.retrievability(today));
        let waiting: Vec<usize> = live
            .iter()
            .copied()
            .filter(|&i| p.is_due(i, today))
            .collect();
        // きょう答えられなかった概念は、復習とは別の列で待つ
        let missed = |i: usize| p.states[i].map_or(0, |s| s.missed_on(today)) as usize;
        let (mut retry, mut due): (Vec<usize>, Vec<usize>) =
            waiting.iter().partition(|&&i| missed(i) > 0);
        due.retain(|&i| !self.recent(i, gap));
        // 長く待っているものから
        let order = |i: usize| self.shown.iter().rposition(|s| s.0 == i);
        retry.sort_by_key(|&i| order(i));
        let gaps = self.tuning.relearn_gaps;
        let ready = retry
            .iter()
            .copied()
            .find(|&i| !self.recent(i, gaps[(missed(i) - 1).min(gaps.len() - 1)]));
        let fresh: Vec<usize> = live
            .iter()
            .copied()
            .filter(|&i| !p.seen(i) && !self.recent(i, gap))
            .collect();
        let just_retried = self
            .shown
            .iter()
            .rev()
            .take(self.tuning.relearn_spacing)
            .any(|s| s.1 == Why::Relearn);
        if let Some(i) = ready
            && (!just_retried || (fresh.is_empty() && due.is_empty()))
        {
            return Some((i, Why::Relearn));
        }

        let streak = self
            .shown
            .iter()
            .rev()
            .take_while(|s| matches!(s.1, Why::Due | Why::Relearn))
            .count();
        let n = due.len() as f32;
        let review = !due.is_empty()
            && (fresh.is_empty()
                || (streak < self.tuning.max_reviews_in_row
                    && self.rng.unit()
                        < (n / (n + self.tuning.balance)).min(self.tuning.max_review_share)));
        if review {
            // 忘れかけているものから。直前の数枚の仲間や関連は、答えの手がかりになるので離す。
            due.sort_by(|&a, &b| recall(a).total_cmp(&recall(b)));
            let near = |i: usize| {
                self.shown.iter().rev().take(4).any(|&(l, _)| {
                    c.cluster_of[i] == c.cluster_of[l] || c.links[l].iter().any(|k| k.to == i)
                })
            };
            let pool: Vec<usize> = due.iter().copied().filter(|&i| !near(i)).take(6).collect();
            let i = if pool.is_empty() {
                due[0]
            } else {
                // 毎日同じ順で並ばないように
                pool[(self.rng.unit() * pool.len() as f32) as usize % pool.len()]
            };
            return Some((i, Why::Due));
        }
        if !fresh.is_empty() {
            return Some(self.pick_fresh(c, p, &fresh, last));
        }
        // 間隔を空けたかったが、ほかに出すものがない
        if let Some(&i) = retry.first() {
            return Some((i, Why::Relearn));
        }
        if let Some(&i) = waiting.first() {
            return Some((i, Why::Due));
        }
        if !ahead {
            return None;
        }
        live.iter()
            .copied()
            .filter(|&i| !self.recent(i, gap.min(live.len() - 1)))
            .min_by(|&a, &b| recall(a).total_cmp(&recall(b)))
            .map(|i| (i, Why::Ahead))
    }

    /// つながり・あと少しで揃う体系・手薄な分野に寄せつつ、同じ分野が続きすぎないよう抽選する。
    fn pick_fresh(
        &mut self,
        c: &Content,
        p: &Progress,
        fresh: &[usize],
        last: Option<usize>,
    ) -> (usize, Why) {
        let run = last.map_or(0, |l| {
            self.shown
                .iter()
                .rev()
                .take_while(|s| c.domain_of[s.0] == c.domain_of[l])
                .count()
        });
        let linked = |i: usize| last.is_some_and(|l| c.links[l].iter().any(|k| k.to == i));
        let mut cover = vec![(0f32, 0f32); c.domains.len()];
        for (i, &d) in c.domain_of.iter().enumerate() {
            cover[d].0 += p.seen(i) as u8 as f32;
            cover[d].1 += 1.;
        }
        let weights: Vec<f32> = fresh
            .iter()
            .map(|&i| {
                let d = c.domain_of[i];
                // 概念の多い分野ばかりにならないよう、分野の大きさで割る
                let mut w = (1.5 - cover[d].0 / cover[d].1) / cover[d].1;
                w *= RANK_WEIGHT[c.concepts[i].rank.min(5) as usize];
                // 教材が増えても、つながりをたどる割合が薄まらないようにする
                if linked(i) {
                    w *= c.concepts.len() as f32 / 15.;
                }
                // 最初の数枚は、聞いたことのある語で遊び方をつかんでもらう
                if c.concepts[i].easy && p.seen_count() < EASY_CARDS {
                    w *= 400.;
                }
                let left = c.members[c.cluster_of[i]].iter().filter(|&&j| !p.seen(j));
                if left.count() == 1 {
                    w *= 3.;
                }
                if run >= 2 && last.is_some_and(|l| c.domain_of[l] == d) {
                    w *= 0.05;
                }
                w
            })
            .collect();
        let mut r = self.rng.unit() * weights.iter().sum::<f32>();
        let at = weights
            .iter()
            .position(|w| {
                r -= w;
                r <= 0.
            })
            .unwrap_or(fresh.len() - 1);
        let i = fresh[at];
        (i, if linked(i) { Why::Linked } else { Why::Fresh })
    }
}
