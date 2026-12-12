//! ルールで動くNPCが、ランダムに手を選ぶ相手にはっきり勝ち越すかを確かめる。
//! あわせて、NPC同士の試合でも盤面が壊れないかを見る。

use ua_engine::agent::{Agent, RandomAgent, RuleAgent};
use ua_engine::engine::{Config, State};
use ua_engine::rng::Rng;

/// 1試合して勝者を返す。
fn play(agents: &mut [Box<dyn Agent>; 2], seed: u64) -> Option<u8> {
    let decks = ua_engine::db::default_pair();
    let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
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
    let decks = ua_engine::db::default_pair();
    let (mut to_energy, mut activate) = (0, 0);
    for seed in 0..200u64 {
        let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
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

/// マリガンの確率の式が、実際にカードを混ぜて引いた結果と合うか。
#[test]
fn mulligan_odds_match_shuffling() {
    use ua_engine::engine::CardId;
    use ua_engine::mulligan;
    let decks = ua_engine::db::default_pair();
    let mut checked = 0;
    for seed in 0..40u64 {
        let s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
        let me = s.decision.player().unwrap();
        let (keep, redraw) = mulligan::odds(&s, me);
        let pl = &s.players[me as usize];
        let draws = if s.first == me { 3 } else { 4 };
        let is_core = |c: CardId| s.cards[c as usize].def.raid.is_some();
        let is_cheap = |c: CardId| {
            let d = s.cards[c as usize].def;
            d.card_type == ua_engine::card::CardType::Character && d.req <= 1 && d.raid.is_none()
        };
        let good = |hand: &[CardId], later: &[CardId]| {
            hand.iter().filter(|&&c| is_cheap(c)).count() >= 2 && hand.iter().chain(later).any(|&c| is_core(c))
        };
        let mut rng = Rng::new(seed);
        let trials = 20_000;
        let (mut k, mut r) = (0, 0);
        for _ in 0..trials {
            let mut deck = pl.deck.clone();
            rng.shuffle(&mut deck);
            k += good(&pl.hand, &deck[..draws]) as u32;
            let new_hand: Vec<CardId> = deck[..7].to_vec();
            let mut later: Vec<CardId> = deck[7..].to_vec();
            later.extend(&pl.hand);
            rng.shuffle(&mut later);
            r += good(&new_hand, &later[..draws]) as u32;
        }
        let (k, r) = (k as f64 / trials as f64, r as f64 / trials as f64);
        assert!((k - keep).abs() < 0.015, "seed {seed}: 残す {keep:.3} と 混ぜた結果 {k:.3} が合いません");
        assert!((r - redraw).abs() < 0.015, "seed {seed}: 引き直す {redraw:.3} と 混ぜた結果 {r:.3} が合いません");
        checked += 1;
    }
    assert_eq!(checked, 40);
}

/// 有効アタック（相手がどう割り振ってブロックしても止められないアタック）の数え方。
#[test]
fn effective_attacks_count_best_blocks_and_unblockable() {
    use ua_engine::engine::Area;
    use ua_engine::eval::effective_attacks;
    let mut s = State::empty(ua_engine::db::card_db(), Config::default(), 1);
    let no = |n: &str| format!("UA59BT/UPD-1-{n}");
    // 相手は 4レイドオグリ（4000）と 4レイドスカーレット（3000、レイドしていない）で止める。
    let oguri4 = s.add_card(&no("006"), 1, Area::Front);
    let scarlet3 = s.add_card(&no("090"), 1, Area::Front);
    // 1オグリ（1500）と 3ヤエノ（3000）。4000を3ヤエノに、3000を1オグリに当てれば両方止まる。
    // 4000を1オグリに当てると3ヤエノは止まらない（BPが同じならアタック側が勝つ）ので、割り振りを全部試す必要がある。
    let oguri1 = s.add_card(&no("003"), 0, Area::Front);
    let yaeno = s.add_card(&no("023"), 0, Area::Front);
    assert_eq!(effective_attacks(&s, &[oguri1, yaeno], &[oguri4, scarlet3]), (0, 0));
    // 2タマモ（トリガーなし、2000）は「BP4000以上にブロックされない」。止められるのは 3000 だけ。
    let tamamo2 = s.add_card(&no("012"), 0, Area::Front);
    assert_eq!(effective_attacks(&s, &[tamamo2, yaeno], &[oguri4, scarlet3]), (0, 0));
    assert_eq!(effective_attacks(&s, &[tamamo2, oguri1, yaeno], &[oguri4, scarlet3]), (1, 0));
    assert_eq!(effective_attacks(&s, &[tamamo2], &[oguri4]), (1, 0));
}
