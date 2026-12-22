//! 手前に重なる面：概念の覗き見、記録と設定、体系が揃った瞬間、今日の終わり。
use crate::card::{Emblem, Related, em_width};
use crate::game::{Ctx, View};
use leptos::prelude::*;

#[component]
pub fn Peek(idx: usize) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let close = move |_| ctx.peek.set(None);
    let (c, color, cluster, state) = ctx.with(|g| {
        (
            g.content.concepts[idx].clone(),
            g.content.domains[g.content.domain_of[idx]].color.clone(),
            g.content.clusters[g.content.cluster_of[idx]].name.clone(),
            g.progress.states[idx],
        )
    });
    let body = match state {
        None => {
            let solve = move |_| {
                ctx.peek.set(None);
                ctx.view.set(View::Feed);
                ctx.wish(idx);
            };
            view! {
                <p class="where"><span>{cluster}</span></p>
                <h2>"まだ見つけていない概念"</h2>
                <button class="main" on:click=solve>"問題を開く"</button>
            }
            .into_any()
        }
        Some(s) => {
            let days = s.due_day - ctx.today();
            let proof = if s.proof > 0 {
                format!("最長{}日空けて思い出せた", s.proof)
            } else {
                "日を空けた想起はまだ".into()
            };
            let next = if days <= 0 {
                "復習どき".into()
            } else {
                format!("次の復習は{days}日後")
            };
            view! {
                <div class="peek-head">
                    <Emblem id=c.id.clone() stage=s.stage() />
                    <div>
                        <p class="where"><span>{cluster}</span></p>
                        <h2 style=format!("--n:{}", em_width(&c.term) + 3.)>{c.term.clone()}</h2>
                        <p class="en">{c.en.clone().filter(|e| *e != c.term)}</p>
                    </div>
                </div>
                <p class="a">{c.a.clone()}</p>
                <dl>
                    <dt>"使いどころ"</dt>
                    <dd>{c.usage.clone()}</dd>
                    <dt>"限界"</dt>
                    <dd>{c.limit.clone()}</dd>
                </dl>
                <div class="chips"><Related idx=idx /></div>
                <p class="status">{proof} "　" {next}</p>
            }
            .into_any()
        }
    };
    view! {
        <div class="veil" on:click=close></div>
        <section class="drawer" style=format!("--c:{color}") role="dialog">
            <button class="grip" aria-label="閉じる" on:click=close></button>
            {body}
        </section>
    }
}

#[component]
pub fn Panel() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let close = move |_| ctx.panel.set(false);
    let recall = move || {
        ctx.watch(|g| g.progress.delayed)
            .into_iter()
            .zip(["1〜6日", "7〜29日", "30日以上"])
            .map(|(t, label)| {
                let rate = (t.n > 0).then(|| t.ok * 100 / t.n);
                view! {
                    <div>
                        <span>{label}</span>
                        <b>{rate.map_or("—".into(), |r| format!("{r}%"))}</b>
                        <small>{format!("{}/{}回", t.ok, t.n)}</small>
                    </div>
                }
            })
            .collect_view()
    };
    let cover = move || {
        ctx.watch(|g| {
            let c = &g.content;
            (0..c.domains.len())
                .map(|d| {
                    let own = (0..c.concepts.len()).filter(|&i| c.domain_of[i] == d);
                    let (n, seen) =
                        own.fold((0, 0), |a, i| (a.0 + 1, a.1 + g.progress.seen(i) as usize));
                    (c.domains[d].clone(), seen, n)
                })
                .collect::<Vec<_>>()
        })
        .into_iter()
        .map(|(d, seen, n)| {
            view! {
                <li style=format!("--c:{};--p:{}%", d.color, seen * 100 / n.max(1))>
                    <span>{d.name}</span>
                    <small>{format!("{seen}/{n}")}</small>
                </li>
            }
        })
        .collect_view()
    };
    view! {
        <div class="veil" on:click=close></div>
        <section class="drawer" role="dialog" aria-label="記録と設定">
            <button class="grip" aria-label="閉じる" on:click=close></button>
            <h3>"空けた日数と、思い出せた割合"</h3>
            <div class="recall">{recall}</div>
            <p class="note">
                "「思い出せた」と自己評価した割合。同じ日の正解は含めません。"
            </p>
            <h3>"見つけた概念"</h3>
            <ul class="cover">{cover}</ul>
            <h3>"設定"</h3>
            <div class="tools">
                <button on:click=move |_| ctx.toggle_sound()>
                    {move || if ctx.sound.get() { "音　オン" } else { "音　オフ" }}
                </button>
                <button on:click=move |_| ctx.export()>"履歴を書き出す"</button>
                <button on:click=move |_| ctx.import()>"履歴を読み込む"</button>
            </div>
            <p class="note">"履歴はこの端末の中だけに保存されます。"</p>
        </section>
    }
}

/// 上位概念の仲間がすべて見つかったときに一度だけ出る。報酬は、違いを一望できること。
#[component]
pub fn Finale(cluster: usize) -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let (k, color, members) = ctx.with(|g| {
        let c = &g.content;
        let m: Vec<_> = c.members[cluster]
            .iter()
            .map(|&i| {
                let s = g.progress.states[i].map_or(0, |s| s.stage());
                (c.concepts[i].id.clone(), c.concepts[i].term.clone(), s)
            })
            .collect();
        let d = c.domain_of[c.members[cluster][0]];
        (c.clusters[cluster].clone(), c.domains[d].color.clone(), m)
    });
    view! {
        <section
            class="finale"
            style=format!("--c:{color}")
            role="dialog"
            on:click=move |_| ctx.close_finale()
        >
            <p class="kicker">"ひとつの体系が揃った"</p>
            <h2 style=format!("--n:{}", em_width(&k.name))>{k.name.clone()}</h2>
            <ul>
                {members
                    .into_iter()
                    .enumerate()
                    .map(|(i, (id, term, stage))| {
                        view! {
                            <li style=format!("--i:{i}")>
                                <Emblem id=id stage=stage />
                                <span>{term}</span>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
            <p class="insight">{k.insight.clone()}</p>
            <p class="hint">"タップで続ける"</p>
        </section>
    }
}

#[component]
pub fn Rest() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let tomorrow = move || {
        let t = ctx.today() + 1;
        ctx.watch(|g| {
            (0..g.content.concepts.len())
                .filter(|&i| g.progress.is_due(i, t))
                .count()
        })
    };
    view! {
        <section class="rest">
            <h2>"今日の分は、ここまで"</h2>
            <p>
                "忘れかけた頃に思い出すと、記憶は強くなります。明日の復習は"
                {tomorrow} "枚です。"
            </p>
            <button class="main" on:click=move |_| ctx.go_ahead()>"先取りして続ける"</button>
        </section>
    }
}
