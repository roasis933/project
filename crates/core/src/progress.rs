//! 学習履歴。回答イベントの追記ログだけが原本で、記憶状態や統計はすべて再生して求める。
//! アルゴリズムや教材が変わっても、過去の回答を失わずに計算し直せる。
use crate::content::Content;
use crate::fsrs::{self, Memory, Rating};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum Grade {
    Unknown,
    Close,
    Recalled,
}
impl From<Grade> for u8 {
    fn from(g: Grade) -> u8 {
        g as u8
    }
}
impl TryFrom<u8> for Grade {
    type Error = String;
    fn try_from(n: u8) -> Result<Self, String> {
        [Self::Unknown, Self::Close, Self::Recalled]
            .get(n as usize)
            .copied()
            .ok_or_else(|| format!("不正な自己評価: {n}"))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// 一意キー。バックアップを二重に読み込んでも増えないようにする。
    pub k: String,
    /// UNIX ミリ秒
    pub t: f64,
    /// 概念ID
    pub c: String,
    pub rev: u32,
    pub g: Grade,
    /// 問題表示から答えを開くまでのミリ秒
    pub ms: u32,
}

/// 端末の時差で日を区切る。夜更かしを翌日に数えないよう午前4時を境にする。
#[derive(Clone, Copy, Debug)]
pub struct Calendar {
    /// `Date.getTimezoneOffset()` と同じ向き（日本は -540）
    pub offset_min: f64,
}
impl Calendar {
    pub fn day(self, t: f64) -> i32 {
        ((t - self.offset_min * 60_000. - 4. * 3_600_000.) / 86_400_000.).floor() as i32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct State {
    /// 現在の rev に対する回答がまだなければ None
    pub mem: Option<Memory>,
    pub last_day: i32,
    pub due_day: i32,
    pub last: Grade,
    /// `last_day` に「知らなかった」と答えた回数
    pub misses: u32,
    /// 「知らなかった」が続いている日数
    pub missed_days: u32,
    /// 何日空けて思い出せたかの最長。事実なので、その後忘れても減らさない。
    pub proof: i32,
    pub reviews: u32,
}
impl State {
    pub fn stage(&self) -> usize {
        STAGES.iter().filter(|d| self.proof >= **d).count()
    }
    /// その日に「知らなかった」と答え、まだ思い出せていない回数
    pub fn missed_on(&self, day: i32) -> u32 {
        if self.last_day == day && self.last == Grade::Unknown && self.mem.is_some() {
            self.misses
        } else {
            0
        }
    }
    pub fn retrievability(&self, today: i32) -> f32 {
        self.mem.map_or(0., |m| {
            fsrs::retrievability(m, (today - self.last_day) as f32)
        })
    }
}

/// 答えられなかった概念を、同じ日に出し直す回数。それ以上は翌日に回す。
pub const RETRIES: u32 = 2;

/// 同じ日に覚えた概念の復習が一日に固まらないよう、概念ごとに決まった幅だけ前後させる。
fn spread(id: &str, days: i32) -> i32 {
    if days < 2 {
        return days;
    }
    let w = (days / 10).max(1);
    let h = id.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    });
    days - w + (h >> 8) as i32 % (2 * w + 1)
}

/// 紋が1枚塗られる日数。7日と30日は効果測定の区切りと揃えている。
pub const STAGES: [i32; 4] = [1, 7, 30, 90];
/// 「身についた」とみなす段階（7日）
pub const KEPT: usize = 2;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub first: bool,
    /// 前回からの日数（初回は0）
    pub gap: i32,
    pub stage_up: Option<usize>,
    pub stage_from: usize,
    pub new_links: Vec<usize>,
    /// この回答で全概念が発見された上位概念
    pub completed: Option<usize>,
    /// この回答で、全概念を7日以上空けて思い出せた上位概念
    pub mastered: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub n: u32,
    pub ok: u32,
}

pub struct Progress {
    pub cal: Calendar,
    pub states: Vec<Option<State>>,
    /// 前回から 1〜6日 / 7〜29日 / 30日以上 空けた回答の成績
    pub delayed: [Tally; 3],
    /// 分野ごとの、日を空けた回答の成績
    pub by_domain: Vec<Tally>,
}

impl Progress {
    pub fn replay(content: &Content, events: &[Event], cal: Calendar) -> Self {
        let mut p = Self {
            cal,
            states: vec![None; content.concepts.len()],
            delayed: Default::default(),
            by_domain: vec![Tally::default(); content.domains.len()],
        };
        for e in events {
            p.apply(content, e);
        }
        p
    }

    /// 教材に見つからない概念の回答は、ログに残したまま集計から外す。
    pub fn apply(&mut self, content: &Content, e: &Event) -> Outcome {
        let Some(i) = content.find(&e.c) else {
            return Outcome::default();
        };
        let day = self.cal.day(e.t);
        let prev = self.states[i];
        let first = prev.is_none();
        let mut s = prev.unwrap_or(State {
            mem: None,
            last_day: day,
            due_day: day,
            last: e.g,
            misses: 0,
            missed_days: 0,
            proof: 0,
            reviews: 0,
        });
        let mut out = Outcome {
            first,
            ..Default::default()
        };
        if e.rev == content.concepts[i].rev {
            let gap = if s.mem.is_some() {
                (day - s.last_day).max(0)
            } else {
                0
            };
            let rating = match e.g {
                Grade::Unknown => Rating::Again,
                Grade::Close => Rating::Hard,
                Grade::Recalled => Rating::Good,
            };
            let mut mem = fsrs::next(s.mem, gap as f32, rating);
            // FSRS の Hard は「思い出せたが苦労した」。「惜しかった」は用語が出ていないので、
            // 間隔を縮めはしないが伸ばしもしない。
            if let (Grade::Close, Some(m)) = (e.g, s.mem) {
                mem.stability = mem.stability.min(m.stability);
            }
            let before = s.stage();
            if gap >= 1 {
                let ok = e.g == Grade::Recalled;
                let bucket = match gap {
                    ..7 => 0,
                    7..30 => 1,
                    _ => 2,
                };
                for t in [
                    &mut self.delayed[bucket],
                    &mut self.by_domain[content.domain_of[i]],
                ] {
                    t.n += 1;
                    t.ok += ok as u32;
                }
                if ok {
                    s.proof = s.proof.max(gap);
                }
            }
            if day != s.last_day {
                s.misses = 0;
            }
            if e.g == Grade::Unknown {
                s.misses += 1;
                s.missed_days += (s.misses == 1) as u32;
            } else {
                s.missed_days = 0;
            }
            // 何日も続けて出てこない概念は、一日に何度も突きつけない
            let retries = if s.missed_days > 1 { 1 } else { RETRIES };
            s.due_day = match e.g {
                Grade::Unknown if s.misses <= retries => day,
                Grade::Unknown => day + 1,
                _ => day + spread(&e.c, mem.stability.round().max(1.) as i32),
            };
            s.mem = Some(mem);
            out.gap = gap;
            out.stage_from = before;
            out.stage_up = (s.stage() > before).then(|| s.stage());
        } else {
            // 問いが作り直される前の回答。発見した事実だけを引き継ぐ。
            s.mem = None;
            s.proof = 0;
            s.due_day = day;
        }
        s.last_day = day;
        s.last = e.g;
        s.reviews += 1;
        self.states[i] = Some(s);

        let k = content.cluster_of[i];
        let m = &content.members[k];
        if out.stage_up >= Some(KEPT) {
            let kept = |&j: &usize| self.states[j].is_some_and(|s| s.stage() >= KEPT);
            let newly = out.stage_from < KEPT;
            out.mastered = (newly && m.len() > 1 && m.iter().all(kept)).then_some(k);
        }
        if first {
            out.new_links = content.links[i]
                .iter()
                .map(|l| l.to)
                .filter(|&j| self.seen(j))
                .collect();
            out.completed = (m.len() > 1 && m.iter().all(|&j| self.seen(j))).then_some(k);
        }
        out
    }

    pub fn seen(&self, i: usize) -> bool {
        self.states[i].is_some()
    }
    pub fn seen_count(&self) -> usize {
        self.states.iter().flatten().count()
    }
    pub fn link_count(&self, content: &Content) -> usize {
        content
            .links
            .iter()
            .enumerate()
            .filter(|(i, _)| self.seen(*i))
            .map(|(_, ls)| ls.iter().filter(|l| l.outgoing && self.seen(l.to)).count())
            .sum()
    }
    /// 7日以上空けて思い出せた概念の数
    pub fn kept_count(&self) -> usize {
        self.states
            .iter()
            .flatten()
            .filter(|s| s.proof >= 7)
            .count()
    }
    pub fn is_due(&self, i: usize, today: i32) -> bool {
        self.states[i].is_some_and(|s| s.due_day <= today)
    }
}
