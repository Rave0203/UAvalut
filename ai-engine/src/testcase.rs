//! 効果確認用テストケースの型。書き方の説明は docs/testcases.md。

use serde::Deserialize;

use crate::card::{CardState, Static};

/// テストケースのファイル1つ。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseFile {
    pub cases: Vec<Case>,
}

/// ケース1件。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub title: String,
    pub source: Vec<String>,
    pub setup: Setup,
    pub actions: Vec<CaseAction>,
    pub expect: Vec<Expect>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub active: u8,
    pub phase: Phase,
    pub players: [PlayerSetup; 2],
}

/// フェイズ。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Phase {
    Start,
    Move,
    Main,
    Attack,
    End,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlayerSetup {
    #[serde(default)]
    pub hand: Vec<CardSetup>,
    #[serde(default)]
    pub front: Vec<CardSetup>,
    #[serde(default)]
    pub energy: Vec<CardSetup>,
    #[serde(default)]
    pub deck: Vec<CardSetup>,
    #[serde(default)]
    pub life: Vec<CardSetup>,
    #[serde(default)]
    pub trash: Vec<CardSetup>,
    #[serde(default)]
    pub removed: Vec<CardSetup>,
    pub life_fill: Option<u8>,
    pub deck_fill: Option<u8>,
    pub ap: Option<ApSetup>,
}

impl PlayerSetup {
    /// すべてのゾーンのカードを順に返す。
    pub fn all_cards(&self) -> impl Iterator<Item = &CardSetup> {
        self.hand
            .iter()
            .chain(&self.front)
            .chain(&self.energy)
            .chain(&self.deck)
            .chain(&self.life)
            .chain(&self.trash)
            .chain(&self.removed)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApSetup {
    pub total: u8,
    pub active: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CardSetup {
    pub card: String,
    #[serde(rename = "as")]
    pub alias: Option<String>,
    pub state: Option<CardState>,
    pub raided_on: Option<String>,
    #[serde(default)]
    pub grant: Vec<Static>,
}

/// 操作1つ。`do` の値ごとに使う項目が違うので、項目はすべて省略できる形にしている。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseAction {
    pub player: Option<u8>,
    #[serde(rename = "do")]
    pub kind: String,
    pub card: Option<String>,
    pub line: Option<String>,
    pub onto: Option<String>,
    pub index: Option<u8>,
    pub mode: Option<String>,
    pub pending: Option<String>,
}

/// 操作の種類として使える名前（docs/actions-and-log.md と同じ）。
pub const ACTION_KINDS: &[&str] = &[
    "Mulligan", "ExtraDraw", "ToggleMove", "ConfirmMoves", "Play", "Raid", "UseEvent", "Activate",
    "EndMain", "Attack", "EndAttack", "Block", "NoBlock", "Select", "DoneSelecting",
    "ChooseOption", "Yes", "No", "Resolve", "UseTrigger", "SkipTrigger", "Remove", "PutBottom",
    "PickLife",
];

/// 確かめること1つ。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub check: String,
    pub player: Option<u8>,
    pub card: Option<String>,
    pub zone: Option<String>,
    pub color: Option<String>,
    pub ability: Option<String>,
    pub action: Option<CaseAction>,
    pub then: Option<Box<Expect>>,
    pub eq: Option<serde_json::Value>,
}

/// `check` として使える名前（docs/testcases.md と同じ）。
pub const CHECK_KINDS: &[&str] = &[
    "zone", "count", "state", "bp", "raided", "energy", "apActive", "apCostInHand",
    "lastUsedFromHand", "legal", "canSelect", "decision", "phase", "gameOver", "afterRest",
    "resolvedCount",
];
