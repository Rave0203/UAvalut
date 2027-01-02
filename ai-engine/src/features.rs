//! 勝率モデルに渡す盤面の数字の並び（特徴量）。
//!
//! 説明は docs/value-model.md。要点は次のとおり。
//! - `extract(s, me)` が、`me` から見た盤面を数字の並びにする。並びの意味は `names()` で分かる。
//! - 使うのは `me` に見える情報だけ。相手の手札、両者の山札とライフの中身は読まない（枚数だけ使う）。
//! - 前半の `base_len()` 個は盤面全体の数字、後半はカードの種類ごとの枚数。
//!   カードの列は `data/decks.json` のデッキに入っているカードだけで作り、名前にはカード番号を使う。

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::card::{Card, Keyword};
use crate::engine::{CardId, Phase, State};
use crate::eval::{self, Weights};

/// 盤面全体の数字の名前。`extract` が入れる順と同じ。
/// `my_` は自分、`opp_` は相手。
const BASE_NAMES: &[&str] = &[
    // 試合の進み
    "turn",
    "is_first",
    "my_turn",
    "before_attack",
    "my_turns",
    "opp_turns",
    // デッキの種類（`deck_names()` の何番目か。どれでもなければ -1）
    "my_deck",
    "opp_deck",
    // 枚数とAP
    "my_life",
    "opp_life",
    "my_hand",
    "opp_hand",
    "my_deck_count",
    "opp_deck_count",
    "my_trash",
    "opp_trash",
    "my_removed",
    "opp_removed",
    "my_energy_cards",
    "opp_energy_cards",
    "my_energy",
    "opp_energy",
    "my_ap_active",
    "opp_ap_active",
    // フロントL
    "my_front",
    "opp_front",
    "my_front_active",
    "opp_front_active",
    "my_front_frozen",
    "opp_front_frozen",
    "my_front_raided",
    "opp_front_raided",
    "my_front_bp_sum",
    "opp_front_bp_sum",
    "my_front_bp_max",
    "opp_front_bp_max",
    "my_lingering",
    "opp_lingering",
    // 手作りの点数の部品（src/eval.rs）
    "attack_now",
    "impact_now",
    "attack_next",
    "opp_attack_next",
    "snipers",
    "energy_to_goal",
    "nadeko8_ready",
    "hand_score",
];

/// カードの枚数を数える場所。列の名前の頭に付ける。
const ZONES: [&str; 7] = ["my_hand", "my_front", "my_energy", "my_trash", "opp_front", "opp_energy", "opp_trash"];

/// 列の名前と、カードの種類から列を引く表。
struct Layout {
    names: Vec<String>,
    decks: Vec<String>,
    /// カードデータの場所（アドレス）→ カードの列の何番目か。
    column: HashMap<usize, usize>,
    kinds: usize,
}

fn layout() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| {
        let db = crate::db::card_db();
        let all = crate::db::decks();
        // カード番号の順に並べる。カードデータの並びが変わっても、列の並びは変わらない。
        let mut cards: Vec<&'static Card> =
            all.iter().flat_map(|(_, list)| list).map(|no| db.get(no).unwrap_or_else(|| panic!("{no} がカードデータにありません"))).collect();
        cards.sort_by(|a, b| a.no.cmp(&b.no));
        cards.dedup_by(|a, b| a.no == b.no);
        let mut names: Vec<String> = BASE_NAMES.iter().map(|n| n.to_string()).collect();
        for zone in ZONES {
            names.extend(cards.iter().map(|c| format!("{zone}:{}", c.no)));
        }
        Layout {
            names,
            decks: all.into_iter().map(|d| d.0).collect(),
            column: cards.iter().enumerate().map(|(i, c)| (std::ptr::from_ref::<Card>(c) as usize, i)).collect(),
            kinds: cards.len(),
        }
    })
}

/// 特徴量の名前。`extract` の並びと同じ。
pub fn names() -> &'static [String] {
    &layout().names
}

/// 盤面全体の数字の個数。これより後ろの列は、カードの種類ごとの枚数。
pub fn base_len() -> usize {
    BASE_NAMES.len()
}

/// `my_deck` と `opp_deck` の番号が指すデッキの名前。
pub fn deck_names() -> &'static [String] {
    &layout().decks
}

/// `me` から見た盤面を数字の並びにする。試合が終わった盤面には使わない（勝ち負けが決まっているため）。
pub fn extract(s: &State, me: u8) -> Vec<f32> {
    let lay = layout();
    let opp = 1 - me;
    let pl = [&s.players[me as usize], &s.players[opp as usize]];
    let card = |c: CardId| &s.cards[c as usize];
    let mut v: Vec<f32> = Vec::with_capacity(lay.names.len());

    let before_attack = matches!(s.phase, Phase::Start | Phase::Move | Phase::Main);
    v.push(s.turn as f32);
    v.push((s.first == me) as u8 as f32);
    v.push((s.active == me) as u8 as f32);
    v.push(before_attack as u8 as f32);
    v.extend(pl.map(|p| p.turns as f32));
    v.extend(pl.map(|p| p.deck_key.and_then(|k| lay.decks.iter().position(|d| d == k)).map_or(-1.0, |i| i as f32)));

    // 相手の手札・山札・ライフは枚数だけ使う。
    v.extend(pl.map(|p| p.life.len() as f32));
    v.extend(pl.map(|p| p.hand.len() as f32));
    v.extend(pl.map(|p| p.deck.len() as f32));
    v.extend(pl.map(|p| p.trash.len() as f32));
    v.extend(pl.map(|p| p.removed.len() as f32));
    v.extend(pl.map(|p| p.energy.len() as f32));
    // 発生エナジーは、場に見えているカードの色で数える。
    v.extend([me, opp].map(|p| {
        let q = &s.players[p as usize];
        q.front.iter().chain(&q.energy).next().map_or(0.0, |&c| s.energy(p, card(c).def.color) as f32)
    }));
    v.extend(pl.map(|p| p.ap_active as f32));

    let count = |f: &dyn Fn(CardId) -> bool| pl.map(|p| p.front.iter().filter(|&&c| f(c)).count() as f32);
    v.extend(count(&|_| true));
    v.extend(count(&|c| !card(c).rested));
    v.extend(count(&|c| card(c).frozen));
    v.extend(count(&|c| s.is_raided(c)));
    v.extend(pl.map(|p| p.front.iter().map(|&c| s.bp(c) as f32 / 1000.0).sum::<f32>()));
    v.extend(pl.map(|p| p.front.iter().map(|&c| s.bp(c) as f32 / 1000.0).fold(0.0, f32::max)));
    v.extend(pl.map(|p| p.front.iter().map(|&c| eval::lingering(s, c)).sum::<f32>()));

    // 手作りの点数と同じ数え方（`eval::score`）。
    let active = |p: usize| -> Vec<CardId> { pl[p].front.iter().copied().filter(|&c| !card(c).rested).collect() };
    let next = |p: usize| -> Vec<CardId> { pl[p].front.iter().copied().filter(|&c| !card(c).frozen).collect() };
    let (mut now, mut impact, mut snipers) = (0, 0, 0);
    if s.active == me && before_attack {
        let att = active(0);
        (now, impact) = eval::effective_attacks(s, &att, &active(1));
        snipers = att.iter().filter(|&&c| s.has_keyword(c, Keyword::Snipe) && pl[1].front.iter().any(|&o| s.bp(c) >= s.bp(o))).count();
    }
    let (mine, theirs) = (next(0), next(1));
    let goal = crate::agent::energy_goal(s, me);
    let ready = crate::agent::nadeko8_ready(s, me);
    let my_energy = v[BASE_NAMES.iter().position(|n| *n == "my_energy").expect("列の名前")];
    v.push(now as f32);
    v.push(impact as f32);
    v.push(eval::effective_attacks(s, &mine, &pl[1].front).0 as f32);
    v.push(eval::effective_attacks(s, &theirs, &mine).0 as f32);
    v.push(snipers as f32);
    v.push((goal as f32 - my_energy).max(0.0));
    v.push(ready);
    v.push(eval::score(s, me, &Weights::default(), goal) + ready);
    debug_assert_eq!(v.len(), BASE_NAMES.len());

    v.resize(lay.names.len(), 0.0);
    // 並びは `ZONES` と同じ。相手の手札は見えないので数えない。
    let zones = [&pl[0].hand, &pl[0].front, &pl[0].energy, &pl[0].trash, &pl[1].front, &pl[1].energy, &pl[1].trash];
    for (z, cards) in zones.into_iter().enumerate() {
        for &c in cards.iter() {
            // decks.json のデッキにないカードには列がないので、数えない。
            if let Some(&i) = lay.column.get(&(std::ptr::from_ref::<Card>(card(c).def) as usize)) {
                v[BASE_NAMES.len() + z * lay.kinds + i] += 1.0;
            }
        }
    }
    v
}
