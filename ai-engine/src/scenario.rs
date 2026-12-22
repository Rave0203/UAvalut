//! テストケースの setup から盤面を作る。

use std::collections::HashMap;

use crate::engine::{Area, CardId, Config, State};
use crate::testcase::{CardSetup, Setup};

/// 盤面を埋めるための、効果のないカード（088）。
const FILLER: &str = "UA59BT/UPD-1-088";

/// setup から盤面を作り、`as` の名前とカード番号の対応を返す。まだフェイズは始めない。
pub fn build(setup: &Setup, config: Config) -> (State, HashMap<String, CardId>) {
    let mut s = State::empty(crate::db::card_db(), config, 1);
    let mut names = HashMap::new();
    s.active = setup.active;
    s.first = 1 - setup.active;
    // 3ターン目以降として扱う（APカードは3枚まで増えている）。
    s.turn = 5;
    for (p, ps) in setup.players.iter().enumerate() {
        let p = p as u8;
        s.players[p as usize].turns = 3;
        let mut add = |s: &mut State, list: &[CardSetup], area: Area| {
            for cs in list {
                let id = s.add_card(&cs.card, p, area);
                if let Some(state) = cs.state {
                    s.cards[id as usize].rested = state == crate::card::CardState::Rest;
                }
                if let Some(under) = &cs.raided_on {
                    let u = s.add_card(under, p, Area::Stack);
                    s.players[p as usize].stack.retain(|&x| x != u);
                    s.cards[u as usize].area = Area::Under;
                    s.cards[id as usize].under.push(u);
                }
                s.cards[id as usize].grants = cs.grant.clone().into();
                if let Some(alias) = &cs.alias {
                    names.insert(alias.clone(), id);
                }
            }
        };
        add(&mut s, &ps.hand, Area::Hand);
        add(&mut s, &ps.front, Area::Front);
        add(&mut s, &ps.energy, Area::Energy);
        add(&mut s, &ps.trash, Area::Trash);
        add(&mut s, &ps.removed, Area::Removed);
        add(&mut s, &ps.life, Area::Life);
        for _ in 0..ps.life_fill.unwrap_or(0) {
            s.add_card(FILLER, p, Area::Life);
        }
        // 山札は「上から順」なので、下から積む。
        for _ in 0..ps.deck_fill.unwrap_or(20) {
            s.add_card(FILLER, p, Area::Deck);
        }
        let mut deck: Vec<&CardSetup> = ps.deck.iter().collect();
        deck.reverse();
        let deck: Vec<CardSetup> = deck.into_iter().map(clone_setup).collect();
        add(&mut s, &deck, Area::Deck);
        let (total, active) = ps.ap.as_ref().map_or((3, 3), |a| (a.total, a.active));
        s.players[p as usize].ap_total = total;
        s.players[p as usize].ap_active = active;
    }
    (s, names)
}

fn clone_setup(c: &CardSetup) -> CardSetup {
    CardSetup {
        card: c.card.clone(),
        alias: c.alias.clone(),
        state: c.state,
        raided_on: c.raided_on.clone(),
        grant: c.grant.clone(),
    }
}
