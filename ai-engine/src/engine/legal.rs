//! いま選べる行動の一覧。

use super::*;
use crate::card::{CardType, Cost, Event, Keyword, PlayerEffect, TriggerKind, Zone};

impl State {
    /// いま選べる行動の一覧。試合が終わっていれば空。
    pub fn legal_actions(&self) -> Vec<Action> {
        let mut v = Vec::new();
        match &self.decision {
            Decision::None | Decision::GameOver => {}
            Decision::Halt => v.push(Action::Continue),
            Decision::Mulligan { .. } => {
                v.push(Action::Mulligan { redraw: false });
                v.push(Action::Mulligan { redraw: true });
            }
            Decision::ExtraDraw { .. } => {
                v.push(Action::ExtraDraw { use_it: false });
                v.push(Action::ExtraDraw { use_it: true });
            }
            Decision::Move { player, .. } => {
                v.extend(self.move_candidates(*player).into_iter().map(|card| Action::ToggleMove { card }));
                v.push(Action::ConfirmMoves);
            }
            Decision::Main { player } => self.main_actions(*player, &mut v),
            Decision::Attack { player } => {
                let p = &self.players[*player as usize];
                let limit = p.effects.iter().find_map(|e| if let PlayerEffect::AttackLimit { count } = e { Some(*count) } else { None });
                if limit.is_none_or(|l| (p.attacked.len() as u8) < l) {
                    let opp_front = &self.players[1 - *player as usize].front;
                    for &c in p.front.iter().chain(&p.energy) {
                        let inst = &self.cards[c as usize];
                        if inst.rested || inst.def.card_type != CardType::Character || inst.silenced.is_some() {
                            continue;
                        }
                        // エナジーLからは、エナジーLからアタックできるキャラだけ（3ヨーコ）。
                        if inst.area == Area::Energy && !self.has_keyword(c, Keyword::AttackFromEnergy) {
                            continue;
                        }
                        let mut cannot = false;
                        self.for_each_static(c, |s| cannot |= matches!(s, Static::CannotAttack));
                        if cannot {
                            continue;
                        }
                        v.push(Action::Attack { card: c });
                        if self.has_keyword(c, Keyword::Snipe) {
                            let mut below = i32::MAX;
                            self.for_each_static(c, |s| {
                                if let Static::SnipeBpBelow { amount } = s {
                                    below = below.min(*amount);
                                }
                            });
                            v.extend(opp_front.iter().filter(|&&t| self.bp(t) < below).map(|&target| Action::Snipe { card: c, target }));
                        }
                    }
                }
                v.push(Action::EndAttack);
            }
            Decision::Block { player, attacker } => {
                for &c in &self.players[*player as usize].front {
                    if !self.cards[c as usize].rested && self.cards[c as usize].silenced.is_none() && self.can_block(*attacker, c) {
                        v.push(Action::Block { card: c });
                    }
                }
                // 「可能ならブロックしなければならない」（Q1640）。
                let mut must = false;
                self.for_each_static(*attacker, |s| must |= matches!(s, Static::MustBeBlocked));
                if !must || v.is_empty() {
                    v.insert(0, Action::NoBlock);
                }
            }
            Decision::PickLife { defender, .. } => {
                v.extend(self.players[*defender as usize].life.iter().map(|&card| Action::PickLife { card }));
            }
            Decision::TriggerCheck { player } => {
                for &c in &self.players[*player as usize].revealed {
                    let def = self.cards[c as usize].def;
                    if !def.trigger.steps.is_empty() {
                        if def.trigger.kind == TriggerKind::Raid {
                            if !self.raid_targets(*player, c).is_empty() && self.meets_req(*player, def) {
                                v.push(Action::UseTrigger { card: c, mode: TrigMode::Raid });
                            }
                            v.push(Action::UseTrigger { card: c, mode: TrigMode::Hand });
                        } else {
                            v.push(Action::UseTrigger { card: c, mode: TrigMode::Normal });
                        }
                    }
                    v.push(Action::SkipTrigger { card: c });
                }
            }
            Decision::Select { cands, chosen, min, max, .. } => {
                if chosen.len() < *max as usize {
                    v.extend(cands.iter().filter(|c| !chosen.contains(c)).map(|&card| Action::Select { card }));
                }
                if chosen.len() >= *min as usize {
                    v.push(Action::DoneSelecting);
                }
            }
            Decision::YesNo { .. } => {
                v.push(Action::No);
                v.push(Action::Yes);
            }
            Decision::Choice { n, .. } => v.extend((0..*n).map(|index| Action::ChooseOption { index })),
            Decision::Remove { cands, .. } => v.extend(cands.iter().map(|&card| Action::Remove { card })),
            Decision::ResolveOrder { player } => {
                let n = self.pending.iter().filter(|p| p.controller == *player).count() as u8;
                v.extend((0..n).map(|index| Action::Resolve { index }));
            }
        }
        v
    }

    /// `blocker` が `attacker` をブロックできるか（「〜にブロックされない」）。
    pub fn can_block(&self, attacker: CardId, blocker: CardId) -> bool {
        let mut ok = true;
        self.for_each_static(attacker, |s| {
            if let Static::UnblockableBy { filter } = s {
                if self.matches(blocker, filter) {
                    ok = false;
                }
            }
        });
        ok
    }

    /// 「1枚選び」のように必ず選ぶ対象があるなら、選べる候補がそろっているか（Q877）。
    fn targets_ready(&self, player: u8, source: CardId, by_char: bool, steps: &[Step]) -> bool {
        for step in steps {
            // 場外のカードを最初に選ぶ効果は、選べるカードが足りないと使えない
            // （何も起きない起動を何度でも選べてしまうのを防ぐ）。
            if let Step::TrashToRemoved { min, filter, .. } = step {
                if *min > 0 {
                    let trash = &self.players[player as usize].trash;
                    let n = trash.iter().filter(|&&c| filter.as_ref().is_none_or(|f| self.matches(c, f))).count();
                    return n >= *min as usize;
                }
                continue;
            }
            if let Step::ActOn { target, .. } = step {
                if target.this || target.event_card || target.all || target.from_step.is_some() || target.min.unwrap_or(1) == 0 {
                    continue;
                }
                return !self.candidates(player, source, by_char, target).is_empty();
            }
        }
        true
    }

    fn main_actions(&self, player: u8, v: &mut Vec<Action>) {
        let p = &self.players[player as usize];
        let mut seen: Vec<&'static str> = Vec::new();
        for &c in &p.hand {
            let def = self.cards[c as usize].def;
            if self.config.dedupe_hand {
                if seen.contains(&def.no.as_str()) {
                    continue;
                }
                seen.push(def.no.as_str());
            }
            if !self.can_pay_req(player, c) {
                continue;
            }
            if def.card_type == CardType::Character && self.ap_cost_for(c, true) <= p.ap_active {
                for onto in self.raid_targets(player, c) {
                    v.push(Action::Raid { card: c, onto });
                }
            }
            if self.ap_cost(c) > p.ap_active {
                continue;
            }
            match def.card_type {
                CardType::Character if self.excluded(player, def) => {}
                CardType::Character => {
                    v.push(Action::Play { card: c, line: Line::Front });
                    v.push(Action::Play { card: c, line: Line::Energy });
                }
                // フィールドはエナジーLにだけ出せる（A16、Q1059）。
                CardType::Field => v.push(Action::Play { card: c, line: Line::Energy }),
                CardType::Event => {
                    if def.use_condition.as_ref().is_some_and(|cond| !self.cond(cond, player, c)) {
                        continue;
                    }
                    let ready = def
                        .abilities
                        .iter()
                        .filter(|ab| ab.when.event == Event::EventUse)
                        .all(|ab| self.targets_ready(player, c, false, &ab.steps));
                    if ready {
                        v.push(Action::UseEvent { card: c });
                    }
                }
            }
        }
        for &c in p.front.iter().chain(&p.energy).chain(&p.trash) {
            let in_trash = self.cards[c as usize].area == Area::Trash;
            let def = self.cards[c as usize].def;
            for (i, ab) in self.activate_abilities(c).enumerate() {
                // 場外で使う【起動メイン】は場外にあるときだけ、それ以外は場にあるときだけ。
                if (ab.when.zone == Some(Zone::Trash)) != in_trash {
                    continue;
                }
                if ab.raid_only && !self.is_raided(c) {
                    continue;
                }
                if self.cards[c as usize].silenced.is_some() && !in_trash {
                    continue;
                }
                match ab.when.zone {
                    Some(Zone::Front) if self.cards[c as usize].area != Area::Front => continue,
                    Some(Zone::Energy) if self.cards[c as usize].area != Area::Energy => continue,
                    _ => {}
                }
                if let Some(l) = &ab.limit {
                    if l.once_per_turn && self.once_per_card.contains(&(c, ab.id.as_str())) {
                        continue;
                    }
                    if l.once_per_turn_by_name && self.once_by_name.contains(&(player, def.name.as_str(), ab.id.as_str())) {
                        continue;
                    }
                }
                if ab.condition.as_ref().is_some_and(|cond| !self.cond(cond, player, c)) {
                    continue;
                }
                let payable = ab.when.costs.iter().all(|cost| match cost {
                    Cost::RestSelf => !self.cards[c as usize].rested,
                    Cost::Discard { count, filter } => {
                        p.hand.iter().filter(|&&h| self.matches(h, filter)).count() >= *count as usize
                    }
                    Cost::PayAp { amount } => p.ap_active >= *amount,
                    Cost::KoSelf => self.on_field(c),
                });
                let by_char = def.card_type == CardType::Character;
                if payable && self.targets_ready(player, c, by_char, &ab.steps) {
                    v.push(Action::Activate { card: c, ability: i as u8 });
                }
            }
        }
        v.push(Action::EndMain);
    }
}
