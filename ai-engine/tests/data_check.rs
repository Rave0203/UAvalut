//! データの点検。ルールエンジンを作る前に、次のことを確かめる。
//!
//! 1. cards.json が型どおりに読めること（書き間違いが無いこと）
//! 2. cards.json の基本の数値が、シミュレーター本体の cards-data.js と食い違っていないこと
//! 3. 2つのデッキが50枚で、カードがすべて cards.json にあること
//! 4. テストケースが読めて、出てくるカードと名前がすべて分かること

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;
use ua_engine::card::{Ability, Act, Card, CardFile, CardType, Color, Event, Static, Step, TriggerKind};
use ua_engine::testcase::{CaseFile, Expect, ACTION_KINDS, CHECK_KINDS};
use ua_engine::{engine_dir, load_json};

fn load_cards() -> Vec<Card> {
    let mut cards = Vec::new();
    for path in ua_engine::card::card_files() {
        let file: CardFile = load_json(&path).unwrap();
        assert_eq!(file.schema, "ua-dsl/1");
        cards.extend(file.cards);
    }
    cards
}

/// カードプール（data/pools/ の pools）。
fn load_pools() -> BTreeMap<String, Vec<String>> {
    let mut pools = BTreeMap::new();
    for path in ua_engine::card::card_files() {
        let file: CardFile = load_json(&path).unwrap();
        pools.extend(file.pools);
    }
    pools
}

/// シミュレーター本体の cards-data.js を読み、カード番号ごとの情報を返す。
fn load_simulator_cards() -> HashMap<String, Value> {
    let path = engine_dir().join("../cards-data.js");
    let text = std::fs::read_to_string(&path).expect("cards-data.js を読めません");
    let start = text.find('[').unwrap();
    let end = text.rfind(']').unwrap();
    let list: Vec<Value> = serde_json::from_str(&text[start..=end]).unwrap();
    list.into_iter()
        .map(|c| (c["no"].as_str().unwrap().to_string(), c))
        .collect()
}

/// 「黄3」「黄-」「4000+」などから数字だけを取り出す。数字が無ければ0。
fn number_in(text: &str) -> u32 {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

fn color_char(color: Color) -> &'static str {
    match color {
        Color::Yellow => "黄",
        Color::Red => "赤",
        Color::Blue => "青",
        Color::Green => "緑",
        Color::Purple => "紫",
    }
}

fn trigger_word(kind: TriggerKind) -> &'static str {
    match kind {
        TriggerKind::None => "",
        TriggerKind::Active => "アクティブ",
        TriggerKind::Draw => "ドロー",
        TriggerKind::Get => "ゲット",
        TriggerKind::Raid => "レイド",
        TriggerKind::Color => "カラー",
        TriggerKind::Special => "スペシャル",
        TriggerKind::Final => "ファイナル",
    }
}

/// cards-data.js（公式カードリストの文字の欄）で発生エナジーが抜けていて、カード画像に合わせて直したもの。
/// 確かめた内容は effects-spec-6decks.md の「データの修正」。
fn gen_fix(no: &str) -> Option<u32> {
    const FIXES: &[(&str, u32)] = &[
        ("UA40BT/REZ-1-073", 1),
        ("UA40BT/REZ-1-069", 1),
        ("UA40BT/REZ-1-076", 1),
        ("UA40BT/REZ-1-077", 1),
        ("UA40BT/REZ-1-078", 1),
        ("UA40BT/REZ-1-071", 1),
        ("UA40BT/REZ-1-094", 2),
        // カードプール（effects-spec-pools.md の R）。画像の数に、条件付きの増加分（⊕）を足した数。
        ("UA40BT/REZ-1-067", 1),
        ("UA40BT/REZ-1-068", 1),
        ("UA40BT/REZ-1-070", 2),
        ("UA40BT/REZ-1-072", 1),
        ("UA40BT/REZ-1-074", 1),
        ("UA40BT/REZ-1-075", 1),
        ("UA40BT/REZ-1-079", 2),
        ("UA40BT/REZ-1-080", 2),
        ("UA40BT/REZ-1-081", 1),
        ("UA40BT/REZ-1-082", 2),
        ("UA40BT/REZ-1-083", 1),
        ("UA40BT/REZ-1-084", 1),
        ("UA40BT/REZ-1-085", 1),
        ("UA40BT/REZ-1-086", 2),
        ("UA40BT/REZ-1-087", 1),
        ("UA40BT/REZ-1-088", 2),
        ("UA40BT/REZ-1-089", 2),
        ("UA40BT/REZ-1-090", 1),
        ("UA40BT/REZ-1-091", 1),
        ("UA40BT/REZ-1-092", 1),
        ("UA40BT/REZ-1-093", 1),
    ];
    FIXES.iter().find(|f| f.0 == no).map(|f| f.1)
}

/// 効果の中に、条件付きで発生エナジーを増やすものがあれば、その量。
/// 常に働く効果のほか、このキャラ自身に「発生エナジー+」を与える形（【起動メイン】など）も数える（Q2532）。
fn conditional_gen_bonus(abilities: &[Ability]) -> u8 {
    let statics: u8 = abilities
        .iter()
        .flat_map(|a| &a.statics)
        .map(|s| match s {
            Static::GenEnergy { amount } => *amount,
            _ => 0,
        })
        .sum();
    statics + abilities.iter().map(|a| granted_gen_to_self(&a.steps)).max().unwrap_or(0)
}

/// 処理の中で、このキャラ自身に与える「発生エナジー+」の量（いちばん大きいもの）。
fn granted_gen_to_self(steps: &[Step]) -> u8 {
    let mut best = 0;
    for step in steps {
        let n = match step {
            Step::ActOn { target, acts, .. } if target.this => acts
                .iter()
                .map(|a| match a {
                    Act::Grant { effect: Static::GenEnergy { amount } } => *amount,
                    _ => 0,
                })
                .sum(),
            Step::May { steps, .. } | Step::Group { steps, .. } | Step::MayPayAp { steps, .. } => granted_gen_to_self(steps),
            Step::Choose { options, .. } => options.iter().map(|o| granted_gen_to_self(&o.steps)).max().unwrap_or(0),
            _ => 0,
        };
        best = best.max(n);
    }
    best
}

#[test]
fn cards_match_simulator_data() {
    let cards = load_cards();
    let sim = load_simulator_cards();
    let mut seen = HashSet::new();

    for card in &cards {
        assert!(seen.insert(card.no.clone()), "{} が2回書かれています", card.no);
        let s = sim
            .get(&card.no)
            .unwrap_or_else(|| panic!("{} が cards-data.js にありません", card.no));
        let label = format!("{} {}", card.no, card.name);

        assert_eq!(s["name"].as_str().unwrap(), card.name, "{label}: カード名");
        let sim_type = s["type"].as_str().unwrap();
        let expected_type = match card.card_type {
            CardType::Character => "キャラクター",
            CardType::Event => "イベント",
            CardType::Field => "フィールド",
        };
        assert_eq!(sim_type, expected_type, "{label}: 種類");
        assert_eq!(s["color"].as_str().unwrap(), color_char(card.color), "{label}: 色");
        // 「黄-」は0エナ。数字が無ければ0になる。
        assert_eq!(number_in(s["req"].as_str().unwrap()), card.req as u32, "{label}: 必要エナジー");
        assert_eq!(number_in(s["ap"].as_str().unwrap()), card.ap as u32, "{label}: 消費AP");

        match card.card_type {
            CardType::Character => {
                let bp = card.bp.unwrap_or_else(|| panic!("{label}: キャラなのに bp がありません"));
                assert_eq!(number_in(s["bp"].as_str().unwrap()), bp, "{label}: BP");
                // cards-data.js の発生エナジーは、条件付きの+分を含めた数（仕様メモ A13）。
                let gen = card.gen.unwrap_or_else(|| panic!("{label}: キャラなのに gen がありません"));
                let listed = gen_fix(&card.no).unwrap_or_else(|| number_in(s["gen"].as_str().unwrap()));
                assert_eq!(
                    listed,
                    (gen + conditional_gen_bonus(&card.abilities)) as u32,
                    "{label}: 発生エナジー（印刷分＋条件付きの増加分）"
                );
            }
            CardType::Event => {
                assert!(card.bp.is_none() && card.gen.is_none(), "{label}: イベントに bp / gen があります");
            }
            CardType::Field => {
                assert!(card.bp.is_none(), "{label}: フィールドに bp があります");
                let gen = card.gen.unwrap_or_else(|| panic!("{label}: フィールドなのに gen がありません"));
                let listed = gen_fix(&card.no).unwrap_or_else(|| number_in(s["gen"].as_str().unwrap()));
                assert_eq!(listed, gen as u32, "{label}: 発生エナジー");
            }
        }

        // 【レイド】を持つかどうかは、効果文の書き出しで分かる。
        let eff = s["eff"].as_str().unwrap();
        assert_eq!(eff.starts_with("【レイド】") || eff.contains("。【レイド】"), card.raid.is_some(), "{label}: 【レイド】の有無");
        if let Some(raid) = &card.raid {
            assert!(eff.contains(&format!("【レイド】〈{}〉", raid.onto)), "{label}: レイド先の名前");
        }
        // 【レイド】の枠の中の効果は、【レイド】を持つカードにしか無い。
        for a in &card.abilities {
            assert!(!a.raid_only || card.raid.is_some(), "{label}: {} は raidOnly ですが【レイド】がありません", a.id);
        }

        assert_eq!(s["trigK"].as_str().unwrap(), trigger_word(card.trigger.kind), "{label}: トリガーの種類");
        assert_eq!(card.trigger.kind == TriggerKind::None, card.trigger.steps.is_empty(), "{label}: トリガーの中身");
    }
}

#[test]
fn abilities_use_steps_or_statics_correctly() {
    for card in load_cards() {
        for a in &card.abilities {
            let label = format!("{} {} の {}", card.no, card.name, a.id);
            if a.when.event == Event::Continuous {
                assert!(a.steps.is_empty() && !a.statics.is_empty(), "{label}: 常に働く効果は statics だけを書きます");
            } else {
                assert!(a.statics.is_empty() && !a.steps.is_empty(), "{label}: 発動する効果は steps だけを書きます");
            }
            // id 付きの処理を if で参照しているなら、その id が前にあること。
            let mut ids = HashSet::new();
            check_step_refs(&a.steps, &mut ids, &label);
        }
    }
}

fn check_step_refs(steps: &[Step], ids: &mut HashSet<String>, label: &str) {
    let need = |r: &String, ids: &HashSet<String>| assert!(ids.contains(r), "{label}: {r} を参照していますが、前にありません");
    for step in steps {
        let when = match step {
            Step::Draw { when, .. }
            | Step::Discard { when, .. }
            | Step::LookTop { when, .. }
            | Step::ActOn { when, .. }
            | Step::ActivateAp { when, .. }
            | Step::DeckTopToLife { when, .. }
            | Step::HandToRemoved { when, .. }
            | Step::Fetch { when, .. } => when.as_ref(),
            Step::Group { when, .. } => Some(when),
            _ => None,
        };
        if let Some(step_ref) = when.and_then(|w| w.step.as_ref()) {
            need(step_ref, ids);
        }
        match step {
            Step::ActOn { target, acts, .. } => {
                if let Some(r) = &target.from_step {
                    need(r, ids);
                }
                if let Some(ps) = target.bp_max_up.as_ref().and_then(|u| u.per_step.as_ref()) {
                    need(&ps.step, ids);
                }
                for a in acts {
                    if let ua_engine::card::Act::Bp { per_step: Some(r), .. } = a {
                        need(r, ids);
                    }
                }
            }
            Step::Fetch { from_step: Some(r), .. }
            | Step::ReenterWithFaceDown { from_step: r }
            | Step::DelayedKoRetreat { from_step: r }
            | Step::Draw { per_step: Some(r), .. } => need(r, ids),
            _ => {}
        }
        let id = match step {
            Step::LookTop { id, .. }
            | Step::ActOn { id, .. }
            | Step::Mill { id, .. }
            | Step::Fetch { id, .. }
            | Step::Discard { id, .. }
            | Step::HandToDeckTop { id, .. }
            | Step::TrashToRemoved { id, .. }
            | Step::HandToRemoved { id, .. }
            | Step::DeclareReveal { id, .. }
            | Step::RevealTopToBottom { id, .. } => id.clone(),
            Step::May { id, .. } | Step::MayPayAp { id, .. } => Some(id.clone()),
            _ => None,
        };
        match step {
            Step::May { steps, .. } | Step::MayPayAp { steps, .. } | Step::Group { steps, .. } => check_step_refs(steps, ids, label),
            Step::Choose { options, .. } => {
                for o in options {
                    check_step_refs(&o.steps, &mut ids.clone(), label);
                }
            }
            Step::GrantPlayer { steps, .. } => check_step_refs(steps, &mut HashSet::new(), label),
            _ => {}
        }
        if let Some(id) = id {
            ids.insert(id);
        }
    }
}

#[test]
fn decks_are_legal_and_known() {
    let cards: HashMap<String, Card> = load_cards().into_iter().map(|c| (c.no.clone(), c)).collect();
    let decks: BTreeMap<String, Value> = load_json(&engine_dir().join("data/decks.json")).unwrap();
    let mut used = HashSet::new();

    for (name, deck) in decks.iter().filter(|(k, _)| k.as_str() != "note") {
        let mut total = 0;
        let mut special: HashMap<&str, u64> = HashMap::new();
        for (no, count) in deck.as_object().unwrap() {
            let count = count.as_u64().unwrap();
            let card = cards.get(no).unwrap_or_else(|| panic!("{name}: {no} が cards.json にありません"));
            assert!(count <= 4, "{name}: {no} が {count} 枚（4枚まで）");
            if card.trigger.kind.is_special_limited() {
                *special.entry(trigger_word(card.trigger.kind)).or_default() += count;
            }
            total += count;
            used.insert(no.clone());
        }
        assert_eq!(total, 50, "{name}: デッキは50枚");
        for (kind, n) in special {
            assert!(n <= 4, "{name}: 【{kind}】トリガーが {n} 枚（種類ごとに4枚まで）");
        }
    }
    let pooled: HashSet<String> = load_pools().into_values().flatten().collect();
    let unused: Vec<_> = cards.keys().filter(|no| !used.contains(*no) && !pooled.contains(*no)).collect();
    assert!(unused.is_empty(), "どのデッキにもカードプールにも入っていないカード: {unused:?}");
}

/// 再録で、言い回しだけが違い効果は同じカード（文を読み比べて確かめたもの）。
const WORDING_ONLY: &[&str] = &[
    "UA01DC/BLC-1-040", // 「1枚見て、山札の上か場外に置く」と「1枚見る。そのカードを〜置く」
    "UA08ST/BLC-1-104", // 「相手に1ダメージ」と「相手プレイヤーに1ダメージ」
    "EX07BT/BLC-2-050", // 「5枚見て、」と「5枚見る。その中から」
];

/// カードプールの番号は、どれも cards.json か data/pools/ に書かれている（再録の番号も含む）。
/// また、プールの番号は cards-data.js の作品と色に合う。
#[test]
fn pools_are_complete() {
    let cards = load_cards();
    let mut known: HashMap<String, &Card> = HashMap::new();
    for c in &cards {
        known.insert(c.no.clone(), c);
        for r in &c.reprints {
            known.insert(r.clone(), c);
        }
    }
    let sim = load_simulator_cards();
    for (name, list) in load_pools() {
        assert!(!list.is_empty(), "{name}: カードがありません");
        let first = &sim[&list[0]];
        let (work, color) = (first["work"].as_str().unwrap(), first["color"].as_str().unwrap());
        for no in &list {
            let card = known.get(no).unwrap_or_else(|| panic!("{name}: {no} の効果が書かれていません"));
            let s = &sim[no];
            assert_eq!(s["work"].as_str().unwrap(), work, "{name}: {no} の作品");
            assert_eq!(s["color"].as_str().unwrap(), color, "{name}: {no} の色");
            assert_eq!(s["name"].as_str().unwrap(), card.name, "{name}: {no} のカード名（再録の番号なら元のカードと同じ名前）");
            if !WORDING_ONLY.contains(&no.as_str()) {
                assert_eq!(s["eff"], sim[&card.no]["eff"], "{name}: {no} の効果文（再録の番号なら元のカードと同じ文）");
            }
        }
        // 作品と色が同じカードは全部入っている（イラスト違い _p は除く）。
        let all: Vec<&String> = sim
            .iter()
            .filter(|(no, s)| !no.contains("_p") && s["work"] == work && s["color"] == color)
            .map(|(no, _)| no)
            .collect();
        assert_eq!(all.len(), list.len(), "{name}: プールの枚数が cards-data.js と合いません");
    }
}

#[test]
fn test_cases_are_readable() {
    let known: HashSet<String> = load_cards().into_iter().map(|c| c.no).collect();
    let dir = engine_dir().join("tests/cases");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "テストケースが1つもありません");

    let mut ids = HashSet::new();
    let mut total = 0;
    for path in files {
        let file: CaseFile = load_json(&path).unwrap();
        for case in &file.cases {
            let label = format!("{} の {}", path.file_name().unwrap().to_string_lossy(), case.id);
            assert!(ids.insert(case.id.clone()), "{label}: id が重複しています");
            assert!(case.setup.active < 2, "{label}: active は 0 か 1");

            let mut aliases = HashSet::new();
            for player in &case.setup.players {
                for c in player.all_cards() {
                    assert!(known.contains(&c.card), "{label}: {} が cards.json にありません", c.card);
                    if let Some(under) = &c.raided_on {
                        assert!(known.contains(under), "{label}: {under} が cards.json にありません");
                    }
                    if let Some(a) = &c.alias {
                        assert!(aliases.insert(a.clone()), "{label}: 名前 {a} が重複しています");
                    }
                }
            }
            for action in &case.actions {
                assert!(ACTION_KINDS.contains(&action.kind.as_str()), "{label}: 知らない操作 {}", action.kind);
                assert!(action.player.is_some_and(|p| p < 2), "{label}: 操作に player（0 か 1）がありません");
                for name in [&action.card, &action.onto].into_iter().flatten() {
                    assert!(aliases.contains(name), "{label}: 操作の {name} が setup にありません");
                }
            }
            for expect in &case.expect {
                check_expect(expect, &aliases, &label);
            }
            total += 1;
        }
    }
    println!("テストケース {total} 件を読み込みました");
}

fn check_expect(expect: &Expect, aliases: &HashSet<String>, label: &str) {
    assert!(CHECK_KINDS.contains(&expect.check.as_str()), "{label}: 知らない確認 {}", expect.check);
    if let Some(card) = &expect.card {
        assert!(aliases.contains(card), "{label}: 確認の {card} が setup にありません");
    }
    if expect.check == "resolvedCount" {
        assert!(expect.ability.is_some(), "{label}: resolvedCount には ability（効果の id）が要ります");
    }
    if expect.check == "lastUsedFromHand" {
        let name = expect.eq.as_ref().and_then(Value::as_str).unwrap_or_default();
        assert!(aliases.contains(name), "{label}: 確認の {name} が setup にありません");
    }
    if let Some(action) = &expect.action {
        for name in [&action.card, &action.onto].into_iter().flatten() {
            assert!(aliases.contains(name), "{label}: 確認の {name} が setup にありません");
        }
    }
    if let Some(then) = &expect.then {
        check_expect(then, aliases, label);
    }
}

/// data/pools/ のファイルが、エンジンに埋め込む一覧（`data::POOLS_JSON`）にすべて入っている。
#[test]
fn pools_are_embedded() {
    let on_disk: Vec<String> = ua_engine::card::card_files()
        .iter()
        .filter(|p| p.parent().is_some_and(|d| d.ends_with("pools")))
        .map(|p| format!("pools/{}", p.file_name().unwrap().to_string_lossy()))
        .collect();
    let embedded: Vec<String> = ua_engine::data::POOLS_JSON.iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(on_disk, embedded, "data/pools/ にファイルを足したら src/lib.rs の POOLS_JSON にも足す");
}
