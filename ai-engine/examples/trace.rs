//! 撫子（プレイヤー0）と相手デッキの1試合をNPC同士で動かし、読める形で書き出す（分析用）。
//!
//! `cargo run --release --example trace -- red_gurren_lagann 0` のように、相手のデッキ名と種を渡す。
//! 撫子の手は全部、相手の手はカードを使う手とアタック・ブロックだけを出す。フィールドのキャラの `*` はレスト、括弧はBP÷100。
//! 撫子のターンの初めに、このターンに8レイド撫子を出せる手順（src/nadeko_plan.rs）があれば `** PLAN` の行に出す。
use ua_engine::agent::{Agent, RuleAgent};
use ua_engine::card::Color;
use ua_engine::engine::{Action, CardId, Config, Decision, State};

fn nm(s: &State, c: CardId) -> String {
    let i = &s.cards[c as usize];
    let d = i.def;
    // 「必要エナジー＋（レイドならR）＋名前」。レイド状態のキャラには ^ を付ける。
    let mut n = format!("{}{}{}", d.req, if d.raid.is_some() { "R" } else { "" }, d.name.replace(' ', ""));
    if !i.under.is_empty() { n.push_str("^"); }
    n
}
fn fld(s: &State, v: &[CardId]) -> String {
    v.iter().map(|&c| format!("{}{}({})", nm(s, c), if s.cards[c as usize].rested { "*" } else { "" }, s.bp(c) / 100)).collect::<Vec<_>>().join(" ")
}
fn act(s: &State, a: &Action) -> String {
    match a {
        Action::Play { card, line } => format!("Play {} -> {:?}", nm(s, *card), line),
        Action::Raid { card, onto } => format!("Raid {} onto {}", nm(s, *card), nm(s, *onto)),
        Action::UseEvent { card } => format!("Event {}", nm(s, *card)),
        Action::Activate { card, .. } => format!("Activate {}", nm(s, *card)),
        Action::Attack { card } => format!("Attack {}({})", nm(s, *card), s.bp(*card)),
        Action::Snipe { card, target } => format!("Snipe {} -> {}", nm(s, *card), nm(s, *target)),
        Action::Block { card } => format!("Block {}({})", nm(s, *card), s.bp(*card)),
        Action::Select { card } => format!("Select {}", nm(s, *card)),
        Action::ToggleMove { card } => format!("Move {}", nm(s, *card)),
        Action::Remove { card } => format!("Remove {}", nm(s, *card)),
        Action::UseTrigger { card, .. } => format!("UseTrigger {}", nm(s, *card)),
        Action::SkipTrigger { card } => format!("SkipTrigger {}", nm(s, *card)),
        other => format!("{other:?}"),
    }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opp = &args[1];
    let seed: u64 = args[2].parse().unwrap();
    let decks = [ua_engine::db::deck("yellow_nadeko"), ua_engine::db::deck(opp)];
    let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
    let mut ag = [RuleAgent, RuleAgent];
    let mut last = (99u8, 0u32);
    while !s.is_over() {
        let legal = s.legal_actions();
        let who = s.decision.player().unwrap_or(s.active);
        let cur = (s.active, s.players[s.active as usize].turns);
        if cur != last && !matches!(s.decision, Decision::Mulligan { .. }) {
            last = cur;
            println!("\n=== T{} P{} (own turn {}) life {}-{} ===", s.turn, s.active, s.players[s.active as usize].turns, s.players[0].life.len(), s.players[1].life.len());
            for p in 0..2u8 {
                let pl = &s.players[p as usize];
                println!("  P{p} AP{}/{} E{} hand[{}]: {}", pl.ap_active, pl.ap_total, s.energy(p, if p == 0 { Color::Yellow } else { s.cards[pl.deck[0] as usize].def.color }), pl.hand.len(), if p == 0 { pl.hand.iter().map(|&c| nm(&s, c)).collect::<Vec<_>>().join(" ") } else { String::new() });
                println!("     front: {} | energy: {} | trash {}", fld(&s, &pl.front), fld(&s, &pl.energy), pl.trash.len());
            }
        }
        if let Decision::ExtraDraw { player: 0 } = s.decision {
            if let Some(plan) = ua_engine::nadeko_plan::full_plan(&s, 0, 20000) {
                let mut t = s.clone();
                let mut out = Vec::new();
                for a in &plan {
                    out.push(act(&t, a));
                    t.step_unchecked(a);
                }
                println!("  ** PLAN: {}", out.join(" / "));
            }
        }
        let a = ag[who as usize].choose(&s, &legal);
        let show = who == 0 || matches!(a, Action::Attack { .. } | Action::Play { .. } | Action::Raid { .. } | Action::UseEvent { .. } | Action::Block { .. } | Action::NoBlock);
        if show {
            let extra = match &s.decision {
                Decision::Select { purpose, cands, .. } if who == 0 => format!("  [{} / cands: {}]", format!("{purpose:?}").split([' ', '{', '(']).next().unwrap_or(""), cands.iter().map(|&c| nm(&s, c)).collect::<Vec<_>>().join(" ")),
                Decision::Main { .. } if who == 0 => format!("  [AP{} hand: {}]", s.players[0].ap_active, s.players[0].hand.iter().map(|&c| nm(&s, c)).collect::<Vec<_>>().join(" ")),
                Decision::Choice { n, .. } if who == 0 => format!("  [choice of {n}]"),
                _ => String::new(),
            };
            println!("  P{who} {}: {}{}", s.decision.kind(), act(&s, &a), extra);
        }
        s.step_unchecked(&a);
    }
    println!("\nwinner {:?} turns {} life {}-{}", s.winner, s.turn, s.players[0].life.len(), s.players[1].life.len());
    println!("final hand P0: {}", s.players[0].hand.iter().map(|&c| nm(&s, c)).collect::<Vec<_>>().join(" "));
}
