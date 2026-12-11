//! カード効果データ（DSL）の型。書き方の説明は docs/dsl.md。
//!
//! どの型にも `deny_unknown_fields` を付けている。
//! JSONに知らない項目名（書き間違い）があると、読み込みの時点でエラーになる。

use serde::{Deserialize, Serialize};

/// cards.json 全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardFile {
    pub schema: String,
    pub note: Option<String>,
    pub cards: Vec<Card>,
}

/// カード1枚。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Card {
    pub no: String,
    pub name: String,
    #[serde(rename = "type")]
    pub card_type: CardType,
    pub color: Color,
    /// 必要エナジーの数（0エナは0）。
    pub req: u8,
    /// 消費AP。
    pub ap: u8,
    /// 印刷されたBP。イベントには無い。
    pub bp: Option<u32>,
    /// 印刷された発生エナジーの数（条件付きの+分は含めない）。
    pub gen: Option<u8>,
    pub raid: Option<RaidSpec>,
    pub use_condition: Option<Condition>,
    pub abilities: Vec<Ability>,
    pub trigger: Trigger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CardType {
    Character,
    Event,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Color {
    Yellow,
    Red,
    Blue,
    Green,
    Purple,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaidSpec {
    /// 重ねる先のカード名。
    pub onto: String,
}

/// 効果1つ。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Ability {
    pub id: String,
    /// 【レイド】の枠の中の効果（レイドしていないと無効）。
    #[serde(default)]
    pub raid_only: bool,
    pub when: When,
    pub condition: Option<Condition>,
    pub limit: Option<Limit>,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub statics: Vec<Static>,
    /// 常に働く効果が、このカード以外に及ぶときの範囲。
    pub scope: Option<Target>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct When {
    pub event: Event,
    /// ON_MOVED の移動元・移動先。
    pub from: Option<Line>,
    pub to: Option<Line>,
    /// ほかにも働くタイミング（ST110 の【登場時】【退場時】）。
    #[serde(default)]
    pub also_on: Vec<Event>,
    /// 【起動メイン】の支払い。
    #[serde(default)]
    pub costs: Vec<Cost>,
    /// CONTINUOUS が働く場所（HAND なら手札にある間）。
    pub zone: Option<Zone>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Event {
    OnPlay,
    OnKo,
    OnAttack,
    OnMoved,
    OnRaidedUpon,
    EndOfOwnAttackPhase,
    ActivateMain,
    Continuous,
    EventUse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Line {
    Front,
    Energy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Zone {
    Hand,
    Front,
    Energy,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, tag = "cost", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Cost {
    RestSelf,
    Discard { count: u8 },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Limit {
    /// 同じ名前のカード全体で1ターン1回。
    #[serde(default)]
    pub once_per_turn_by_name: bool,
}

/// 条件。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Condition {
    All { of: Vec<Condition> },
    SelfInZone { zone: Line },
    SelfActive,
    MyTurn,
    OwnFieldHasName { name: String },
    OwnLifeAtMost { count: u8 },
    OppFrontRestedAtMost { count: u8 },
    #[serde(rename_all = "camelCase")]
    LastUsedFromHand { name: String, req_min: Option<u8> },
    UsedJustBeforeThis { name: String },
}

/// 処理の実行条件（`if`）。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepIf {
    /// 前の処理の id。
    pub step: Option<String>,
    /// その処理で選んだ枚数の下限。
    pub picked: Option<u8>,
    /// その処理を実行したか。
    pub done: Option<bool>,
    /// 条件。
    pub cond: Option<Condition>,
}

/// 処理1つ。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, tag = "op", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Step {
    Draw {
        count: u8,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    Discard {
        count: u8,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    LookTop {
        id: Option<String>,
        count: u8,
        pick: Pick,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    #[serde(rename_all = "camelCase")]
    ActOn {
        target: Target,
        #[serde(rename = "do")]
        acts: Vec<Act>,
        instead_if: Option<InsteadIf>,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    ActivateAp {
        min: u8,
        max: u8,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    MassMove,
    PlayFromHand {
        min: u8,
        max: u8,
        state: CardState,
        filter: Filter,
    },
    May {
        id: String,
        steps: Vec<Step>,
    },
    GrantPlayer {
        on: PlayerEvent,
        steps: Vec<Step>,
    },
    DeckTopToLife {
        count: u8,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    TriggerRaid,
    AddThisToHand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PlayerEvent {
    OwnCharacterRaids,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CardState {
    Active,
    Rest,
}

/// LOOK_TOP で手札に加えるカードの選び方。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub min: u8,
    pub max: u8,
    pub filter: Filter,
}

/// 対象の選び方。
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Target {
    /// このカード自身。
    #[serde(rename = "self", default)]
    pub this: bool,
    /// 効果のきっかけになったカード。
    #[serde(default)]
    pub event_card: bool,
    pub side: Option<Side>,
    #[serde(default)]
    pub zones: Vec<Line>,
    pub min: Option<u8>,
    pub max: Option<u8>,
    /// 選ばずに、当てはまるカードすべて。
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub exclude_self: bool,
    #[serde(default)]
    pub filter: Filter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Side {
    Own,
    Opp,
}

/// 絞り込み。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Filter {
    #[serde(rename = "type")]
    pub card_type: Option<CardType>,
    pub name: Option<String>,
    pub color: Option<Color>,
    pub bp_min: Option<u32>,
    pub bp_max: Option<u32>,
    pub req_max: Option<u8>,
    pub ap_eq: Option<u8>,
    pub has_raid: Option<bool>,
    pub raided: Option<bool>,
    pub keyword: Option<Keyword>,
}

/// ACT_ON で対象に行う動作。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, tag = "act", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Act {
    Activate,
    Rest,
    Freeze,
    Ko,
    MoveLine,
    Bp { amount: i32 },
    Grant {
        #[serde(rename = "static")]
        effect: Static,
    },
}

/// 条件を満たすとき、代わりに行える動作（031）。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsteadIf {
    pub cond: Condition,
    /// true なら「代えてもよい」。
    #[serde(default)]
    pub optional: bool,
    #[serde(rename = "do")]
    pub acts: Vec<Act>,
}

/// 常に働く効果。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Static {
    Bp { amount: i32 },
    GenEnergy { amount: u8 },
    Keyword { keyword: Keyword, value: Option<u8> },
    UnblockableBy { filter: Filter },
    Untargetable { by: Untargetable },
    #[serde(rename_all = "camelCase")]
    ApCost { amount: i8, amount_if_that_raided: Option<i8> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Keyword {
    Step,
    Impact,
    ImpactNullify,
    Damage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Untargetable {
    OppCharacterEffects,
}

/// トリガー。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub kind: TriggerKind,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TriggerKind {
    None,
    Active,
    Draw,
    Get,
    Raid,
    Color,
    Special,
    Final,
}

impl TriggerKind {
    /// デッキに合計4枚までしか入れられない「特別なトリガー」か（公式Q&A Q7）。
    pub fn is_special_limited(self) -> bool {
        matches!(self, TriggerKind::Special | TriggerKind::Color | TriggerKind::Final)
    }
}
