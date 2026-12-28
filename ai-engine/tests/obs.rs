//! 学習用の観測と、勝率モデルの特徴量が、そのプレイヤーに見えない情報を含んでいないかを確かめる。

use ua_engine::agent::{Agent, RandomAgent};
use ua_engine::engine::{Action, Area, CardId, Config, State};
use ua_engine::features::extract;
use ua_engine::obs::{observe, ACTION_DIM, GLOBAL_DIM, TOKEN_DIM};
use ua_engine::rng::Rng;

/// プレイヤー `p` の見えないカード（手札、山札、ライフ、見ている途中のカード）の中身を入れ替える。
/// 枚数は変えない。`with_hand` が false なら手札は入れ替えない（自分の手札は自分に見えるため）。
/// 山札で位置を知っているカードは動かさない。`with_hand` が false（自分のカード）なら自分が置いたもの、
/// true（相手のカード）なら両者に見える場所から置いたものだけを、知っているカードとして残す。
fn shuffle_hidden(s: &mut State, p: usize, with_hand: bool, seed: u64) {
    let keep = |s: &State, c: CardId| {
        let inst = &s.cards[c as usize];
        if with_hand { inst.public_in_deck } else { inst.known_in_deck }
    };
    let pl = &s.players[p];
    let old_deck: Vec<(CardId, bool)> = pl.deck.iter().map(|&c| (c, keep(s, c))).collect();
    let free_deck: Vec<CardId> = pl.deck.iter().copied().filter(|&c| !keep(s, c)).collect();
    let zones: Vec<(Area, usize)> = [
        (Area::Hand, if with_hand { pl.hand.len() } else { 0 }),
        (Area::Deck, free_deck.len()),
        (Area::Life, pl.life.len()),
        (Area::Looking, if with_hand { pl.looking.len() } else { 0 }),
    ]
    .into();
    let mut all: Vec<CardId> = Vec::new();
    if with_hand {
        all.extend(&pl.hand);
        all.extend(&pl.looking);
    }
    all.extend(&free_deck);
    all.extend(&pl.life);
    Rng::new(seed).shuffle(&mut all);
    let mut it = all.into_iter();
    for (area, n) in zones {
        let cards: Vec<CardId> = it.by_ref().take(n).collect();
        for &c in &cards {
            s.cards[c as usize].area = area;
        }
        let pl = &mut s.players[p];
        match area {
            Area::Hand if with_hand => pl.hand = cards.into(),
            Area::Deck => {
                let mut free = cards.into_iter();
                pl.deck = old_deck.iter().map(|&(c, kept)| if kept { c } else { free.next().unwrap() }).collect();
            }
            Area::Life => pl.life = cards.into(),
            Area::Looking if with_hand => pl.looking = cards.into(),
            _ => {}
        }
    }
    s.check_invariants().unwrap();
}

#[test]
fn observation_hides_what_the_player_cannot_see() {
    let checked = hides_with(ua_engine::db::default_pair(), 40);
    assert!(checked > 500, "確かめた場面が少なすぎます: {checked}");
}

/// 山札の上や下にカードを置く効果のあるデッキ（物語 黄と紫）でも確かめる。
/// 自分が置いたカードと、両者に見える場所から置いたカードは観測に入るので、そのカードは入れ替えない。
#[test]
fn observation_hides_what_the_player_cannot_see_with_deck_placing_effects() {
    use ua_engine::db::deck;
    let checked = hides_with([deck("yellow_nadeko"), deck("purple_hanekawa")], 30);
    assert!(checked > 300, "確かめた場面が少なすぎます: {checked}");
}

/// ランダム同士で `games` 試合し、7手ごとに両者の観測を確かめる。確かめた場面の数を返す。
fn hides_with(decks: [Vec<String>; 2], games: u64) -> usize {
    let mut checked = 0;
    for seed in 0..games {
        let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
        let mut agents = [RandomAgent(Rng::new(seed ^ 1)), RandomAgent(Rng::new(seed ^ 2))];
        let mut n = 0u64;
        while !s.is_over() {
            if n.is_multiple_of(7) {
                for p in 0..2u8 {
                    let base = observe(&s, p);
                    // 相手の手札・山札・ライフと、自分の山札・ライフの中身を変えても、観測は変わらない。
                    let mut t = s.clone();
                    shuffle_hidden(&mut t, 1 - p as usize, true, seed * 1000 + n);
                    shuffle_hidden(&mut t, p as usize, false, seed * 1000 + n + 1);
                    assert_eq!(base, observe(&t, p), "seed {seed} 手 {n}: 見えないカードで観測が変わった");
                    // 勝率モデルの特徴量も同じ。
                    assert_eq!(extract(&s, p), extract(&t, p), "seed {seed} 手 {n}: 見えないカードで特徴量が変わった");
                    checked += 1;
                }
            }
            let legal = s.legal_actions();
            let who = s.decision.player().unwrap_or(s.active) as usize;
            let a = agents[who].choose(&s, &legal);
            s.step(&a).unwrap();
            n += 1;
        }
    }
    checked
}

/// 相手が決める場面では、場面の種類と細かい中身（選ぶ枚数や目的）を観測に入れない。
/// カードを選ぶ場面は候補があるときだけ作られるので、入れると相手の手札や山札の上が分かってしまう。
#[test]
fn observation_hides_the_opponents_decision_details() {
    let decks = ua_engine::db::default_pair();
    let mut checked = 0;
    for seed in 0..100u64 {
        let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
        let mut agents = [RandomAgent(Rng::new(seed ^ 3)), RandomAgent(Rng::new(seed ^ 4))];
        while !s.is_over() {
            if let Some(d) = s.decision.player() {
                let g = observe(&s, 1 - d).globals;
                assert!(g[8..24].iter().all(|&x| x == 0.0), "seed {seed}: 相手の場面の種類が見えている");
                assert!(g[46..69].iter().all(|&x| x == 0.0), "seed {seed}: 相手の場面の中身が見えている");
                assert_eq!(g[24], 0.0);
                assert_eq!(g[69], 1.0);
                let mine = observe(&s, d).globals;
                assert_eq!(mine[8..24].iter().sum::<f32>(), 1.0);
                assert_eq!(mine[69], 0.0);
                checked += 1;
            }
            let legal = s.legal_actions();
            let who = s.decision.player().unwrap_or(s.active) as usize;
            let a = agents[who].choose(&s, &legal);
            s.step(&a).unwrap();
        }
    }
    assert!(checked > 1000, "確かめた場面が少なすぎます: {checked}");
}

#[test]
fn every_legal_action_has_features_and_points_at_visible_cards() {
    let decks = ua_engine::db::default_pair();
    for seed in 0..20u64 {
        let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
        let mut agent = RandomAgent(Rng::new(seed));
        while !s.is_over() {
            let legal = s.legal_actions();
            let who = s.decision.player().unwrap_or(s.active);
            let o = observe(&s, who);
            assert_eq!(o.globals.len(), GLOBAL_DIM);
            assert!(o.tokens.iter().all(|t| t.len() == TOKEN_DIM));
            assert_eq!(o.actions.len(), legal.len(), "行動の特徴の数が選べる行動の数と違う");
            for (a, f) in legal.iter().zip(&o.actions) {
                assert_eq!(f.len(), ACTION_DIM);
                let needs_card = matches!(
                    a,
                    Action::ToggleMove { .. }
                        | Action::Play { .. }
                        | Action::Raid { .. }
                        | Action::UseEvent { .. }
                        | Action::Activate { .. }
                        | Action::Attack { .. }
                        | Action::Block { .. }
                        | Action::Select { .. }
                        | Action::UseTrigger { .. }
                        | Action::SkipTrigger { .. }
                        | Action::Remove { .. }
                );
                if needs_card {
                    assert!(f[1] >= 0 && (f[1] as usize) < o.tokens.len(), "{a:?} の指すカードが観測にない");
                }
                if let Action::Raid { .. } = a {
                    assert!(f[2] >= 0, "{a:?} の重ねる先が観測にない");
                }
                if let Action::PickLife { .. } = a {
                    assert!(f[5] >= 0, "ライフの何枚目かが分からない");
                }
            }
            // 決める番でないプレイヤーには、行動の特徴を渡さない。
            assert!(observe(&s, 1 - who).actions.is_empty());
            let a = agent.choose(&s, &legal);
            s.step(&a).unwrap();
        }
    }
}
