//! ルールで動くNPCが、ランダムに手を選ぶ相手にはっきり勝ち越すかを確かめる。
//! あわせて、NPC同士の試合でも盤面が壊れないかを見る。

use ua_engine::agent::{Agent, LegacyAgent, RandomAgent, RuleAgent};
use ua_engine::engine::{Action, Config, State};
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

/// 緑ウマ（先攻）対グレンラガンの種144の試合を、緑の3ターン目のメインフェイズの初めまで進めた盤面。
/// 行動は rule-v6 同士の試合の記録。
fn green_turn3_board() -> State {
    let actions: Vec<Action> = serde_json::from_str(
        r#"[{"Mulligan":{"redraw":true}},{"Mulligan":{"redraw":false}},{"ExtraDraw":{"use_it":false}},"ConfirmMoves",{"Play":{"card":3,"line":"ENERGY"}},"EndMain","EndAttack",{"ExtraDraw":{"use_it":false}},"ConfirmMoves",{"Play":{"card":66,"line":"ENERGY"}},{"Play":{"card":57,"line":"ENERGY"}},"EndMain","EndAttack",{"ExtraDraw":{"use_it":false}},"ConfirmMoves",{"Play":{"card":9,"line":"ENERGY"}},{"Play":{"card":14,"line":"ENERGY"}},"EndMain","EndAttack",{"ExtraDraw":{"use_it":false}},"ConfirmMoves",{"Play":{"card":75,"line":"ENERGY"}},{"Play":{"card":54,"line":"ENERGY"}},"EndMain","EndAttack",{"ExtraDraw":{"use_it":true}},"ConfirmMoves"]"#,
    )
    .unwrap();
    let decks = [ua_engine::db::deck("green_vodka_scarlet"), ua_engine::db::deck("red_gurren_lagann")];
    ua_engine::log::replay([&decks[0], &decks[1]], 0, 144, &actions).unwrap()
}

#[test]
fn npc_reads_every_first_move_and_uses_lord_of_vodka_before_raiding() {
    // エナジーLに 0・1・2ウオッカ、APは2。手札に ロード・オブ・ウオッカ（このあとレイドするたびに1枚引いてBP+1000）と3レイドウオッカ。
    // ロード・オブ・ウオッカは使ったあとのレイドだけが対象なので、先に使う必要がある。ただ、使ったその場では点数が上がらない。
    // rule-v6 は1手目も点数の高い4つしか続きを読まないので、先にレイドする。rule-v7 は1手目を全部読むので、先に使う。
    let s = green_turn3_board();
    let legal = s.legal_actions();
    let no = |a: &Action| match a {
        Action::UseEvent { card } | Action::Raid { card, .. } => s.cards[*card as usize].def.no.as_str(),
        _ => "",
    };
    let v7 = RuleAgent.choose(&s, &legal);
    assert!(matches!(v7, Action::UseEvent { .. }) && no(&v7) == "UA59BT/UPD-1-100", "rule-v7 は ロード・オブ・ウオッカ から使う: {v7:?}");
    let v6 = LegacyAgent(6).choose(&s, &legal);
    assert!(matches!(v6, Action::Raid { .. }) && no(&v6) == "UA59BT/UPD-1-071", "rule-v6 は先に3レイドウオッカをレイドする: {v6:?}");
}

#[test]
fn rule_v8_is_a_separate_version_and_repeats_its_choice() {
    // rule-v8 は別の版として足したので、`RuleAgent` は rule-v7 のまま。
    assert_eq!(RuleAgent.name(), "rule-v7");
    assert_eq!(LegacyAgent(8).name(), "rule-v8");
    let s = green_turn3_board();
    let legal = s.legal_actions();
    let before = RuleAgent.choose(&s, &legal);
    let v8 = LegacyAgent(8).choose(&s, &legal);
    assert!(legal.contains(&v8));
    // 版を戻し忘れていないか。
    assert_eq!(RuleAgent.choose(&s, &legal), before);
    // 同じ場面なら、同じ手を選ぶ（試合を種から再現できる）。
    assert_eq!(LegacyAgent(8).choose(&s, &legal), v8);
}

#[test]
fn rule_v9_is_a_separate_version_and_repeats_its_choice() {
    assert_eq!(LegacyAgent(9).name(), "rule-v9");
    let s = green_turn3_board();
    let legal = s.legal_actions();
    let (v7, v8) = (RuleAgent.choose(&s, &legal), LegacyAgent(8).choose(&s, &legal));
    let v9 = LegacyAgent(9).choose(&s, &legal);
    assert!(legal.contains(&v9));
    // 勝率モデルを使う設定が、前の版に残っていないか。
    assert_eq!(RuleAgent.choose(&s, &legal), v7);
    assert_eq!(LegacyAgent(8).choose(&s, &legal), v8);
    assert_eq!(LegacyAgent(9).choose(&s, &legal), v9);
}
