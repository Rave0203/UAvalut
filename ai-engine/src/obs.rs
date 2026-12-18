//! 学習用の観測（そのプレイヤーに見える情報だけ）と、選べる行動の特徴。
//!
//! 説明は docs/observation.md。要点は次のとおり。
//! - 観測は `globals`（盤面全体の数字）と `tokens`（見えるカード1枚につき1行）の2つ。
//! - 相手の手札、両者の山札とライフの中身、相手が見ている山札のカードは入れない。枚数だけ入れる。
//!   ただし、効果で山札の上や下に置いて位置を知っているカードは入れる（自分のカードと、相手のカードのうち両者に見える場所から置いたもの）。
//! - 行動は `legal_actions()` の並びのまま。行動ごとに、どのトークン（カード）を指すかなどの特徴を付ける。
//!   カードを内部の番号（CardId）では指さない。番号から相手の手札の中身が分かってしまうため。

use crate::card::{CardType, Color};
use crate::engine::{Action, CardId, Decision, OptionFor, Phase, SelectFor, State, TrigMode, YesNoFor};

/// トークン1行の長さ。
pub const TOKEN_DIM: usize = 16;
/// 行動の特徴1行の長さ。
pub const ACTION_DIM: usize = 6;
/// `globals` の長さ。
pub const GLOBAL_DIM: usize = 88;

/// 1人のプレイヤーから見た盤面。
#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub globals: Vec<f32>,
    pub tokens: Vec<[f32; TOKEN_DIM]>,
    /// 選べる行動の特徴（`legal_actions()` と同じ並び）。決める番でないプレイヤーには空。
    pub actions: Vec<[i32; ACTION_DIM]>,
}

/// トークンの「置き場所」の番号（tokens の列2）。
pub mod zone {
    pub const HAND: f32 = 0.0;
    pub const FRONT: f32 = 1.0;
    pub const ENERGY: f32 = 2.0;
    pub const TRASH: f32 = 3.0;
    pub const REMOVED: f32 = 4.0;
    pub const UNDER: f32 = 5.0;
    pub const REVEALED: f32 = 6.0;
    pub const LOOKING: f32 = 7.0;
    pub const STACK: f32 = 8.0;
    /// 場のキャラの下に裏向きで置かれたカード。相手のものは種類を -1 にして、枚数だけ分かるようにする（A17）。
    pub const FACE_DOWN: f32 = 9.0;
    /// 山札の中で、置き場所を知っているカード（効果で山札の上や下に置いたカード）。列3は山札の上から何枚目か（0が次に引くカード）。
    /// 自分のカードは自分が置いたものすべて、相手のカードは両者に見える場所から置いたものだけ。山札を混ぜると忘れる。
    pub const DECK: f32 = 10.0;
}

/// 行動の種類の番号（actions の列0）。`Action` の並びと同じ。
pub fn action_type(a: &Action) -> i32 {
    match a {
        Action::Mulligan { .. } => 0,
        Action::ExtraDraw { .. } => 1,
        Action::ToggleMove { .. } => 2,
        Action::ConfirmMoves => 3,
        Action::Play { .. } => 4,
        Action::Raid { .. } => 5,
        Action::UseEvent { .. } => 6,
        Action::Activate { .. } => 7,
        Action::EndMain => 8,
        Action::Attack { .. } => 9,
        Action::EndAttack => 10,
        Action::Block { .. } => 11,
        Action::NoBlock => 12,
        Action::PickLife { .. } => 13,
        Action::Select { .. } => 14,
        Action::DoneSelecting => 15,
        Action::ChooseOption { .. } => 16,
        Action::Yes => 17,
        Action::No => 18,
        Action::Resolve { .. } => 19,
        Action::UseTrigger { .. } => 20,
        Action::SkipTrigger { .. } => 21,
        Action::Remove { .. } => 22,
        Action::Continue => 23,
        Action::Snipe { .. } => 24,
    }
}

/// 行動の種類の数。
pub const ACTION_TYPES: usize = 25;

/// カードの種類の番号（tokens の列0）。`data/cards.json` の並び順。
pub fn kind_id(s: &State, c: CardId) -> usize {
    let def = s.cards[c as usize].def;
    s.db.cards.iter().position(|k| std::ptr::eq(k, def)).expect("カードデータにあるカード")
}

fn color_code(c: Color) -> f32 {
    match c {
        Color::Yellow => 0.0,
        Color::Red => 1.0,
        Color::Blue => 2.0,
        Color::Green => 3.0,
        Color::Purple => 4.0,
    }
}

fn decision_code(d: &Decision) -> usize {
    match d {
        Decision::None => 0,
        Decision::Mulligan { .. } => 1,
        Decision::ExtraDraw { .. } => 2,
        Decision::Move { .. } => 3,
        Decision::Main { .. } => 4,
        Decision::Attack { .. } => 5,
        Decision::Block { .. } => 6,
        Decision::PickLife { .. } => 7,
        Decision::TriggerCheck { .. } => 8,
        Decision::Select { .. } => 9,
        Decision::YesNo { .. } => 10,
        Decision::Choice { .. } => 11,
        Decision::Remove { .. } => 12,
        Decision::ResolveOrder { .. } => 13,
        Decision::Halt => 14,
        Decision::GameOver => 15,
    }
}

fn select_code(p: &SelectFor) -> usize {
    match p {
        SelectFor::ActOn { .. } => 0,
        SelectFor::LookPick { .. } => 1,
        SelectFor::Discard { .. } => 2,
        SelectFor::MassMove => 3,
        SelectFor::PlayFromHand { .. } => 4,
        // 手札からこのキャラにレイドさせる（1-056）も、レイド先を選ぶ場面と同じ番号にする（globals の枠を増やさないため）。
        SelectFor::RaidTarget { .. } | SelectFor::RaidOntoSelf { .. } => 5,
        SelectFor::HandLimit => 6,
        SelectFor::ActivateDiscard { .. } => 7,
        SelectFor::LookOrder { .. } => 8,
        SelectFor::Fetch { .. } => 9,
        SelectFor::HandToTop { .. } => 10,
        SelectFor::ToRemoved { .. } => 11,
        SelectFor::Transfer { .. } => 12,
        SelectFor::ProtectCost => 13,
        SelectFor::DiscardRecord { .. } => 14,
    }
}

/// `player` から見た観測を作る。
pub fn observe(s: &State, player: u8) -> Observation {
    let me = player as usize;
    let opp = 1 - me;
    let rel = |owner: u8| if owner as usize == me { 0.0 } else { 1.0 };

    // ---------- tokens ----------
    let mut tokens: Vec<[f32; TOKEN_DIM]> = Vec::new();
    let mut ids: Vec<CardId> = Vec::new();
    let push = |c: CardId, zone: f32, pos: usize, tokens: &mut Vec<[f32; TOKEN_DIM]>, ids: &mut Vec<CardId>| {
        let inst = &s.cards[c as usize];
        let def = inst.def;
        let in_my_hand = zone == zone::HAND;
        let on_field = zone == zone::FRONT || zone == zone::ENERGY;
        let mut t = [0.0f32; TOKEN_DIM];
        t[0] = kind_id(s, c) as f32;
        t[1] = rel(inst.owner);
        t[2] = zone;
        t[3] = pos as f32;
        t[4] = (on_field && inst.rested) as u8 as f32;
        t[5] = (on_field && inst.frozen) as u8 as f32;
        t[6] = if on_field { s.bp(c) as f32 / 1000.0 } else { def.bp.unwrap_or(0) as f32 / 1000.0 };
        t[7] = def.bp.unwrap_or(0) as f32 / 1000.0;
        t[8] = def.req as f32;
        t[9] = if in_my_hand { s.ap_cost(c) as f32 } else { def.ap as f32 };
        t[10] = def.gen.unwrap_or(0) as f32;
        t[11] = match def.card_type {
            CardType::Event => 1.0,
            CardType::Field => 2.0,
            CardType::Character if def.also_event => 3.0,
            CardType::Character => 0.0,
        };
        t[12] = def.raid.is_some() as u8 as f32;
        t[13] = (on_field && s.is_raided(c)) as u8 as f32;
        t[14] = color_code(def.color);
        tokens.push(t);
        ids.push(c);
    };
    let pl = [&s.players[me], &s.players[opp]];
    for (i, &c) in pl[0].hand.iter().enumerate() {
        push(c, zone::HAND, i, &mut tokens, &mut ids);
    }
    for p in pl {
        for (i, &c) in p.front.iter().enumerate() {
            push(c, zone::FRONT, i, &mut tokens, &mut ids);
        }
        for (i, &c) in p.energy.iter().enumerate() {
            push(c, zone::ENERGY, i, &mut tokens, &mut ids);
        }
        for (i, &c) in p.front.iter().chain(&p.energy).enumerate() {
            for &u in &s.cards[c as usize].under {
                if !s.cards[u as usize].face_down {
                    push(u, zone::UNDER, i, &mut tokens, &mut ids);
                } else if s.cards[u as usize].owner as usize == me {
                    push(u, zone::FACE_DOWN, i, &mut tokens, &mut ids);
                } else {
                    // 相手の裏向きのカードは中身が見えない。枚数だけ分かるように、中身のない行を入れる。
                    let mut t = [0.0f32; TOKEN_DIM];
                    t[0] = -1.0;
                    t[1] = 1.0;
                    t[2] = zone::FACE_DOWN;
                    t[3] = i as f32;
                    tokens.push(t);
                    ids.push(CardId::MAX);
                }
            }
        }
        for (i, &c) in p.trash.iter().enumerate() {
            push(c, zone::TRASH, i, &mut tokens, &mut ids);
        }
        for (i, &c) in p.removed.iter().enumerate() {
            push(c, zone::REMOVED, i, &mut tokens, &mut ids);
        }
        for (i, &c) in p.revealed.iter().enumerate() {
            push(c, zone::REVEALED, i, &mut tokens, &mut ids);
        }
        for (i, &c) in p.stack.iter().enumerate() {
            push(c, zone::STACK, i, &mut tokens, &mut ids);
        }
        // 山札は一番上が並びの最後。上から数えた位置にする。
        let mine = std::ptr::eq(p, pl[0]);
        for (i, &c) in p.deck.iter().enumerate().rev() {
            let inst = &s.cards[c as usize];
            if (mine && inst.known_in_deck) || inst.public_in_deck {
                push(c, zone::DECK, p.deck.len() - 1 - i, &mut tokens, &mut ids);
            }
        }
    }
    // 山札の上から見ているカードは、見ている本人にだけ見える。
    for (i, &c) in pl[0].looking.iter().enumerate() {
        push(c, zone::LOOKING, i, &mut tokens, &mut ids);
    }

    // 今の場面で役割のあるカード（列15）: 1=選べる候補、2=選んだ、3=ブロックされるアタッカー、4=移動で選んだ。
    let role_of = |c: CardId| -> f32 {
        match &s.decision {
            Decision::Select { cands, chosen, .. } if s.decision.player() == Some(player) => {
                if chosen.contains(&c) {
                    2.0
                } else if cands.contains(&c) {
                    1.0
                } else {
                    0.0
                }
            }
            Decision::Block { attacker, .. } if *attacker == c => 3.0,
            Decision::Move { selected, .. } if selected.contains(&c) => 4.0,
            Decision::Remove { cands, .. } if s.decision.player() == Some(player) && cands.contains(&c) => 1.0,
            _ => 0.0,
        }
    };
    for (t, &c) in tokens.iter_mut().zip(&ids) {
        t[15] = role_of(c);
    }

    // ---------- globals ----------
    let mut g = vec![0.0f32; GLOBAL_DIM];
    g[0] = s.turn as f32 / 20.0;
    g[1] = (s.active as usize == me) as u8 as f32;
    g[2] = (s.first as usize == me) as u8 as f32;
    let phase = match s.phase {
        Phase::Start => 0,
        Phase::Move => 1,
        Phase::Main => 2,
        Phase::Attack => 3,
        Phase::End => 4,
    };
    g[3 + phase] = 1.0; // 3..8
    // 相手が決める場面の細かい中身（種類、選ぶ枚数、目的）は観測に入れない。
    // 「カードを選ぶ」場面は候補があるときだけ作られるので、中身から相手の手札や山札の上が分かってしまうため。
    let mine = s.decision.player() == Some(player);
    let opp_deciding = s.decision.player().is_some() && !mine;
    if !opp_deciding {
        g[8 + decision_code(&s.decision)] = 1.0; // 8..24
    }
    g[24] = mine as u8 as f32;
    g[69] = opp_deciding as u8 as f32;
    for (k, p) in pl.iter().enumerate() {
        let o = 25 + k * 8; // 25..41
        g[o] = p.life.len() as f32;
        g[o + 1] = p.deck.len() as f32 / 10.0;
        g[o + 2] = p.hand.len() as f32;
        g[o + 3] = p.ap_total as f32;
        g[o + 4] = p.ap_active as f32;
        g[o + 5] = p.front.len() as f32;
        g[o + 6] = p.energy.len() as f32;
        g[o + 7] = p.turns as f32 / 10.0;
    }
    for (k, idx) in [me, opp].into_iter().enumerate() {
        let color = s.players[idx].front.iter().chain(&s.players[idx].energy).map(|&c| s.cards[c as usize].def.color).next();
        g[41 + k] = color.map_or(0.0, |c| s.energy(idx as u8, c) as f32);
    }
    // このターンに手札から使ったカード（公開されている）の最後の1枚。
    let active = &s.players[s.active as usize];
    if let Some(u) = active.used.last() {
        g[43] = kind_id(s, u.card) as f32 + 1.0;
        g[44] = u.via_raid as u8 as f32;
    }
    g[45] = active.used.len() as f32;
    let detail = if opp_deciding { &Decision::None } else { &s.decision };
    match detail {
        Decision::Select { min, max, chosen, purpose, .. } => {
            g[46] = *min as f32;
            g[47] = *max as f32;
            g[48] = chosen.len() as f32;
            g[49 + select_code(purpose)] = 1.0; // 49..65
        }
        Decision::YesNo { purpose, .. } => {
            g[65] = match purpose {
                YesNoFor::May { .. } => 1.0,
                YesNoFor::RaidToFront { .. } => 2.0,
                YesNoFor::PayAp { .. } => 3.0,
                YesNoFor::ReplaceLeave { .. } => 4.0,
                YesNoFor::SubstituteKo { .. } => 5.0,
            };
        }
        Decision::Choice { n, purpose, .. } => {
            g[66] = *n as f32;
            g[67] = match purpose {
                OptionFor::Instead { .. } => 1.0,
                OptionFor::ActivateAp { .. } => 2.0,
                OptionFor::PlaceLine { .. } => 3.0,
                OptionFor::Mill { .. } => 4.0,
                OptionFor::Choose { .. } => 5.0,
                OptionFor::Declare { .. } => 6.0,
                OptionFor::RevealPlay { .. } => 7.0,
            };
        }
        Decision::PickLife { left, .. } => g[68] = *left as f32,
        _ => {}
    }
    // このターンの記録（どちらにも見える情報）。
    for (k, idx) in [me, opp].into_iter().enumerate() {
        let p = &s.players[idx];
        let o = 70 + k * 6; // 70..82
        g[o] = p.raids as f32;
        g[o + 1] = p.trash.iter().filter(|&&c| State::is_event(s.cards[c as usize].def)).count() as f32;
        g[o + 2] = (!p.paid_ap_colors.is_empty()) as u8 as f32;
        g[o + 3] = p.used.iter().any(|u| State::is_event(s.cards[u.card as usize].def)) as u8 as f32;
        g[o + 4] = p.attacked.len() as f32;
        g[o + 5] = p.energy.iter().filter(|&&c| s.cards[c as usize].def.card_type == CardType::Field).count() as f32;
    }

    // ---------- actions ----------
    let mut actions = Vec::new();
    if s.decision.player() == Some(player) && !s.is_over() {
        let tok = |c: CardId| ids.iter().position(|&x| x == c).map_or(-1, |i| i as i32);
        for a in s.legal_actions() {
            let mut f = [action_type(&a), -1, -1, -1, 0, -1];
            match a {
                Action::Mulligan { redraw } => f[4] = redraw as i32,
                Action::ExtraDraw { use_it } => f[4] = use_it as i32,
                Action::ToggleMove { card }
                | Action::UseEvent { card }
                | Action::Attack { card }
                | Action::Block { card }
                | Action::Select { card }
                | Action::SkipTrigger { card }
                | Action::Remove { card } => f[1] = tok(card),
                Action::Play { card, line } => {
                    f[1] = tok(card);
                    f[3] = line as i32;
                }
                Action::Snipe { card, target } => {
                    f[1] = tok(card);
                    f[2] = tok(target);
                }
                Action::Raid { card, onto } => {
                    f[1] = tok(card);
                    f[2] = tok(onto);
                }
                Action::Activate { card, ability } => {
                    f[1] = tok(card);
                    f[4] = ability as i32;
                }
                Action::UseTrigger { card, mode } => {
                    f[1] = tok(card);
                    f[4] = match mode {
                        TrigMode::Normal => 0,
                        TrigMode::Raid => 1,
                        TrigMode::Hand => 2,
                    };
                }
                // 相手のライフは裏向きなので、カードではなくライフの何枚目かで指す。
                Action::PickLife { card } => {
                    let owner = s.cards[card as usize].owner as usize;
                    f[5] = s.players[owner].life.iter().position(|&x| x == card).map_or(-1, |i| i as i32);
                }
                Action::ChooseOption { index } | Action::Resolve { index } => f[4] = index as i32,
                _ => {}
            }
            actions.push(f);
        }
    }
    Observation { globals: g, tokens, actions }
}
