use em_core::content::{Bundle, Content};
use em_core::progress::{Calendar, Event, Grade, Progress};
use em_core::queue::{Session, Why};
use serde_json::json;

const JST: Calendar = Calendar { offset_min: -540. };
const DAY: f64 = 86_400_000.;
const T0: f64 = 1_780_000_000_000.;

fn concept(id: &str, cluster: &str) -> serde_json::Value {
    json!({"id": id, "term": id, "cluster": cluster, "q": "?", "a": "!", "use": "", "limit": ""})
}
fn build(concepts: Vec<serde_json::Value>) -> Content {
    let b: Bundle = serde_json::from_value(json!({
        "schema": 1,
        "domains": [
            {"id": "d1", "name": "1", "color": "#fff", "shape": 0},
            {"id": "d2", "name": "2", "color": "#fff", "shape": 0}
        ],
        "clusters": [
            {"id": "k1", "name": "k1", "domain": "d1", "insight": ""},
            {"id": "k2", "name": "k2", "domain": "d2", "insight": ""}
        ],
        "concepts": concepts,
    }))
    .unwrap();
    Content::new(b).unwrap()
}
fn small() -> Content {
    let mut a = concept("a", "k1");
    a["rel"] = json!([["similar", "b"]]);
    build(vec![a, concept("b", "k1"), concept("x", "k2")])
}
fn ev(c: &str, day: f64, g: Grade) -> Event {
    Event {
        k: format!("{c}{day}"),
        t: T0 + day * DAY,
        c: c.into(),
        rev: 1,
        g,
        ms: 0,
    }
}

#[test]
fn discovery_links_and_completion() {
    let c = small();
    let mut p = Progress::replay(&c, &[], JST);
    let o = p.apply(&c, &ev("a", 0., Grade::Unknown));
    assert!(o.first && o.new_links.is_empty() && o.completed.is_none());
    let o = p.apply(&c, &ev("b", 0., Grade::Recalled));
    assert_eq!((o.new_links, o.completed), (vec![0], Some(0)));
    assert_eq!(p.link_count(&c), 1);
}

#[test]
fn only_delayed_recall_counts_as_retention() {
    let c = small();
    let e = [ev("a", 0., Grade::Recalled), ev("a", 0.01, Grade::Recalled)];
    let mut p = Progress::replay(&c, &e, JST);
    assert_eq!(p.states[0].unwrap().stage(), 0);
    let o = p.apply(&c, &ev("a", 8., Grade::Recalled));
    assert_eq!(o.stage_up, Some(2));
    assert_eq!(p.delayed[1].ok, 1);
    // 忘れても実績は減らず、復習だけが早まる
    p.apply(&c, &ev("a", 20., Grade::Unknown));
    let s = p.states[0].unwrap();
    assert_eq!((s.stage(), s.due_day), (2, s.last_day));
}

#[test]
fn close_does_not_extend_interval() {
    let c = small();
    let mut p = Progress::replay(&c, &[ev("a", 0., Grade::Recalled)], JST);
    let before = p.states[0].unwrap().mem.unwrap().stability;
    p.apply(&c, &ev("a", 3., Grade::Close));
    assert!(p.states[0].unwrap().mem.unwrap().stability <= before);
}

#[test]
fn history_survives_content_changes() {
    let e = [
        ev("a", 0., Grade::Recalled),
        ev("a", 8., Grade::Recalled),
        ev("gone", 8., Grade::Close),
    ];
    // 表記・カテゴリ変更
    let mut a = concept("a", "k2");
    a["term"] = json!("新しい名前");
    let c = build(vec![a.clone()]);
    let p = Progress::replay(&c, &e, JST);
    assert_eq!(p.states[0].unwrap().stage(), 2);
    // 統合：旧IDの履歴を引き継ぐ
    let mut m = concept("merged", "k1");
    m["was"] = json!(["a"]);
    let c = build(vec![m]);
    let p = Progress::replay(&c, &e, JST);
    assert_eq!(p.states[0].unwrap().stage(), 2);
    // 問いの意味が変わった：発見は残り、記憶の推定はやり直す
    a["rev"] = json!(2);
    let c = build(vec![a]);
    let p = Progress::replay(&c, &e, JST);
    let s = p.states[0].unwrap();
    assert!(p.seen(0) && s.mem.is_none() && s.stage() == 0 && p.is_due(0, s.last_day));
}

#[test]
fn day_changes_at_four_in_the_morning() {
    let midnight = 1_767_193_200_000.; // 2026-01-01T00:00+09:00
    assert_eq!(JST.day(midnight), JST.day(midnight - 3_600_000.));
    assert_eq!(JST.day(midnight + 4. * 3_600_000.), JST.day(midnight) + 1);
}

fn many() -> Content {
    let k = ["k1", "k2"];
    build(
        (0..40)
            .map(|i| concept(&format!("c{i}"), k[i % 2]))
            .collect(),
    )
}

#[test]
fn unknown_comes_back_after_a_gap() {
    let c = many();
    let mut p = Progress::replay(&c, &[], JST);
    let mut s = Session::new(7);
    let today = JST.day(T0);
    let (first, _) = s.next(&c, &p, today, false).unwrap();
    p.apply(&c, &ev(&c.concepts[first].id, 0., Grade::Unknown));
    let back = (1..20).find(|_| {
        let (i, why) = s.next(&c, &p, today, false).unwrap();
        p.apply(&c, &ev(&c.concepts[i].id, 0., Grade::Recalled));
        i == first && why == Why::Relearn
    });
    assert_eq!(back, Some(6));
}

/// 知らない語ばかりの人が、同じ数問から出られなくなってはいけない。
#[test]
fn honest_beginner_keeps_moving_forward() {
    let c = many();
    let mut p = Progress::replay(&c, &[], JST);
    let mut s = Session::new(3);
    let today = JST.day(T0);
    let mut times = vec![0; c.concepts.len()];
    for n in 1..=30 {
        let (i, _) = s.next(&c, &p, today, false).unwrap();
        times[i] += 1;
        p.apply(&c, &ev(&c.concepts[i].id, 0., Grade::Unknown));
        assert!(p.seen_count() * 3 >= n * 2, "{n}枚で{}語", p.seen_count());
    }
    // 全部「知らなかった」でも、1語3回までで一日が終わる
    while let Some((i, _)) = s.next(&c, &p, today, false) {
        times[i] += 1;
        p.apply(&c, &ev(&c.concepts[i].id, 0., Grade::Unknown));
    }
    assert!(times.iter().all(|&t| t == 3), "{times:?}");
    assert!((0..40).all(|i| p.is_due(i, today + 1)));
}

#[test]
fn cluster_is_mastered_only_after_a_week() {
    let c = small();
    let e = ["a", "b"].map(|i| ev(i, 0., Grade::Recalled));
    let mut p = Progress::replay(&c, &e, JST);
    assert_eq!(p.apply(&c, &ev("a", 3., Grade::Recalled)).mastered, None);
    assert_eq!(p.apply(&c, &ev("a", 11., Grade::Recalled)).mastered, None);
    assert_eq!(
        p.apply(&c, &ev("b", 11., Grade::Recalled)).mastered,
        Some(0)
    );
    assert_eq!(p.apply(&c, &ev("b", 60., Grade::Recalled)).mastered, None);
}

#[test]
fn backlog_still_leaves_room_for_new() {
    let c = many();
    let old: Vec<_> = (0..30)
        .map(|i| ev(&format!("c{i}"), 0., Grade::Recalled))
        .collect();
    let mut p = Progress::replay(&c, &old, JST);
    let mut s = Session::new(42);
    let today = JST.day(T0 + 10. * DAY);
    let mut seq = vec![];
    for _ in 0..20 {
        let (i, w) = s.next(&c, &p, today, false).unwrap();
        p.apply(&c, &ev(&c.concepts[i].id, 10., Grade::Recalled));
        seq.push((i, w));
    }
    let new = seq.iter().filter(|x| x.1 == Why::Fresh).count();
    assert!((2..12).contains(&new), "{new}");
    assert!(seq.windows(2).all(|w| w[0].0 != w[1].0));
}

#[test]
fn finished_day_stops_unless_asked() {
    let c = small();
    let e = ["a", "b", "x"].map(|i| ev(i, 0., Grade::Recalled));
    let p = Progress::replay(&c, &e, JST);
    let mut s = Session::new(1);
    let today = JST.day(T0);
    assert_eq!(s.next(&c, &p, today, false), None);
    assert_eq!(s.next(&c, &p, today, true).unwrap().1, Why::Ahead);
    s.wish = Some(1);
    let last = s.shown.last().unwrap().0;
    let got = s.next(&c, &p, today, false);
    assert_eq!(got, (last != 1).then_some((1, Why::Wished)));
}

/// 直前に答えを見た用語の仲間を続けて復習に出すと、思い出したのか見たのか区別できない。
#[test]
fn reviews_keep_related_concepts_apart() {
    let mut cs = vec![];
    for i in 0..30 {
        let mut c = concept(&format!("c{i}"), ["k1", "k2"][i % 2]);
        if i >= 2 && i % 4 < 2 {
            c["rel"] = json!([["similar", format!("c{}", i - 2)]]);
        }
        cs.push(c);
    }
    let c = build(cs);
    let old: Vec<_> = (0..30)
        .map(|i| ev(&format!("c{i}"), 0., Grade::Recalled))
        .collect();
    let mut p = Progress::replay(&c, &old, JST);
    let mut s = Session::new(5);
    let today = JST.day(T0 + 9. * DAY);
    let (first, _) = s.next(&c, &p, today, false).unwrap();
    p.apply(&c, &ev(&c.concepts[first].id, 9., Grade::Recalled));
    let (second, _) = s.next(&c, &p, today, false).unwrap();
    assert_ne!(c.cluster_of[first], c.cluster_of[second]);
    assert!(c.links[first].iter().all(|l| l.to != second));
}
