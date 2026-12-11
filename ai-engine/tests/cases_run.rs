//! tests/cases の全ケースを、ルールエンジンで実際に動かして確かめる。
//! 書き方は docs/testcases.md。

use std::collections::HashMap;

use serde_json::Value;
use ua_engine::card::{Color, Line};
use ua_engine::engine::{Action, Area, CardId, Config, Decision, State, TrigMode};
use ua_engine::testcase::{Case, CaseAction, CaseFile, Expect};
use ua_engine::{engine_dir, load_json, scenario};

type Names = HashMap<String, CardId>;

fn card(names: &Names, label: &str, name: &Option<String>) -> CardId {
    let name = name.as_ref().unwrap_or_else(|| panic!("{label}: card がありません"));
    *names.get(name).unwrap_or_else(|| panic!("{label}: {name} が setup にありません"))
}

fn to_action(a: &CaseAction, names: &Names, label: &str) -> Action {
    let c = || card(names, label, &a.card);
    match a.kind.as_str() {
        "Mulligan" => Action::Mulligan { redraw: a.mode.as_deref() == Some("REDRAW") },
        "ExtraDraw" => Action::ExtraDraw { use_it: a.mode.as_deref() == Some("USE") },
        "ToggleMove" => Action::ToggleMove { card: c() },
        "ConfirmMoves" => Action::ConfirmMoves,
        "Play" => {
            let line = match a.line.as_deref() {
                Some("FRONT") => Line::Front,
                Some("ENERGY") => Line::Energy,
                other => panic!("{label}: line が {other:?}"),
            };
            Action::Play { card: c(), line }
        }
        "Raid" => Action::Raid { card: c(), onto: card(names, label, &a.onto) },
        "UseEvent" => Action::UseEvent { card: c() },
        "Activate" => Action::Activate { card: c(), ability: a.index.unwrap_or(0) },
        "EndMain" => Action::EndMain,
        "Attack" => Action::Attack { card: c() },
        "EndAttack" => Action::EndAttack,
        "Block" => Action::Block { card: c() },
        "NoBlock" => Action::NoBlock,
        "PickLife" => Action::PickLife { card: c() },
        "Select" => Action::Select { card: c() },
        "DoneSelecting" => Action::DoneSelecting,
        "ChooseOption" => Action::ChooseOption { index: a.index.unwrap_or(0) },
        "Yes" => Action::Yes,
        "No" => Action::No,
        "Resolve" => Action::Resolve { index: a.index.unwrap_or(0) },
        "UseTrigger" => {
            let mode = match a.mode.as_deref() {
                Some("RAID") => TrigMode::Raid,
                Some("HAND") => TrigMode::Hand,
                _ => TrigMode::Normal,
            };
            Action::UseTrigger { card: c(), mode }
        }
        "SkipTrigger" => Action::SkipTrigger { card: c() },
        "Remove" => Action::Remove { card: c() },
        other => panic!("{label}: 操作 {other} はまだ動かせません"),
    }
}

/// 残っている「選ぶ場面」を、一番単純な選び方で進める（docs/testcases.md の 3）。
/// 手番のプレイヤーがフェイズの行動を選ぶ場面か、ターンの終わりで止まる。
fn settle(s: &mut State) {
    for _ in 0..200 {
        let pick = match &s.decision {
            Decision::None | Decision::GameOver | Decision::Halt => return,
            Decision::Move { player, .. } | Decision::Main { player } | Decision::Attack { player }
                if *player == s.active =>
            {
                return
            }
            Decision::Select { chosen, min, cands, .. } => {
                if chosen.len() >= *min as usize {
                    Action::DoneSelecting
                } else {
                    Action::Select { card: *cands.iter().find(|c| !chosen.contains(c)).expect("候補") }
                }
            }
            Decision::YesNo { .. } => Action::No,
            Decision::Choice { .. } => Action::ChooseOption { index: 0 },
            Decision::ResolveOrder { .. } => Action::Resolve { index: 0 },
            Decision::Block { .. } => Action::NoBlock,
            Decision::Mulligan { .. } => Action::Mulligan { redraw: false },
            Decision::ExtraDraw { .. } => Action::ExtraDraw { use_it: false },
            _ => s.legal_actions()[0].clone(),
        };
        s.step(&pick).expect("自動で選んだ行動");
    }
    panic!("自動で進める処理が終わりません");
}

fn area_name(a: Area) -> &'static str {
    match a {
        Area::Hand => "HAND",
        Area::Front => "FRONT",
        Area::Energy => "ENERGY",
        Area::Deck => "DECK",
        Area::Life => "LIFE",
        Area::Trash => "TRASH",
        Area::Removed => "REMOVED",
        Area::Under => "UNDER",
        Area::Revealed => "REVEALED",
        Area::Looking => "LOOKING",
        Area::Stack => "STACK",
    }
}

fn color(name: &str) -> Color {
    serde_json::from_value(Value::String(name.to_string())).expect("色の名前")
}

/// 確かめた値を返す。
fn observe(s: &State, e: &Expect, names: &Names, label: &str) -> Value {
    let player = || e.player.unwrap_or_else(|| panic!("{label}: player がありません")) as usize;
    match e.check.as_str() {
        "zone" => Value::from(area_name(s.cards[card(names, label, &e.card) as usize].area)),
        "count" => {
            let p = &s.players[player()];
            let n = match e.zone.as_deref() {
                Some("HAND") => p.hand.len(),
                Some("FRONT") => p.front.len(),
                Some("ENERGY") => p.energy.len(),
                Some("DECK") => p.deck.len(),
                Some("LIFE") => p.life.len(),
                Some("TRASH") => p.trash.len(),
                Some("REMOVED") => p.removed.len(),
                other => panic!("{label}: zone が {other:?}"),
            };
            Value::from(n)
        }
        "state" => {
            Value::from(if s.cards[card(names, label, &e.card) as usize].rested { "REST" } else { "ACTIVE" })
        }
        "bp" => Value::from(s.bp(card(names, label, &e.card))),
        "raided" => Value::from(s.is_raided(card(names, label, &e.card))),
        "energy" => Value::from(s.energy(player() as u8, color(e.color.as_deref().expect("color")))),
        "apActive" => Value::from(s.players[player()].ap_active),
        "apCostInHand" => Value::from(s.ap_cost(card(names, label, &e.card))),
        "lastUsedFromHand" => {
            let last = s.players[player()].used.last().map(|u| u.card);
            let name = names.iter().find(|(_, &id)| Some(id) == last).map(|(n, _)| n.clone());
            name.map_or(Value::Null, Value::from)
        }
        "legal" => {
            let a = to_action(e.action.as_ref().expect("action"), names, label);
            Value::from(s.legal_actions().contains(&a))
        }
        "canSelect" => {
            let c = card(names, label, &e.card);
            Value::from(matches!(&s.decision, Decision::Select { cands, .. } if cands.contains(&c)))
        }
        "decision" => {
            if s.decision.player() == e.player {
                Value::from(s.decision.kind())
            } else {
                Value::from(format!("{}（プレイヤー {:?}）", s.decision.kind(), s.decision.player()))
            }
        }
        "phase" => serde_json::to_value(format!("{:?}", s.phase).to_uppercase()).unwrap(),
        "gameOver" => Value::from(s.is_over()),
        "afterRest" => {
            let mut s2 = s.clone();
            s2.cards[card(names, label, &e.card) as usize].rested = true;
            observe(&s2, e.then.as_ref().expect("then"), names, label)
        }
        "resolvedCount" => Value::from(s.resolved_count(player() as u8, e.ability.as_deref().expect("ability"))),
        other => panic!("{label}: 確認 {other} はまだ動かせません"),
    }
}

fn expected(e: &Expect) -> Value {
    match e.check.as_str() {
        "afterRest" => expected(e.then.as_ref().expect("then")),
        _ => e.eq.clone().unwrap_or(Value::Null),
    }
}

/// 自動で進める前に確かめるもの（その場面で選べるかどうか）。
fn before_settle(e: &Expect) -> bool {
    matches!(e.check.as_str(), "legal" | "canSelect")
}

fn run_case(case: &Case, file: &str) -> Vec<String> {
    let label = format!("{file} {}", case.id);
    let config = Config { halt_at_turn_end: true, dedupe_hand: false, ..Config::default() };
    let (mut s, names) = scenario::build(&case.setup, config);
    s.start_at(case.setup.phase);
    for (i, a) in case.actions.iter().enumerate() {
        let action = to_action(a, &names, &label);
        if a.player.is_some() && s.decision.player() != a.player {
            return vec![format!(
                "{label}: 操作{} {} の前に、決める番がプレイヤー {:?}（場面 {}）",
                i + 1,
                a.kind,
                s.decision.player(),
                s.decision.kind()
            )];
        }
        if let Err(e) = s.step(&action) {
            return vec![format!("{label}: 操作{} {}: {e}", i + 1, a.kind)];
        }
    }
    let mut errors = Vec::new();
    let mut check = |s: &State, e: &Expect| {
        let got = observe(s, e, &names, &label);
        let want = expected(e);
        if got != want {
            errors.push(format!("{label}: {} {:?} は {want} のはずが {got}", e.check, e.card));
        }
    };
    for e in case.expect.iter().filter(|e| before_settle(e)) {
        check(&s, e);
    }
    settle(&mut s);
    for e in case.expect.iter().filter(|e| !before_settle(e)) {
        check(&s, e);
    }
    errors
}

#[test]
fn all_cases_pass() {
    let dir = engine_dir().join("tests/cases");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .expect("tests/cases")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    let mut errors = Vec::new();
    let mut total = 0;
    for path in paths {
        let file: CaseFile = load_json(&path).unwrap_or_else(|e| panic!("{e}"));
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        for case in &file.cases {
            total += 1;
            errors.extend(run_case(case, &name));
        }
    }
    println!("{total} 件のケースを動かしました");
    assert!(errors.is_empty(), "{} 件が合いません:\n{}", errors.len(), errors.join("\n"));
}
