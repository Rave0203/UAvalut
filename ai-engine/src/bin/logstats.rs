//! 対戦ログ（selfplay の --log で書き出したもの）から、簡単な集計を出す。
//!
//! 使い方: `cargo run --release --bin logstats -- games.jsonl`
//!
//! 出すもの: 先攻・後攻の勝率、マリガンした／しなかったときの勝率、
//! エクストラドローの使用率、カードごとに「使った試合」の勝率。
//! ランダムに手を選んだ試合の集計なので、強さの目安ではなく、ログが使えるかの確認用。

use std::collections::BTreeMap;
use std::io::BufRead;

use serde_json::Value;

/// 回数と勝ち数。
#[derive(Default)]
struct Rate {
    n: u64,
    win: u64,
}

impl Rate {
    fn add(&mut self, win: bool) {
        self.n += 1;
        self.win += win as u64;
    }
    fn show(&self) -> String {
        if self.n == 0 {
            return "-".into();
        }
        format!("{:.1}%（{}回）", 100.0 * self.win as f64 / self.n as f64, self.n)
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("ログのファイル名を指定してください");
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{path} を開けません: {e}"));
    let card_names: BTreeMap<String, String> =
        ua_engine::db::card_db().cards.iter().map(|c| (c.no.clone(), c.name.clone())).collect();

    let mut games = 0u64;
    let mut first = Rate::default();
    let mut mulligan: BTreeMap<(String, bool), Rate> = BTreeMap::new();
    let mut extra: BTreeMap<String, Rate> = BTreeMap::new();
    let mut played: BTreeMap<(String, String), Rate> = BTreeMap::new();

    for line in std::io::BufReader::new(file).lines() {
        let g: Value = serde_json::from_str(&line.expect("1行")).expect("JSON");
        let Some(winner) = g["winner"].as_u64() else { continue };
        games += 1;
        let decks: Vec<String> = g["decks"].as_array().unwrap().iter().map(|d| d.as_str().unwrap().to_string()).collect();
        first.add(g["first"].as_u64() == Some(winner));
        for p in 0..2 {
            let win = winner == p as u64;
            let redraw = g["mulligan"][p]["redraw"].as_bool().unwrap_or(false);
            mulligan.entry((decks[p].clone(), redraw)).or_default().add(win);
            let mut cards = std::collections::BTreeSet::new();
            for t in g["turn_log"].as_array().unwrap().iter().filter(|t| t["player"].as_u64() == Some(p as u64)) {
                extra.entry(decks[p].clone()).or_default().add(t["extra_draw"].as_bool().unwrap_or(false));
                for play in t["plays"].as_array().unwrap() {
                    cards.insert(play["card"].as_str().unwrap().to_string());
                }
            }
            for c in cards {
                played.entry((decks[p].clone(), c)).or_default().add(win);
            }
        }
    }

    println!("{games} 試合（勝敗のついたもの）");
    println!("先攻の勝率: {}", first.show());
    println!("\nマリガン（デッキ、引き直したか → 勝率）");
    for ((deck, redraw), r) in &mulligan {
        println!("  {deck} {}: {}", if *redraw { "引き直した" } else { "引き直さない" }, r.show());
    }
    println!("\nエクストラドローを使ったターンの割合（ここだけ勝率ではなく使用率）");
    for (deck, r) in &extra {
        println!("  {deck}: {}", r.show());
    }
    println!("\nカードを1回以上使った試合の勝率");
    for ((deck, no), r) in &played {
        let name = card_names.get(no).map_or("", String::as_str);
        println!("  {deck} {no} {name}: {}", r.show());
    }
}
