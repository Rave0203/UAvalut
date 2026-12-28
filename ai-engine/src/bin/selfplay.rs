//! ランダムに行動を選ぶ自己対戦。エンジンが止まらずに最後まで動くかと、速さを確かめる。
//!
//! 使い方: `cargo run --release --bin selfplay -- 10000`（試合数。省略すると1000）
//! `--log ファイル名` を付けると、1試合1行のJSONで対戦ログを書き出す。
//! `--seed 100000` のように書くと、最初の試合の種を変えられる（省略すると0）。
//! `--decks purple_hanekawa,yellow_nadeko` のように書くと、デッキ1・デッキ2を選べる（省略すると緑ウマ娘と黄ウマ娘）。
//! `--agents npc,random` のように書くと、デッキ1・デッキ2の手の選び方を決める（random、npc、npc2〜npc6（前の版のNPC）、npc8・npc9（試している rule-v8・rule-v9）。省略すると両方 random）。

use std::io::Write;
use std::time::Instant;

use ua_engine::agent::{Agent, LegacyAgent, RandomAgent, RuleAgent};
use ua_engine::engine::{Config, EndReason, State};
use ua_engine::log::Recorder;
use ua_engine::rng::Rng;

fn main() {
    let games: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1000);
    let args: Vec<String> = std::env::args().collect();
    let check = args.iter().any(|a| a == "--check");
    let log_path = args.iter().position(|a| a == "--log").and_then(|i| args.get(i + 1));
    let agent_names: Vec<String> = args
        .iter()
        .position(|a| a == "--agents")
        .and_then(|i| args.get(i + 1))
        .map_or(vec!["random".into(), "random".into()], |v| v.split(',').map(String::from).collect());
    let make = |name: &str, seed: u64| -> Box<dyn Agent> {
        match name {
            "npc" => Box::new(RuleAgent),
            "npc2" => Box::new(LegacyAgent(2)),
            "npc3" => Box::new(LegacyAgent(3)),
            "npc4" => Box::new(LegacyAgent(4)),
            "npc5" => Box::new(LegacyAgent(5)),
            "npc6" => Box::new(LegacyAgent(6)),
            "npc8" => Box::new(LegacyAgent(8)),
            "npc9" => Box::new(LegacyAgent(9)),
            "random" => Box::new(RandomAgent(Rng::new(seed))),
            other => panic!("知らない手の選び方: {other}（random、npc、npc2、npc3、npc4、npc5、npc6、npc8、npc9）"),
        }
    };
    let mut log_out = log_path.map(|p| {
        std::io::BufWriter::new(std::fs::File::create(p).unwrap_or_else(|e| panic!("{p} を作れません: {e}")))
    });
    let deck_names: Vec<String> = args
        .iter()
        .position(|a| a == "--decks")
        .and_then(|i| args.get(i + 1))
        .map_or(ua_engine::db::DEFAULT_PAIR.map(String::from).to_vec(), |v| v.split(',').map(String::from).collect());
    let decks = [ua_engine::db::deck(&deck_names[0]), ua_engine::db::deck(&deck_names[1])];
    let names = [deck_names[0].as_str(), deck_names[1].as_str()];
    let mut coverage: std::collections::BTreeMap<String, u64> = Default::default();
    let mut wins = [0u64; 2];
    let mut reasons = [0u64; 3];
    let (mut turns, mut actions) = (0u64, 0u64);
    let start = Instant::now();
    // 最初の試合の種。学習の教材と違う種で強さを測るときに使う。
    let first_seed: u64 = args.iter().position(|a| a == "--seed").and_then(|i| args.get(i + 1)).map_or(0, |v| v.parse().expect("--seed は数字で書く"));
    for seed in first_seed..first_seed + games {
        // 行動を選ぶための乱数は、試合の乱数（山札のシャッフル）とは別の種にする。
        let mut agents = [make(&agent_names[0], seed ^ 0xA5A5_5A5A), make(&agent_names[1], seed ^ 0x5A5A_A5A5)];
        let first = (seed % 2) as u8;
        let mut s = State::new_game([&decks[0], &decks[1]], first, Config::default(), seed);
        let mut rec = log_out.as_ref().map(|_| {
            let agents = [agents[0].name(), agents[1].name()];
            Recorder::new(&s, seed, [names[0].to_string(), names[1].to_string()], agents)
        });
        let mut n = 0u64;
        while !s.is_over() {
            let legal = s.legal_actions();
            assert!(!legal.is_empty(), "seed {seed}: 選べる行動がありません（場面 {}）", s.decision.kind());
            let who = s.decision.player().unwrap_or(s.active) as usize;
            let a = &agents[who].choose(&s, &legal);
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
    println!(
        "勝ち: {}（{}）{} / {}（{}）{}",
        names[0], agent_names[0], wins[0], names[1], agent_names[1], wins[1]
    );
    println!("終わり方: ライフ0 {} / 山札切れ {} / ターン上限 {}", reasons[0], reasons[1], reasons[2]);
    println!(
        "1試合あたり: {:.1} ターン、{:.0} 手（1秒あたり {:.0} 手）",
        turns as f64 / games as f64,
        actions as f64 / games as f64,
        actions as f64 / secs
    );
}
