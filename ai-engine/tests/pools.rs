//! カードプール（data/pools/）のカードの効果と、そのために足した部品を確かめる。
//! 盤面を直接組み、行動を1つずつ進めて結果を見る。最後に、プールからランダムに組んだデッキで試合を動かす。

use ua_engine::card::{Color, Line};
use ua_engine::engine::{Action, Area, CardId, Config, Decision, Phase, State};
use ua_engine::rng::Rng;

/// 効果のない埋め合わせのカード（緑、トリガー【ドロー】）。
const FILLER: &str = "UA59BT/UPD-1-088";
const YFILLER: &str = "UA59BT/UPD-1-002"; // 0オグリ（黄1）

// ウマ娘 黄
const INARI: &str = "UA59BT/UPD-1-001"; // 2イナリワン
const GOLSHI1: &str = "UA59BT/UPD-1-007"; // 1ゴールドシップ
const URARA2: &str = "UA59BT/UPD-1-016"; // 2ハルウララ
const URARA3: &str = "UA59BT/UPD-1-017"; // 3ハルウララ
const BOURBON4: &str = "UA59BT/UPD-1-022"; // 4ミホノブルボン
const RICE0: &str = "UA59BT/UPD-1-024"; // 0ライスシャワー
const RICE1: &str = "UA59BT/UPD-1-025"; // 1ライスシャワー
const RICE3: &str = "UA59BT/UPD-1-026"; // 3ライスシャワー
const RICE5: &str = "UA59BT/UPD-1-027"; // 5レイドライスシャワー
const ARDAN: &str = "UA59BT/UPD-1-028"; // 0メジロアルダン
const SASABARI: &str = "UA59BT/UPD-1-030"; // あんし～ん笹針師、参☆上
const RICE4: &str = "UA59ST/UPD-1-111"; // 4ライスシャワー
const NISHINO: &str = "UA59BT/UPD-1-015"; // 0ニシノフラワー
const OGURI4R: &str = "UA59BT/UPD-1-006"; // 4レイドオグリキャップ（必要エナジー4）
// ウマ娘 緑
const SUZUKA2V: &str = "UA59BT/UPD-1-079"; // 2スズカ（発生エナジー0）
const SUZUKA1: &str = "UA59BT/UPD-1-080"; // 1スズカ
const SUZUKA3R: &str = "UA59BT/UPD-1-081"; // 3レイドスズカ
const SPE4: &str = "UA59BT/UPD-1-085"; // 4スペシャルウィーク
const TAIKI: &str = "UA59BT/UPD-1-087"; // 3タイキシャトル
const SENTOU: &str = "UA59BT/UPD-1-097"; // 先頭の景色は譲らない…！
const KING4: &str = "UA59ST/UPD-1-102"; // 4キングヘイロー
const SUZUKA3: &str = "UA59ST/UPD-1-104"; // 3スズカ（登場時アクティブ）
const GOLSHI3: &str = "UA59BT/UPD-1-077"; // 3ゴールドシップ
const TACHYON0: &str = "UA59BT/UPD-1-068"; // 0アグネスタキオン

// BLEACH 紫
const PFILLER: &str = "UA08ST/BLC-1-107"; // 0斑目志乃＆行木竜ノ介（効果なし、紫1）
const URAHARA1: &str = "UA04NC/BLC-3-004"; // 1浦原喜助
const URAHARA2: &str = "UA01DC/BLC-1-037"; // 2浦原喜助（アクティブなら発生エナジー+1）
const AKON: &str = "UA08BT/BLC-1-044"; // 3阿近
const SOIFON: &str = "UA08BT/BLC-1-055"; // 4砕蜂
const KIRINJI1: &str = "UA08BT/BLC-1-056"; // 1麒麟寺天示郎
const HYOSUBE3: &str = "UA08BT/BLC-1-060"; // 3兵主部一兵衛（数を指定して2枚公開）
const REIOUKYU: &str = "UA08BT/BLC-1-061"; // 霊王宮
const GIKAIKYOKU: &str = "UA08BT/BLC-1-063"; // 技術開発局
const ORIHIME2: &str = "UA08ST/BLC-1-101"; // 2井上織姫（2回ブロック）
const ICHIGO4: &str = "EX07BT/BLC-2-051"; // 4黒崎一護（リムーブエリアの枚数で【ダメージ】）
const SENJUMARU1: &str = "UA08BT/BLC-1-057"; // 1修多羅千手丸（零番隊）
const SENJUMARU4R: &str = "EX07BT/BLC-2-057"; // 4レイド修多羅千手丸
const SENJUMARU0: &str = "EX07BT/BLC-2-056"; // 0修多羅千手丸
const SHATATSU: &str = "EX07BT/BLC-2-061"; // 娑闥迦羅骸刺絡辻
const BYAKUYA0: &str = "EX15BT/BLC-4-052"; // 0朽木白哉（相手に元々より低いキャラがいるとBP+1500）
const HYOSUBE4: &str = "EX15BT/BLC-4-056"; // 4兵主部一兵衛
const KIRINJI0: &str = "EX07BT/BLC-2-055"; // 0麒麟寺天示郎（零番隊）
const SHIRAFUDE: &str = "EX15BT/BLC-4-057"; // “真打”『しら筆一文字』
const ICHIGO4R: &str = "UA01DC/BLC-1-104"; // 4レイド黒崎一護
const ICHIGO0: &str = "UA08BT/BLC-1-039"; // 0黒崎一護
const NEL: &str = "UA08BT/BLC-1-043"; // 0ネル・トゥ（【インパクト無効】）

// グレンラガン 赤
const RFILLER: &str = "UA56BT/TTG-1-064"; // 0ヨーコ（効果なし、赤1）
const KAMINA0: &str = "UA56BT/TTG-1-042"; // 0カミナ
const KAMINA3: &str = "UA56BT/TTG-1-044"; // 3カミナ
const KITAN0: &str = "UA56BT/TTG-1-047"; // 0キタン
const KITAN2: &str = "UA56BT/TTG-1-048"; // 2キタン
const SIMON0: &str = "UA56BT/TTG-1-051"; // 0シモン
const SIMON3: &str = "UA56BT/TTG-1-056"; // 3シモン
const NIA0: &str = "UA56BT/TTG-1-058"; // 0ニア
const NIA3: &str = "UA56BT/TTG-1-061"; // 3ニア（AP2）
const YOKO4: &str = "UA56BT/TTG-1-067"; // 4ヨーコ
const ROSSIU: &str = "UA56BT/TTG-1-070"; // 1ロシウ
const GUNMEN: &str = "UA56BT/TTG-1-075"; // 4大グレン団ガンメン
const DAIGUREN: &str = "UA56BT/TTG-1-077"; // ダイグレン（フィールド、ガンメン）
const OREOMAE: &str = "UA56BT/TTG-1-080"; // 俺を誰だと思っていやがる!!
const LAGANN: &str = "UA56BT/TTG-1-076"; // 2レイドラガン
const GURREN: &str = "UA56BT/TTG-1-072"; // 3レイドグレン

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

    fn legal(&self, a: &Action) -> bool {
        self.s.legal_actions().contains(a)
    }

    fn area(&self, c: CardId) -> Area {
        self.s.cards[c as usize].area
    }

    fn hand(&self, p: u8) -> usize {
        self.s.players[p as usize].hand.len()
    }

    fn rested(&self, c: CardId) -> bool {
        self.s.cards[c as usize].rested
    }
}

// ---------- 手札を場外に置く（ハルウララ、ライスシャワー） ----------

#[test]
fn urara2_draws_when_a_yellow_effect_discards_it() {
    let mut t = T::new();
    let rice = t.add(RICE1, 0, Area::Front);
    let urara = t.add(URARA2, 0, Area::Hand);
    let other = t.add(YFILLER, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Activate { card: rice, ability: 0 });
    t.pick(&[urara, other]); // コストの【手札を2枚場外に置く】（Q1032: コストも効果で置いたことになる）
    assert_eq!(t.area(urara), Area::Trash);
    assert_eq!(t.hand(0), 1, "黄のカードの効果で場外に置かれたので1枚引く");
    assert_eq!(t.s.players[0].discarded_by_effect, 2);
}

#[test]
fn urara2_does_not_draw_for_a_green_effect() {
    let mut t = T::new();
    let golshi = t.add(GOLSHI3, 0, Area::Hand);
    let urara = t.add(URARA2, 0, Area::Hand);
    t.add_n(FILLER, 0, Area::Energy, 3);
    t.start(Phase::Main);
    t.go(Action::Play { card: golshi, line: Line::Front });
    // 【登場時】1枚引いて、手札を1枚場外に置く（緑のカードの効果）。
    t.pick(&[urara]);
    assert_eq!(t.area(urara), Area::Trash);
    assert_eq!(t.hand(0), 1, "引いた1枚だけが残る（ハルウララでは引かない）");
}

#[test]
fn urara3_comes_back_when_discarded_with_three_yellow_energy() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 3);
    let nishino = t.add(NISHINO, 0, Area::Hand);
    let urara = t.add(URARA3, 0, Area::Hand);
    let a = t.add(YFILLER, 0, Area::Hand);
    let b = t.add(YFILLER, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: nishino, line: Line::Energy });
    t.pick(&[urara]); // 1枚引いて、ハルウララを場外へ
    // 【退場時】が発動する: 手札を1～2枚場外に置いてよい。
    t.go(Action::Yes);
    t.pick(&[a, b]);
    assert_eq!(t.area(urara), Area::Front);
    assert!(!t.rested(urara), "2枚置いたのでアクティブ");
}

#[test]
fn urara3_needs_three_yellow_energy() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 2);
    let nishino = t.add(NISHINO, 0, Area::Hand);
    let urara = t.add(URARA3, 0, Area::Hand);
    t.add(YFILLER, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: nishino, line: Line::Front });
    t.pick(&[urara]);
    assert!(matches!(t.s.decision, Decision::Main { .. }), "黄のエナジーが2なので何も起きない");
    assert_eq!(t.area(urara), Area::Trash);
}

#[test]
fn rice0_gets_bp_after_two_discards_by_own_effect() {
    let mut t = T::new();
    let rice0 = t.add(RICE0, 0, Area::Front);
    let rice1 = t.add(RICE1, 0, Area::Front);
    let h = t.add_n(YFILLER, 0, Area::Hand, 2);
    t.start(Phase::Main);
    assert_eq!(t.s.bp(rice0), 1500);
    t.go(Action::Activate { card: rice1, ability: 0 });
    t.pick(&h);
    t.pick(&[]); // アクティブにするキャラ（1枚まで）
    t.pick(&[]); // BP+1000 のキャラ（1枚まで）
    assert_eq!(t.s.bp(rice0), 3000, "このターン中に自分の効果で2枚置いたので BP+1500");
}

#[test]
fn rice3_discards_the_whole_hand_at_main_end() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 3);
    let rice = t.add(RICE3, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: rice, line: Line::Front });
    let first = t.s.players[0].hand[0];
    t.pick(&[first]); // 1枚引いて1枚置く
    t.go(Action::Yes); // APを1払う
    let first = t.s.players[0].hand[0];
    t.pick(&[first]); // 4枚引いて1枚置く
    assert_eq!(t.hand(0), 3);
    t.go(Action::EndMain);
    assert_eq!(t.hand(0), 0, "メインフェイズ終了時に手札を全て場外へ");
    assert_eq!(t.s.players[0].discarded_by_effect, 5);
}

#[test]
fn ardan_gives_energy_this_main_phase_then_leaves() {
    let mut t = T::new();
    let ardan = t.add(ARDAN, 0, Area::Energy);
    t.add_n(YFILLER, 0, Area::Energy, 1);
    t.start(Phase::Main);
    assert_eq!(t.s.energy(0, Color::Yellow), 2, "印刷された発生エナジーは1（右下の⊕は条件付きの印）");
    t.go(Action::Activate { card: ardan, ability: 0 });
    assert_eq!(t.s.energy(0, Color::Yellow), 3);
    t.go(Action::EndMain);
    assert_eq!(t.area(ardan), Area::Trash, "メインフェイズ終了時に退場");
}

#[test]
fn rice5_on_block_gets_impact_when_hand_is_smaller() {
    let mut t = T::new();
    t.s.active = 1;
    let (rice, _) = t.raided(RICE5, RICE0, 0, Area::Front);
    t.add_n(FILLER, 1, Area::Hand, 3);
    let attacker = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: attacker });
    t.go(Action::Block { card: rice });
    assert_eq!(t.s.bp(rice), 4500, "相手より手札が2枚以上少ないので【ブロック時】BP+1000");
}

#[test]
fn rice4_double_attack_by_resting_another() {
    let mut t = T::new();
    let rice = t.add(RICE4, 0, Area::Front);
    let other = t.add(YFILLER, 0, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Activate { card: rice, ability: 0 });
    t.go(Action::ChooseOption { index: 1 });
    t.pick(&[other]);
    t.go(Action::EndMain);
    t.go(Action::Attack { card: rice });
    assert!(!t.rested(rice), "【2回アタック】で1回目のアタックのあとアクティブ（Q79）");
    t.go(Action::NoBlock);
    let life = t.s.players[1].life[0];
    t.go(Action::PickLife { card: life });
    t.go(Action::SkipTrigger { card: life });
    t.go(Action::Attack { card: rice });
    assert!(t.rested(rice), "2回目はレストのまま");
}

#[test]
fn sasabari_reveals_and_grants_by_the_sum() {
    let mut t = T::new();
    t.add_n(URARA3, 0, Area::Energy, 3); // 黄2 ×3 で必要エナジー6
    let target = t.add(YFILLER, 0, Area::Front);
    t.add(OGURI4R, 0, Area::Deck); // 必要エナジー4
    t.add(YFILLER, 0, Area::Deck); // 必要エナジー0
    let ev = t.add(SASABARI, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[target]);
    // 公開した2枚の合計は4なので【インパクト（2）】と「【アタック時】1枚引く」。
    let mut impact = 0;
    t.s.cards[target as usize].grants.iter().for_each(|g| {
        if let ua_engine::card::Static::Keyword { keyword: ua_engine::card::Keyword::Impact, value } = g {
            impact += value.unwrap_or(1);
        }
    });
    assert_eq!(impact, 2);
    t.go(Action::EndMain);
    let hand = t.hand(0);
    t.go(Action::Attack { card: target });
    assert_eq!(t.hand(0), hand + 1, "与えた【アタック時】で1枚引く");
}

#[test]
fn golshi1_returns_another_low_character_or_itself() {
    let mut t = T::new();
    t.add(URARA2, 0, Area::Energy);
    let low = t.add(YFILLER, 0, Area::Front);
    let golshi = t.add(GOLSHI1, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: golshi, line: Line::Front });
    t.pick(&[low]);
    assert_eq!(t.area(low), Area::Hand);
    assert_eq!(t.area(golshi), Area::Front);
    let mut t = T::new();
    t.add(URARA2, 0, Area::Energy); // 必要エナジー2なので戻せない
    let golshi = t.add(GOLSHI1, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: golshi, line: Line::Front });
    assert_eq!(t.area(golshi), Area::Hand, "戻せるキャラがいないので自分が戻る");
}

#[test]
fn bourbon4_attack_needs_two_discards() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 4);
    let b = t.add(BOURBON4, 0, Area::Hand);
    let h = t.add_n(YFILLER, 0, Area::Hand, 2);
    t.start(Phase::Main);
    t.go(Action::Play { card: b, line: Line::Front });
    t.go(Action::Yes);
    t.pick(&h);
    assert!(!t.rested(b), "2枚置いたのでアクティブ");
    t.go(Action::EndMain);
    t.go(Action::Attack { card: b });
    t.pick(&[b]);
    assert_eq!(t.s.bp(b), 5000);
    assert_eq!(t.hand(0), 1, "手札が3枚以下なので1枚引く（Q2516）");
}

// ---------- 緑 ----------

#[test]
fn suzuka3r_gives_energy_to_zero_energy_cards_and_front() {
    let mut t = T::new();
    let (top, base) = t.raided(SUZUKA3R, SUZUKA2V, 0, Area::Front);
    t.add(SUZUKA2V, 0, Area::Energy);
    t.add(FILLER, 0, Area::Energy); // 発生エナジー1（元々0ではない）
    t.start(Phase::Main);
    // 3レイドスズカ（元々0）がフロントLで緑1、エナジーLの2スズカ（元々0）が緑1、ダイワスカーレットが緑1。
    assert_eq!(t.s.energy(0, Color::Green), 3);
    let _ = (top, base);
}

#[test]
fn suzuka3r_brings_back_its_base_when_ko() {
    let mut t = T::new();
    let (top, base) = t.raided(SUZUKA3R, SUZUKA2V, 0, Area::Front);
    let ev = t.add("UA59BT/UPD-1-098", 1, Area::Hand); // 努力は裏切らない！（BP5000以下を退場）
    t.add("UA59BT/UPD-1-088", 1, Area::Front); // ダイワスカーレット（使う条件）
    t.add_n(FILLER, 1, Area::Energy, 3);
    t.s.active = 1;
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[top]);
    assert_eq!(t.s.decision.player(), Some(0));
    t.go(Action::Yes); // レイド元を登場させる
    t.go(Action::ChooseOption { index: 1 }); // エナジーLへ
    assert_eq!(t.area(base), Area::Energy);
    assert!(t.rested(base));
}

#[test]
fn suzuka1_energy_in_front_when_only_suzuka() {
    let mut t = T::new();
    let s1 = t.add(SUZUKA1, 0, Area::Front);
    t.start(Phase::Main);
    assert_eq!(t.s.energy(0, Color::Green), 1, "フロントLでも緑1を出す");
    let other = t.add(FILLER, 0, Area::Front);
    assert_eq!(t.s.energy(0, Color::Green), 0, "〈サイレンススズカ〉以外がいると出さない");
    let _ = (s1, other);
}

#[test]
fn spe4_attacks_from_energy_and_swaps() {
    let mut t = T::new();
    let spe = t.add(SPE4, 0, Area::Energy);
    let low = t.add(FILLER, 0, Area::Front);
    t.start(Phase::Attack);
    assert!(t.legal(&Action::Attack { card: spe }), "エナジーLからアタックできる");
    t.go(Action::Attack { card: spe });
    t.pick(&[low]);
    assert_eq!(t.area(spe), Area::Front);
    assert_eq!(t.area(low), Area::Energy);
}

#[test]
fn taiki_bp_lasts_until_next_own_turn_from_front() {
    let mut t = T::new();
    t.add_n(FILLER, 0, Area::Energy, 3);
    let taiki = t.add(TAIKI, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: taiki, line: Line::Front });
    t.pick(&[taiki]);
    assert_eq!(t.s.bp(taiki), 4500);
    t.go(Action::EndMain);
    t.go(Action::EndAttack);
    t.go(Action::Continue); // 相手のターンへ
    assert_eq!(t.s.active, 1);
    assert_eq!(t.s.bp(taiki), 4500, "相手のターン中も続く");
}

#[test]
fn sentou_brings_suzuka_back_from_trash() {
    let mut t = T::new();
    t.add_n(FILLER, 0, Area::Energy, 4);
    let front = t.add(SUZUKA2V, 0, Area::Front);
    let s3 = t.add(SUZUKA3, 0, Area::Trash);
    let ev = t.add(SENTOU, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[front]); // エナジーLへ移す（エナジーLが満杯なのでリムーブ）
    if matches!(t.s.decision, Decision::Remove { .. }) {
        let c = t.s.players[0].energy[0];
        t.go(Action::Remove { card: c });
    }
    t.pick(&[s3]);
    t.go(Action::ChooseOption { index: 0 }); // フロントLへ
    assert_eq!(t.area(s3), Area::Front);
}

#[test]
fn king4_goes_to_deck_top_by_discarding() {
    let mut t = T::new();
    let king = t.add(KING4, 0, Area::Front);
    let h = t.add(FILLER, 0, Area::Hand);
    let ev = t.add("UA59BT/UPD-1-098", 1, Area::Hand);
    t.add("UA59BT/UPD-1-088", 1, Area::Front);
    t.add_n(FILLER, 1, Area::Energy, 3);
    t.s.active = 1;
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[king]);
    t.pick(&[]); // 相手のキャラをレスト（1枚まで）
    t.go(Action::Yes);
    t.pick(&[h]);
    assert_eq!(t.area(king), Area::Deck);
    assert_eq!(*t.s.players[0].deck.last().unwrap(), king, "山札の上");
}

#[test]
fn suzuka3_on_play_once_per_name() {
    let mut t = T::new();
    t.add_n(FILLER, 0, Area::Energy, 3);
    let a = t.add(SUZUKA3, 0, Area::Hand);
    let b = t.add(SUZUKA3, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: a, line: Line::Front });
    t.go(Action::Play { card: b, line: Line::Front });
    assert!(!t.rested(a));
    assert!(t.rested(b), "2枚目の【登場時】は発動しない（Q2539）");
}

#[test]
fn golshi3_moves_many_energy_characters_together() {
    let mut t = T::new();
    let g = t.add(GOLSHI3, 0, Area::Energy);
    let e = t.add_n(TACHYON0, 0, Area::Energy, 2);
    t.add_n(FILLER, 0, Area::Front, 3);
    let h = t.add(FILLER, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Activate { card: g, ability: 0 });
    t.pick(&[h]);
    t.pick(&e);
    // フロントLは3枚なので、2枚動かすには1枚リムーブエリアへ（Q2530）。
    assert!(matches!(t.s.decision, Decision::Remove { .. }));
    let c = t.s.players[0].front[0];
    t.go(Action::Remove { card: c });
    assert!(e.iter().all(|&c| t.area(c) == Area::Front));
}

#[test]
fn inari_moves_to_front_at_attack_end() {
    let mut t = T::new();
    let inari = t.add(INARI, 0, Area::Energy);
    t.start(Phase::Attack);
    t.go(Action::EndAttack);
    t.go(Action::Yes);
    assert_eq!(t.area(inari), Area::Front);
}

// ---------- プールのランダムなデッキで試合を動かす ----------

/// プールからランダムに50枚のデッキを組む（同じ番号4枚まで、特別なトリガーは種類ごとに4枚まで）。
fn random_deck(pool: &[String], rng: &mut Rng) -> Vec<String> {
    let db = ua_engine::db::card_db();
    let mut deck: Vec<String> = Vec::new();
    let mut special: std::collections::HashMap<String, usize> = Default::default();
    let mut tries = 0;
    while deck.len() < 50 {
        tries += 1;
        assert!(tries < 10_000, "デッキが組めません");
        let no = &pool[rng.below(pool.len())];
        let def = db.get(no).unwrap();
        if deck.iter().filter(|d| *d == no).count() >= 4 {
            continue;
        }
        if def.trigger.kind.is_special_limited() {
            let k = format!("{:?}", def.trigger.kind);
            if special.get(&k).copied().unwrap_or(0) >= 4 {
                continue;
            }
            *special.entry(k).or_default() += 1;
        }
        deck.push(no.clone());
    }
    deck
}

#[test]
fn random_games_with_random_pool_decks() {
    let db = ua_engine::db::card_db();
    let pools: Vec<(&String, &Vec<String>)> = db.pools.iter().collect();
    assert!(!pools.is_empty());
    let mut rng = Rng::new(7);
    let mut total = 0;
    for (i, (name_a, a)) in pools.iter().enumerate() {
        for (name_b, b) in &pools[i..] {
            for seed in 0..30u64 {
                let da = random_deck(a, &mut rng);
                let db_ = random_deck(b, &mut rng);
                let label = format!("{name_a} 対 {name_b}");
                let mut pick = Rng::new(seed);
                let mut s = State::new_game([&da, &db_], (seed % 2) as u8, Config::default(), seed);
                let mut n = 0;
                while !s.is_over() {
                    let legal = s.legal_actions();
                    assert!(!legal.is_empty(), "{label} seed {seed}: 選べる行動がありません（場面 {}）", s.decision.kind());
                    let act = legal[pick.below(legal.len())].clone();
                    s.step(&act).unwrap_or_else(|e| panic!("{label} seed {seed}: {e}"));
                    s.check_invariants().unwrap_or_else(|e| panic!("{label} seed {seed} 手{n}: {e}"));
                    n += 1;
                    assert!(n < 100_000, "{label} seed {seed}: 手数が多すぎます");
                }
                total += n;
            }
        }
    }
    println!("プール {} 種、合わせて {total} 手", pools.len());
}

/// NPC同士でも、プールのデッキで止まらずに最後まで進む（NPCが新しい場面で困らない）。
#[test]
fn npc_games_with_random_pool_decks() {
    use ua_engine::agent::{Agent, RuleAgent};
    let db = ua_engine::db::card_db();
    let pools: Vec<&Vec<String>> = db.pools.values().collect();
    let mut rng = Rng::new(11);
    for seed in 0..12u64 {
        let a = random_deck(pools[seed as usize % pools.len()], &mut rng);
        let b = random_deck(pools[(seed as usize / pools.len()) % pools.len()], &mut rng);
        let mut s = State::new_game([&a, &b], (seed % 2) as u8, Config::default(), seed);
        let mut agents: [Box<dyn Agent>; 2] = [Box::new(RuleAgent), Box::new(RuleAgent)];
        let mut n = 0;
        while !s.is_over() {
            let legal = s.legal_actions();
            let who = s.decision.player().unwrap_or(s.active) as usize;
            let act = agents[who].choose(&s, &legal);
            s.step(&act).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            s.check_invariants().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            n += 1;
            assert!(n < 100_000, "seed {seed}: 手数が多すぎます");
        }
    }
}

// ---------- BLEACH 紫 ----------

#[test]
fn urahara1_rests_another_front_character_for_energy() {
    let mut t = T::new();
    let ura = t.add(URAHARA1, 0, Area::Energy);
    let front = t.add(PFILLER, 0, Area::Front);
    t.start(Phase::Main);
    assert_eq!(t.s.energy(0, Color::Purple), 1, "印刷された発生エナジーは1（⊕は条件付きの印）");
    t.go(Action::Activate { card: ura, ability: 0 });
    t.pick(&[front]);
    assert!(t.rested(front));
    assert_eq!(t.s.energy(0, Color::Purple), 2);
}

#[test]
fn urahara2_gives_more_energy_only_while_active() {
    let mut t = T::new();
    let ura = t.add(URAHARA2, 0, Area::Energy);
    t.start(Phase::Main);
    assert_eq!(t.s.energy(0, Color::Purple), 2);
    t.s.cards[ura as usize].rested = true;
    assert_eq!(t.s.energy(0, Color::Purple), 1);
}

#[test]
fn akon_costs_less_against_yellow_or_green() {
    let mut t = T::new();
    let akon = t.add(AKON, 0, Area::Hand);
    t.start(Phase::Main);
    assert_eq!(t.s.req_now(akon), 3);
    t.add(YFILLER, 1, Area::Energy);
    assert_eq!(t.s.req_now(akon), 2, "相手の場に黄のカードがある");
}

#[test]
fn soifon_kos_at_the_next_opponent_turn_and_moves_to_energy() {
    let mut t = T::new();
    let soifon = t.add(SOIFON, 0, Area::Front);
    let target = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Activate { card: soifon, ability: 0 });
    t.pick(&[target]);
    assert_eq!(t.s.players[0].ap_active, 2, "APを1支払う");
    assert_eq!(t.area(target), Area::Front, "選んだターンにはまだ退場しない");
    t.go(Action::EndMain);
    t.go(Action::EndAttack);
    t.go(Action::Continue);
    assert_eq!(t.s.active, 1);
    assert_eq!(t.area(target), Area::Trash, "相手のターン開始時に退場");
    assert_eq!(t.area(soifon), Area::Energy, "砕蜂はエナジーLへ");
    assert!(t.rested(soifon));
}

#[test]
fn soifon_moves_to_energy_even_without_a_target() {
    let mut t = T::new();
    let soifon = t.add(SOIFON, 0, Area::Front);
    let other = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Activate { card: soifon, ability: 0 });
    t.pick(&[]);
    t.go(Action::EndMain);
    t.go(Action::EndAttack);
    t.go(Action::Continue);
    assert_eq!(t.s.active, 1);
    assert_eq!(t.area(other), Area::Front, "選んでいないので退場しない");
    assert_eq!(t.area(soifon), Area::Energy, "1枚も選ばなくても砕蜂はエナジーLへ");
    assert!(t.rested(soifon));
}

#[test]
fn kirinji1_leaves_as_a_cost_and_fetches_from_trash() {
    let mut t = T::new();
    let k = t.add(KIRINJI1, 0, Area::Front);
    let ichigo = t.add(ICHIGO4, 0, Area::Trash);
    t.start(Phase::Main);
    t.go(Action::Activate { card: k, ability: 0 });
    assert_eq!(t.area(k), Area::Trash, "【このカードを退場させる】");
    t.pick(&[ichigo]);
    assert_eq!(t.area(ichigo), Area::Hand);
}

#[test]
fn reioukyu_enters_active_and_looks_for_zero_squad() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 2);
    let field = t.add(REIOUKYU, 0, Area::Hand);
    let top = t.add(SENJUMARU1, 0, Area::Deck);
    t.start(Phase::Main);
    t.go(Action::Play { card: field, line: Line::Energy });
    assert_eq!(t.area(field), Area::Energy);
    assert!(!t.rested(field), "アクティブで登場");
    t.go(Action::Activate { card: field, ability: 0 });
    t.pick(&[top]);
    assert_eq!(t.area(top), Area::Hand, "［特徴：零番隊］なので手札に加えられる");
    // 零番隊でなければ、山札の上か場外に置く（Q566）。
    let mut t = T::new();
    let field = t.add(REIOUKYU, 0, Area::Energy);
    let top = t.add(PFILLER, 0, Area::Deck);
    t.start(Phase::Main);
    t.go(Action::Activate { card: field, ability: 0 });
    t.pick(&[top]);
    assert_eq!(t.area(top), Area::Trash);
}

#[test]
fn gikaikyoku_takes_one_trashes_one_and_bottoms_the_rest() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 2);
    let ev = t.add(GIKAIKYOKU, 0, Area::Hand);
    let top: Vec<CardId> = (0..5).map(|_| t.add(PFILLER, 0, Area::Deck)).collect();
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[top[4]]);
    t.pick(&[top[3]]);
    assert_eq!(t.area(top[4]), Area::Hand);
    assert_eq!(t.area(top[3]), Area::Trash);
    let deck = &t.s.players[0].deck;
    assert!(deck[..3].iter().all(|c| top[..3].contains(c)), "残り3枚は山札の下");
}

#[test]
fn orihime2_blocks_twice() {
    let mut t = T::new();
    t.s.active = 1;
    let ori = t.add(ORIHIME2, 0, Area::Front);
    let a1 = t.add(FILLER, 1, Area::Front);
    let a2 = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: a1 });
    t.go(Action::Block { card: ori });
    assert!(!t.rested(ori), "初めてブロックした時アクティブにする");
    while !matches!(t.s.decision, Decision::Attack { .. }) {
        let a = t.s.legal_actions()[0].clone();
        t.go(a);
    }
    t.go(Action::Attack { card: a2 });
    t.go(Action::Block { card: ori });
    assert!(t.rested(ori), "2回目はレストのまま");
}

#[test]
fn hyosube3_declares_and_takes_a_matching_card() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 3);
    let h = t.add(HYOSUBE3, 0, Area::Hand);
    let c4 = t.add(ICHIGO4, 0, Area::Deck);
    let c0 = t.add(PFILLER, 0, Area::Deck);
    t.start(Phase::Main);
    t.go(Action::Play { card: h, line: Line::Front });
    t.go(Action::ChooseOption { index: 4 }); // 必要エナジー4を指定
    t.pick(&[c4]);
    assert_eq!(t.area(c4), Area::Hand);
    assert_eq!(t.area(c0), Area::Trash, "残りは場外へ");
}

#[test]
fn ichigo4_gets_damage_from_the_remove_area() {
    let mut t = T::new();
    let ichigo = t.add(ICHIGO4, 0, Area::Front);
    t.start(Phase::Main);
    let dmg = |t: &T| t.s.has_keyword(ichigo, ua_engine::card::Keyword::Damage);
    assert!(!dmg(&t));
    t.add(SENJUMARU1, 0, Area::Removed);
    t.add(SENJUMARU1, 0, Area::Removed);
    assert!(!dmg(&t), "同じカード名は1種類と数える");
    t.add(KIRINJI1, 0, Area::Removed);
    assert!(dmg(&t), "異なるカード名の零番隊が2種類");
    assert!(!t.s.has_keyword(ichigo, ua_engine::card::Keyword::Impact));
}

#[test]
fn senjumaru4r_raises_the_bp_range_per_removed_card() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 4);
    let base = t.add(SENJUMARU0, 0, Area::Front);
    let raid = t.add(SENJUMARU4R, 0, Area::Hand);
    let z1 = t.add(SENJUMARU1, 0, Area::Hand);
    let z2 = t.add(KIRINJI1, 0, Area::Hand);
    t.add(PFILLER, 0, Area::Hand);
    let big = t.add(ICHIGO4, 1, Area::Front); // BP4000
    t.start(Phase::Main);
    t.go(Action::Raid { card: raid, onto: base });
    if matches!(t.s.decision, Decision::YesNo { .. }) {
        t.go(Action::No);
    }
    t.pick(&[z1, z2]);
    assert_eq!(t.area(z1), Area::Removed);
    t.pick(&[big]);
    assert_eq!(t.area(big), Area::Trash, "2500 + 2枚×1000 = 4500以下");
}

#[test]
fn shatatsu_draws_per_removed_card() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 4);
    let ev = t.add(SHATATSU, 0, Area::Hand);
    let z = t.add_n(SENJUMARU1, 0, Area::Hand, 2);
    let target = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&z);
    t.pick(&[target]);
    assert_eq!(t.area(target), Area::Trash);
    assert_eq!(t.hand(0), 2, "置いた2枚の分だけ引く");
}

#[test]
fn byakuya0_bp_up_when_an_opponent_is_weakened_even_in_a_mirror() {
    let mut t = T::new();
    let mine = t.add(BYAKUYA0, 0, Area::Front);
    let theirs = t.add(BYAKUYA0, 1, Area::Front);
    t.start(Phase::Main);
    assert_eq!(t.s.bp(mine), 1500);
    t.s.cards[theirs as usize].bp_mod = -500;
    assert_eq!(t.s.bp(mine), 3000, "相手のフロントLに元々のBPより低いキャラがいる");
}

#[test]
fn hyosube4_goes_to_remove_area_and_plays_from_hand_by_range() {
    let mut t = T::new();
    t.s.active = 1;
    let h = t.add(HYOSUBE4, 0, Area::Front);
    t.add(KIRINJI1, 0, Area::Removed);
    let one = t.add(SENJUMARU1, 0, Area::Hand); // 必要エナジー1
    let three = t.add(HYOSUBE3, 0, Area::Hand); // 必要エナジー3
    let attacker = t.add(ICHIGO4, 1, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: attacker });
    t.go(Action::Block { card: h });
    // 4000 対 4000 で両方退場。
    assert_eq!(t.area(h), Area::Removed, "【退場時】このカードをリムーブエリアに置く");
    // リムーブエリアの零番隊は麒麟寺と兵主部の2種類なので、必要エナジー2まで。
    assert!(t.legal(&Action::Select { card: one }));
    assert!(!t.legal(&Action::Select { card: three }));
    t.pick(&[one]);
    assert!(t.s.players[0].front.contains(&one) || t.s.players[0].energy.contains(&one) || matches!(t.s.decision, Decision::Choice { .. }));
}

#[test]
fn shirafude_silences_until_the_users_next_turn() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 4);
    let ev = t.add(SHIRAFUDE, 0, Area::Hand);
    let nel = t.add(NEL, 1, Area::Front);
    t.start(Phase::Main);
    assert!(t.s.has_keyword(nel, ua_engine::card::Keyword::ImpactNullify));
    t.go(Action::UseEvent { card: ev });
    t.pick(&[nel]);
    assert!(!t.s.has_keyword(nel, ua_engine::card::Keyword::ImpactNullify), "元々の効果を失う");
    assert_eq!(t.hand(0), 0, "兵主部がいないので引かない");
    t.go(Action::EndMain);
    t.go(Action::EndAttack);
    t.go(Action::Continue);
    assert_eq!(t.s.active, 1);
    while !matches!(t.s.decision, Decision::Attack { .. }) {
        let a = if t.legal(&Action::EndMain) { Action::EndMain } else { t.s.legal_actions()[0].clone() };
        t.go(a);
    }
    assert!(!t.legal(&Action::Attack { card: nel }), "相手のターン中はアタックできない");
}

#[test]
fn ichigo4r_removes_four_from_trash_for_impact() {
    let mut t = T::new();
    let (ichigo, _) = t.raided(ICHIGO4R, ICHIGO0, 0, Area::Front);
    let trash = t.add_n(PFILLER, 0, Area::Trash, 3);
    t.start(Phase::Main);
    // 3枚では何も得られないので、エンジンでは発動できない（Q574 の「置ける分だけ置く」は省く）。
    assert!(!t.legal(&Action::Activate { card: ichigo, ability: 0 }));
    let more = t.add(PFILLER, 0, Area::Trash);
    t.go(Action::Activate { card: ichigo, ability: 0 });
    t.pick(&[trash[0], trash[1], trash[2], more]);
    assert_eq!(t.hand(0), 1, "1枚引く");
    assert!(t.s.has_keyword(ichigo, ua_engine::card::Keyword::Impact));
}

// ---------- グレンラガン 赤 ----------

#[test]
fn nia_and_kamina_cannot_share_the_field() {
    let mut t = T::new();
    let nia = t.add(NIA0, 0, Area::Hand);
    let kamina = t.add(KAMINA0, 0, Area::Front);
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Play { card: nia, line: Line::Front }), "自分の場に〈カミナ〉がいると登場できない");
    let mut t = T::new();
    t.add(NIA0, 0, Area::Front);
    let kamina = { let _ = kamina; t.add(KAMINA0, 0, Area::Hand) };
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Play { card: kamina, line: Line::Front }), "〈ニア〉がいると〈カミナ〉は登場できない");
}

#[test]
fn kamina3_looks_for_gurren_when_unblocked() {
    let mut t = T::new();
    let kamina = t.add(KAMINA3, 0, Area::Front);
    let gurren = t.add(GURREN, 0, Area::Deck);
    let f = t.add(RFILLER, 0, Area::Hand);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: kamina });
    t.go(Action::NoBlock);
    t.go(Action::Yes);
    t.pick(&[gurren]);
    t.pick(&[f]);
    assert_eq!(t.area(gurren), Area::Hand);
    assert_eq!(t.hand(0), 1, "手札に加えたので1枚捨てる");
}

#[test]
fn kitan0_bp_only_on_the_first_attack() {
    let mut t = T::new();
    let a = t.add(RFILLER, 0, Area::Front);
    let kitan = t.add(KITAN0, 0, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: a });
    t.go(Action::NoBlock);
    while !matches!(t.s.decision, Decision::Attack { .. }) {
        let x = t.s.legal_actions()[0].clone();
        t.go(x);
    }
    t.go(Action::Attack { card: kitan });
    assert_eq!(t.s.bp(kitan), 1500, "最初のアタックではないので上がらない");
}

#[test]
fn kitan2_keeps_double_block_until_next_own_turn() {
    let mut t = T::new();
    let kitan = t.add(KITAN2, 0, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: kitan });
    assert_eq!(t.s.bp(kitan), 3500);
    assert!(t.s.has_keyword(kitan, ua_engine::card::Keyword::DoubleBlock));
    t.go(Action::NoBlock);
    while t.s.active == 0 {
        let x = if t.legal(&Action::EndAttack) { Action::EndAttack } else if t.legal(&Action::Continue) { Action::Continue } else { t.s.legal_actions()[0].clone() };
        t.go(x);
    }
    assert!(t.s.has_keyword(kitan, ua_engine::card::Keyword::DoubleBlock), "相手のターン中も続く");
    assert!(t.s.has_keyword(kitan, ua_engine::card::Keyword::ImpactNullify));
    assert_eq!(t.s.bp(kitan), 3500);
}

#[test]
fn simon3_attacks_only_with_nia_and_raids_lagann_at_attack_end() {
    let mut t = T::new();
    let simon = t.add(SIMON3, 0, Area::Front);
    let lagann = t.add(LAGANN, 0, Area::Hand);
    t.add_n(RFILLER, 0, Area::Deck, 1); // 山札21枚
    t.start(Phase::Attack);
    assert!(!t.legal(&Action::Attack { card: simon }), "〈ニア〉がいない");
    let mut t = T::new();
    let simon = t.add(SIMON3, 0, Area::Front);
    t.add(NIA0, 0, Area::Energy);
    let lagann2 = t.add(LAGANN, 0, Area::Hand);
    let _ = lagann;
    t.start(Phase::Attack);
    t.go(Action::Attack { card: simon });
    t.go(Action::NoBlock);
    while !matches!(t.s.decision, Decision::Select { .. }) {
        let x = t.s.legal_actions()[0].clone();
        t.go(x);
    }
    t.pick(&[lagann2]);
    assert!(t.s.players[0].front.contains(&lagann2), "このキャラにレイド");
    assert_eq!(t.s.bp(lagann2), 4000, "レイドしたキャラはこのターン BP+1000");
}

#[test]
fn rossiu_hosts_gurren_without_kamina() {
    let mut t = T::new();
    t.add_n(RFILLER, 0, Area::Energy, 3);
    let rossiu = t.add(ROSSIU, 0, Area::Front);
    let gurren = t.add(GURREN, 0, Area::Hand);
    t.start(Phase::Main);
    assert!(t.legal(&Action::Raid { card: gurren, onto: rossiu }));
    t.add(KAMINA0, 0, Area::Energy);
    assert!(!t.legal(&Action::Raid { card: gurren, onto: rossiu }), "〈カミナ〉がいるとできない");
}

#[test]
fn gunmen_chooses_as_many_as_gunmen_on_field() {
    let mut t = T::new();
    let g = t.add(GUNMEN, 0, Area::Front);
    t.add(NIA0, 0, Area::Energy);
    t.add(DAIGUREN, 0, Area::Energy);
    t.start(Phase::Main);
    t.go(Action::Activate { card: g, ability: 0 });
    // ガンメン2枚なので、1つか2つ（3通り＋3通り）。
    assert!(matches!(t.s.decision, Decision::Choice { n: 6, .. }));
    t.go(Action::ChooseOption { index: 5 }); // 2つ目と3つ目
    assert!(t.s.has_keyword(g, ua_engine::card::Keyword::ImpactNullify));
    assert!(t.s.has_keyword(g, ua_engine::card::Keyword::DoubleBlock));
    assert_eq!(t.s.bp(g), 4000);
}

#[test]
fn yoko4_enters_active_and_draws_on_battle_win() {
    let mut t = T::new();
    t.add_n(RFILLER, 0, Area::Energy, 4);
    let yoko = t.add(YOKO4, 0, Area::Hand);
    let target = t.add(RFILLER, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Play { card: yoko, line: Line::Front });
    assert!(!t.rested(yoko), "アクティブで登場");
    t.go(Action::EndMain);
    t.go(Action::Snipe { card: yoko, target });
    while t.hand(0) == 0 && !matches!(t.s.decision, Decision::Attack { .. }) {
        let x = t.s.legal_actions()[0].clone();
        t.go(x);
    }
    assert_eq!(t.area(target), Area::Trash);
    assert_eq!(t.hand(0), 1, "バトルに勝ったので1枚引く");
}

#[test]
fn oreomae_lowers_ap_only_for_raiding() {
    let mut t = T::new();
    t.add_n(RFILLER, 0, Area::Energy, 3);
    t.add(KAMINA0, 0, Area::Front);
    let ev = t.add(OREOMAE, 0, Area::Hand);
    let gurren = t.add(GURREN, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    assert_eq!(t.s.ap_cost_for(gurren, false), 1, "素出しは軽くならない");
    assert_eq!(t.s.ap_cost_for(gurren, true), 0, "レイドは消費AP-1");
}

#[test]
fn nia3_chooses_two_when_deck_is_small() {
    let mut t = T::new();
    t.add_n(RFILLER, 0, Area::Energy, 3);
    let nia = t.add(NIA3, 0, Area::Hand);
    let s_trash = t.add(SIMON0, 0, Area::Trash);
    let s_hand = t.add(SIMON0, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: nia, line: Line::Energy });
    // 山札20枚以下なので2つ選べる: 1つ（2通り）＋2つ（1通り）。
    assert!(matches!(t.s.decision, Decision::Choice { n: 3, .. }));
    t.go(Action::ChooseOption { index: 2 });
    t.pick(&[s_trash]);
    assert_eq!(t.area(s_trash), Area::Hand);
    t.pick(&[s_hand]);
    while matches!(t.s.decision, Decision::Choice { .. }) {
        t.go(Action::ChooseOption { index: 0 });
    }
    assert!(t.s.players[0].front.contains(&s_hand));
    assert!(!t.rested(s_hand), "アクティブで登場");
}

// ---------- リゼロ 黄・紫 ----------

const RAM0V: &str = "UA40BT/REZ-1-007"; // 0ラム（効果なし、黄1）
const RAM4R: &str = "UA40BT/REZ-1-011"; // 4レイドラム
const REM0: &str = "UA40BT/REZ-1-012"; // 0レム（効果なし、黄1）
const REM3R: &str = "UA40BT/REZ-1-015"; // 3レイドレム
const REM5R: &str = "UA40BT/REZ-1-020"; // 5レイドレム
const REM4V: &str = "UA40BT/REZ-1-017"; // 4レム（BP4000）
const ONI: &str = "UA40BT/REZ-1-031"; // 鬼の力
const ONISIS: &str = "UA40BT/REZ-1-030"; // 鬼の姉妹
const KISHOU: &str = "UA40ST/REZ-1-109"; // 徽章
const REM4A: &str = "UA40ST/REZ-1-104"; // 4レム（アクティブで登場）
const EMI3Y: &str = "EX17BT/REZ-2-011"; // 3エミリア（黄）
const REM3B: &str = "EX17BT/REZ-2-010"; // 3レム（手札に戻す）
const REM3N: &str = "UA40BT/REZ-1-018"; // 3レム（【レイド】なし）
const SHUEN: &str = "UA40BT/REZ-1-032"; // 終焉の獣
const PACK1: &str = "UA40BT/REZ-1-001"; // 1パック
const SUBARU0: &str = "UA40BT/REZ-1-068"; // 0ナツキ・スバル
const BEA1: &str = "UA40BT/REZ-1-074"; // 1ベアトリス
const SUBARU3: &str = "UA40BT/REZ-1-070"; // 3ナツキ・スバル
const BEA3: &str = "UA40ST/REZ-1-112"; // 3ベアトリス
const EMI2P: &str = "UA40BT/REZ-1-085"; // 2エミリア（紫、次のエミリアの必要エナジー-1）
const SHIREN: &str = "UA40BT/REZ-1-098"; // ”聖域”の”試練”
const EMI1P: &str = "UA40BT/REZ-1-084"; // 1エミリア（紫、効果なし）
const EMI0P: &str = "UA40BT/REZ-1-081"; // 0エミリア（紫、効果なし）
const FORTUNA: &str = "EX17BT/REZ-2-023"; // 4フォルトナ
const RYUZU: &str = "EX17BT/REZ-2-026"; // 0リューズ
const EKIDNA0: &str = "UA40BT/REZ-1-091"; // 0エキドナ
const MASHOU: &str = "EX17BT/REZ-2-031"; // 魔晶石
const FUTARI: &str = "UA40BT/REZ-1-099"; // ――二人とも、大好き（ファイナル）

/// 選択肢の場面で先頭を選び続けて、ほかの場面になるまで進める。
fn first_options(t: &mut T) {
    while matches!(t.s.decision, Decision::Choice { .. }) {
        t.go(Action::ChooseOption { index: 0 });
    }
}

#[test]
fn ram4r_can_be_ko_instead_of_rem_on_opponent_turn() {
    let mut t = T::new();
    t.s.active = 1;
    let (ram, _) = t.raided(RAM4R, RAM0V, 0, Area::Front);
    let rem = t.add(REM0, 0, Area::Front);
    t.add_n(YFILLER, 1, Area::Energy, 4);
    let ev = t.add(ONI, 1, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[rem]);
    assert!(matches!(t.s.decision, Decision::YesNo { player: 0, .. }), "代わりに退場させるか選ぶ");
    t.go(Action::Yes);
    assert_eq!(t.area(ram), Area::Trash);
    assert_eq!(t.area(rem), Area::Front);
}

#[test]
fn bea1_sends_subaru_to_hand_instead_of_ko() {
    let mut t = T::new();
    t.add(PFILLER, 0, Area::Energy);
    let subaru = t.add(SUBARU0, 0, Area::Front);
    let bea = t.add(BEA1, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: bea, line: Line::Energy });
    t.pick(&[subaru]);
    // 相手のターンに、相手の効果で退場させる。
    t.s.active = 1;
    t.add_n(YFILLER, 1, Area::Energy, 4);
    let ev = t.add(ONI, 1, Area::Hand);
    t.s.decision = Decision::None;
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[subaru]);
    assert_eq!(t.area(subaru), Area::Hand, "退場する代わりに手札に戻る");
}

#[test]
fn rem5r_snipes_only_below_4000_and_trashes_a_base() {
    let mut t = T::new();
    let (rem, base) = t.raided(REM5R, REM0, 0, Area::Front);
    let big = t.add(REM4V, 1, Area::Front);
    let small = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Activate { card: rem, ability: 0 });
    assert_eq!(t.area(base), Area::Trash, "レイド元を1枚場外へ");
    t.go(Action::EndMain);
    assert!(t.legal(&Action::Snipe { card: rem, target: small }));
    assert!(!t.legal(&Action::Snipe { card: rem, target: big }), "BP4000以上は指定できない");
}

#[test]
fn rem3r_draws_on_attack_only_when_all_are_rem() {
    let mut t = T::new();
    let (rem, _) = t.raided(REM3R, REM0, 0, Area::Front);
    t.add(REM0, 0, Area::Energy);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: rem });
    assert!(matches!(t.s.decision, Decision::Select { .. }), "1枚引いて1枚場外に置く");

    let mut t = T::new();
    let (rem, _) = t.raided(REM3R, REM0, 0, Area::Front);
    t.add(YFILLER, 0, Area::Energy);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: rem });
    assert!(matches!(t.s.decision, Decision::Block { .. }), "レム以外がいるので引かない");
}

#[test]
fn emi2p_needs_to_be_rested_by_own_effect() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 2);
    let emi = t.add(EMI2P, 0, Area::Front);
    let ev = t.add(SHIREN, 0, Area::Hand);
    t.start(Phase::Main);
    assert!(!t.legal(&Action::Activate { card: emi, ability: 0 }));
    t.go(Action::UseEvent { card: ev });
    let h = t.s.players[0].hand[0];
    t.pick(&[h]);
    t.go(Action::Yes);
    t.pick(&[emi]);
    first_options(&mut t);
    assert!(t.rested(emi));
    assert!(t.legal(&Action::Activate { card: emi, ability: 0 }), "自分の効果でレストになった");
}

#[test]
fn bea3_from_deck_by_subaru3_gets_bp_and_becomes_active() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 3);
    let subaru = t.add(SUBARU3, 0, Area::Hand);
    let bea = t.add(BEA3, 0, Area::Deck); // 山札の一番上
    t.start(Phase::Main);
    t.go(Action::Play { card: subaru, line: Line::Front });
    t.go(Action::ChooseOption { index: 1 }); // APを払って公開する
    t.go(Action::Yes);
    t.go(Action::ChooseOption { index: 1 }); // フロントLにレストで登場
    assert!(t.s.players[0].front.contains(&bea));
    assert!(!t.rested(bea), "自分の効果で登場したのでアクティブに");
    assert_eq!(t.s.bp(bea), 4000, "山札から登場させたので BP+500");
}

#[test]
fn kishou_activates_ap_when_a_candidate_is_picked() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 2);
    let emi = t.add(EMI1P, 0, Area::Deck);
    let ev = t.add(KISHOU, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    assert_eq!(t.s.players[0].ap_active, 2);
    t.pick(&[emi]);
    let Decision::Choice { n, .. } = t.s.decision else { panic!("APカードを何枚アクティブにするか選ぶ") };
    t.go(Action::ChooseOption { index: n - 1 });
    assert_eq!(t.area(emi), Area::Hand);
    assert_eq!(t.s.players[0].ap_active, 3, "［特徴：王選候補者］を加えたのでAPカード1枚をアクティブに");
}

#[test]
fn emi3y_range_grows_with_events_in_trash() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 3);
    t.add_n(ONISIS, 0, Area::Trash, 2);
    let emi = t.add(EMI3Y, 0, Area::Hand);
    let ev2 = t.add(KISHOU, 0, Area::Hand);
    let ev3 = t.add(ONISIS, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: emi, line: Line::Front });
    assert_eq!(t.s.ap_cost_for(ev2, false), 0, "場外のイベント2枚で必要エナジー2以下まで");
    assert_eq!(t.s.ap_cost_for(ev3, false), 1, "必要エナジー3は対象外");
}

#[test]
fn ryuzu_skips_events_with_special_or_final_triggers() {
    let mut t = T::new();
    let ryuzu = t.add(RYUZU, 0, Area::Front);
    t.add(EKIDNA0, 0, Area::Energy);
    let shiren = t.add(SHIREN, 0, Area::Trash);
    let futari = t.add(FUTARI, 0, Area::Trash);
    t.start(Phase::Main);
    t.go(Action::Activate { card: ryuzu, ability: 0 });
    match &t.s.decision {
        Decision::Select { cands, .. } => {
            assert!(cands.contains(&shiren));
            assert!(!cands.contains(&futari), "ファイナルトリガーを持つ");
        }
        d => panic!("選ぶ場面のはず: {d:?}"),
    }
    t.pick(&[shiren]);
    assert_eq!(t.area(ryuzu), Area::Trash);
    assert_eq!(t.area(shiren), Area::Hand);
}

#[test]
fn fortuna_on_ko_can_play_the_discarded_emilia() {
    let mut t = T::new();
    t.s.active = 1;
    let fortuna = t.add(FORTUNA, 0, Area::Front);
    let emi = t.add(EMI0P, 0, Area::Hand);
    t.add_n(YFILLER, 1, Area::Energy, 4);
    t.add(REM0, 1, Area::Front);
    let ev = t.add(ONI, 1, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[fortuna]);
    t.go(Action::Yes);
    t.pick(&[emi]);
    t.pick(&[emi]); // 置いたエミリア自身を登場させられる（Q2408）
    assert!(t.s.players[0].energy.contains(&emi));
    assert!(t.rested(emi));
}

#[test]
fn rem4a_enters_active_and_draws_when_opponent_is_weakened() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 4);
    let rem = t.add(REM4A, 0, Area::Hand);
    let opp = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Play { card: rem, line: Line::Front });
    assert!(!t.rested(rem), "アクティブで登場");
    t.pick(&[opp]);
    t.go(Action::EndMain);
    let before = t.hand(0);
    t.go(Action::Attack { card: rem });
    assert_eq!(t.hand(0), before + 1, "元々のBPより低いキャラがいるので1枚引く");
}

#[test]
fn shuen_lasts_until_next_turn_with_six_events_in_trash() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 3);
    t.add_n(ONISIS, 0, Area::Trash, 6);
    let pack = t.add(PACK1, 0, Area::Front);
    let ev = t.add(SHUEN, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::UseEvent { card: ev });
    t.pick(&[pack]);
    assert_eq!(t.s.cards[pack as usize].bp_long, 2000, "次の自分のターン開始時まで BP+2000");
    assert!(t.s.has_keyword(pack, ua_engine::card::Keyword::Impact));
}

#[test]
fn rem3b_returns_a_card_and_lowers_ap_of_non_raid_rem() {
    let mut t = T::new();
    t.add_n(YFILLER, 0, Area::Energy, 3);
    let base = t.add(REM0, 0, Area::Front);
    let rem = t.add(REM3B, 0, Area::Hand);
    let next = t.add(REM3N, 0, Area::Hand);
    let raid = t.add(REM3R, 0, Area::Hand);
    t.start(Phase::Main);
    // エナジーLのオグリがいるので「全て〈レム〉」を満たさない。
    t.go(Action::Play { card: rem, line: Line::Front });
    assert!(!matches!(t.s.decision, Decision::YesNo { .. }));
    let _ = (base, next, raid);

    let mut t = T::new();
    t.add_n(REM0, 0, Area::Energy, 3);
    let base = t.add(REM0, 0, Area::Front);
    let rem = t.add(REM3B, 0, Area::Hand);
    let next = t.add(REM3N, 0, Area::Hand);
    let raid = t.add(REM3R, 0, Area::Hand);
    t.start(Phase::Main);
    t.go(Action::Play { card: rem, line: Line::Front });
    t.go(Action::Yes);
    t.pick(&[base]);
    assert_eq!(t.area(base), Area::Hand);
    assert_eq!(t.s.ap_cost_for(next, false), 0, "【レイド】を持たない〈レム〉は消費AP-1");
    assert_eq!(t.s.ap_cost_for(raid, false), 1, "【レイド】を持つ〈レム〉は対象外");
}

// ---------- 物語シリーズ 紫・黄 ----------

const KOYOMI1: &str = "UA42BT/MGS-1-038"; // 1阿良々木暦（退場時に3枚見る）
const SHINOBU2: &str = "UA42BT/MGS-1-046"; // 2忍野忍（暦を手札に戻して退場時を発動）
const HITAGI4: &str = "UA42BT/MGS-1-052"; // 4戦場ヶ原ひたぎ（ブロックされたら引く）
const DONUT: &str = "UA42BT/MGS-1-062"; // ドーナツ屋さん
const NANAHAN: &str = "UA42BT/MGS-1-065"; // 斜め77度の…（羽川1枚につき必要エナジー-1）
const HANEKAWA0: &str = "UA42BT/MGS-1-054"; // 0羽川翼
const SHINOBU0: &str = "UA42BT/MGS-1-041"; // 0忍野忍
const KOYOMI4R: &str = "UA42ST/MGS-1-101"; // 4レイド阿良々木暦（ブロックしなければならない）
const KOYOMI0: &str = "UA42BT/MGS-1-035"; // 0阿良々木暦
const KISS3: &str = "UA42ST/MGS-1-105"; // 3キスショット（裏向き1枚につきBP-1000）
const KISS4: &str = "EX18BT/MGS-2-017"; // 4キスショット（ブロックして勝つと退場）
const SHINOBU3: &str = "EX18BT/MGS-2-015"; // 3忍野忍（以下から選ぶ）
const KAREN1: &str = "EX18BT/MGS-2-006"; // 1阿良々木火憐（味方が負けたアタック終了時）
const KAREN2: &str = "EX18BT/MGS-2-008"; // 2阿良々木火憐（他のキャラが負けているとBP+1000）
const TSUKIHI0: &str = "UA42BT/MGS-1-022"; // 0阿良々木月火（ファイヤーシスターズ）
const KAREN4R: &str = "UA42BT/MGS-1-021"; // 4レイド阿良々木火憐（エナジーLから入れ替え）
const KAREN0: &str = "UA42BT/MGS-1-018"; // 0阿良々木火憐

#[test]
fn hitagi4_draws_when_blocked() {
    let mut t = T::new();
    let hitagi = t.add(HITAGI4, 0, Area::Front);
    let blocker = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Attack);
    let before = t.hand(0);
    t.go(Action::Attack { card: hitagi });
    t.go(Action::Block { card: blocker });
    assert_eq!(t.hand(0), before + 1, "ブロックされたので1枚引く");
}

#[test]
fn koyomi4r_must_be_blocked_when_possible() {
    let mut t = T::new();
    let base = t.add(KOYOMI0, 0, Area::Front);
    t.add_n(PFILLER, 0, Area::Energy, 4);
    let koyomi = t.add(KOYOMI4R, 0, Area::Hand);
    t.add(FILLER, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Raid { card: koyomi, onto: base });
    while !matches!(t.s.decision, Decision::Main { .. }) {
        t.go(Action::DoneSelecting);
    }
    assert_eq!(t.s.bp(koyomi), 5000, "このターン BP+1000");
    t.go(Action::EndMain);
    t.go(Action::Attack { card: koyomi });
    assert!(!t.legal(&Action::NoBlock), "ブロックできるならブロックしなければならない");
}

#[test]
fn shinobu2_returns_koyomi_and_fires_its_leave_effect() {
    let mut t = T::new();
    let shinobu = t.add(SHINOBU2, 0, Area::Front);
    let koyomi = t.add(KOYOMI1, 0, Area::Energy);
    let top = t.add(KOYOMI0, 0, Area::Deck);
    t.s.players[0].deck.retain(|&x| x != top);
    t.s.players[0].deck.push(top);
    t.start(Phase::Main);
    t.go(Action::Activate { card: shinobu, ability: 0 });
    t.pick(&[koyomi]);
    assert_eq!(t.area(koyomi), Area::Hand);
    assert!(matches!(t.s.decision, Decision::Select { .. }), "1暦の【退場時】で山札の上から3枚見る");
    t.pick(&[top]);
    assert_eq!(t.area(top), Area::Hand);
    while !matches!(t.s.decision, Decision::Main { .. }) {
        t.go(Action::DoneSelecting);
    }
    assert_eq!(t.s.bp(shinobu), 4000, "このターン BP+1000");
}

#[test]
fn kiss3_loses_bp_per_face_down_and_trashes_one_when_koyomi_wins() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 3);
    let kiss = t.add(KISS3, 0, Area::Hand);
    let koyomi = t.add(HITAGI4, 0, Area::Front);
    let _ = koyomi;
    let koyomi = t.add(KOYOMI4R, 0, Area::Front);
    let weak = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Play { card: kiss, line: Line::Front });
    assert_eq!(t.s.cards[kiss as usize].under.len(), 3, "山札の上から3枚を裏向きで下に置く");
    assert_eq!(t.s.bp(kiss), 2000, "裏向き3枚で BP-3000");
    t.go(Action::EndMain);
    t.go(Action::Attack { card: koyomi });
    t.go(Action::Block { card: weak });
    assert!(matches!(t.s.decision, Decision::YesNo { player: 0, .. }), "裏向きのカードを場外に置くか選ぶ");
    t.go(Action::Yes);
    assert_eq!(t.s.bp(kiss), 3000);
}

#[test]
fn kiss4_leaves_after_winning_a_block_and_fetches_shinobu() {
    let mut t = T::new();
    t.s.active = 1;
    let kiss = t.add(KISS4, 0, Area::Front);
    let shinobu = t.add(SHINOBU0, 0, Area::Trash);
    let attacker = t.add(FILLER, 1, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: attacker });
    t.go(Action::Block { card: kiss });
    assert_eq!(t.area(kiss), Area::Trash, "ブロックして勝ったので退場");
    t.pick(&[shinobu]);
    assert_eq!(t.area(shinobu), Area::Hand);
}

#[test]
fn donut_discards_only_when_not_shinobu() {
    for (top, discards) in [(SHINOBU0, false), (KOYOMI0, true)] {
        let mut t = T::new();
        t.add(PFILLER, 0, Area::Energy);
        let donut = t.add(DONUT, 0, Area::Hand);
        let c = t.add(top, 0, Area::Deck);
        t.s.players[0].deck.retain(|&x| x != c);
        t.s.players[0].deck.push(c);
        t.start(Phase::Main);
        t.go(Action::Play { card: donut, line: Line::Energy });
        t.pick(&[c]);
        while matches!(t.s.decision, Decision::Select { .. }) && t.area(c) != Area::Hand {
            t.go(Action::DoneSelecting);
        }
        assert_eq!(t.area(c), Area::Hand);
        let asks = matches!(t.s.decision, Decision::Select { .. });
        assert_eq!(asks, discards, "{top}: 〈忍野 忍〉以外なら1枚場外に置く");
    }
}

#[test]
fn nanahan_costs_less_per_hanekawa_in_front() {
    let mut t = T::new();
    let ev = t.add(NANAHAN, 0, Area::Hand);
    assert_eq!(t.s.req_now(ev), 7);
    t.add_n(HANEKAWA0, 0, Area::Front, 2);
    t.add(HANEKAWA0, 0, Area::Energy);
    assert_eq!(t.s.req_now(ev), 5, "フロントLの羽川2枚で -2（エナジーLは数えない）");
}

#[test]
fn shinobu3_chooses_two_after_discarding() {
    let mut t = T::new();
    t.add_n(PFILLER, 0, Area::Energy, 3);
    let shinobu = t.add(SHINOBU3, 0, Area::Hand);
    let koyomi = t.add(KOYOMI0, 0, Area::Front);
    let d = t.add(PFILLER, 0, Area::Hand);
    let foe = t.add(OGURI4R, 1, Area::Front);
    t.start(Phase::Main);
    t.go(Action::Play { card: shinobu, line: Line::Energy });
    t.go(Action::Activate { card: shinobu, ability: 0 });
    t.pick(&[d]);
    assert!(matches!(t.s.decision, Decision::Choice { .. }), "2つまで選ぶ");
    // 選び方は 1つ（3通り）→ 2つ（上から順の3通り）の順。5 は「2番目と3番目」。
    t.go(Action::ChooseOption { index: 5 });
    while !matches!(t.s.decision, Decision::Main { .. }) {
        let cands = t.s.legal_actions();
        if cands.contains(&Action::Select { card: koyomi }) {
            t.pick(&[koyomi]);
        } else if cands.contains(&Action::Select { card: foe }) {
            t.pick(&[foe]);
        } else {
            t.go(Action::DoneSelecting);
        }
    }
    assert_eq!(t.s.bp(foe), 3000, "BP-1000");
    let _ = koyomi;
}

#[test]
fn karen1_rests_to_pump_a_sister_after_an_attack_is_lost() {
    let mut t = T::new();
    let karen = t.add(KAREN1, 0, Area::Energy);
    let sister = t.add(TSUKIHI0, 0, Area::Front);
    let big = t.add(OGURI4R, 1, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: sister });
    t.go(Action::Block { card: big });
    assert_eq!(t.area(sister), Area::Front, "アタックして負けても退場しない");
    assert!(matches!(t.s.decision, Decision::YesNo { player: 0, .. }), "火憐をレストにするか選ぶ");
    t.go(Action::Yes);
    assert!(t.rested(karen));
}

#[test]
fn karen2_gets_bp_when_another_lost_this_turn() {
    let mut t = T::new();
    let loser = t.add(TSUKIHI0, 0, Area::Front);
    let karen = t.add(KAREN2, 0, Area::Front);
    let big = t.add(OGURI4R, 1, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: loser });
    t.go(Action::Block { card: big });
    t.go(Action::Attack { card: karen });
    t.go(Action::DoneSelecting); // 他のファイヤーシスターズは選ばない
    assert_eq!(t.s.bp(karen), 4000, "他のキャラが負けているので BP+1000");
}

#[test]
fn karen4r_swaps_from_energy_after_a_lost_attack() {
    let mut t = T::new();
    let (karen, _) = t.raided(KAREN4R, KAREN0, 0, Area::Energy);
    let sister = t.add(TSUKIHI0, 0, Area::Front);
    let other = t.add(TSUKIHI0, 0, Area::Front);
    let big = t.add(OGURI4R, 1, Area::Front);
    t.start(Phase::Attack);
    t.go(Action::Attack { card: sister });
    t.go(Action::Block { card: big });
    assert!(matches!(t.s.decision, Decision::YesNo { player: 0, .. }), "入れ替えるか選ぶ");
    t.go(Action::Yes);
    t.pick(&[other]);
    assert_eq!(t.area(karen), Area::Front);
    assert_eq!(t.area(other), Area::Energy);
}
