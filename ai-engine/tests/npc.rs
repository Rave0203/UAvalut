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

/// NPCが自分で手を決めきれず、選べる行動の先頭に頼る場面がないこと。
/// あわせて、移動の動き（フロントL→エナジーLの移動、1オグリの【起動メイン】）を実際に使っていることを見る。
#[test]
fn npc_decides_every_move_and_uses_moves() {
    use ua_engine::engine::{Action, Area, Decision};
    let decks = ua_engine::db::decks();
    let (mut to_energy, mut activate) = (0, 0);
    for seed in 0..200u64 {
        let mut s = State::new_game([&decks[0].1, &decks[1].1], (seed % 2) as u8, Config::default(), seed);
        let mut npc = RuleAgent;
        let mut rnd = RandomAgent(Rng::new(seed));
        // 偶数の試合はNPC同士、奇数の試合は2人目がランダム。
        while !s.is_over() {
            let legal = s.legal_actions();
            let who = s.decision.player().unwrap_or(s.active);
            let a = if seed % 2 == 1 && who == 1 {
                rnd.choose(&s, &legal)
            } else {
                let a = npc.decide(&s, &legal);
                match a {
                    Some(a) if legal.contains(&a) => a,
                    other => panic!("seed {seed}: {:?} で {other:?} を選びました", s.decision),
                }
            };
            match (&s.decision, &a) {
                (Decision::Move { .. }, Action::ToggleMove { card }) if s.cards[*card as usize].area == Area::Front => {
                    to_energy += 1
                }
                (Decision::Main { .. }, Action::Activate { .. }) => activate += 1,
                _ => {}
            }
            s.step(&a).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        }
    }
    assert!(to_energy > 0, "移動フェイズでフロントL→エナジーLへ一度も動かしていません");
    assert!(activate > 0, "【起動メイン】を一度も使っていません");
}
