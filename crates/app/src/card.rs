//! 1枚のカード。問い → 答え → 自己評価。
use crate::game::{Card, Ctx};
use em_core::content::Link;
use em_core::emblem;
use em_core::progress::Grade;
use em_core::queue::Why;
use leptos::ev::{MouseEvent, PointerEvent, TouchEvent};
use leptos::prelude::*;
use std::time::Duration;
use wasm_bindgen::JsCast;

pub const GRADES: [(Grade, &str, &str); 3] = [
    (Grade::Unknown, "×", "知らなかった"),
    (Grade::Close, "△", "惜しかった"),
    (Grade::Recalled, "○", "思い出せた"),
];

/// 横にこれだけ動かしたら評価とみなす（px）
pub const SWIPE: f64 = 84.;
/// 横に払っていると決めるまでの遊び（px）
const SLOP: f64 = 8.;

/// 指1本の動き
#[derive(Clone, Copy)]
struct Swipe {
    id: i32,
    x0: f64,
    y0: f64,
    /// 横と決まった位置。ここを0として動かすので、動き出しで飛ばない。
    base: Option<f64>,
    x: f64,
    t: f64,
    /// 直近の速さ（px/ms）
    v: f64,
}

#[component]
pub fn Emblem(#[prop(into)] id: String, stage: usize) -> impl IntoView {
    let tiles = emblem::emblem(&id)
        .into_iter()
        .enumerate()
        .map(|(i, d)| {
            view! { <path d=d class:on=i < stage style=format!("--i:{i}") /> }
        })
        .collect_view();
    view! { <svg class="emblem" viewBox="-3 -3 106 106" aria-hidden="true">{tiles}</svg> }
}

/// 半角を0.68文字として数えた幅。長い用語でも1行に収まる大きさを決めるのに使う。
pub fn em_width(s: &str) -> f32 {
    s.chars()
        .map(|c| if c.is_ascii() { 0.68 } else { 1. })
        .sum()
}

/// 関連する概念。未発見なら名前を伏せ、押すと次の問題として出てくる。
#[component]
pub fn Related(idx: usize, #[prop(optional)] card: Option<Card>) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    // きょうこれから復習に出る用語は、答えを先に見せないよう、見つけていても伏せる
    let known = move |g: &crate::game::Game, i: usize| {
        g.progress.seen(i) && !g.progress.is_due(i, ctx.today())
    };
    // 見せられるものはすべて、伏せるものは1つだけ出す。「？？？」が並んでも選びようがない。
    let links = Memo::new(move |_| {
        ctx.watch(|g| {
            let (mut seen, hidden): (Vec<Link>, Vec<Link>) =
                g.content.links[idx].iter().partition(|l| known(g, l.to));
            seen.extend(hidden.iter().find(|l| !g.content.concepts[l.to].retired));
            seen
        })
    });
    let chip = move |(n, l): (usize, Link)| {
        let (term, color) = ctx.with(|g| {
            (
                g.content.concepts[l.to].term.clone(),
                g.content.domains[g.content.domain_of[l.to]].color.clone(),
            )
        });
        // 次のカードは評価より前に下へ置かれるので、発見済みかどうかは追従させる
        let seen = Memo::new(move |_| ctx.watch(|g| known(g, l.to)));
        let next = move || card.is_some_and(|c| c.wished.get() == Some(l.to));
        let click = move |_| {
            if seen.get_untracked() {
                ctx.peek.set(Some(l.to));
            } else {
                ctx.wish(l.to);
                if card.is_none() {
                    ctx.peek.set(None);
                    ctx.view.set(crate::game::View::Feed);
                }
            }
        };
        view! {
            <button
                class="chip"
                class:seen=seen
                class:next=next
                style=format!("--c:{color};--i:{n}")
                on:click=click
            >
                <small>{l.kind.label(l.outgoing)}</small>
                <b>
                    {move || {
                        if seen.get() {
                            term.clone()
                        } else if next() {
                            "次に出題します".into()
                        } else {
                            "？？？ を次に解く".into()
                        }
                    }}
                </b>
            </button>
        }
    };
    move || links.get().into_iter().enumerate().map(chip).collect_view()
}

/// 本物のスイッチを押させると、対応するiPhoneでは振動する。Leptos が知らない属性なので直接付ける。
fn haptic(el: web_sys::Element) {
    let _ = el.set_attribute("switch", "");
}

#[component]
pub fn CardView(card: Card) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (c, domain, cluster) = ctx.with(|g| {
        let k = g.content.cluster_of[card.idx];
        (
            g.content.concepts[card.idx].clone(),
            g.content.domains[g.content.domain_of[card.idx]].clone(),
            g.content.clusters[k].name.clone(),
        )
    });
    // 体系のうち何枚見つけたか。この1枚を含めて数える。
    let members = ctx.with(|g| g.content.members[g.content.cluster_of[card.idx]].clone());
    let total = members.len();
    let found = move || {
        ctx.watch(|g| {
            let seen = |&&m: &&usize| m == card.idx || g.progress.seen(m);
            members.iter().filter(seen).count()
        })
    };

    let touch = StoredValue::new(None::<Swipe>);
    let dragging = RwSignal::new(false);
    // 払った直後に届くクリックは、指の下のボタンを押したことにしない
    let swiped = StoredValue::new(false);
    let root = NodeRef::<leptos::html::Article>::new();
    let pressed = RwSignal::new(false);
    let origin = RwSignal::new((50f64, 70f64));
    let more = RwSignal::new(false);
    // 開いた説明が見える所まで、本文だけを送る（scrollIntoView はカードごと動かしてしまう）
    let scrolled = RwSignal::new(false);
    let details = NodeRef::<leptos::html::Dl>::new();
    let body = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if let (Some(el), Some(body)) = (details.get(), body.get_untracked()) {
            let bottom = el.offset_top() + el.offset_height() + 20 - body.client_height();
            let opt = web_sys::ScrollToOptions::new();
            opt.set_top(bottom.min(el.offset_top() - 110).max(0) as f64);
            opt.set_behavior(web_sys::ScrollBehavior::Smooth);
            body.scroll_to_with_scroll_to_options(&opt);
        }
    });
    let under = move || {
        let top = ctx
            .cards
            .with(|c| c.iter().find(|c| c.leaving.get().is_none()).map(|c| c.seq));
        top != Some(card.seq)
    };

    // 1フレームごとに動かすのは、この1要素の transform だけにする
    let place = move |transition: &str, transform: &str| {
        if let Some(el) = root.get_untracked() {
            let style = el.unchecked_ref::<web_sys::HtmlElement>().style();
            let _ = style.set_property("transition", transition);
            let _ = style.set_property("transform", transform);
        }
    };
    let settle = move || {
        place("", "");
        dragging.set(false);
        ctx.drag.set(0.);
        set_timeout(move || swiped.set_value(false), Duration::from_millis(60));
    };

    let down = move |e: PointerEvent| {
        if card.leaving.get_untracked().is_some() || touch.get_value().is_some() {
            return;
        }
        let (x, y) = (e.client_x() as f64, e.client_y() as f64);
        swiped.set_value(false);
        if !card.revealed.get_untracked() {
            pressed.set(true);
            if let Some(el) = root.get_untracked() {
                let r = el.get_bounding_client_rect();
                origin.set((x - r.left(), y - r.top()));
            }
        }
        touch.set_value(Some(Swipe {
            id: e.pointer_id(),
            x0: x,
            y0: y,
            base: None,
            x,
            t: e.time_stamp(),
            v: 0.,
        }));
    };
    let moved = move |e: PointerEvent| {
        let Some(mut s) = touch.get_value().filter(|s| s.id == e.pointer_id()) else {
            return;
        };
        if !card.revealed.get_untracked() || card.leaving.get_untracked().is_some() {
            return;
        }
        let (x, t) = (e.client_x() as f64, e.time_stamp());
        if t > s.t {
            // 新しい動きほど重く見る。途中で止めれば0へ、払えばその速さへ寄る。
            let k = 1. - (-(t - s.t) / 30.).exp();
            s.v += ((x - s.x) / (t - s.t) - s.v) * k;
            (s.x, s.t) = (x, t);
        }
        if s.base.is_none() {
            let (dx, dy) = (x - s.x0, e.client_y() as f64 - s.y0);
            if dx.abs() >= SLOP && dx.abs() > dy.abs() {
                s.base = Some(s.x0 + SLOP * dx.signum());
                swiped.set_value(true);
                dragging.set(true);
                if let Some(el) = root.get_untracked() {
                    let _ = el.set_pointer_capture(e.pointer_id());
                }
            }
        }
        touch.set_value(Some(s));
        if let Some(base) = s.base {
            let dx = x - base;
            place(
                "none",
                &format!("translateX({dx}px) rotate({}deg)", dx * 0.012),
            );
            ctx.drag.set(dx);
        }
    };
    // 横に払っている間は、本文の縦スクロールを始めさせない
    let hold = move |e: TouchEvent| {
        if dragging.get_untracked() && e.cancelable() {
            e.prevent_default();
        }
    };
    let up = move |e: PointerEvent| {
        let Some(s) = touch.get_value().filter(|s| s.id == e.pointer_id()) else {
            return;
        };
        touch.set_value(None);
        pressed.set(false);
        let x = e.client_x() as f64;
        if !card.revealed.get_untracked() {
            // 問いの面では、上や横に払っても答えを見られる
            if e.client_y() as f64 - s.y0 < -40. || (x - s.x0).abs() > 40. {
                ctx.reveal(card);
            }
            return;
        }
        let Some(base) = s.base else { return };
        let dx = x - base;
        // 止めてから離したら、その前の速さは数えない
        let v = if e.time_stamp() - s.t > 80. { 0. } else { s.v };
        // 離したあとも少し滑ると考えて、行き先で決める。引き戻していれば取りやめ。
        let to = dx + v * 130.;
        if to.abs() > SWIPE && to * dx > 0. {
            let width = root
                .get_untracked()
                .map_or(400., |el| el.client_width() as f64);
            let ms = ((width * 1.25 - dx.abs()) / v.abs().max(1.4)).clamp(170., 300.);
            let side = dx.signum();
            place(
                &format!("transform {ms:.0}ms cubic-bezier(0.25, 0.5, 0.6, 1)"),
                &format!("translateX({}%) rotate({}deg)", side * 125., side * 9.),
            );
            let g = if dx > 0. {
                Grade::Recalled
            } else {
                Grade::Unknown
            };
            ctx.rate_swiped(card, g);
            dragging.set(false);
            ctx.drag.set(0.);
        } else {
            settle();
        }
    };
    let cancel = move |e: PointerEvent| {
        if touch.get_value().is_some_and(|s| s.id == e.pointer_id()) {
            touch.set_value(None);
            pressed.set(false);
            settle();
        }
    };
    let click = move |e: MouseEvent| {
        if swiped.get_value() {
            e.prevent_default();
            e.stop_propagation();
        }
    };
    // 本文が収まっているなら縦に送る必要がない。斜めに払っても横の動きとして受け取る。
    let fits = RwSignal::new(false);
    Effect::new(move |_| {
        more.track();
        if card.revealed.get() {
            request_animation_frame(move || {
                if let Some(b) = body.get_untracked() {
                    fits.set(b.scroll_height() <= b.client_height() + 1);
                }
            });
        }
    });

    let style = {
        let color = domain.color.clone();
        move || {
            let (x, y) = origin.get();
            format!("--c:{color};--x:{x}px;--y:{y}px;z-index:{}", card.z)
        }
    };
    let hint = if card.nth == 0 {
        "用語を思い出す練習です。頭の中で答えてからタップ"
    } else {
        "答えを思い浮かべてタップ"
    };
    // 使い方は、必要になる場面で一つずつ伝える
    let tip = match card.nth {
        0 => Some("答えを見る前に思い出せていましたか？"),
        1 => Some("×と△の用語はまた出ます。正直に選ぶのが近道です"),
        2 => Some("カードを右に払うと○、左に払うと×になります"),
        _ => None,
    };
    let status = match card.why {
        Why::Relearn => "もう一度".to_string(),
        _ if !card.fresh && card.gap > 0 => format!("{}日ぶり", card.gap),
        _ => String::new(),
    };
    let q_len = c.q.chars().filter(|c| *c != '\u{200b}').count();
    let is_long = q_len >= 64;
    let q_class = match q_len {
        ..48 => "q",
        48..64 => "q mid",
        _ => "q long",
    };
    let alt = (!c.alt.is_empty()).then(|| format!("別名　{}", c.alt.join("、")));
    let hidden = move || (!card.revealed.get()).to_string();

    view! {
            <article
                class="card"
                node_ref=root
                class:fits=fits
                class:tipped=tip.is_some()
                inert=under
                class:revealed=card.revealed
                class:pressed=pressed
                class:dragging=dragging
                class:out-l=move || card.leaving.get() == Some(Grade::Unknown)
                class:out-u=move || card.leaving.get() == Some(Grade::Close)
                class:out-r=move || card.leaving.get() == Some(Grade::Recalled)
                style=style
                on:pointerdown=down
                on:pointermove=moved
                on:pointerup=up
                on:pointercancel=cancel
                on:touchmove=hold
                on:click:capture=click
            >
                <svg class="shape" viewBox="0 0 50 50" aria-hidden="true">
                    <path d=emblem::tile_path(domain.shape, 0, 0., 0.) />
                </svg>
                <header>
                    <span>{domain.name.clone()}</span>
                    <em>{status}</em>
                </header>
                <h1 class=q_class>{c.q.clone()}</h1>
                <Show when=move || !card.revealed.get()>
                    <p class="hint">{hint}<kbd>"Space"</kbd></p>
                    <input
                        class="hit"
                        type="checkbox"
                        use:haptic
                        role="button"
                        aria-label="答えを見る"
                        on:change=move |_| ctx.reveal(card)
                    />
                </Show>

                <section class="sheet" aria-hidden=hidden>
                    <p class="asked" class:long=is_long>{c.q.clone()}</p>
                    <div class="mark">
                        <Emblem id=c.id.clone() stage=card.stage />
                    </div>
                    <div
     class="body"
     class:scrolled=scrolled
     node_ref=body
     on:scroll=move |_| {
     if let Some(b) = body.get_untracked() { scrolled.set(b.scroll_top() > 4) }
     }
    >
                        <h2 tabindex="-1" style=format!("--n:{}", em_width(&c.term))><span>{c.term.replace('・', "・\u{200b}")}</span></h2>
                        <p class="en">
                            {c.en.clone().filter(|e| *e != c.term)}
                        </p>
                        <p class="a">{c.a.clone()}</p>
                        <div class="where">
                            <span>{cluster}</span>
                            <small>{found} "/" {total}</small>
                        </div>
                        <div class="chips">
                            <Related idx=card.idx card=card />
                        </div>
                        <button
                            class="more"
                            aria-expanded=move || more.get().to_string()
                            on:click=move |_| more.update(|m| *m = !*m)
                        >
                            "使いどころと限界"
                        </button>
                        <Show when=move || more.get()>
                            <dl node_ref=details>
                                <dt>"使いどころ"</dt>
                                <dd>{c.usage.clone()}</dd>
                                <dt>"限界"</dt>
                                <dd>{c.limit.clone()}</dd>
                                {alt.clone().map(|a| view! { <dd class="alt">{a}</dd> })}
                            </dl>
                        </Show>
                    </div>
                    <div class="rates" role="group" aria-label="解説を見る前に思い出せたか">
                        {tip.map(|t| view! { <p class="tip">{t}</p> })}
                        {GRADES
                            .into_iter()
                            .map(|(g, mark, label)| {
                                view! {
                                    <label class="rate">
                                        <b>{mark}</b>
                                        <span>{label}</span>
                                        <kbd>{g as u8 + 1}</kbd>
                                        <input
                                            type="checkbox"
                                            use:haptic
                                            role="button"
                                            aria-label=label
                                            on:change=move |_| ctx.rate(card, g)
                                        />
                                    </label>
                                }
                            })
                            .collect_view()}
                    </div>
                </section>
            </article>
        }
}
