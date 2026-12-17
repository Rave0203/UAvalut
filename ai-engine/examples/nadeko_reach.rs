//! 撫子のターンの初めに「このターンに8レイド撫子を出せる手順」があったかと、NPCが実際に出したかを数える（分析用）。
//! `nadeko_reach <相手デッキ> <試合数>`。1行1ターンで: seed, 自分の何ターン目, 手順あり, 出した, 勝ち
use ua_engine::agent::{Agent, RuleAgent};
use ua_engine::engine::{Config, Decision, State};
use ua_engine::nadeko_plan;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opp = &args[1];
    let n: u64 = args[2].parse().unwrap();
    let decks = [ua_engine::db::deck("yellow_nadeko"), ua_engine::db::deck(opp)];
    let on = |s: &State| s.players[0].front.iter().chain(&s.players[0].energy).any(|&c| s.cards[c as usize].def.no.ends_with("MGS-2-005"));
    for seed in 0..n {
        let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
        let mut ag = [RuleAgent, RuleAgent];
        // (自分の何ターン目, 手順があったか, ターンの初めに場にいたか)
        let mut cur: Option<(u32, bool, bool)> = None;
        let mut rows: Vec<(u32, bool, bool)> = Vec::new();
        while !s.is_over() {
            let legal = s.legal_actions();
            let who = s.decision.player().unwrap_or(s.active);
            if let Decision::ExtraDraw { player: 0 } = s.decision {
                if let Some((t, r, was)) = cur.take() {
                    rows.push((t, r, !was && on(&s)));
                }
                let r = nadeko_plan::first_step(&s, 0, 20000).is_some();
                cur = Some((s.players[0].turns, r, on(&s)));
            }
            if s.active == 1 {
                if let Some((t, r, was)) = cur.take() {
                    rows.push((t, r, !was && on(&s)));
                }
            }
            let a = ag[who as usize].choose(&s, &legal);
            s.step_unchecked(&a);
        }
        if let Some((t, r, was)) = cur.take() {
            rows.push((t, r, !was && on(&s)));
        }
        let won = s.winner == Some(0);
        for (t, r, l) in rows {
            println!("{seed}\t{t}\t{}\t{}\t{}", r as u8, l as u8, won as u8);
        }
    }
}
