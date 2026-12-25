//! Knowledge Index の読み取り。表記の列挙までを行い、複合表記の分解はしない。
//! （「単体・結合・E2Eテスト」を何枚に分けるかは、教材側の `src` で表す）
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub struct Index {
    /// (分野名, 表記)
    pub sections: Vec<(String, Vec<String>)>,
    /// 表記 → 重要度（1〜5）。属性のない表記は入らない。
    pub importance: BTreeMap<String, u8>,
}

impl Index {
    pub fn entries(&self) -> impl Iterator<Item = &str> {
        self.sections.iter().flat_map(|s| &s.1).map(String::as_str)
    }
}

/// 表記のあとの属性「|粒度|難易度|重要度|目的」の書式を説明する行の見出し
const LEGEND: &str = "属性形式";

pub fn parse(text: &str) -> Index {
    let text = text.replace('\\', "");
    let mut importance = BTreeMap::new();
    let sections = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.trim().split_once('：'))
        .filter(|(name, _)| name.trim() != LEGEND)
        .map(|(name, body)| {
            let items = split(body).into_iter().map(|item| {
                let (term, rank) = strip_attributes(&item);
                if let Some(r) = rank {
                    importance.insert(term.to_string(), r);
                }
                term.to_string()
            });
            (name.trim().to_string(), items.collect())
        })
        .collect();
    Index {
        sections,
        importance,
    }
}

/// 末尾の属性を外し、重要度を取り出す。書式に合わなければ表記の一部とみなし、差分で気づけるようにする。
fn strip_attributes(item: &str) -> (&str, Option<u8>) {
    let mut parts = item.rsplitn(5, '|').map(str::trim);
    let (purpose, rank, level, grain) = (parts.next(), parts.next(), parts.next(), parts.next());
    let within = |s: Option<&str>, max: u8| {
        s.and_then(|s| s.parse::<u8>().ok())
            .filter(|n| (1..=max).contains(n))
    };
    match (parts.next(), within(rank, 5)) {
        (Some(term), Some(r))
            if matches!(purpose, Some("L" | "E" | "M"))
                && within(level, 3).is_some()
                && within(grain, 3).is_some() =>
        {
            (term, Some(r))
        }
        _ => (item, None),
    }
}

/// 括弧の外にある読点だけで区切る
fn split(body: &str) -> Vec<String> {
    let mut depth = 0;
    body.split(|c| {
        match c {
            '（' | '(' => depth += 1,
            '）' | ')' => depth -= 1,
            _ => {}
        }
        c == '、' && depth == 0
    })
    .map(|s| s.trim().trim_end_matches('。').to_string())
    .filter(|s| !s.is_empty())
    .collect()
}

/// 途中で切れた読み取りを「大量削除」と取り違えないよう、分野の消失や大幅な減少は差分にせず失敗させる。
pub fn diff(old: &Index, new: &Index) -> Result<String, String> {
    let names =
        |i: &Index| -> BTreeSet<String> { i.sections.iter().map(|s| s.0.clone()).collect() };
    let lost: Vec<_> = names(old).difference(&names(new)).cloned().collect();
    let (n_old, n_new) = (old.entries().count(), new.entries().count());
    if !lost.is_empty() || n_new * 10 < n_old * 9 {
        return Err(format!(
            "読み取りが不完全な可能性があります（{n_old}件 → {n_new}件、見当たらない分野: {lost:?}）。\n\
             意図した変更なら、内容を確認したうえで {} を直接差し替えてください",
            crate::INDEX
        ));
    }
    let (a, b): (BTreeSet<_>, BTreeSet<_>) = (old.entries().collect(), new.entries().collect());
    let mut out = String::new();
    for (name, items) in &new.sections {
        for i in items.iter().filter(|i| !a.contains(i.as_str())) {
            let _ = writeln!(out, "追加 [{name}] {i}");
        }
    }
    for (name, items) in &old.sections {
        for i in items.iter().filter(|i| !b.contains(i.as_str())) {
            let _ = writeln!(out, "消失 [{name}] {i}  … 表記変更・統合・削除のどれか確認");
        }
    }
    if out.is_empty() {
        out += "差分なし\n";
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_compound_entries_whole() {
        let i = parse(
            "# 題：無視\n\n説明文。\n\nAI：量子化（Q4\\_K、Q5\\_K）、単体・結合テスト、VRAM\n",
        );
        let e: Vec<_> = i.entries().collect();
        assert_eq!(e, ["量子化（Q4_K、Q5_K）", "単体・結合テスト", "VRAM"]);
    }

    #[test]
    fn attributes_are_not_part_of_the_term() {
        let i = parse(
            "属性形式：知識名|G|D|I|P。G=粒度

AI：量子化（Q4、Q5）|1|3|4|L、VRAM、乙|1|9|4|L
",
        );
        let e: Vec<_> = i.entries().collect();
        assert_eq!(e, ["量子化（Q4、Q5）", "VRAM", "乙|1|9|4|L"]);
        assert_eq!(i.importance.get("量子化（Q4、Q5）"), Some(&4));
        assert_eq!(i.importance.len(), 1);
    }

    #[test]
    fn truncated_read_is_not_a_deletion() {
        let old = parse("甲：a、b、c\n乙：d、e");
        assert!(diff(&old, &parse("甲：a、b、c")).is_err());
        assert!(diff(&old, &parse("甲：a\n乙：d")).is_err());
        let d = diff(&old, &parse("甲：a、b、c\n乙：d、f")).unwrap();
        assert!(d.contains("追加 [乙] f") && d.contains("消失 [乙] e"));
    }
}
