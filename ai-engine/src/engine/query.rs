//! 盤面を調べる処理（BP、エナジー、条件、対象の候補など）と、カードを動かす基本の処理。

use super::*;
use crate::card::{CardType, Color, Condition, Event, Filter, Keyword, Side, Target, Untargetable, Zone};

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
        c.area = area;
        if !matches!(area, Area::Front | Area::Energy) {
            c.rested = false;
            c.frozen = false;
            c.bp_mod = 0;
            c.grants.clear();
        }
        if let Some(v) = self.list_mut(owner, area) {
            v.push(id);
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

    /// 場を離れるカード（レイド状態なら下のカードは場外へ）。
    fn leave_field(&mut self, id: CardId, to: Area) {
        let under = std::mem::take(&mut self.cards[id as usize].under);
        for u in under {
            self.cards[u as usize].area = Area::Stack;
            self.put(u, Area::Trash);
        }
        self.put(id, to);
    }

    pub(crate) fn ko(&mut self, id: CardId) {
        if !self.on_field(id) {
            return;
        }
        let raided = self.is_raided(id);
        self.leave_field(id, Area::Trash);
        self.fire(id, Event::OnKo, None, None, raided);
    }

    pub(crate) fn remove_to_area(&mut self, id: CardId) {
        self.leave_field(id, Area::Removed);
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

    pub fn is_raided(&self, id: CardId) -> bool {
        !self.cards[id as usize].under.is_empty()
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
        for ab in &c.def.abilities {
            if ab.when.event != Event::Continuous || ab.scope.is_some() {
                continue;
            }
            let works = match ab.when.zone {
                Some(Zone::Hand) => c.area == Area::Hand,
                _ => on_field,
            };
            if !works || (ab.raid_only && c.under.is_empty()) {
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
        }
    }

    /// 効果を含めた今のBP。
    pub fn bp(&self, id: CardId) -> i32 {
        let c = &self.cards[id as usize];
        let mut bp = c.def.bp.unwrap_or(0) as i32 + c.bp_mod;
        self.for_each_static(id, |s| {
            if let Static::Bp { amount } = s {
                bp += amount;
            }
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
        for &id in &self.players[player as usize].energy {
            let def = self.cards[id as usize].def;
            if def.color != color {
                continue;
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

    pub fn meets_req(&self, player: u8, def: &Card) -> bool {
        self.energy(player, def.color) >= def.req as u32
    }

    /// 手札のカードを今使うときの消費AP。
    pub fn ap_cost(&self, id: CardId) -> u8 {
        let c = &self.cards[id as usize];
        let raided_last = self.players[c.owner as usize].used.last().is_some_and(|u| u.via_raid);
        let mut cost = c.def.ap as i32;
        self.for_each_static(id, |s| {
            if let Static::ApCost { amount, amount_if_that_raided } = s {
                cost += match (raided_last, amount_if_that_raided) {
                    (true, Some(a)) => *a as i32,
                    _ => *amount as i32,
                };
            }
        });
        cost.max(0) as u8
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
                if ab.when.event != Event::Continuous || (ab.raid_only && sc.under.is_empty()) {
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
            Condition::SelfInZone { zone } => self.line_of(source) == Some(*zone),
            Condition::SelfActive => !self.cards[source as usize].rested,
            Condition::MyTurn => self.active == player,
            Condition::OwnFieldHasName { name } => {
                p.front.iter().chain(&p.energy).any(|&id| self.cards[id as usize].def.name == *name)
            }
            Condition::OwnLifeAtMost { count } => p.life.len() <= *count as usize,
            Condition::OppFrontRestedAtMost { count } => {
                let opp = &self.players[1 - player as usize];
                opp.front.iter().filter(|&&id| self.cards[id as usize].rested).count() <= *count as usize
            }
            Condition::LastUsedFromHand { name, req_min } => p.used.last().is_some_and(|u| {
                let def = self.cards[u.card as usize].def;
                def.name == *name && def.req >= req_min.unwrap_or(0)
            }),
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
        if f.card_type.is_some_and(|t| t != def.card_type)
            || f.name.as_ref().is_some_and(|n| *n != def.name)
            || f.color.is_some_and(|c| c != def.color)
            || f.req_max.is_some_and(|r| def.req > r)
            || f.ap_eq.is_some_and(|a| def.ap != a)
            || f.has_raid.is_some_and(|h| def.raid.is_some() != h)
            || f.raided.is_some_and(|r| self.is_raided(id) != r)
            || f.keyword.is_some_and(|k| !self.has_keyword(id, k))
        {
            return false;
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

    /// 効果で選べるカード。
    pub(crate) fn candidates(&self, ctrl: u8, source: CardId, by_char: bool, t: &Target) -> Vec<CardId> {
        let side = if t.side == Some(Side::Opp) { 1 - ctrl } else { ctrl };
        let mut v = Vec::new();
        for &z in &t.zones {
            for &id in self.line(side, z) {
                if t.exclude_self && id == source {
                    continue;
                }
                if !self.matches(id, &t.filter) {
                    continue;
                }
                if by_char && side != ctrl && self.untargetable_by_opp_char(id) {
                    continue;
                }
                v.push(id);
            }
        }
        v
    }

    /// `card`（【レイド】を持つ）を重ねられる、`player` の場のキャラ。
    pub fn raid_targets(&self, player: u8, card: CardId) -> Vec<CardId> {
        let Some(raid) = &self.cards[card as usize].def.raid else { return Vec::new() };
        let p = &self.players[player as usize];
        p.front
            .iter()
            .chain(&p.energy)
            .copied()
            .filter(|&id| {
                let c = &self.cards[id as usize];
                c.def.name == raid.onto && c.under.is_empty() && c.def.raid.is_none()
            })
            .collect()
    }

    // ---------- 効果の発動 ----------

    /// カード `id` の、`event` で働く効果を「処理待ち」に加える。
    pub(crate) fn fire(&mut self, id: CardId, event: Event, from: Option<Line>, to: Option<Line>, raided: bool) {
        let c = &self.cards[id as usize];
        let (def, owner) = (c.def, c.owner);
        for ab in &def.abilities {
            if ab.when.event != event && !ab.when.also_on.contains(&event) {
                continue;
            }
            if ab.raid_only && !raided {
                continue;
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
