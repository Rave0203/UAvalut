//! 追加6デッキの効果と、そのために足した共通ルール（effects-spec-6decks.md の A16〜A31）を確かめる。
//! 盤面を直接組み、行動を1つずつ進めて結果を見る。

use ua_engine::card::{Color, Line, PlayerEffect};
use ua_engine::engine::{Action, Area, CardId, Config, Decision, Phase, State, TrigMode, Used};

/// 効果のない埋め合わせのカード（緑、トリガー【ドロー】）。
const FILLER: &str = "UA59BT/UPD-1-088";

// BLEACH 紫
const REN045: &str = "UA08BT/BLC-1-045"; // 0恋次（アクティブ）
const REN052: &str = "EX07BT/BLC-2-052"; // 1恋次
const RUK083: &str = "UA01DC/BLC-4-083"; // 2ルキア
const REN049: &str = "EX15BT/BLC-4-049"; // 2恋次
const RUK054: &str = "EX15BT/BLC-4-054"; // 3ルキア
const ICH082: &str = "UA01DC/BLC-4-082"; // 3一護
const ICH041: &str = "UA08BT/BLC-1-041"; // 5レイド一護
const REN047: &str = "UA08BT/BLC-1-047"; // 4レイド恋次（BLC-1-047）
const REN050: &str = "EX15BT/BLC-4-050"; // 4レイド恋次（BLC-4-050）
// グレンラガン 赤
const KAM042: &str = "UA56BT/TTG-1-042"; // 0カミナ
const SIM051: &str = "UA56BT/TTG-1-051"; // 0シモン（ドロー）
const KAM045: &str = "UA56BT/TTG-1-045"; // 1カミナ
const SIM055: &str = "UA56BT/TTG-1-055"; // 1シモン
const LAGANN: &str = "UA56BT/TTG-1-076"; // 2レイドラガン
const YOKO068: &str = "UA56BT/TTG-1-068"; // 3ヨーコ
const GUREN: &str = "UA56BT/TTG-1-072"; // 3レイドグレン
const KAM046: &str = "UA56BT/TTG-1-046"; // 4カミナ
const GL: &str = "UA56BT/TTG-1-073"; // 4レイドグレンラガン
const GIGA: &str = "UA56BT/TTG-1-081"; // ギガドリルブレイク
// リゼロ 黄
const PUCK0: &str = "EX17BT/REZ-2-001"; // 0パック
const EMI023: &str = "UA40BT/REZ-1-023"; // 0エミリア（ドロー）
const EMI022: &str = "UA40BT/REZ-1-022"; // 0エミリア（ゲット）
const EMI026: &str = "UA40BT/REZ-1-026"; // 3エミリア
const SUB101: &str = "UA40ST/REZ-1-101"; // 3スバル
const EMI027: &str = "UA40BT/REZ-1-027"; // 5レイドエミリア
const EMT: &str = "UA40BT/REZ-1-029"; // E・M・T
// リゼロ 紫
const BEA073: &str = "UA40BT/REZ-1-073"; // 0ベアトリス
const SUB069: &str = "UA40BT/REZ-1-069"; // 1スバル
const KINSHO: &str = "UA40BT/REZ-1-094"; // 3禁書庫（フィールド）
const BEA077: &str = "UA40BT/REZ-1-077"; // 3レイドベアトリス
const ELMINYA: &str = "UA40BT/REZ-1-096"; // エル・ミーニャ
const BEA076: &str = "UA40BT/REZ-1-076"; // 2ベアトリス（手札を山札の上へ）
// 物語 紫
const BH061: &str = "UA42BT/MGS-1-061"; // 5レイドブラック羽川
const BH023: &str = "EX18BT/MGS-2-023"; // 4レイドブラック羽川（MGS-2-023）
const GOSHUJIN: &str = "EX18BT/MGS-2-024"; // ご主人に最後のご奉仕にゃん
const BH060: &str = "UA42BT/MGS-1-060"; // 4レイドブラック羽川（MGS-1-060）
const KUIKOROSU: &str = "UA42BT/MGS-1-063"; // 食い殺されたいのかにゃん？
const HITAGI3: &str = "EX18BT/MGS-2-019"; // 3ひたぎ
const HITAGI0: &str = "EX18BT/MGS-2-020"; // 0ひたぎ
const HANE021: &str = "EX18BT/MGS-2-021"; // 3羽川（アクティブ）
const HANE059: &str = "UA42BT/MGS-1-059"; // 2羽川
const HANE055: &str = "UA42BT/MGS-1-055"; // 1羽川
const HANE054: &str = "UA42BT/MGS-1-054"; // 0羽川（トリガーなし）
// 物語 黄
const NAD005: &str = "EX18BT/MGS-2-005"; // 8レイド撫子
const KAIKI: &str = "EX18BT/MGS-2-001"; // 4貝木
const GOSHINTAI: &str = "EX18BT/MGS-2-012"; // ご神体（フィールド）
const NAD012: &str = "UA42BT/MGS-1-012"; // 0撫子（アクティブ）
const NAD014: &str = "UA42BT/MGS-1-014"; // 2撫子
const NAD015: &str = "UA42BT/MGS-1-015"; // 4レイド撫子
const KAIJU: &str = "UA42BT/MGS-1-029"; // 解呪の儀式
const SNAKE: &str = "UA42BT/MGS-1-027"; // 蛇切縄（フィールド）
const NAD013: &str = "UA42BT/MGS-1-013"; // 3撫子（黄2）
const ARARAGI3: &str = "UA42BT/MGS-1-001"; // 3阿良々木 暦（黄2）

/// テスト用の盤面。プレイヤー0の手番、3ターン目以降（APは3枚）。
struct T {
    s: State,
}

impl T {
    fn new() -> T {
        let config = Config { halt_at_turn_end: true, dedupe_hand: false, ..Config::default() };
        let mut s = State::empty(ua_engine::db::card_db(), config, 1);
        s.active = 0;
        s.first = 1;
        s.turn = 5;
        for p in 0..2u8 {
            let pl = &mut s.players[p as usize];
            pl.turns = 3;
            pl.ap_total = 3;
            pl.ap_active = 3;
            for _ in 0..20 {
                s.add_card(FILLER, p, Area::Deck);
            }
            for _ in 0..5 {
                s.add_card(FILLER, p, Area::Life);
            }
        }
        T { s }
    }

    fn add(&mut self, no: &str, p: u8, area: Area) -> CardId {
        self.s.add_card(no, p, area)
    }

    fn add_n(&mut self, no: &str, p: u8, area: Area, n: usize) -> Vec<CardId> {
        (0..n).map(|_| self.add(no, p, area)).collect()
    }

    /// `top` を `base` に重ねた（レイドした）キャラを場に置く。
    fn raided(&mut self, top: &str, base: &str, p: u8, area: Area) -> (CardId, CardId) {
        let t = self.add(top, p, area);
        let b = self.add(base, p, Area::Stack);
        self.s.put_under(t, b, false);
        (t, b)
    }

    fn start(&mut self, phase: Phase) {
        self.s.start_at(phase);
    }

    fn go(&mut self, a: Action) {
        let kind = self.s.decision.kind();
        self.s.step(&a).unwrap_or_else(|e| panic!("{e}（場面 {kind}）"));
    }

    fn pick(&mut self, cards: &[CardId]) {
        for &c in cards {
            self.go(Action::Select { card: c });
        }
        self.go(Action::DoneSelecting);
    }

    fn can_select(&self, c: CardId) -> bool {
        matches!(&self.s.decision, Decision::Select { cands, .. } if cands.contains(&c))
    }

    fn legal(&self, a: &Action) -> bool {
        self.s.legal_actions().contains(a)
    }

    fn area(&self, c: CardId) -> Area {
        self.s.cards[c as usize].area
    }

    fn hand(&self, p: u8) -> usize {
        self.s.players[p as usize].hand.len()
    }

    /// 残っている「選ぶ場面」を一番単純な選び方で進める（tests/cases_run.rs と同じ）。
    fn settle(&mut self) {
        for _ in 0..200 {
            let pick = match &self.s.decision {
                Decision::None | Decision::GameOver | Decision::Halt => return,
                Decision::Move { player, .. } | Decision::Main { player } | Decision::Attack { player }
                    if *player == self.s.active =>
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
                Decision::TriggerCheck { .. } => {
                    let c = *self.s.players[self.s.decision.player().unwrap() as usize].revealed.first().expect("トリガー");
                    Action::SkipTrigger { card: c }
                }
                _ => self.s.legal_actions()[0].clone(),
            };
            self.go(pick);
        }
        panic!("自動で進める処理が終わりません");
    }
}

// ---------- A16 フィールド ----------

#[test]
fn a16_field_enters_energy_line_rested_and_gives_energy() {
    let mut t = T::new();
    let kin = t.add(KINSHO, 0, Area::Hand);
    t.add_n(BEA073, 0, Area::Energy, 3);
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Play { card: kin, line: Line::Front }), "フィールドはフロントLに出せない（Q1059）");
    t.go(Action::Play { card: kin, line: Line::Energy });
    t.go(Action::No); // 【登場時】手札を場外に置いてアクティブにするか
    assert_eq!(t.area(kin), Area::Energy);
    assert!(t.s.cards[kin as usize].rested);
    assert_eq!(t.s.energy(0, Color::Purple), 5, "紫1×3＋禁書庫の紫2");
}

#[test]
fn a16_field_is_not_a_character() {
    let mut t = T::new();
    let kin = t.add(KINSHO, 0, Area::Energy);
    let bea = t.add(BEA073, 0, Area::Energy);
    t.start(Phase::Move);
    assert!(!t.legal(&Action::ToggleMove { card: kin }), "フィールドは移動しない");
    assert!(t.legal(&Action::ToggleMove { card: bea }));
    // トリガー【アクティブ】の「自分の場のキャラを1枚選び」でも選べない。
    let mut t = T::new();
    let kin = t.add(KINSHO, 0, Area::Energy);
    t.s.cards[kin as usize].rested = true;
    let bea = t.add(BEA073, 0, Area::Front);
    t.s.active = 1;
    let attacker = t.add(KAM042, 1, Area::Front);
    let life = t.add(REN045, 0, Area::Life); // トリガー【アクティブ】
    t.start(Phase::Attack);
    t.go(Action::Attack { card: attacker });
    t.go(Action::NoBlock);
    t.go(Action::PickLife { card: life });
    t.go(Action::UseTrigger { card: life, mode: TrigMode::Normal });
    assert!(t.can_select(bea));
    assert!(!t.can_select(kin));
}

// ---------- A17 裏向きのカード（グレンラガン） ----------

#[test]
fn a17_gurren_lagann_flips_gurren_and_raids_kamina() {
    let mut t = T::new();
    let (guren, kamina) = t.raided(GUREN, KAM045, 0, Area::Front);
    t.add(SIM051, 0, Area::Energy);
    t.add_n(KAM042, 0, Area::Energy, 3);
    let gl = t.add(GL, 0, Area::Hand);
    t.start(Phase::Main);
    let hand = t.hand(0);
    assert!(t.legal(&Action::Raid { card: gl, onto: guren }), "レイド状態のグレンにも重ねられる（Q2396）");
    t.go(Action::Raid { card: gl, onto: guren });
    t.settle();
    assert_eq!(t.area(gl), Area::Front);
    assert_eq!(t.area(guren), Area::Under);
    assert!(t.s.cards[guren as usize].face_down, "グレンは裏向きでレイド元の下へ");
    assert!(t.s.cards[gl as usize].under.contains(&kamina));
    assert!(t.s.is_raided(gl) && t.s.has_face_down(gl));
    assert_eq!(t.s.bp(gl), 5000, "裏向きのカードがあるので BP+1000");
    // 1カミナの「レイドされた時」が発動し、レイドしたキャラの下に裏向きのカードがあるので1枚引く（Q2286）。
    assert_eq!(t.hand(0), hand - 1 + 1);
}

#[test]
fn a17_gurren_lagann_needs_both_simon_and_kamina() {
    let mut t = T::new();
    let simon = t.add(SIM051, 0, Area::Front);
    t.add_n(SIM051, 0, Area::Energy, 4);
    let gl = t.add(GL, 0, Area::Hand);
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Raid { card: gl, onto: simon }), "場にもレイド元にも〈カミナ〉がない");
    let mut t = T::new();
    let (_lagann, simon) = t.raided(LAGANN, SIM051, 0, Area::Front);
    let kamina = t.add(KAM042, 0, Area::Front);
    t.add_n(SIM051, 0, Area::Energy, 4);
    let gl = t.add(GL, 0, Area::Hand);
    t.start(Phase::Main);
    assert!(t.legal(&Action::Raid { card: gl, onto: kamina }));
    assert!(!t.legal(&Action::Raid { card: gl, onto: simon }), "レイド元のシモンには直接重ねない");
}

#[test]
fn a17_gurren_lagann_can_stay_by_trashing_a_face_down_card() {
    let mut t = T::new();
    t.s.active = 0;
    let giga = t.add(GIGA, 0, Area::Hand);
    t.add(SIM051, 0, Area::Energy);
    t.add_n(KAM042, 0, Area::Energy, 3);
    let gl = t.add(GL, 1, Area::Front);
    let base = t.add(KAM042, 1, Area::Stack);
    t.s.put_under(gl, base, false);
    let fd = t.add(GUREN, 1, Area::Stack);
    t.s.put_under(gl, fd, true);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: giga });
    t.pick(&[gl]);
    assert_eq!(t.s.decision.player(), Some(1), "場を離れる代わりの処理は持ち主が選ぶ");
    t.go(Action::Yes);
    assert_eq!(t.area(gl), Area::Front);
    assert_eq!(t.area(fd), Area::Trash);
    assert!(!t.s.has_face_down(gl));
}

#[test]
fn bp_zero_ko_beats_the_gurren_lagann_replacement() {
    // 5レイド一護でBPを0にすると、グレンラガンは「代わりに裏向きのカードを場外へ」を使えずに退場する（Q94。代わりの処理はBP500以上のときだけ）。
    let mut t = T::new();
    t.add_n(ICH082, 0, Area::Energy, 3); // 紫6
    let base = t.add(ICH082, 0, Area::Front);
    let ich = t.add(ICH041, 0, Area::Hand);
    t.add_n(KAM042, 0, Area::Deck, 3);
    let trash = t.add_n(KAM042, 0, Area::Trash, 8);
    let gl = t.add(GL, 1, Area::Front);
    let b = t.add(KAM042, 1, Area::Stack);
    t.s.put_under(gl, b, false);
    let fd = t.add(GUREN, 1, Area::Stack);
    t.s.put_under(gl, fd, true);
    assert_eq!(t.s.bp(gl), 5000);
    t.start(Phase::Main);
    t.go(Action::Raid { card: ich, onto: base });
    // 山札の上2枚を場外へ置いたあと、場外の10枚をリムーブエリアへ。
    let all: Vec<CardId> = t.s.players[0].trash.to_vec();
    assert_eq!(all.len(), 10);
    assert!(trash.iter().all(|c| all.contains(c)));
    t.pick(&all);
    t.pick(&[gl]);
    t.settle();
    assert_eq!(t.area(gl), Area::Trash, "BP0なので退場する");
    assert_eq!(t.area(fd), Area::Trash, "下の裏向きのカードも一緒に場外へ");
}

#[test]
fn a17_opponent_face_down_cards_show_only_their_count() {
    let mut t = T::new();
    let gl = t.add(GL, 1, Area::Front);
    let base = t.add(KAM042, 1, Area::Stack);
    t.s.put_under(gl, base, false);
    let fd = t.add(GUREN, 1, Area::Stack);
    t.s.put_under(gl, fd, true);
    t.start(Phase::Main);
    let o = ua_engine::obs::observe(&t.s, 0);
    let hidden: Vec<_> = o.tokens.iter().filter(|r| r[2] == ua_engine::obs::zone::FACE_DOWN).collect();
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0][0], -1.0, "相手の裏向きのカードは種類が見えない");
    let mine = ua_engine::obs::observe(&t.s, 1);
    let own: Vec<_> = mine.tokens.iter().filter(|r| r[2] == ua_engine::obs::zone::FACE_DOWN).collect();
    assert!(own[0][0] >= 0.0, "自分の裏向きのカードは見える（Q2262）");
}

// ---------- A18 場外からリムーブエリアへ ----------

#[test]
fn a18_renji_needs_four_cards_to_remove() {
    for (trash, expected) in [(3, 2000), (4, -1000)] {
        let mut t = T::new();
        t.add(REN045, 0, Area::Front);
        t.add_n(BEA073, 0, Area::Energy, 4);
        t.add_n(FILLER, 0, Area::Trash, trash);
        let target = t.add(KAM042, 1, Area::Front);
        let raider = t.add(REN047, 0, Area::Hand);
        t.start(Phase::Main);
        let onto = t.s.players[0].front[0];
        t.go(Action::Raid { card: raider, onto });
        t.go(Action::Yes);
        let all = t.s.players[0].trash.clone();
        t.pick(&all[..trash.min(4)]);
        if trash >= 4 {
            t.pick(&[target]);
        }
        if expected > 0 {
            assert_eq!(t.s.bp(target), expected, "場外 {trash} 枚");
        } else {
            assert_eq!(t.area(target), Area::Trash, "場外 {trash} 枚: BPが0以下になって退場する（Q94）");
        }
    }
}

// ---------- A19 〈羽川 翼〉としても扱う ----------

#[test]
fn a19_black_hanekawa_counts_as_hanekawa() {
    let mut t = T::new();
    t.raided(BH060, HANE055, 0, Area::Front);
    t.add(HANE054, 0, Area::Front);
    t.add_n(BEA073, 0, Area::Energy, 4);
    let ev = t.add(KUIKOROSU, 0, Area::Hand);
    let big = t.add(GL, 1, Area::Front); // BP4000
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    assert!(t.can_select(big), "〈羽川 翼〉2枚でBP5000以下まで選べる");
}

// ---------- A20 パックはイベントカードとしても扱う ----------

#[test]
fn a20_playing_puck_counts_as_using_an_event() {
    let mut t = T::new();
    t.add_n(EMI022, 0, Area::Energy, 3);
    let puck = t.add(PUCK0, 0, Area::Hand);
    let emi = t.add(EMI026, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: puck, line: Line::Energy });
    let hand = t.hand(0);
    t.go(Action::Play { card: emi, line: Line::Front });
    t.settle();
    assert_eq!(t.hand(0), hand - 1 + 1, "3エミリアの【登場時】で1枚引く");
}

// ---------- A21 【ダメージ（2）】 ----------

#[test]
fn a21_damage_two_on_direct_attack() {
    let mut t = T::new();
    let renji = t.add(REN047, 0, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Activate { card: renji, ability: 0 });
    assert_eq!(t.s.players[0].ap_active, 2);
    assert!(t.s.players[0].paid_ap_colors.contains(&Color::Purple), "紫のカードの効果でAPを払った");
    t.go(Action::EndMain);
    t.go(Action::Attack { card: renji });
    t.go(Action::NoBlock);
    let lives = t.s.players[1].life.clone();
    t.go(Action::PickLife { card: lives[0] });
    t.go(Action::PickLife { card: lives[1] });
    assert_eq!(t.s.players[1].life.len(), 3);
}

// ---------- A22 【狙い撃ち】（ご神体） ----------

#[test]
fn a22_snipe_from_goshintai() {
    let mut t = T::new();
    let gos = t.add(GOSHINTAI, 0, Area::Energy);
    t.add_n(EMI022, 0, Area::Energy, 2);
    let nadeko = t.add(NAD005, 0, Area::Front);
    let kaiju = t.add(KAIJU, 0, Area::Hand);
    let target = t.add(KAM042, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: kaiju });
    t.pick(&[gos]);
    assert!(t.s.players[0].ko_names.contains(&"ご神体"));
    t.go(Action::ChooseOption { index: 1 }); // 【狙い撃ち】を与える
    t.pick(&[nadeko]);
    t.go(Action::EndMain);
    assert!(t.legal(&Action::Snipe { card: nadeko, target }));
    t.go(Action::Snipe { card: nadeko, target });
    t.settle();
    assert_eq!(t.area(target), Area::Trash, "指定したキャラとバトルして退場させる");
    assert_eq!(t.s.players[1].life.len(), 5, "ブロックもダメージもない");
}

// ---------- A23 バトルに勝利した時 ----------

#[test]
fn a23_black_hanekawa_battle_win_makes_opponent_discard() {
    for (hitagi, expected) in [(true, 1), (false, 2)] {
        let mut t = T::new();
        let (bh, _) = t.raided(BH061, HANE055, 0, Area::Front);
        if hitagi {
            t.add(HITAGI3, 0, Area::Energy);
        }
        let blocker = t.add(KAM042, 1, Area::Front);
        t.add_n(FILLER, 1, Area::Hand, 2);
        t.start(Phase::Attack);
        t.go(Action::Attack { card: bh });
        t.go(Action::Block { card: blocker });
        t.settle();
        assert_eq!(t.hand(1), expected, "エナジーLにひたぎ: {hitagi}");
    }
}

// ---------- A24・A25 アタック終了時に一番上のカードを移す ----------

#[test]
fn a25_black_hanekawa_moves_its_top_card() {
    let mut t = T::new();
    let (bh, base) = t.raided(BH023, HANE055, 0, Area::Front);
    let other = t.add(HANE054, 0, Area::Front);
    t.add(FILLER, 0, Area::Hand);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: bh });
    t.go(Action::NoBlock);
    let life = t.s.players[1].life[0];
    t.go(Action::PickLife { card: life });
    t.go(Action::SkipTrigger { card: life });
    // アタック終了時（トリガーチェックの後。A24）
    t.go(Action::Yes);
    let hand = t.s.players[0].hand.clone();
    t.pick(&hand);
    assert!(t.can_select(other));
    t.pick(&[other]);
    t.settle();
    assert_eq!(t.area(base), Area::Front, "元の場所には下のカードが残る");
    assert!(t.s.cards[base as usize].rested, "アタックしたレストの状態を引き継ぐ");
    assert_eq!(t.area(bh), Area::Front);
    assert!(t.s.cards[bh as usize].under.contains(&other));
    assert!(!t.s.cards[bh as usize].rested, "レイドしたのでアクティブ");
    assert_eq!(t.s.resolved_count(0, "on_play"), 1, "移ったカードの【登場時】が発動する（問い2の案）");
}

#[test]
fn a25_kaiki_trashes_only_the_top_card() {
    let mut t = T::new();
    let (top, base) = t.raided(NAD015, NAD012, 0, Area::Front);
    t.s.cards[top as usize].rested = true;
    t.add_n(EMI022, 0, Area::Energy, 4);
    let kaiki = t.add(KAIKI, 0, Area::Hand);
    t.start(Phase::Main);
    let hand = t.hand(0);
    t.go(Action::Play { card: kaiki, line: Line::Front });
    t.go(Action::Yes);
    t.pick(&[top]);
    assert_eq!(t.area(top), Area::Trash);
    assert_eq!(t.area(base), Area::Front);
    assert!(t.s.cards[base as usize].rested);
    assert_eq!(t.hand(0), hand - 1 + 1, "1枚引く");
    // 相手のフロントLにキャラがいないので、レストにする対象は選ばずに進む
    assert!(t.can_select(base), "残ったレイド元の【登場時】を発動できる（Q2466）");
    t.pick(&[base]);
    t.settle();
    assert_eq!(t.s.resolved_count(0, "on_play"), 2, "貝木と0撫子の【登場時】");
}

// ---------- A26 次に手札から使うカードの消費AP ----------

#[test]
fn a26_next_event_ap_down_survives_other_cards() {
    let mut t = T::new();
    let base = t.add(EMI023, 0, Area::Front);
    t.add_n(EMI022, 0, Area::Energy, 4);
    t.add(PUCK0, 0, Area::Energy);
    let raider = t.add(EMI027, 0, Area::Hand);
    let chara = t.add(EMI022, 0, Area::Hand);
    let emt = t.add(EMT, 0, Area::Hand);
    let emt2 = t.add(EMT, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Raid { card: raider, onto: base });
    t.settle();
    t.go(Action::Play { card: chara, line: Line::Front });
    t.settle();
    assert_eq!(t.s.ap_cost(emt), 0, "キャラを先に使っても軽減は残る（Q1626）");
    t.go(Action::UseEvent { card: emt });
    t.settle();
    assert_eq!(t.s.ap_cost(emt2), 1, "1枚使ったら終わる");
}

// ---------- A27 名前ごとに1ターン1回、エナジーLからのアタック ----------

#[test]
fn a27_yoko_once_per_name_and_attack_from_energy() {
    let mut t = T::new();
    let y1 = t.add(YOKO068, 0, Area::Energy);
    let y2 = t.add(YOKO068, 0, Area::Energy);
    t.add_n(FILLER, 0, Area::Hand, 2);
    let front = t.add_n(KAM042, 0, Area::Front, 4);
    t.start(Phase::Main);
    t.go(Action::Activate { card: y1, ability: 0 });
    let c = t.s.players[0].hand[0];
    t.pick(&[c]);
    assert!(!t.legal(&Action::Activate { card: y2, ability: 0 }), "〈ヨーコ〉のこの効果は1ターンに1回（Q2297）");
    t.go(Action::EndMain);
    assert!(t.legal(&Action::Attack { card: y1 }));
    assert!(!t.legal(&Action::Attack { card: y2 }));
    for &f in &front {
        t.go(Action::Attack { card: f });
        t.settle();
    }
    assert!(!t.legal(&Action::Attack { card: y1 }), "合計4回までしかアタックできない");
}

// ---------- A28 2つまで選ぶ ----------

#[test]
fn a28_kamina_chooses_two_options() {
    let mut t = T::new();
    let kamina = t.add(KAM046, 0, Area::Front);
    t.s.cards[kamina as usize].rested = true;
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Activate { card: kamina, ability: 0 }), "レイドしていないターンは使えない");
    t.s.players[0].raids = 1;
    t.go(Action::Activate { card: kamina, ability: 0 });
    t.go(Action::ChooseOption { index: 2 }); // 両方
    t.pick(&[kamina]);
    assert!(!t.s.cards[kamina as usize].rested);
    assert_eq!(t.s.bp(kamina), 5000);
}

// ---------- A29 場にカードがないときの必要エナジー ----------

#[test]
fn a29_rukia_needs_no_energy_on_an_empty_field() {
    let mut t = T::new();
    let rukia = t.add(RUK083, 0, Area::Hand);
    t.start(Phase::Main);
    assert!(t.legal(&Action::Play { card: rukia, line: Line::Front }));
    let mut t = T::new();
    let rukia = t.add(RUK083, 0, Area::Hand);
    t.add(EMI022, 0, Area::Energy);
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Play { card: rukia, line: Line::Front }), "場にカードがあると紫2が要る");
}

// ---------- A30 必要エナジーの数を指定する ----------

#[test]
fn a30_hanekawa_declares_and_hitagi_draws_only() {
    let mut t = T::new();
    let h = t.add(HANE059, 0, Area::Front);
    let h2 = t.add(HANE059, 0, Area::Front);
    t.add_n(BEA073, 0, Area::Energy, 3);
    let top = t.add(HANE021, 0, Area::Deck); // 必要エナジー3
    let hitagi = t.add(HITAGI3, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Activate { card: h, ability: 0 });
    t.go(Action::ChooseOption { index: 3 });
    assert_eq!(t.area(top), Area::Hand, "数が同じなら手札に加える");
    assert!(!t.legal(&Action::Activate { card: h2, ability: 0 }), "〈羽川 翼〉のこの効果は1ターンに1回（Q1628）");
    let hand = t.hand(0);
    t.go(Action::Play { card: hitagi, line: Line::Front });
    t.settle();
    assert_eq!(t.hand(0), hand - 1 + 1, "羽川の効果で手札に加えたので、引くだけ");
    // 数が違えば山札の上に戻す
    let mut t = T::new();
    let h = t.add(HANE059, 0, Area::Front);
    let top = t.add(HANE021, 0, Area::Deck);
    t.start(Phase::Main);
    t.go(Action::Activate { card: h, ability: 0 });
    t.go(Action::ChooseOption { index: 2 });
    assert_eq!(t.s.players[0].deck.last(), Some(&top));
}

// ---------- A31 〈ナツキ・スバル〉を選ぶには手札を1枚場外に置く ----------

#[test]
fn a31_subaru_costs_the_opponent_a_card() {
    for opp_hand in [0usize, 1] {
        let mut t = T::new();
        let subaru = t.add(SUB069, 0, Area::Front);
        let attacker = t.add(KAM042, 0, Area::Front);
        t.s.players[0].effects.push(PlayerEffect::ProtectName { name: "ナツキ・スバル".into() });
        let special = t.add(GIGA, 1, Area::Life); // トリガー【スペシャル】
        t.add_n(FILLER, 1, Area::Hand, opp_hand);
        t.start(Phase::Attack);
        t.go(Action::Attack { card: attacker });
        t.go(Action::NoBlock);
        t.go(Action::PickLife { card: special });
        t.go(Action::UseTrigger { card: special, mode: TrigMode::Normal });
        assert_eq!(t.can_select(subaru), opp_hand > 0, "相手の手札 {opp_hand} 枚");
        if opp_hand > 0 {
            t.pick(&[subaru]);
            assert_eq!(t.s.decision.player(), Some(1));
            let h = t.s.players[1].hand.clone();
            t.pick(&h);
            assert_eq!(t.area(subaru), Area::Trash);
            assert_eq!(t.hand(1), 0, "手札を1枚場外に置いた");
        }
    }
}

// ---------- カードごとの確認 ----------

#[test]
fn subaru_reenters_with_a_face_down_card() {
    let mut t = T::new();
    t.s.active = 1;
    t.s.first = 0;
    let ev = t.add(ELMINYA, 1, Area::Hand);
    t.add_n(BEA073, 1, Area::Energy, 3);
    let subaru = t.add(SUB101, 0, Area::Front);
    t.add(EMI023, 0, Area::Front);
    let card = t.add(FILLER, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[subaru]);
    t.go(Action::Yes);
    t.pick(&[card]);
    assert_eq!(t.area(subaru), Area::Front);
    assert!(t.s.cards[subaru as usize].rested);
    assert!(t.s.has_face_down(subaru));
    assert!(t.s.cards[card as usize].face_down);
}

#[test]
fn beatrice_raid_trigger_moves_and_locks() {
    let mut t = T::new();
    t.s.active = 1;
    t.s.first = 0;
    let attacker = t.add(KAM042, 1, Area::Front);
    t.add(BEA073, 0, Area::Front);
    t.add_n(BEA073, 0, Area::Energy, 3);
    let bea = t.add(BEA077, 0, Area::Life);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: attacker });
    t.go(Action::NoBlock);
    t.go(Action::PickLife { card: bea });
    t.go(Action::UseTrigger { card: bea, mode: TrigMode::Raid });
    let onto = t.s.players[0].front[0];
    t.pick(&[onto]);
    t.pick(&[attacker]);
    assert_eq!(t.area(attacker), Area::Energy);
    assert_eq!(t.s.cards[attacker as usize].move_lock, Some(0), "自分の効果で登場したので移動できない");
}

#[test]
fn renji_raid_cost_after_paying_ap_by_purple_effect() {
    let mut t = T::new();
    t.add(REN045, 0, Area::Front);
    t.add_n(BEA073, 0, Area::Energy, 4);
    let r = t.add(REN050, 0, Area::Hand);
    let other = t.add(REN052, 0, Area::Hand);
    t.start(Phase::Main);
    assert_eq!(t.s.ap_cost_for(r, true), 1);
    t.s.players[0].paid_ap_colors.push(Color::Purple);
    assert_eq!(t.s.ap_cost_for(r, true), 0, "手札からレイドするときだけ消費AP-1");
    assert_eq!(t.s.ap_cost(r), 1, "ふつうに出すときは軽減しない");
    t.s.players[0].used.push(Used { card: other, via_raid: false, ap_paid: 0 });
    assert_eq!(t.s.ap_cost_for(r, true), 1, "ほかの恋次をAP0で使っていると無効");
}

#[test]
fn rukia_pays_ap_then_plays_renji_from_hand() {
    let mut t = T::new();
    t.add(REN045, 0, Area::Front);
    t.add_n(BEA073, 0, Area::Energy, 3);
    let rukia = t.add(RUK054, 0, Area::Hand);
    let renji = t.add(REN052, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: rukia, line: Line::Energy });
    t.go(Action::Yes);
    assert_eq!(t.s.players[0].ap_active, 1);
    assert!(t.s.players[0].paid_ap_colors.contains(&Color::Purple));
    t.pick(&[renji]);
    t.go(Action::ChooseOption { index: 0 });
    assert_eq!(t.area(renji), Area::Front);
    assert!(t.s.cards[renji as usize].rested);
    assert_eq!(t.s.players[0].used.len(), 1, "効果で出したカードは「手札から使用」に入らない（Q2399）");
}

#[test]
fn renji_049_gets_bp_after_paying_ap() {
    let mut t = T::new();
    let renji = t.add(REN049, 0, Area::Front);
    t.add(RUK083, 0, Area::Energy);
    t.start(Phase::Main);
    assert_eq!(t.s.bp(renji), 2000);
    t.go(Action::Activate { card: renji, ability: 0 });
    t.go(Action::ChooseOption { index: 0 });
    assert_eq!(t.s.bp(renji), 4000);
}

#[test]
fn simon_mills_then_takes_one_back() {
    let mut t = T::new();
    t.add(KAM042, 0, Area::Energy);
    let a = t.add(GIGA, 0, Area::Deck);
    let b = t.add(KAM046, 0, Area::Deck);
    let disc = t.add(FILLER, 0, Area::Hand);
    let simon = t.add(SIM055, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: simon, line: Line::Front });
    t.go(Action::ChooseOption { index: 2 });
    assert_eq!((t.area(a), t.area(b)), (Area::Trash, Area::Trash));
    t.go(Action::Yes);
    t.pick(&[disc]);
    assert!(!t.can_select(disc), "山札から場外に置いたカードからだけ選ぶ");
    t.pick(&[a]);
    assert_eq!(t.area(a), Area::Hand);
}

#[test]
fn ichigo_draws_if_a_req3_card_went_to_trash() {
    for keep_top in [false, true] {
        let mut t = T::new();
        t.add_n(BEA073, 0, Area::Energy, 3);
        t.add(FILLER, 0, Area::Deck);
        let big = t.add(GIGA, 0, Area::Deck); // 必要エナジー4
        let ichigo = t.add(ICH082, 0, Area::Hand);
        t.start(Phase::Main);
        let hand = t.hand(0);
        t.go(Action::Play { card: ichigo, line: Line::Front });
        if keep_top {
            t.pick(&[big]);
        } else {
            t.pick(&[]);
        }
        t.settle();
        assert_eq!(t.hand(0), hand - 1 + if keep_top { 0 } else { 1 });
    }
}

#[test]
fn puck_activates_and_brings_emilia_back() {
    let mut t = T::new();
    let puck = t.add(PUCK0, 0, Area::Energy);
    let emi = t.add(EMI022, 0, Area::Trash);
    t.start(Phase::Main);
    t.go(Action::Activate { card: puck, ability: 0 });
    t.pick(&[emi]);
    assert_eq!(t.area(puck), Area::Trash);
    assert_eq!(t.area(emi), Area::Energy);
    assert!(t.s.cards[emi as usize].rested);
}

#[test]
fn goshujin_blocks_ap_activation_and_returns_from_trash() {
    let mut t = T::new();
    t.add(HANE055, 0, Area::Front);
    let g = t.add(GOSHUJIN, 0, Area::Trash);
    let bh = t.add(BH060, 0, Area::Trash);
    t.start(Phase::Main);
    t.go(Action::Activate { card: g, ability: 0 });
    t.pick(&[bh]);
    assert_eq!(t.area(bh), Area::Removed);
    assert_eq!(t.area(g), Area::Hand);
    // 使うと、このターンAPカードは効果でアクティブにならない。
    t.add_n(BEA073, 0, Area::Energy, 4);
    t.go(Action::UseEvent { card: g });
    t.settle();
    t.s.players[0].ap_active = 0;
    let bankai = t.add("EX15BT/BLC-4-059", 0, Area::Hand);
    t.s.players[0].ap_active = 1;
    t.go(Action::UseEvent { card: bankai });
    t.settle();
    assert_eq!(t.s.players[0].ap_active, 0);
}

#[test]
fn goshujin_cannot_be_activated_without_black_hanekawa_in_trash() {
    // 場外に〈ブラック羽川〉が無いときは起動できない（何も起きない起動を繰り返して試合が終わらなかった）。
    let mut t = T::new();
    t.add(HANE055, 0, Area::Front);
    let g = t.add(GOSHUJIN, 0, Area::Trash);
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Activate { card: g, ability: 0 }));
    t.add(BH060, 0, Area::Trash);
    assert!(t.legal(&Action::Activate { card: g, ability: 0 }));
}

#[test]
fn nadeko_leaving_brings_a_small_nadeko_back() {
    let mut t = T::new();
    let (nad, _) = t.raided(NAD005, NAD012, 0, Area::Front);
    let small = t.add(NAD014, 0, Area::Trash);
    let special = t.add(GIGA, 1, Area::Life);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: nad });
    t.go(Action::NoBlock);
    t.go(Action::PickLife { card: special });
    t.go(Action::UseTrigger { card: special, mode: TrigMode::Normal });
    t.pick(&[nad]);
    t.pick(&[small]);
    t.go(Action::ChooseOption { index: 0 });
    assert_eq!(t.area(small), Area::Front);
    assert!(t.s.cards[small as usize].rested);
}

#[test]
fn goshintai_lowers_nadeko_req_and_kaiju_lowers_ap() {
    let mut t = T::new();
    let gos = t.add(GOSHINTAI, 0, Area::Energy);
    t.add_n(EMI022, 0, Area::Energy, 5);
    let kaiju = t.add(KAIJU, 0, Area::Hand);
    let nad = t.add(NAD005, 0, Area::Hand);
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Play { card: nad, line: Line::Front }));
    t.go(Action::UseEvent { card: kaiju });
    t.pick(&[gos]);
    t.go(Action::ChooseOption { index: 0 });
    t.settle();
    assert_eq!(t.s.req_now(nad), 5);
    assert_eq!(t.s.ap_cost(nad), 0);
    assert!(t.legal(&Action::Play { card: nad, line: Line::Front }), "エナジー5で出せる（ご神体は退場した）");
}

#[test]
fn nadeko_raid_unblockable_after_jakirinawa() {
    let mut t = T::new();
    let (nad, _) = t.raided(NAD015, NAD012, 0, Area::Front);
    let small = t.add(KAM042, 1, Area::Front); // BP2000
    let big = t.add(GL, 1, Area::Front); // BP4000
    t.start(Phase::Main);
    assert!(t.s.can_block(nad, small));
    t.s.players[0].ko_names.push("蛇切縄");
    assert!(!t.s.can_block(nad, small));
    assert!(t.s.can_block(nad, big));
}

#[test]
fn every_new_deck_plays_npc_games() {
    use ua_engine::agent::{Agent, RuleAgent};
    let names = ["purple_renji_rukia", "red_gurren_lagann", "yellow_emilia", "purple_beatrice_subaru", "purple_hanekawa", "yellow_nadeko"];
    for (i, a) in names.iter().enumerate() {
        let b = names[(i + 1) % names.len()];
        let decks = [ua_engine::db::deck(a), ua_engine::db::deck(b)];
        for seed in 0..4u64 {
            let mut s = State::new_game([&decks[0], &decks[1]], (seed % 2) as u8, Config::default(), seed);
            let mut agents = [RuleAgent, RuleAgent];
            let mut n = 0;
            while !s.is_over() {
                let legal = s.legal_actions();
                let who = s.decision.player().unwrap_or(s.active) as usize;
                let act = agents[who].choose(&s, &legal);
                s.step(&act).unwrap_or_else(|e| panic!("{a} 対 {b} seed {seed}: {e}"));
                s.check_invariants().unwrap_or_else(|e| panic!("{a} 対 {b} seed {seed}: {e}"));
                n += 1;
                assert!(n < 100_000);
            }
        }
    }
}

// ---------- デッキごとのエナジーの目標 ----------

#[test]
fn games_know_their_decks_and_energy_plans() {
    let nad = ua_engine::db::deck("yellow_nadeko");
    let mut shuffled = nad.clone();
    shuffled.reverse();
    assert_eq!(ua_engine::db::deck_key(&shuffled), Some("yellow_nadeko"), "並び順が違っても同じデッキ");
    let s = State::new_game([&nad, &ua_engine::db::deck("purple_hanekawa")], 0, Config::default(), 1);
    assert_eq!(s.players[0].deck_key, Some("yellow_nadeko"));
    assert_eq!(s.players[1].deck_key, Some("purple_hanekawa"));
    let plan = ua_engine::agent::energy_plan(Some("yellow_nadeko"));
    assert_eq!((plan.early, plan.last), (4, 6), "撫子は序盤4、最終6");
    let other = ua_engine::agent::energy_plan(Some("purple_hanekawa"));
    assert_eq!((other.early, other.last), (4, 4));
}

// ---------- NPC: 8レイド撫子とご神体 ----------

#[test]
fn npc_sacrifices_goshintai_to_snipe_with_nadeko8() {
    // 8レイド撫子の【起動メイン】でご神体を退場させて【インパクト（1）】を得て、ご神体の退場時で【狙い撃ち】を選び、
    // 相手のキャラを指定してアタックする。
    use ua_engine::agent::{Agent, RuleAgent};
    let mut t = T::new();
    let gos = t.add(GOSHINTAI, 0, Area::Energy);
    t.add_n(NAD012, 0, Area::Energy, 3);
    t.add_n(FILLER, 0, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Life, 4);
    let (nad, _) = t.raided(NAD005, NAD012, 0, Area::Front);
    let target = t.add(KAM046, 1, Area::Front);
    t.start(Phase::Main);
    let life = t.s.players[1].life.len();
    let mut npc = RuleAgent;
    let mut log = Vec::new();
    for _ in 0..100 {
        if t.s.is_over() || t.s.active != 0 || matches!(t.s.decision, Decision::Halt) {
            break;
        }
        let legal = t.s.legal_actions();
        let a = npc.choose(&t.s, &legal);
        log.push(format!("{a:?}"));
        t.s.step(&a).unwrap();
    }
    assert_eq!(t.area(gos), Area::Trash, "ご神体を退場させる: {log:?}");
    assert!(log.iter().any(|a| a.starts_with(&format!("Snipe {{ card: {nad}, target: {target}"))), "【狙い撃ち】でアタックする: {log:?}");
    assert_eq!(t.area(target), Area::Trash, "指定したキャラを退場させる");
    assert_eq!(t.s.players[1].life.len(), life - 1, "【インパクト（1）】で1点");
}

// ---------- 山札の下に置いたカードを覚える ----------

#[test]
fn cards_put_under_the_deck_are_known_to_their_owner() {
    // 0撫子の【登場時】で山札の上7枚を見て、残りを山札の下へ置く。持ち主はその位置を知っている。
    let mut t = T::new();
    let under = t.add_n(FILLER, 0, Area::Deck, 3);
    let top7 = t.add_n(KAM042, 0, Area::Deck, 7);
    let nad = t.add(NAD012, 0, Area::Hand);
    assert!(t.s.players[0].deck.iter().all(|&c| !t.s.cards[c as usize].known_in_deck), "最初はどれも知らない");
    t.start(Phase::Main);
    t.go(Action::Play { card: nad, line: Line::Front });
    t.settle();
    let deck = &t.s.players[0].deck;
    assert!(deck[..7].iter().all(|c| top7.contains(c)), "見た7枚は山札の下");
    assert!(top7.iter().all(|&c| t.s.cards[c as usize].known_in_deck), "山札の下に置いた7枚は知っている");
    assert!(under.iter().all(|&c| !t.s.cards[c as usize].known_in_deck), "見ていないカードは知らない");
}

/// 観測で、山札の中の `zone::DECK` の行を（種類, 上から何枚目か）で並べる。
fn known_deck_rows(s: &State, p: u8, owner: f32) -> Vec<(i64, i64)> {
    let o = ua_engine::obs::observe(s, p);
    o.tokens
        .iter()
        .filter(|r| r[2] == ua_engine::obs::zone::DECK && r[1] == owner)
        .map(|r| (r[0] as i64, r[3] as i64))
        .collect()
}

#[test]
fn observation_shows_cards_put_under_the_deck_only_to_their_owner() {
    // 0撫子の【登場時】で見た7枚を山札の下へ置く。持ち主の観測には位置つきで入り、相手の観測には入らない。
    let mut t = T::new();
    t.add_n(FILLER, 0, Area::Deck, 3);
    t.add_n(KAM042, 0, Area::Deck, 7);
    let nad = t.add(NAD012, 0, Area::Hand);
    t.start(Phase::Main);
    assert!(known_deck_rows(&t.s, 0, 0.0).is_empty(), "最初はどれも入らない");
    t.go(Action::Play { card: nad, line: Line::Front });
    t.settle();
    let mut pos: Vec<i64> = known_deck_rows(&t.s, 0, 0.0).into_iter().map(|(_, p)| p).collect();
    pos.sort();
    let n = t.s.players[0].deck.len() as i64;
    assert_eq!(pos, (n - 7..n).collect::<Vec<_>>(), "山札の下の7枚が、山札の一番下の7枚として入る");
    assert!(known_deck_rows(&t.s, 1, 1.0).is_empty(), "相手は見ていないので、相手の観測には入らない");
}

#[test]
fn observation_shows_a_hand_card_put_on_the_deck_only_to_its_owner() {
    // 2ベアトリス（REZ-1-076）の【起動メイン】で、手札を1枚山札の上に置く。手札は相手に見えないので、相手の観測には入らない。
    let mut t = T::new();
    t.add_n(FILLER, 0, Area::Deck, 5);
    let bea = t.add(BEA076, 0, Area::Front);
    let card = t.add(FILLER, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Activate { card: bea, ability: 0 });
    t.go(Action::Select { card });
    t.settle();
    assert_eq!(t.area(card), Area::Deck);
    assert!(!t.s.cards[card as usize].public_in_deck);
    let mine = known_deck_rows(&t.s, 0, 0.0);
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].1, 0, "山札の一番上");
    assert!(known_deck_rows(&t.s, 1, 1.0).is_empty(), "相手の観測には入らない");
}

#[test]
fn observation_shows_a_field_card_put_on_the_deck_to_both_players() {
    // 0ひたぎの【起動メイン】で、場の自分を山札の上に置く。場から置いたので、両者の観測に入る。
    let mut t = T::new();
    t.add_n(FILLER, 0, Area::Deck, 5);
    let hitagi = t.add(HITAGI0, 0, Area::Energy);
    t.start(Phase::Main);
    t.go(Action::Activate { card: hitagi, ability: 0 });
    t.settle();
    assert_eq!(t.area(hitagi), Area::Deck);
    let mine = known_deck_rows(&t.s, 0, 0.0);
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].1, 0, "山札の一番上");
    assert_eq!(known_deck_rows(&t.s, 1, 1.0), mine, "相手の観測にも同じ行が入る");
}

// ---------- 効果を使う順番（ブラック羽川） ----------

/// NPCの手でメインフェイズを最後まで進め、選んだ手を返す。
fn npc_main(t: &mut T) -> Vec<String> {
    use ua_engine::agent::{Agent, RuleAgent};
    let mut npc = RuleAgent;
    let mut log = Vec::new();
    for _ in 0..80 {
        if t.s.is_over() || t.s.active != 0 || !matches!(t.s.decision, Decision::Main { .. } | Decision::Select { .. } | Decision::YesNo { .. } | Decision::Choice { .. }) {
            break;
        }
        let legal = t.s.legal_actions();
        let a = npc.choose(&t.s, &legal);
        log.push(format!("{a:?}"));
        if a == Action::EndMain {
            break;
        }
        t.s.step(&a).unwrap();
    }
    log
}

#[test]
fn npc_activates_black_hanekawa4_before_raiding_black_hanekawa5() {
    // 相手の4000を5レイドブラック羽川だけで退場させるには手札2枚（2000+1500×2）。
    // 先に4レイドブラック羽川（MGS-1-060）の【起動メイン】でBP-1000しておけば、手札1枚で足りる。
    let mut t = T::new();
    t.add_n(HANE021, 0, Area::Energy, 3);
    t.raided(BH060, HANE055, 0, Area::Front);
    t.add(HANE055, 0, Area::Front);
    t.add(BH061, 0, Area::Hand);
    let fillers = t.add_n(FILLER, 0, Area::Hand, 3);
    let target = t.add(KAM046, 1, Area::Front);
    t.start(Phase::Main);
    let log = npc_main(&mut t);
    assert_eq!(t.area(target), Area::Trash, "相手の4000を退場させる: {log:?}");
    let discarded = fillers.iter().filter(|&&c| t.area(c) == Area::Trash).count();
    assert_eq!(discarded, 1, "手札は1枚だけ場外に置く: {log:?}");
}

/// NPCの手で、自分のターンの終わりまで進める。
fn npc_turn(t: &mut T) -> Vec<String> {
    use ua_engine::agent::{Agent, RuleAgent};
    let mut npc = RuleAgent;
    let mut log = Vec::new();
    for _ in 0..200 {
        if t.s.is_over() || t.s.active != 0 || matches!(t.s.decision, Decision::Halt) {
            break;
        }
        let legal = t.s.legal_actions();
        let a = npc.choose(&t.s, &legal);
        log.push(format!("{} {a:?}", t.s.decision.kind()));
        t.s.step(&a).unwrap();
    }
    log
}

#[test]
fn npc_moves_black_hanekawa4_onto_a_weak_hanekawa_after_attacking() {
    // 4レイドブラック羽川（MGS-2-023）のアタックが通ったあと、手札1枚を場外に置いて、まだアタックしていない1羽川の上に移す。
    // 移ったカードはアクティブで、【登場時】のBP-1000をもう一度使い、4000でもう一度アタックできる。
    // 1羽川（2000）のままアタックしても、3エミリア（3000）にブロックされるだけで打点にならない。
    // 移せば、【登場時】で0パック（500）を退場させ、4000でもう一度アタックできる。
    let mut t = T::new();
    let (bh, _) = t.raided(BH023, HANE055, 0, Area::Front);
    let weak = t.add(HANE055, 0, Area::Front);
    let hand = t.add_n(FILLER, 0, Area::Hand, 2);
    t.add(EMI026, 1, Area::Front);
    let puck = t.add(PUCK0, 1, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: bh });
    t.go(Action::NoBlock);
    let l = t.s.players[1].life[0];
    t.go(Action::PickLife { card: l });
    t.go(Action::SkipTrigger { card: l });
    let life = t.s.players[1].life.len();
    let log = npc_turn(&mut t);
    assert_eq!(log.first().map(String::as_str), Some("YesNo Yes"), "アタック終了時の効果を使う: {log:?}");
    assert!(t.s.cards[bh as usize].under.contains(&weak), "1羽川の上に移す: {log:?}");
    assert_eq!(hand.iter().filter(|&&c| t.area(c) == Area::Trash).count(), 1, "手札は1枚だけ場外に置く: {log:?}");
    assert_eq!(t.area(puck), Area::Trash, "【登場時】のBP-1000で0パックを退場させる: {log:?}");
    assert_eq!(t.s.players[1].life.len(), life - 1, "4000でもう一度アタックしてダメージを与える: {log:?}");
}

#[test]
fn npc_does_not_discard_when_black_hanekawa4_has_nowhere_to_move() {
    // 移す先の羽川がいなければ、アタック終了時の効果を使わない（手札を捨てるだけになる）。
    let mut t = T::new();
    t.raided(BH023, HANE055, 0, Area::Front);
    let hand = t.add_n(FILLER, 0, Area::Hand, 2);
    t.start(Phase::Attack);
    let log = npc_turn(&mut t);
    assert!(hand.iter().all(|&c| t.area(c) != Area::Trash), "手札を捨てない: {log:?}");
}

#[test]
fn npc_attacks_with_black_hanekawa4_first_to_move_it_later() {
    // 上と同じ盤面を、アタックフェイズの初めから。先に4レイドブラック羽川でアタックし、1羽川はアクティブのまま残す。
    // 相手が0パックでブロックしたら、移す必要はない（1羽川のアタックは3エミリアに止められるが、手札を残すほうがよい）。
    let mut t = T::new();
    let (bh, _) = t.raided(BH023, HANE055, 0, Area::Front);
    let weak = t.add(HANE055, 0, Area::Front);
    t.add_n(FILLER, 0, Area::Hand, 2);
    t.add(EMI026, 1, Area::Front);
    let puck = t.add(PUCK0, 1, Area::Front);
    t.start(Phase::Attack);
    let log = npc_turn(&mut t);
    assert_eq!(log.first().map(String::as_str), Some(format!("Attack Attack {{ card: {bh} }}").as_str()), "4レイドから: {log:?}");
    let moved = t.s.cards[bh as usize].under.contains(&weak);
    let blocked_by_puck = log.get(1).is_some_and(|x| x == &format!("Block Block {{ card: {puck} }}"));
    assert!(moved || blocked_by_puck, "ブロックされなければ1羽川の上に移す: {log:?}");
    assert_eq!(t.area(puck), Area::Trash, "0パックを退場させる: {log:?}");
}

#[test]
fn npc_breaks_goshintai_to_land_nadeko8() {
    // エナジーLにご神体と蛇切縄。解呪の儀式でご神体を退場させて「必要エナジー-3」を選べば、8レイド撫子を出せる。
    // 蛇切縄を退場させれば相手のキャラを1枚退場させられるが、8レイド撫子は出せない。
    let mut t = T::new();
    t.add(GOSHINTAI, 0, Area::Energy);
    t.add(SNAKE, 0, Area::Energy);
    t.add_n(NAD013, 0, Area::Energy, 2); // 黄2×2
    t.add(NAD012, 0, Area::Front);
    let nad8 = t.add(NAD005, 0, Area::Hand);
    t.add(KAIJU, 0, Area::Hand);
    t.add(KAM046, 1, Area::Front);
    t.start(Phase::Main);
    let log = npc_main(&mut t);
    assert_eq!(t.area(nad8), Area::Front, "8レイド撫子を出す: {log:?}");
}

#[test]
fn npc_puts_a_two_energy_card_to_energy_to_land_nadeko8_next_turn() {
    // 手札に8レイド撫子・解呪の儀式・3撫子（黄2）。エナジーはご神体込みで4、このターンのAPは1。
    // 3撫子を前線に出すより、エナジーLに置いて6にしておけば、次のターンに解呪の儀式でご神体を割って8レイド撫子を出せる。
    let mut t = T::new();
    t.s.players[0].deck_key = Some("yellow_nadeko");
    t.add(GOSHINTAI, 0, Area::Energy);
    t.add(NAD013, 0, Area::Energy);
    t.add(NAD012, 0, Area::Energy);
    t.add(NAD012, 0, Area::Front);
    t.add(NAD005, 0, Area::Hand);
    t.add(KAIJU, 0, Area::Hand);
    let two = t.add(NAD013, 0, Area::Hand);
    t.add_n(FILLER, 0, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Life, 4);
    t.add(KAM046, 1, Area::Front);
    t.s.players[0].turns = 2;
    t.s.players[0].ap_total = 1;
    t.s.players[0].ap_active = 1;
    t.start(Phase::Main);
    let log = npc_main(&mut t);
    assert_eq!(t.area(two), Area::Energy, "3撫子をエナジーLに置く: {log:?}");
}

#[test]
fn npc_puts_agnes_to_energy_then_plays_daiwa() {
    // エナジー2、手札に0アグネスタキオンと3ダイワスカーレット（黄2）、APは2。
    // 0アグネスタキオンをエナジーLに置けば（【登場時】の「退場させてもよい」は使わない）、3ダイワスカーレットを出せる。
    // 前は先読みの中で「〜してもよい」を必ず使っていたので、置いても自分を退場させる前提で読み、何も出さずに終えていた。
    let mut t = T::new();
    t.add(FILLER, 0, Area::Energy); // 0ダイワスカーレット
    t.add("UA59BT/UPD-1-089", 0, Area::Energy); // 1ダイワスカーレット
    let agnes = t.add("UA59BT/UPD-1-068", 0, Area::Hand);
    let daiwa = t.add("UA59BT/UPD-1-091", 0, Area::Hand);
    t.add_n(FILLER, 0, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Life, 4);
    t.s.players[0].turns = 3;
    t.s.players[0].ap_total = 2;
    t.s.players[0].ap_active = 2;
    t.start(Phase::Main);
    let log = npc_main(&mut t);
    assert_eq!(t.area(agnes), Area::Energy, "0アグネスタキオンをエナジーLに置く: {log:?}");
    assert_ne!(t.area(daiwa), Area::Hand, "3ダイワスカーレットを出す: {log:?}");
}

#[test]
fn npc_puts_agnes_to_energy_then_plays_daiwa_with_attackers() {
    // ログの場面（相手の盤面は空、自分の前線に3レイドウオッカと3レイドダイワスカーレット）。
    let mut t = T::new();
    t.add(FILLER, 0, Area::Energy);
    t.add("UA59BT/UPD-1-089", 0, Area::Energy);
    t.raided("UA59BT/UPD-1-071", "UA59BT/UPD-1-070", 0, Area::Front);
    t.raided("UA59BT/UPD-1-092", FILLER, 0, Area::Front);
    let agnes = t.add("UA59BT/UPD-1-068", 0, Area::Hand);
    let daiwa = t.add("UA59BT/UPD-1-091", 0, Area::Hand);
    t.add_n("UA59BT/UPD-1-092", 0, Area::Hand, 3);
    t.add_n(FILLER, 0, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Life, 5);
    t.s.players[0].turns = 3;
    t.s.players[0].ap_total = 3;
    t.s.players[0].ap_active = 2;
    t.start(Phase::Main);
    let log = npc_main(&mut t);
    assert_eq!(t.area(agnes), Area::Energy, "0アグネスタキオンをエナジーLに置く: {log:?}");
    assert_ne!(t.area(daiwa), Area::Hand, "3ダイワスカーレットを出す: {log:?}");
}

#[test]
fn npc_does_not_discard_raid_nadeko_to_snake_rope() {
    // 蛇切縄の【登場時】は「手札の〈千石 撫子〉1枚を場外に置いてもよい。置いたら0〜1枚引く」。
    // 手札の撫子が4レイド撫子だけなら使わない（低エナの撫子がいるときくらいしか使わない。ユーザーの指摘 2026-12-15）。
    let mut t = T::new();
    t.s.players[0].deck_key = Some("yellow_nadeko");
    t.add_n(NAD013, 0, Area::Energy, 2);
    t.add(SNAKE, 0, Area::Hand);
    let raid4 = t.add(NAD015, 0, Area::Hand);
    t.add_n(FILLER, 0, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Life, 4);
    t.s.players[0].turns = 3;
    t.s.players[0].ap_total = 1;
    t.s.players[0].ap_active = 1;
    t.start(Phase::Main);
    let log = npc_main(&mut t);
    assert_ne!(t.area(raid4), Area::Trash, "4レイド撫子は場外に置かない: {log:?}");
}

#[test]
fn npc_discards_extra_copies_of_far_off_cards_first() {
    // エナジー1で、手札の上限を超えた。8レイド撫子は2枚あるので1枚捨ててよいが、0撫子はエナジーを伸ばすので残す。
    let mut t = T::new();
    t.s.players[0].deck_key = Some("yellow_nadeko");
    t.add(NAD012, 0, Area::Energy);
    let nad8 = t.add_n(NAD005, 0, Area::Hand, 2);
    let cheap = t.add(NAD012, 0, Area::Hand);
    t.add_n(KAIJU, 0, Area::Hand, 6);
    t.add_n(FILLER, 0, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Deck, 10);
    t.add_n(FILLER, 1, Area::Life, 4);
    t.s.players[0].ap_total = 0;
    t.s.players[0].ap_active = 0;
    t.start(Phase::End);
    let log = npc_turn(&mut t);
    assert_eq!(t.area(cheap), Area::Hand, "0撫子は残す: {log:?}");
    assert_eq!(nad8.iter().filter(|&&c| t.area(c) != Area::Hand).count(), 1, "8レイド撫子を1枚手放す: {log:?}");
}

// ---------- 8レイド撫子を出す手順を探す（実験。src/nadeko_plan.rs） ----------

#[test]
fn nadeko_plan_finds_a_six_step_line_to_land_nadeko8() {
    // エナジーLは 0撫子・ご神体・蛇切縄 で3。手札に 3暦×2 と 8レイド撫子。
    // 3暦をエナジーLに置く → 満杯のエナジーLに2枚目の3暦を置く（1枚リムーブ）→ 3暦の【登場時】でご神体を割る
    // → 必要エナジー-3 → 0撫子に8レイド撫子をレイド、で出せる。途中の手は点数が下がるので、先読みでは見つからない。
    let mut t = T::new();
    t.s.players[0].deck_key = Some("yellow_nadeko");
    let base = t.add(NAD012, 0, Area::Energy);
    t.add(GOSHINTAI, 0, Area::Energy);
    t.add(SNAKE, 0, Area::Energy);
    t.add_n(ARARAGI3, 0, Area::Hand, 2);
    let nad8 = t.add(NAD005, 0, Area::Hand);
    t.add(KAM046, 1, Area::Front);
    t.start(Phase::Main);
    let plan = ua_engine::nadeko_plan::full_plan(&t.s, 0, 20_000).expect("手順が見つかる");
    assert!(matches!(plan.last(), Some(Action::Raid { card, onto }) if *card == nad8 && *onto == base), "最後は8レイド撫子のレイド: {plan:?}");
    for a in &plan {
        t.go(a.clone());
    }
    assert!(t.s.is_raided(nad8), "手順どおりに進めると8レイド撫子が場に出る");
}

#[test]
fn nadeko_plan_does_not_use_cards_it_has_not_seen() {
    // エナジーは ご神体・3撫子（黄2）・0撫子×2 で5。手札に8レイド撫子と解呪の儀式。黄2がもう1枚あれば出せる。
    // 黄2が山札の一番上にあると、解呪の儀式でご神体を割ったときに引けるが、まだ見ていないカードなので当てにしない。
    let board = |g2_in_hand: bool| {
        let mut t = T::new();
        t.s.players[0].deck_key = Some("yellow_nadeko");
        t.add(NAD012, 0, Area::Front);
        t.add(GOSHINTAI, 0, Area::Energy);
        t.add(NAD013, 0, Area::Energy);
        t.add_n(NAD012, 0, Area::Energy, 2);
        t.add(NAD005, 0, Area::Hand);
        t.add(KAIJU, 0, Area::Hand);
        t.add(NAD013, 0, if g2_in_hand { Area::Hand } else { Area::Deck });
        t.start(Phase::Main);
        t
    };
    assert!(ua_engine::nadeko_plan::full_plan(&board(false).s, 0, 20_000).is_none(), "見ていないカードを当てにしない");
    assert!(ua_engine::nadeko_plan::full_plan(&board(true).s, 0, 20_000).is_some(), "同じカードが手札にあれば手順になる");
}
