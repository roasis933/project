mod card;
mod game;
mod js;
mod map;
mod sheets;

use card::{CardView, Emblem, GRADES, SWIPE};
use em_core::content::{Bundle, Content};
use em_core::progress::Event;
use game::{Ctx, View};
use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

async fn fetch_content() -> Result<Content, String> {
    let fail = |e: JsValue| format!("{e:?}");
    let res: web_sys::Response = JsFuture::from(window().fetch_with_str("content.v1.json"))
        .await
        .map_err(fail)?
        .unchecked_into();
    if !res.ok() {
        return Err(format!("HTTP {}", res.status()));
    }
    let text = JsFuture::from(res.text().map_err(fail)?)
        .await
        .map_err(fail)?;
    let b: Bundle =
        serde_json::from_str(&text.as_string().unwrap_or_default()).map_err(|e| e.to_string())?;
    Content::new(b)
}

fn main() {
    #[cfg(debug_assertions)]
    console_error_panic_hook::set_once();
    // Leptos の実行器は mount 時に立ち上がるので、それより前の読み込みは直接まわす
    wasm_bindgen_futures::spawn_local(async {
        let content = fetch_content().await;
        let log = js::load().await;
        js::ready();
        match content {
            Err(e) => mount_to_body(move || {
                view! {
                    <section class="rest">
                        <h2>"教材を読み込めませんでした"</h2>
                        <p>{e.clone()}</p>
                        <button class="main" on:click=|_| { let _ = window().location().reload(); }>
                            "もう一度"
                        </button>
                    </section>
                }
            }),
            Ok(content) => {
                let events = log.ok().and_then(|v| v.as_string()).and_then(|s| {
                    // 1件壊れていても残りは読む
                    let rows: Vec<serde_json::Value> = serde_json::from_str(&s).ok()?;
                    Some(
                        rows.into_iter()
                            .filter_map(|r| serde_json::from_value::<Event>(r).ok())
                            .collect::<Vec<_>>(),
                    )
                });
                let lost = events.is_none();
                mount_to_body(move || {
                    let ctx = Ctx::new(content, events.unwrap_or_default());
                    if lost {
                        ctx.error
                            .set(Some("この環境では履歴を保存できません".into()));
                    }
                    view! { <App ctx /> }
                });
            }
        }
    });
}

#[component]
fn App(ctx: Ctx) -> impl IntoView {
    provide_context(ctx);

    let keys = window_event_listener(leptos::ev::keydown, move |e: KeyboardEvent| {
        if e.meta_key() || e.ctrl_key() || e.alt_key() || e.repeat() {
            return;
        }
        let key = e.key();
        if key == "Escape" {
            ctx.peek.set(None);
            ctx.panel.set(false);
            return;
        }
        if ctx.peek.get_untracked().is_some() || ctx.panel.get_untracked() {
            return;
        }
        // ボタンにフォーカスがあるときの決定キーはボタンに譲る
        let active = document().active_element();
        let on = |tag| active.as_ref().is_some_and(|a| a.tag_name() == tag);
        if key == "Enter" && on("INPUT") {
            // 評価などの部品はチェックボックスなので、Enter を自分で押下に変える
            if let Some(el) = active.and_then(|a| a.dyn_into::<web_sys::HtmlElement>().ok()) {
                e.prevent_default();
                el.click();
            }
            return;
        }
        let on_button = on("BUTTON") || on("INPUT");
        let enter = matches!(key.as_str(), " " | "Enter") && !on_button;
        if ctx.finale.get_untracked().is_some() {
            if enter {
                e.prevent_default();
                ctx.close_finale();
            }
            return;
        }
        match key.as_str() {
            "m" => toggle_map(ctx),
            "z" => ctx.undo(),
            _ => {
                if ctx.view.get_untracked() != View::Feed {
                    return;
                }
                let Some(card) = ctx.current() else { return };
                if enter {
                    e.prevent_default();
                    ctx.reveal(card);
                }
                let grade = match key.as_str() {
                    "1" | "ArrowLeft" => 0,
                    "2" | "ArrowDown" => 1,
                    "3" | "ArrowRight" => 2,
                    _ => return,
                };
                ctx.rate(card, GRADES[grade].0);
            }
        }
    });
    on_cleanup(move || keys.remove());

    // 手前に面が出ている間、後ろは触れず、読み上げもされない
    let modal = Memo::new(move |_| {
        ctx.panel.get() || ctx.peek.get().is_some() || ctx.finale.get().is_some()
    });
    Effect::new(move |was: Option<bool>| {
        let on = modal.get();
        if on && ctx.finale.get_untracked().is_none() {
            js::focus(".drawer .grip");
        } else if !on && was == Some(true) && ctx.view.get_untracked() == View::Map
            || !on && was == Some(true) && ctx.current().is_none()
        {
            js::refocus();
        }
        on
    });
    let on_feed = move || ctx.view.get() == View::Feed;
    let flight = move || {
        ctx.flight.get().map(|f| {
            let (id, color) = ctx.with(|g| {
                let c = &g.content;
                (
                    c.concepts[f.idx].id.clone(),
                    c.domains[c.domain_of[f.idx]].color.clone(),
                )
            });
            view! {
                <div class="flight" class:up=f.stage_up style=format!("--c:{color};--s:{}", f.stage)>
                    <div>
                        <Emblem id=id stage=f.stage />
                    </div>
                </div>
            }
        })
    };
    // 横に引いている間、離すとどの評価になるかを、空いた側に出す
    let pulled = Memo::new(move |_| {
        let d = ctx.drag.get();
        (d.abs() > 20.).then_some((d > 0., d.abs() > SWIPE))
    });
    let verdict = move || {
        pulled.get().map(|(right, armed)| {
            let (_, mark, label) = GRADES[if right { 2 } else { 0 }];
            let side = if right {
                "verdict right"
            } else {
                "verdict left"
            };
            view! {
                <p class=side class:armed=armed>
                    <b>{mark}</b>
                    {label}
                </p>
            }
        })
    };
    view! {
        <main class:mapping=move || !on_feed()>
            <div class="feed" inert=move || !on_feed() || modal.get()>
                <For each=move || ctx.cards.get() key=|c| c.seq let:card>
                    <CardView card />
                </For>
                <Show when=move || ctx.rest.get()>
                    <sheets::Rest />
                </Show>
            </div>
            <Show when=move || !on_feed()>
                <div class="layer" inert=modal>
                    <map::MapView />
                </div>
            </Show>
            <nav inert=modal>
                <button
                    aria-label="直前の評価を取り消す"
                    disabled=move || ctx.watch(|g| g.events.is_empty())
                    on:click=move |_| ctx.undo()
                >
                    <svg viewBox="0 0 24 24"><path d="M9 6 4 11l5 5M4 11h10a5 5 0 0 1 0 10h-2" /></svg>
                </button>
                <button
                    class="tray"
                    aria-label=move || if on_feed() { "地図を開く" } else { "問題に戻る" }
                    on:click=move |_| toggle_map(ctx)
                >
                    <Show
                        when=on_feed
                        fallback=|| view! { <span>"問題に戻る"</span> }
                    >
                        <svg viewBox="0 0 24 24">
                            <path d="M6 7 17 5M6 7l5 11M17 5l-6 13" />
                            <path class="dot" d="M6 7h.01M17 5h.01M11 18h.01" />
                        </svg>
                        {move || {
                            let n = ctx.watch(|g| g.progress.seen_count());
                            view! { <span>"地図"</span><b class="bump">{n}</b> }
                        }}
                    </Show>
                </button>
                <button aria-label="記録と設定" on:click=move |_| ctx.panel.set(true)>
                    <svg viewBox="0 0 24 24"><path d="M5 20v-7M12 20V5M19 20v-11" /></svg>
                </button>
            </nav>
            {flight}
            {verdict}
            {move || ctx.banner.get().map(|b| view! { <p class="banner" role="status">{b.1}</p> })}
            {move || ctx.finale.get().map(|f| view! { <sheets::Finale of=f /> })}
            {move || ctx.peek.get().map(|i| view! { <sheets::Peek idx=i /> })}
            <Show when=move || ctx.panel.get()>
                <sheets::Panel />
            </Show>
            {move || {
                ctx.error
                    .get()
                    .map(|e| {
                        view! {
                            <button class="error" on:click=move |_| ctx.error.set(None)>{e}</button>
                        }
                    })
            }}
        </main>
    }
}

fn toggle_map(ctx: Ctx) {
    ctx.sfx("press", 0);
    ctx.view.update(|v| {
        *v = if *v == View::Feed {
            View::Map
        } else {
            View::Feed
        }
    });
}
