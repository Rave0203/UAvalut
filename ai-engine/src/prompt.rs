//! いま聞いている問いかけの元になった効果と、処理を待っている効果を読み取る。
//!
//! 画面に「蛇切縄の【登場時】: 手札を1枚選んでください」のように出すための読み取り口。
//! 盤面は読むだけで変えないので、NPCの選ぶ手や学習用の観測には影響しない。

use crate::card::{Event, Step, TriggerKind};
use crate::engine::{CardId, PendingWhat, State, Task};

/// 効果がカードのどこに書かれているか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectKind {
    /// カードの効果（【登場時】【起動メイン】、イベントの効果など）。
    /// `index` は `cards.json` の `abilities` の何番目か、`event` はいつ働く効果か。
    Ability { index: usize, event: Event, raid_only: bool },
    /// ライフから公開されたトリガー。
    Trigger(TriggerKind),
    /// ほかのカードの効果で、このカードに与えられた効果。
    Granted,
}

/// 効果1つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectRef {
    /// 効果を持つカード。
    pub card: CardId,
    /// そのカードの番号（例: `UA59BT/UMA-1-001`）。
    pub no: &'static str,
    /// 効果を使っているプレイヤー。
    pub controller: u8,
    pub kind: EffectKind,
    /// `cards.json` の効果の id（`Ability` のときだけ）。
    pub id: Option<&'static str>,
}

impl State {
    /// いま処理している途中の効果。効果の途中の問いかけ（カードを選ぶ、はい・いいえ、選択肢など）では、
    /// その問いかけを出した効果を返す。効果を処理していないとき（メインフェイズ、アタックなど）は `None`。
    pub fn resolving_effect(&self) -> Option<EffectRef> {
        // 後に積んだものから見て、効果の処理の途中（Steps・ApplyActs）を探す。
        let (ctx, steps) = self.tasks.iter().rev().find_map(|t| match t {
            Task::Steps { ctx, steps, .. } => Some((*ctx, Some(*steps))),
            Task::ApplyActs { ctx, .. } => Some((*ctx, None)),
            _ => None,
        })?;
        let c = self.ctxs.get(ctx)?;
        // ApplyActs は手順を持たないので、同じ効果の Steps から手順を探す。
        let steps = steps.or_else(|| {
            self.tasks.iter().rev().find_map(|t| match t {
                Task::Steps { ctx: x, steps, .. } if *x == ctx => Some(*steps),
                _ => None,
            })
        });
        Some(self.effect_ref(c.source, c.controller, steps))
    }

    /// 発動して、処理を待っている効果（発動した順）。
    pub fn pending_effects(&self) -> Vec<EffectRef> {
        self.pending
            .iter()
            .map(|p| match p.what {
                PendingWhat::Ability(ab) => self.effect_ref(p.source, p.controller, Some(&ab.steps)),
                PendingWhat::Grant(steps) => self.effect_ref(p.source, p.controller, Some(steps)),
            })
            .collect()
    }

    /// 手順がカードのどの効果のものかを、手順の置き場所が同じかで調べる。
    fn effect_ref(&self, card: CardId, controller: u8, steps: Option<&[Step]>) -> EffectRef {
        let def = self.cards[card as usize].def;
        let mut r = EffectRef { card, no: def.no.as_str(), controller, kind: EffectKind::Granted, id: None };
        // 手順が空のときは置き場所で見分けられない（空の並びはどれも同じ場所を指す）。
        let Some(steps) = steps.filter(|s| !s.is_empty()) else { return r };
        if std::ptr::eq(steps, def.trigger.steps.as_slice()) {
            r.kind = EffectKind::Trigger(def.trigger.kind);
        } else if let Some((index, ab)) =
            def.abilities.iter().enumerate().find(|(_, ab)| std::ptr::eq(steps, ab.steps.as_slice()))
        {
            r.kind = EffectKind::Ability { index, event: ab.when.event, raid_only: ab.raid_only };
            r.id = Some(ab.id.as_str());
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{Agent, RandomAgent, RuleAgent};
    use crate::engine::{Config, Decision, OptionFor, SelectFor, YesNoFor};
    use crate::rng::Rng;

    /// 問いかけが効果の処理の途中なら、その効果の情報（ctx）。
    fn ctx_of(d: &Decision) -> Option<usize> {
        match d {
            Decision::Select { purpose, .. } => match purpose {
                SelectFor::ActOn { ctx, .. }
                | SelectFor::LookPick { ctx, .. }
                | SelectFor::LookOrder { ctx }
                | SelectFor::Fetch { ctx, .. }
                | SelectFor::HandToTop { ctx, .. }
                | SelectFor::ToRemoved { ctx, .. } => Some(*ctx),
                _ => None,
            },
            Decision::YesNo { purpose: YesNoFor::May { ctx, .. } | YesNoFor::PayAp { ctx, .. }, .. } => Some(*ctx),
            Decision::Choice { purpose, .. } => match purpose {
                OptionFor::Instead { ctx, .. }
                | OptionFor::Mill { ctx, .. }
                | OptionFor::Choose { ctx, .. }
                | OptionFor::Declare { ctx, .. } => Some(*ctx),
                _ => None,
            },
            _ => None,
        }
    }

    /// 8デッキの組み合わせで、効果の途中の問いかけでは問いかけを出した効果のカードを返し、
    /// 効果を処理していない場面では何も返さない。
    #[test]
    fn resolving_effect_matches_the_question() {
        let decks = crate::db::decks();
        let (mut asked, mut ordered) = (0, 0);
        for (i, (_, d0)) in decks.iter().enumerate() {
            for (j, (_, d1)) in decks.iter().enumerate() {
                if i == j {
                    continue;
                }
                // NPC同士は時間がかかるので、隣り合うデッキの組み合わせだけ。ランダム同士は全部の組み合わせ。
                for seed in 0..3u64 {
                    if seed == 0 && j != (i + 1) % decks.len() {
                        continue;
                    }
                    let mut agents: [Box<dyn Agent>; 2] = if seed == 0 {
                        [Box::new(RuleAgent), Box::new(RuleAgent)]
                    } else {
                        [Box::new(RandomAgent(Rng::new(seed * 7))), Box::new(RandomAgent(Rng::new(seed * 7 + 1)))]
                    };
                    let mut s = State::new_game([d0, d1], (seed % 2) as u8, Config::default(), seed + 100);
                    while !s.is_over() {
                        let now = s.resolving_effect();
                        if let Some(ctx) = ctx_of(&s.decision) {
                            let c = &s.ctxs[ctx];
                            let r = now.as_ref().expect("効果の途中なのに、処理中の効果がない");
                            assert_eq!(r.card, c.source, "場面 {:?}", s.decision);
                            assert_eq!(r.controller, c.controller);
                            asked += 1;
                        }
                        if let Some(r) = &now {
                            assert_eq!(r.no, s.cards[r.card as usize].def.no);
                            if let EffectKind::Ability { index, event, .. } = r.kind {
                                let ab = &s.cards[r.card as usize].def.abilities[index];
                                assert_eq!(ab.when.event, event);
                                assert_eq!(r.id, Some(ab.id.as_str()));
                            }
                        }
                        match &s.decision {
                            Decision::Mulligan { .. }
                            | Decision::ExtraDraw { .. }
                            | Decision::Move { .. }
                            | Decision::Main { .. }
                            | Decision::Attack { .. }
                            | Decision::Block { .. } => {
                                assert_eq!(now, None, "場面 {}", s.decision.kind());
                                assert!(s.pending_effects().is_empty());
                            }
                            Decision::ResolveOrder { player } => {
                                let mine = s.pending_effects().iter().filter(|e| e.controller == *player).count();
                                assert!(mine >= 2, "順番を選ぶのに、待っている効果が {mine} つ");
                                ordered += 1;
                            }
                            _ => {}
                        }
                        let legal = s.legal_actions();
                        let who = s.decision.player().unwrap_or(s.active) as usize;
                        let a = agents[who].choose(&s, &legal);
                        s.step_unchecked(&a);
                    }
                }
            }
        }
        // 確かめた場面が少なすぎないこと。
        assert!(asked > 1000, "効果の途中の問いかけ {asked} 回");
        assert!(ordered > 0, "効果の順番を選ぶ場面がなかった");
    }

    /// ライフから公開されたトリガーの効果は、トリガーとして返す。
    #[test]
    fn trigger_is_reported_as_trigger() {
        let decks = crate::db::decks();
        let mut seen = 0;
        for (i, (_, d0)) in decks.iter().enumerate() {
            let d1 = &decks[(i + 1) % decks.len()].1;
            let mut s = State::new_game([d0, d1], 0, Config::default(), 5);
            while !s.is_over() {
                if let Some(EffectRef { kind: EffectKind::Trigger(k), card, .. }) = s.resolving_effect() {
                    assert_eq!(k, s.cards[card as usize].def.trigger.kind);
                    seen += 1;
                }
                let legal = s.legal_actions();
                let a = RuleAgent.choose(&s, &legal);
                s.step_unchecked(&a);
            }
        }
        assert!(seen > 0, "トリガーの効果の途中の問いかけがなかった");
    }
}
