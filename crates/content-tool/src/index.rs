//! Knowledge Index の読み取り。表記の列挙までを行い、複合表記の分解はしない。
//! （「単体・結合・E2Eテスト」を何枚に分けるかは、教材側の `src` で表す）
use std::collections::BTreeSet;
use std::fmt::Write;

pub struct Index {
    /// (分野名, 表記)
    pub sections: Vec<(String, Vec<String>)>,
}

impl Index {
    pub fn entries(&self) -> impl Iterator<Item = &str> {
        self.sections.iter().flat_map(|s| &s.1).map(String::as_str)
    }
}

pub fn parse(text: &str) -> Index {
    let text = text.replace('\\', "");
    let sections = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.trim().split_once('：'))
        .map(|(name, body)| (name.trim().to_string(), split(body)))
        .collect();
    Index { sections }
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
    fn truncated_read_is_not_a_deletion() {
        let old = parse("甲：a、b、c\n乙：d、e");
        assert!(diff(&old, &parse("甲：a、b、c")).is_err());
        assert!(diff(&old, &parse("甲：a\n乙：d")).is_err());
        let d = diff(&old, &parse("甲：a、b、c\n乙：d、f")).unwrap();
        assert!(d.contains("追加 [乙] f") && d.contains("消失 [乙] e"));
    }
}
