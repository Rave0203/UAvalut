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
    /// カードプール（作品×色）ごとのカード番号すべて（data/pools/ のファイルだけが持つ）。
    #[serde(default)]
    pub pools: std::collections::BTreeMap<String, Vec<String>>,
    pub cards: Vec<Card>,
}

/// カードデータのファイル: デッキのカードの data/cards.json と、カードプールの残りの data/pools/*.json（名前の順）。
pub fn card_files() -> Vec<std::path::PathBuf> {
    let dir = crate::engine_dir().join("data");
    let mut files = vec![dir.join("cards.json")];
    if let Ok(rd) = std::fs::read_dir(dir.join("pools")) {
        let mut pools: Vec<_> =
            rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        pools.sort();
        files.extend(pools);
    }
    files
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
    /// 別の名前としても扱う（〈羽川 翼〉としても扱う。A19）。
    #[serde(default)]
    pub aliases: Vec<String>,
    /// 全ての場所でイベントカードとしても扱う（パック。A20）。
    #[serde(default)]
    pub also_event: bool,
    /// 特徴（［大グレン団］など）。
    #[serde(default)]
    pub traits: Vec<String>,
    pub use_condition: Option<Condition>,
    /// 同じ効果の再録カードの番号（UA59ST/UPD-1-099 など）。デッキではどちらの番号でも使える。
    #[serde(default)]
    pub reprints: Vec<String>,
    /// 手札から使ったとき、アクティブで場に登場する（霊王宮、4ヨーコ）。
    #[serde(default)]
    pub enters_active: bool,
    /// 自分の場かレイド元にこの名前があるとこのカードは登場できず、このカードが場にあるとこの名前は登場できない（ニアとカミナ）。
    pub excludes: Option<String>,
    pub abilities: Vec<Ability>,
    pub trigger: Trigger,
    /// 自分の場のほかのカードにも及ぶ「常に働く効果」（scope 付き）を持つか。読み込んだあとに db.rs が決める。
    #[serde(skip)]
    pub has_scoped_statics: bool,
    /// 自分の効果で「フロントLでもエナジーを発生させる」を持ちうるか。読み込んだあとに db.rs が決める。
    #[serde(skip)]
    pub has_gen_in_front: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CardType {
    Character,
    Event,
    /// フィールド。エナジーLにレストで登場し、キャラとしては扱わない（A16）。
    Field,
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
#[serde(rename_all = "camelCase")]
pub struct RaidSpec {
    /// 重ねる先のカード名。
    pub onto: String,
    /// ほかにも重ねられる名前（〈シモン〉/〈カミナ〉）。
    #[serde(default)]
    pub also_onto: Vec<String>,
    /// 自分の場かレイド元に、この名前がすべてあるときだけレイドできる（グレンラガン）。
    #[serde(default)]
    pub needs_all: Vec<String>,
    /// この名前のレイド状態のキャラの一番上を裏向きでレイド元の下に置き、そのレイド元にもレイドできる（Q2396）。
    #[serde(default)]
    pub flip_onto: Vec<String>,
}

impl RaidSpec {
    /// `name` に重ねられるか。
    pub fn can_onto(&self, name: &str) -> bool {
        self.onto == name || self.also_onto.iter().any(|n| n == name)
    }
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
    /// ON_DISCARDED_FROM_HAND で、自分のこの色のカードの効果で場外に置かれたときだけ（016 ハルウララ）。
    pub by_color: Option<Color>,
    /// ON_ALLY_BATTLE_WIN で、アタックしたキャラの絞り込み。
    pub ally: Option<Filter>,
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
    /// 場を離れた時（退場以外も含む）。
    OnLeave,
    /// このキャラがアタックしてバトルに勝利した時（A23）。
    OnBattleWin,
    /// このキャラのアタック終了時（A24）。
    OnAttackEnd,
    /// 【ブロック時】。
    OnBlock,
    /// このカードが手札から場外に置かれた時（017 ハルウララ）。
    OnDiscardedFromHand,
    /// このキャラのアタックがブロックされなかった時（相手がブロックしないと決めたあと。Q2285）。
    OnUnblocked,
    /// このキャラのアタックがブロックされた時（Q1627）。
    OnBlocked,
    /// このキャラがブロックしてバトルに勝利した時（2-017）。
    OnBlockWin,
    /// 自分の場の他のキャラ（`ally` に合うもの）がアタックしてバトルに勝利した時（1-105）。
    OnAllyBattleWin,
    /// 自分のキャラがアタックしてバトルに敗北したアタック終了時（Q1625・Q2469）。
    OnAllyAttackEndLost,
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
    /// 場外（【起動メイン】【場外にある場合】）。
    Trash,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, tag = "cost", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Cost {
    RestSelf,
    Discard {
        count: u8,
        #[serde(default)]
        filter: Filter,
    },
    /// APを払う。
    PayAp { amount: u8 },
    /// このカードを退場させる。
    KoSelf,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Limit {
    /// 同じ名前のカード全体で1ターン1回。
    #[serde(default)]
    pub once_per_turn_by_name: bool,
    /// 【ターン1】（カード1枚ごとに1ターン1回）。
    #[serde(default)]
    pub once_per_turn: bool,
}

/// 条件。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Condition {
    All { of: Vec<Condition> },
    Any { of: Vec<Condition> },
    Not { cond: Box<Condition> },
    SelfInZone { zone: Line },
    SelfActive,
    MyTurn,
    /// 自分の場に `name` がある。`line` があればそのラインだけ。`includeUnder` ならレイド元も見る。
    #[serde(rename_all = "camelCase")]
    OwnFieldHasName {
        name: String,
        line: Option<Line>,
        #[serde(default)]
        include_under: bool,
    },
    /// 自分の場外のイベントカード（パックを含む）が `count` 枚以上。
    EventsInTrashAtLeast { count: u8 },
    /// このターンに自分がイベントカードを使った（パックを手札から出したときも含む）。
    UsedEventThisTurn,
    /// このターンに自分の `color` のカードの効果でAPを払った。
    PaidApByEffect { color: Color },
    /// このターンに自分のキャラがレイドした。
    RaidedThisTurn,
    /// このターンに自分の `name` が退場した。
    KoThisTurn { name: String },
    /// このカードの下に裏向きのカードがある（場を離れたあとは、離れる直前の状態）。
    SelfHasFaceDown,
    /// 効果のきっかけになったカード（レイドしたキャラ）の下に裏向きのカードがある。
    EventCardHasFaceDown,
    /// このキャラは自分の効果で登場した。
    SelfPlayedByEffect,
    /// 自分の場（フロントLとエナジーL）にカードが1枚もない。
    OwnFieldEmpty,
    /// 自分のフロントLに `name` 以外のキャラがいない。
    OwnFrontOnlyName { name: String },
    /// 自分のリムーブエリアに `name` がある。
    RemovedHasName { name: String },
    /// 自分の場外に `name` がある。
    TrashHasName { name: String },
    /// このターンに、ほかの `name` をAPを払わずに手札から使った。
    UsedFromHandWithoutAp { name: String },
    /// このターンに自分の `name` の効果で山札のカードを手札に加えた。
    DeckToHandBy { name: String },
    OwnLifeAtMost { count: u8 },
    OppFrontRestedAtMost { count: u8 },
    #[serde(rename_all = "camelCase")]
    LastUsedFromHand { name: String, req_min: Option<u8> },
    UsedJustBeforeThis { name: String },
    /// 自分の手札が `count` 枚以下。
    HandAtMost { count: u8 },
    /// 自分の手札の枚数が相手より `by` 枚以上少ない。
    HandFewerThanOpp { by: u8 },
    /// このターン中に、自分の効果で自分の手札を `count` 枚以上場外に置いている（コストも含む。Q709・Q1032）。
    DiscardedByEffectAtLeast { count: u8 },
    /// 自分のエナジーが `count` 以上（`color` を省くと色を問わない合計）。
    EnergyAtLeast { count: u8, color: Option<Color> },
    /// 自分の場（`line` を省くと両方のライン）で `filter` に合うキャラが `count` 枚以上。`excludeSelf` ならこのカードを数えない。
    #[serde(rename_all = "camelCase")]
    OwnCountAtLeast {
        count: u8,
        line: Option<Line>,
        #[serde(default)]
        filter: Filter,
        #[serde(default)]
        exclude_self: bool,
    },
    /// このキャラはこのターンに登場した（レイドも含む）。
    SelfPlayedThisTurn,
    /// このターンで最初の自分のキャラのアタック（【アタック時】の中で見る）。
    FirstAttackThisTurn,
    /// 自分の山札が `count` 枚以下。
    DeckAtMost { count: u8 },
    /// 相手のフロントLに、元々のBPより今のBPが低いキャラが `count` 枚以上ある。
    OppWeakenedAtLeast { count: u8 },
    /// 相手の場（フロントLとエナジーL）に、どれかの色のカードがある。
    OppFieldHasColor { colors: Vec<Color> },
    /// 自分のリムーブエリアのカードが `count` 枚以上。`trait` があればその特徴のカードだけ、`distinct` なら異なるカード名の数。
    RemovedAtLeast {
        count: u8,
        #[serde(rename = "trait")]
        trait_: Option<String>,
        #[serde(default)]
        distinct: bool,
    },
    /// 自分の場（`line` を省くとフロントLとエナジーL）のキャラが全て `filter` に合う（「自分の場にあるキャラが全て〈レム〉」）。
    OwnCharsAll { filter: Filter, line: Option<Line> },
    /// このターン中に、このカード以外の自分のキャラがバトルに敗北している（2-008）。
    OtherLostBattleThisTurn,
    /// このターン中に、このキャラが自分の効果でアクティブからレストになったことがある（2エミリア）。
    SelfRestedByOwnEffect,
    /// このターン中に、自分が山札からキャラを登場させるかレイドさせている（3ベアトリス）。
    PlayedFromDeckThisTurn,
}

/// 処理の実行条件（`if`）。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepIf {
    /// 前の処理の id。
    pub step: Option<String>,
    /// その処理で選んだ枚数の下限。
    pub picked: Option<u8>,
    /// その処理で選んだ枚数の上限（0 なら「選ばなかった場合」）。
    #[serde(rename = "pickedMax")]
    pub picked_max: Option<u8>,
    /// その処理を実行したか。
    pub done: Option<bool>,
    /// 条件。
    pub cond: Option<Condition>,
    /// その処理で選ばれなかった（場外などへ置いた）カードに、これに合うものがある。
    #[serde(rename = "restAny")]
    pub rest_any: Option<Filter>,
    /// その処理で選んだ・公開したカードの必要エナジーの合計が、この数以上（030）。
    #[serde(rename = "reqSumMin")]
    pub req_sum_min: Option<u32>,
    /// その処理で選んだカードに、これに合うものがある（徽章）。
    #[serde(rename = "pickedAny")]
    pub picked_any: Option<Filter>,
}

/// 処理1つ。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, tag = "op", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Step {
    Draw {
        count: u8,
        /// 前の処理で選んだ・置いた1枚につき count 枚引く。
        #[serde(rename = "perStep")]
        per_step: Option<String>,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    Discard {
        /// 場外に置いたカードを、あとの処理で使うための名前。
        id: Option<String>,
        count: u8,
        /// 「1～2枚」のように枚数を選べるときの下限（省くと count 枚ちょうど）。
        min: Option<u8>,
        /// 手札が count 枚に足りなければ1枚も置かない（「2枚場外に置いてもよい。そうした場合」）。
        #[serde(default)]
        exact: bool,
        /// 手札のうち、これに合うカードだけを置ける。
        filter: Option<Filter>,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    #[serde(rename_all = "camelCase")]
    LookTop {
        id: Option<String>,
        count: u8,
        /// 見る枚数を増やす（自分の場の〈羽川 翼〉2枚につき1枚）。
        count_plus: Option<CountPer>,
        pick: Pick,
        /// 選ばなかったカードの行き先（省略すると山札の下）。
        #[serde(default)]
        rest: RestTo,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    #[serde(rename_all = "camelCase")]
    ActOn {
        /// 選んだカードを、あとの処理（`target.fromStep`）で使うための名前。
        id: Option<String>,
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
    #[serde(rename_all = "camelCase")]
    PlayFromHand {
        min: u8,
        max: u8,
        state: CardState,
        filter: Filter,
        /// 「必要エナジーを満たし」と書かれている。
        #[serde(default)]
        req_met: bool,
        /// レイドさせてもよい。
        #[serde(default)]
        allow_raid: bool,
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
    /// 条件を満たすときだけ、まとめて行う。
    Group {
        #[serde(rename = "if")]
        when: StepIf,
        steps: Vec<Step>,
    },
    /// 山札の上から min〜max 枚を場外に置く（数を選ぶ）。
    Mill { id: Option<String>, min: u8, max: u8 },
    /// 手札や場外からカードを選んで、手札に加えるか登場させる。
    Fetch {
        id: Option<String>,
        from: Vec<FromZone>,
        filter: Filter,
        min: u8,
        max: u8,
        to: Dest,
        /// この処理で場外に置いたカードの中からだけ選ぶ。
        #[serde(rename = "fromStep")]
        from_step: Option<String>,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    /// APを払ってもよい。払ったら steps を行う。
    MayPayAp { id: String, amount: u8, steps: Vec<Step> },
    /// 以下から1つ（max なら max 個まで。同じものは選べない）選ぶ。選んだものは上から順に行う（A28）。
    #[serde(rename_all = "camelCase")]
    Choose {
        options: Vec<ChoiceOption>,
        #[serde(default = "one")]
        max: u8,
        /// 条件を満たすと、選べる数がこの数になる（1-061 ニア）。
        max_if: Option<MaxIf>,
        /// 選べる数を、自分の場のこの特徴のカードの枚数にする（大グレン団ガンメン）。
        max_per_own_trait: Option<String>,
    },
    /// 手札から filter に合うカードを1枚、このキャラにレイドさせてもよい。レイドしたキャラはこのターン BP+bp（1-056 シモン）。
    /// このターンにレイドしたキャラと同じカード名のカードは選べない（Q2291）。
    RaidOntoSelf { filter: Filter, bp: i32 },
    /// 手札を count 枚、山札の上に置く。
    HandToDeckTop { id: Option<String>, count: u8 },
    /// 相手が自分の手札を count 枚場外に置く。
    OppDiscard { count: u8 },
    /// 場外のカードを min〜max 枚リムーブエリアに置く（max を省くと望む枚数）。
    TrashToRemoved { id: Option<String>, min: u8, max: Option<u8>, filter: Option<Filter> },
    /// 必要エナジーの数を1つ指定し、山札の上から count 枚（省くと1枚）公開する。同じ数のカードを1枚手札に加え、
    /// 残りは rest（省くと山札の上）へ。`optional` なら加えなくてもよい（A30・1-060・2-060）。
    DeclareReveal {
        id: Option<String>,
        #[serde(default = "one")]
        count: u8,
        #[serde(default)]
        optional: bool,
        #[serde(default)]
        rest: DeclareRest,
    },
    /// 手札から min〜max 枚（filter に合うもの）をリムーブエリアに置く（max を省くと望む枚数）。
    HandToRemoved {
        id: Option<String>,
        min: u8,
        max: Option<u8>,
        filter: Option<Filter>,
        #[serde(rename = "if")]
        when: Option<StepIf>,
    },
    /// 場外にあるこのカードを、リムーブエリアに置く（4-056）。
    ThisToRemoved,
    /// 前の処理（fromStep）で手札に戻したキャラの【退場時】を発動する（1-046。Q1644）。
    #[serde(rename_all = "camelCase")]
    FireKoOf { from_step: String },
    /// 山札の上から count 枚を裏向きでこのキャラの下に置く（1-105）。
    DeckTopUnderFaceDown { count: u8 },
    /// 前の処理で選んだ相手のキャラを、次の相手のターン開始時に退場させ、このキャラをレストにしエナジーLに移動させる（砕蜂）。
    #[serde(rename_all = "camelCase")]
    DelayedKoRetreat { from_step: String },
    /// 山札の上を1枚公開して手札に加える。それが filter に合い必要エナジーを満たすなら、
    /// 代わりにレストで登場させるかレイドさせてもよい。
    RevealTopPlay { filter: Filter },
    /// このターンのアタックフェイズ開始時に、APカードを count 枚アクティブにする。
    AtAttackStartActivateAp { count: u8 },
    /// このターン中、プレイヤーが得る効果。
    PlayerEffect { effect: PlayerEffect },
    /// このキャラの一番上のカードを、filter に合う自分のフロントLのキャラにレイドさせる（4レイドブラック羽川）。
    TransferTop { filter: Filter },
    /// このキャラをフロントLにレストで登場させ、その処理で場外に置いたカードを裏向きで下に置く（3スバル）。
    #[serde(rename_all = "camelCase")]
    ReenterWithFaceDown { from_step: String },
    /// 山札の上から count 枚を公開し、山札の下に置く（030。合計は `if.reqSumMin` で見る）。
    RevealTopToBottom { id: Option<String>, count: u8 },
    /// 場外にあるこのカードを、自分の `line`（省くとラインを選ぶ）に `state` で登場させる（017）。
    PlayThis { line: Option<Line>, state: CardState },
    /// 場外にあるこのカードを、山札の上に置く（102）。
    ThisToDeckTop,
    /// このキャラのレイド元（場を離れる直前に一番下にあった表向きのカード）が場外にあれば、自分の場に `state` で登場させる（081）。
    PlayRaidBase { state: CardState },
}

fn one() -> u8 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaxIf {
    pub cond: Condition,
    pub max: u8,
}

/// DECLARE_REVEAL で手札に加えなかったカードの行き先。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeclareRest {
    #[default]
    Top,
    Trash,
}

/// 選択肢1つ。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChoiceOption {
    pub steps: Vec<Step>,
    /// 同じ名前のカード全体で1ターン1回だけ選べる（効果の id）。
    pub once_by_name: Option<String>,
}

/// 見る枚数を増やす数え方。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountPer {
    /// 自分の場のこの名前のカード
    pub name: String,
    /// この枚数につき1枚
    pub per: u8,
}

/// LOOK_TOP で選ばなかったカードの行き先。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RestTo {
    #[default]
    Bottom,
    /// 望む順で山札の上へ。
    Top,
    Trash,
    /// 見ているまま残す（次の LOOK_TOP の count 0 で、残りから選ぶ。技術開発局・霊王宮）。
    Keep,
}

/// カードを探す場所。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FromZone {
    Hand,
    Trash,
}

/// カードの行き先。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Dest {
    #[default]
    Hand,
    Trash,
    /// 山札の上（選んだ順。最後に選んだカードが一番上）。
    Top,
    /// フロントLにアクティブで登場。
    FrontActive,
    /// フロントLにレストで登場。
    FrontRest,
    /// エナジーLにレストで登場。
    EnergyRest,
    /// 自分の場（ラインを選ぶ）にレストで登場。
    FieldRest,
    /// 自分の場（ラインを選ぶ）にアクティブで登場。
    FieldActive,
    /// 自分の場（ラインを選ぶ）にアクティブで登場させるか、レイドさせる（097）。
    FieldActiveOrRaid,
}

/// このターン中、プレイヤーが得る効果。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PlayerEffect {
    /// 次に手札から使う filter に合うカードの消費APを減らす（A26）。
    #[serde(rename_all = "camelCase")]
    NextApDown {
        filter: Filter,
        amount: u8,
        /// 手札からレイドするときだけ（俺を誰だと思っていやがる!!）。
        #[serde(default)]
        raid_only: bool,
        /// 効果を処理した時点の自分の場外のイベントカードこの枚数につき、filter の reqMax を1上げる（3エミリア。Q2404）。
        req_max_per_trash_events: Option<u8>,
    },
    /// 次に手札から使う filter に合うカードの必要エナジーを減らす。
    NextReqDown { filter: Filter, amount: u8 },
    /// 自分のAPカードは効果でアクティブにならない。
    NoApByEffect,
    /// 自分の場の name を相手が効果で選ぶ際、相手は追加で手札を1枚場外に置かないと選べない（A31）。
    ProtectName { name: String },
    /// このターン、合計 count 回までしかアタックできない。
    AttackLimit { count: u8 },
    /// このターンのメインフェイズ終了時、自分の手札を全て場外に置く（026）。
    DiscardHandAtMainEnd,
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
    /// 選んだカードの行き先（省略すると手札）。
    #[serde(default)]
    pub to: Dest,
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
    /// 前の処理（ACT_ON の id）で選んだカード。
    pub from_step: Option<String>,
    /// BPの上限を、条件や枚数で引き上げる。
    pub bp_max_up: Option<BpMaxUp>,
}

/// 対象のBPの上限の引き上げ。
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BpMaxUp {
    /// 条件を満たす中で一番大きい値にする。
    #[serde(default)]
    pub cases: Vec<BpMaxCase>,
    /// 自分の場のこの名前1枚につき、上限を amount 上げる。
    pub per_own_name: Option<PerName>,
    /// 前の処理で選んだ・置いた1枚につき、上限を amount 上げる。
    pub per_step: Option<PerStep>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerStep {
    pub step: String,
    pub amount: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerName {
    pub name: String,
    pub amount: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BpMaxCase {
    pub cond: Condition,
    pub value: u32,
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
    /// どれかの名前（〈A〉か〈B〉）。
    #[serde(default)]
    pub names: Vec<String>,
    /// どれかの種類（イベントかフィールド）。
    #[serde(default)]
    pub types: Vec<CardType>,
    #[serde(rename = "trait")]
    pub trait_: Option<String>,
    pub req_min: Option<u8>,
    /// このターンまだアタックしていない。
    pub not_attacked: Option<bool>,
    /// レスト状態か（false ならアクティブ）。
    pub rested: Option<bool>,
    /// 元々の発生エナジー（印刷された数）がこの値（081）。
    pub gen_eq: Option<u8>,
    /// カード名か、レイド元のカード名がこの名前（「〈シモン〉かレイド元が〈シモン〉のキャラ」）。
    pub name_or_base: Option<String>,
    /// 特徴を持たない（true）か、持つ（false）。
    pub no_trait: Option<bool>,
    /// どれかに合う（〔〈A〉か〈B〉か［特徴：C］〕）。
    #[serde(default)]
    pub any: Vec<Filter>,
    /// 必要エナジーの上限 req_max を、自分のリムーブエリアにあるこの特徴の異なるカード名1種類につき1上げる（4-056）。
    pub req_max_per_removed_trait: Option<String>,
    /// このトリガーを持たない（「【スペシャルトリガー】と【ファイナルトリガー】をどちらも持たず」）。
    #[serde(default)]
    pub no_trigger: Vec<TriggerKind>,
    /// この名前ではない（「〈忍野 忍〉以外」）。
    pub not_name: Option<String>,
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
    #[serde(rename_all = "camelCase")]
    Bp {
        amount: i32,
        /// 前の処理で選んだ・置いた枚数を掛ける。
        per_step: Option<String>,
    },
    /// 山札の上に置く。
    ToDeckTop,
    /// そのキャラの【登場時】を発動する。
    FireOnPlay,
    /// レイド状態のキャラの一番上のカードだけを場外に置く（A25）。
    TopToTrash,
    /// 次の（効果を使った側の）自分のターン開始時まで移動できない。
    LockMove,
    /// 手札に戻す。
    ToHand,
    /// このカード（効果の持ち主）と位置を入れ替える（085）。
    SwapWithSource,
    /// 次の（効果を使った側の）自分のターン開始時まで、BPを amount 増やす（087）。
    BpUntilNextTurn { amount: i32 },
    /// リムーブエリアに置く。
    ToRemoved,
    /// 次の（効果を使った側の）自分のターン開始時まで、static の効果を与える（1-048 キタン）。
    GrantUntilNextTurn {
        #[serde(rename = "static")]
        effect: Static,
    },
    /// 次の（効果を使った側の）自分のターン開始時まで、元々の効果を全て失い、アタックもブロックもできない（4-057）。
    SilenceUntilNextTurn,
    /// このキャラのレイド元のカードを1枚場外に置く（5レイドレム）。
    UnderToTrash,
    /// このキャラの下の裏向きのカードを1枚場外に置く（1-105）。
    FaceDownToTrash,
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
    ApCost {
        amount: i8,
        amount_if_that_raided: Option<i8>,
        /// 手札からレイドするときだけ。
        #[serde(default)]
        raid_only: bool,
    },
    /// 手札にあるこのカードの必要エナジーを減らす。`perFrontName` なら自分のフロントLのその名前1枚につき amount（1-065）。
    #[serde(rename_all = "camelCase")]
    ReqDown { amount: u8, per_front_name: Option<String> },
    /// このターンに自分のキャラがレイドした回数×amount、BPが上がる。
    BpPerRaid { amount: i32 },
    /// BP500以上のこのキャラが場を離れる場合、代わりに下の裏向きのカードを1枚場外に置いてもよい。
    LeaveReplaceFaceDown,
    /// 「メインフェイズ終了時、このキャラを退場させる。」（028・076）。
    KoAtMainEnd,
    /// このキャラはフロントLでもエナジーを発生させる（080・081）。
    GenInFront,
    /// 「【アタック時】カードを count 枚まで引く。」（030 で与える）。
    OnAttackDraw { count: u8 },
    /// 「このキャラがアタックしてバトルに勝利した時、カードを count 枚引く。」（4ヨーコで与える）。
    OnBattleWinDraw { count: u8 },
    /// このキャラはアタックできない（条件と合わせて「〜の場合のみアタックできる」）。
    CannotAttack,
    /// 自分の【レイド】を持つ names のカードは、このキャラにレイドできる（ロシウ）。
    RaidHost { names: Vec<String> },
    /// 自分の場の filter に合うキャラが相手の効果で退場する場合、代わりにこのキャラを退場させてもよい（4レイドラム）。
    KoSubstitute { filter: Filter },
    /// このキャラが、手札に戻す効果以外の相手の効果で場を離れる場合、代わりに手札に戻す（1ベアトリス）。
    LeaveToHandByOpp,
    /// 【狙い撃ち】で、BP が amount 以上のキャラを指定できない（5レイドレム）。
    SnipeBpBelow { amount: i32 },
    /// 相手はこのキャラのアタックを可能ならブロックしなければならない（4レイド阿良々木暦。Q1640）。
    MustBeBlocked,
    /// このキャラの下の裏向きのカード1枚につき BP を amount 変える（1-105）。
    BpPerFaceDown { amount: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Keyword {
    Step,
    Impact,
    ImpactNullify,
    Damage,
    /// 【狙い撃ち】（A22）。
    Snipe,
    /// エナジーLからアタックできる。
    AttackFromEnergy,
    /// 【2回アタック】（このターン初めてアタックした時、アクティブにする。Q79）。
    DoubleAttack,
    /// 【2回ブロック】（このターン初めてブロックした時、アクティブにする）。
    DoubleBlock,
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
