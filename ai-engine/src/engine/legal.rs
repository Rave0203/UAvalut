//! いま選べる行動の一覧。

use super::*;
use crate::card::{CardType, Cost, Event, TriggerKind};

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
                for &c in &self.players[*player as usize].front {
                    if !self.cards[c as usize].rested {
                        v.push(Action::Attack { card: c });
                    }
                }
                v.push(Action::EndAttack);
            }
            Decision::Block { player, attacker } => {
                v.push(Action::NoBlock);
                for &c in &self.players[*player as usize].front {
                    if !self.cards[c as usize].rested && self.can_block(*attacker, c) {
                        v.push(Action::Block { card: c });
                    }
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
            if let Step::ActOn { target, .. } = step {
                if target.this || target.event_card || target.all || target.min.unwrap_or(1) == 0 {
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
            if self.ap_cost(c) > p.ap_active || !self.meets_req(player, def) {
                continue;
            }
            match def.card_type {
                CardType::Character => {
                    v.push(Action::Play { card: c, line: Line::Front });
                    v.push(Action::Play { card: c, line: Line::Energy });
                    for onto in self.raid_targets(player, c) {
                        v.push(Action::Raid { card: c, onto });
                    }
                }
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
        for &c in p.front.iter().chain(&p.energy) {
            for (i, ab) in self.activate_abilities(c).enumerate() {
                if ab.raid_only && !self.is_raided(c) {
                    continue;
                }
                let payable = ab.when.costs.iter().all(|cost| match cost {
                    Cost::RestSelf => !self.cards[c as usize].rested,
                    Cost::Discard { count } => p.hand.len() >= *count as usize,
                });
                if payable && self.targets_ready(player, c, true, &ab.steps) {
                    v.push(Action::Activate { card: c, ability: i as u8 });
                }
            }
        }
        v.push(Action::EndMain);
    }
}
