//! 処理を進める部分。行動を受け取る `apply` と、自動で進める `run`。

use super::*;
use crate::card::{CardState, CardType, Condition, Cost, DeclareRest, Dest, Event, FromZone, Keyword, PlayerEffect, RestTo, StepIf};

fn other(line: Line) -> Line {
    match line {
        Line::Front => Line::Energy,
        Line::Energy => Line::Front,
    }
}

fn area_of(line: Line) -> Area {
    match line {
        Line::Front => Area::Front,
        Line::Energy => Area::Energy,
    }
}

impl State {
    /// 誰かが決める場面になるか、試合が終わるまで処理を進める。
    pub(crate) fn run(&mut self) {
        loop {
            if self.winner.is_some() || self.end_reason.is_some() {
                self.decision = Decision::GameOver;
                self.tasks.clear();
                return;
            }
            if !matches!(self.decision, Decision::None) {
                return;
            }
            // BPが0以下になったキャラは退場する（Q94）。効果を1つ処理し終えたところで確かめる。
            if self.tasks.last().is_none_or(Task::is_flow) && self.ko_zero_bp() {
                continue;
            }
            // 発動した効果は、いま処理している効果が終わってから処理する。
            if !self.pending.is_empty() && self.tasks.last().is_none_or(Task::is_flow) {
                self.resolve_pending();
                continue;
            }
            match self.tasks.pop() {
                Some(t) => self.exec(t),
                None => return,
            }
        }
    }

    /// 場のキャラでBPが0以下のものをすべて退場させる。1枚でも退場させたら true。
    fn ko_zero_bp(&mut self) -> bool {
        let mut zero = Vec::new();
        for p in &self.players {
            for &c in p.front.iter().chain(&p.energy) {
                if self.cards[c as usize].def.card_type != CardType::Field && self.bp(c) <= 0 {
                    zero.push(c);
                }
            }
        }
        for &c in &zero {
            self.ko(c);
        }
        !zero.is_empty()
    }

    fn new_ctx(&mut self, controller: u8, source: CardId, event_card: Option<CardId>, by_char: bool, mode: TrigMode) -> usize {
        self.ctxs.push(Ctx { controller, source, event_card, by_char, results: Vec::new(), mode });
        self.ctxs.len() - 1
    }

    /// 処理の途中の情報を捨てる（ゲームの流れの区切りで呼ぶ）。
    fn clear_ctxs(&mut self) {
        if self.tasks.is_empty() && self.pending.is_empty() {
            self.ctxs.clear();
        }
    }

    // ---------- 発動した効果の処理 ----------

    fn resolve_pending(&mut self) {
        let p = if self.pending.iter().any(|x| x.controller == self.active) { self.active } else { 1 - self.active };
        let mine: Vec<usize> = (0..self.pending.len()).filter(|&i| self.pending[i].controller == p).collect();
        if mine.len() > 1 {
            self.decision = Decision::ResolveOrder { player: p };
        } else {
            self.start_pending(mine[0]);
        }
    }

    fn start_pending(&mut self, pos: usize) {
        let pd = self.pending.remove(pos);
        match pd.what {
            PendingWhat::Ability(ab) => {
                let def = self.cards[pd.source as usize].def;
                let once = ab.limit.as_ref().is_some_and(|l| l.once_per_turn_by_name);
                let key = (pd.controller, def.name.as_str(), ab.id.as_str());
                if once && self.once_by_name.contains(&key) {
                    return;
                }
                let per_card = ab.limit.as_ref().is_some_and(|l| l.once_per_turn);
                if per_card && self.once_per_card.contains(&(pd.source, ab.id.as_str())) {
                    return;
                }
                // 条件は処理する時点で確かめる（仕様メモ 014）。
                if let Some(c) = &ab.condition {
                    if !self.cond(c, pd.controller, pd.source) {
                        return;
                    }
                }
                if once {
                    self.once_by_name.push(key);
                }
                if per_card {
                    self.once_per_card.push((pd.source, ab.id.as_str()));
                }
                match self.resolved.iter_mut().find(|r| r.0 == pd.controller && r.1 == ab.id) {
                    Some(r) => r.2 += 1,
                    None => self.resolved.push((pd.controller, ab.id.as_str(), 1)),
                }
                let by_char = def.card_type == CardType::Character;
                let ctx = self.new_ctx(pd.controller, pd.source, pd.event_card, by_char, TrigMode::Normal);
                self.tasks.push(Task::Steps { ctx, steps: &ab.steps, idx: 0 });
            }
            PendingWhat::Grant(steps) => {
                let ctx = self.new_ctx(pd.controller, pd.source, pd.event_card, false, TrigMode::Normal);
                self.tasks.push(Task::Steps { ctx, steps, idx: 0 });
            }
        }
    }

    // ---------- 自動で進める処理 ----------

    fn exec(&mut self, t: Task) {
        match t {
            Task::Steps { ctx, steps, idx } => {
                if idx < steps.len() {
                    self.tasks.push(Task::Steps { ctx, steps, idx: idx + 1 });
                    self.exec_step(ctx, &steps[idx]);
                }
            }
            Task::ApplyActs { ctx, targets, acts } => self.apply_acts(ctx, &targets, acts),
            Task::MoveCards { player, cards } => self.move_cards(player, cards),
            Task::Place { card, line, rested, by_effect } => self.place(card, line, rested, by_effect),
            Task::AskLine { card, rested, raid } => {
                let player = self.cards[card as usize].owner;
                let raid_onto = if raid { self.raid_targets(player, card) } else { Vec::new() };
                let n = 2 + raid_onto.len() as u8;
                self.decision = Decision::Choice { player, n, purpose: OptionFor::PlaceLine { card, rested, raid_onto } };
            }
            Task::RaidStack { card, onto, by_effect } => self.raid_stack(card, onto, by_effect),
            Task::RaidEvents { card, onto } => self.raid_events(card, onto),
            Task::TrashFromStack { card } => {
                if self.cards[card as usize].area == Area::Stack {
                    self.put(card, Area::Trash);
                }
            }
            Task::TrashIfRevealed { card } => {
                if self.cards[card as usize].area == Area::Revealed {
                    self.put(card, Area::Trash);
                }
            }
            Task::ProtectCost { player, n } => {
                let hand = self.players[player as usize].hand.to_vec();
                let n = n.min(hand.len() as u8);
                if n > 0 {
                    self.decision =
                        Decision::Select { player, cands: hand, chosen: Vec::new(), min: n, max: n, purpose: SelectFor::ProtectCost };
                }
            }
            Task::AttackEnd { attacker } => {
                if self.on_field(attacker) {
                    let raided = self.is_raided(attacker);
                    self.fire(attacker, Event::OnAttackEnd, None, None, raided);
                }
                let owner = self.cards[attacker as usize].owner as usize;
                if std::mem::take(&mut self.players[owner].attack_lost) {
                    let p = &self.players[owner];
                    let ids: Vec<CardId> = p.front.iter().chain(&p.energy).copied().collect();
                    for id in ids {
                        if self.cards[id as usize].def.abilities.iter().any(|a| a.when.event == Event::OnAllyAttackEndLost) {
                            let raided = self.is_raided(id);
                            self.fire(id, Event::OnAllyAttackEndLost, None, None, raided);
                        }
                    }
                }
            }
            Task::MainEnd => {
                let p = self.active;
                for color in std::mem::take(&mut self.players[p as usize].main_end_discards) {
                    for c in self.players[p as usize].hand.clone() {
                        self.discard_from_hand(c, Some((p, color)));
                    }
                }
                let pl = &self.players[p as usize];
                let ids: Vec<CardId> = pl.front.iter().chain(&pl.energy).copied().collect();
                for id in ids {
                    let mut ko = false;
                    self.for_each_static(id, |s| ko |= matches!(s, Static::KoAtMainEnd));
                    if ko {
                        self.ko(id);
                    }
                }
            }
            Task::FireEndOfAttack => {
                let p = &self.players[self.active as usize];
                let ids: Vec<CardId> = p.front.iter().chain(&p.energy).copied().collect();
                for id in ids {
                    let raided = self.is_raided(id);
                    self.fire(id, Event::EndOfOwnAttackPhase, None, None, raided);
                }
            }
            Task::Mulligan { player } => self.decision = Decision::Mulligan { player },
            Task::SetLife => {
                for p in 0..2u8 {
                    for _ in 0..7 {
                        let Some(&top) = self.players[p as usize].deck.last() else { break };
                        self.put(top, Area::Life);
                    }
                }
            }
            Task::StartPhase => self.start_phase(),
            Task::AddBp { card, amount } => {
                if self.on_field(card) {
                    self.cards[card as usize].bp_mod += amount;
                }
            }
            Task::DelayedKo => {
                let q = 1 - self.active as usize;
                let list = std::mem::take(&mut self.players[q].delayed_ko);
                let mut moves = Vec::new();
                for (target, src) in list {
                    // レイドされていれば（一番上が別のカードになっていれば）退場しない（Q565）。
                    if target != src && self.on_field(target) {
                        self.ko(target);
                    }
                    if self.on_field(src) && !moves.contains(&src) {
                        self.cards[src as usize].rested = true;
                        if self.cards[src as usize].area == Area::Front {
                            moves.push(src);
                        }
                    }
                }
                if !moves.is_empty() {
                    self.tasks.push(Task::MoveCards { player: q as u8, cards: moves });
                }
            }
            Task::EnterMove => {
                self.phase = Phase::Move;
                self.clear_ctxs();
                self.decision = Decision::Move { player: self.active, selected: Vec::new() };
            }
            Task::EnterMain => {
                self.phase = Phase::Main;
                self.clear_ctxs();
                self.decision = Decision::Main { player: self.active };
            }
            Task::EnterAttack => {
                self.phase = Phase::Attack;
                self.clear_ctxs();
                let p = self.active as usize;
                if !self.players[p].attack_started {
                    self.players[p].attack_started = true;
                    // アタックフェイズ開始時に、効果でAPカードをアクティブにする（2・3ベアトリス）。
                    let n = std::mem::take(&mut self.players[p].ap_at_attack_start);
                    self.activate_ap_by_effect(self.active, n);
                }
                self.decision = Decision::Attack { player: self.active };
            }
            Task::AfterAttack { attacker } => {
                if self.on_field(attacker) {
                    self.decision = Decision::Block { player: 1 - self.active, attacker };
                }
            }
            Task::Battle { attacker, blocker } => self.battle(attacker, blocker),
            Task::Damage { defender, n } => self.damage(defender, n),
            Task::TriggerCheck { player } => {
                if self.players[player as usize].revealed.is_empty() {
                    self.tasks.push(Task::LifeCheck { player });
                } else {
                    self.decision = Decision::TriggerCheck { player };
                }
            }
            Task::LifeCheck { player } => {
                if self.players[player as usize].life.is_empty() {
                    self.winner = Some(1 - player);
                    self.end_reason = Some(EndReason::Life);
                }
            }
            Task::EndPhase => self.end_phase(),
            Task::NextTurn => {
                if self.config.halt_at_turn_end {
                    self.tasks.push(Task::NextTurnGo);
                    self.decision = Decision::Halt;
                } else {
                    self.next_turn();
                }
            }
            Task::NextTurnGo => self.next_turn(),
        }
    }

    fn step_if_ok(&self, ctx: usize, w: &Option<StepIf>) -> bool {
        match w {
            Some(w) => self.step_if(ctx, w),
            None => true,
        }
    }

    fn step_if(&self, ctx: usize, w: &StepIf) -> bool {
        let c = &self.ctxs[ctx];
        if let Some(id) = &w.step {
            let r = c.results.iter().rev().find(|r| r.id == id);
            if w.picked.is_some_and(|p| r.map_or(0, |r| r.picked.len() as u8) < p) {
                return false;
            }
            if w.picked_max.is_some_and(|m| r.map_or(0, |r| r.picked.len() as u8) > m) {
                return false;
            }
            if w.done.is_some_and(|d| r.is_some_and(|r| r.done) != d) {
                return false;
            }
            if let Some(f) = &w.rest_any {
                if !r.is_some_and(|r| r.rest.iter().any(|&x| self.matches(x, f))) {
                    return false;
                }
            }
            if let Some(f) = &w.picked_any {
                if !r.is_some_and(|r| r.picked.iter().any(|&x| self.matches(x, f))) {
                    return false;
                }
            }
            if let Some(m) = w.req_sum_min {
                let sum: u32 = r.map_or(0, |r| r.picked.iter().map(|&x| self.cards[x as usize].def.req as u32).sum());
                if sum < m {
                    return false;
                }
            }
        }
        if let Some(cond) = &w.cond {
            if !self.ctx_cond(ctx, cond) {
                return false;
            }
        }
        true
    }

    /// 処理中の効果から見た条件（きっかけのカードを使う条件を含む）。
    pub(crate) fn ctx_cond(&self, ctx: usize, cond: &Condition) -> bool {
        let c = &self.ctxs[ctx];
        match cond {
            Condition::EventCardHasFaceDown => c.event_card.is_some_and(|e| self.has_face_down(e)),
            Condition::All { of } => of.iter().all(|x| self.ctx_cond(ctx, x)),
            Condition::Any { of } => of.iter().any(|x| self.ctx_cond(ctx, x)),
            Condition::Not { cond } => !self.ctx_cond(ctx, cond),
            _ => self.cond(cond, c.controller, c.source),
        }
    }

    fn record(&mut self, ctx: usize, id: Option<&'static str>, picked: Vec<CardId>, rest: Vec<CardId>, done: bool) {
        if let Some(id) = id {
            self.ctxs[ctx].results.push(StepResult { id, picked, rest, done });
        }
    }

    fn result(&self, ctx: usize, id: &str) -> Option<&StepResult> {
        self.ctxs[ctx].results.iter().rev().find(|r| r.id == id)
    }

    /// 効果でAPカードを n 枚アクティブにする（ご主人に最後のご奉仕にゃんの効果中は、アクティブにならない）。
    pub(crate) fn activate_ap_by_effect(&mut self, player: u8, n: u8) {
        let p = &mut self.players[player as usize];
        if p.effects.iter().any(|e| matches!(e, PlayerEffect::NoApByEffect)) {
            return;
        }
        p.ap_active = (p.ap_active + n).min(p.ap_total);
    }

    fn exec_step(&mut self, ctx: usize, step: &'static Step) {
        let (ctrl, src, by_char) = {
            let c = &self.ctxs[ctx];
            (c.controller, c.source, c.by_char)
        };
        let player = ctrl;
        match step {
            Step::Draw { count, per_step, when } => {
                if self.step_if_ok(ctx, when) {
                    let k = match per_step {
                        Some(sid) => self.result(ctx, sid).map_or(0, |r| r.picked.len() as u8),
                        None => 1,
                    };
                    self.draw(ctrl, *count * k);
                }
            }
            Step::Discard { id, count, min, exact, filter, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                let mut hand = self.players[ctrl as usize].hand.to_vec();
                if let Some(f) = filter {
                    hand.retain(|&c| self.matches(c, f));
                }
                let n = (*count).min(hand.len() as u8);
                let lo = min.unwrap_or(*count).min(n);
                let by = Some((ctrl, self.cards[src as usize].def.color));
                let purpose = match id {
                    Some(id) => SelectFor::DiscardRecord { ctx, id: id.as_str() },
                    None => SelectFor::Discard { by },
                };
                if n > 0 && !(*exact && n < *count) {
                    self.decision = Decision::Select { player, cands: hand, chosen: Vec::new(), min: lo.max(1), max: n, purpose };
                } else {
                    self.record(ctx, id.as_deref(), Vec::new(), Vec::new(), false);
                }
            }
            Step::LookTop { id, count, count_plus, pick, rest, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                let mut count = *count;
                if let Some(cp) = count_plus {
                    let p = &self.players[ctrl as usize];
                    let n = p.front.iter().chain(&p.energy).filter(|&&c| Self::has_name(self.cards[c as usize].def, &cp.name)).count();
                    count += (n / cp.per.max(1) as usize) as u8;
                }
                for _ in 0..count {
                    let Some(&top) = self.players[ctrl as usize].deck.last() else { break };
                    self.put(top, Area::Looking);
                }
                let mut cands: Vec<CardId> =
                    self.players[ctrl as usize].looking.iter().copied().filter(|&c| self.matches(c, &pick.filter)).collect();
                if matches!(pick.to, Dest::EnergyRest | Dest::FieldRest | Dest::FieldActive | Dest::FrontActive | Dest::FrontRest) {
                    cands.retain(|&c| self.cards[c as usize].def.card_type != CardType::Event && !self.excluded(ctrl, self.cards[c as usize].def));
                }
                let max = pick.max.min(cands.len() as u8);
                let min = pick.min.min(max);
                if max == 0 {
                    self.finish_look(ctx, id.as_deref(), &[], pick.to, *rest);
                } else {
                    let purpose = SelectFor::LookPick { ctx, id: id.as_deref(), to: pick.to, rest: *rest };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min, max, purpose };
                }
            }
            Step::ActOn { id, target, acts, instead_if, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                if target.this || target.event_card || target.from_step.is_some() {
                    let targets: Vec<CardId> = if target.this {
                        vec![src]
                    } else if target.event_card {
                        self.ctxs[ctx].event_card.into_iter().collect()
                    } else {
                        let sid = target.from_step.as_deref().unwrap_or("");
                        self.result(ctx, sid).map_or(Vec::new(), |r| r.picked.clone())
                    };
                    let targets: Vec<CardId> = targets.into_iter().filter(|&t| self.on_field(t) && self.matches(t, &target.filter)).collect();
                    self.record(ctx, id.as_deref(), targets.clone(), Vec::new(), !targets.is_empty());
                    self.tasks.push(Task::ApplyActs { ctx, targets, acts });
                    return;
                }
                let plus = match target.bp_max_up.as_ref().and_then(|u| u.per_step.as_ref()) {
                    Some(ps) => ps.amount * self.result(ctx, &ps.step).map_or(0, |r| r.picked.len() as u32),
                    None => 0,
                };
                let cands = self.candidates_plus(ctrl, src, by_char, target, plus);
                if target.all {
                    self.record(ctx, id.as_deref(), cands.clone(), Vec::new(), !cands.is_empty());
                    self.tasks.push(Task::ApplyActs { ctx, targets: cands, acts });
                    return;
                }
                let max = target.max.unwrap_or(1).min(cands.len() as u8);
                let min = target.min.unwrap_or(1).min(max);
                if max > 0 {
                    let purpose = SelectFor::ActOn { ctx, acts, instead: instead_if.as_ref(), id: id.as_deref() };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min, max, purpose };
                } else {
                    self.record(ctx, id.as_deref(), Vec::new(), Vec::new(), false);
                }
            }
            Step::ActivateAp { min, max, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                let p = &self.players[ctrl as usize];
                if p.effects.iter().any(|e| matches!(e, PlayerEffect::NoApByEffect)) {
                    return;
                }
                let hi = (*max).min(p.ap_total - p.ap_active);
                let lo = (*min).min(hi);
                if lo == hi {
                    self.players[ctrl as usize].ap_active += lo;
                } else {
                    self.decision = Decision::Choice { player, n: hi - lo + 1, purpose: OptionFor::ActivateAp { player, lo } };
                }
            }
            Step::MassMove => {
                let cands = self.move_candidates(ctrl);
                if !cands.is_empty() {
                    let max = cands.len() as u8;
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min: 0, max, purpose: SelectFor::MassMove };
                }
            }
            Step::PlayFromHand { min, max, state, filter, req_met, allow_raid } => {
                let cands: Vec<CardId> = self.players[ctrl as usize]
                    .hand
                    .iter()
                    .copied()
                    .filter(|&c| {
                        let def = self.cards[c as usize].def;
                        // APは払わない（Q106）。必要エナジーも、カードに「必要エナジーを満たし」と
                        // 書かれていなければ要らない（仕様メモ A14）。
                        def.card_type == CardType::Character
                            && self.matches(c, filter)
                            && !self.excluded(ctrl, def)
                            && (!*req_met || self.meets_req(ctrl, def))
                    })
                    .collect();
                let max = (*max).min(cands.len() as u8);
                let min = (*min).min(max);
                if max > 0 {
                    let purpose = SelectFor::PlayFromHand { rested: *state == CardState::Rest, allow_raid: *allow_raid };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min, max, purpose };
                }
            }
            Step::May { id, steps } => {
                self.decision = Decision::YesNo { player, purpose: YesNoFor::May { ctx, id: id.as_str(), steps } };
            }
            Step::GrantPlayer { steps, .. } => self.players[ctrl as usize].raid_grants.push(steps),
            Step::DeckTopToLife { count, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                for _ in 0..*count {
                    let Some(&top) = self.players[ctrl as usize].deck.last() else { break };
                    self.put(top, Area::Life);
                }
            }
            Step::TriggerRaid => match self.ctxs[ctx].mode {
                TrigMode::Raid => {
                    let cands = self.raid_targets(ctrl, src);
                    if !cands.is_empty() {
                        let purpose = SelectFor::RaidTarget { card: src };
                        self.decision = Decision::Select { player, cands, chosen: Vec::new(), min: 1, max: 1, purpose };
                    }
                }
                TrigMode::Hand => {
                    if self.cards[src as usize].area == Area::Revealed {
                        self.put(src, Area::Hand);
                    }
                }
                TrigMode::Normal => {}
            },
            Step::AddThisToHand => {
                if matches!(self.cards[src as usize].area, Area::Revealed | Area::Trash) {
                    self.put(src, Area::Hand);
                }
            }
            Step::Group { when, steps } => {
                if self.step_if(ctx, when) {
                    self.tasks.push(Task::Steps { ctx, steps, idx: 0 });
                }
            }
            Step::Mill { id, min, max } => {
                let hi = (*max).min(self.players[ctrl as usize].deck.len() as u8);
                let lo = (*min).min(hi);
                if lo == hi {
                    self.mill(ctx, id.as_deref(), lo);
                } else {
                    self.decision = Decision::Choice { player, n: hi - lo + 1, purpose: OptionFor::Mill { ctx, id: id.as_deref(), lo } };
                }
            }
            Step::Fetch { id, from, filter, min, max, to, from_step, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                let p = &self.players[ctrl as usize];
                let mut cands: Vec<CardId> = Vec::new();
                for z in from {
                    cands.extend(match z {
                        FromZone::Hand => &p.hand,
                        FromZone::Trash => &p.trash,
                    });
                }
                if let Some(sid) = from_step {
                    let only = self.result(ctx, sid).map_or(Vec::new(), |r| r.picked.clone());
                    cands.retain(|c| only.contains(c));
                }
                cands.retain(|&c| self.matches(c, filter));
                if *to != Dest::Hand {
                    cands.retain(|&c| self.cards[c as usize].def.card_type != CardType::Event);
                }
                if !matches!(to, Dest::Hand | Dest::Trash | Dest::Top) {
                    cands.retain(|&c| !self.excluded(ctrl, self.cards[c as usize].def));
                }
                let max = (*max).min(cands.len() as u8);
                let min = (*min).min(max);
                if max > 0 {
                    let purpose = SelectFor::Fetch { ctx, id: id.as_deref(), to: *to };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min, max, purpose };
                } else {
                    self.record(ctx, id.as_deref(), Vec::new(), Vec::new(), false);
                }
            }
            Step::MayPayAp { id, amount, steps } => {
                if self.players[ctrl as usize].ap_active >= *amount {
                    self.decision = Decision::YesNo { player, purpose: YesNoFor::PayAp { ctx, id: id.as_str(), amount: *amount, steps } };
                } else {
                    self.record(ctx, Some(id.as_str()), Vec::new(), Vec::new(), false);
                }
            }
            Step::Choose { options, max, max_if, max_per_own_trait } => {
                let n = options.len() as u8;
                let name = self.cards[src as usize].def.name.as_str();
                let mut max = *max;
                if let Some(mi) = max_if {
                    if self.ctx_cond(ctx, &mi.cond) {
                        max = mi.max;
                    }
                }
                if let Some(t) = max_per_own_trait {
                    let p = &self.players[ctrl as usize];
                    max = p.front.iter().chain(&p.energy).filter(|&&c| self.cards[c as usize].def.traits.contains(t)).count() as u8;
                }
                let usable: Vec<u8> = (0..n)
                    .filter(|&i| {
                        options[i as usize].once_by_name.as_deref().is_none_or(|oid| !self.once_by_name.contains(&(ctrl, name, oid)))
                    })
                    .collect();
                // 1つ、2つ、…と少ない順に、上から順の組み合わせを並べる。
                let mut sets: Vec<Vec<u8>> = Vec::new();
                for k in 1..=(max as usize).min(usable.len()) {
                    let mut idx: Vec<usize> = (0..k).collect();
                    loop {
                        sets.push(idx.iter().map(|&i| usable[i]).collect());
                        let mut i = k;
                        while i > 0 && idx[i - 1] == usable.len() - k + i - 1 {
                            i -= 1;
                        }
                        if i == 0 {
                            break;
                        }
                        idx[i - 1] += 1;
                        for j in i..k {
                            idx[j] = idx[j - 1] + 1;
                        }
                    }
                }
                match sets.len() {
                    0 => {}
                    1 => self.run_choice(ctx, options, &sets[0]),
                    k => self.decision = Decision::Choice { player, n: k as u8, purpose: OptionFor::Choose { ctx, sets, options } },
                }
            }
            Step::HandToDeckTop { id, count } => {
                let hand = self.players[ctrl as usize].hand.to_vec();
                let n = (*count).min(hand.len() as u8);
                if n > 0 {
                    let purpose = SelectFor::HandToTop { ctx, id: id.as_deref() };
                    self.decision = Decision::Select { player, cands: hand, chosen: Vec::new(), min: n, max: n, purpose };
                } else {
                    self.record(ctx, id.as_deref(), Vec::new(), Vec::new(), false);
                }
            }
            Step::OppDiscard { count } => {
                let opp = 1 - ctrl;
                let hand = self.players[opp as usize].hand.to_vec();
                let n = (*count).min(hand.len() as u8);
                if n > 0 {
                    self.decision =
                        Decision::Select { player: opp, cands: hand, chosen: Vec::new(), min: n, max: n, purpose: SelectFor::Discard { by: None } };
                }
            }
            Step::TrashToRemoved { id, min, max, filter } => {
                let mut cands = self.players[ctrl as usize].trash.to_vec();
                if let Some(f) = filter {
                    cands.retain(|&c| self.matches(c, f));
                }
                let hi = max.unwrap_or(cands.len() as u8).min(cands.len() as u8);
                let lo = (*min).min(hi);
                if hi > 0 {
                    let purpose = SelectFor::ToRemoved { ctx, id: id.as_deref() };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min: lo, max: hi, purpose };
                } else {
                    self.record(ctx, id.as_deref(), Vec::new(), Vec::new(), false);
                }
            }
            Step::DeclareReveal { id, count, optional, rest } => {
                if !self.players[ctrl as usize].deck.is_empty() {
                    let n = self.db.cards.iter().map(|c| c.req).max().unwrap_or(0) + 1;
                    let purpose = OptionFor::Declare { ctx, id: id.as_deref(), count: *count, optional: *optional, rest: *rest };
                    self.decision = Decision::Choice { player, n, purpose };
                } else {
                    self.record(ctx, id.as_deref(), Vec::new(), Vec::new(), false);
                }
            }
            Step::HandToRemoved { id, min, max, filter, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                let mut cands = self.players[ctrl as usize].hand.to_vec();
                if let Some(f) = filter {
                    cands.retain(|&c| self.matches(c, f));
                }
                let hi = max.unwrap_or(cands.len() as u8).min(cands.len() as u8);
                let lo = (*min).min(hi);
                if hi > 0 {
                    let purpose = SelectFor::ToRemoved { ctx, id: id.as_deref() };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min: lo, max: hi, purpose };
                } else {
                    self.record(ctx, id.as_deref(), Vec::new(), Vec::new(), false);
                }
            }
            Step::RaidOntoSelf { filter, bp } => {
                if !self.on_field(src) {
                    return;
                }
                let raided = self.players[ctrl as usize].raided_names.clone();
                let cands: Vec<CardId> = self.players[ctrl as usize]
                    .hand
                    .iter()
                    .copied()
                    .filter(|&c| {
                        let def = self.cards[c as usize].def;
                        def.raid.is_some()
                            && self.matches(c, filter)
                            && !raided.contains(&def.name.as_str())
                            && self.raid_targets(ctrl, c).contains(&src)
                    })
                    .collect();
                if !cands.is_empty() {
                    let purpose = SelectFor::RaidOntoSelf { onto: src, bp: *bp };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min: 0, max: 1, purpose };
                }
            }
            Step::FireKoOf { from_step } => {
                let cards = self.result(ctx, from_step).map_or(Vec::new(), |r| r.picked.clone());
                for c in cards {
                    // レイド状態でなかったなら、【レイド】の枠の中の【退場時】は働かない（Q1644）。
                    let raided = self.cards[c as usize].left_raid_base.is_some();
                    self.fire(c, Event::OnKo, None, None, raided);
                }
            }
            Step::DeckTopUnderFaceDown { count } => {
                if !self.on_field(src) {
                    return;
                }
                for _ in 0..*count {
                    let Some(&top) = self.players[ctrl as usize].deck.last() else { break };
                    self.put_under(src, top, true);
                }
            }
            Step::ThisToRemoved => {
                if self.cards[src as usize].area == Area::Trash {
                    self.put(src, Area::Removed);
                }
            }
            Step::DelayedKoRetreat { from_step } => {
                let targets = self.result(ctx, from_step).map_or(Vec::new(), |r| r.picked.clone());
                if targets.is_empty() {
                    // 1枚も選ばなくても、このキャラは移動する（ユーザー回答 2026-12-22）。自分を対象にした印で残す。
                    self.players[ctrl as usize].delayed_ko.push((src, src));
                }
                for t in targets {
                    self.players[ctrl as usize].delayed_ko.push((t, src));
                }
            }
            Step::RevealTopPlay { filter } => {
                let Some(&top) = self.players[ctrl as usize].deck.last() else { return };
                let def = self.cards[top as usize].def;
                let playable = def.card_type == CardType::Character && self.matches(top, filter) && self.meets_req(ctrl, def);
                self.put(top, Area::Revealed);
                if playable {
                    let raid_onto = self.raid_targets(ctrl, top);
                    let n = 3 + raid_onto.len() as u8;
                    self.decision = Decision::Choice { player, n, purpose: OptionFor::RevealPlay { card: top, raid_onto } };
                } else {
                    self.put(top, Area::Hand);
                }
            }
            Step::AtAttackStartActivateAp { count } => {
                let p = &mut self.players[ctrl as usize];
                p.ap_at_attack_start += count;
            }
            Step::PlayerEffect { effect: PlayerEffect::DiscardHandAtMainEnd } => {
                let color = self.cards[src as usize].def.color;
                self.players[ctrl as usize].main_end_discards.push(color);
            }
            Step::PlayerEffect { effect } => {
                let mut effect = effect.clone();
                if let PlayerEffect::NextApDown { filter, req_max_per_trash_events: Some(per), .. } = &mut effect {
                    // 処理した時点の場外のイベントカードの枚数で範囲を決める（Q2404）。
                    let p = &self.players[ctrl as usize];
                    let n = p.trash.iter().filter(|&&id| Self::is_event(self.cards[id as usize].def)).count() as u8;
                    filter.req_max = Some(filter.req_max.unwrap_or(0) + n / (*per).max(1));
                }
                if let PlayerEffect::NextApDown { req_max_per_trash_events, .. } = &mut effect {
                    *req_max_per_trash_events = None;
                }
                self.players[ctrl as usize].effects.push(effect);
            }
            Step::TransferTop { filter } => {
                if !self.on_field(src) || !self.is_raided(src) {
                    return;
                }
                let cands: Vec<CardId> = self.players[ctrl as usize]
                    .front
                    .iter()
                    .copied()
                    .filter(|&c| c != src && !self.is_raided(c) && self.matches(c, filter))
                    .collect();
                if !cands.is_empty() {
                    let purpose = SelectFor::Transfer { card: src };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min: 0, max: 1, purpose };
                }
            }
            Step::ReenterWithFaceDown { from_step } => {
                let Some(r) = self.result(ctx, from_step) else { return };
                let Some(&fd) = r.picked.first() else { return };
                if self.cards[src as usize].area != Area::Trash || self.cards[fd as usize].area != Area::Trash {
                    return;
                }
                self.put(fd, Area::Stack);
                self.players[ctrl as usize].stack.retain(|&x| x != fd);
                let c = &mut self.cards[fd as usize];
                c.area = Area::Under;
                c.face_down = true;
                self.cards[src as usize].under.push(fd);
                self.put(src, Area::Stack);
                self.tasks.push(Task::Place { card: src, line: Line::Front, rested: true, by_effect: true });
            }
            Step::RevealTopToBottom { id, count } => {
                let mut shown = Vec::new();
                for _ in 0..*count {
                    let Some(&top) = self.players[ctrl as usize].deck.last() else { break };
                    self.put(top, Area::Looking);
                    shown.push(top);
                }
                // 公開したカードは見た順のまま山札の下へ（エンジンでの簡略化）。
                for &c in shown.iter().rev() {
                    self.put_bottom(c);
                    self.cards[c as usize].public_in_deck = true;
                }
                let done = !shown.is_empty();
                self.record(ctx, id.as_deref(), shown, Vec::new(), done);
            }
            Step::PlayThis { line, state } => {
                if self.cards[src as usize].area != Area::Trash {
                    return;
                }
                self.put(src, Area::Stack);
                let rested = *state == CardState::Rest;
                match line {
                    Some(l) => self.tasks.push(Task::Place { card: src, line: *l, rested, by_effect: true }),
                    None => self.tasks.push(Task::AskLine { card: src, rested, raid: false }),
                }
            }
            Step::ThisToDeckTop => {
                if self.cards[src as usize].area == Area::Trash {
                    self.put(src, Area::Deck);
                }
            }
            Step::PlayRaidBase { state } => {
                let Some(base) = self.cards[src as usize].left_raid_base else { return };
                if self.cards[base as usize].area != Area::Trash {
                    return;
                }
                self.put(base, Area::Stack);
                self.tasks.push(Task::AskLine { card: base, rested: *state == CardState::Rest, raid: false });
            }
        }
    }

    /// 選んだ選択肢を、上に書かれた方から順に行う（A28）。
    fn run_choice(&mut self, ctx: usize, options: &'static [crate::card::ChoiceOption], set: &[u8]) {
        let ctrl = self.ctxs[ctx].controller;
        let name = self.cards[self.ctxs[ctx].source as usize].def.name.as_str();
        for &i in set.iter().rev() {
            let opt = &options[i as usize];
            if let Some(oid) = &opt.once_by_name {
                self.once_by_name.push((ctrl, name, oid.as_str()));
            }
            self.tasks.push(Task::Steps { ctx, steps: &opt.steps, idx: 0 });
        }
    }

    fn mill(&mut self, ctx: usize, id: Option<&'static str>, n: u8) {
        let ctrl = self.ctxs[ctx].controller;
        let mut milled = Vec::new();
        for _ in 0..n {
            let Some(&top) = self.players[ctrl as usize].deck.last() else { break };
            self.put(top, Area::Trash);
            milled.push(top);
        }
        let done = !milled.is_empty();
        self.record(ctx, id, milled, Vec::new(), done);
    }

    /// LOOK_TOP の続き: 選んだカードを `to` へ、残りを `rest` へ置く。
    fn finish_look(&mut self, ctx: usize, id: Option<&'static str>, chosen: &[CardId], to: Dest, rest: RestTo) {
        let ctrl = self.ctxs[ctx].controller;
        let src = self.ctxs[ctx].source;
        let others: Vec<CardId> = self.players[ctrl as usize].looking.iter().copied().filter(|c| !chosen.contains(c)).collect();
        self.record(ctx, id, chosen.to_vec(), others.clone(), true);
        // 残りは見た順のまま。山札の上に戻すときは、2枚以上なら順番を選ぶ。
        let mut order_top: Vec<CardId> = Vec::new();
        match rest {
            RestTo::Bottom => {
                for &c in others.iter().rev() {
                    self.put_bottom(c);
                }
            }
            RestTo::Trash => {
                for &c in &others {
                    self.put(c, Area::Trash);
                }
            }
            RestTo::Top => order_top = others,
            RestTo::Keep => {}
        }
        match to {
            Dest::Hand => {
                if !chosen.is_empty() {
                    self.players[ctrl as usize].deck_to_hand_by.push(self.cards[src as usize].def);
                }
                for &c in chosen {
                    self.put(c, Area::Hand);
                }
            }
            Dest::Trash => {
                for &c in chosen {
                    self.put(c, Area::Trash);
                }
            }
            Dest::Top => {
                // 選んだ順に置く（最後に選んだカードが一番上）。
                for &c in chosen {
                    self.put(c, Area::Deck);
                }
            }
            _ => {
                if chosen.iter().any(|&c| self.cards[c as usize].def.card_type == CardType::Character) {
                    self.players[ctrl as usize].played_from_deck = true;
                }
                self.place_from(chosen, to)
            }
        }
        if order_top.len() >= 2 {
            let n = order_top.len() as u8;
            self.decision =
                Decision::Select { player: ctrl, cands: order_top, chosen: Vec::new(), min: n, max: n, purpose: SelectFor::LookOrder { ctx } };
        } else if let Some(&c) = order_top.first() {
            self.put(c, Area::Deck);
        }
    }

    /// 手札・場外・山札の途中から、効果で登場させる。
    fn place_from(&mut self, cards: &[CardId], to: Dest) {
        for &c in cards.iter().rev() {
            self.put(c, Area::Stack);
            match to {
                Dest::FrontActive => self.tasks.push(Task::Place { card: c, line: Line::Front, rested: false, by_effect: true }),
                Dest::FrontRest => self.tasks.push(Task::Place { card: c, line: Line::Front, rested: true, by_effect: true }),
                Dest::EnergyRest => self.tasks.push(Task::Place { card: c, line: Line::Energy, rested: true, by_effect: true }),
                Dest::FieldActiveOrRaid => {
                    if self.cards[c as usize].def.card_type == CardType::Field {
                        self.tasks.push(Task::Place { card: c, line: Line::Energy, rested: true, by_effect: true });
                    } else {
                        self.tasks.push(Task::AskLine { card: c, rested: false, raid: true });
                    }
                }
                Dest::FieldRest | Dest::FieldActive => {
                    let rested = to == Dest::FieldRest;
                    if self.cards[c as usize].def.card_type == CardType::Field {
                        self.tasks.push(Task::Place { card: c, line: Line::Energy, rested: true, by_effect: true });
                    } else {
                        self.tasks.push(Task::AskLine { card: c, rested, raid: false });
                    }
                }
                Dest::Hand | Dest::Trash | Dest::Top => unreachable!("登場ではない行き先"),
            }
        }
    }

    fn apply_acts(&mut self, ctx: usize, targets: &[CardId], acts: &'static [Act]) {
        // 「望む枚数〜移動させる」は、選んだキャラを同時に動かす（Q2530）。
        if targets.len() > 1 && matches!(acts, [Act::MoveLine]) {
            let mut by_owner: [Vec<CardId>; 2] = [Vec::new(), Vec::new()];
            for &t in targets {
                if self.on_field(t) {
                    by_owner[self.cards[t as usize].owner as usize].push(t);
                }
            }
            for (player, cards) in by_owner.into_iter().enumerate() {
                if !cards.is_empty() {
                    self.tasks.push(Task::MoveCards { player: player as u8, cards });
                }
            }
            return;
        }
        for &t in targets {
            for act in acts {
                if !self.on_field(t) {
                    break;
                }
                match act {
                    Act::Activate => self.activate_card(t),
                    Act::Rest => {
                        let own = self.ctxs[ctx].controller == self.cards[t as usize].owner;
                        let c = &mut self.cards[t as usize];
                        if own && !c.rested {
                            c.rested_by_own = true;
                        }
                        c.rested = true;
                    }
                    Act::Freeze => self.cards[t as usize].frozen = true,
                    Act::Ko => self.ko_by_effect(ctx, t),
                    Act::MoveLine => {
                        let player = self.cards[t as usize].owner;
                        self.tasks.push(Task::MoveCards { player, cards: vec![t] });
                    }
                    Act::Bp { amount, per_step } => {
                        let k = match per_step {
                            Some(sid) => self.result(ctx, sid).map_or(0, |r| r.picked.len() as i32),
                            None => 1,
                        };
                        self.cards[t as usize].bp_mod += amount * k;
                    }
                    Act::Grant { effect } => self.cards[t as usize].grants.push(effect.clone()),
                    Act::ToDeckTop => {
                        if !self.leave_to_hand_instead(ctx, t) {
                            self.leave_field(t, Area::Deck);
                        }
                    }
                    Act::FireOnPlay => {
                        let raided = self.is_raided(t);
                        self.fire(t, Event::OnPlay, None, None, raided);
                    }
                    Act::TopToTrash => {
                        let to = if self.leave_to_hand_instead(ctx, t) { Area::Hand } else { Area::Trash };
                        self.leave_top(t, to);
                    }
                    Act::LockMove => self.cards[t as usize].move_lock = Some(self.ctxs[ctx].controller),
                    Act::ToHand => self.leave_field(t, Area::Hand),
                    Act::ToRemoved => {
                        if !self.leave_to_hand_instead(ctx, t) {
                            self.remove_to_area(t);
                        }
                    }
                    Act::FaceDownToTrash => self.trash_one_face_down(t),
                    Act::UnderToTrash => {
                        let pos = self.cards[t as usize].under.iter().position(|&u| !self.cards[u as usize].face_down);
                        if let Some(pos) = pos {
                            let u = self.cards[t as usize].under.remove(pos);
                            self.cards[u as usize].area = Area::Stack;
                            self.put(u, Area::Trash);
                        }
                    }
                    Act::GrantUntilNextTurn { effect } => {
                        let until = self.ctxs[ctx].controller;
                        self.cards[t as usize].long_grants.push((effect.clone(), until));
                    }
                    Act::SilenceUntilNextTurn => self.cards[t as usize].silenced = Some(self.ctxs[ctx].controller),
                    Act::SwapWithSource => {
                        let src = self.ctxs[ctx].source;
                        let player = self.cards[t as usize].owner;
                        if self.on_field(src) && self.cards[src as usize].owner == player && self.line_of(src) != self.line_of(t) {
                            self.tasks.push(Task::MoveCards { player, cards: vec![t, src] });
                        }
                    }
                    Act::BpUntilNextTurn { amount } => {
                        let c = &mut self.cards[t as usize];
                        c.bp_long += amount;
                        c.bp_long_until = self.ctxs[ctx].controller;
                    }
                }
            }
        }
    }

    /// 相手の効果で場を離れる場合に、代わりに手札に戻すか（1ベアトリスが与える効果）。戻したら true。
    fn leave_to_hand_instead(&mut self, ctx: usize, t: CardId) -> bool {
        if self.ctxs[ctx].controller == self.cards[t as usize].owner {
            return false;
        }
        let mut yes = false;
        self.for_each_static(t, |s| yes |= matches!(s, Static::LeaveToHandByOpp));
        if yes {
            self.leave_field(t, Area::Hand);
        }
        yes
    }

    /// 効果で退場させる。相手の効果なら、手札に戻す代わり（1ベアトリス）と、身代わり（4レイドラム）を見る。
    fn ko_by_effect(&mut self, ctx: usize, t: CardId) {
        if self.leave_to_hand_instead(ctx, t) {
            return;
        }
        let owner = self.cards[t as usize].owner;
        if self.ctxs[ctx].controller != owner && matches!(self.decision, Decision::None) {
            let p = &self.players[owner as usize];
            let mut sub = None;
            for &c in p.front.iter().chain(&p.energy) {
                if c == t {
                    continue;
                }
                let mut ok = false;
                self.for_each_static(c, |s| {
                    if let Static::KoSubstitute { filter } = s {
                        ok |= self.matches(t, filter);
                    }
                });
                if ok {
                    sub = Some(c);
                    break;
                }
            }
            if let Some(sub) = sub {
                self.decision = Decision::YesNo { player: owner, purpose: YesNoFor::SubstituteKo { card: t, sub } };
                return;
            }
        }
        self.ko(t);
    }

    /// 移動フェイズや 006 で動かせるキャラ: エナジーLのキャラと、【ステップ】持ちのフロントLのキャラ。
    pub(crate) fn move_candidates(&self, player: u8) -> Vec<CardId> {
        let p = &self.players[player as usize];
        let mut v: Vec<CardId> = p.energy.iter().copied().filter(|&c| self.can_move(c)).collect();
        v.extend(p.front.iter().copied().filter(|&c| self.can_move(c) && self.has_keyword(c, Keyword::Step)));
        v
    }

    /// 移動できるカードか（フィールドと、移動できない効果を受けたキャラは動かない）。
    fn can_move(&self, c: CardId) -> bool {
        let inst = &self.cards[c as usize];
        inst.def.card_type == CardType::Character && inst.move_lock.is_none()
    }

    /// キャラを別のラインへ同時に動かす。移動先が満杯になるなら、先にリムーブエリアへ置くカードを選ぶ（仕様メモ A1）。
    fn move_cards(&mut self, player: u8, cards: Vec<CardId>) {
        let cards: Vec<CardId> = cards
            .into_iter()
            .filter(|&c| self.on_field(c) && self.cards[c as usize].owner == player && self.can_move(c))
            .collect();
        if cards.is_empty() {
            return;
        }
        for line in [Line::Front, Line::Energy] {
            let list = self.line(player, line);
            let out = cards.iter().filter(|&&c| self.line_of(c) == Some(line)).count();
            let incoming = cards.len() - out;
            if list.len() - out + incoming > LINE_MAX {
                let cands = list.iter().copied().filter(|c| !cards.contains(c)).collect();
                self.decision = Decision::Remove { player, cands, purpose: RemoveFor::Move { player, cards } };
                return;
            }
        }
        let moves: Vec<(CardId, Line)> = cards.iter().map(|&c| (c, self.line_of(c).expect("場のカード"))).collect();
        for &(c, from) in &moves {
            self.put(c, area_of(other(from)));
        }
        for (c, from) in moves {
            let raided = self.is_raided(c);
            self.fire(c, Event::OnMoved, Some(from), Some(other(from)), raided);
        }
    }

    /// キャラを登場させる。ラインが満杯なら、先に1枚リムーブエリアへ置く（公式Q&A Q22）。
    fn place(&mut self, card: CardId, line: Line, rested: bool, by_effect: bool) {
        let owner = self.cards[card as usize].owner;
        // フィールドはエナジーLにレストで登場する（A16）。
        // 「このフィールドはアクティブで場に登場させる」は、手札から使ったときだけ（霊王宮）。
        let def = self.cards[card as usize].def;
        let (line, rested) = if def.card_type == CardType::Field {
            (Line::Energy, !(def.enters_active && !by_effect))
        } else {
            (line, rested && !(def.enters_active && !by_effect))
        };
        if self.line(owner, line).len() >= LINE_MAX {
            let cands = self.line(owner, line).clone();
            self.decision = Decision::Remove { player: owner, cands, purpose: RemoveFor::Place { card, line, rested, by_effect } };
            return;
        }
        let under = std::mem::take(&mut self.cards[card as usize].under);
        self.put(card, area_of(line));
        let c = &mut self.cards[card as usize];
        c.under = under;
        c.rested = rested;
        c.by_effect = by_effect;
        c.played_turn = self.turn;
        self.fire(card, Event::OnPlay, None, None, false);
    }

    /// `card` を `onto` に重ねる。重ねたらアクティブにする（Q47）。
    fn raid_stack(&mut self, card: CardId, onto: CardId, by_effect: bool) {
        let owner = self.cards[card as usize].owner;
        let Some(line) = self.line_of(onto) else {
            self.put(card, Area::Trash);
            return;
        };
        // レイド状態の〈ラガン〉〈グレン〉に重ねるときは、一番上を裏向きにしてレイド元の下に置き、
        // レイド元に重ねる（Q2396）。
        let onto = if self.is_raided(onto) {
            let top = onto;
            let base = self.raid_base(top).expect("レイド元");
            let mut under = std::mem::take(&mut self.cards[top as usize].under);
            under.retain(|&u| u != base);
            let rested = self.cards[top as usize].rested;
            {
                let p = &mut self.players[owner as usize];
                let list = match line {
                    Line::Front => &mut p.front,
                    Line::Energy => &mut p.energy,
                };
                let i = list.iter().position(|&x| x == top).expect("場のカード");
                list[i] = base;
            }
            let t = &mut self.cards[top as usize];
            t.area = Area::Under;
            t.face_down = true;
            t.rested = false;
            t.frozen = false;
            t.bp_mod = 0;
            t.grants.clear();
            t.by_effect = false;
            t.move_lock = None;
            under.push(top);
            let b = &mut self.cards[base as usize];
            b.area = area_of(line);
            b.rested = rested;
            b.under = under;
            base
        } else {
            onto
        };
        self.players[owner as usize].raids += 1;
        let rname = self.cards[card as usize].def.name.as_str();
        self.players[owner as usize].raided_names.push(rname);
        self.put(card, Area::Stack);
        let p = &mut self.players[owner as usize];
        p.stack.retain(|&x| x != card);
        let list = match line {
            Line::Front => &mut p.front,
            Line::Energy => &mut p.energy,
        };
        let pos = list.iter().position(|&x| x == onto).expect("重ねる先は場にある");
        list[pos] = card;
        let mut under = vec![onto];
        under.append(&mut self.cards[onto as usize].under);
        let o = &mut self.cards[onto as usize];
        o.area = Area::Under;
        o.rested = false;
        o.frozen = false;
        o.bp_mod = 0;
        o.grants.clear();
        o.by_effect = false;
        o.move_lock = None;
        let c = &mut self.cards[card as usize];
        c.area = area_of(line);
        c.under = under.into();
        c.rested = false;
        c.by_effect = by_effect;
        c.played_turn = self.turn;
        if line == Line::Energy {
            self.decision = Decision::YesNo { player: owner, purpose: YesNoFor::RaidToFront { card, onto } };
        } else {
            self.tasks.push(Task::RaidEvents { card, onto });
        }
    }

    fn raid_events(&mut self, card: CardId, onto: CardId) {
        let owner = self.cards[card as usize].owner;
        self.fire(card, Event::OnPlay, None, None, true);
        let before = self.pending.len();
        self.fire(onto, Event::OnRaidedUpon, None, None, false);
        for p in &mut self.pending[before..] {
            p.event_card = Some(card);
        }
        for steps in self.players[owner as usize].raid_grants.clone() {
            self.pending.push(Pending { controller: owner, source: card, what: PendingWhat::Grant(steps), event_card: Some(card) });
        }
    }

    fn battle(&mut self, attacker: CardId, blocker: Option<CardId>) {
        if !self.on_field(attacker) {
            return;
        }
        let defender = 1 - self.cards[attacker as usize].owner;
        match blocker {
            None => {
                let n = self.keyword_value(attacker, Keyword::Damage).max(1);
                self.tasks.push(Task::Damage { defender, n });
            }
            Some(b) => {
                if !self.on_field(b) {
                    return;
                }
                if self.bp(attacker) < self.bp(b) {
                    let owner = self.cards[attacker as usize].owner as usize;
                    self.players[owner].lost_battle.push(attacker);
                    self.players[owner].attack_lost = true;
                    let raided = self.is_raided(b);
                    self.fire(b, Event::OnBlockWin, None, None, raided);
                    return;
                }
                let raided = self.is_raided(attacker);
                self.fire(attacker, Event::OnBattleWin, None, None, raided);
                let owner = self.cards[attacker as usize].owner as usize;
                let p = &self.players[owner];
                let allies: Vec<CardId> = p.front.iter().chain(&p.energy).copied().filter(|&c| c != attacker).collect();
                for c in allies {
                    let hit = self.cards[c as usize].def.abilities.iter().any(|a| {
                        a.when.event == Event::OnAllyBattleWin && a.when.ally.as_ref().is_none_or(|f| self.matches(attacker, f))
                    });
                    if hit {
                        let raided = self.is_raided(c);
                        self.fire(c, Event::OnAllyBattleWin, None, None, raided);
                    }
                }
                let mut n = 0;
                self.for_each_static(attacker, |s| {
                    if let Static::OnBattleWinDraw { count } = s {
                        n += *count;
                    }
                });
                if n > 0 {
                    self.draw(self.cards[attacker as usize].owner, n);
                }
                // 勝ったら「退場 → 【退場時】→ 【インパクト】」の順（Q74）。
                let impact =
                    if self.has_keyword(b, Keyword::ImpactNullify) { 0 } else { self.keyword_value(attacker, Keyword::Impact) };
                if impact > 0 {
                    self.tasks.push(Task::Damage { defender, n: impact });
                }
                self.ko(b);
            }
        }
    }

    fn damage(&mut self, defender: u8, n: u8) {
        let life = self.players[defender as usize].life.len() as u8;
        let n = n.min(life);
        if n == 0 {
            return;
        }
        if n == life {
            for id in self.players[defender as usize].life.clone() {
                self.put(id, Area::Revealed);
            }
            self.tasks.push(Task::TriggerCheck { player: defender });
        } else {
            self.decision = Decision::PickLife { player: 1 - defender, defender, left: n };
        }
    }

    fn start_phase(&mut self) {
        self.phase = Phase::Start;
        let p = self.active;
        let is_first = p == self.first;
        let pl = &mut self.players[p as usize];
        pl.turns += 1;
        let t = pl.turns;
        pl.ap_total = if is_first { t.min(3) as u8 } else if t <= 2 { 2 } else { 3 };
        pl.ap_active = pl.ap_total;
        let ids: Vec<CardId> = pl.front.iter().chain(&pl.energy).copied().collect();
        for id in ids {
            self.activate_card(id);
        }
        // 「次の自分のターン開始時まで移動できない」が切れる。
        for c in &mut self.cards {
            if c.move_lock == Some(p) {
                c.move_lock = None;
            }
            if c.bp_long != 0 && c.bp_long_until == p {
                c.bp_long = 0;
            }
            if c.silenced == Some(p) {
                c.silenced = None;
            }
            c.long_grants.retain(|(_, until)| *until != p);
        }
        if !(is_first && t == 1) {
            if self.players[p as usize].deck.is_empty() {
                self.winner = Some(1 - p);
                self.end_reason = Some(EndReason::DeckOut);
                return;
            }
            self.draw(p, 1);
        }
        self.tasks.push(Task::EnterMove);
        let pl = &self.players[p as usize];
        if !pl.deck.is_empty() && pl.ap_active >= 1 {
            self.decision = Decision::ExtraDraw { player: p };
        }
    }

    fn end_phase(&mut self) {
        self.phase = Phase::End;
        let p = self.active;
        let pl = &self.players[p as usize];
        let ids: Vec<CardId> = pl.front.iter().chain(&pl.energy).copied().collect();
        for id in ids {
            self.activate_card(id);
        }
        self.tasks.push(Task::NextTurn);
        let hand = self.players[p as usize].hand.to_vec();
        if hand.len() > 8 {
            let n = (hand.len() - 8) as u8;
            self.decision = Decision::Select { player: p, cands: hand, chosen: Vec::new(), min: n, max: n, purpose: SelectFor::HandLimit };
        }
    }

    fn next_turn(&mut self) {
        for c in &mut self.cards {
            c.bp_mod = 0;
            c.grants.clear();
            c.blocks = 0;
            c.rested_by_own = false;
        }
        for p in &mut self.players {
            p.used.clear();
            p.raid_grants.clear();
            p.paid_ap_colors.clear();
            p.raids = 0;
            p.ko_names.clear();
            p.effects.clear();
            p.attacked.clear();
            p.ap_at_attack_start = 0;
            p.attack_started = false;
            p.deck_to_hand_by.clear();
            p.discarded_by_effect = 0;
            p.main_end_discards.clear();
            p.raided_names.clear();
            p.played_from_deck = false;
            p.lost_battle.clear();
        }
        self.once_by_name.clear();
        self.once_per_card.clear();
        self.active = 1 - self.active;
        self.turn += 1;
        if self.turn > self.config.max_turns {
            self.end_reason = Some(EndReason::TurnLimit);
            return;
        }
        self.tasks.push(Task::StartPhase);
        if !self.players[1 - self.active as usize].delayed_ko.is_empty() {
            self.tasks.push(Task::DelayedKo);
        }
    }

    // ---------- 行動を受け取る ----------

    pub(crate) fn apply(&mut self, action: &Action) {
        let d = std::mem::replace(&mut self.decision, Decision::None);
        match (d, action) {
            (Decision::Mulligan { player }, Action::Mulligan { redraw }) => {
                if *redraw {
                    let old = self.players[player as usize].hand.clone();
                    self.draw(player, 7);
                    for id in old {
                        self.put(id, Area::Deck);
                    }
                    let mut deck = std::mem::take(&mut self.players[player as usize].deck);
                    self.rng.shuffle(&mut deck);
                    self.players[player as usize].deck = deck;
                    self.forget_deck_order(player);
                }
            }
            (Decision::ExtraDraw { player }, Action::ExtraDraw { use_it }) => {
                if *use_it {
                    self.players[player as usize].ap_active -= 1;
                    self.draw(player, 1);
                }
            }
            (Decision::Move { player, mut selected }, Action::ToggleMove { card }) => {
                match selected.iter().position(|c| c == card) {
                    Some(pos) => {
                        selected.remove(pos);
                    }
                    None => selected.push(*card),
                }
                self.decision = Decision::Move { player, selected };
            }
            (Decision::Move { player, selected }, Action::ConfirmMoves) => {
                self.tasks.push(Task::EnterMain);
                if !selected.is_empty() {
                    self.tasks.push(Task::MoveCards { player, cards: selected });
                }
            }
            (Decision::Main { player }, a) => self.main_action(player, a),
            (Decision::Attack { player }, Action::Attack { card }) => {
                self.declare_attack(player, *card);
                self.tasks.push(Task::EnterAttack);
                self.tasks.push(Task::AttackEnd { attacker: *card });
                self.tasks.push(Task::AfterAttack { attacker: *card });
                let raided = self.is_raided(*card);
                self.fire(*card, Event::OnAttack, None, None, raided);
            }
            (Decision::Attack { player }, Action::Snipe { card, target }) => {
                // 【狙い撃ち】: 指定したキャラとバトルする。ブロックされない（A22）。
                self.declare_attack(player, *card);
                self.tasks.push(Task::EnterAttack);
                self.tasks.push(Task::AttackEnd { attacker: *card });
                self.tasks.push(Task::Battle { attacker: *card, blocker: Some(*target) });
                let raided = self.is_raided(*card);
                self.fire(*card, Event::OnAttack, None, None, raided);
            }
            (Decision::Attack { .. }, Action::EndAttack) => {
                self.tasks.push(Task::EndPhase);
                self.tasks.push(Task::FireEndOfAttack);
            }
            (Decision::Block { attacker, .. }, Action::Block { card }) => {
                let first = self.cards[*card as usize].blocks == 0;
                self.cards[*card as usize].blocks += 1;
                self.cards[*card as usize].rested = !(first && self.has_keyword(*card, Keyword::DoubleBlock));
                self.tasks.push(Task::Battle { attacker, blocker: Some(*card) });
                let raided = self.is_raided(*card);
                self.fire(*card, Event::OnBlock, None, None, raided);
                let raided = self.is_raided(attacker);
                self.fire(attacker, Event::OnBlocked, None, None, raided);
            }
            (Decision::Block { attacker, .. }, Action::NoBlock) => {
                self.tasks.push(Task::Battle { attacker, blocker: None });
                let raided = self.is_raided(attacker);
                self.fire(attacker, Event::OnUnblocked, None, None, raided);
            }
            (Decision::PickLife { player, defender, left }, Action::PickLife { card }) => {
                self.put(*card, Area::Revealed);
                if left > 1 {
                    self.decision = Decision::PickLife { player, defender, left: left - 1 };
                } else {
                    self.tasks.push(Task::TriggerCheck { player: defender });
                }
            }
            (Decision::TriggerCheck { player }, Action::UseTrigger { card, mode }) => {
                self.tasks.push(Task::TriggerCheck { player });
                self.tasks.push(Task::TrashIfRevealed { card: *card });
                let ctx = self.new_ctx(player, *card, None, false, *mode);
                let steps = &self.cards[*card as usize].def.trigger.steps;
                self.tasks.push(Task::Steps { ctx, steps, idx: 0 });
            }
            (Decision::TriggerCheck { player }, Action::SkipTrigger { card }) => {
                self.put(*card, Area::Trash);
                self.tasks.push(Task::TriggerCheck { player });
            }
            (Decision::Select { player, cands, mut chosen, min, max, purpose }, Action::Select { card }) => {
                chosen.push(*card);
                self.decision = Decision::Select { player, cands, chosen, min, max, purpose };
            }
            (Decision::Select { player, chosen, purpose, .. }, Action::DoneSelecting) => {
                self.done_selecting(player, chosen, purpose);
            }
            (Decision::YesNo { player, purpose }, Action::Yes | Action::No) => {
                let yes = *action == Action::Yes;
                match purpose {
                    YesNoFor::May { ctx, id, steps } => {
                        self.record(ctx, Some(id), Vec::new(), Vec::new(), yes);
                        if yes {
                            self.tasks.push(Task::Steps { ctx, steps, idx: 0 });
                        }
                    }
                    YesNoFor::PayAp { ctx, id, amount, steps } => {
                        self.record(ctx, Some(id), Vec::new(), Vec::new(), yes);
                        if yes {
                            self.pay_ap_by_effect(ctx, amount);
                            self.tasks.push(Task::Steps { ctx, steps, idx: 0 });
                        }
                    }
                    YesNoFor::ReplaceLeave { card, to } => {
                        if yes {
                            self.trash_one_face_down(card);
                        } else if to == Area::Trash {
                            self.ko_now(card);
                        } else {
                            self.leave_field(card, to);
                        }
                    }
                    YesNoFor::SubstituteKo { card, sub } => {
                        self.ko(if yes { sub } else { card });
                    }
                    YesNoFor::RaidToFront { card, onto } => {
                        self.tasks.push(Task::RaidEvents { card, onto });
                        if yes {
                            self.tasks.push(Task::MoveCards { player, cards: vec![card] });
                        }
                    }
                }
            }
            (Decision::Choice { purpose, player, .. }, Action::ChooseOption { index }) => match purpose {
                OptionFor::Instead { ctx, targets, acts, instead } => {
                    let acts = if *index == 1 { instead } else { acts };
                    self.tasks.push(Task::ApplyActs { ctx, targets, acts });
                }
                OptionFor::ActivateAp { player, lo } => self.players[player as usize].ap_active += lo + index,
                OptionFor::PlaceLine { card, rested, raid_onto } => match *index {
                    0 => self.tasks.push(Task::Place { card, line: Line::Front, rested, by_effect: true }),
                    1 => self.tasks.push(Task::Place { card, line: Line::Energy, rested, by_effect: true }),
                    i => self.tasks.push(Task::RaidStack { card, onto: raid_onto[i as usize - 2], by_effect: true }),
                },
                OptionFor::Mill { ctx, id, lo } => self.mill(ctx, id, lo + index),
                OptionFor::Choose { ctx, sets, options } => self.run_choice(ctx, options, &sets[*index as usize]),
                OptionFor::Declare { ctx, id, count, optional, rest } => {
                    let ctrl = self.ctxs[ctx].controller;
                    if count == 1 && !optional && rest == DeclareRest::Top {
                        // 1枚だけ公開し、同じなら手札に加える。違えば山札の上に戻す（そのまま。A30）。
                        let src = self.ctxs[ctx].source;
                        let mut got = Vec::new();
                        if let Some(&top) = self.players[ctrl as usize].deck.last() {
                            if self.cards[top as usize].def.req == *index {
                                self.put(top, Area::Hand);
                                self.players[ctrl as usize].deck_to_hand_by.push(self.cards[src as usize].def);
                                got.push(top);
                            }
                        }
                        let done = !got.is_empty();
                        self.record(ctx, id, got, Vec::new(), done);
                        return;
                    }
                    // 公開して、数が同じカードを手札に加える。残りは山札の上（見た順のまま）か場外へ。
                    for _ in 0..count {
                        let Some(&top) = self.players[ctrl as usize].deck.last() else { break };
                        self.put(top, Area::Looking);
                    }
                    let cands: Vec<CardId> =
                        self.players[ctrl as usize].looking.iter().copied().filter(|&c| self.cards[c as usize].def.req == *index).collect();
                    let rest = match rest {
                        DeclareRest::Top => RestTo::Top,
                        DeclareRest::Trash => RestTo::Trash,
                    };
                    if cands.is_empty() {
                        self.finish_look(ctx, id, &[], Dest::Hand, rest);
                    } else if count == 1 && !optional {
                        self.finish_look(ctx, id, &cands, Dest::Hand, rest);
                    } else {
                        let min = if optional { 0 } else { 1 };
                        let purpose = SelectFor::LookPick { ctx, id, to: Dest::Hand, rest };
                        self.decision = Decision::Select { player: ctrl, cands, chosen: Vec::new(), min, max: 1, purpose };
                    }
                }
                OptionFor::RevealPlay { card, raid_onto } => match *index {
                    0 => self.put(card, Area::Hand),
                    1 => {
                        self.players[player as usize].played_from_deck = true;
                        self.tasks.push(Task::Place { card, line: Line::Front, rested: true, by_effect: true });
                    }
                    2 => {
                        self.players[player as usize].played_from_deck = true;
                        self.tasks.push(Task::Place { card, line: Line::Energy, rested: true, by_effect: true });
                    }
                    i => {
                        self.players[player as usize].played_from_deck = true;
                        self.tasks.push(Task::RaidStack { card, onto: raid_onto[i as usize - 3], by_effect: true });
                    }
                },
            },
            (Decision::Remove { purpose, .. }, Action::Remove { card }) => {
                self.remove_to_area(*card);
                self.tasks.push(match purpose {
                    RemoveFor::Move { player, cards } => Task::MoveCards { player, cards },
                    RemoveFor::Place { card, line, rested, by_effect } => Task::Place { card, line, rested, by_effect },
                });
            }
            (Decision::ResolveOrder { player }, Action::Resolve { index }) => {
                let pos = (0..self.pending.len())
                    .filter(|&i| self.pending[i].controller == player)
                    .nth(*index as usize)
                    .expect("処理待ちの効果");
                self.start_pending(pos);
            }
            (Decision::Halt, Action::Continue) => {}
            (d, a) => panic!("場面 {} では {a:?} を受け付けません", d.kind()),
        }
    }

    fn pay_and_record(&mut self, player: u8, card: CardId, via_raid: bool) {
        let cost = self.ap_cost_for(card, via_raid);
        // 次に使うカードの軽減は、条件に合うカードを1枚使ったところで終わる（A26）。
        let effects = std::mem::take(&mut self.players[player as usize].effects);
        let mut kept = Vec::new();
        let (mut ap_used, mut req_used) = (false, false);
        for e in effects {
            let consumed = match &e {
                PlayerEffect::NextApDown { filter, raid_only, .. } if !ap_used && (via_raid || !*raid_only) && self.matches(card, filter) => {
                    ap_used = true;
                    true
                }
                PlayerEffect::NextReqDown { filter, .. } if !req_used && self.matches(card, filter) => {
                    req_used = true;
                    true
                }
                _ => false,
            };
            if !consumed {
                kept.push(e);
            }
        }
        let p = &mut self.players[player as usize];
        p.effects = kept.into();
        p.ap_active -= cost;
        p.used.push(Used { card, via_raid, ap_paid: cost });
    }

    /// 効果でAPを払う（「紫のカードの効果でAPを支払っている」の記録も残す）。
    fn pay_ap_by_effect(&mut self, ctx: usize, amount: u8) {
        let (ctrl, src) = (self.ctxs[ctx].controller, self.ctxs[ctx].source);
        let color = self.cards[src as usize].def.color;
        let p = &mut self.players[ctrl as usize];
        p.ap_active -= amount.min(p.ap_active);
        if !p.paid_ap_colors.contains(&color) {
            p.paid_ap_colors.push(color);
        }
    }

    fn main_action(&mut self, player: u8, a: &Action) {
        match *a {
            Action::Play { card, line } => {
                self.pay_and_record(player, card, false);
                self.put(card, Area::Stack);
                self.tasks.push(Task::EnterMain);
                self.tasks.push(Task::Place { card, line, rested: true, by_effect: false });
            }
            Action::Raid { card, onto } => {
                self.pay_and_record(player, card, true);
                self.tasks.push(Task::EnterMain);
                self.tasks.push(Task::RaidStack { card, onto, by_effect: false });
            }
            Action::UseEvent { card } => {
                self.pay_and_record(player, card, false);
                self.put(card, Area::Stack);
                self.tasks.push(Task::EnterMain);
                self.tasks.push(Task::TrashFromStack { card });
                let def = self.cards[card as usize].def;
                let ctx = self.new_ctx(player, card, None, false, TrigMode::Normal);
                for ab in def.abilities.iter().filter(|ab| ab.when.event == Event::EventUse) {
                    self.tasks.push(Task::Steps { ctx, steps: &ab.steps, idx: 0 });
                }
            }
            Action::Activate { card, ability } => {
                let ab = self.activate_abilities(card).nth(ability as usize).expect("【起動メイン】");
                self.tasks.push(Task::EnterMain);
                let def = self.cards[card as usize].def;
                let by_char = def.card_type == CardType::Character;
                let ctx = self.new_ctx(player, card, None, by_char, TrigMode::Normal);
                if let Some(l) = &ab.limit {
                    if l.once_per_turn {
                        self.once_per_card.push((card, ab.id.as_str()));
                    }
                    if l.once_per_turn_by_name {
                        self.once_by_name.push((player, def.name.as_str(), ab.id.as_str()));
                    }
                }
                let mut discard = None;
                for cost in &ab.when.costs {
                    match cost {
                        Cost::RestSelf => {
                            // 支払いの【レストにする】も「自分の効果でアクティブからレストになった」に含める（ユーザー回答 2026-12-22）。
                            self.cards[card as usize].rested = true;
                            self.cards[card as usize].rested_by_own = true;
                        }
                        Cost::Discard { count, filter } => discard = Some((*count, filter)),
                        Cost::PayAp { amount } => self.pay_ap_by_effect(ctx, *amount),
                        Cost::KoSelf => self.ko(card),
                    }
                }
                if let Some((n, filter)) = discard {
                    let cands: Vec<CardId> =
                        self.players[player as usize].hand.iter().copied().filter(|&c| self.matches(c, filter)).collect();
                    let purpose = SelectFor::ActivateDiscard { ctx, steps: &ab.steps };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min: n, max: n, purpose };
                } else {
                    self.tasks.push(Task::Steps { ctx, steps: &ab.steps, idx: 0 });
                }
            }
            Action::EndMain => {
                self.tasks.push(Task::EnterAttack);
                self.tasks.push(Task::MainEnd);
            }
            ref other => panic!("メインフェイズでは {other:?} を受け付けません"),
        }
    }

    /// カードの【起動メイン】の効果（番号は Activate の ability）。
    pub fn activate_abilities(&self, card: CardId) -> impl Iterator<Item = &'static Ability> {
        let def: &'static Card = self.cards[card as usize].def;
        def.abilities.iter().filter(|ab| ab.when.event == Event::ActivateMain)
    }

    fn done_selecting(&mut self, player: u8, chosen: Vec<CardId>, purpose: SelectFor) {
        match purpose {
            SelectFor::ActOn { ctx, acts, instead, id } => {
                self.record(ctx, id, chosen.clone(), Vec::new(), !chosen.is_empty());
                if chosen.is_empty() {
                    return;
                }
                // 相手の〈ナツキ・スバル〉を選んだら、手札を1枚場外に置く（A31）。
                let ctrl = self.ctxs[ctx].controller;
                let n = chosen.iter().filter(|&&c| self.cards[c as usize].owner != ctrl && self.protected(c)).count() as u8;
                if let Some(ins) = instead {
                    let (ctrl, src) = (self.ctxs[ctx].controller, self.ctxs[ctx].source);
                    if self.cond(&ins.cond, ctrl, src) {
                        if ins.optional {
                            let purpose = OptionFor::Instead { ctx, targets: chosen, acts, instead: &ins.acts };
                            self.decision = Decision::Choice { player, n: 2, purpose };
                        } else {
                            self.tasks.push(Task::ApplyActs { ctx, targets: chosen, acts: &ins.acts });
                        }
                        return;
                    }
                }
                self.tasks.push(Task::ApplyActs { ctx, targets: chosen, acts });
                if n > 0 {
                    self.tasks.push(Task::ProtectCost { player: ctrl, n });
                }
            }
            SelectFor::LookPick { ctx, id, to, rest } => self.finish_look(ctx, id, &chosen, to, rest),
            SelectFor::LookOrder { .. } => {
                for c in chosen {
                    self.put(c, Area::Deck);
                }
            }
            SelectFor::Fetch { ctx, id, to } => {
                self.record(ctx, id, chosen.clone(), Vec::new(), !chosen.is_empty());
                match to {
                    Dest::Hand => {
                        for c in chosen {
                            self.put(c, Area::Hand);
                        }
                    }
                    Dest::Trash => {
                        let by = Some((self.ctxs[ctx].controller, self.cards[self.ctxs[ctx].source as usize].def.color));
                        for c in chosen {
                            if self.cards[c as usize].area == Area::Hand {
                                self.discard_from_hand(c, by);
                            } else {
                                self.put(c, Area::Trash);
                            }
                        }
                    }
                    Dest::Top => {
                        for c in chosen {
                            self.put(c, Area::Deck);
                        }
                    }
                    _ => self.place_from(&chosen, to),
                }
            }
            SelectFor::HandToTop { ctx, id } => {
                self.record(ctx, id, chosen.clone(), Vec::new(), !chosen.is_empty());
                for c in chosen {
                    self.put(c, Area::Deck);
                }
            }
            SelectFor::ToRemoved { ctx, id } => {
                self.record(ctx, id, chosen.clone(), Vec::new(), !chosen.is_empty());
                for c in chosen {
                    self.put(c, Area::Removed);
                }
            }
            SelectFor::Transfer { card } => {
                // 一番上のカードだけを、選んだキャラにレイドさせる。元の場所には下のカードが残る（A25）。
                if let Some(&onto) = chosen.first() {
                    if self.on_field(card) && self.is_raided(card) {
                        self.leave_top(card, Area::Stack);
                        self.tasks.push(Task::RaidStack { card, onto, by_effect: true });
                    }
                }
            }
            SelectFor::ProtectCost => {
                for c in chosen {
                    self.discard_from_hand(c, None);
                }
            }
            SelectFor::DiscardRecord { ctx, id } => {
                self.record(ctx, Some(id), chosen.clone(), Vec::new(), !chosen.is_empty());
                let by = Some((self.ctxs[ctx].controller, self.cards[self.ctxs[ctx].source as usize].def.color));
                for c in chosen {
                    self.discard_from_hand(c, by);
                }
            }
            SelectFor::Discard { by } => {
                for c in chosen {
                    self.discard_from_hand(c, by);
                }
            }
            SelectFor::MassMove => {
                if !chosen.is_empty() {
                    self.tasks.push(Task::MoveCards { player, cards: chosen });
                }
            }
            SelectFor::PlayFromHand { rested, allow_raid } => {
                for &c in chosen.iter().rev() {
                    self.put(c, Area::Stack);
                    self.tasks.push(Task::AskLine { card: c, rested, raid: allow_raid });
                }
            }
            SelectFor::RaidOntoSelf { onto, bp } => {
                if let Some(&card) = chosen.first() {
                    self.tasks.push(Task::AddBp { card, amount: bp });
                    self.put(card, Area::Stack);
                    self.tasks.push(Task::RaidStack { card, onto, by_effect: true });
                }
            }
            SelectFor::RaidTarget { card } => {
                if let Some(&onto) = chosen.first() {
                    self.tasks.push(Task::RaidStack { card, onto, by_effect: true });
                }
            }
            SelectFor::HandLimit => {
                for c in chosen {
                    self.put(c, Area::Removed);
                }
            }
            SelectFor::ActivateDiscard { ctx, steps } => {
                let by = Some((self.ctxs[ctx].controller, self.cards[self.ctxs[ctx].source as usize].def.color));
                for c in chosen {
                    self.discard_from_hand(c, by);
                }
                self.tasks.push(Task::Steps { ctx, steps, idx: 0 });
            }
        }
    }

    /// アタックするキャラを指定してレストにする。【2回アタック】なら、このターン初めてのアタックでアクティブにする（Q79）。
    fn declare_attack(&mut self, player: u8, card: CardId) {
        let first = !self.players[player as usize].attacked.contains(&card);
        self.cards[card as usize].rested = true;
        self.players[player as usize].attacked.push(card);
        if first && self.has_keyword(card, Keyword::DoubleAttack) {
            self.cards[card as usize].rested = false;
        }
        // 与えられた「【アタック時】カードを1枚まで引く。」（030）。引くかどうかは選ばず、いつも引く（簡略化）。
        let mut n = 0;
        self.for_each_static(card, |s| {
            if let Static::OnAttackDraw { count } = s {
                n += *count;
            }
        });
        if n > 0 {
            self.draw(player, n);
        }
    }

    /// 手札のカードを場外に置く。`by` は置かせた効果のプレイヤーとカードの色（効果でなければ None）。
    /// 自分の効果なら「このターン中に自分の効果で手札を場外に置いた枚数」に数え、【手札から場外に置かれた時】を発動する。
    pub(crate) fn discard_from_hand(&mut self, card: CardId, by: Option<(u8, Color)>) {
        let owner = self.cards[card as usize].owner;
        self.put(card, Area::Trash);
        if by.is_some_and(|(p, _)| p == owner) {
            let p = &mut self.players[owner as usize];
            p.discarded_by_effect = p.discarded_by_effect.saturating_add(1);
        }
        self.cards[card as usize].discarded_by = by;
        self.fire(card, Event::OnDiscardedFromHand, None, None, false);
    }
}
