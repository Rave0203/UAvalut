//! ランダムに行動を選ぶ試合を何回か動かし、止まらずに最後まで進むことと、盤面が壊れないことを確かめる。

use ua_engine::engine::{Config, State};
use ua_engine::rng::Rng;

#[test]
fn random_games_finish_without_breaking_the_board() {
    let decks = ua_engine::db::decks();
    for seed in 0..300u64 {
        let mut rng = Rng::new(seed);
        let mut s = State::new_game([&decks[0].1, &decks[1].1], (seed % 2) as u8, Config::default(), seed);
        let mut n = 0;
        while !s.is_over() {
            let legal = s.legal_actions();
            assert!(!legal.is_empty(), "seed {seed}: 選べる行動がありません（場面 {}）", s.decision.kind());
            let a = legal[rng.below(legal.len())].clone();
            s.step(&a).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            s.check_invariants().unwrap_or_else(|e| panic!("seed {seed} 手{n}: {e}"));
            n += 1;
            assert!(n < 100_000, "seed {seed}: 手数が多すぎます");
        }
    }
}
