//! 知識の地図。見つけた概念の周りだけ土地に色がつき、思い出せた実績のぶん紋が塗られる。
use crate::game::{Ctx, now};
use crate::js;
use em_core::emblem;
use leptos::html::Canvas;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, Path2d, PointerEvent, WheelEvent};

const INK: &str = "#17171C";
const LAND: f64 = 56.;
const SIZE: f64 = 38.;

#[derive(Clone, Copy)]
struct Cam {
    x: f64,
    y: f64,
    k: f64,
}

struct MapState {
    cam: Cam,
    touches: Vec<(i32, f64, f64)>,
    travelled: f64,
    born: Vec<usize>,
    opened: f64,
    queued: bool,
    tiles: Vec<[Path2d; 4]>,
    bounds: (f64, f64),
}

fn ease_out_back(t: f64) -> f64 {
    let u = t - 1.;
    1. + 2.2 * u * u * u + 1.2 * u * u
}

fn context(el: &HtmlCanvasElement) -> Option<CanvasRenderingContext2d> {
    el.get_context("2d").ok()??.dyn_into().ok()
}

fn draw(ctx: Ctx, el: &HtmlCanvasElement, s: &MapState) -> Option<()> {
    let g2 = context(el)?;
    let dpr = window().device_pixel_ratio();
    let (w, h) = (el.client_width() as f64, el.client_height() as f64);
    if el.width() != (w * dpr) as u32 || el.height() != (h * dpr) as u32 {
        el.set_width((w * dpr) as u32);
        el.set_height((h * dpr) as u32);
    }
    let Cam { x, y, k } = s.cam;
    let set = |k: f64, x: f64, y: f64| {
        let _ = g2.set_transform(k * dpr, 0., 0., k * dpr, x * dpr, y * dpr);
    };
    set(1., 0., 0.);
    g2.set_fill_style_str("#fff");
    g2.fill_rect(0., 0., w, h);
    set(k, x, y);
    let today = ctx.today();
    let age = now() - s.opened;
    let still = js::reduced();
    ctx.with(|g| {
        let (c, p) = (&g.content, &g.progress);
        // 新しく見つけた土地は、地図を開いたときに広がる
        let grow = |i: usize| match s.born.iter().position(|&b| b == i) {
            Some(n) if !still => {
                let t = (age - 260. - 90. * n.min(12) as f64) / 420.;
                ease_out_back(t.clamp(0., 1.)).max(0.)
            }
            _ => 1.,
        };
        let at = |i: usize| (c.concepts[i].x as f64, c.concepts[i].y as f64);
        let disc = |i: usize, r: f64| {
            let (x, y) = at(i);
            g2.begin_path();
            let _ = g2.arc(x, y, r, 0., std::f64::consts::TAU);
            g2.fill();
        };
        let all = 0..c.concepts.len();
        g2.set_fill_style_str("#ECEDF0");
        all.clone().for_each(|i| disc(i, LAND));
        for i in all.clone().filter(|&i| p.seen(i)) {
            g2.set_fill_style_str(&c.domains[c.domain_of[i]].color);
            disc(i, LAND * grow(i));
        }
        g2.set_stroke_style_str(INK);
        g2.set_line_width(2.5);
        for i in all.clone().filter(|&i| p.seen(i)) {
            for l in c.links[i].iter().filter(|l| l.outgoing && p.seen(l.to)) {
                let ((ax, ay), (bx, by)) = (at(i), at(l.to));
                let t = grow(i).min(grow(l.to)).clamp(0., 1.);
                let far = c.domain_of[i] != c.domain_of[l.to];
                g2.set_global_alpha(if far { 0.13 } else { 0.8 });
                g2.begin_path();
                g2.move_to(ax, ay);
                g2.line_to(ax + (bx - ax) * t, ay + (by - ay) * t);
                g2.stroke();
            }
        }
        g2.set_global_alpha(1.);
        for i in all.clone() {
            let (cx, cy) = at(i);
            let Some(state) = p.states[i] else {
                set(k, x, y);
                g2.set_fill_style_str("#B9BCC6");
                disc(i, 5.);
                continue;
            };
            // 線を紋の下で切る
            set(k, x, y);
            g2.set_fill_style_str(&c.domains[c.domain_of[i]].color);
            disc(i, SIZE * 0.76 * grow(i));
            let z = SIZE / 100. * grow(i);
            set(k * z, x + k * cx, y + k * cy);
            let _ = g2.translate(-50., -50.);
            g2.set_fill_style_str(INK);
            // 復習の時期が来ると薄くなる
            g2.set_global_alpha(if state.due_day <= today { 0.42 } else { 1. });
            g2.set_line_width(5.);
            for (n, path) in s.tiles[i].iter().enumerate() {
                if n < state.stage() {
                    g2.fill_with_path_2d(path);
                } else {
                    g2.stroke_with_path(path);
                }
            }
            g2.set_global_alpha(1.);
        }
        set(1., 0., 0.);
        g2.set_text_align("center");
        g2.set_line_join("round");
        g2.set_line_width(4.);
        let label = |text: &str, wx: f64, wy: f64, color: &str| {
            let (px, py) = (x + k * wx, y + k * wy);
            if px > -120. && px < w + 120. && py > -20. && py < h + 20. {
                g2.set_stroke_style_str("#fff");
                let _ = g2.stroke_text(text, px, py);
                g2.set_fill_style_str(color);
                let _ = g2.fill_text(text, px, py);
            }
        };
        let font = "\"Hiragino Sans\",\"Noto Sans JP\",\"Yu Gothic UI\",sans-serif";
        if k > 0.85 {
            g2.set_font(&format!("600 11px {font}"));
            for i in all.clone().filter(|&i| p.seen(i)) {
                let (cx, cy) = at(i);
                label(&c.concepts[i].term, cx, cy + 36. + 6. / k, INK);
            }
        }
        // 分野名は島の上端に置く。まだ何も見つけていない島は薄く。
        g2.set_font(&format!("800 {}px {font}", if k > 0.85 { 17 } else { 13 }));
        for (d, dom) in c.domains.iter().enumerate() {
            let own = all.clone().filter(|&i| c.domain_of[i] == d);
            let (mut n, mut sx, mut top, mut any) = (0., 0., f64::MAX, false);
            for i in own {
                let (cx, cy) = at(i);
                n += 1.;
                sx += cx;
                top = top.min(cy);
                any |= p.seen(i);
            }
            if n > 0. {
                let tint = if any { INK } else { "#9A9DA8" };
                label(&dom.name, sx / n, top - LAND - 8. / k, tint);
            }
        }
    });
    Some(())
}

fn clamp(s: &mut MapState, el: &HtmlCanvasElement) {
    let (w, h) = (el.client_width() as f64, el.client_height() as f64);
    let (bw, bh) = s.bounds;
    s.cam.k = s.cam.k.clamp((w / bw).min(h / bh) * 0.8, 2.4);
    let k = s.cam.k;
    let keep = |v: f64, size: f64, view: f64| {
        let m = view * 0.5;
        v.clamp(m - size * k, m)
    };
    s.cam.x = keep(s.cam.x, bw, w);
    s.cam.y = keep(s.cam.y, bh, h);
}

#[component]
pub fn MapView() -> impl IntoView {
    let ctx = expect_context::<Ctx>();
    let canvas = NodeRef::<Canvas>::new();
    let (tiles, bounds) = ctx.with(|g| {
        let tiles = g.content.concepts.iter().map(|c| {
            emblem::emblem(&c.id).map(|d| Path2d::new_with_path_string(&d).expect("path"))
        });
        let max = |f: fn(&em_core::content::Concept) -> f32| {
            g.content.concepts.iter().map(f).fold(0., f32::max) as f64
        };
        (tiles.collect(), (max(|c| c.x), max(|c| c.y)))
    });
    let born = ctx.unseen_on_map.get_value();
    ctx.unseen_on_map.set_value(vec![]);
    let state = StoredValue::new_local(MapState {
        cam: Cam {
            x: 0.,
            y: 0.,
            k: 0.,
        },
        touches: vec![],
        travelled: 0.,
        born,
        opened: now(),
        queued: false,
        tiles,
        bounds,
    });

    fn paint(ctx: Ctx, canvas: NodeRef<Canvas>, state: StoredValue<MapState, LocalStorage>) {
        let fresh = state.try_update_value(|s| !std::mem::replace(&mut s.queued, true));
        if fresh != Some(true) {
            return;
        }
        request_animation_frame(move || {
            let Some(el) = canvas.try_get_untracked().flatten() else {
                return;
            };
            let again = state.try_update_value(|s| {
                s.queued = false;
                clamp(s, &el);
                draw(ctx, &el, s);
                now() - s.opened < 900. + 90. * s.born.len().min(12) as f64
            });
            if again == Some(true) {
                paint(ctx, canvas, state);
            }
        });
    }
    let redraw = move || paint(ctx, canvas, state);

    Effect::new(move |_| {
        ctx.tick.track();
        let Some(el) = canvas.get() else { return };
        state.update_value(|s| {
            if s.cam.k == 0. {
                // 最近の発見、なければ見つけた概念の中心から始める
                let (w, h) = (el.client_width() as f64, el.client_height() as f64);
                let focus = ctx.with(|g| {
                    let seen = (0..g.content.concepts.len()).filter(|&i| g.progress.seen(i));
                    let pts = if s.born.is_empty() {
                        seen.collect()
                    } else {
                        s.born.clone()
                    };
                    let n = pts.len() as f64;
                    let sum = pts.iter().fold((0., 0.), |a, &i| {
                        let c = &g.content.concepts[i];
                        (a.0 + c.x as f64, a.1 + c.y as f64)
                    });
                    if n > 0. {
                        // 島と島の間の海に出ないよう、中心にいちばん近い概念に合わせる
                        let (mx, my) = (sum.0 / n, sum.1 / n);
                        let at = |i: usize| {
                            let c = &g.content.concepts[i];
                            (c.x as f64, c.y as f64)
                        };
                        let far = |i: usize| (at(i).0 - mx).hypot(at(i).1 - my);
                        pts.iter()
                            .min_by(|&&a, &&b| far(a).total_cmp(&far(b)))
                            .map_or((mx, my), |&i| at(i))
                    } else {
                        (s.bounds.0 / 2., s.bounds.1 / 3.)
                    }
                });
                let k = (w / (s.bounds.0 + 140.)).clamp(0.6, 0.9);
                s.cam = Cam {
                    x: w / 2. - focus.0 * k,
                    y: h / 2. - focus.1 * k,
                    k,
                };
            }
        });
        redraw();
    });
    let resize = window_event_listener(leptos::ev::resize, move |_| redraw());
    on_cleanup(move || resize.remove());

    let zoom = move |x: f64, y: f64, f: f64| {
        state.update_value(|s| {
            let Some(el) = canvas.get_untracked() else {
                return;
            };
            let old = s.cam;
            s.cam.k *= f;
            clamp(s, &el);
            let r = s.cam.k / old.k;
            s.cam.x = x - (x - old.x) * r;
            s.cam.y = y - (y - old.y) * r;
        });
        redraw();
    };
    let down = move |e: PointerEvent| {
        if let Some(el) = canvas.get_untracked() {
            let _ = el.set_pointer_capture(e.pointer_id());
        }
        state.update_value(|s| {
            if s.touches.is_empty() {
                s.travelled = 0.;
            } else {
                s.travelled = 99.;
            }
            s.touches
                .push((e.pointer_id(), e.offset_x() as f64, e.offset_y() as f64));
        });
    };
    let moved = move |e: PointerEvent| {
        let (x, y) = (e.offset_x() as f64, e.offset_y() as f64);
        let pinch = state
            .try_update_value(|s| {
                let i = s.touches.iter().position(|t| t.0 == e.pointer_id())?;
                let (_, ox, oy) = s.touches[i];
                s.touches[i] = (e.pointer_id(), x, y);
                if let [_, _] = s.touches[..] {
                    let (_, qx, qy) = s.touches[1 - i];
                    let far = |ax: f64, ay: f64| (ax - qx).hypot(ay - qy).max(1.);
                    s.cam.x += (x - ox) / 2.;
                    s.cam.y += (y - oy) / 2.;
                    return Some(((x + qx) / 2., (y + qy) / 2., far(x, y) / far(ox, oy)));
                }
                s.travelled += (x - ox).abs() + (y - oy).abs();
                s.cam.x += x - ox;
                s.cam.y += y - oy;
                None
            })
            .flatten();
        match pinch {
            Some((cx, cy, f)) => zoom(cx, cy, f),
            None => redraw(),
        }
    };
    let up = move |e: PointerEvent| {
        let tap = state
            .try_update_value(|s| {
                s.touches.retain(|t| t.0 != e.pointer_id());
                (s.travelled < 8.).then_some(s.cam)
            })
            .flatten();
        if let Some(cam) = tap {
            let wx = (e.offset_x() as f64 - cam.x) / cam.k;
            let wy = (e.offset_y() as f64 - cam.y) / cam.k;
            let hit = ctx.with(|g| {
                g.content
                    .concepts
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (i, (c.x as f64 - wx).hypot(c.y as f64 - wy)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .filter(|h| h.1 < (26. / cam.k).max(38.))
            });
            if let Some((i, _)) = hit {
                ctx.sfx("press", 0);
                ctx.peek.set(Some(i));
            }
        }
    };
    let cancel = move |e: PointerEvent| {
        state.update_value(|s| s.touches.retain(|t| t.0 != e.pointer_id()));
    };
    let wheel = move |e: WheelEvent| {
        e.prevent_default();
        zoom(
            e.offset_x() as f64,
            e.offset_y() as f64,
            (-e.delta_y() * 0.0016).exp(),
        );
    };

    let score = move || {
        ctx.watch(|g| {
            [
                (g.progress.seen_count(), "発見"),
                (g.progress.link_count(&g.content), "つながり"),
                (g.progress.kept_count(), "7日後も想起"),
            ]
        })
        .map(|(n, label)| view! { <div><b>{n}</b><span>{label}</span></div> })
        .into_iter()
        .collect_view()
    };
    view! {
        <section class="map" aria-label="知識の地図">
            <canvas
                node_ref=canvas
                on:pointerdown=down
                on:pointermove=moved
                on:pointerup=up
                on:pointercancel=cancel
                on:wheel=wheel
            ></canvas>
            <div class="score">{score}</div>
        </section>
    }
}
