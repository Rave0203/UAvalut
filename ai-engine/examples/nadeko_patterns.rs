//! 撫子の試合をNPC同士で動かし、序盤の置き方とフィールドの退場をパターンに分けて勝率を出す（分析用）。
//!
//! `cargo run --release --example nadeko_patterns -- 300 npc5` のように、相手1デッキあたりの試合数と相手の版（npc、npc4、npc5）を渡す。
//! 環境変数 `OPP` で相手を1デッキに絞れる。`RAW=1` なら1行1件の生の記録も出す（並べて動かしてあとで足し合わせる用）。
use std::collections::BTreeMap;
use ua_engine::agent::{Agent, LegacyAgent, RuleAgent};
use ua_engine::card::{CardType, Color};
use ua_engine::engine::{Action, Area, Config, State};

#[derive(Default)]
struct Tab(BTreeMap<String, [u32; 2]>);
impl Tab {
    fn add(&mut self, k: String, won: bool) {
        if std::env::var("RAW").is_ok() {
            println!("R\t{k}\t{}", won as u8);
        }
        self.0.entry(k).or_default()[won as usize] += 1;
    }
    fn print(&self, title: &str) {
        println!("\n## {title}\n| パターン | 試合 | 勝率 |\n|---|---|---|");
        for (k, [l, w]) in &self.0 {
            let n = l + w;
            if n >= 20 {
                println!("| {k} | {n} | {:.1}% |", 100.0 * *w as f64 / n as f64);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u64 = args[1].parse().unwrap();
    let opp_agent = args.get(2).map(String::as_str).unwrap_or("npc");
    let all = ["yellow_oguri_tamamo", "green_vodka_scarlet", "purple_renji_rukia", "red_gurren_lagann", "yellow_emilia", "purple_beatrice_subaru", "purple_hanekawa"];
    let only = std::env::var("OPP").ok();
    let opps: Vec<&str> = all.iter().copied().filter(|o| only.as_deref().is_none_or(|x| x == *o)).collect();
    let me = 0u8;
    let mut tabs: BTreeMap<&str, Tab> = BTreeMap::new();
    let mut events: Vec<(String, bool)> = Vec::new();
    let (mut wins, mut games) = (0, 0);
    for opp in opps.iter().copied() {
        let decks = [ua_engine::db::deck("yellow_nadeko"), ua_engine::db::deck(opp)];
        for seed in 0..n {
            let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
            let mut a0 = RuleAgent;
            let mut a1: Box<dyn Agent> = match opp_agent { "npc4" => Box::new(LegacyAgent(4)), "npc5" => Box::new(LegacyAgent(5)), _ => Box::new(RuleAgent) };
            let mut snaps: BTreeMap<u32, (usize, usize, u32, usize)> = BTreeMap::new();
            let mut plays: BTreeMap<u32, String> = BTreeMap::new();
            let mut first_raid4: Option<u32> = None;
            let mut first_raid8: Option<u32> = None;
            let mut evs: Vec<String> = Vec::new();
            let mut steps = 0;
            let mut last_turn = (s.active, s.players[me as usize].turns);
            // メインフェイズの手ごとに: (使ったカード, その時の相手の前線, 相手の前線の最大BP, 退場した自分のフィールド)
            let mut pending: Option<(String, Vec<u16>, i32, Vec<String>)> = None;
            while !s.is_over() && steps < 100_000 {
                steps += 1;
                let legal = s.legal_actions();
                let who = s.decision.player().unwrap_or(s.active);
                let a = if who == me { a0.choose(&s, &legal) } else { a1.choose(&s, &legal) };
                let my_turn = s.active == me;
                let t = s.players[me as usize].turns;
                let fields_before: Vec<u16> = s.players[me as usize].energy.iter().copied().filter(|&c| s.cards[c as usize].def.card_type == CardType::Field).collect();
                let at_main = matches!(s.decision, ua_engine::engine::Decision::Main { player } if player == me);
                if at_main || !my_turn {
                    if let Some((src, front, bp, fs)) = pending.take() {
                        if !fs.is_empty() {
                            let ko = front.iter().filter(|&&c| s.cards[c as usize].area != Area::Front).count();
                            for f in fs {
                                evs.push(format!("{f}|{src}|相手の前線の最大BP {}|退場{ko}", (bp / 1000) * 1000));
                            }
                        }
                    }
                }
                let src = match &a {
                    Action::UseEvent { card } => Some(s.cards[*card as usize].def.name.to_string()),
                    Action::Activate { card, .. } => Some(format!("{}{}の起動", s.cards[*card as usize].def.req, s.cards[*card as usize].def.name)),
                    Action::Play { card, .. } | Action::Raid { card, .. } => Some(format!("{}{}", s.cards[*card as usize].def.req, s.cards[*card as usize].def.name)),
                    _ => None,
                };
                if who == me && my_turn {
                    let code = match &a {
                        Action::Play { card, line } => {
                            let d = s.cards[*card as usize].def;
                            Some(match (d.card_type, line) {
                                (CardType::Field, _) => "場".to_string(),
                                (_, ua_engine::card::Line::Front) => "前".to_string(),
                                _ => "エ".to_string(),
                            })
                        }
                        Action::Raid { card, .. } => {
                            let r = s.cards[*card as usize].def.req;
                            if r == 4 && first_raid4.is_none() { first_raid4 = Some(t); }
                            if r == 8 && first_raid8.is_none() { first_raid8 = Some(t); }
                            Some(format!("R{r}"))
                        }
                        _ => None,
                    };
                    if let Some(c) = code { plays.entry(t).or_default().push_str(&c); }
                }
                if at_main && src.is_some() {
                    let front = s.players[1].front.to_vec();
                    let bp = front.iter().map(|&c| s.bp(c)).max().unwrap_or(0);
                    pending = Some((src.clone().unwrap(), front, bp, Vec::new()));
                }
                s.step_unchecked(&a);
                // 自分のフィールドがエナジーLから離れたか
                if my_turn {
                    for f in &fields_before {
                        if s.cards[*f as usize].area != Area::Energy {
                            if let Some(p) = pending.as_mut() {
                                p.3.push(s.cards[*f as usize].def.name.clone());
                            }
                        }
                    }
                }
                let now = (s.active, s.players[me as usize].turns);
                if now != last_turn && last_turn.0 == me {
                    let p = &s.players[me as usize];
                    let nad_front = p.front.iter().filter(|&&c| s.cards[c as usize].def.name == "千石 撫子").count();
                    snaps.insert(last_turn.1, (p.front.len(), nad_front, s.energy(me, Color::Yellow), p.hand.len()));
                }
                last_turn = now;
            }
            let won = s.winner == Some(me);
            games += 1;
            if won { wins += 1; }
            let first = if seed % 2 == 0 { "先攻" } else { "後攻" };
            let get = |t: u32| snaps.get(&t).copied().unwrap_or_default();
            let tab = |k: &'static str, tabs: &mut BTreeMap<&str, Tab>, v: String| tabs.entry(k).or_default().add(format!("{k}\t{v}"), won);
            tab("先攻・後攻", &mut tabs, first.into());
            let op: Vec<String> = (1..=3).map(|t| plays.get(&t).cloned().unwrap_or("-".into())).collect();
            tab("1〜3ターン目の置き方（前=前線、エ=エナジーL、場=フィールド、R4=4レイド）", &mut tabs, format!("{} / {}", first, op.join(" / ")));
            for t in 2..=4 {
                let (f, nf, e, _) = get(t);
                let k = ["", "", "2ターン目終わりの盤面", "3ターン目終わりの盤面", "4ターン目終わりの盤面"][t as usize];
                tabs.entry(k).or_default().add(format!("{k}\t前線{f}（撫子{nf}）・エナジー{e}"), won);
            }
            tab("4レイド撫子を初めてレイドしたターン", &mut tabs, first_raid4.map_or("なし".into(), |t| format!("{t}ターン目")));
            tab("8レイド撫子を初めてレイドしたターン", &mut tabs, first_raid8.map_or("なし".into(), |t| format!("{t}ターン目")));
            let n_snake = evs.iter().filter(|e| e.starts_with("蛇切縄")).count();
            let n_gos = evs.iter().filter(|e| e.starts_with("ご神体")).count();
            tab("フィールドを退場させた回数（蛇切縄・ご神体）", &mut tabs, format!("蛇切縄{n_snake}・ご神体{n_gos}"));
            for e in evs { events.push((e, won)); }
            let _ = opp;
        }
    }
    println!("撫子の勝率 {:.1}%（{games}試合、相手は {opp_agent}）", 100.0 * wins as f64 / games as f64);
    for (k, t) in &tabs { t.print(k); }
    let mut ev = Tab::default();
    for (e, w) in &events { ev.add(format!("フィールドの退場\t{e}"), *w); }
    ev.print("フィールドの退場（そのフィールド|使ったカード|相手の前線の最大BP|退場させた相手のキャラ）。勝率はその試合の勝率");
}
