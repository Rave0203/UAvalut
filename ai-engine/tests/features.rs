//! 勝率モデルの特徴量が、名前どおりの数字になっているかを確かめる。

use ua_engine::agent::{Agent, LegacyAgent};
use ua_engine::engine::{Config, Decision, State};
use ua_engine::features::{base_len, deck_names, extract, names};

#[test]
fn names_are_unique_and_match_the_length() {
    let mut sorted = names().to_vec();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), names().len(), "同じ名前の列がある");
    let decks = [ua_engine::db::deck("purple_hanekawa"), ua_engine::db::deck("yellow_nadeko")];
    let s = State::new_game([&decks[0], &decks[1]], 0, Config::default(), 1);
    assert_eq!(extract(&s, 0).len(), names().len());
}

#[test]
fn values_match_the_board() {
    let keys = ["purple_hanekawa", "yellow_nadeko"];
    let decks = keys.map(ua_engine::db::deck);
    let mut s = State::new_game([&decks[0], &decks[1]], 0, Config::default(), 1);
    let mut npc = LegacyAgent(6);
    let at = |v: &[f32], name: &str| v[names().iter().position(|n| n == name).unwrap_or_else(|| panic!("{name} の列がない"))];
    let mut checked = 0;
    while !s.is_over() {
        if matches!(s.decision, Decision::Main { .. }) {
            for me in 0..2usize {
                let (mine, opp) = (&s.players[me], &s.players[1 - me]);
                let v = extract(&s, me as u8);
                assert_eq!(deck_names()[at(&v, "my_deck") as usize], keys[me]);
                assert_eq!(deck_names()[at(&v, "opp_deck") as usize], keys[1 - me]);
                assert_eq!(at(&v, "my_turn"), (s.active as usize == me) as u8 as f32);
                assert_eq!(at(&v, "my_life"), mine.life.len() as f32);
                assert_eq!(at(&v, "opp_life"), opp.life.len() as f32);
                assert_eq!(at(&v, "opp_hand"), opp.hand.len() as f32);
                assert_eq!(at(&v, "my_ap_active"), mine.ap_active as f32);
                // 相手のターンは、このターンのアタックを数えない。
                if s.active as usize != me {
                    assert_eq!(at(&v, "attack_now"), 0.0);
                }
                // カードの列を場所ごとに足すと、その場所の枚数になる。
                let sum = |zone: &str| -> f32 {
                    names().iter().zip(&v).skip(base_len()).filter(|(n, _)| n.starts_with(&format!("{zone}:"))).map(|(_, x)| x).sum()
                };
                for (zone, n) in [
                    ("my_hand", mine.hand.len()),
                    ("my_front", mine.front.len()),
                    ("my_energy", mine.energy.len()),
                    ("my_trash", mine.trash.len()),
                    ("opp_front", opp.front.len()),
                    ("opp_energy", opp.energy.len()),
                    ("opp_trash", opp.trash.len()),
                ] {
                    assert_eq!(sum(zone), n as f32, "{zone}");
                }
                checked += 1;
            }
        }
        let a = npc.choose(&s, &s.legal_actions());
        s.step(&a).unwrap();
    }
    assert!(checked > 20, "確かめた場面が少なすぎます: {checked}");
}
