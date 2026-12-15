//! 羽川の試合で、5レイドブラック羽川を出したときに場外に置いた手札の枚数を数える（分析用）。
//! `cargo run --release --example hanekawa_order -- 200 5` のように、相手1デッキあたりの試合数と羽川側の版（5 か 6）を渡す。
use ua_engine::agent::{Agent, LegacyAgent, RuleAgent};
use ua_engine::engine::{Action, Config, Decision, State};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u64 = args[1].parse().unwrap();
    let ver: u8 = args[2].parse().unwrap();
    let opps = ["yellow_oguri_tamamo", "green_vodka_scarlet", "purple_renji_rukia", "red_gurren_lagann", "yellow_emilia", "purple_beatrice_subaru", "yellow_nadeko"];
    let me = 0u8;
    let (mut raids, mut disc, mut pre, mut kills, mut wins, mut games) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for opp in opps {
        let decks = [ua_engine::db::deck("purple_hanekawa"), ua_engine::db::deck(opp)];
        for seed in 0..n {
            let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
            let mut a0: Box<dyn Agent> = if ver >= 6 { Box::new(RuleAgent) } else { Box::new(LegacyAgent(ver)) };
            let mut a1 = LegacyAgent(5);
            // 5レイドを出した直後: (手札の枚数, 相手のフロントの枚数)
            let mut open: Option<(usize, usize)> = None;
            let mut steps = 0;
            while !s.is_over() && steps < 100_000 {
                steps += 1;
                let legal = s.legal_actions();
                let who = s.decision.player().unwrap_or(s.active);
                let a = if who == me { a0.choose(&s, &legal) } else { a1.choose(&s, &legal) };
                if who == me {
                    if let Action::Raid { card, .. } = a {
                        if s.cards[card as usize].def.no == "UA42BT/MGS-1-061" {
                            let opp_down = s.players[1].front.iter().any(|&c| s.cards[c as usize].bp_mod < 0);
                            pre += opp_down as u32;
                            open = Some((s.players[0].hand.len() - 1, s.players[1].front.len()));
                            raids += 1;
                        }
                    }
                }
                s.step(&a).unwrap();
                if let Some((h, f)) = open {
                    if matches!(s.decision, Decision::Main { .. } | Decision::Attack { .. }) || s.is_over() {
                        disc += (h.saturating_sub(s.players[0].hand.len())) as u32;
                        kills += (s.players[1].front.len() < f) as u32;
                        open = None;
                    }
                }
            }
            games += 1;
            wins += (s.winner == Some(me)) as u32;
        }
    }
    println!(
        "v{ver}: 試合 {games} 勝率 {:.1}% / 5レイド {raids} 回、1回あたり捨てた手札 {:.2} 枚、退場させた {:.1}%、先にBPを下げてあった {:.1}%",
        100.0 * wins as f64 / games as f64,
        disc as f64 / raids as f64,
        100.0 * kills as f64 / raids as f64,
        100.0 * pre as f64 / raids as f64
    );
}
