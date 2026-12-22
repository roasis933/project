# 教材の更新手順（開発エージェント向け）

概念の原本は Google Docs の [Knowledge Index](https://docs.google.com/document/d/1_llcjN71NkO2l8v9Oz2oEpzr8Ujo5ABETcoCgDgcyaw/edit)。`content/index/knowledge-index.txt` は、最後に取り込んだ時点の写し。

1. Knowledge Index の全文を一時ファイルに保存する（Google Drive コネクタ、またはテキストで書き出したもの）。
2. `cargo run -p content-tool -- diff <一時ファイル>` で差分を見る。分野の消失や1割を超える減少は、読み取り不良とみなして失敗する。
3. 追加された表記を、意味で概念に分ける。「単体・結合・E2Eテスト」は3件、「WSJF」は1件。区切り文字では決めない。既存の概念の別名なら `src` か `alt` に足すだけにする。
4. `content/domains/*.json` に追記する。既存の概念は書き直さない。
5. 写しを新しい全文で置き換え、`cargo run -p content-tool -- check` を通す。
6. 書いた本人以外（別のエージェント）に、事実の誤り、別解、答えの露出、関係の向きを見てもらう。
7. `cargo run -p content-tool -- lock` で確定し、`lock.json` も一緒にコミットする。

## 1概念の書き方

| 項目 | 内容 |
|---|---|
| `id` | 不変。表記や分類が変わっても変えない |
| `q` | 目的・課題・具体例から用語を問う。90字以内。答えの一部を見せない。答えが一つに決まるように書く |
| `a` | What と Why を110字以内で |
| `use` / `limit` | 使いどころ／欠点・適用限界。折りたたんで表示する |
| `alt` | 正解とみなす別名 |
| `rel` | `similar` 似ている、`vs` 対になる、`pair` 組み合わせる、`part` 自分は相手の一種、`pre` 相手が前提、`cause` 自分が相手を引き起こす。片側にだけ書く |
| `src` | Knowledge Index 上の表記。`term` と同じなら省略 |

体系（cluster）は「何を解決するための道具の集まりか」。`insight` には仲間の違いを一望する文を書く。揃ったときの報酬になる。

## 履歴を壊さない変え方

| 変更 | すること |
|---|---|
| 用語の表記、誤字、分類 | そのまま直して `lock` |
| 問いの意味が変わる | `rev` を1上げる。発見の記録は残り、記憶の推定は新しい問いでやり直す |
| 概念の統合 | 統合先の `was` に旧IDを書く。履歴が引き継がれる |
| 出題をやめる | `retired: true`。行は消さない |

`check` は、公開済みの問いが `rev` を上げずに変わった場合と、IDが消えた場合に失敗する。
