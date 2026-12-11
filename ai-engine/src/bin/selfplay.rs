//! ランダムに行動を選ぶ自己対戦。エンジンが止まらずに最後まで動くかと、速さを確かめる。
//!
//! 使い方: `cargo run --release --bin selfplay -- 10000`（試合数。省略すると1000）
//! `--log ファイル名` を付けると、1試合1行のJSONで対戦ログを書き出す。

use std::io::Write;
use std::time::Instant;

use ua_engine::engine::{Config, EndReason, State};
use ua_engine::log::Recorder;
use ua_engine::rng::Rng;

fn main() {
    let games: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1000);
    let args: Vec<String> = std::env::args().collect();
    let check = args.iter().any(|a| a == "--check");
    let log_path = args.iter().position(|a| a == "--log").and_then(|i| args.get(i + 1));
    let mut log_out = log_path.map(|p| {
        std::io::BufWriter::new(std::fs::File::create(p).unwrap_or_else(|e| panic!("{p} を作れません: {e}")))
    });
    let decks = ua_engine::db::decks();
    let names = [decks[0].0.as_str(), decks[1].0.as_str()];
    let mut coverage: std::collections::BTreeMap<String, u64> = Default::default();
    let mut wins = [0u64; 2];
    let mut reasons = [0u64; 3];
    let (mut turns, mut actions) = (0u64, 0u64);
    let start = Instant::now();
    for seed in 0..games {
        // 行動を選ぶための乱数は、試合の乱数（山札のシャッフル）とは別の種にする。
        let mut rng = Rng::new(seed ^ 0xA5A5_5A5A);
        let first = (seed % 2) as u8;
        let mut s = State::new_game([&decks[0].1, &decks[1].1], first, Config::default(), seed);
        let mut rec = log_out.as_ref().map(|_| {
            let agents = ["random".to_string(), "random".to_string()];
            Recorder::new(&s, seed, [names[0].to_string(), names[1].to_string()], agents)
        });
        let mut n = 0u64;
        while !s.is_over() {
            let legal = s.legal_actions();
            assert!(!legal.is_empty(), "seed {seed}: 選べる行動がありません（場面 {}）", s.decision.kind());
            let a = &legal[rng.below(legal.len())];
            if let Some(r) = &mut rec {
                r.before(&s, legal.len(), a, None);
            }
            s.step_unchecked(a);
            if let Some(r) = &mut rec {
                r.after(&s);
            }
            if check {
                if let Err(e) = s.check_invariants() {
                    panic!("seed {seed} 手{n}: {e}");
                }
            }
            n += 1;
            assert!(n < 100_000, "seed {seed}: 手数が多すぎます");
        }
        if let (Some(r), Some(out)) = (rec, &mut log_out) {
            let line = serde_json::to_string(&r.finish(&s)).expect("ログをJSONにする");
            writeln!(out, "{line}").expect("ログを書き出す");
        }
        for (p, id, c) in &s.resolved {
            *coverage.entry(format!("{}:{id}", names[*p as usize])).or_default() += *c as u64;
        }
        actions += n;
        turns += s.turn as u64;
        if let Some(w) = s.winner {
            wins[w as usize] += 1;
        }
        match s.end_reason {
            Some(EndReason::Life) => reasons[0] += 1,
            Some(EndReason::DeckOut) => reasons[1] += 1,
            Some(EndReason::TurnLimit) | None => reasons[2] += 1,
        }
    }
    let secs = start.elapsed().as_secs_f64();
    if std::env::args().any(|a| a == "--coverage") {
        for (k, v) in &coverage {
            println!("{k}: {v}");
        }
    }
    println!("{games} 試合（{secs:.2} 秒、1秒あたり {:.0} 試合）", games as f64 / secs);
    println!("勝ち: {} {} / {} {}", names[0], wins[0], names[1], wins[1]);
    println!("終わり方: ライフ0 {} / 山札切れ {} / ターン上限 {}", reasons[0], reasons[1], reasons[2]);
    println!(
        "1試合あたり: {:.1} ターン、{:.0} 手（1秒あたり {:.0} 手）",
        turns as f64 / games as f64,
        actions as f64 / games as f64,
        actions as f64 / secs
    );
}
