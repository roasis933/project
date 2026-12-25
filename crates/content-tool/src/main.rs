//! 教材の検証とビルド。意味の判断（概念の分解、問題文、解説）はAIと人が行い、
//! 機械的に決まること（重複、参照、答えの露出、索引との差分、改訂の見落とし）をここで検査する。
mod index;
mod layout;

use em_core::content::{Bundle, Cluster, Concept, Content, Domain, SCHEMA};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::process::ExitCode;

const DOMAINS: &str = "content/domains";
const INDEX: &str = "content/index/knowledge-index.txt";
const LOCK: &str = "content/lock.json";
const OUT: &str = "web/content.v1.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DomainFile {
    domain: Domain,
    clusters: Vec<Cluster>,
    concepts: Vec<Concept>,
}

/// 公開済みの問い。気づかないうちに問いの意味が変わり、過去の回答と食い違うのを防ぐ。
#[derive(Serialize, Deserialize, PartialEq, Clone, Debug)]
struct Locked {
    rev: u32,
    term: String,
    q: String,
}
type Lock = BTreeMap<String, Locked>;

fn read(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn load() -> Result<Bundle, String> {
    let mut paths: Vec<_> = fs::read_dir(DOMAINS)
        .map_err(|e| format!("{DOMAINS}: {e}"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    let mut b = Bundle {
        schema: SCHEMA,
        domains: vec![],
        clusters: vec![],
        concepts: vec![],
    };
    for p in paths {
        let name = p.display().to_string();
        let f: DomainFile =
            serde_json::from_str(&read(&name)?).map_err(|e| format!("{name}: {e}"))?;
        b.clusters.extend(f.clusters.into_iter().map(|mut c| {
            c.domain.clone_from(&f.domain.id);
            c
        }));
        b.domains.push(f.domain);
        b.concepts.extend(f.concepts);
    }
    Ok(b)
}

fn fold(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// 用語と問いに共通する、もっとも長い漢字・カナの並び
fn shared_run(term: &str, q: &str) -> String {
    let t: Vec<char> = fold(term).chars().collect();
    let q = fold(q);
    let mut best = String::new();
    for i in 0..t.len() {
        for j in i + 1..=t.len() {
            let s: String = t[i..j].iter().collect();
            if s.chars().count() > best.chars().count() && q.contains(&s) {
                best = s;
            }
        }
    }
    best
}

fn duplicates<'a>(items: impl Iterator<Item = &'a String>, what: &str, err: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    for i in items {
        if !seen.insert(i) {
            err.push(format!("{what}が重複しています: {i}"));
        }
    }
}

fn lock_of(b: &Bundle) -> Lock {
    b.concepts
        .iter()
        .map(|c| {
            let l = Locked {
                rev: c.rev,
                term: c.term.clone(),
                q: c.q.clone(),
            };
            (c.id.clone(), l)
        })
        .collect()
}

fn check_lock(b: &Bundle, lock: &Lock, err: &mut Vec<String>, warn: &mut Vec<String>) {
    let now = lock_of(b);
    let known: BTreeSet<&String> = b.concepts.iter().flat_map(|c| &c.was).collect();
    for (id, old) in lock {
        match now.get(id) {
            None if known.contains(id) => {}
            None => err.push(format!(
                "{id}: 公開済みの概念が消えています。統合なら統合先の was に、出題停止なら retired: true にしてください"
            )),
            Some(n) if n.rev < old.rev => err.push(format!("{id}: rev が下がっています")),
            Some(n) if n.rev == old.rev && (n.q != old.q || n.term != old.term) => {
                err.push(format!(
                    "{id}: 用語か問いが変わりました。意味が変わったなら rev を上げ、表記の修正なら `content-tool lock` で確定してください"
                ))
            }
            _ => {}
        }
    }
    let new = now.keys().filter(|id| !lock.contains_key(*id)).count();
    if new > 0 {
        warn.push(format!(
            "未確定の新規概念が {new} 件あります（`content-tool lock` で確定）"
        ));
    }
}

fn check(b: &Bundle, idx: &index::Index, err: &mut Vec<String>, warn: &mut Vec<String>) {
    duplicates(b.domains.iter().map(|d| &d.id), "分野ID", err);
    duplicates(b.clusters.iter().map(|c| &c.id), "上位概念ID", err);
    duplicates(b.concepts.iter().map(|c| &c.term), "用語", err);
    if let Err(e) = Content::new(b.clone()) {
        err.push(e);
        return;
    }
    let count = |s: &str| s.chars().count();
    let mut emblems = HashMap::new();
    for c in &b.concepts {
        let id = &c.id;
        if !id
            .bytes()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == b'-')
        {
            err.push(format!(
                "{id}: IDは小文字英数字とハイフンだけにしてください"
            ));
        }
        for (what, s, max) in [
            ("q", &c.q, 90),
            ("a", &c.a, 110),
            ("use", &c.usage, 90),
            ("limit", &c.limit, 90),
        ] {
            if s.trim().is_empty() {
                err.push(format!("{id}: {what} が空です"));
            } else if count(s) > max {
                err.push(format!("{id}: {what} が長すぎます（{}/{max}字）", count(s)));
            }
        }
        let q = fold(&c.q);
        for t in std::iter::once(&c.term).chain(&c.en).chain(&c.alt) {
            let t = fold(t);
            if count(&t) >= 2 && q.contains(&t) {
                err.push(format!("{id}: 問いに答え「{t}」が含まれています"));
            }
        }
        let run = shared_run(&c.term, &c.q);
        // 英文の空欄問題では、英字が少し重なるのは避けられない
        if count(&run) >= if run.is_ascii() { 5 } else { 3 } {
            warn.push(format!("{id}: 問いと用語が「{run}」を共有しています"));
        }
        if !c.q.ends_with('？') {
            err.push(format!("{id}: 問いが「？」で終わっていません"));
        }
        if let Some(o) = emblems.insert(em_core::emblem::emblem(id), id) {
            warn.push(format!("{id}: 紋が {o} と同じです"));
        }
    }

    let used: BTreeSet<String> = b.concepts.iter().flat_map(sources).collect();
    let listed: BTreeSet<String> = idx.entries().map(|e| e.to_string()).collect();
    for e in listed.difference(&used) {
        err.push(format!(
            "Knowledge Index の「{e}」に対応する教材がありません"
        ));
    }
    for e in used.difference(&listed) {
        // 索引から消えても履歴と教材は消さない。人が判断する。
        warn.push(format!(
            "教材の出典「{e}」が Knowledge Index に見当たりません"
        ));
    }
}

/// 画面の幅に収まらないほど長い複合語の、折り返してよい位置
const LONG_WORDS: [&str; 12] = [
    "リレーショナル/データベース",
    "ニューラル/ネットワーク",
    "ローリング/ウェーブ",
    "ガベージ/コレクション",
    "リーン/スタートアップ",
    "SQL/インジェクション",
    "セマンティック/カラー",
    "スペーシング/スケール",
    "サービス/ブループリント",
    "アフィニティ/マッピング",
    "カード/ソーティング",
    "ユーザビリティ/テスト",
];

/// 文節の切れ目に、折り返してよい印（ゼロ幅スペース）を入れる。
fn fold_lines(parser: &budoux_phf_rs::Parser, s: &str) -> String {
    let folded = parser
        .parse(s)
        .join("\u{200b}")
        .replace('・', "・\u{200b}")
        // 開き括弧だけが行末に残らないようにする
        .replace("（\u{200b}", "\u{200b}（")
        .replace("「\u{200b}", "\u{200b}「");
    let folded = LONG_WORDS.iter().fold(folded, |s, w| {
        s.replace(&w.replace('/', ""), &w.replace('/', "\u{200b}"))
    });
    keep_latin_words(&folded)
}

/// 英単語や「1,000」の途中では折り返さない
fn keep_latin_words(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let latin = |i: Option<usize>| {
        i.and_then(|i| c.get(i))
            .is_some_and(|c| c.is_ascii_graphic() || *c == '＿')
    };
    (0..c.len())
        .filter(|&i| c[i] != '\u{200b}' || !(latin(i.checked_sub(1)) && latin(Some(i + 1))))
        .map(|i| c[i])
        .collect()
}

fn sources(c: &Concept) -> Vec<String> {
    if c.src.is_empty() {
        vec![c.term.clone()]
    } else {
        c.src.clone()
    }
}

fn verified() -> Result<Bundle, String> {
    let mut b = load()?;
    let (mut err, mut warn) = (vec![], vec![]);
    let idx = index::parse(&read(INDEX)?);
    check(&b, &idx, &mut err, &mut warn);
    for c in &mut b.concepts {
        let src = sources(c);
        let ranks = src.iter().filter_map(|s| idx.importance.get(s));
        c.rank = ranks.max().copied().unwrap_or(0);
    }
    let lock: Lock = match fs::read_to_string(LOCK) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{LOCK}: {e}"))?,
        Err(_) => Lock::new(),
    };
    check_lock(&b, &lock, &mut err, &mut warn);
    for w in &warn {
        eprintln!("注意: {w}");
    }
    if err.is_empty() {
        Ok(b)
    } else {
        Err(err.join("\n"))
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["check"] => {
            let b = verified()?;
            println!(
                "問題なし: {}分野 {}体系 {}概念 {}関係",
                b.domains.len(),
                b.clusters.len(),
                b.concepts.len(),
                b.concepts.iter().map(|c| c.rel.len()).sum::<usize>()
            );
        }
        ["build"] => {
            let mut b = verified()?;
            layout::place(&mut b)?;
            let parser = budoux_phf_rs::Parser::japanese_parser();
            for c in &mut b.concepts {
                // 文節の切れ目だけで折り返せるよう、ゼロ幅スペースを入れておく
                c.q = fold_lines(&parser, &c.q);
                c.src.clear();
            }
            for k in &mut b.clusters {
                k.insight = fold_lines(&parser, &k.insight);
            }
            let json = serde_json::to_string(&b).map_err(|e| e.to_string())?;
            fs::write(OUT, &json).map_err(|e| format!("{OUT}: {e}"))?;
            println!("{OUT}: {}概念 {}KB", b.concepts.len(), json.len() / 1024);
        }
        ["lock"] => {
            let b = load()?;
            let old: Lock = fs::read_to_string(LOCK)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let mut new = lock_of(&b);
            for (id, l) in old {
                match new.get(&id) {
                    Some(n) if *n != l => println!("変更: {id} rev {} → {}", l.rev, n.rev),
                    // 消えた概念は残し、check に指摘させ続ける
                    None => drop(new.insert(id, l)),
                    _ => {}
                }
            }
            let json = serde_json::to_string_pretty(&new).map_err(|e| e.to_string())?;
            fs::write(LOCK, json + "\n").map_err(|e| format!("{LOCK}: {e}"))?;
            println!("{LOCK}: {}件", new.len());
        }
        ["diff", path] => {
            let old = index::parse(&read(INDEX)?);
            let new = index::parse(&read(path)?);
            print!("{}", index::diff(&old, &new)?);
        }
        _ => {
            return Err(
                "使い方: content-tool check | build | lock | diff <新しい索引のテキスト>".into(),
            );
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle(extra: serde_json::Value) -> Bundle {
        let mut c = serde_json::json!({"id":"a","term":"甲","cluster":"k","q":"問い？","a":"a","use":"u","limit":"l"});
        c.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(serde_json::json!({
            "schema":1,"domains":[{"id":"d","name":"d","color":"#fff","shape":0}],
            "clusters":[{"id":"k","name":"k","domain":"d","insight":""}],"concepts":[c]
        }))
        .unwrap()
    }
    fn lock_errors(now: serde_json::Value) -> usize {
        let lock = lock_of(&bundle(serde_json::json!({})));
        let (mut e, mut w) = (vec![], vec![]);
        check_lock(&bundle(now), &lock, &mut e, &mut w);
        e.len()
    }

    #[test]
    fn silent_change_of_meaning_is_rejected() {
        use serde_json::json;
        assert_eq!(lock_errors(json!({})), 0);
        assert_eq!(lock_errors(json!({"q": "別の問い？"})), 1);
        assert_eq!(lock_errors(json!({"q": "別の問い？", "rev": 2})), 0);
        assert_eq!(lock_errors(json!({"id": "b"})), 1);
        assert_eq!(lock_errors(json!({"id": "b", "was": ["a"]})), 0);
    }

    #[test]
    fn latin_words_stay_whole() {
        let z = '\u{200b}';
        let s = format!("{z}con{z}fig、{z}1,{z}000{z}件 the{z} ＿{z}＿s{z}");
        assert_eq!(
            keep_latin_words(&s),
            format!("{z}config、{z}1,000{z}件 the{z} ＿＿s{z}")
        );
    }

    #[test]
    fn answer_in_question_is_rejected() {
        let b = bundle(serde_json::json!({"term":"回帰テスト","q":"回帰 テストとは？"}));
        let (mut e, mut w) = (vec![], vec![]);
        check(&b, &index::parse("分野：回帰テスト"), &mut e, &mut w);
        assert_eq!(e.len(), 1, "{e:?}");
    }
}
