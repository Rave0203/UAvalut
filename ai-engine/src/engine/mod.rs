//! ルール処理の本体。
//!
//! 使い方は次の2つだけ。
//! - `legal_actions()` で、いま選べる行動の一覧をもらう
//! - `step(action)` で1手進める。次に誰かが決める場面になるまで、エンジンが自動で処理を進める
//!
//! 処理の途中で「どのカードを選ぶか」などを決める場面も、同じ1手として扱う。
//! そのため、途中の盤面をそのまま複製（clone）して先読みに使える。
//! 考え方は docs/actions-and-log.md、ルールは docs/rules.md と docs/effects-spec.md。

mod exec;
mod legal;
mod query;

use crate::card::{Ability, Act, Card, ChoiceOption, Color, DeclareRest, Dest, InsteadIf, Line, PlayerEffect, Static, Step};
use crate::db::CardDb;
use crate::list::List;
use crate::rng::Rng;
pub use crate::testcase::Phase;

/// 盤面のカード1枚を指す番号（試合中ずっと変わらない）。
pub type CardId = u16;

/// 1つのラインに置けるカードの枚数。
pub const LINE_MAX: usize = 4;

/// カードがある場所。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Area {
    Hand,
    Front,
    Energy,
    Deck,
    Life,
    /// 場外。
    Trash,
    /// リムーブエリア。
    Removed,
    /// レイドしたカードの下に重なっている。
    Under,
    /// ダメージで表向きになり、トリガーチェック中。
    Revealed,
    /// 山札の上から見ている途中。
    Looking,
    /// 使っている途中（イベント、登場先を選んでいる途中のキャラ）。
    Stack,
}

/// 盤面のカード1枚。
#[derive(Debug, Clone)]
pub struct Inst {
    pub def: &'static Card,
    pub owner: u8,
    pub area: Area,
    pub rested: bool,
    /// 次の1回アクティブにならない。
    pub frozen: bool,
    /// 下に重なっているカード（レイド状態なら1枚以上）。
    pub under: List<CardId>,
    /// このターン中のBPの増減。
    pub bp_mod: i32,
    /// このターン中だけ持っている効果。
    pub grants: List<Static>,
    /// 裏向きで下に置かれている（A17）。
    pub face_down: bool,
    /// 自分の効果で登場した。
    pub by_effect: bool,
    /// このプレイヤーの次のスタートフェイズまで移動できない（3レイドベアトリス）。
    pub move_lock: Option<u8>,
    /// 場を離れる直前に、下に裏向きのカードがあった。
    pub left_with_face_down: bool,
    /// 山札にあるカードで、持ち主がその位置を知っているか。効果で山札の上や下に置いたカードは知っている。
    /// 山札を混ぜると忘れる。NPCの先読みは、知っているカードの位置を変えずに残りだけを混ぜ直す。
    pub known_in_deck: bool,
    /// 山札にあるカードで、相手もその位置を知っているか。場や場外など、両者に見える場所から山札に置いたカード。
    /// 山札を混ぜると忘れる。学習用の観測は、相手のカードのうちこれだけを見せる。
    pub public_in_deck: bool,
    /// 次の（この番号のプレイヤーの）ターン開始時まで続くBPの増減（087）。
    pub bp_long: i32,
    pub bp_long_until: u8,
    /// 手札から場外に置かれたとき、どのプレイヤーの何色のカードの効果だったか（016）。効果でなければ None。
    pub discarded_by: Option<(u8, Color)>,
    /// 場を離れる直前のレイド元（081）。
    pub left_raid_base: Option<CardId>,
    /// 最後に場に登場した（レイドも含む）通算のターン数。
    pub played_turn: u32,
    /// このプレイヤーの次のターン開始時まで、元々の効果を全て失い、アタックもブロックもできない（4-057）。
    pub silenced: Option<u8>,
    /// このターンにブロックした回数（【2回ブロック】）。
    pub blocks: u8,
    /// このターン中に、自分の効果でアクティブからレストになった（2エミリア）。
    pub rested_by_own: bool,
    /// 次の（この番号のプレイヤーの）ターン開始時まで持っている効果（1-048 キタン）。
    pub long_grants: Vec<(Static, u8)>,
}

/// 手札から使ったカードの記録（直前に使ったカードの判定用）。
#[derive(Debug, Clone, Copy)]
pub struct Used {
    pub card: CardId,
    pub via_raid: bool,
    /// 払ったAP。
    pub ap_paid: u8,
}

/// プレイヤー1人分。ゾーンはカード番号の並び。山札は最後が一番上。
#[derive(Debug, Clone, Default)]
pub struct Player {
    pub hand: List<CardId>,
    pub front: List<CardId>,
    pub energy: List<CardId>,
    pub deck: List<CardId>,
    pub life: List<CardId>,
    pub trash: List<CardId>,
    pub removed: List<CardId>,
    pub revealed: List<CardId>,
    pub looking: List<CardId>,
    pub stack: List<CardId>,
    pub ap_total: u8,
    pub ap_active: u8,
    /// 自分のターンを何回迎えたか。
    pub turns: u32,
    /// このターンに手札から使ったカード（順番どおり）。
    pub used: List<Used>,
    /// このターン中「自分のキャラがレイドした時」に行う処理（100）。
    pub raid_grants: List<&'static [Step]>,
    /// このターンに、効果でAPを払ったカードの色。
    pub paid_ap_colors: List<Color>,
    /// このターンに自分のキャラがレイドした回数。
    pub raids: u8,
    /// このターンに退場した自分のカードの名前。
    pub ko_names: List<&'static str>,
    /// このターン中に得ている効果（次に使うカードの軽減など）。
    pub effects: List<PlayerEffect>,
    /// このターンにアタックしたキャラ。
    pub attacked: List<CardId>,
    /// このターンのアタックフェイズ開始時にアクティブにするAPカードの枚数。
    pub ap_at_attack_start: u8,
    /// このターンのアタックフェイズに入った。
    pub attack_started: bool,
    /// このターンに、山札のカードを効果で手札に加えたカード。
    pub deck_to_hand_by: List<&'static Card>,
    /// data/decks.json のどのデッキか（同じ50枚のデッキがあれば、その名前）。NPCがデッキごとの考え方を選ぶのに使う。
    pub deck_key: Option<&'static str>,
    /// このターン中に、自分の効果で自分の手札から場外に置いた枚数（コストも含む）。
    pub discarded_by_effect: u8,
    /// このターンのメインフェイズ終了時に、手札を全て場外に置く効果（効果を出したカードの色）。
    pub main_end_discards: Vec<Color>,
    /// 次の相手のターン開始時に退場させる相手のキャラと、そのあとエナジーLに移すこのプレイヤーのキャラ（砕蜂）。
    pub delayed_ko: Vec<(CardId, CardId)>,
    /// このターンにレイドしたキャラのカード名（Q2291）。
    pub raided_names: Vec<&'static str>,
    /// このターン中に、山札からキャラを登場させるかレイドさせた（3ベアトリス）。
    pub played_from_deck: bool,
    /// このターン中にバトルに敗北した自分のキャラ（2-008）。
    pub lost_battle: Vec<CardId>,
    /// いまのアタックで、アタックしたキャラがバトルに敗北した（Q1625）。
    pub attack_lost: bool,
}

/// 【レイド】トリガーの使い方。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TrigMode {
    /// レイド以外のトリガー。
    Normal,
    Raid,
    Hand,
}

/// 行動1つ。ログでは JSON にして残す（例: `{"Play":{"card":12,"line":"FRONT"}}`、`"EndMain"`）。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Action {
    Mulligan { redraw: bool },
    ExtraDraw { use_it: bool },
    ToggleMove { card: CardId },
    ConfirmMoves,
    Play { card: CardId, line: Line },
    Raid { card: CardId, onto: CardId },
    UseEvent { card: CardId },
    Activate { card: CardId, ability: u8 },
    EndMain,
    Attack { card: CardId },
    EndAttack,
    Block { card: CardId },
    NoBlock,
    PickLife { card: CardId },
    Select { card: CardId },
    DoneSelecting,
    ChooseOption { index: u8 },
    Yes,
    No,
    Resolve { index: u8 },
    UseTrigger { card: CardId, mode: TrigMode },
    SkipTrigger { card: CardId },
    Remove { card: CardId },
    /// 【狙い撃ち】で相手のフロントLのキャラを指定してアタックする。
    Snipe { card: CardId, target: CardId },
    /// テスト用にターンの終わりで止めたあと、先へ進める。
    Continue,
}

/// 何のためにカードを選んでいるか。
#[derive(Debug, Clone)]
pub enum SelectFor {
    ActOn { ctx: usize, acts: &'static [Act], instead: Option<&'static InsteadIf>, id: Option<&'static str> },
    LookPick { ctx: usize, id: Option<&'static str>, to: Dest, rest: crate::card::RestTo },
    /// 山札の上に戻すカードの順番（選んだ順に置き、最後に選んだカードが一番上）。
    LookOrder { ctx: usize },
    /// 手札を場外に置く。`by` は効果を使ったプレイヤーとカードの色（相手に置かせるときは相手の番号）。
    Discard { by: Option<(u8, Color)> },
    /// 手札や場外から選ぶ（FETCH）。
    Fetch { ctx: usize, id: Option<&'static str>, to: Dest },
    /// 手札を山札の上に置く。
    HandToTop { ctx: usize, id: Option<&'static str> },
    /// 場外のカードをリムーブエリアに置く。
    ToRemoved { ctx: usize, id: Option<&'static str> },
    /// 一番上のカードを移す先（4レイドブラック羽川）。
    Transfer { card: CardId },
    /// 相手の効果で〈ナツキ・スバル〉を選ぶために場外に置く手札（A31）。
    ProtectCost,
    MassMove,
    PlayFromHand { rested: bool, allow_raid: bool },
    RaidTarget { card: CardId },
    HandLimit,
    ActivateDiscard { ctx: usize, steps: &'static [Step] },
    /// 場外に置いたカードを記録してから続ける（May の中の Discard など）。
    DiscardRecord { ctx: usize, id: &'static str },
    /// 手札からこのキャラ（onto）にレイドさせるカード（1-056 シモン）。
    RaidOntoSelf { onto: CardId, bp: i32 },
}

/// 何についての「はい／いいえ」か。
#[derive(Debug, Clone)]
pub enum YesNoFor {
    May { ctx: usize, id: &'static str, steps: &'static [Step] },
    RaidToFront { card: CardId, onto: CardId },
    /// APを払ってもよい。
    PayAp { ctx: usize, id: &'static str, amount: u8, steps: &'static [Step] },
    /// 場を離れる代わりに、下の裏向きのカードを1枚場外に置くか（グレンラガン）。
    ReplaceLeave { card: CardId, to: Area },
    /// 相手の効果で退場する card の代わりに、sub を退場させるか（4レイドラム）。
    SubstituteKo { card: CardId, sub: CardId },
}

/// 何についての選択肢か。
#[derive(Debug, Clone)]
pub enum OptionFor {
    /// 0: 通常の動作、1: 代わりの動作（031）。
    Instead { ctx: usize, targets: Vec<CardId>, acts: &'static [Act], instead: &'static [Act] },
    /// APカードを lo + index 枚アクティブにする。
    ActivateAp { player: u8, lo: u8 },
    /// 0: フロントL、1: エナジーL、2以降: raid_onto の順にレイド。
    PlaceLine { card: CardId, rested: bool, raid_onto: Vec<CardId> },
    /// 山札から場外に置く枚数（lo + index 枚）。
    Mill { ctx: usize, id: Option<&'static str>, lo: u8 },
    /// 選択肢の組み合わせ（上から順）。
    Choose { ctx: usize, sets: Vec<Vec<u8>>, options: &'static [ChoiceOption] },
    /// 指定する必要エナジーの数（index そのもの）。
    Declare { ctx: usize, id: Option<&'static str>, count: u8, optional: bool, rest: DeclareRest },
    /// 0: 手札に加える、1: レストでフロントL、2: レストでエナジーL、3以降: レイド。
    RevealPlay { card: CardId, raid_onto: Vec<CardId> },
}

/// 満杯のラインからリムーブエリアに置いたあとに続ける処理。
#[derive(Debug, Clone)]
pub enum RemoveFor {
    Move { player: u8, cards: Vec<CardId> },
    Place { card: CardId, line: Line, rested: bool, by_effect: bool },
}

/// いま誰が何を決める番か。
#[derive(Debug, Clone)]
pub enum Decision {
    None,
    Mulligan { player: u8 },
    ExtraDraw { player: u8 },
    Move { player: u8, selected: Vec<CardId> },
    Main { player: u8 },
    Attack { player: u8 },
    Block { player: u8, attacker: CardId },
    PickLife { player: u8, defender: u8, left: u8 },
    TriggerCheck { player: u8 },
    Select { player: u8, cands: Vec<CardId>, chosen: Vec<CardId>, min: u8, max: u8, purpose: SelectFor },
    YesNo { player: u8, purpose: YesNoFor },
    Choice { player: u8, n: u8, purpose: OptionFor },
    Remove { player: u8, cands: Vec<CardId>, purpose: RemoveFor },
    ResolveOrder { player: u8 },
    Halt,
    GameOver,
}

impl Decision {
    /// 決める番のプレイヤー。
    pub fn player(&self) -> Option<u8> {
        match self {
            Decision::Mulligan { player }
            | Decision::ExtraDraw { player }
            | Decision::Move { player, .. }
            | Decision::Main { player }
            | Decision::Attack { player }
            | Decision::Block { player, .. }
            | Decision::PickLife { player, .. }
            | Decision::TriggerCheck { player }
            | Decision::Select { player, .. }
            | Decision::YesNo { player, .. }
            | Decision::Choice { player, .. }
            | Decision::Remove { player, .. }
            | Decision::ResolveOrder { player } => Some(*player),
            Decision::None | Decision::Halt | Decision::GameOver => None,
        }
    }

    /// 場面の種類の名前（テストやログで使う）。
    pub fn kind(&self) -> &'static str {
        match self {
            Decision::None => "None",
            Decision::Mulligan { .. } => "Mulligan",
            Decision::ExtraDraw { .. } => "ExtraDraw",
            Decision::Move { .. } => "Move",
            Decision::Main { .. } => "Main",
            Decision::Attack { .. } => "Attack",
            Decision::Block { .. } => "Block",
            Decision::PickLife { .. } => "PickLife",
            Decision::TriggerCheck { .. } => "TriggerCheck",
            Decision::Select { .. } => "Select",
            Decision::YesNo { .. } => "YesNo",
            Decision::Choice { .. } => "Choice",
            Decision::Remove { .. } => "Remove",
            Decision::ResolveOrder { .. } => "ResolveOrder",
            Decision::Halt => "Halt",
            Decision::GameOver => "GameOver",
        }
    }
}

/// 試合が終わった理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EndReason {
    Life,
    DeckOut,
    TurnLimit,
}

/// 発動して、処理を待っている効果。
#[derive(Debug, Clone)]
pub struct Pending {
    pub controller: u8,
    pub source: CardId,
    pub what: PendingWhat,
    /// 効果のきっかけになったカード（100 の「レイドしたそのキャラ」）。
    pub event_card: Option<CardId>,
}

#[derive(Debug, Clone, Copy)]
pub enum PendingWhat {
    Ability(&'static Ability),
    Grant(&'static [Step]),
}

/// 効果1つを処理している間の情報。
#[derive(Debug, Clone)]
pub(crate) struct Ctx {
    pub controller: u8,
    pub source: CardId,
    pub event_card: Option<CardId>,
    /// キャラの効果か（トリガーやイベントではない）。010 の「選ばれない」の判定に使う。
    pub by_char: bool,
    /// 処理の id ごとの結果。
    pub results: Vec<StepResult>,
    pub mode: TrigMode,
}

/// 処理1つの結果。
#[derive(Debug, Clone)]
pub(crate) struct StepResult {
    pub id: &'static str,
    /// 選んだ・置いたカード。
    pub picked: Vec<CardId>,
    /// 選ばなかったカード（LOOK_TOP の残り）。
    pub rest: Vec<CardId>,
    /// 実行したか。
    pub done: bool,
}

/// エンジンが自動で進める処理の単位。後に積んだものから順に処理する。
#[derive(Debug, Clone)]
pub(crate) enum Task {
    // 効果の処理の途中（ここでは発動した効果を割り込ませない）
    Steps { ctx: usize, steps: &'static [Step], idx: usize },
    ApplyActs { ctx: usize, targets: Vec<CardId>, acts: &'static [Act] },
    MoveCards { player: u8, cards: Vec<CardId> },
    Place { card: CardId, line: Line, rested: bool, by_effect: bool },
    /// 効果で登場させるラインを選ぶ（raid ならレイドも選べる）。
    AskLine { card: CardId, rested: bool, raid: bool },
    RaidStack { card: CardId, onto: CardId, by_effect: bool },
    RaidEvents { card: CardId, onto: CardId },
    TrashFromStack { card: CardId },
    TrashIfRevealed { card: CardId },
    FireEndOfAttack,
    /// メインフェイズ終了時の処理（手札を全て場外に置く、退場させる）。
    MainEnd,
    /// ターン開始時に、相手が予約した退場と移動を行う（砕蜂）。
    DelayedKo,
    /// レイドしたあとのキャラにBPを足す（1-056 シモン）。
    AddBp { card: CardId, amount: i32 },
    /// 場外に置いた手札の分だけ、相手のキャラを選んだ代わりの支払い（A31）。
    ProtectCost { player: u8, n: u8 },
    // ゲームの流れ（ここに来たら、発動した効果を先に処理する）
    Mulligan { player: u8 },
    SetLife,
    StartPhase,
    EnterMove,
    EnterMain,
    EnterAttack,
    AfterAttack { attacker: CardId },
    /// このキャラのアタック終了時（A24）。
    AttackEnd { attacker: CardId },
    Battle { attacker: CardId, blocker: Option<CardId> },
    Damage { defender: u8, n: u8 },
    TriggerCheck { player: u8 },
    LifeCheck { player: u8 },
    EndPhase,
    NextTurn,
    NextTurnGo,
}

impl Task {
    fn is_flow(&self) -> bool {
        !matches!(
            self,
            Task::Steps { .. }
                | Task::ApplyActs { .. }
                | Task::MoveCards { .. }
                | Task::Place { .. }
                | Task::AskLine { .. }
                | Task::RaidStack { .. }
                | Task::RaidEvents { .. }
                | Task::TrashFromStack { .. }
                | Task::TrashIfRevealed { .. }
                | Task::FireEndOfAttack
                | Task::MainEnd
                | Task::ProtectCost { .. }
                | Task::AddBp { .. }
        )
    }
}

/// エンジンの設定。
#[derive(Debug, Clone)]
pub struct Config {
    /// ターンの終わりで止める（テストで、ターンをまたがないようにする）。
    pub halt_at_turn_end: bool,
    /// 同じカードが手札に複数あるとき、選択肢を1つにまとめる。
    pub dedupe_hand: bool,
    /// この総ターン数を超えたら試合を打ち切る。
    pub max_turns: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config { halt_at_turn_end: false, dedupe_hand: true, max_turns: 60 }
    }
}

/// 盤面全体。
#[derive(Debug, Clone)]
pub struct State {
    pub db: &'static CardDb,
    pub cards: Vec<Inst>,
    pub players: [Player; 2],
    pub active: u8,
    pub first: u8,
    /// 両者合わせた通算のターン数（1から）。
    pub turn: u32,
    pub phase: Phase,
    pub decision: Decision,
    pub winner: Option<u8>,
    pub end_reason: Option<EndReason>,
    pub config: Config,
    pub rng: Rng,
    /// 効果ごとに処理した回数（プレイヤー、効果の id、回数）。
    pub resolved: List<(u8, &'static str, u32)>,
    pub(crate) pending: List<Pending>,
    pub(crate) tasks: List<Task>,
    pub(crate) ctxs: List<Ctx>,
    /// 「同じ名前で1ターン1回」を使った効果（プレイヤー、カード名、効果の id）。
    pub(crate) once_by_name: List<(u8, &'static str, &'static str)>,
    /// 【ターン1】を使った効果（カード、効果の id）。
    pub(crate) once_per_card: List<(CardId, &'static str)>,
    /// この試合のカードに、自分の場のほかのカードにも及ぶ常に働く効果（081）があるか。無ければその確認を省く（速さのため）。
    pub(crate) scoped_in_game: bool,
    /// 「元々のBPよりBPが低い」を数えている途中（お互いのその条件が相手のBPを見合って回り続けないよう、途中は満たさないとみなす）。
    pub(crate) weak_guard: std::cell::Cell<bool>,
    /// この試合のカードに、フロントLでもエナジーを発生させうるものがあるか。
    pub(crate) front_gen_in_game: bool,
}

impl State {
    /// 空の盤面を作る。
    pub fn empty(db: &'static CardDb, config: Config, seed: u64) -> State {
        State {
            db,
            cards: Vec::new(),
            players: [Player::default(), Player::default()],
            active: 0,
            first: 0,
            turn: 1,
            phase: Phase::Start,
            decision: Decision::None,
            winner: None,
            end_reason: None,
            config,
            rng: Rng::new(seed),
            resolved: List::new(),
            pending: List::new(),
            tasks: List::new(),
            ctxs: List::new(),
            once_by_name: List::new(),
            once_per_card: List::new(),
            scoped_in_game: false,
            weak_guard: std::cell::Cell::new(false),
            front_gen_in_game: false,
        }
    }

    /// カードを1枚作って、指定の場所に置く。山札では一番上に置く。
    pub fn add_card(&mut self, no: &str, owner: u8, area: Area) -> CardId {
        let def = self.db.get(no).unwrap_or_else(|| panic!("カード {no} が cards.json にありません"));
        let id = self.cards.len() as CardId;
        self.scoped_in_game |= def.has_scoped_statics;
        self.front_gen_in_game |= def.has_scoped_statics || def.has_gen_in_front;
        self.cards.push(Inst {
            def,
            owner,
            area: Area::Stack,
            rested: false,
            frozen: false,
            under: List::new(),
            bp_mod: 0,
            grants: List::new(),
            face_down: false,
            by_effect: false,
            move_lock: None,
            left_with_face_down: false,
            known_in_deck: false,
            public_in_deck: false,
            bp_long: 0,
            bp_long_until: 0,
            discarded_by: None,
            left_raid_base: None,
            played_turn: 0,
            silenced: None,
            blocks: 0,
            rested_by_own: false,
            long_grants: Vec::new(),
        });
        self.put(id, area);
        self.cards[id as usize].known_in_deck = false;
        self.cards[id as usize].public_in_deck = false;
        id
    }

    /// 新しい試合を始める。`decks` は両者のカード番号の並び（50枚）。
    pub fn new_game(decks: [&[String]; 2], first: u8, config: Config, seed: u64) -> State {
        let mut s = State::empty(crate::db::card_db(), config, seed);
        for (p, deck) in decks.iter().enumerate() {
            s.players[p].deck_key = crate::db::deck_key(deck);
            for no in deck.iter() {
                s.add_card(no, p as u8, Area::Deck);
            }
            let mut d = std::mem::take(&mut s.players[p].deck);
            s.rng.shuffle(&mut d);
            s.players[p].deck = d;
            s.forget_deck_order(p as u8);
        }
        s.first = first;
        s.active = first;
        for p in 0..2 {
            s.draw(p, 7);
        }
        s.tasks.push(Task::StartPhase);
        s.tasks.push(Task::SetLife);
        s.tasks.push(Task::Mulligan { player: 1 - first });
        s.tasks.push(Task::Mulligan { player: first });
        s.run();
        s
    }

    /// 盤面を作り終えたあと、指定のフェイズから始める（テスト用）。
    pub fn start_at(&mut self, phase: Phase) {
        self.tasks.push(match phase {
            Phase::Start => Task::StartPhase,
            Phase::Move => Task::EnterMove,
            Phase::Main => Task::EnterMain,
            Phase::Attack => Task::EnterAttack,
            Phase::End => Task::EndPhase,
        });
        self.run();
    }

    /// 1手進める。選べない行動を渡したときはエラーを返し、盤面は変えない。
    pub fn step(&mut self, action: &Action) -> Result<(), String> {
        if !self.legal_actions().contains(action) {
            return Err(format!("{action:?} は今は選べません（場面: {}）", self.decision.kind()));
        }
        self.apply(action);
        self.run();
        Ok(())
    }

    /// 1手進める（選べるかどうかは確かめない。速さが要る自己対戦用）。
    pub fn step_unchecked(&mut self, action: &Action) {
        self.apply(action);
        self.run();
    }

    pub fn is_over(&self) -> bool {
        matches!(self.decision, Decision::GameOver)
    }

    /// 効果 `ability` を、`player` がこれまでに処理した回数。
    pub fn resolved_count(&self, player: u8, ability: &str) -> u32 {
        self.resolved.iter().filter(|r| r.0 == player && r.1 == ability).map(|r| r.2).sum()
    }
}

impl State {
    /// 盤面が壊れていないかを確かめる（ランダム対戦のテスト用）。
    pub fn check_invariants(&self) -> Result<(), String> {
        let mut seen = vec![0u8; self.cards.len()];
        for (pi, p) in self.players.iter().enumerate() {
            let lists: [(&Vec<CardId>, Area); 10] = [
                (&p.hand, Area::Hand),
                (&p.front, Area::Front),
                (&p.energy, Area::Energy),
                (&p.deck, Area::Deck),
                (&p.life, Area::Life),
                (&p.trash, Area::Trash),
                (&p.removed, Area::Removed),
                (&p.revealed, Area::Revealed),
                (&p.looking, Area::Looking),
                (&p.stack, Area::Stack),
            ];
            for (list, area) in lists {
                for &id in list {
                    let c = &self.cards[id as usize];
                    if c.area != area || c.owner as usize != pi {
                        return Err(format!("カード{id} の場所が合いません（{:?} / {area:?}）", c.area));
                    }
                    seen[id as usize] += 1;
                    for &u in &c.under {
                        if self.cards[u as usize].area != Area::Under {
                            return Err(format!("カード{u} は下に重なっているはず"));
                        }
                        seen[u as usize] += 1;
                    }
                }
            }
            if p.front.len() > LINE_MAX || p.energy.len() > LINE_MAX {
                return Err(format!("プレイヤー{pi} のラインが5枚以上"));
            }
            if p.ap_active > p.ap_total || p.ap_total > 3 {
                return Err(format!("プレイヤー{pi} のAPが {}/{}", p.ap_active, p.ap_total));
            }
        }
        if let Some(id) = seen.iter().position(|&n| n != 1) {
            return Err(format!("カード{id} が {} か所にあります", seen[id]));
        }
        Ok(())
    }
}
