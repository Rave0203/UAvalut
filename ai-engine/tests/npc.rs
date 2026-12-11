//! ルールで動くNPCが、ランダムに手を選ぶ相手にはっきり勝ち越すかを確かめる。
//! あわせて、NPC同士の試合でも盤面が壊れないかを見る。

use ua_engine::agent::{Agent, RandomAgent, RuleAgent};
use ua_engine::engine::{Config, State};
use ua_engine::rng::Rng;

/// 1試合して勝者を返す。
fn play(agents: &mut [Box<dyn Agent>; 2], seed: u64) -> Option<u8> {
    let decks = ua_engine::db::decks();
    let mut s = State::new_game([&decks[0].1, &decks[1].1], (seed % 2) as u8, Config::default(), seed);
    let mut n = 0;
    while !s.is_over() {
        let legal = s.legal_actions();
        let who = s.decision.player().unwrap_or(s.active) as usize;
        let a = agents[who].choose(&s, &legal);
        s.step(&a).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        s.check_invariants().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        n += 1;
        assert!(n < 100_000, "seed {seed}: 手数が多すぎます");
    }
    s.winner
}

#[test]
fn npc_beats_random_with_both_decks() {
    for npc_seat in 0..2usize {
        let mut wins = 0;
        let games = 100;
        for seed in 0..games {
            let mut agents: [Box<dyn Agent>; 2] = if npc_seat == 0 {
                [Box::new(RuleAgent), Box::new(RandomAgent(Rng::new(seed)))]
            } else {
                [Box::new(RandomAgent(Rng::new(seed))), Box::new(RuleAgent)]
            };
            if play(&mut agents, seed) == Some(npc_seat as u8) {
                wins += 1;
            }
        }
        assert!(wins >= 80, "デッキ{} のNPCがランダムに {wins}/{games} しか勝てません", npc_seat + 1);
    }
}

#[test]
fn npc_vs_npc_finishes() {
    for seed in 0..50 {
        let mut agents: [Box<dyn Agent>; 2] = [Box::new(RuleAgent), Box::new(RuleAgent)];
        assert!(play(&mut agents, seed).is_some(), "seed {seed}: 勝敗がつきません");
    }
}
