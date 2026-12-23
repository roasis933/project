//! 画面の状態と操作。学習の判断は em-core に任せ、ここでは表示の順序と保存だけを扱う。
use crate::js;
use em_core::content::Content;
use em_core::progress::{Calendar, Event, Grade, Progress};
use em_core::queue::{Session, Why};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::time::Duration;

pub struct Game {
    pub content: Content,
    pub events: Vec<Event>,
    pub progress: Progress,
    pub session: Session,
}

#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Feed,
    Map,
}

#[derive(Clone, Copy)]
pub struct Card {
    pub seq: u32,
    /// 重なりの順。先に出したカードほど上。取り消しで戻したカードは一番上。
    pub z: i32,
    pub idx: usize,
    pub why: Why,
    /// 出題時点の状態（紋の塗りと「◯日ぶり」に使う）
    pub stage: usize,
    pub gap: i32,
    pub fresh: bool,
    /// これまでの回答数。始めの数枚だけ使い方を添える。
    pub nth: usize,
    pub revealed: RwSignal<bool>,
    pub leaving: RwSignal<Option<Grade>>,
    pub wished: RwSignal<Option<usize>>,
}

/// 評価したカードの紋が地図へ飛んでいく
#[derive(Clone, Copy, PartialEq)]
pub struct Flight {
    pub seq: u32,
    pub idx: usize,
    pub stage: usize,
    pub stage_up: bool,
}

/// 体系の節目。出会い終えたときと、7日以上空けて全部思い出せたとき。
#[derive(Clone, Copy, PartialEq)]
pub struct Finale {
    pub cluster: usize,
    pub mastered: bool,
}

/// 次に触る場所
const NEXT: &str = ".card:not([inert]) .hit";
/// 答えが見えてから評価を受け付けるまで。連打で、読まずに評価が付くのを防ぐ。
const READ_MS: f64 = 380.;
/// 節目の画面が出てから閉じられるまで
const FINALE_MS: f64 = 600.;

#[derive(Clone, Copy)]
pub struct Ctx {
    pub game: StoredValue<Game>,
    pub cards: RwSignal<Vec<Card>>,
    /// 履歴が変わるたびに増える
    pub tick: RwSignal<u32>,
    pub view: RwSignal<View>,
    pub peek: RwSignal<Option<usize>>,
    pub panel: RwSignal<bool>,
    pub banner: RwSignal<Option<(u32, String)>>,
    pub flight: RwSignal<Option<Flight>>,
    pub finale: RwSignal<Option<Finale>>,
    /// 答えの面を横に引いている距離（px）
    pub drag: RwSignal<f64>,
    /// 今日の分が終わった
    pub rest: RwSignal<bool>,
    pub sound: RwSignal<bool>,
    pub error: RwSignal<Option<String>>,
    /// 地図をまだ見ていない新しい発見
    pub unseen_on_map: StoredValue<Vec<usize>>,
    /// カードは直前のカードのイベント処理中に作られる。寿命を共有しないよう、根元の所有にする。
    root: StoredValue<Owner>,
    ahead: StoredValue<bool>,
    seq: StoredValue<u32>,
    asked_at: StoredValue<f64>,
    think_ms: StoredValue<u32>,
    revealed_at: StoredValue<f64>,
    finale_at: StoredValue<f64>,
}

pub fn now() -> f64 {
    js_sys::Date::now()
}

impl Ctx {
    pub fn new(content: Content, events: Vec<Event>) -> Self {
        let cal = Calendar {
            offset_min: js_sys::Date::new_0().get_timezone_offset(),
        };
        let progress = Progress::replay(&content, &events, cal);
        let ctx = Self {
            game: StoredValue::new(Game {
                content,
                events,
                progress,
                session: Session::new(now() as u64),
            }),
            cards: RwSignal::new(vec![]),
            tick: RwSignal::new(0),
            view: RwSignal::new(View::Feed),
            peek: RwSignal::new(None),
            panel: RwSignal::new(false),
            banner: RwSignal::new(None),
            flight: RwSignal::new(None),
            finale: RwSignal::new(None),
            drag: RwSignal::new(0.),
            rest: RwSignal::new(false),
            sound: RwSignal::new(js::get("sound").as_deref() != Some("off")),
            error: RwSignal::new(None),
            unseen_on_map: StoredValue::new(vec![]),
            root: StoredValue::new(Owner::current().expect("owner")),
            ahead: StoredValue::new(false),
            seq: StoredValue::new(0),
            asked_at: StoredValue::new(now()),
            think_ms: StoredValue::new(0),
            revealed_at: StoredValue::new(0.),
            finale_at: StoredValue::new(0.),
        };
        ctx.resume();
        ctx
    }

    /// 前回、解きかけだった問題から始める。iPhoneは裏に回ったページを捨てることがある。
    fn resume(&self) {
        let today = self.today();
        let saved = js::get("now").unwrap_or_default();
        let mut parts = saved.split('|');
        let mut find = || {
            let id = parts.next()?;
            self.with(|g| {
                let i = g.content.find(id)?;
                let open = !g.progress.seen(i) || g.progress.is_due(i, today);
                (open && !g.content.concepts[i].retired).then_some(i)
            })
        };
        let (now_at, next) = (find(), find());
        let revealed = parts.next() == Some("open");
        self.game.update_value(|g| g.session.wish = now_at);
        self.deal();
        if let (Some(_), true, Some(card)) = (now_at, revealed, self.current()) {
            card.revealed.set(true);
            self.game.update_value(|g| g.session.wish = next);
            if next.is_some() {
                card.wished.set(next);
            }
            self.deal();
        }
    }

    /// 解いている問題と、選んだ次の問題を控える
    fn remember(&self) {
        let Some(card) = self.current() else {
            return js::set("now", "");
        };
        let id = |i: usize| self.with(|g| g.content.concepts[i].id.clone());
        let wished = card.wished.get_untracked().map(id).unwrap_or_default();
        let open = if card.revealed.get_untracked() {
            "open"
        } else {
            ""
        };
        js::set("now", &format!("{}|{wished}|{open}", id(card.idx)));
    }

    pub fn with<T>(&self, f: impl FnOnce(&Game) -> T) -> T {
        self.game.with_value(f)
    }
    /// 履歴の変化に追従する読み取り
    pub fn watch<T>(&self, f: impl FnOnce(&Game) -> T) -> T {
        self.tick.track();
        self.game.with_value(f)
    }
    pub fn today(&self) -> i32 {
        self.with(|g| g.progress.cal.day(now()))
    }
    pub fn sfx(&self, name: &str, n: u32) {
        if self.sound.get_untracked() {
            js::sfx(name, n);
        }
    }

    /// 積んである中で一番上の（まだ評価していない）カード
    pub fn current(&self) -> Option<Card> {
        self.cards
            .get_untracked()
            .into_iter()
            .find(|c| c.leaving.get_untracked().is_none())
    }

    fn make(&self, idx: usize, why: Why) -> Card {
        let today = self.today();
        let state = self.with(|g| g.progress.states[idx]);
        let seq = self.seq.get_value();
        self.seq.set_value(seq + 1);
        self.root.get_value().with(|| Card {
            seq,
            z: 500_000 - seq as i32,
            idx,
            why,
            stage: state.map_or(0, |s| s.stage()),
            gap: state.map_or(0, |s| today - s.last_day),
            fresh: state.is_none(),
            nth: self.with(|g| g.events.len())
                + self.cards.with_untracked(|c| {
                    c.iter()
                        .filter(|c| c.leaving.get_untracked().is_none())
                        .count()
                }),
            revealed: RwSignal::new(false),
            leaving: RwSignal::new(None),
            wished: RwSignal::new(None),
        })
    }

    /// 次の1枚を下に置く
    fn deal(&self) {
        let (today, ahead) = (self.today(), self.ahead.get_value());
        let pick = self
            .game
            .try_update_value(|g| g.session.next(&g.content, &g.progress, today, ahead))
            .flatten();
        if let Some((idx, why)) = pick {
            let card = self.make(idx, why);
            self.cards.update(|c| c.push(card));
        }
        self.rest.set(self.waiting() == 0);
        self.remember();
    }

    pub fn reveal(&self, card: Card) {
        if card.revealed.get_untracked() || card.leaving.get_untracked().is_some() {
            return;
        }
        let ms = (now() - self.asked_at.get_value()).clamp(0., 600_000.);
        self.think_ms.set_value(ms as u32);
        self.revealed_at.set_value(now());
        card.revealed.set(true);
        self.banner.set(None);
        self.sfx("open", 0);
        js::buzz(8);
        if card.fresh {
            let found = self.with(|g| {
                g.content.links[card.idx]
                    .iter()
                    .filter(|l| g.progress.seen(l.to))
                    .count()
            });
            for n in 0..found.min(4) as u32 {
                let ctx = *self;
                set_timeout(
                    move || ctx.sfx("link", n),
                    Duration::from_millis(330 + 90 * n as u64),
                );
            }
        }
        if self.waiting() == 1 {
            self.deal();
        }
        self.remember();
        js::focus(".card.revealed:not([inert]) h2");
    }

    fn waiting(&self) -> usize {
        self.cards
            .get_untracked()
            .iter()
            .filter(|c| c.leaving.get_untracked().is_none())
            .count()
    }

    pub fn rate(&self, card: Card, g: Grade) {
        if now() - self.revealed_at.get_value() >= READ_MS {
            self.rate_swiped(card, g);
        }
    }

    /// 払って評価したとき。連打とは取り違えないので、待たずに受け付ける。
    pub fn rate_swiped(&self, card: Card, g: Grade) {
        if !card.revealed.get_untracked() || card.leaving.get_untracked().is_some() {
            return;
        }
        let t = now();
        let (event, out, stage) = self
            .game
            .try_update_value(|x| {
                let c = &x.content.concepts[card.idx];
                let e = Event {
                    k: format!("{t}-{}", c.id),
                    t,
                    c: c.id.clone(),
                    rev: c.rev,
                    g,
                    ms: self.think_ms.get_value(),
                };
                let out = x.progress.apply(&x.content, &e);
                x.events.push(e.clone());
                let stage = x.progress.states[card.idx].map_or(0, |s| s.stage());
                (e, out, stage)
            })
            .expect("game");
        self.store(&[event]);
        if out.first {
            self.unseen_on_map.update_value(|v| v.push(card.idx));
        }
        if self.with(|g| g.events.len()) == 5 {
            js::persist();
        }

        self.sfx("rate", card.seq);
        js::buzz(10);
        let text = if g == Grade::Recalled && out.gap >= 1 {
            Some(format!("{}日ぶりに思い出せた", out.gap))
        } else if !out.new_links.is_empty() {
            Some(format!("つながり ＋{}", out.new_links.len()))
        } else {
            None
        };
        if out.stage_up.is_some() {
            self.sfx("stage", 0);
        }
        if let Some(text) = text {
            self.banner.set(Some((card.seq, text)));
        }
        self.flight.set(Some(Flight {
            seq: card.seq,
            idx: card.idx,
            stage,
            stage_up: out.stage_up.is_some(),
        }));
        card.leaving.set(Some(g));
        self.tick.update(|n| *n += 1);
        if self.waiting() == 0 {
            self.deal();
        }
        self.remember();
        self.asked_at.set_value(t);

        let ctx = *self;
        set_timeout(
            move || ctx.cards.update(|c| c.retain(|x| x.seq != card.seq)),
            Duration::from_millis(420),
        );
        set_timeout(
            move || {
                if ctx.banner.get_untracked().is_some_and(|b| b.0 == card.seq) {
                    ctx.banner.set(None);
                }
            },
            Duration::from_millis(1700),
        );
        // 次の問題を読み始める前に、去っていくカードに重ねて出す
        let finale = out.mastered.map(|k| (k, true));
        if let Some((cluster, mastered)) = finale.or(out.completed.map(|k| (k, false))) {
            self.sfx("complete", 0);
            self.finale_at.set_value(t);
            self.finale.set(Some(Finale { cluster, mastered }));
            js::focus(".finale");
        } else {
            js::focus(NEXT);
        }
    }

    pub fn close_finale(&self) {
        if now() - self.finale_at.get_value() < FINALE_MS {
            return;
        }
        self.finale.set(None);
        js::focus(NEXT);
        self.asked_at.set_value(now());
    }

    fn store(&self, events: &[Event]) {
        let json = serde_json::to_string(events).expect("json");
        let ctx = *self;
        spawn_local(async move {
            if js::put(&json).await.is_err() {
                ctx.error
                    .set(Some("履歴を端末に保存できませんでした".into()));
            }
        });
    }

    /// 直前の評価を取り消し、答えを開いた状態に戻す
    pub fn undo(&self) {
        let Some(e) = self
            .game
            .try_update_value(|g| {
                let e = g.events.pop()?;
                g.progress = Progress::replay(&g.content, &g.events, g.progress.cal);
                Some(e)
            })
            .flatten()
        else {
            return;
        };
        let Some(idx) = self.with(|g| g.content.find(&e.c)) else {
            return;
        };
        let ctx = *self;
        spawn_local(async move {
            if js::del(&e.k).await.is_err() {
                ctx.error.set(Some("取り消しを保存できませんでした".into()));
            }
        });
        self.finale.set(None);
        self.banner.set(None);
        self.flight.set(None);
        self.revealed_at.set_value(0.);
        self.view.set(View::Feed);
        self.unseen_on_map.update_value(|v| v.retain(|&i| i != idx));
        let mut card = self.make(idx, Why::Wished);
        card.z = 500_000 + card.seq as i32;
        card.revealed.set(true);
        self.cards.update(|c| {
            c.retain(|x| x.leaving.get_untracked().is_none() && x.idx != idx);
            c.insert(0, card);
        });
        if self.waiting() == 1 {
            self.deal();
        }
        self.rest.set(false);
        self.remember();
        js::focus(".card.revealed:not([inert]) h2");
        self.tick.update(|n| *n += 1);
        self.sfx("press", 0);
    }

    /// 関連や地図から、次に解く概念を自分で選ぶ
    pub fn wish(&self, idx: usize) {
        let Some(cur) = self.current() else {
            return self.jump(idx);
        };
        if !cur.revealed.get_untracked() {
            return self.jump(idx);
        }
        cur.wished.set(Some(idx));
        // 下に積んであったカードは出さなかったことにする。それが選んだ概念でも出せるように。
        let stacked = self.waiting() - 1;
        self.cards.update(|c| {
            c.retain(|x| x.seq == cur.seq || x.leaving.get_untracked().is_some());
        });
        self.game.update_value(|g| {
            let n = g.session.shown.len().saturating_sub(stacked);
            g.session.shown.truncate(n);
            g.session.wish = Some(idx);
        });
        self.deal();
        self.sfx("press", 0);
    }

    fn jump(&self, idx: usize) {
        self.cards.set(vec![]);
        self.game.update_value(|g| {
            g.session.shown.pop();
            g.session.wish = Some(idx);
        });
        self.deal();
        self.asked_at.set_value(now());
    }

    pub fn go_ahead(&self) {
        self.ahead.set_value(true);
        self.deal();
        self.asked_at.set_value(now());
    }

    pub fn export(&self) {
        let json = self.with(|g| {
            serde_json::json!({"app": "engineer-mastery", "version": 1, "events": g.events})
                .to_string()
        });
        let d = js_sys::Date::new_0();
        let name = format!(
            "mastery-{}{:02}{:02}.json",
            d.get_full_year(),
            d.get_month() + 1,
            d.get_date()
        );
        js::save(&name, &json);
    }

    /// 重複しない回答だけを足す。既存の履歴は消さない。
    pub fn import(&self) {
        let ctx = *self;
        spawn_local(async move {
            let Ok(text) = js::pick().await else { return };
            let text = text.as_string().unwrap_or_default();
            if text.is_empty() {
                return;
            }
            let parsed = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .filter(|v| v["app"] == "engineer-mastery" && v["version"] == 1)
                .and_then(|v| serde_json::from_value::<Vec<Event>>(v["events"].clone()).ok());
            let Some(new) = parsed else {
                ctx.error
                    .set(Some("このファイルは読み込めませんでした".into()));
                return;
            };
            let added = ctx
                .game
                .try_update_value(|g| {
                    let have: std::collections::HashSet<_> =
                        g.events.iter().map(|e| e.k.clone()).collect();
                    let add: Vec<_> = new.into_iter().filter(|e| !have.contains(&e.k)).collect();
                    g.events.extend(add.iter().cloned());
                    g.events.sort_by(|a, b| a.t.total_cmp(&b.t));
                    g.progress = Progress::replay(&g.content, &g.events, g.progress.cal);
                    add
                })
                .unwrap_or_default();
            ctx.store(&added);
            ctx.tick.update(|n| *n += 1);
            ctx.error
                .set(Some(format!("{}件の回答を読み込みました", added.len())));
        });
    }

    pub fn toggle_sound(&self) {
        self.sound.update(|s| *s = !*s);
        let on = self.sound.get_untracked();
        js::set("sound", if on { "on" } else { "off" });
        self.sfx("rate", 4);
    }
}
