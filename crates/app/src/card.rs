//! 1枚のカード。問い → 答え → 自己評価。
use crate::game::{Card, Ctx};
use em_core::content::Link;
use em_core::emblem;
use em_core::progress::Grade;
use em_core::queue::Why;
use leptos::ev::PointerEvent;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

pub const GRADES: [(Grade, &str, &str); 3] = [
    (Grade::Unknown, "×", "知らなかった"),
    (Grade::Close, "△", "惜しかった"),
    (Grade::Recalled, "○", "思い出せた"),
];

/// 横にこれだけ動かしたら評価とみなす（px）
pub const SWIPE: f64 = 84.;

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

    let start = StoredValue::new(None::<(f64, f64, f64)>);
    let drag = RwSignal::new(0f64);
    let dragging = RwSignal::new(false);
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

    let down = move |e: PointerEvent| {
        if card.leaving.get_untracked().is_some() {
            return;
        }
        let (x, y) = (e.client_x() as f64, e.client_y() as f64);
        if !card.revealed.get_untracked() {
            pressed.set(true);
            if let Some(el) = e.current_target() {
                let r = el
                    .unchecked_into::<web_sys::Element>()
                    .get_bounding_client_rect();
                origin.set((x - r.left(), y - r.top()));
            }
        }
        start.set_value(Some((x, y, e.time_stamp())));
    };
    let moved = move |e: PointerEvent| {
        let Some((x0, y0, _)) = start.get_value() else {
            return;
        };
        if !card.revealed.get_untracked() {
            return;
        }
        let (dx, dy) = (e.client_x() as f64 - x0, e.client_y() as f64 - y0);
        if !dragging.get_untracked() {
            if dx.abs() < 12. || dx.abs() < dy.abs() * 1.2 {
                return;
            }
            dragging.set(true);
            if let Some(el) = e.current_target() {
                let _ = el
                    .unchecked_into::<web_sys::Element>()
                    .set_pointer_capture(e.pointer_id());
            }
        }
        drag.set(dx);
        ctx.drag.set(dx);
    };
    let up = move |e: PointerEvent| {
        pressed.set(false);
        let Some((x0, y0, t0)) = start.get_value() else {
            return;
        };
        start.set_value(None);
        let (dx, dy) = (e.client_x() as f64 - x0, e.client_y() as f64 - y0);
        if !card.revealed.get_untracked() {
            // SNSの癖で上に払っても次へ進める
            if dy < -40. {
                ctx.reveal(card);
            }
            return;
        }
        if dragging.get_untracked() {
            dragging.set(false);
            ctx.drag.set(0.);
            let fast = dx.abs() > 36. && dx.abs() / (e.time_stamp() - t0).max(1.) > 0.55;
            if dx.abs() > SWIPE || fast {
                let g = if dx > 0. {
                    Grade::Recalled
                } else {
                    Grade::Unknown
                };
                ctx.rate(card, g);
            }
            if card.leaving.get_untracked().is_none() {
                drag.set(0.);
            }
        }
    };
    let cancel = move |_: PointerEvent| {
        pressed.set(false);
        start.set_value(None);
        dragging.set(false);
        drag.set(0.);
        ctx.drag.set(0.);
    };

    let style = {
        let color = domain.color.clone();
        move || {
            let (x, y) = origin.get();
            format!(
                "--c:{color};--x:{x}px;--y:{y}px;--dx:{}px;z-index:{}",
                drag.get(),
                card.z
            )
        }
    };
    let hint = if card.nth == 0 {
        "専門用語を思い出す練習です。頭の中で答えて、タップ"
    } else {
        "思い浮かべて、タップ"
    };
    // 使い方は、必要になる場面で一つずつ伝える
    let tip = match card.nth {
        0 => Some("答えを見る前に、頭の中で出ていましたか？"),
        1 => Some("×と△の用語は、また出します。正直なほど近道です"),
        2 => Some("右に払うと○、左に払うと×でも答えられます"),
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
                        <h2 tabindex="-1" style=format!("--n:{}", em_width(&c.term))><span>{c.term.clone()}</span></h2>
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
                                    <label
                                        class="rate"
                                        on:pointerdown=|e| e.stop_propagation()
                                    >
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
