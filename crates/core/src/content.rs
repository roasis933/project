//! 教材の型。`content/domains/*.json` と配信用バンドルで同じ型を使う。
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const SCHEMA: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Domain {
    pub id: String,
    pub name: String,
    pub color: String,
    /// 問題面に置く大きな図形（`emblem::tile_path` の番号）
    pub shape: u8,
}

/// 上位概念。「何を解決するための道具の集まりか」を表す。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cluster {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub domain: String,
    /// 仲間同士の違いを一望する文。体系が揃ったときに見せる。
    pub insight: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RelKind {
    /// 似ていて混同しやすい
    Similar,
    /// 対になる
    Vs,
    /// 組み合わせると効く
    Pair,
    /// 自分は相手の一部・一種
    Part,
    /// 相手が前提知識
    Pre,
    /// 自分が相手を引き起こす
    Cause,
}

impl RelKind {
    pub fn label(self, outgoing: bool) -> &'static str {
        match (self, outgoing) {
            (Self::Similar, _) => "似ている",
            (Self::Vs, _) => "対になる",
            (Self::Pair, _) => "組み合わせる",
            (Self::Part, true) => "上位の概念",
            (Self::Part, false) => "その一種",
            (Self::Pre, true) => "前提になる",
            (Self::Pre, false) => "この先にある",
            (Self::Cause, true) => "引き起こす",
            (Self::Cause, false) => "原因になる",
        }
    }
}

fn one() -> u32 {
    1
}
fn is_zero(n: &u8) -> bool {
    *n == 0
}
fn is_one(n: &u32) -> bool {
    *n == 1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Concept {
    /// 不変。表記やカテゴリが変わっても変えない。
    pub id: String,
    pub term: String,
    /// 別の言語での表記。日本語の用語なら英語、英単語なら日本語の意味。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en: Option<String>,
    /// 正解とみなす別名・略語
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alt: Vec<String>,
    pub cluster: String,
    /// 問いの意味が変わったら上げる。古い rev の回答は履歴に残るが、記憶の推定には使わない。
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub rev: u32,
    pub q: String,
    pub a: String,
    /// いつ・どう使うか
    #[serde(rename = "use")]
    pub usage: String,
    /// 欠点・適用限界
    pub limit: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rel: Vec<(RelKind, String)>,
    /// Knowledge Index 上の表記。省略時は term と同じ。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub src: Vec<String>,
    /// 統合などで消えた旧 ID。履歴をこの概念に引き継ぐ。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
    /// 出題をやめた概念。発見済みなら地図には残る。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retired: bool,
    /// 聞いたことがありそうな語。始めたばかりの数枚に使う。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub easy: bool,
    /// Knowledge Index の重要度（1〜5）。ビルド時に入れる。0は不明。
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rank: u8,
    /// 地図上の座標。ビルド時に計算する。
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bundle {
    pub schema: u32,
    pub domains: Vec<Domain>,
    pub clusters: Vec<Cluster>,
    pub concepts: Vec<Concept>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub to: usize,
    pub kind: RelKind,
    pub outgoing: bool,
}

/// 添字で引けるようにした教材。
pub struct Content {
    pub domains: Vec<Domain>,
    pub clusters: Vec<Cluster>,
    pub concepts: Vec<Concept>,
    pub links: Vec<Vec<Link>>,
    pub cluster_of: Vec<usize>,
    pub domain_of: Vec<usize>,
    pub members: Vec<Vec<usize>>,
    by_id: HashMap<String, usize>,
}

impl Content {
    pub fn new(b: Bundle) -> Result<Self, String> {
        if b.schema != SCHEMA {
            return Err(format!("未対応の教材スキーマです: {}", b.schema));
        }
        let mut by_id = HashMap::new();
        for (i, c) in b.concepts.iter().enumerate() {
            for id in std::iter::once(&c.id).chain(&c.was) {
                if by_id.insert(id.clone(), i).is_some() {
                    return Err(format!("概念IDが重複しています: {id}"));
                }
            }
        }
        let mut members = vec![vec![]; b.clusters.len()];
        let (mut cluster_of, mut domain_of) = (vec![], vec![]);
        for (i, c) in b.concepts.iter().enumerate() {
            let k = b
                .clusters
                .iter()
                .position(|k| k.id == c.cluster)
                .ok_or_else(|| format!("{}: 未定義の cluster {}", c.id, c.cluster))?;
            let d = b
                .domains
                .iter()
                .position(|d| d.id == b.clusters[k].domain)
                .ok_or_else(|| format!("{}: 未定義の domain", b.clusters[k].id))?;
            if !c.retired {
                members[k].push(i);
            }
            cluster_of.push(k);
            domain_of.push(d);
        }
        let mut links: Vec<Vec<Link>> = vec![vec![]; b.concepts.len()];
        for (i, c) in b.concepts.iter().enumerate() {
            for (kind, to) in &c.rel {
                let &j = by_id
                    .get(to)
                    .ok_or_else(|| format!("{}: 参照先がありません: {to}", c.id))?;
                if i == j {
                    return Err(format!("{}: 自分自身を参照しています", c.id));
                }
                if links[i].iter().any(|l| l.to == j) {
                    return Err(format!("{}: {to} との関係が重複しています", c.id));
                }
                links[i].push(Link {
                    to: j,
                    kind: *kind,
                    outgoing: true,
                });
                links[j].push(Link {
                    to: i,
                    kind: *kind,
                    outgoing: false,
                });
            }
        }
        Ok(Self {
            domains: b.domains,
            clusters: b.clusters,
            concepts: b.concepts,
            links,
            cluster_of,
            domain_of,
            members,
            by_id,
        })
    }

    /// 旧 ID も解決する。
    pub fn find(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }
}
