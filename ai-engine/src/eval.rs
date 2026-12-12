//! 盤面の点数（NPC rule-v3 の物差し）。
//!
//! 戦術セオリー（project-files の ai-engine/strategy-theory.md 2-1）の「リソース算」に沿って数える。
//! 手札・盤面のキャラ・ライフを1枚1点、有効アタック1回を2点と見る。
//!
//! 「有効アタック」は、相手がブロックしても止められないアタックのこと。
//! 相手のキャラは、アタックしてくるキャラよりBPが高く（同じならアタック側が勝つ）、
//! 「〜にブロックされない」に当たらないときだけ止められる。ブロックしたキャラはレストになるので、
//! 1枚で止められるのは1回だけ。相手が一番多く止められる割り振りで数える。

use crate::card::Keyword;
use crate::engine::{CardId, Phase, State};

/// 点数の重み。数字は strategy-theory.md 2-1 の値から始め、自己対戦で調整する。
#[derive(Debug, Clone, Copy)]
pub struct Weights {
    /// このターンの有効アタック1回（アタックフェイズの前だけ数える）。
    pub attack_now: f32,
    /// 次の自分のターンの有効アタック1回（見込み）。
    pub attack_next: f32,
    /// 相手の次のターンの有効アタック1回（引く）。ユーザーの方針で、アタック役より軽くする。
    pub defend: f32,
    /// このターンの有効アタックの【インパクト】1点。
    pub impact: f32,
    /// 手札1枚（自分の分を足し、相手の分を引く）。
    pub hand: f32,
    /// フロントLのキャラ1枚（自分の分を足し、相手の分を引く）。
    pub front: f32,
    /// ライフ1点（自分の分を足し、相手の分を引く）。
    pub life: f32,
    /// 自分のエナジー1つ（目標に届くまで）。
    pub energy: f32,
    /// このターン【狙い撃ち】で相手のキャラ1枚を退場させられる見込み1回（アタックフェイズの前だけ数える）。
    pub snipe: f32,
    /// 残り少ないライフを重く数えるか（残り3枚目を1.5、2枚目を2、最後の1枚を3と数える）。
    pub life_curve: bool,
}

impl Default for Weights {
    fn default() -> Self {
        Weights { attack_now: 2.0, attack_next: 1.0, defend: 1.5, impact: 1.0, hand: 1.0, front: 1.0, life: 1.0, energy: 2.5, snipe: 2.0, life_curve: true }
    }
}

/// 有効アタックの数と、そのうち【インパクト】の合計。
///
/// `attackers` のうち、`blockers` の割り振りで止められない数を返す。
/// 止める割り振りは、2部グラフの最大マッチング（どちらも多くて4枚なので全部試す）。
pub fn effective_attacks(s: &State, attackers: &[CardId], blockers: &[CardId]) -> (u32, u32) {
    // 【狙い撃ち】を持つキャラは、指定したキャラとバトルし、ブロックされない（A22）。
    let can_stop = |a: CardId, b: CardId| s.bp(b) > s.bp(a) && s.can_block(a, b) && !s.has_keyword(a, Keyword::Snipe);
    // 止められるアタッカーの数が最大になる割り振りと、そのとき止められないアタッカーの【インパクト】の合計。
    // マッチングの数が同じなら、【インパクト】の大きいアタッカーを止めるほうを相手は選ぶ。
    fn search(i: usize, used: u32, att: &[(CardId, u32)], blk: &[CardId], stop: &dyn Fn(CardId, CardId) -> bool) -> (u32, u32) {
        if i == att.len() {
            return (0, 0);
        }
        // (止めた数, 止めたアタッカーの【インパクト】)
        let (n, imp) = search(i + 1, used, att, blk, stop);
        let mut best = (n, imp);
        for (j, &b) in blk.iter().enumerate() {
            if used >> j & 1 == 0 && stop(att[i].0, b) {
                let (n2, imp2) = search(i + 1, used | 1 << j, att, blk, stop);
                if (n2 + 1, imp2 + att[i].1) > best {
                    best = (n2 + 1, imp2 + att[i].1);
                }
            }
        }
        best
    }
    let att: Vec<(CardId, u32)> = attackers.iter().map(|&a| (a, s.keyword_value(a, crate::card::Keyword::Impact) as u32)).collect();
    let total_impact: u32 = att.iter().map(|a| a.1).sum();
    let (stopped, stopped_impact) = search(0, 0, &att, blockers, &can_stop);
    (attackers.len() as u32 - stopped, total_impact - stopped_impact)
}

/// 今アクティブか（このターンのアタックとブロックに使えるか）。
fn active(s: &State, c: CardId) -> bool {
    !s.cards[c as usize].rested
}

/// `me` から見た盤面の点数。自分のターン中（エクストラドロー、移動、メインフェイズ）の比較に使う。
///
/// 残っているAPは数えない（ターンの終わりに使わずに残ったAPは何も生まないため）。
/// APを節約する手（緑のAP軽減など）は、浮いたAPでもう1枚出せたときに、そのカードの分だけ点が上がる。
pub fn score(s: &State, me: u8, w: &Weights, energy_goal: u32) -> f32 {
    if s.is_over() {
        return if s.winner == Some(me) { 10_000.0 } else { -10_000.0 };
    }
    let pl = &s.players[me as usize];
    let opp = &s.players[1 - me as usize];
    let mut v = 0.0;

    // このターンのアタック: 自分のアクティブなキャラと、相手のアクティブなキャラ。
    let before_attack = s.active == me && matches!(s.phase, Phase::Start | Phase::Move | Phase::Main);
    if before_attack {
        let att: Vec<CardId> = pl.front.iter().copied().filter(|&c| active(s, c)).collect();
        let blk: Vec<CardId> = opp.front.iter().copied().filter(|&c| active(s, c)).collect();
        let (n, imp) = effective_attacks(s, &att, &blk);
        v += w.attack_now * n as f32 + w.impact * imp as f32;
        // 【狙い撃ち】で相手のキャラを指定して勝てるなら、そのキャラを退場させられる（A22）。
        let snipers = att.iter().filter(|&&c| s.has_keyword(c, Keyword::Snipe) && opp.front.iter().any(|&o| s.bp(c) >= s.bp(o))).count();
        v += w.snipe * snipers as f32;
    }

    // 次の自分のターン: 自分のキャラはエンドフェイズでアクティブになる（次の1回アクティブにならないキャラを除く）。
    // 相手のキャラも、相手のエンドフェイズで全部アクティブになる。
    let mine_next: Vec<CardId> = pl.front.iter().copied().filter(|&c| !s.cards[c as usize].frozen).collect();
    let (n, _) = effective_attacks(s, &mine_next, &opp.front);
    v += w.attack_next * n as f32;

    // 相手の次のターン: 相手のキャラは相手のスタートフェイズでアクティブになる（次の1回アクティブにならないキャラを除く）。
    let theirs: Vec<CardId> = opp.front.iter().copied().filter(|&c| !s.cards[c as usize].frozen).collect();
    let (n, _) = effective_attacks(s, &theirs, &mine_next);
    v -= w.defend * n as f32;

    v += w.hand * (pl.hand.len() as f32 - opp.hand.len() as f32);
    v += w.front * (pl.front.len() as f32 - opp.front.len() as f32);
    let life = |n: usize| -> f32 {
        if w.life_curve {
            (1..=n).map(|i| match i {
                1 => 3.0,
                2 => 2.0,
                3 => 1.5,
                _ => 1.0,
            }).sum()
        } else {
            n as f32
        }
    };
    v += w.life * (life(pl.life.len()) - life(opp.life.len()));
    let color = pl.front.iter().chain(&pl.energy).chain(&pl.hand).chain(&pl.deck).map(|&c| s.cards[c as usize].def.color).next();
    if let Some(color) = color {
        v += w.energy * s.energy(me, color).min(energy_goal) as f32;
    }
    v
}

/// 盤面に残しておくと厄介なキャラの点（除去の対象を選ぶときの順位にだけ使う）。
///
/// 場にいるあいだ働き続ける効果を、カードの効果データから数える。
/// 【常時】の効果（手札にある間だけのものと【ステップ】を除く）、【アタックフェイズ終了時】【移動した時】【アタック時】【起動メイン】が
/// 1つにつき1点、【インパクト】は1につき1点。【レイド】の枠の中の効果は、レイドしているときだけ数える。
/// 除去を使うかどうかには使わない（ユーザーの判断、strategy-theory.md 2-6）。
pub fn lingering(s: &State, c: CardId) -> f32 {
    use crate::card::{Event, Keyword, Static, Zone};
    let raided = s.is_raided(c);
    let mut v = 0.0;
    for ab in &s.cards[c as usize].def.abilities {
        if ab.raid_only && !raided {
            continue;
        }
        match ab.when.event {
            Event::Continuous if ab.when.zone == Some(Zone::Hand) => {}
            Event::Continuous => {
                let only_step = !ab.statics.is_empty()
                    && ab.statics.iter().all(|st| matches!(st, Static::Keyword { keyword: Keyword::Step, .. }));
                if !only_step {
                    v += 1.0;
                }
                for st in &ab.statics {
                    if let Static::Keyword { keyword: Keyword::Impact, value } = st {
                        v += value.unwrap_or(1) as f32;
                    }
                }
            }
            Event::EndOfOwnAttackPhase | Event::OnMoved | Event::OnAttack | Event::ActivateMain => v += 1.0,
            _ => {}
        }
    }
    v
}
