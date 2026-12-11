//! 手を選ぶ部品（エージェント）。
//!
//! - `RandomAgent`: 選べる行動からランダムに1つ選ぶ
//! - `RuleAgent`: 決まった考え方（ルール）で選ぶNPC。考え方は docs/npc.md
//!
//! どちらも `choose(state, legal)` で、`legal`（選べる行動の一覧）から1つ返す。

use crate::card::{Act, CardType, Color, Line};
use crate::engine::{Action, CardId, Decision, OptionFor, SelectFor, State, TrigMode, YesNoFor, LINE_MAX};
use crate::rng::Rng;

/// 手を選ぶ部品。
pub trait Agent {
    fn name(&self) -> String;
    fn choose(&mut self, s: &State, legal: &[Action]) -> Action;
}

/// ランダムに選ぶ。
pub struct RandomAgent(pub Rng);

impl Agent for RandomAgent {
    fn name(&self) -> String {
        "random".into()
    }
    fn choose(&mut self, _s: &State, legal: &[Action]) -> Action {
        legal[self.0.below(legal.len())].clone()
    }
}

/// 決まった考え方で選ぶNPC。
#[derive(Default)]
pub struct RuleAgent;

/// エナジーをこの数までそろえる（2デッキとも必要エナジーの最大は4）。
const ENERGY_GOAL: u32 = 4;

impl Agent for RuleAgent {
    fn name(&self) -> String {
        "rule-v1".into()
    }

    fn choose(&mut self, s: &State, legal: &[Action]) -> Action {
        let pick = self.decide(s, legal);
        match pick {
            Some(a) if legal.contains(&a) => a,
            _ => legal[0].clone(),
        }
    }
}

/// 手札や山札のカードの「残しておきたさ」。捨てるときは低いものから捨てる。
fn keep_value(s: &State, id: CardId) -> i32 {
    let def = s.cards[id as usize].def;
    let mut v = def.req as i32 * 10 + def.bp.unwrap_or(0) as i32 / 1000;
    if def.raid.is_some() {
        v += 20;
    }
    if def.card_type == CardType::Event {
        v += 15;
    }
    v
}

impl RuleAgent {
    fn me(s: &State) -> u8 {
        s.decision.player().unwrap_or(s.active)
    }

    /// 自分のデッキの色（エナジーLの判定に使う）。
    fn color(s: &State, p: u8) -> Color {
        let pl = &s.players[p as usize];
        pl.hand
            .iter()
            .chain(&pl.deck)
            .chain(&pl.front)
            .chain(&pl.energy)
            .map(|&c| s.cards[c as usize].def.color)
            .next()
            .unwrap_or(Color::Yellow)
    }

    /// `without` をエナジーLから抜いたときのエナジーの数。
    fn energy_without(s: &State, p: u8, without: &[CardId]) -> u32 {
        let color = Self::color(s, p);
        let mut e = s.energy(p, color) as i64;
        for &c in without {
            if s.cards[c as usize].area == crate::engine::Area::Energy {
                let def = s.cards[c as usize].def;
                if def.color == color {
                    e -= def.gen.unwrap_or(0) as i64;
                }
            }
        }
        e.max(0) as u32
    }

    /// エナジーLからフロントLへ動かすキャラを、1枚ずつ決める（移動フェイズと 006）。
    /// エナジーが目標を下回らず、フロントLに空きがある範囲で、BPの高い順。
    fn next_move(s: &State, p: u8, selected: &[CardId], legal_cands: &[CardId]) -> Option<CardId> {
        let pl = &s.players[p as usize];
        let to_front = selected.iter().filter(|c| pl.energy.contains(c)).count();
        if pl.front.len() + to_front >= LINE_MAX {
            return None;
        }
        let mut cands: Vec<CardId> =
            legal_cands.iter().copied().filter(|c| pl.energy.contains(c) && !selected.contains(c)).collect();
        cands.sort_by_key(|&c| -s.bp(c));
        for c in cands {
            let mut after = selected.to_vec();
            after.push(c);
            if Self::energy_without(s, p, &after) >= ENERGY_GOAL {
                return Some(c);
            }
        }
        None
    }

    fn decide(&mut self, s: &State, legal: &[Action]) -> Option<Action> {
        let me = Self::me(s);
        let pl = &s.players[me as usize];
        match &s.decision {
            Decision::Halt => Some(Action::Continue),
            Decision::Mulligan { .. } => {
                // 序盤に出せる（必要エナジー1以下の）キャラが2枚未満なら引き直す。
                let cheap = pl
                    .hand
                    .iter()
                    .filter(|&&c| {
                        let d = s.cards[c as usize].def;
                        d.card_type == CardType::Character && d.req <= 1
                    })
                    .count();
                Some(Action::Mulligan { redraw: cheap < 2 })
            }
            Decision::ExtraDraw { .. } => Some(Action::ExtraDraw { use_it: pl.ap_total >= 3 && pl.hand.len() <= 5 }),
            Decision::Move { selected, .. } => {
                let cands: Vec<CardId> = legal
                    .iter()
                    .filter_map(|a| if let Action::ToggleMove { card } = a { Some(*card) } else { None })
                    .collect();
                Some(match Self::next_move(s, me, selected, &cands) {
                    Some(card) => Action::ToggleMove { card },
                    None => Action::ConfirmMoves,
                })
            }
            Decision::Main { .. } => {
                let best = legal.iter().map(|a| (Self::main_score(s, me, a), a)).max_by_key(|(sc, _)| *sc);
                match best {
                    Some((sc, a)) if sc > 0 => Some(a.clone()),
                    _ => Some(Action::EndMain),
                }
            }
            Decision::Attack { .. } => {
                // アタックしても自分のキャラは退場しないので、アクティブなキャラは全員アタックする。BPの高い順。
                legal
                    .iter()
                    .filter(|a| matches!(a, Action::Attack { .. }))
                    .max_by_key(|a| if let Action::Attack { card } = a { s.bp(*card) } else { 0 })
                    .cloned()
                    .or(Some(Action::EndAttack))
            }
            Decision::Block { attacker, .. } => {
                let abp = s.bp(*attacker);
                let blockers: Vec<CardId> = legal
                    .iter()
                    .filter_map(|a| if let Action::Block { card } = a { Some(*card) } else { None })
                    .collect();
                // 負けずに止められるなら、止められる中で一番BPの低いキャラで。
                if let Some(&b) = blockers.iter().filter(|&&b| s.bp(b) > abp).min_by_key(|&&b| s.bp(b)) {
                    return Some(Action::Block { card: b });
                }
                // ライフが少ないときは、一番BPの低いキャラで受ける。
                if pl.life.len() <= 2 {
                    if let Some(&b) = blockers.iter().min_by_key(|&&b| s.bp(b)) {
                        return Some(Action::Block { card: b });
                    }
                }
                Some(Action::NoBlock)
            }
            Decision::TriggerCheck { .. } => {
                // トリガーは使う。【レイド】はレイドを優先する。
                legal
                    .iter()
                    .find(|a| matches!(a, Action::UseTrigger { mode: TrigMode::Raid, .. }))
                    .or_else(|| legal.iter().find(|a| matches!(a, Action::UseTrigger { .. })))
                    .cloned()
            }
            Decision::Select { cands, chosen, min, max, purpose, .. } => {
                Self::select(s, me, cands, chosen, *min, *max, purpose)
            }
            Decision::YesNo { purpose, .. } => Some(match purpose {
                YesNoFor::May { .. } => Action::Yes,
                YesNoFor::RaidToFront { .. } => {
                    if pl.front.len() < LINE_MAX {
                        Action::Yes
                    } else {
                        Action::No
                    }
                }
            }),
            Decision::Choice { n, purpose, .. } => Some(Action::ChooseOption {
                index: match purpose {
                    OptionFor::Instead { .. } => 1,
                    OptionFor::ActivateAp { .. } => n - 1,
                    OptionFor::PlaceLine { .. } => {
                        let color = Self::color(s, me);
                        if pl.energy.len() < LINE_MAX && s.energy(me, color) < ENERGY_GOAL {
                            1
                        } else {
                            0
                        }
                    }
                },
            }),
            Decision::Remove { cands, .. } => cands.iter().min_by_key(|&&c| s.bp(c)).map(|&card| Action::Remove { card }),
            _ => None,
        }
    }

    /// メインフェイズの行動の点数。一番高いものを選び、0以下ならメインフェイズを終える。
    fn main_score(s: &State, me: u8, a: &Action) -> i32 {
        let pl = &s.players[me as usize];
        let opp = &s.players[1 - me as usize];
        let color = Self::color(s, me);
        let energy = s.energy(me, color);
        match *a {
            Action::Raid { card, .. } => 100 + s.cards[card as usize].def.bp.unwrap_or(0) as i32 / 100,
            Action::UseEvent { card } => {
                let def = s.cards[card as usize].def;
                let ko_target = opp.front.iter().any(|&c| s.bp(c) >= 3000);
                match def.no.as_str() {
                    // 相手のキャラを退場・レストにするイベント
                    "UA59BT/UPD-1-031" | "UA59BT/UPD-1-098" => {
                        if ko_target {
                            80
                        } else {
                            -1
                        }
                    }
                    // APカードをアクティブにするイベント: レストのAPがあり、ほかに出せるカードがあるとき
                    "UA59BT/UPD-1-029" | "UA59BT/UPD-1-099" => {
                        if pl.ap_total - pl.ap_active >= 2 && pl.hand.len() >= 3 {
                            30
                        } else {
                            -1
                        }
                    }
                    // ロード・オブ・ウオッカ: 手札にレイドできるカードがあるとき
                    "UA59BT/UPD-1-100" => {
                        let raider = pl.hand.iter().any(|&c| c != card && !s.raid_targets(me, c).is_empty());
                        if raider && pl.ap_active >= 2 {
                            90
                        } else {
                            -1
                        }
                    }
                    _ => 10,
                }
            }
            Action::Play { card, line } => {
                let def = s.cards[card as usize].def;
                let full = s.line(me, line).len() >= LINE_MAX;
                if full {
                    return -1;
                }
                match line {
                    Line::Energy if energy < ENERGY_GOAL => 50 + def.gen.unwrap_or(0) as i32 * 10 - def.bp.unwrap_or(0) as i32 / 1000,
                    Line::Energy => -1,
                    Line::Front => 40 + def.bp.unwrap_or(0) as i32 / 500,
                }
            }
            Action::Activate { .. } => -1,
            _ => 0,
        }
    }

    fn select(
        s: &State,
        me: u8,
        cands: &[CardId],
        chosen: &[CardId],
        min: u8,
        max: u8,
        purpose: &SelectFor,
    ) -> Option<Action> {
        let done = chosen.len() >= min as usize;
        let full = chosen.len() >= max as usize;
        let rest: Vec<CardId> = cands.iter().copied().filter(|c| !chosen.contains(c)).collect();
        let take = |c: Option<CardId>| -> Option<Action> {
            match c {
                Some(card) if !full => Some(Action::Select { card }),
                _ if done => Some(Action::DoneSelecting),
                _ => rest.first().map(|&card| Action::Select { card }),
            }
        };
        let by = |f: &dyn Fn(CardId) -> i32| rest.iter().copied().max_by_key(|&c| f(c));
        match purpose {
            SelectFor::ActOn { acts, .. } => {
                let opp_side = rest.first().is_some_and(|&c| s.cards[c as usize].owner != me);
                let good_for_target = acts.iter().all(|a| matches!(a, Act::Activate | Act::Bp { .. } | Act::Grant { .. }));
                if opp_side {
                    // 相手のキャラには、BPの高いものから。
                    take(by(&|c| s.bp(c)))
                } else if good_for_target {
                    // 自分のキャラを強くするなら、フロントLのBPの高いキャラ（レストを優先）。
                    if !chosen.is_empty() && done {
                        return Some(Action::DoneSelecting);
                    }
                    take(by(&|c| {
                        let front = s.cards[c as usize].area == crate::engine::Area::Front;
                        s.bp(c) + if front { 10_000 } else { 0 } + if s.cards[c as usize].rested { 5_000 } else { 0 }
                    }))
                } else if done {
                    // 自分のキャラを動かす・退場させるなどは、選ばなくてよいなら選ばない。
                    Some(Action::DoneSelecting)
                } else {
                    take(by(&|c| -s.bp(c)))
                }
            }
            SelectFor::LookPick { .. } | SelectFor::PlayFromHand { .. } => {
                if !chosen.is_empty() && done {
                    return Some(Action::DoneSelecting);
                }
                take(by(&|c| keep_value(s, c)))
            }
            SelectFor::Discard | SelectFor::HandLimit | SelectFor::ActivateDiscard { .. } => {
                take(by(&|c| -keep_value(s, c)))
            }
            SelectFor::MassMove => {
                let next = Self::next_move(s, me, chosen, cands);
                match next {
                    Some(card) => Some(Action::Select { card }),
                    None => Some(Action::DoneSelecting),
                }
            }
            SelectFor::RaidTarget { .. } => take(rest.first().copied()),
        }
    }
}
