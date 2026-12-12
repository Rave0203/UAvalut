//! ランダムに行動を選ぶ試合を何回か動かし、止まらずに最後まで進むことと、盤面が壊れないことを確かめる。
//! decks.json のすべてのデッキの組み合わせで行う。

use ua_engine::engine::{Config, State};
use ua_engine::rng::Rng;

fn play_random(decks: [&[String]; 2], seed: u64, label: &str) {
    let mut rng = Rng::new(seed);
    let mut s = State::new_game(decks, (seed % 2) as u8, Config::default(), seed);
    let mut n = 0;
    while !s.is_over() {
        let legal = s.legal_actions();
        assert!(!legal.is_empty(), "{label} seed {seed}: 選べる行動がありません（場面 {}）", s.decision.kind());
        let a = legal[rng.below(legal.len())].clone();
        s.step(&a).unwrap_or_else(|e| panic!("{label} seed {seed}: {e}"));
        s.check_invariants().unwrap_or_else(|e| panic!("{label} seed {seed} 手{n}: {e}"));
        n += 1;
        assert!(n < 100_000, "{label} seed {seed}: 手数が多すぎます");
    }
}

#[test]
fn random_games_finish_without_breaking_the_board() {
    let decks = ua_engine::db::default_pair();
    for seed in 0..300u64 {
        play_random([&decks[0], &decks[1]], seed, "既定の2デッキ");
    }
}

#[test]
fn random_games_with_every_pair_of_decks() {
    let decks = ua_engine::db::decks();
    for (i, a) in decks.iter().enumerate() {
        for b in &decks[i..] {
            let label = format!("{} 対 {}", a.0, b.0);
            for seed in 0..40u64 {
                play_random([&a.1, &b.1], seed, &label);
            }
        }
    }
}
