//! 勝率モデルの教材を作る。NPC同士を対戦させ、途中の盤面を特徴量にして、その試合に勝ったかを付けて書き出す。
//!
//! 使い方: `cargo run --release --bin valuegen -- 出力ファイル --games 100 --seed 0 --decks purple_hanekawa,yellow_nadeko`
//! - `--games`: 試合数（省略すると100）
//! - `--seed`: 最初の試合の種（省略すると0）。試合ごとに1つずつ増やす
//! - `--level`: 対戦させるNPCの版（省略すると8 = rule-v8）
//!
//! 1ターンに3つの盤面を選び、両者の目でそれぞれ1行ずつ書く。NPCが先読みで盤面を比べる場面に合わせてある。
//! - 0: メインフェイズの途中（そのターンの中から1つを、かたよりなく選ぶ）
//! - 1: メインフェイズの終わり（アタックの前）
//! - 2: ターンの始め
//!
//! 出力は決まった長さの行を並べたファイルで、列の説明を `出力ファイル.json` に書く（読み方は docs/value-model.md）。

use std::io::Write;

use ua_engine::agent::{Agent, LegacyAgent};
use ua_engine::engine::{Config, Decision, State};
use ua_engine::features;
use ua_engine::rng::Rng;

/// 1行の頭に付ける、試合の種（4バイト）、ターン（2バイト）、場面の種類、どちらの目か、勝ったか（1バイトずつ）、あき（3バイト）。
const HEAD: usize = 12;

/// 書き出す前の1行。勝ち負けは試合が終わってから入れる。
struct Row {
    turn: u16,
    kind: u8,
    side: u8,
    x: Vec<f32>,
}

fn rows(s: &State, kind: u8) -> [Row; 2] {
    [0, 1].map(|side| Row { turn: s.turn as u16, kind, side, x: features::extract(s, side) })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let num = |name: &str, default: u64| opt(name).map_or(default, |v| v.parse().unwrap_or_else(|_| panic!("{name} は数字で書く: {v}")));
    let path = args.get(1).filter(|a| !a.starts_with("--")).expect("1つ目に出力ファイルの名前を書く");
    let (games, first_seed, level) = (num("--games", 100), num("--seed", 0), num("--level", 8) as u8);
    let names: Vec<&str> = opt("--decks").expect("--decks デッキ1,デッキ2 を書く").split(',').collect();
    assert_eq!(names.len(), 2, "--decks にはデッキを2つ書く");
    let decks = [ua_engine::db::deck(names[0]), ua_engine::db::deck(names[1])];

    let mut out = std::io::BufWriter::new(std::fs::File::create(path).unwrap_or_else(|e| panic!("{path} を作れません: {e}")));
    let base = features::base_len();
    let mut written = 0u64;
    let mut wins = [0u64; 2];
    for seed in first_seed..first_seed + games {
        let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
        let mut npc = LegacyAgent(level);
        // どの盤面を選ぶかの乱数。試合の乱数とは別の種にする。
        let mut rng = Rng::new(seed ^ 0x56A1_0E5E);
        let mut kept: Vec<Row> = Vec::new();
        // このターンのメインフェイズで見た場面の数と、いま選んでいる盤面。
        let mut seen = 0;
        let mut middle: Option<[Row; 2]> = None;
        let mut turn = 0;
        let mut ended = false;
        while !s.is_over() {
            // マリガンの間は、まだライフを置いていないので使わない。
            if s.turn != turn && !matches!(s.decision, Decision::Mulligan { .. }) {
                kept.extend(middle.take().into_iter().flatten());
                (turn, seen, ended) = (s.turn, 0, false);
                kept.extend(rows(&s, 2));
            }
            match s.decision {
                // n個目の場面を 1/n の確率で選び直すと、どの場面も同じ確率で残る。
                Decision::Main { .. } => {
                    seen += 1;
                    if rng.below(seen) == 0 {
                        middle = Some(rows(&s, 0));
                    }
                }
                Decision::Attack { .. } if !ended => {
                    ended = true;
                    kept.extend(rows(&s, 1));
                }
                _ => {}
            }
            let a = npc.choose(&s, &s.legal_actions());
            s.step(&a).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        }
        kept.extend(middle.into_iter().flatten());
        // 引き分け（ターン上限）の試合は、答えがないので使わない。
        let Some(winner) = s.winner else { continue };
        wins[winner as usize] += 1;
        for r in &kept {
            let mut buf = Vec::with_capacity(HEAD + base * 4 + r.x.len() - base);
            buf.extend((seed as u32).to_le_bytes());
            buf.extend(r.turn.to_le_bytes());
            buf.extend([r.kind, r.side, (r.side == winner) as u8, 0, 0, 0]);
            for x in &r.x[..base] {
                buf.extend(x.to_le_bytes());
            }
            // カードの枚数は1バイトで足りる。
            buf.extend(r.x[base..].iter().map(|&x| x as u8));
            out.write_all(&buf).expect("教材を書き出す");
            written += 1;
        }
    }
    out.flush().expect("教材を書き出す");
    let about = serde_json::json!({
        "format": 1,
        "rows": written,
        "games": games,
        "first_seed": first_seed,
        "decks": names,
        "npc": LegacyAgent(level).name(),
        "engine_code": ua_engine::version::current().code,
        "head_bytes": HEAD,
        "base": &features::names()[..base],
        "cards": &features::names()[base..],
        "deck_names": features::deck_names(),
    });
    std::fs::write(format!("{path}.json"), about.to_string()).expect("列の説明を書き出す");
    println!("{games} 試合、{written} 行。勝ち: {} {} / {} {}", names[0], wins[0], names[1], wins[1]);
}
