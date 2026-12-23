<img src="web/icon.svg" width="64" height="64" alt="">

# ENGINEER MASTERY

専門知識をSNS感覚で学ぶ。目的や課題を見て専門用語を思い浮かべ、答えを開き、思い出せたかを自分で評価する検索練習アプリ。Rust + WebAssembly の静的Webアプリで、サーバーも実行時のLLMも使わない。

## 動かす

必要なもの: [rustup](https://rustup.rs/)、[Trunk](https://trunkrs.dev/) 0.22、Node.js 24（E2Eと確認用サーバー）

```sh
trunk serve                          # 開発。http://localhost:8080
trunk build --release                # 公開用。dist/ に出る
node e2e/serve.js 4173 0.0.0.0       # dist/ を同じLANのスマホから開けるように配る
```

## 検査

```sh
cargo test --workspace --exclude engineer-mastery   # 学習コアと教材ツール
cargo run -p content-tool -- check                  # 教材
cd e2e && npm ci && npx playwright install webkit chromium && npx playwright test   # dist/ を実際に操作
```

## 構成

| 場所 | 役割 |
|---|---|
| `content/` | 教材（Git管理の原本）と、取り込み済みの Knowledge Index の写し |
| `crates/core` | 学習コア。教材の型、FSRS-6、履歴の再生、出題。ブラウザに依存しない |
| `crates/content-tool` | 教材の検証、索引との差分、配信用バンドルの生成 |
| `crates/app` | Leptos の画面 |
| `web/` | CSS、ブラウザAPIとの境界（`platform.js`）、PWA |

- 教材を追加・更新する手順: [docs/content.md](docs/content.md)
- 設計判断とその理由: [docs/decisions.md](docs/decisions.md)
