//! カードデータを1回だけ読み込んで、試合中ずっと使えるようにする。

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::card::{Card, CardFile};

/// 読み込んだカードデータ。
#[derive(Debug)]
pub struct CardDb {
    pub cards: Vec<Card>,
    by_no: HashMap<String, usize>,
}

impl CardDb {
    /// カード番号からカードを探す。
    pub fn get(&self, no: &str) -> Option<&Card> {
        self.by_no.get(no).map(|&i| &self.cards[i])
    }
}

static DB: OnceLock<CardDb> = OnceLock::new();

/// 埋め込んだ `data/cards.json` を読み込む（2回目以降は読み込み済みのものを返す）。
pub fn card_db() -> &'static CardDb {
    DB.get_or_init(|| {
        let file: CardFile = crate::parse_embedded("cards.json", crate::data::CARDS_JSON)
            .unwrap_or_else(|e| panic!("{e}"));
        let by_no = file.cards.iter().enumerate().map(|(i, c)| (c.no.clone(), i)).collect();
        CardDb { cards: file.cards, by_no }
    })
}

/// これまでの試合やテストで使ってきた2デッキ（デッキ1、デッキ2の順）。
pub const DEFAULT_PAIR: [&str; 2] = ["green_vodka_scarlet", "yellow_oguri_tamamo"];

/// 名前でデッキを探す（カード50枚の番号の並び）。
pub fn deck(name: &str) -> Vec<String> {
    decks().into_iter().find(|d| d.0 == name).unwrap_or_else(|| panic!("デッキ {name} が decks.json にありません")).1
}

/// これまでの2デッキ（`DEFAULT_PAIR`）。
pub fn default_pair() -> [Vec<String>; 2] {
    [deck(DEFAULT_PAIR[0]), deck(DEFAULT_PAIR[1])]
}

/// カード50枚の番号の並びが、decks.json のどのデッキと同じか（並び順は問わない）。
pub fn deck_key(cards: &[String]) -> Option<&'static str> {
    static SORTED: OnceLock<Vec<(String, Vec<String>)>> = OnceLock::new();
    let all = SORTED.get_or_init(|| {
        decks()
            .into_iter()
            .map(|(name, mut list)| {
                list.sort();
                (name, list)
            })
            .collect()
    });
    let mut mine = cards.to_vec();
    mine.sort();
    all.iter().find(|(_, list)| *list == mine).map(|(name, _)| name.as_str())
}

/// 埋め込んだ `data/decks.json` のデッキすべてを、名前の順に、カード50枚の番号の並びとして返す。
pub fn decks() -> Vec<(String, Vec<String>)> {
    let value: serde_json::Value = crate::parse_embedded("decks.json", crate::data::DECKS_JSON)
        .unwrap_or_else(|e| panic!("{e}"));
    let mut out = Vec::new();
    for (name, list) in value.as_object().expect("decks.json はオブジェクト") {
        let Some(list) = list.as_object() else { continue };
        let mut cards = Vec::new();
        for (no, n) in list {
            for _ in 0..n.as_u64().unwrap_or(0) {
                cards.push(no.clone());
            }
        }
        out.push((name.clone(), cards));
    }
    out
}
