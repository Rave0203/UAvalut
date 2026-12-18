//! 盤面を調べる処理（BP、エナジー、条件、対象の候補など）と、カードを動かす基本の処理。

use super::*;
use crate::card::{CardType, Color, Condition, Event, Filter, Keyword, PlayerEffect, Side, Target, Untargetable, Zone};

impl State {
    // ---------- カードの置き場所 ----------

    pub(crate) fn list_mut(&mut self, owner: u8, area: Area) -> Option<&mut Vec<CardId>> {
        let p = &mut self.players[owner as usize];
        Some(match area {
            Area::Hand => &mut p.hand,
            Area::Front => &mut p.front,
            Area::Energy => &mut p.energy,
            Area::Deck => &mut p.deck,
            Area::Life => &mut p.life,
            Area::Trash => &mut p.trash,
            Area::Removed => &mut p.removed,
            Area::Revealed => &mut p.revealed,
            Area::Looking => &mut p.looking,
            Area::Stack => &mut p.stack,
            Area::Under => return None,
        })
    }

    pub fn line(&self, player: u8, line: Line) -> &Vec<CardId> {
        let p = &self.players[player as usize];
        match line {
            Line::Front => &p.front,
            Line::Energy => &p.energy,
        }
    }

    /// カードを今の場所から外して、`area` の最後（山札なら一番上）に置く。
    /// 場を離れるときは、受けていた効果を失う。
    pub(crate) fn put(&mut self, id: CardId, area: Area) {
        let (owner, from) = (self.cards[id as usize].owner, self.cards[id as usize].area);
        if let Some(v) = self.list_mut(owner, from) {
            if let Some(pos) = v.iter().position(|&x| x == id) {
                v.remove(pos);
            }
        }
        let c = &mut self.cards[id as usize];
        // 両者に見える場所から山札に置いたカードは、相手もどこにあるかを知っている。
        let from_public = match from {
            Area::Front | Area::Energy | Area::Trash | Area::Removed | Area::Revealed | Area::Stack => true,
            Area::Under => !c.face_down,
            _ => false,
        };
        // 「元々の効果を全て失う」は、場を離れた時の効果まで及ぶ（Q2333）。場を離れたあと、次に動いたときに消す。
        if !matches!(from, Area::Front | Area::Energy) {
            c.silenced = None;
        }
        if !matches!(area, Area::Front | Area::Energy) {
            c.rested_by_own = false;
        }
        c.area = area;
        c.known_in_deck = area == Area::Deck;
        c.public_in_deck = area == Area::Deck && from_public;
        if !matches!(area, Area::Front | Area::Energy) {
            c.rested = false;
            c.frozen = false;
            c.bp_mod = 0;
            c.grants.clear();
            c.by_effect = false;
            c.move_lock = None;
            c.bp_long = 0;
            c.long_grants.clear();
        }
        if area != Area::Under {
            c.face_down = false;
        }
        if let Some(v) = self.list_mut(owner, area) {
            v.push(id);
        }
    }

    /// カード `card` を、場のカード `top` の下に置く（テストや盤面づくり用）。`face_down` なら裏向き。
    pub fn put_under(&mut self, top: CardId, card: CardId, face_down: bool) {
        self.put(card, Area::Stack);
        let owner = self.cards[card as usize].owner;
        self.players[owner as usize].stack.retain(|&x| x != card);
        let c = &mut self.cards[card as usize];
        c.area = Area::Under;
        c.face_down = face_down;
        self.cards[top as usize].under.push(card);
    }

    /// 山札を混ぜたので、山札のカードの位置を持ち主も知らなくなる。
    pub(crate) fn forget_deck_order(&mut self, player: u8) {
        for i in 0..self.players[player as usize].deck.len() {
            let id = self.players[player as usize].deck[i];
            self.cards[id as usize].known_in_deck = false;
            self.cards[id as usize].public_in_deck = false;
        }
    }

    /// 山札の一番下に置く。
    pub(crate) fn put_bottom(&mut self, id: CardId) {
        self.put(id, Area::Deck);
        let owner = self.cards[id as usize].owner as usize;
        let deck = &mut self.players[owner].deck;
        let top = deck.pop().expect("いま置いたカード");
        deck.insert(0, top);
    }

    /// 場を離れるカード（レイド状態なら下のカードは場外へ）。【場を離れた時】を発動する。
    pub(crate) fn leave_field(&mut self, id: CardId, to: Area) {
        let raided = self.is_raided(id);
        self.cards[id as usize].left_with_face_down = self.has_face_down(id);
        self.cards[id as usize].left_raid_base = self.raid_base(id);
        let under = std::mem::take(&mut self.cards[id as usize].under);
        for u in under {
            self.cards[u as usize].area = Area::Stack;
            self.put(u, Area::Trash);
        }
        self.put(id, to);
        self.fire(id, Event::OnLeave, None, None, raided);
    }

    /// 場を離れる代わりの処理（グレンラガン）を選べるなら、選ぶ場面にして true を返す。
    fn ask_replace_leave(&mut self, id: CardId, to: Area) -> bool {
        let mut can = false;
        self.for_each_static(id, |s| can |= matches!(s, Static::LeaveReplaceFaceDown));
        if can && self.has_face_down(id) && self.bp(id) >= 500 && matches!(self.decision, Decision::None) {
            let player = self.cards[id as usize].owner;
            self.decision = Decision::YesNo { player, purpose: YesNoFor::ReplaceLeave { card: id, to } };
            return true;
        }
        false
    }

    pub(crate) fn ko(&mut self, id: CardId) {
        if !self.on_field(id) || self.ask_replace_leave(id, Area::Trash) {
            return;
        }
        self.ko_now(id);
    }

    pub(crate) fn ko_now(&mut self, id: CardId) {
        if !self.on_field(id) {
            return;
        }
        let raided = self.is_raided(id);
        let (owner, name) = (self.cards[id as usize].owner, self.cards[id as usize].def.name.as_str());
        self.players[owner as usize].ko_names.push(name);
        self.leave_field(id, Area::Trash);
        self.fire(id, Event::OnKo, None, None, raided);
    }

    pub(crate) fn remove_to_area(&mut self, id: CardId) {
        if self.ask_replace_leave(id, Area::Removed) {
            return;
        }
        self.leave_field(id, Area::Removed);
    }

    /// 下の裏向きのカードを1枚場外に置く（場を離れる代わり）。
    pub(crate) fn trash_one_face_down(&mut self, id: CardId) {
        let pos = self.cards[id as usize].under.iter().rposition(|&u| self.cards[u as usize].face_down);
        if let Some(pos) = pos {
            let u = self.cards[id as usize].under.remove(pos);
            self.cards[u as usize].area = Area::Stack;
            self.put(u, Area::Trash);
        }
    }

    /// レイド状態のキャラの一番上のカードだけを `to` に置く（A25）。下のカードは同じ場所に残り、
    /// アクティブ・レストを引き継ぐ。残ったカードの【登場時】は発動しない。
    pub(crate) fn leave_top(&mut self, id: CardId, to: Area) {
        if !self.is_raided(id) {
            self.leave_field(id, to);
            return;
        }
        let owner = self.cards[id as usize].owner;
        let line = self.line_of(id).expect("場のカード");
        let rested = self.cards[id as usize].rested;
        let mut under = std::mem::take(&mut self.cards[id as usize].under);
        // 一番上の次の、表向きのカード（レイド元）が場に残る。
        let pos = under.iter().position(|&u| !self.cards[u as usize].face_down).expect("レイド元");
        let base = under.remove(pos);
        {
            let p = &mut self.players[owner as usize];
            let list = match line {
                Line::Front => &mut p.front,
                Line::Energy => &mut p.energy,
            };
            let i = list.iter().position(|&x| x == id).expect("場のカード");
            list[i] = base;
        }
        let b = &mut self.cards[base as usize];
        b.area = area_of_line(line);
        b.rested = rested;
        b.under = under;
        self.cards[id as usize].area = Area::Stack;
        self.players[owner as usize].stack.push(id);
        self.put(id, to);
        self.fire(id, Event::OnLeave, None, None, true);
    }

    pub(crate) fn draw(&mut self, player: u8, n: u8) {
        for _ in 0..n {
            let Some(&top) = self.players[player as usize].deck.last() else { return };
            self.put(top, Area::Hand);
        }
    }

    pub(crate) fn activate_card(&mut self, id: CardId) {
        let c = &mut self.cards[id as usize];
        if c.frozen {
            c.frozen = false;
        } else {
            c.rested = false;
        }
    }

    // ---------- カードの状態 ----------

    pub fn on_field(&self, id: CardId) -> bool {
        matches!(self.cards[id as usize].area, Area::Front | Area::Energy)
    }

    /// レイド状態か（下に表向きのカードがある）。
    pub fn is_raided(&self, id: CardId) -> bool {
        self.cards[id as usize].under.iter().any(|&u| !self.cards[u as usize].face_down)
    }

    /// 下に裏向きのカードがあるか。
    pub fn has_face_down(&self, id: CardId) -> bool {
        self.cards[id as usize].under.iter().any(|&u| self.cards[u as usize].face_down)
    }

    /// カード名が `name` か（〈X〉としても扱う、を含む。A19）。
    pub fn has_name(def: &Card, name: &str) -> bool {
        def.name == name || def.aliases.iter().any(|a| a == name)
    }

    /// イベントカードか（イベントカードとしても扱う、を含む。A20）。
    pub fn is_event(def: &Card) -> bool {
        def.card_type == CardType::Event || def.also_event
    }

    pub(crate) fn line_of(&self, id: CardId) -> Option<Line> {
        match self.cards[id as usize].area {
            Area::Front => Some(Line::Front),
            Area::Energy => Some(Line::Energy),
            _ => None,
        }
    }

    /// このカードに今働いている「常に働く効果」を順に渡す（自分の効果と、与えられた効果）。
    pub(crate) fn for_each_static(&self, id: CardId, mut f: impl FnMut(&Static)) {
        let c = &self.cards[id as usize];
        let on_field = self.on_field(id);
        let silenced = c.silenced.is_some() && on_field;
        for ab in &c.def.abilities {
            if ab.when.event != Event::Continuous || ab.scope.is_some() || silenced {
                continue;
            }
            let works = match ab.when.zone {
                Some(Zone::Hand) => c.area == Area::Hand,
                _ => on_field,
            };
            if !works || (ab.raid_only && !self.is_raided(id)) {
                continue;
            }
            if let Some(cond) = &ab.condition {
                if !self.cond(cond, c.owner, id) {
                    continue;
                }
            }
            ab.statics.iter().for_each(&mut f);
        }
        if on_field {
            c.grants.iter().for_each(&mut f);
            c.long_grants.iter().map(|(s, _)| s).for_each(&mut f);
            if self.scoped_in_game {
                self.for_each_scoped_static(id, &mut f);
            }
        }
    }

    /// 自分の場のほかのカード（自分も含む）の「自分の場の〜全ては」の効果で、このカードに働くもの（081）。
    /// 「選ばれない」は untargetable_by_opp_char で別に見る（絞り込みにBPを使うので、ここで見ると BP の計算が回り続ける）。
    fn for_each_scoped_static(&self, id: CardId, f: &mut impl FnMut(&Static)) {
        let owner = self.cards[id as usize].owner;
        let Some(line) = self.line_of(id) else { return };
        let p = &self.players[owner as usize];
        for &src in p.front.iter().chain(&p.energy) {
            let sc = &self.cards[src as usize];
            if !sc.def.has_scoped_statics || sc.silenced.is_some() {
                continue;
            }
            for ab in &sc.def.abilities {
                let Some(scope) = &ab.scope else { continue };
                if ab.when.event != Event::Continuous || (ab.raid_only && !self.is_raided(src)) {
                    continue;
                }
                if ab.statics.iter().all(|s| matches!(s, Static::Untargetable { .. })) {
                    continue;
                }
                if scope.side == Some(Side::Opp) || !scope.zones.contains(&line) || (scope.exclude_self && src == id) {
                    continue;
                }
                if scope.filter.bp_min.is_some() || scope.filter.bp_max.is_some() || !self.matches(id, &scope.filter) {
                    continue;
                }
                if let Some(cond) = &ab.condition {
                    if !self.cond(cond, owner, src) {
                        continue;
                    }
                }
                ab.statics.iter().filter(|s| !matches!(s, Static::Untargetable { .. })).for_each(&mut *f);
            }
        }
    }

    /// 効果を含めた今のBP。
    pub fn bp(&self, id: CardId) -> i32 {
        let c = &self.cards[id as usize];
        let mut bp = c.def.bp.unwrap_or(0) as i32 + c.bp_mod + c.bp_long;
        let raids = self.players[c.owner as usize].raids as i32;
        self.for_each_static(id, |s| match s {
            Static::Bp { amount } => bp += amount,
            Static::BpPerRaid { amount } => bp += amount * raids,
            Static::BpPerFaceDown { amount } => {
                bp += amount * c.under.iter().filter(|&&u| self.cards[u as usize].face_down).count() as i32
            }
            _ => {}
        });
        bp
    }

    pub fn has_keyword(&self, id: CardId, kw: Keyword) -> bool {
        let mut found = false;
        self.for_each_static(id, |s| {
            if let Static::Keyword { keyword, .. } = s {
                found |= *keyword == kw;
            }
        });
        found
    }

    /// 数値つきキーワード（【インパクト】など）の合計。
    pub fn keyword_value(&self, id: CardId, kw: Keyword) -> u8 {
        let mut total = 0;
        self.for_each_static(id, |s| {
            if let Static::Keyword { keyword, value } = s {
                if *keyword == kw {
                    total += value.unwrap_or(1);
                }
            }
        });
        total
    }

    /// `player` のエナジーLのキャラが出す `color` のエナジーの合計。
    pub fn energy(&self, player: u8, color: Color) -> u32 {
        let mut total = 0;
        let p = &self.players[player as usize];
        let scoped_any =
            self.scoped_in_game && p.front.iter().chain(&p.energy).any(|&c| self.cards[c as usize].def.has_scoped_statics);
        let front: &[CardId] = if self.front_gen_in_game { &p.front } else { &[] };
        for &id in p.energy.iter().chain(front) {
            let def = self.cards[id as usize].def;
            if def.color != color {
                continue;
            }
            // フロントLのキャラは、「フロントLでもエナジーを発生させる」を持つときだけ（Q236）。
            if self.cards[id as usize].area == Area::Front {
                if !scoped_any && !def.has_gen_in_front {
                    continue;
                }
                let mut gen_in_front = false;
                self.for_each_static(id, |s| gen_in_front |= matches!(s, Static::GenInFront));
                if !gen_in_front {
                    continue;
                }
            }
            total += def.gen.unwrap_or(0) as u32;
            self.for_each_static(id, |s| {
                if let Static::GenEnergy { amount } = s {
                    total += *amount as u32;
                }
            });
        }
        total
    }

    /// 印刷どおりの必要エナジーを満たしているか（効果で登場させるときの「必要エナジーを満たし」など）。
    pub fn meets_req(&self, player: u8, def: &Card) -> bool {
        self.energy(player, def.color) >= def.req as u32
    }

    /// 手札のカード `id` を今使うときの必要エナジー（手札で働く軽減と、次に使うカードの軽減を含む）。
    pub fn req_now(&self, id: CardId) -> u8 {
        let c = &self.cards[id as usize];
        let mut down = 0u8;
        self.for_each_static(id, |s| {
            if let Static::ReqDown { amount, per_front_name } = s {
                let k = match per_front_name {
                    Some(n) => {
                        self.players[c.owner as usize].front.iter().filter(|&&f| Self::has_name(self.cards[f as usize].def, n)).count() as u8
                    }
                    None => 1,
                };
                down = down.saturating_add(amount.saturating_mul(k));
            }
        });
        for e in &self.players[c.owner as usize].effects {
            if let PlayerEffect::NextReqDown { filter, amount } = e {
                if self.matches(id, filter) {
                    down = down.saturating_add(*amount);
                    break;
                }
            }
        }
        c.def.req.saturating_sub(down)
    }

    /// 手札のカード `id` を今使える必要エナジーがあるか。
    pub fn can_pay_req(&self, player: u8, id: CardId) -> bool {
        self.energy(player, self.cards[id as usize].def.color) >= self.req_now(id) as u32
    }

    /// 手札のカードを今使うときの消費AP（`raid` は手札からレイドするとき）。
    pub fn ap_cost_for(&self, id: CardId, raid: bool) -> u8 {
        let c = &self.cards[id as usize];
        let raided_last = self.players[c.owner as usize].used.last().is_some_and(|u| u.via_raid);
        let mut cost = c.def.ap as i32;
        self.for_each_static(id, |s| {
            if let Static::ApCost { amount, amount_if_that_raided, raid_only } = s {
                if *raid_only && !raid {
                    return;
                }
                cost += match (raided_last, amount_if_that_raided) {
                    (true, Some(a)) => *a as i32,
                    _ => *amount as i32,
                };
            }
        });
        for e in &self.players[c.owner as usize].effects {
            if let PlayerEffect::NextApDown { filter, amount, raid_only, .. } = e {
                if (raid || !*raid_only) && self.matches(id, filter) {
                    cost -= *amount as i32;
                    break;
                }
            }
        }
        cost.max(0) as u8
    }

    /// 手札のカードを今使うときの消費AP（登場・イベント）。
    pub fn ap_cost(&self, id: CardId) -> u8 {
        self.ap_cost_for(id, false)
    }

    /// 相手のキャラの効果で選ばれないか（010）。
    pub(crate) fn untargetable_by_opp_char(&self, id: CardId) -> bool {
        let mut found = false;
        self.for_each_static(id, |s| {
            found |= matches!(s, Static::Untargetable { by: Untargetable::OppCharacterEffects });
        });
        if found {
            return true;
        }
        let owner = self.cards[id as usize].owner;
        let Some(line) = self.line_of(id) else { return false };
        let p = &self.players[owner as usize];
        for &src in p.front.iter().chain(&p.energy) {
            let sc = &self.cards[src as usize];
            for ab in &sc.def.abilities {
                let Some(scope) = &ab.scope else { continue };
                if ab.when.event != Event::Continuous || (ab.raid_only && !self.is_raided(src)) {
                    continue;
                }
                if let Some(cond) = &ab.condition {
                    if !self.cond(cond, owner, src) {
                        continue;
                    }
                }
                if scope.side == Some(Side::Opp) || !scope.zones.contains(&line) || !self.matches(id, &scope.filter) {
                    continue;
                }
                if ab.statics.iter().any(|s| matches!(s, Static::Untargetable { by: Untargetable::OppCharacterEffects })) {
                    return true;
                }
            }
        }
        false
    }

    // ---------- 条件と絞り込み ----------

    pub(crate) fn cond(&self, c: &Condition, player: u8, source: CardId) -> bool {
        let p = &self.players[player as usize];
        match c {
            Condition::All { of } => of.iter().all(|c| self.cond(c, player, source)),
            Condition::Any { of } => of.iter().any(|c| self.cond(c, player, source)),
            Condition::Not { cond } => !self.cond(cond, player, source),
            Condition::SelfInZone { zone } => self.line_of(source) == Some(*zone),
            Condition::SelfActive => !self.cards[source as usize].rested,
            Condition::MyTurn => self.active == player,
            Condition::OwnFieldHasName { name, line, include_under } => {
                let lines: &[Line] = match line {
                    Some(Line::Front) => &[Line::Front],
                    Some(Line::Energy) => &[Line::Energy],
                    None => &[Line::Front, Line::Energy],
                };
                lines.iter().flat_map(|&l| self.line(player, l)).any(|&id| {
                    Self::has_name(self.cards[id as usize].def, name)
                        || (*include_under
                            && self.cards[id as usize].under.iter().any(|&u| {
                                let uc = &self.cards[u as usize];
                                !uc.face_down && Self::has_name(uc.def, name)
                            }))
                })
            }
            Condition::EventsInTrashAtLeast { count } => {
                p.trash.iter().filter(|&&id| Self::is_event(self.cards[id as usize].def)).count() >= *count as usize
            }
            Condition::UsedEventThisTurn => p.used.iter().any(|u| Self::is_event(self.cards[u.card as usize].def)),
            Condition::PaidApByEffect { color } => p.paid_ap_colors.contains(color),
            Condition::RaidedThisTurn => p.raids > 0,
            Condition::KoThisTurn { name } => p.ko_names.iter().any(|n| n == name),
            Condition::SelfHasFaceDown => {
                if self.on_field(source) {
                    self.has_face_down(source)
                } else {
                    self.cards[source as usize].left_with_face_down
                }
            }
            Condition::EventCardHasFaceDown => false,
            Condition::SelfPlayedByEffect => self.cards[source as usize].by_effect,
            Condition::OwnFieldEmpty => p.front.is_empty() && p.energy.is_empty(),
            Condition::OwnFrontOnlyName { name } => {
                p.front.iter().all(|&id| Self::has_name(self.cards[id as usize].def, name))
            }
            Condition::RemovedHasName { name } => {
                p.removed.iter().any(|&id| Self::has_name(self.cards[id as usize].def, name))
            }
            Condition::TrashHasName { name } => {
                p.trash.iter().any(|&id| Self::has_name(self.cards[id as usize].def, name))
            }
            Condition::UsedFromHandWithoutAp { name } => p.used.iter().any(|u| {
                u.card != source && u.ap_paid == 0 && Self::has_name(self.cards[u.card as usize].def, name)
            }),
            Condition::DeckToHandBy { name } => p.deck_to_hand_by.iter().any(|&d| Self::has_name(d, name)),
            Condition::OwnLifeAtMost { count } => p.life.len() <= *count as usize,
            Condition::OppFrontRestedAtMost { count } => {
                let opp = &self.players[1 - player as usize];
                opp.front.iter().filter(|&&id| self.cards[id as usize].rested).count() <= *count as usize
            }
            Condition::LastUsedFromHand { name, req_min } => p.used.last().is_some_and(|u| {
                let def = self.cards[u.card as usize].def;
                def.name == *name && def.req >= req_min.unwrap_or(0)
            }),
            Condition::HandAtMost { count } => p.hand.len() <= *count as usize,
            Condition::HandFewerThanOpp { by } => p.hand.len() + (*by as usize) <= self.players[1 - player as usize].hand.len(),
            Condition::DiscardedByEffectAtLeast { count } => p.discarded_by_effect >= *count,
            Condition::EnergyAtLeast { count, color } => {
                let e = match color {
                    Some(c) => self.energy(player, *c),
                    None => [Color::Yellow, Color::Red, Color::Blue, Color::Green, Color::Purple].iter().map(|&c| self.energy(player, c)).sum(),
                };
                e >= *count as u32
            }
            Condition::OwnCountAtLeast { count, line, filter, exclude_self } => {
                let lines: &[Line] = match line {
                    Some(Line::Front) => &[Line::Front],
                    Some(Line::Energy) => &[Line::Energy],
                    None => &[Line::Front, Line::Energy],
                };
                let n = lines
                    .iter()
                    .flat_map(|&l| self.line(player, l))
                    .filter(|&&id| {
                        !(*exclude_self && id == source)
                            && self.cards[id as usize].def.card_type == CardType::Character
                            && self.matches(id, filter)
                    })
                    .count();
                n >= *count as usize
            }
            Condition::SelfPlayedThisTurn => self.on_field(source) && self.cards[source as usize].played_turn == self.turn,
            Condition::FirstAttackThisTurn => p.attacked.len() == 1,
            Condition::DeckAtMost { count } => p.deck.len() <= *count as usize,
            Condition::OwnCharsAll { filter, line } => p
                .front
                .iter()
                .filter(|_| *line != Some(Line::Energy))
                .chain(p.energy.iter().filter(|_| *line != Some(Line::Front)))
                .filter(|&&id| self.cards[id as usize].def.card_type == CardType::Character)
                .all(|&id| self.matches(id, filter)),
            Condition::OtherLostBattleThisTurn => p.lost_battle.iter().any(|&c| c != source),
            Condition::SelfRestedByOwnEffect => self.on_field(source) && self.cards[source as usize].rested_by_own,
            Condition::PlayedFromDeckThisTurn => p.played_from_deck,
            Condition::OppWeakenedAtLeast { count } => {
                if self.weak_guard.replace(true) {
                    return false;
                }
                let opp = &self.players[1 - player as usize];
                let n = opp
                    .front
                    .iter()
                    .filter(|&&id| {
                        let def = self.cards[id as usize].def;
                        def.card_type == CardType::Character && self.bp(id) < def.bp.unwrap_or(0) as i32
                    })
                    .count();
                self.weak_guard.set(false);
                n >= *count as usize
            }
            Condition::OppFieldHasColor { colors } => {
                let opp = &self.players[1 - player as usize];
                opp.front.iter().chain(&opp.energy).any(|&id| colors.contains(&self.cards[id as usize].def.color))
            }
            Condition::RemovedAtLeast { count, trait_, distinct } => {
                let mut names: Vec<&str> = Vec::new();
                let mut n = 0;
                for &id in &p.removed {
                    let def = self.cards[id as usize].def;
                    if trait_.as_ref().is_some_and(|t| !def.traits.contains(t)) {
                        continue;
                    }
                    if *distinct {
                        if names.contains(&def.name.as_str()) {
                            continue;
                        }
                        names.push(def.name.as_str());
                    }
                    n += 1;
                }
                n >= *count as usize
            }
            Condition::UsedJustBeforeThis { name } => {
                match p.used.iter().rposition(|u| u.card == source) {
                    Some(pos) if pos > 0 => self.cards[p.used[pos - 1].card as usize].def.name == *name,
                    _ => false,
                }
            }
        }
    }

    pub(crate) fn matches(&self, id: CardId, f: &Filter) -> bool {
        let def = self.cards[id as usize].def;
        let type_ok = |t: CardType| t == def.card_type || (t == CardType::Event && def.also_event);
        if f.card_type.is_some_and(|t| !type_ok(t))
            || (!f.types.is_empty() && !f.types.iter().any(|&t| type_ok(t)))
            || f.name.as_ref().is_some_and(|n| !Self::has_name(def, n))
            || (!f.names.is_empty() && !f.names.iter().any(|n| Self::has_name(def, n)))
            || f.trait_.as_ref().is_some_and(|t| !def.traits.contains(t))
            || f.req_min.is_some_and(|r| def.req < r)
            || f.not_attacked.is_some_and(|na| self.players[self.cards[id as usize].owner as usize].attacked.contains(&id) == na)
            || f.color.is_some_and(|c| c != def.color)
            || (f.req_max_per_removed_trait.is_none() && f.req_max.is_some_and(|r| def.req > r))
            || f.ap_eq.is_some_and(|a| def.ap != a)
            || f.has_raid.is_some_and(|h| def.raid.is_some() != h)
            || f.raided.is_some_and(|r| self.is_raided(id) != r)
            || f.keyword.is_some_and(|k| !self.has_keyword(id, k))
            || f.rested.is_some_and(|r| self.cards[id as usize].rested != r)
            || f.gen_eq.is_some_and(|g| def.gen.unwrap_or(0) != g)
            || f.no_trait.is_some_and(|n| def.traits.is_empty() != n)
            || f.name_or_base.as_ref().is_some_and(|n| {
                !Self::has_name(def, n) && !self.raid_base(id).is_some_and(|b| Self::has_name(self.cards[b as usize].def, n))
            })
            || (!f.any.is_empty() && !f.any.iter().any(|sub| self.matches(id, sub)))
            || f.no_trigger.contains(&def.trigger.kind)
            || f.not_name.as_ref().is_some_and(|n| Self::has_name(def, n))
        {
            return false;
        }
        if let Some(t) = &f.req_max_per_removed_trait {
            let owner = self.cards[id as usize].owner as usize;
            let mut names: Vec<&str> = Vec::new();
            for &r in &self.players[owner].removed {
                let d = self.cards[r as usize].def;
                if d.traits.contains(t) && !names.contains(&d.name.as_str()) {
                    names.push(d.name.as_str());
                }
            }
            if def.req as usize > f.req_max.unwrap_or(0) as usize + names.len() {
                return false;
            }
        }
        if f.bp_min.is_some() || f.bp_max.is_some() {
            if def.card_type != CardType::Character {
                return false;
            }
            let bp = self.bp(id);
            if f.bp_min.is_some_and(|m| bp < m as i32) || f.bp_max.is_some_and(|m| bp > m as i32) {
                return false;
            }
        }
        true
    }

    /// `def` のキャラが、ニアとカミナのように同じ場に並べない名前のせいで登場できないか。
    pub fn excluded(&self, player: u8, def: &Card) -> bool {
        let p = &self.players[player as usize];
        let on_field = |name: &str| {
            p.front.iter().chain(&p.energy).any(|&id| {
                let c = &self.cards[id as usize];
                Self::has_name(c.def, name) || c.under.iter().any(|&u| !self.cards[u as usize].face_down && Self::has_name(self.cards[u as usize].def, name))
            })
        };
        if def.excludes.as_deref().is_some_and(on_field) {
            return true;
        }
        p.front.iter().chain(&p.energy).any(|&id| self.cards[id as usize].def.excludes.as_deref().is_some_and(|n| Self::has_name(def, n)))
    }

    /// 効果で選べるカード。
    pub(crate) fn candidates(&self, ctrl: u8, source: CardId, by_char: bool, t: &Target) -> Vec<CardId> {
        self.candidates_plus(ctrl, source, by_char, t, 0)
    }

    /// `candidates` と同じ。BPの上限を、さらに `plus` 上げる（前の処理の枚数による引き上げ。2-057）。
    pub(crate) fn candidates_plus(&self, ctrl: u8, source: CardId, by_char: bool, t: &Target, plus: u32) -> Vec<CardId> {
        let side = if t.side == Some(Side::Opp) { 1 - ctrl } else { ctrl };
        let mut filter = t.filter.clone();
        if let (Some(up), Some(base)) = (&t.bp_max_up, filter.bp_max) {
            let mut m = base + plus;
            for case in &up.cases {
                if self.cond(&case.cond, ctrl, source) {
                    m = m.max(case.value);
                }
            }
            if let Some(per) = &up.per_own_name {
                let p = &self.players[ctrl as usize];
                let n = p.front.iter().chain(&p.energy).filter(|&&c| Self::has_name(self.cards[c as usize].def, &per.name)).count();
                m += per.amount * n as u32;
            }
            filter.bp_max = Some(m);
        }
        // フィールドはキャラではないので、フィールドを指定したときだけ選べる。
        let wants_field = filter.card_type == Some(CardType::Field) || filter.types.contains(&CardType::Field);
        let mut v = Vec::new();
        for &z in &t.zones {
            for &id in self.line(side, z) {
                if t.exclude_self && id == source {
                    continue;
                }
                if (self.cards[id as usize].def.card_type == CardType::Field) != wants_field {
                    continue;
                }
                if !self.matches(id, &filter) {
                    continue;
                }
                if by_char && side != ctrl && self.untargetable_by_opp_char(id) {
                    continue;
                }
                if side != ctrl && self.protected(id) && self.players[ctrl as usize].hand.is_empty() {
                    continue;
                }
                v.push(id);
            }
        }
        v
    }

    /// 相手が効果で選ぶ際、手札を1枚場外に置かないと選べないか（A31）。
    pub(crate) fn protected(&self, id: CardId) -> bool {
        let c = &self.cards[id as usize];
        self.players[c.owner as usize]
            .effects
            .iter()
            .any(|e| matches!(e, PlayerEffect::ProtectName { name } if Self::has_name(c.def, name)))
    }

    /// `card`（【レイド】を持つ）を重ねられる、`player` の場のキャラ。
    pub fn raid_targets(&self, player: u8, card: CardId) -> Vec<CardId> {
        let Some(raid) = &self.cards[card as usize].def.raid else { return Vec::new() };
        let p = &self.players[player as usize];
        let on_field = |name: &str| {
            p.front.iter().chain(&p.energy).any(|&id| {
                let c = &self.cards[id as usize];
                Self::has_name(c.def, name)
                    || c.under.iter().any(|&u| !self.cards[u as usize].face_down && Self::has_name(self.cards[u as usize].def, name))
            })
        };
        if !raid.needs_all.iter().all(|n| on_field(n)) {
            return Vec::new();
        }
        p.front
            .iter()
            .chain(&p.energy)
            .copied()
            .filter(|&id| {
                let c = &self.cards[id as usize];
                if c.def.card_type != CardType::Character {
                    return false;
                }
                let name = self.cards[card as usize].def.name.as_str();
                if !self.is_raided(id) {
                    return c.def.raid.is_none()
                        && (raid.can_onto(&c.def.name) || c.def.aliases.iter().any(|a| raid.can_onto(a)) || self.hosts_raid(player, id, name));
                }
                // レイド状態の〈ラガン〉〈グレン〉の一番上を裏向きにして、そのレイド元にレイドする（Q2396）。
                // レイド元が〈ロシウ〉でもよい（Q2398）。
                raid.flip_onto.iter().any(|n| Self::has_name(c.def, n))
                    && self.raid_base(id).is_some_and(|b| raid.can_onto(&self.cards[b as usize].def.name) || self.hosts_raid(player, b, name))
            })
            .collect()
    }

    /// `host` のカードが「自分の【レイド】を持つ〈name〉はこのキャラにレイドできる」を今持っているか（ロシウ）。
    fn hosts_raid(&self, player: u8, host: CardId, name: &str) -> bool {
        self.cards[host as usize].def.abilities.iter().any(|ab| {
            ab.when.event == Event::Continuous
                && ab.statics.iter().any(|s| matches!(s, Static::RaidHost { names } if names.iter().any(|n| n == name)))
                && ab.condition.as_ref().is_none_or(|cond| self.cond(cond, player, host))
        })
    }

    /// レイド状態のキャラのレイド元（一番下の表向きのカード）。
    pub fn raid_base(&self, id: CardId) -> Option<CardId> {
        self.cards[id as usize].under.iter().copied().find(|&u| !self.cards[u as usize].face_down)
    }

    // ---------- 効果の発動 ----------

    /// カード `id` の、`event` で働く効果を「処理待ち」に加える。
    pub(crate) fn fire(&mut self, id: CardId, event: Event, from: Option<Line>, to: Option<Line>, raided: bool) {
        let c = &self.cards[id as usize];
        let (def, owner) = (c.def, c.owner);
        if c.silenced.is_some() {
            return;
        }
        for ab in &def.abilities {
            if ab.when.event != event && !ab.when.also_on.contains(&event) {
                continue;
            }
            if ab.raid_only && !raided {
                continue;
            }
            // 「自分の黄のカードの効果で手札から場外に置かれた時」（016）。
            if let Some(col) = ab.when.by_color {
                if self.cards[id as usize].discarded_by != Some((owner, col)) {
                    continue;
                }
            }
            if event == Event::OnMoved
                && (ab.when.from.is_some_and(|f| Some(f) != from) || ab.when.to.is_some_and(|t| Some(t) != to))
            {
                continue;
            }
            if ab.limit.as_ref().is_some_and(|l| l.once_per_turn_by_name) {
                let key = (owner, def.name.as_str(), ab.id.as_str());
                let waiting = self.pending.iter().any(|p| match p.what {
                    PendingWhat::Ability(a) => {
                        a.id == ab.id && self.cards[p.source as usize].def.name == def.name && p.controller == owner
                    }
                    PendingWhat::Grant(_) => false,
                });
                if waiting || self.once_by_name.contains(&key) {
                    continue;
                }
            }
            self.pending.push(Pending { controller: owner, source: id, what: PendingWhat::Ability(ab), event_card: None });
        }
    }
}

fn area_of_line(line: Line) -> Area {
    match line {
        Line::Front => Area::Front,
        Line::Energy => Area::Energy,
    }
}
