//! 処理を進める部分。行動を受け取る `apply` と、自動で進める `run`。

use super::*;
use crate::card::{CardState, CardType, Event, Keyword, StepIf};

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
                // 条件は処理する時点で確かめる（仕様メモ 014）。
                if let Some(c) = &ab.condition {
                    if !self.cond(c, pd.controller, pd.source) {
                        return;
                    }
                }
                if once {
                    self.once_by_name.push(key);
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
            Task::Place { card, line, rested } => self.place(card, line, rested),
            Task::AskLine { card, rested } => {
                let player = self.cards[card as usize].owner;
                self.decision = Decision::Choice { player, n: 2, purpose: OptionFor::PlaceLine { card, rested } };
            }
            Task::RaidStack { card, onto } => self.raid_stack(card, onto),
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
                self.decision = Decision::Attack { player: self.active };
            }
            Task::AfterAttack { attacker } => {
                if self.cards[attacker as usize].area == Area::Front {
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
        let Some(w) = w else { return true };
        let c = &self.ctxs[ctx];
        if let Some(id) = &w.step {
            let r = c.results.iter().rev().find(|r| r.0 == id);
            if w.picked.is_some_and(|p| r.map_or(0, |r| r.1) < p) {
                return false;
            }
            if w.done.is_some_and(|d| r.is_some_and(|r| r.2) != d) {
                return false;
            }
        }
        if let Some(cond) = &w.cond {
            if !self.cond(cond, c.controller, c.source) {
                return false;
            }
        }
        true
    }

    fn exec_step(&mut self, ctx: usize, step: &'static Step) {
        let (ctrl, src, by_char) = {
            let c = &self.ctxs[ctx];
            (c.controller, c.source, c.by_char)
        };
        let player = ctrl;
        match step {
            Step::Draw { count, when } => {
                if self.step_if_ok(ctx, when) {
                    self.draw(ctrl, *count);
                }
            }
            Step::Discard { count, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                let hand = self.players[ctrl as usize].hand.clone();
                let n = (*count).min(hand.len() as u8);
                if n > 0 {
                    self.decision = Decision::Select { player, cands: hand, chosen: Vec::new(), min: n, max: n, purpose: SelectFor::Discard };
                }
            }
            Step::LookTop { id, count, pick, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                for _ in 0..*count {
                    let Some(&top) = self.players[ctrl as usize].deck.last() else { break };
                    self.put(top, Area::Looking);
                }
                let cands: Vec<CardId> =
                    self.players[ctrl as usize].looking.iter().copied().filter(|&c| self.matches(c, &pick.filter)).collect();
                let max = pick.max.min(cands.len() as u8);
                let min = pick.min.min(max);
                if max == 0 {
                    self.finish_look(ctx, id.as_deref(), &[]);
                } else {
                    let purpose = SelectFor::LookPick { ctx, id: id.as_deref() };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min, max, purpose };
                }
            }
            Step::ActOn { target, acts, instead_if, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                if target.this || target.event_card {
                    let t = if target.this { Some(src) } else { self.ctxs[ctx].event_card };
                    let targets: Vec<CardId> = t.into_iter().filter(|&t| self.on_field(t)).collect();
                    self.tasks.push(Task::ApplyActs { ctx, targets, acts });
                    return;
                }
                let cands = self.candidates(ctrl, src, by_char, target);
                if target.all {
                    self.tasks.push(Task::ApplyActs { ctx, targets: cands, acts });
                    return;
                }
                let max = target.max.unwrap_or(1).min(cands.len() as u8);
                let min = target.min.unwrap_or(1).min(max);
                if max > 0 {
                    let purpose = SelectFor::ActOn { ctx, acts, instead: instead_if.as_ref() };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min, max, purpose };
                }
            }
            Step::ActivateAp { min, max, when } => {
                if !self.step_if_ok(ctx, when) {
                    return;
                }
                let p = &mut self.players[ctrl as usize];
                let hi = (*max).min(p.ap_total - p.ap_active);
                let lo = (*min).min(hi);
                if lo == hi {
                    p.ap_active += lo;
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
            Step::PlayFromHand { min, max, state, filter } => {
                let cands: Vec<CardId> = self.players[ctrl as usize]
                    .hand
                    .iter()
                    .copied()
                    .filter(|&c| {
                        let def = self.cards[c as usize].def;
                        // APは払わない（Q106）。必要エナジーも、カードに「必要エナジーを満たし」と
                        // 書かれていなければ要らない（仕様メモ A14）。
                        def.card_type == CardType::Character && self.matches(c, filter)
                    })
                    .collect();
                let max = (*max).min(cands.len() as u8);
                let min = (*min).min(max);
                if max > 0 {
                    let purpose = SelectFor::PlayFromHand { rested: *state == CardState::Rest };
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
                if self.cards[src as usize].area == Area::Revealed {
                    self.put(src, Area::Hand);
                }
            }
        }
    }

    fn finish_look(&mut self, ctx: usize, id: Option<&'static str>, chosen: &[CardId]) {
        let ctrl = self.ctxs[ctx].controller;
        for &c in chosen {
            self.put(c, Area::Hand);
        }
        // 残りは山札の下へ（見た順のまま）。
        let rest = self.players[ctrl as usize].looking.clone();
        for c in rest.into_iter().rev() {
            self.put_bottom(c);
        }
        if let Some(id) = id {
            self.ctxs[ctx].results.push((id, chosen.len() as u8, true));
        }
    }

    fn apply_acts(&mut self, _ctx: usize, targets: &[CardId], acts: &'static [Act]) {
        for &t in targets {
            for act in acts {
                if !self.on_field(t) {
                    break;
                }
                match act {
                    Act::Activate => self.activate_card(t),
                    Act::Rest => self.cards[t as usize].rested = true,
                    Act::Freeze => self.cards[t as usize].frozen = true,
                    Act::Ko => self.ko(t),
                    Act::MoveLine => {
                        let player = self.cards[t as usize].owner;
                        self.tasks.push(Task::MoveCards { player, cards: vec![t] });
                    }
                    Act::Bp { amount } => self.cards[t as usize].bp_mod += amount,
                    Act::Grant { effect } => self.cards[t as usize].grants.push(effect.clone()),
                }
            }
        }
    }

    /// 移動フェイズや 006 で動かせるキャラ: エナジーLのキャラと、【ステップ】持ちのフロントLのキャラ。
    pub(crate) fn move_candidates(&self, player: u8) -> Vec<CardId> {
        let p = &self.players[player as usize];
        let mut v = p.energy.clone();
        v.extend(p.front.iter().copied().filter(|&c| self.has_keyword(c, Keyword::Step)));
        v
    }

    /// キャラを別のラインへ同時に動かす。移動先が満杯になるなら、先にリムーブエリアへ置くカードを選ぶ（仕様メモ A1）。
    fn move_cards(&mut self, player: u8, cards: Vec<CardId>) {
        let cards: Vec<CardId> =
            cards.into_iter().filter(|&c| self.on_field(c) && self.cards[c as usize].owner == player).collect();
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
    fn place(&mut self, card: CardId, line: Line, rested: bool) {
        let owner = self.cards[card as usize].owner;
        if self.line(owner, line).len() >= LINE_MAX {
            let cands = self.line(owner, line).clone();
            self.decision = Decision::Remove { player: owner, cands, purpose: RemoveFor::Place { card, line, rested } };
            return;
        }
        self.put(card, area_of(line));
        self.cards[card as usize].rested = rested;
        self.fire(card, Event::OnPlay, None, None, false);
    }

    /// `card` を `onto` に重ねる。重ねたらアクティブにする（Q47）。
    fn raid_stack(&mut self, card: CardId, onto: CardId) {
        let owner = self.cards[card as usize].owner;
        let Some(line) = self.line_of(onto) else {
            self.put(card, Area::Trash);
            return;
        };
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
        let c = &mut self.cards[card as usize];
        c.area = area_of(line);
        c.under = under;
        c.rested = false;
        if line == Line::Energy {
            self.decision = Decision::YesNo { player: owner, purpose: YesNoFor::RaidToFront { card, onto } };
        } else {
            self.tasks.push(Task::RaidEvents { card, onto });
        }
    }

    fn raid_events(&mut self, card: CardId, onto: CardId) {
        let owner = self.cards[card as usize].owner;
        self.fire(card, Event::OnPlay, None, None, true);
        self.fire(onto, Event::OnRaidedUpon, None, None, false);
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
                if !self.on_field(b) || self.bp(attacker) < self.bp(b) {
                    return;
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
        let hand = self.players[p as usize].hand.clone();
        if hand.len() > 8 {
            let n = (hand.len() - 8) as u8;
            self.decision = Decision::Select { player: p, cands: hand, chosen: Vec::new(), min: n, max: n, purpose: SelectFor::HandLimit };
        }
    }

    fn next_turn(&mut self) {
        for c in &mut self.cards {
            c.bp_mod = 0;
            c.grants.clear();
        }
        for p in &mut self.players {
            p.used.clear();
            p.raid_grants.clear();
        }
        self.once_by_name.clear();
        self.active = 1 - self.active;
        self.turn += 1;
        if self.turn > self.config.max_turns {
            self.end_reason = Some(EndReason::TurnLimit);
            return;
        }
        self.tasks.push(Task::StartPhase);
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
            (Decision::Attack { .. }, Action::Attack { card }) => {
                self.cards[*card as usize].rested = true;
                self.tasks.push(Task::EnterAttack);
                self.tasks.push(Task::AfterAttack { attacker: *card });
                let raided = self.is_raided(*card);
                self.fire(*card, Event::OnAttack, None, None, raided);
            }
            (Decision::Attack { .. }, Action::EndAttack) => {
                self.tasks.push(Task::EndPhase);
                self.tasks.push(Task::FireEndOfAttack);
            }
            (Decision::Block { attacker, .. }, Action::Block { card }) => {
                self.cards[*card as usize].rested = true;
                self.tasks.push(Task::Battle { attacker, blocker: Some(*card) });
            }
            (Decision::Block { attacker, .. }, Action::NoBlock) => {
                self.tasks.push(Task::Battle { attacker, blocker: None });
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
                        self.ctxs[ctx].results.push((id, 0, yes));
                        if yes {
                            self.tasks.push(Task::Steps { ctx, steps, idx: 0 });
                        }
                    }
                    YesNoFor::RaidToFront { card, onto } => {
                        self.tasks.push(Task::RaidEvents { card, onto });
                        if yes {
                            self.tasks.push(Task::MoveCards { player, cards: vec![card] });
                        }
                    }
                }
            }
            (Decision::Choice { purpose, .. }, Action::ChooseOption { index }) => match purpose {
                OptionFor::Instead { ctx, targets, acts, instead } => {
                    let acts = if *index == 1 { instead } else { acts };
                    self.tasks.push(Task::ApplyActs { ctx, targets, acts });
                }
                OptionFor::ActivateAp { player, lo } => self.players[player as usize].ap_active += lo + index,
                OptionFor::PlaceLine { card, rested } => {
                    let line = if *index == 0 { Line::Front } else { Line::Energy };
                    self.tasks.push(Task::Place { card, line, rested });
                }
            },
            (Decision::Remove { purpose, .. }, Action::Remove { card }) => {
                self.remove_to_area(*card);
                self.tasks.push(match purpose {
                    RemoveFor::Move { player, cards } => Task::MoveCards { player, cards },
                    RemoveFor::Place { card, line, rested } => Task::Place { card, line, rested },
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
        let cost = self.ap_cost(card);
        let p = &mut self.players[player as usize];
        p.ap_active -= cost;
        p.used.push(Used { card, via_raid });
    }

    fn main_action(&mut self, player: u8, a: &Action) {
        match *a {
            Action::Play { card, line } => {
                self.pay_and_record(player, card, false);
                self.put(card, Area::Stack);
                self.tasks.push(Task::EnterMain);
                self.tasks.push(Task::Place { card, line, rested: true });
            }
            Action::Raid { card, onto } => {
                self.pay_and_record(player, card, true);
                self.tasks.push(Task::EnterMain);
                self.tasks.push(Task::RaidStack { card, onto });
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
                let ctx = self.new_ctx(player, card, None, true, TrigMode::Normal);
                let mut discard = 0;
                for cost in &ab.when.costs {
                    match cost {
                        crate::card::Cost::RestSelf => self.cards[card as usize].rested = true,
                        crate::card::Cost::Discard { count } => discard += count,
                    }
                }
                if discard > 0 {
                    let cands = self.players[player as usize].hand.clone();
                    let purpose = SelectFor::ActivateDiscard { ctx, steps: &ab.steps };
                    self.decision = Decision::Select { player, cands, chosen: Vec::new(), min: discard, max: discard, purpose };
                } else {
                    self.tasks.push(Task::Steps { ctx, steps: &ab.steps, idx: 0 });
                }
            }
            Action::EndMain => self.tasks.push(Task::EnterAttack),
            ref other => panic!("メインフェイズでは {other:?} を受け付けません"),
        }
    }

    /// カードの【起動メイン】の効果（番号は Activate の ability）。
    pub(crate) fn activate_abilities(&self, card: CardId) -> impl Iterator<Item = &'static Ability> {
        let def: &'static Card = self.cards[card as usize].def;
        def.abilities.iter().filter(|ab| ab.when.event == Event::ActivateMain)
    }

    fn done_selecting(&mut self, player: u8, chosen: Vec<CardId>, purpose: SelectFor) {
        match purpose {
            SelectFor::ActOn { ctx, acts, instead } => {
                if chosen.is_empty() {
                    return;
                }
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
            }
            SelectFor::LookPick { ctx, id } => self.finish_look(ctx, id, &chosen),
            SelectFor::Discard => {
                for c in chosen {
                    self.put(c, Area::Trash);
                }
            }
            SelectFor::MassMove => {
                if !chosen.is_empty() {
                    self.tasks.push(Task::MoveCards { player, cards: chosen });
                }
            }
            SelectFor::PlayFromHand { rested } => {
                for &c in chosen.iter().rev() {
                    self.put(c, Area::Stack);
                    self.tasks.push(Task::AskLine { card: c, rested });
                }
            }
            SelectFor::RaidTarget { card } => {
                if let Some(&onto) = chosen.first() {
                    self.tasks.push(Task::RaidStack { card, onto });
                }
            }
            SelectFor::HandLimit => {
                for c in chosen {
                    self.put(c, Area::Removed);
                }
            }
            SelectFor::ActivateDiscard { ctx, steps } => {
                for c in chosen {
                    self.put(c, Area::Trash);
                }
                self.tasks.push(Task::Steps { ctx, steps, idx: 0 });
            }
        }
    }
}
