//! 対戦ログを残した試合を、ログの種（seed）と行動の列だけから再生して、同じ結果になるかを確かめる。

use ua_engine::engine::{Action, Config, EndReason, State};
use ua_engine::log::{replay, Recorder};
use ua_engine::rng::Rng;

#[test]
fn logged_games_replay_to_the_same_result() {
    let decks = ua_engine::db::default_pair();
    let names = ua_engine::db::DEFAULT_PAIR.map(String::from);
    for seed in 0..40u64 {
        let first = (seed % 2) as u8;
        let mut rng = Rng::new(seed ^ 0xA5A5_5A5A);
        let mut s = State::new_game([&decks[0], &decks[1]], first, Config::default(), seed);
        let mut rec = Recorder::new(&s, seed, names.clone(), ["random".into(), "random".into()]);
        while !s.is_over() {
            let legal = s.legal_actions();
            let a = legal[rng.below(legal.len())].clone();
            rec.before(&s, legal.len(), &a, None);
            s.step(&a).unwrap();
            rec.after(&s);
        }
        let log = rec.finish(&s);

        // JSON にして読み戻し、行動の列だけで再生する。
        let json: serde_json::Value = serde_json::from_str(&serde_json::to_string(&log).unwrap()).unwrap();
        let actions: Vec<Action> = json["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| serde_json::from_value(a["a"].clone()).unwrap())
            .collect();
        let r = replay([&decks[0], &decks[1]], json["first"].as_u64().unwrap() as u8, json["seed"].as_u64().unwrap(), &actions)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));

        assert!(r.is_over(), "seed {seed}: 再生しても試合が終わりません");
        assert_eq!(r.winner, s.winner, "seed {seed}: 勝者");
        assert_eq!(r.turn, s.turn, "seed {seed}: ターン数");
        for p in 0..2 {
            assert_eq!(r.players[p].hand, s.players[p].hand, "seed {seed}: 手札");
            assert_eq!(r.players[p].life, s.players[p].life, "seed {seed}: ライフ");
            assert_eq!(r.players[p].trash, s.players[p].trash, "seed {seed}: 場外");
        }

        // ログの中身がそろっているか。
        assert_eq!(log.turns, s.turn);
        assert_eq!(log.life_track.last().copied(), Some([s.players[0].life.len() as u8, s.players[1].life.len() as u8]));
        // 山札切れで負けたターンは、行動を選ぶ前に終わるので記録がない。
        let played_turns = if s.end_reason == Some(EndReason::DeckOut) { s.turn - 1 } else { s.turn };
        assert_eq!(log.turn_log.len() as u32, played_turns, "seed {seed}: ターンの記録の数");
        assert_eq!(log.mulligan.iter().filter(|m| m.hand.len() == 7).count(), 2, "seed {seed}: マリガン後の手札");
        let attacks: usize = log.turn_log.iter().map(|t| t.attacks.len()).sum();
        let attack_actions = log.actions.iter().filter(|a| matches!(a.a, Action::Attack { .. })).count();
        assert_eq!(attacks, attack_actions, "seed {seed}: アタックの記録の数");
    }
}
