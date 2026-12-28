//! 手を選ぶ部品（エージェント）。
//!
//! - `RandomAgent`: 選べる行動からランダムに1つ選ぶ
//! - `RuleAgent`: 決まった考え方（ルール）で選ぶNPC（rule-v7）。考え方は docs/npc.md
//! - `LegacyAgent`: 前の版のNPC（rule-v2〜rule-v6）。新しいNPCの強さを比べるために残している
//!
//! どちらも `choose(state, legal)` で、`legal`（選べる行動の一覧）から1つ返す。

use crate::card::{Act, CardType, Color, Condition, Cost, Event, Line, Side, Static, Step};
use crate::engine::{Action, Area, CardId, Decision, OptionFor, Phase, SelectFor, State, TrigMode, YesNoFor, LINE_MAX};
use crate::eval::{self, Weights};
use crate::rng::Rng;
use std::cell::Cell;

thread_local! {
    /// どの版の考え方で選んでいる最中か（`LegacyAgent` が前の版を立てる）。
    static LEVEL: Cell<u8> = const { Cell::new(CURRENT) };
    /// 先読みの中で選んでいる最中か。先読みの中では、メインフェイズを1手ずつの比べ方（`greedy_main`）で進める。
    static LOOKAHEAD: Cell<u32> = const { Cell::new(0) };
}

/// 今のNPCの版（rule-v7）。
const CURRENT: u8 = 7;

pub(crate) fn level() -> u8 {
    LEVEL.with(|l| l.get())
}

/// rule-v2 の考え方で選んでいる最中か。
fn legacy() -> bool {
    level() < 3
}

/// 先読みの中で `f` を実行する。
fn in_lookahead<T>(f: impl FnOnce() -> T) -> T {
    LOOKAHEAD.with(|l| l.set(l.get() + 1));
    let out = f();
    LOOKAHEAD.with(|l| l.set(l.get() - 1));
    out
}

/// 手を選ぶ部品。
pub trait Agent {
    fn name(&self) -> String;
    fn choose(&mut self, s: &State, legal: &[Action]) -> Action;
}

/// ランダムに選ぶ。
pub struct RandomAgent(pub Rng);

impl Agent for RandomAgent {
    fn name(&self) -> String {
        "random".into()
    }
    fn choose(&mut self, _s: &State, legal: &[Action]) -> Action {
        legal[self.0.below(legal.len())].clone()
    }
}

/// 決まった考え方で選ぶNPC。
#[derive(Default)]
pub struct RuleAgent;

/// エナジーの目標を決めていないデッキの目標（ウマ娘の2デッキは必要エナジーの最大が4）。
const ENERGY_GOAL: u32 = 4;

/// デッキごとのエナジーの目標。序盤は `early` までそろえ、自分の `from_turn` 回目のターンから `last` を目指す。
/// 最終の目標だけを早く目指すと、序盤にキャラを出して打点を作るのが遅れる（ユーザー回答 2026-12-12）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnergyPlan {
    pub early: u32,
    pub last: u32,
    pub from_turn: u32,
}

/// data/decks.json のデッキ名ごとの目標。ここにないデッキは `ENERGY_GOAL` のまま。
const PLANS: &[(&str, EnergyPlan)] = &[("yellow_nadeko", EnergyPlan { early: 4, last: 6, from_turn: 6 })];

/// 実験用に、環境変数 `UA_ENERGY_PLAN`（例: `yellow_nadeko=4,6,5;purple_hanekawa=4,5,4`）で目標を上書きできる。
fn plan_overrides() -> &'static Vec<(String, EnergyPlan)> {
    static O: std::sync::OnceLock<Vec<(String, EnergyPlan)>> = std::sync::OnceLock::new();
    O.get_or_init(|| {
        let Ok(text) = std::env::var("UA_ENERGY_PLAN") else { return Vec::new() };
        text.split(';')
            .filter_map(|item| {
                let (name, nums) = item.split_once('=')?;
                let n: Vec<u32> = nums.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (n.len() == 3).then(|| (name.trim().to_string(), EnergyPlan { early: n[0], last: n[1], from_turn: n[2] }))
            })
            .collect()
    })
}

/// そのデッキのエナジーの目標の決め方。
pub fn energy_plan(deck: Option<&str>) -> EnergyPlan {
    let default = EnergyPlan { early: ENERGY_GOAL, last: ENERGY_GOAL, from_turn: 0 };
    let Some(deck) = deck else { return default };
    if let Some((_, p)) = plan_overrides().iter().find(|(n, _)| n == deck) {
        return *p;
    }
    PLANS.iter().find(|(n, _)| *n == deck).map_or(default, |(_, p)| *p)
}

/// APカードをアクティブにするイベント（卍解、レディとして当然の嗜み など）の先読みを、このデッキで使うか。
/// 実験用に、環境変数 `UA_RAMP_OFF`（デッキ名をカンマ区切り）で止められる。
fn ramp_on(s: &State, me: u8) -> bool {
    static OFF: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let off = OFF.get_or_init(|| std::env::var("UA_RAMP_OFF").map(|v| v.split(',').map(String::from).collect()).unwrap_or_default());
    s.players[me as usize].deck_key.is_none_or(|k| !off.iter().any(|o| o == k))
}

/// 手 `a` が、APカードをアクティブにするイベントを使う手か。
fn is_ap_ramp(s: &State, a: &Action) -> bool {
    let Action::UseEvent { card } = a else { return false };
    s.cards[*card as usize].def.abilities.iter().any(|ab| ab.steps.iter().any(|st| matches!(st, Step::ActivateAp { .. })))
}

/// `me` が今目指すエナジーの数。
pub(crate) fn energy_goal(s: &State, me: u8) -> u32 {
    let pl = &s.players[me as usize];
    let plan = energy_plan(pl.deck_key);
    if pl.turns >= plan.from_turn {
        plan.last
    } else {
        plan.early
    }
}

/// 「次の自分のターンに8レイド撫子を出せるか」の点の重み（rule-v6）。
/// 2〜4で勝率がほぼ同じだったので、真ん中の3にした（docs/npc.md 18章）。
const NADEKO8_READY: f32 = 3.0;

/// 撫子のデッキで、次の自分のターンに8レイド撫子を出せる準備ができていれば `NADEKO8_READY` 点。
///
/// 点数はターンの終わりの盤面しか見ないので、このままでは「次のターンに8レイドを出すための準備」に点が付かない。
/// 準備ができているとは、次の4つがそろっていることを言う。
/// - 手札に8レイド撫子がある。
/// - エナジーLにご神体がある（割ると次の8以上の撫子の必要エナジーが3下がる）。
/// - 手札に割る手段（解呪の儀式か3阿良々木）がある。
/// - 前線にレイド元の撫子がいる。
///
/// そのうえで、エナジーがもう6あれば満点。4か5でも、手札の2個玉のカードを次のターンにエナジーに置けば届き、
/// 次のターンのAPが3（置く・割る・レイドする）あるなら半分の点にする。
/// 8レイド撫子を前線に出したあとも同じ点を残す。出すと点が消えると、出さずに待つほうが高くなるため。
pub(crate) fn nadeko8_ready(st: &State, me: u8) -> f32 {
    let pl = &st.players[me as usize];
    if level() < 6 || st.is_over() || pl.deck_key != Some("yellow_nadeko") {
        return 0.0;
    }
    let is = |c: CardId, no: &str| st.cards[c as usize].def.no.ends_with(no);
    let in_hand = |no: &str| pl.hand.iter().any(|&c| is(c, no));
    const NADEKO8: &str = "MGS-2-005";
    const GOSHINTAI: &str = "MGS-2-012";
    const KAIJU: &str = "MGS-1-029";
    const ARARAGI3: &str = "MGS-1-001";
    if pl.front.iter().any(|&c| is(c, NADEKO8)) {
        return NADEKO8_READY;
    }
    let gos = pl.energy.iter().any(|&c| is(c, GOSHINTAI));
    let base = pl.front.iter().any(|&c| st.cards[c as usize].def.name.contains("撫子"));
    if !(in_hand(NADEKO8) && gos && (in_hand(KAIJU) || in_hand(ARARAGI3)) && base) {
        return 0.0;
    }
    let e = st.energy(me, crate::card::Color::Yellow);
    if e >= 6 {
        return NADEKO8_READY;
    }
    if e + 2 >= 6 {
        let t = pl.turns + 1;
        let ap = if me == st.first { t.min(3) } else if t <= 2 { 2 } else { 3 };
        // 割る手段が3阿良々木だけなら、それとは別の2個玉のカードが要る。
        let two = pl.hand.iter().filter(|&&c| st.cards[c as usize].def.gen == Some(2)).count();
        let need = if in_hand(KAIJU) { 1 } else { 2 };
        if ap >= 3 && two >= need {
            return NADEKO8_READY / 2.0;
        }
    }
    0.0
}

/// 先読みのために自分の山札を混ぜ直す。rule-v5 からは、位置を知っているカード（効果で山札の上や下に置いたカード）は動かさない。
fn shuffle_deck(st: &mut State, me: u8, rng: &mut Rng) {
    let keep = |st: &State, id: CardId| level() >= 5 && st.cards[id as usize].known_in_deck;
    let deck = &st.players[me as usize].deck;
    let mut free: Vec<CardId> = deck.iter().copied().filter(|&id| !keep(st, id)).collect();
    if free.len() == deck.len() {
        rng.shuffle(&mut st.players[me as usize].deck);
        return;
    }
    rng.shuffle(&mut free);
    let mut it = free.into_iter();
    let new: Vec<CardId> = deck.iter().map(|&id| if keep(st, id) { id } else { it.next().expect("同じ枚数") }).collect();
    st.players[me as usize].deck = new.into();
}

/// 版を指定して選ぶNPC。`RuleAgent` は rule-v7 のままなので、試している rule-v8（メインフェイズの先読みを、山札の混ぜ方3通りの平均で比べる）は `LegacyAgent(8)`、勝率モデルを物差しに加えた rule-v9 は `LegacyAgent(9)` で呼ぶ。
/// 前の版は、`LegacyAgent(2)` は rule-v2、`LegacyAgent(3)` は rule-v3、`LegacyAgent(4)` は rule-v4（メインフェイズの先読みが1手）、`LegacyAgent(5)` は rule-v5（【起動メイン】を特別扱いしない）、`LegacyAgent(6)` は rule-v6（メインフェイズの1手目を、点数の高い4つしか続きを読まない。撫子の8レイド撫子を出す手順も探さない）。
pub struct LegacyAgent(pub u8);

impl Agent for LegacyAgent {
    fn name(&self) -> String {
        format!("rule-v{}", self.0)
    }

    fn choose(&mut self, s: &State, legal: &[Action]) -> Action {
        let before = LEVEL.with(|l| l.replace(self.0));
        let a = RuleAgent.choose(s, legal);
        LEVEL.with(|l| l.set(before));
        a
    }
}

/// メインフェイズの先読みで、続きを読む手の数。点数の高い順にこの数だけ、次の手を読む。
const SEARCH_WIDTH: usize = 4;

/// 先読みの `depth` 段目で、続きを読む手の数。
///
/// rule-v7 からは、いま選ぶ手（1手目）だけは全部続きを読む。rule-v6 までは1手目も `SEARCH_WIDTH` 個に絞っていたので、
/// 「先に使っておくと次の手が強くなる手」（緑の ロード・オブ・ウオッカ をレイドの前に使う、撫子の 蛇切縄 を置いてから
/// 解呪の儀式 で割る、など）は、その場の点数が低くて続きを読まれず、選ばれなかった（docs/npc.md 20章）。
/// 2手目以降まで全部読むと勝率はもう少し上がるが、羽川のデッキで自己対戦が8倍遅くなるので、1手目だけにしている。
fn search_width(depth: u32) -> usize {
    if level() >= 7 && depth >= MAIN_DEPTH {
        usize::MAX
    } else {
        SEARCH_WIDTH
    }
}

/// メインフェイズの先読みで、1手目のあとに読む手の数（rule-v5。rule-v4 は1）。
const MAIN_DEPTH: u32 = 3;

/// メインフェイズの先読みで、自分の山札の混ぜ方を何通り試すか（rule-v8）。5通りにしても強さはほぼ変わらず、時間だけ増えた（docs/npc.md 23章）。
const MAIN_SAMPLES: u64 = 3;

/// 勝率モデルに混ぜる、手作りの点数の重み（rule-v9）。3〜12で強さがほぼ同じだったので、間の6にした（docs/npc.md 24章）。
const HAND_WEIGHT: f32 = 6.0;

impl Agent for RuleAgent {
    fn name(&self) -> String {
        format!("rule-v{}", level())
    }

    fn choose(&mut self, s: &State, legal: &[Action]) -> Action {
        let pick = self.decide(s, legal);
        let default = match pick {
            Some(a) if legal.contains(&a) => a,
            _ => legal[0].clone(),
        };
        // 撫子のデッキで、このターンに8レイド撫子を出せる手順があれば、その手順を外さない（rule-v7。docs/npc.md 21章）。
        if level() >= 7 && crate::nadeko_plan::enabled() && LOOKAHEAD.with(|l| l.get()) == 0 {
            let me = Self::me(s);
            if let Some(a) = crate::nadeko_plan::adjust(s, me, &default) {
                if legal.contains(&a) {
                    return a;
                }
            }
        }
        default
    }
}

/// 手札や山札のカードの「残しておきたさ」。捨てるときは低いものから捨てる。
/// 効果の処理 `id` で選んだ枚数1枚につき、相手のキャラのBPを下げる処理を探す（5レイド一護、5レイドブラック羽川）。
/// 見つかれば（1枚あたりの下げ幅, 下げる相手を前の処理で選んでいればその処理の id）。
fn per_card_bp_down(steps: &'static [Step], id: &str) -> Option<(i32, Option<&'static str>)> {
    for st in steps {
        let found = match st {
            Step::ActOn { target, acts, .. } => acts.iter().find_map(|a| match a {
                Act::Bp { amount, per_step: Some(p) } if p == id && *amount < 0 => Some((-*amount, target.from_step.as_deref())),
                _ => None,
            }),
            Step::May { steps, .. } | Step::Group { steps, .. } | Step::MayPayAp { steps, .. } => per_card_bp_down(steps, id),
            Step::Choose { options, .. } => options.iter().find_map(|o| per_card_bp_down(&o.steps, id)),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// 「場外のカードをリムーブする」「手札を場外に置く」枚数に比例してBPを下げる効果で、何枚選ぶか。
/// 相手のキャラ1枚をBP0以下にして退場させられる枚数（`limit` 枚まで）。退場させられなければ None。
fn cards_to_ko(s: &State, me: u8, ctx: usize, id: &str, limit: usize) -> Option<usize> {
    let src = s.ctxs.get(ctx)?.source;
    let def = s.cards[src as usize].def;
    let (per, from) = def.abilities.iter().find_map(|ab| per_card_bp_down(&ab.steps, id))?;
    let need = |c: CardId| -> usize { (s.bp(c).max(0) as usize).div_ceil(per as usize) };
    match from {
        // 下げる相手は、もう選んである（5レイドブラック羽川）。
        Some(tid) => {
            let t = *s.ctxs[ctx].results.iter().rev().find(|r| r.id == tid)?.picked.first()?;
            let n = need(t);
            (s.on_field(t) && n <= limit).then_some(n)
        }
        // 下げる相手はこのあと選ぶ（5レイド一護）。退場させられる中で、一番厄介なキャラに足りる枚数。
        None => s.players[1 - me as usize]
            .front
            .iter()
            .copied()
            .filter(|&c| need(c) <= limit)
            .max_by(|&a, &b| {
                let w = |c: CardId| eval::lingering(s, c) + s.bp(c) as f32 / 1000.0;
                w(a).total_cmp(&w(b))
            })
            .map(need),
    }
}

fn keep_value(s: &State, id: CardId) -> i32 {
    let def = s.cards[id as usize].def;
    let mut v = def.req as i32 * 10 + def.bp.unwrap_or(0) as i32 / 1000;
    if def.raid.is_some() {
        v += 20;
    }
    if def.card_type == CardType::Event {
        v += 15;
    }
    // フィールドはBPを持たないが、エナジーになり、退場時などの効果がデッキの軸になる（撫子の蛇切縄・ご神体）。
    if def.card_type == CardType::Field {
        v += 30;
    }
    v
}

/// 手札を場外に置いて引くだけの効果（`steps` が「手札を場外に置く」から始まり、あとは引くだけ）を使ってよいか（rule-v6）。
///
/// 置ける中に、安いキャラ（必要エナジー2以下でレイドを持たない）がなければ使わない。
/// 前は蛇切縄の【登場時】で4レイド撫子を場外に置いて1枚引いていた（2026-12-15 のログ。ユーザーの指摘では、
/// 低エナの撫子が手札にいるときくらいしか使わない）。
fn cheap_discard_ok(s: &State, me: u8, steps: &[Step]) -> bool {
    fn only_draw(steps: &[Step]) -> bool {
        steps.iter().all(|st| match st {
            Step::Draw { .. } => true,
            Step::May { steps, .. } | Step::Group { steps, .. } => only_draw(steps),
            _ => false,
        })
    }
    let Some((Step::Discard { filter, .. }, rest)) = steps.split_first() else { return true };
    if !only_draw(rest) {
        return true;
    }
    s.players[me as usize].hand.iter().any(|&c| {
        let d = s.cards[c as usize].def;
        filter.as_ref().is_none_or(|f| s.matches(c, f)) && d.card_type == CardType::Character && d.raid.is_none() && d.req <= 2
    })
}

/// 手札から捨てるカードを選ぶときの「残したさ」。`keep_value` に、rule-v6 から次を足す。
///
/// 必要エナジーが今のエナジーより3以上多いカードは、同じカードがほかにも手札に残っていれば一番先に捨てる。
/// `keep_value` は必要エナジーの高いカードほど残すので、前は8レイド撫子を何枚も残し、
/// エナジーを伸ばすための安いキャラを手札の上限で捨てていた（2026-12-15 のログ）。
fn discard_keep(s: &State, me: u8, id: CardId, rest: &[CardId]) -> i32 {
    let v = keep_value(s, id);
    if level() < 6 {
        return v;
    }
    let def = s.cards[id as usize].def;
    let far = def.req as u32 > s.energy(me, def.color) + 2;
    let copies = rest.iter().filter(|&&o| o != id && s.cards[o as usize].def.no == def.no).count();
    if far && copies > 0 {
        -100
    } else {
        v
    }
}

impl RuleAgent {
    fn me(s: &State) -> u8 {
        s.decision.player().unwrap_or(s.active)
    }

    /// 自分のデッキの色（エナジーLの判定に使う）。
    fn color(s: &State, p: u8) -> Color {
        let pl = &s.players[p as usize];
        pl.hand
            .iter()
            .chain(&pl.deck)
            .chain(&pl.front)
            .chain(&pl.energy)
            .map(|&c| s.cards[c as usize].def.color)
            .next()
            .unwrap_or(Color::Yellow)
    }

    /// エクストラドローをしたほうが得か。
    ///
    /// 「しない」と「する」のそれぞれで、このターンのメインフェイズの終わりまでNPCの手を先読みし、
    /// 終わったときの盤面と手札の点数（`turn_value`）を比べる。APが1減って強い動きができなくなるなら
    /// しないし、APが余る・手札に今使えるカードがないなら、引いた1枚の分だけ得をするのでする。
    /// 山札の順番は知らないことにするため、先読みのたびに山札を混ぜ直し、何通りかの平均を取る。
    fn extra_draw_pays(s: &State, me: u8) -> bool {
        const SAMPLES: u64 = 6;
        let seed = s.turn as u64 * 1_000_003 + s.players[me as usize].hand.iter().map(|&c| c as u64).sum::<u64>();
        let mut sum = [0i64; 2];
        for (i, use_it) in [false, true].into_iter().enumerate() {
            for k in 0..SAMPLES {
                let mut st = s.clone();
                let mut rng = Rng::new(seed ^ ((k + 1) * 0x9E37_79B9));
                shuffle_deck(&mut st, me, &mut rng);
                if st.step(&Action::ExtraDraw { use_it }).is_err() {
                    return false;
                }
                sum[i] += if legacy() {
                    Self::rollout_main(st, me) as i64
                } else {
                    (Self::finish_turn_value(st, me) * 100.0) as i64
                };
            }
        }
        sum[1] > sum[0]
    }

    /// 盤面 `st` から、自分のメインフェイズが終わるまでNPCの手で進め、そのときの点数を返す。
    fn rollout_main(mut st: State, me: u8) -> i32 {
        let mut agent = RuleAgent;
        for _ in 0..500 {
            if st.is_over() || st.active != me || matches!(st.decision, Decision::Attack { .. }) {
                break;
            }
            let legal = st.legal_actions();
            let a = agent.choose(&st, &legal);
            if st.step(&a).is_err() {
                break;
            }
        }
        Self::turn_value(&st, me)
    }

    /// メインフェイズを終えたときの点数。
    /// フロントLのキャラ（50＋BP÷100）、エナジー（4まで1につき40）、手札（1枚8）を足し、
    /// 相手のフロントLのキャラ（アクティブなら50＋BP÷100、レストなら10）を引く。
    fn turn_value(st: &State, me: u8) -> i32 {
        if st.is_over() {
            return if st.winner == Some(me) { 100_000 } else { -100_000 };
        }
        let pl = &st.players[me as usize];
        let opp = &st.players[1 - me as usize];
        let color = Self::color(st, me);
        let mine: i32 = pl.front.iter().map(|&c| 50 + st.bp(c) / 100).sum();
        let theirs: i32 = opp.front.iter().map(|&c| if st.cards[c as usize].rested { 10 } else { 50 + st.bp(c) / 100 }).sum();
        let energy = st.energy(me, color).min(energy_goal(st, me)) as i32 * 40;
        mine + energy + pl.hand.len() as i32 * 8 - theirs
    }

    /// 自分のターンで、まだアタックフェイズ前か（BPアップやブロックされない効果が活きる）。
    fn before_attack(s: &State, me: u8) -> bool {
        s.active == me && matches!(s.phase, Phase::Start | Phase::Move | Phase::Main)
    }

    /// エナジーLにあるカードが今出しているエナジーの数（004 の条件付き+1も含む）。
    fn gen_now(s: &State, c: CardId) -> i32 {
        let mut g = s.cards[c as usize].def.gen.unwrap_or(0) as i32;
        s.for_each_static(c, |st| {
            if let Static::GenEnergy { amount } = st {
                g += *amount as i32;
            }
        });
        g
    }

    /// フロントLにいるキャラの値打ち。アクティブならアタックかブロックに使える。
    /// 自分のアタックフェイズ以降のレストのキャラは、エンドフェイズでアクティブになるので、アクティブと同じに数える（次の1回アクティブにならないキャラは除く）。
    fn front_value(s: &State, c: CardId) -> i32 {
        let me = s.cards[c as usize].owner;
        let untaps_soon = s.active == me && matches!(s.phase, Phase::Attack | Phase::End);
        let card = &s.cards[c as usize];
        if card.rested && (card.frozen || !untaps_soon) {
            10
        } else {
            50 + s.bp(c) / 100
        }
    }

    /// キャラが `from` から `to` へ移動した時の効果（【移動した時】）の値打ち。
    /// カード番号ではなく、カードの効果データから読む。
    fn move_bonus(s: &State, me: u8, c: CardId, from: Line, to: Line) -> i32 {
        let pre = Self::before_attack(s, me);
        let raided = s.is_raided(c);
        let opp_front = &s.players[1 - me as usize].front;
        let opp_active_front = opp_front.iter().any(|&o| !s.cards[o as usize].rested);
        let opp_rested_front = opp_front.iter().filter(|&&o| s.cards[o as usize].rested).count();
        let mut v = 0;
        for ab in &s.cards[c as usize].def.abilities {
            if ab.when.event != Event::OnMoved || (ab.raid_only && !raided) {
                continue;
            }
            if ab.when.from.is_some_and(|f| f != from) || ab.when.to.is_some_and(|t| t != to) {
                continue;
            }
            // 4レイドタマモの「相手フロントLのレストのキャラが1枚以下なら」。
            if let Some(Condition::OppFrontRestedAtMost { count }) = &ab.condition {
                if opp_rested_front > *count as usize {
                    continue;
                }
            }
            for st in &ab.steps {
                match st {
                    Step::Draw { count, .. } => v += 30 * *count as i32,
                    Step::ActOn { target, acts, .. } => {
                        for a in acts {
                            match a {
                                // 自分のBPアップやブロックされない効果は、これからアタックするときだけ活きる。
                                Act::Bp { amount, .. } if target.this && to == Line::Front && pre => v += amount / 100,
                                Act::Grant { .. } if target.this && to == Line::Front && pre => v += 20,
                                Act::Rest if target.side == Some(Side::Opp) && opp_active_front => v += 30,
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        v
    }

    /// `moving` のキャラをそれぞれ別のラインへ動かしたあとの盤面の点数。
    /// ラインがあふれる動かし方と、エナジーが目標（今が目標より少なければ今の数）を割る動かし方は None。
    fn plan_score(s: &State, me: u8, moving: &[CardId]) -> Option<i32> {
        let pl = &s.players[me as usize];
        let color = Self::color(s, me);
        let before = s.energy(me, color) as i32;
        let mut energy = before;
        let (mut front_n, mut energy_n) = (pl.front.len(), pl.energy.len());
        let mut v: i32 = pl.front.iter().filter(|c| !moving.contains(c)).map(|&c| Self::front_value(s, c)).sum();
        for &c in moving {
            let def = s.cards[c as usize].def;
            match s.cards[c as usize].area {
                Area::Front => {
                    front_n -= 1;
                    energy_n += 1;
                    if def.color == color {
                        energy += def.gen.unwrap_or(0) as i32;
                    }
                    v += Self::move_bonus(s, me, c, Line::Front, Line::Energy);
                }
                Area::Energy => {
                    front_n += 1;
                    energy_n -= 1;
                    if def.color == color {
                        energy -= Self::gen_now(s, c);
                    }
                    v += Self::front_value(s, c) + Self::move_bonus(s, me, c, Line::Energy, Line::Front);
                }
                _ => return None,
            }
            // 同じ点数なら、動かす枚数の少ないほうを選ぶ。
            v -= 1;
        }
        let goal = energy_goal(s, me) as i32;
        // エナジーLが埋まっていて目標に届かないときは、発生エナジー2のカードを手札から入れ替えで置けるなら、1つ下がる動かし方も試す
        // （撫子の 0撫子 を前に出して 3暦 をエナジーLに置く、など。良し悪しはこのあとの先読みで比べる）。
        let swap_up = pl.energy.len() >= LINE_MAX
            && before < goal
            && energy == before - 1
            && pl.hand.iter().any(|&h| {
                let d = s.cards[h as usize].def;
                d.card_type != CardType::Event && d.color == color && d.gen.unwrap_or(0) >= 2 && d.req as i32 <= energy
            });
        if front_n > LINE_MAX || energy_n > LINE_MAX || (energy < before.min(goal) && !swap_up) {
            return None;
        }
        Some(v)
    }

    /// 同時に動かすキャラの組み合わせ（移動フェイズと 006）のうち、一番点数の高いもの。
    /// 候補は多くても8枚なので、全部の組み合わせを試す。
    fn best_plan(s: &State, me: u8, cands: &[CardId]) -> Vec<CardId> {
        let n = cands.len().min(10);
        let mut best = (Self::plan_score(s, me, &[]).unwrap_or(i32::MIN), Vec::new());
        for mask in 1u32..(1 << n) {
            let set: Vec<CardId> = (0..n).filter(|i| mask >> i & 1 == 1).map(|i| cands[i]).collect();
            if let Some(sc) = Self::plan_score(s, me, &set) {
                if sc > best.0 {
                    best = (sc, set);
                }
            }
        }
        best.1
    }

    /// 移動フェイズで動かす組み合わせ（rule-v3）。
    ///
    /// `plan_score` で点の高い組み合わせを `MOVE_PLANS` 個まで選び、それぞれ動かしてからメインフェイズを
    /// 1手ずつの比べ方で終えるまで先読みし、`eval::score` の一番高いものを選ぶ。
    /// 動かした後にどのカードを出せるか（前を空けて出す、エナジーをそろえて重いカードを出す）まで見るため。
    fn best_plan_v3(s: &State, me: u8, cands: &[CardId], selected: &[CardId]) -> Vec<CardId> {
        const MOVE_PLANS: usize = 6;
        let n = cands.len().min(10);
        let mut plans: Vec<(i32, Vec<CardId>)> = Vec::new();
        for mask in 0u32..(1 << n) {
            let set: Vec<CardId> = (0..n).filter(|i| mask >> i & 1 == 1).map(|i| cands[i]).collect();
            if let Some(sc) = Self::plan_score(s, me, &set) {
                plans.push((sc, set));
            }
        }
        plans.sort_by_key(|p| std::cmp::Reverse(p.0));
        plans.truncate(MOVE_PLANS);
        let seed = s.turn as u64 * 104_729 + s.players[me as usize].hand.iter().map(|&c| c as u64 * 17).sum::<u64>();
        let mut best: Option<(f32, Vec<CardId>)> = None;
        for (_, plan) in plans {
            let mut c = s.clone();
            shuffle_deck(&mut c, me, &mut Rng::new(seed));
            let toggles = selected.iter().filter(|x| !plan.contains(x)).chain(plan.iter().filter(|x| !selected.contains(x)));
            if toggles.map(|&card| c.step(&Action::ToggleMove { card })).any(|r| r.is_err()) || c.step(&Action::ConfirmMoves).is_err() {
                continue;
            }
            let v = Self::finish_turn_value(c, me);
            if best.as_ref().is_none_or(|b| v > b.0 + 0.01) {
                best = Some((v, plan));
            }
        }
        best.map(|b| b.1).unwrap_or_default()
    }

    /// キャラ1枚を別ラインへ動かす効果で、一番得をするキャラと、その得の大きさ。
    fn best_single_move(s: &State, me: u8, cands: &[CardId]) -> Option<(i32, CardId)> {
        let base = Self::plan_score(s, me, &[])?;
        cands.iter().filter_map(|&c| Self::plan_score(s, me, &[c]).map(|v| (v - base, c))).max()
    }

    /// 【起動メイン】が「自分のキャラ1枚を別ラインへ」だけのとき（1オグリ）の点数。
    /// 動かして得る点から、レストになる分と手札を1枚捨てる分を引く。
    /// カードを出すより後に使うよう、点数は35までにする。
    fn activate_move_score(s: &State, me: u8, card: CardId, ability: u8) -> i32 {
        let Some(ab) = s.activate_abilities(card).nth(ability as usize) else { return -1 };
        let only_move = matches!(ab.steps.as_slice(), [Step::ActOn { target, acts, .. }]
            if target.side == Some(Side::Own) && acts.iter().all(|a| matches!(a, Act::MoveLine)));
        if !only_move {
            return -1;
        }
        let pl = &s.players[me as usize];
        let mut cost = 0;
        for c in &ab.when.costs {
            match c {
                Cost::RestSelf if s.cards[card as usize].area == Area::Front => cost += Self::front_value(s, card),
                Cost::RestSelf => {}
                Cost::PayAp { .. } | Cost::KoSelf => return -1,
                Cost::Discard { count, .. } => {
                    // 捨てたあとも手札が残るときだけ使う。
                    if pl.hand.len() <= *count as usize {
                        return -1;
                    }
                    cost += 20 * *count as i32;
                }
            }
        }
        let field: Vec<CardId> = pl.front.iter().chain(&pl.energy).copied().filter(|&c| c != card).collect();
        match Self::best_single_move(s, me, &field) {
            Some((gain, _)) if gain - cost > 0 => (gain - cost).min(35),
            _ => -1,
        }
    }

    /// NPCが選ぶ行動。決めきれないときは None（そのときは `choose` が legal の先頭を選ぶ）。
    pub fn decide(&mut self, s: &State, legal: &[Action]) -> Option<Action> {
        let me = Self::me(s);
        let pl = &s.players[me as usize];
        match &s.decision {
            Decision::Halt => Some(Action::Continue),
            Decision::Mulligan { .. } => {
                // 自己対戦で測った表に従う。差がはっきりしない形は「序盤キャラが2枚未満なら引き直す」（src/mulligan.rs）。
                Some(Action::Mulligan { redraw: crate::mulligan::decide(s, me, Self::color(s, me)) })
            }
            Decision::ExtraDraw { .. } => Some(Action::ExtraDraw { use_it: Self::extra_draw_pays(s, me) }),
            Decision::Move { selected, .. } => {
                // 動かすキャラの組み合わせを決め、1枚ずつ選んでから確定する。
                let cands: Vec<CardId> = legal
                    .iter()
                    .filter_map(|a| if let Action::ToggleMove { card } = a { Some(*card) } else { None })
                    .collect();
                let plan = if legacy() { Self::best_plan(s, me, &cands) } else { Self::best_plan_v3(s, me, &cands, selected) };
                let next = selected
                    .iter()
                    .find(|c| !plan.contains(c))
                    .or_else(|| plan.iter().find(|c| !selected.contains(c)));
                Some(match next {
                    Some(&card) => Action::ToggleMove { card },
                    None => Action::ConfirmMoves,
                })
            }
            Decision::Main { .. } if !legacy() => {
                let depth = if LOOKAHEAD.with(|l| l.get()) > 0 {
                    0
                } else if level() >= 5 {
                    MAIN_DEPTH
                } else {
                    1
                };
                Some(Self::search_main(s, me, depth).1.unwrap_or(Action::EndMain))
            }
            Decision::Main { .. } => {
                let best = legal.iter().map(|a| (Self::main_score(s, me, a), a)).max_by_key(|(sc, _)| *sc);
                match best {
                    Some((sc, a)) if sc > 0 => Some(a.clone()),
                    _ => Some(Action::EndMain),
                }
            }
            Decision::Attack { .. } if level() >= 4 && LOOKAHEAD.with(|l| l.get()) == 0 => {
                Some(Self::attack_v4(s, me, legal))
            }
            Decision::Attack { .. } => {
                // アタックしても自分のキャラは退場しないので、アクティブなキャラは全員アタックする。BPの高い順。
                legal
                    .iter()
                    .filter(|a| matches!(a, Action::Attack { .. }))
                    .max_by_key(|a| if let Action::Attack { card } = a { s.bp(*card) } else { 0 })
                    .cloned()
                    .or(Some(Action::EndAttack))
            }
            Decision::Block { attacker, .. } if level() >= 4 && LOOKAHEAD.with(|l| l.get()) == 0 => {
                Some(Self::block_v4(s, me, *attacker, legal))
            }
            Decision::Block { attacker, .. } => {
                let abp = s.bp(*attacker);
                let blockers: Vec<CardId> = legal
                    .iter()
                    .filter_map(|a| if let Action::Block { card } = a { Some(*card) } else { None })
                    .collect();
                // 負けずに止められるなら、止められる中で一番BPの低いキャラで。
                if let Some(&b) = blockers.iter().filter(|&&b| s.bp(b) > abp).min_by_key(|&&b| s.bp(b)) {
                    return Some(Action::Block { card: b });
                }
                // ライフが少ないときは、一番BPの低いキャラで受ける。
                // 「可能ならブロックしなければならない」ときも（Q1640）。
                if pl.life.len() <= 2 || !legal.contains(&Action::NoBlock) {
                    if let Some(&b) = blockers.iter().min_by_key(|&&b| s.bp(b)) {
                        return Some(Action::Block { card: b });
                    }
                }
                Some(Action::NoBlock)
            }
            Decision::TriggerCheck { .. } => {
                // トリガーは使う。【レイド】はレイドを優先する。使えないなら使わない。
                legal
                    .iter()
                    .find(|a| matches!(a, Action::UseTrigger { mode: TrigMode::Raid, .. }))
                    .or_else(|| legal.iter().find(|a| matches!(a, Action::UseTrigger { .. })))
                    .or_else(|| legal.iter().find(|a| matches!(a, Action::SkipTrigger { .. })))
                    .cloned()
            }
            // 裏向きのライフは中身が分からないので、どれを選んでも同じ。先頭を選ぶ。
            Decision::PickLife { .. } => legal.iter().find(|a| matches!(a, Action::PickLife { .. })).cloned(),
            // 同時に起きた効果の順番は、先に起きたものから。
            Decision::ResolveOrder { .. } => Some(Action::Resolve { index: 0 }),
            Decision::Select { cands, chosen, min, max, purpose, .. } => {
                Self::select(s, me, cands, chosen, *min, *max, purpose)
            }
            Decision::YesNo { purpose, .. } => Some(match purpose {
                // 移す先のない「一番上のカードを移す」は、手札を捨てるだけになるので使わない（rule-v6）。
                YesNoFor::May { ctx, steps, .. } if level() >= 6 && !transfer_possible(s, *ctx, steps) => Action::No,
                // 自分のターンの「〜してもよい」は、使った場合と使わない場合でターンの終わりまで先読みして比べる（rule-v6）。
                // 手札を場外に置いて引くだけの「〜してもよい」（蛇切縄の【登場時】など）は、置ける中に安いキャラがなければ使わない。
                YesNoFor::May { steps, .. } if level() >= 6 && s.active == me && !cheap_discard_ok(s, me, steps) => Action::No,
                YesNoFor::May { .. } if level() >= 6 && s.active == me && LOOKAHEAD.with(|l| l.get()) == 0 => {
                    Self::best_of(s, me, &[Action::Yes, Action::No])
                }
                // 先読みの中では、使った場合と使わない場合の1手先の点数で比べ、使わないほうがはっきり高いときだけ使わない。
                // 前は先読みの中では必ず使っていたので、0アグネスタキオンをエナジーLに置いても【登場時】で自分を退場させる
                // 前提で読み、「置いてから3ダイワスカーレットを出す」手が見えていなかった（2026-12-15 のログ）。
                YesNoFor::May { .. } if level() >= 6 && s.active == me => {
                    let v = |a: &Action| Self::try_main(s, me, a).map_or(f32::MIN, |(_, v)| v);
                    if v(&Action::No) > v(&Action::Yes) + 0.01 {
                        Action::No
                    } else {
                        Action::Yes
                    }
                }
                YesNoFor::May { .. } | YesNoFor::PayAp { .. } | YesNoFor::ReplaceLeave { .. } => Action::Yes,
                // 身代わり（4レイドラム）は、守るキャラのほうが必要エナジーが大きいときだけ。
                YesNoFor::SubstituteKo { card, sub } => {
                    if s.cards[*card as usize].def.req > s.cards[*sub as usize].def.req {
                        Action::Yes
                    } else {
                        Action::No
                    }
                }
                YesNoFor::RaidToFront { .. } => {
                    if pl.front.len() < LINE_MAX {
                        Action::Yes
                    } else {
                        Action::No
                    }
                }
            }),
            Decision::Choice { n, purpose, .. } => Some(Action::ChooseOption {
                index: match purpose {
                    OptionFor::Instead { .. } => 1,
                    OptionFor::ActivateAp { .. } | OptionFor::Mill { .. } => n - 1,
                    // 2つまで選べるなら両方。1つだけなら、自分のメインフェイズ中は、選んだあとの盤面の点数で比べる
                    // （ご神体の退場時の「必要エナジー−3」と「【狙い撃ち】」など）。それ以外は上の選択肢。
                    OptionFor::Choose { sets, .. } => {
                        if sets.last().is_some_and(|x| x.len() > 1) {
                            n - 1
                        } else if level() >= 5 && s.active == me && s.phase == Phase::Main {
                            Self::best_option(s, me, *n)
                        } else {
                            0
                        }
                    }
                    // 山札に一番多く残っている必要エナジーを指定する（見えているカードを除いた残りから数える）。
                    OptionFor::Declare { .. } => Self::likely_req(s, me),
                    // 登場させられるなら、レイドを優先し、なければフロントLに出す。
                    OptionFor::RevealPlay { raid_onto, .. } => {
                        if raid_onto.is_empty() {
                            1
                        } else {
                            3
                        }
                    }
                    OptionFor::PlaceLine { raid_onto, .. } if !raid_onto.is_empty() => 2,
                    OptionFor::PlaceLine { .. } => {
                        let color = Self::color(s, me);
                        if pl.energy.len() < LINE_MAX && s.energy(me, color) < energy_goal(s, me) {
                            1
                        } else {
                            0
                        }
                    }
                },
            }),
            Decision::Remove { cands, .. } => cands.iter().min_by_key(|&&c| s.bp(c)).map(|&card| Action::Remove { card }),
            _ => None,
        }
    }

    /// 先読み用の盤面。自分に見えないカード（自分の山札とライフ）の中身を混ぜ直す。
    /// ライフの枚数と山札の枚数は変えない。`k` を変えると別の混ぜ方になる。
    fn fair_clone(s: &State, me: u8, k: u64) -> State {
        let mut c = s.clone();
        let seed = s.turn as u64 * 2_654_435_761 + s.players[me as usize].hand.iter().map(|&x| x as u64 * 7).sum::<u64>() + k * 97;
        // 効果で山札の上や下に置いたカード（`known_in_deck`）は、位置を知っているのでそのまま残す（rule-v5）。
        // それ以外の山札とライフのカードを混ぜて、空いた場所に入れ直す。
        let keep = |c: &State, id: CardId| level() >= 5 && c.cards[id as usize].known_in_deck;
        let pl = &c.players[me as usize];
        let mut hidden: Vec<CardId> = pl.life.iter().chain(pl.deck.iter().filter(|&&id| !keep(&c, id))).copied().collect();
        Rng::new(seed).shuffle(&mut hidden);
        let n_life = c.players[me as usize].life.len();
        let mut rest = hidden[n_life..].iter().copied();
        let deck: Vec<CardId> = c.players[me as usize].deck.iter().map(|&id| if keep(&c, id) { id } else { rest.next().expect("同じ枚数") }).collect();
        let pl = &mut c.players[me as usize];
        pl.life = hidden[..n_life].to_vec().into();
        pl.deck = deck.into();
        // カードの置き場所の記録も、入れ替えた先に合わせる。
        for (i, &id) in hidden.iter().enumerate() {
            c.cards[id as usize].area = if i < n_life { Area::Life } else { Area::Deck };
        }
        debug_assert!(c.check_invariants().is_ok());
        c
    }

    /// 先読み用の盤面。自分の山札とライフに加えて、相手の山札とライフ（自分には見えない）も混ぜ直す。
    fn fair_clone_both(s: &State, me: u8, k: u64) -> State {
        let mut c = Self::fair_clone(s, me, k);
        let opp = 1 - me as usize;
        let pl = &mut c.players[opp];
        let mut hidden: Vec<CardId> = pl.deck.iter().chain(&pl.life).copied().collect();
        Rng::new(s.turn as u64 * 40_503 + k * 7_919 + 11).shuffle(&mut hidden);
        let n_life = pl.life.len();
        pl.life = hidden[..n_life].to_vec().into();
        pl.deck = hidden[n_life..].to_vec().into();
        for (i, &id) in hidden.iter().enumerate() {
            c.cards[id as usize].area = if i < n_life { Area::Life } else { Area::Deck };
        }
        debug_assert!(c.check_invariants().is_ok());
        c
    }

    /// 次にアタックするキャラ（rule-v4）。
    ///
    /// アタックできるキャラそれぞれについて、相手のライフと山札を混ぜ直して
    /// 自分のターンの終わりまで4通り先読みし、相手のターンが始まるときの盤面の点数の平均が一番高いものを選ぶ。
    /// 相手のライフから出るトリガー（除去、レイド、アクティブ）への備えが、先読みの中で比べられる。
    fn attack_v4(s: &State, me: u8, legal: &[Action]) -> Action {
        const SAMPLES: u64 = 4;
        let mut best = (f32::MIN, Action::EndAttack);
        // 点数が同じならBPの高いキャラから（rule-v3 と同じ順）。
        // 【狙い撃ち】のアタック（相手のキャラを指定する）も候補に入れる（rule-v5）。
        let mut order: Vec<Action> = legal
            .iter()
            .filter(|a| matches!(a, Action::Attack { .. }) || (level() >= 5 && matches!(a, Action::Snipe { .. })))
            .cloned()
            .collect();
        order.sort_by_key(|a| match a {
            Action::Attack { card } | Action::Snipe { card, .. } => -s.bp(*card),
            _ => 0,
        });
        // 「アタックを終える（2点止め）」も比べてみたが、NPC同士で弱くなったので候補に入れない。
        if order.len() <= 1 {
            return order.pop().unwrap_or(Action::EndAttack);
        }
        for a in order {
            let mut sum = 0.0;
            for k in 0..SAMPLES {
                let mut c = Self::fair_clone_both(s, me, k);
                if c.step(&a).is_err() {
                    sum = f32::MIN;
                    break;
                }
                in_lookahead(|| {
                    let mut agent = RuleAgent;
                    for _ in 0..2000 {
                        if c.is_over() || c.active != me {
                            break;
                        }
                        let legal = c.legal_actions();
                        let x = agent.choose(&c, &legal);
                        if c.step(&x).is_err() {
                            break;
                        }
                    }
                });
                sum += Self::value(&c, me);
            }
            if sum > best.0 + 0.01 {
                best = (sum, a);
            }
        }
        best.1
    }

    /// 自分のメインフェイズの途中の選択を試した盤面 `c` の値打ち。メインフェイズに戻るまで進めて点数を付ける。
    /// rule-v6 からは、先読みの外なら、戻ったあと1手ずつ一番点の上がる手を選んでメインフェイズを終えるまで続ける
    /// （ご神体を退場させて8レイド撫子を出す、のように、選んだ結果が次の手で効くことがあるため）。
    fn main_followup(mut c: State, me: u8) -> f32 {
        let back = Self::advance_to_main(&mut c, me);
        if back && level() >= 6 && LOOKAHEAD.with(|l| l.get()) == 0 {
            Self::greedy_main(c, me)
        } else {
            Self::value(&c, me)
        }
    }

    /// 自分のターンの途中の判断で、`opts` を1つずつ試し、ターンの終わりまでNPCの手で進めたときの点数が一番高いもの
    /// （同じなら前のもの）。両者の山札とライフを混ぜ直して2通りの合計で比べる（rule-v6）。
    fn best_of(s: &State, me: u8, opts: &[Action]) -> Action {
        const SAMPLES: u64 = 2;
        let mut best = (f32::MIN, opts[0].clone());
        for a in opts {
            let mut sum = 0.0;
            for k in 0..SAMPLES {
                let mut c = Self::fair_clone_both(s, me, k);
                if c.step(a).is_err() {
                    sum = f32::MIN;
                    break;
                }
                Self::play_out_my_turn(&mut c, me);
                sum += Self::value(&c, me);
            }
            if sum > best.0 + 0.01 {
                best = (sum, a.clone());
            }
        }
        best.1
    }

    /// 自分のターンが終わるまで、NPCの手で進める。
    fn play_out_my_turn(c: &mut State, me: u8) {
        in_lookahead(|| {
            let mut agent = RuleAgent;
            for _ in 0..2000 {
                if c.is_over() || c.active != me {
                    break;
                }
                let legal = c.legal_actions();
                let x = agent.choose(c, &legal);
                if c.step(&x).is_err() {
                    break;
                }
            }
        });
    }

    /// 選択肢を1つずつ選んでみて、メインフェイズに戻ったときの点数が一番高いもの（同じなら上のもの）。
    /// 山札の順番は知らないことにするため、自分の山札とライフを混ぜ直してから試す（どの選択肢も同じ混ぜ方）。
    fn best_option(s: &State, me: u8, n: u8) -> u8 {
        let mut best = (f32::MIN, 0);
        let base = Self::fair_clone(s, me, 0);
        for i in 0..n {
            let mut c = base.clone();
            if c.step(&Action::ChooseOption { index: i }).is_err() {
                continue;
            }
            let v = Self::main_followup(c, me);
            if v > best.0 + 0.01 {
                best = (v, i);
            }
        }
        best.1
    }

    /// 自分のターンが始まるまで（相手のターンの残りを）NPCの手で進める。
    fn play_out_opp_turn(st: &mut State, me: u8) {
        in_lookahead(|| {
            let mut agent = RuleAgent;
            for _ in 0..2000 {
                if st.is_over() || (st.active == me && !matches!(st.phase, Phase::End)) {
                    return;
                }
                let legal = st.legal_actions();
                let a = agent.choose(st, &legal);
                if st.step(&a).is_err() {
                    return;
                }
            }
        })
    }

    /// 効果を処理した直後の盤面 `c` の値打ち。
    /// 自分のメインフェイズならメインフェイズに戻るまで、相手のターンなら自分のターンが来るまで進めてから点数を付ける。
    fn value_after_effect(mut c: State, me: u8) -> f32 {
        if c.active == me && c.phase == Phase::Main {
            Self::advance_to_main(&mut c, me);
        } else if c.active != me {
            Self::play_out_opp_turn(&mut c, me);
        }
        Self::value(&c, me)
    }

    /// ブロックするか（rule-v4）。
    ///
    /// 負けずに止められるキャラがいれば、その中で一番BPの低いキャラで止める（止めても失うものがない）。
    /// いなければ、「ブロックしない」と「負けるキャラで受ける」それぞれで、相手のターンの残りを先読みし、
    /// 自分のターンが来たときの盤面の点数を比べる。ライフで受けたときのトリガーも先読みの中で処理する。
    /// 自分のライフと山札の中身は知らないことにするため、混ぜ直して4通りの平均を取る。
    fn block_v4(s: &State, me: u8, attacker: CardId, legal: &[Action]) -> Action {
        const SAMPLES: u64 = 4;
        let abp = s.bp(attacker);
        let blockers: Vec<CardId> =
            legal.iter().filter_map(|a| if let Action::Block { card } = a { Some(*card) } else { None }).collect();
        if let Some(&b) = blockers.iter().filter(|&&b| s.bp(b) > abp).min_by_key(|&&b| s.bp(b)) {
            return Action::Block { card: b };
        }
        // 点数が同じなら（どちらでも負けると読めたときなど）、BPの低いキャラで受けるほうを選ぶ。
        let mut order: Vec<Action> = blockers.iter().map(|&card| Action::Block { card }).collect();
        order.sort_by_key(|a| if let Action::Block { card } = a { s.bp(*card) } else { 0 });
        let can_skip = legal.contains(&Action::NoBlock);
        let fallback = if can_skip { Action::NoBlock } else { order.first().cloned().unwrap_or(Action::NoBlock) };
        if can_skip {
            order.push(Action::NoBlock);
        }
        let mut best = (f32::MIN, fallback);
        for a in order {
            let mut sum = 0.0;
            for k in 0..SAMPLES {
                let mut c = Self::fair_clone(s, me, k);
                if c.step(&a).is_err() {
                    sum = f32::MIN;
                    break;
                }
                Self::play_out_opp_turn(&mut c, me);
                sum += Self::value(&c, me);
            }
            if sum > best.0 + 0.01 {
                best = (sum, a);
            }
        }
        best.1
    }

    /// 自分の次の判断がメインフェイズに戻るまで（またはメインフェイズが終わるまで）、NPCの手で進める。
    /// メインフェイズに戻ったら true。
    fn advance_to_main(st: &mut State, me: u8) -> bool {
        in_lookahead(|| {
            let mut agent = RuleAgent;
            for _ in 0..300 {
                if st.is_over() || st.active != me {
                    return false;
                }
                match st.decision {
                    Decision::Main { player } if player == me => return true,
                    Decision::Attack { .. } => return false,
                    _ => {}
                }
                let legal = st.legal_actions();
                let a = agent.choose(st, &legal);
                if st.step(&a).is_err() {
                    return false;
                }
            }
            false
        })
    }

    /// メインフェイズの1手 `a` を試した盤面。うまく試せなければ None。
    fn try_main(st: &State, me: u8, a: &Action) -> Option<(State, f32)> {
        let mut c = st.clone();
        c.step(a).ok()?;
        Self::advance_to_main(&mut c, me);
        let v = Self::value(&c, me);
        Some((c, v))
    }

    fn value(st: &State, me: u8) -> f32 {
        let w = Weights { life_curve: level() >= 4, ..Weights::default() };
        let hand = eval::score(st, me, &w, energy_goal(st, me)) + nadeko8_ready(st, me);
        if level() >= 9 {
            Self::blended_value(st, me, hand)
        } else {
            hand
        }
    }

    /// 勝率モデルと手作りの点数を合わせた点数（rule-v9）。勝率1ポイントを1点、手作りの1点を `HAND_WEIGHT` 点と数える。
    ///
    /// モデルは、メインフェイズを終えたあとの盤面で勝率を予測する。途中の盤面のままだと、使っていないAPがまだ使えるものとして
    /// 高く予測され、何もせずに終える手が良く見えてしまうため。
    /// 手作りの点数は「このターンのアタック」も数えるので、終える前の盤面で付ける。
    fn blended_value(st: &State, me: u8, hand: f32) -> f32 {
        // 勝ち負けが決まった盤面は、どの途中の盤面よりも高く（低く）する。
        let over = |s: &State| if s.winner == Some(me) { 10_000.0 } else { -10_000.0 };
        if st.is_over() {
            return over(st);
        }
        let mut end = None;
        if matches!(st.decision, Decision::Main { player } if player == me) {
            let mut c = st.clone();
            if c.step(&Action::EndMain).is_ok() {
                if c.is_over() {
                    return over(&c);
                }
                end = Some(c);
            }
        }
        let x = crate::features::extract(end.as_ref().unwrap_or(st), me);
        100.0 * crate::gbdt::value_model().predict(&x) + HAND_WEIGHT * hand
    }

    /// メインフェイズの手を先読みで選ぶ。戻り値は（このメインフェイズを終えたときの点数, 最初の1手）。
    ///
    /// 選べる手はすべて1手ずつ試し、点数の高い `SEARCH_WIDTH` 個だけ次の手を読む（`depth` 回まで）。
    /// rule-v7 からは、いま選ぶ手（1手目）だけは全部、次の手を読む（`search_width`）。
    /// 読み切ったあとは、1手ずつ一番点の上がる手を選んでいき（`greedy_main`）、どの手でも点が上がらなくなったら終える。
    /// 山札の順番は知らないことにするため、最初に自分の山札を混ぜ直してから読む。
    ///
    /// 混ぜ方が1通りだけだと、読みの中でたまたま引いたカードの当たり外れで手の良し悪しが変わる。
    /// rule-v8 では混ぜ方を `MAIN_SAMPLES` 通り試し、1手目ごとに点数を平均して比べる。
    fn search_main(s: &State, me: u8, depth: u32) -> (f32, Option<Action>) {
        let seed = s.turn as u64 * 7_919 + s.players[me as usize].hand.iter().map(|&c| c as u64 * 31).sum::<u64>();
        // 山札だけを混ぜ直した盤面。`k` 番目の混ぜ方で、0番目は rule-v7 までと同じ。
        let shuffled = |k: u64| {
            let mut st = s.clone();
            shuffle_deck(&mut st, me, &mut Rng::new(seed + k * 1_000_003));
            st
        };
        if level() < 8 || depth == 0 {
            return Self::search_from(&shuffled(0), me, depth);
        }
        // 同じことになる手は1つだけ読む。どの手も、同じ混ぜ方の組で比べる。
        let mut seen = Vec::new();
        let mut acts: Vec<(Action, f32)> = Vec::new();
        for a in s.legal_actions().into_iter().filter(|a| *a != Action::EndMain) {
            let k = same_move_key(s, &a);
            if k.is_some() && seen.contains(&k) {
                continue;
            }
            seen.push(k);
            acts.push((a, 0.0));
        }
        for k in 0..MAIN_SAMPLES {
            let st = shuffled(k);
            for (a, sum) in &mut acts {
                *sum += match Self::try_main(&st, me, a) {
                    Some((c, _)) if matches!(c.decision, Decision::Main { player } if player == me) && !c.is_over() => {
                        Self::search_from(&c, me, depth - 1).0
                    }
                    Some((_, v)) => v,
                    None => f32::NEG_INFINITY,
                };
            }
        }
        let mut best = (Self::value(s, me), None);
        for (a, sum) in acts {
            let v = sum / MAIN_SAMPLES as f32;
            // わずかな差では手を増やさない。
            if v > best.0 + 0.01 {
                best = (v, Some(a));
            }
        }
        best
    }

    fn search_from(st: &State, me: u8, depth: u32) -> (f32, Option<Action>) {
        let stop = Self::value(st, me);
        let mut kids: Vec<(f32, State, Action)> = st
            .legal_actions()
            .into_iter()
            .filter(|a| *a != Action::EndMain)
            .filter_map(|a| Self::try_main(st, me, &a).map(|(c, v)| (v, c, a)))
            .collect();
        kids.sort_by(|a, b| b.0.total_cmp(&a.0));
        if level() >= 6 {
            // 同じことになる手（同じカードを、同じ種類の別のキャラにレイドするなど）は1つだけ読む。
            let mut seen = Vec::new();
            kids.retain(|(_, _, a)| {
                let k = same_move_key(st, a);
                if k.is_some() && seen.contains(&k) {
                    return false;
                }
                seen.push(k);
                true
            });
        }
        let mut best = (stop, None);
        for (i, (v, child, a)) in kids.into_iter().enumerate() {
            // 相手のキャラのBPを下げただけの手（4レイドブラック羽川の【起動メイン】や【登場時】など）は、その場では
            // 点が変わらなくても、続く除去を軽くすることがある。順位に関係なく続きを読む。
            let setup = level() >= 6 && weakens_opp(st, &child, me);
            let at_main = matches!(child.decision, Decision::Main { player } if player == me) && !child.is_over();
            let total = if !at_main {
                v
            } else if depth > 0 && (i < search_width(depth) || setup || (is_ap_ramp(st, &a) && ramp_on(st, me))) {
                // APカードをアクティブにするイベントは、使ったその場では点が下がるので、順位に関係なく続きを読む。
                Self::search_from(&child, me, depth - 1).0
            } else if depth == 0 && (i == 0 || setup || (is_ap_ramp(st, &a) && ramp_on(st, me))) {
                Self::greedy_main(child, me)
            } else {
                // 読まない手は、その1手の点数で比べる。
                v
            };
            // わずかな差では手を増やさない。
            if total > best.0 + 0.01 {
                best = (total, Some(a));
            }
        }
        best
    }

    /// 1手ずつ、一番点の上がる手を選んでメインフェイズを終えるまで進めたときの点数。
    fn greedy_main(st: State, me: u8) -> f32 {
        Self::greedy_main_inner(st, me, true)
    }

    /// `ramp` が true なら、APカードをアクティブにするイベントは、使ったあとの続き（ここから先の `greedy`）の点数で比べる。
    fn greedy_main_inner(mut st: State, me: u8, ramp: bool) -> f32 {
        for _ in 0..20 {
            let stop = Self::value(&st, me);
            let best = st
                .legal_actions()
                .into_iter()
                .filter(|a| *a != Action::EndMain)
                .filter_map(|a| {
                    let (c, v) = Self::try_main(&st, me, &a)?;
                    let at_main = matches!(c.decision, Decision::Main { player } if player == me) && !c.is_over();
                    if ramp && at_main && is_ap_ramp(&st, &a) && ramp_on(&st, me) {
                        let follow = Self::greedy_main_inner(c.clone(), me, false);
                        Some((c, follow))
                    } else {
                        Some((c, v))
                    }
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((c, v)) if v > stop + 0.01 => {
                    if c.is_over() || !matches!(c.decision, Decision::Main { player } if player == me) {
                        return v;
                    }
                    st = c;
                }
                _ => return stop,
            }
        }
        Self::value(&st, me)
    }

    /// ターンの初め（エクストラドローのあと）から、このターンのメインフェイズを終えるまで進めたときの点数。
    fn finish_turn_value(mut st: State, me: u8) -> f32 {
        if Self::advance_to_main(&mut st, me) {
            Self::greedy_main(st, me)
        } else {
            Self::value(&st, me)
        }
    }

    /// メインフェイズの行動の点数。一番高いものを選び、0以下ならメインフェイズを終える。
    fn main_score(s: &State, me: u8, a: &Action) -> i32 {
        let pl = &s.players[me as usize];
        let opp = &s.players[1 - me as usize];
        let color = Self::color(s, me);
        let energy = s.energy(me, color);
        match *a {
            Action::Raid { card, .. } => 100 + s.cards[card as usize].def.bp.unwrap_or(0) as i32 / 100,
            Action::UseEvent { card } => {
                let def = s.cards[card as usize].def;
                let ko_target = opp.front.iter().any(|&c| s.bp(c) >= 3000);
                match def.no.as_str() {
                    // 相手のキャラを退場・レストにするイベント
                    "UA59BT/UPD-1-031" | "UA59BT/UPD-1-098" => {
                        if ko_target {
                            80
                        } else {
                            -1
                        }
                    }
                    // APカードをアクティブにするイベント: レストのAPがあり、ほかに出せるカードがあるとき
                    "UA59BT/UPD-1-029" | "UA59BT/UPD-1-099" => {
                        if pl.ap_total - pl.ap_active >= 2 && pl.hand.len() >= 3 {
                            30
                        } else {
                            -1
                        }
                    }
                    // ロード・オブ・ウオッカ: 手札にレイドできるカードがあるとき
                    "UA59BT/UPD-1-100" => {
                        let raider = pl.hand.iter().any(|&c| c != card && !s.raid_targets(me, c).is_empty());
                        if raider && pl.ap_active >= 2 {
                            90
                        } else {
                            -1
                        }
                    }
                    _ => 10,
                }
            }
            Action::Play { card, line } => {
                let def = s.cards[card as usize].def;
                let full = s.line(me, line).len() >= LINE_MAX;
                if full {
                    return -1;
                }
                match line {
                    Line::Energy if energy < energy_goal(s, me) => 50 + def.gen.unwrap_or(0) as i32 * 10 - def.bp.unwrap_or(0) as i32 / 1000,
                    Line::Energy => -1,
                    Line::Front => 40 + def.bp.unwrap_or(0) as i32 / 500,
                }
            }
            Action::Activate { card, ability } => Self::activate_move_score(s, me, card, ability),
            _ => 0,
        }
    }

    /// 山札に残っていそうな必要エナジーのうち、一番多いもの（自分に見えないカードから数える）。
    fn likely_req(s: &State, me: u8) -> u8 {
        let mut count = [0u32; 16];
        for c in s.cards.iter().filter(|c| c.owner == me) {
            if matches!(c.area, crate::engine::Area::Deck | crate::engine::Area::Life) {
                count[(c.def.req as usize).min(15)] += 1;
            }
        }
        (0..16).max_by_key(|&i| count[i]).unwrap_or(0) as u8
    }

    fn select(
        s: &State,
        me: u8,
        cands: &[CardId],
        chosen: &[CardId],
        min: u8,
        max: u8,
        purpose: &SelectFor,
    ) -> Option<Action> {
        let done = chosen.len() >= min as usize;
        let full = chosen.len() >= max as usize;
        let rest: Vec<CardId> = cands.iter().copied().filter(|c| !chosen.contains(c)).collect();
        let take = |c: Option<CardId>| -> Option<Action> {
            match c {
                Some(card) if !full => Some(Action::Select { card }),
                _ if done => Some(Action::DoneSelecting),
                _ => rest.first().map(|&card| Action::Select { card }),
            }
        };
        let by = |f: &dyn Fn(CardId) -> i32| rest.iter().copied().max_by_key(|&c| f(c));
        match purpose {
            SelectFor::ActOn { acts, .. }
                if acts.iter().all(|a| matches!(a, Act::MoveLine)) && !legacy() && chosen.is_empty() && s.active == me && s.phase == Phase::Main =>
            {
                // 自分のメインフェイズなら、動かす候補（と、選ばなくてよいなら「動かさない」）をそれぞれ試し、点数の高いほうを選ぶ。
                let mut opts: Vec<Option<CardId>> = rest.iter().copied().map(Some).collect();
                if done {
                    opts.push(None);
                }
                let seed = s.turn as u64 * 15_485_863 + s.players[me as usize].hand.iter().map(|&c| c as u64 * 13).sum::<u64>();
                let tried = opts.into_iter().filter_map(|o| {
                    let mut c = s.clone();
                    // 山札の順番は知らないことにするため、混ぜ直してから試す（どの候補も同じ混ぜ方）。
                    shuffle_deck(&mut c, me, &mut Rng::new(seed));
                    match o {
                        Some(card) => {
                            c.step(&Action::Select { card }).ok()?;
                            if matches!(c.decision, Decision::Select { .. }) {
                                c.step(&Action::DoneSelecting).ok()?;
                            }
                        }
                        None => c.step(&Action::DoneSelecting).ok()?,
                    }
                    Self::advance_to_main(&mut c, me);
                    Some((Self::value(&c, me), o))
                });
                match tried.max_by(|a, b| a.0.total_cmp(&b.0)) {
                    Some((_, Some(card))) => Some(Action::Select { card }),
                    Some((_, None)) => Some(Action::DoneSelecting),
                    None => take(rest.first().copied()),
                }
            }
            SelectFor::ActOn { acts, .. } if acts.iter().all(|a| matches!(a, Act::MoveLine)) => {
                // 自分のキャラ1枚を別ラインへ（1オグリ、3タマモ、2タマモ（ドロー） など）。得になるキャラがいれば動かす。
                if !chosen.is_empty() && done {
                    return Some(Action::DoneSelecting);
                }
                match Self::best_single_move(s, me, &rest) {
                    Some((gain, card)) if gain > 0 || !done => Some(Action::Select { card }),
                    _ if done => Some(Action::DoneSelecting),
                    _ => rest.first().map(|&card| Action::Select { card }),
                }
            }
            SelectFor::ActOn { acts, ctx, .. } => {
                // BPを下げる効果で、相手のキャラが退場するなら（BP0以下になるなら）その中で一番厄介なキャラを優先する。
                let bp_down: i32 = acts
                    .iter()
                    .map(|a| match a {
                        Act::Bp { amount, per_step: None } => *amount,
                        Act::Bp { amount, per_step: Some(p) } => {
                            let k = s.ctxs.get(*ctx).and_then(|x| x.results.iter().rev().find(|r| r.id == p)).map_or(0, |r| r.picked.len());
                            amount * k as i32
                        }
                        _ => 0,
                    })
                    .sum();
                let opp_side = rest.first().is_some_and(|&c| s.cards[c as usize].owner != me);
                let good_for_target = acts.iter().all(|a| matches!(a, Act::Activate | Act::Bp { .. } | Act::Grant { .. }));
                if opp_side && level() >= 4 && chosen.is_empty() && LOOKAHEAD.with(|l| l.get()) == 0 {
                    // 相手のキャラは、候補ごとに効果を試し、盤面の点数＋厄介さの一番高いキャラを選ぶ。
                    let mut opts: Vec<Option<CardId>> = rest.iter().copied().map(Some).collect();
                    if done {
                        opts.push(None);
                    }
                    let tried = opts.into_iter().filter_map(|o| {
                        let mut c = Self::fair_clone(s, me, 0);
                        match o {
                            Some(card) => {
                                c.step(&Action::Select { card }).ok()?;
                                if matches!(c.decision, Decision::Select { .. }) {
                                    c.step(&Action::DoneSelecting).ok()?;
                                }
                            }
                            None => c.step(&Action::DoneSelecting).ok()?,
                        }
                        let v = Self::value_after_effect(c, me);
                        Some((v + o.map_or(0.0, |card| 0.5 * eval::lingering(s, card)), o))
                    });
                    match tried.max_by(|a, b| a.0.total_cmp(&b.0)) {
                        Some((_, Some(card))) => Some(Action::Select { card }),
                        Some((_, None)) => Some(Action::DoneSelecting),
                        None => take(by(&|c| s.bp(c))),
                    }
                } else if opp_side && bp_down < 0 {
                    // 退場させられるキャラ（厄介な順）を優先し、なければBPの高いものから。
                    take(by(&|c| {
                        if s.bp(c) + bp_down <= 0 {
                            1_000_000 + (eval::lingering(s, c) * 1000.0) as i32 + s.bp(c)
                        } else {
                            s.bp(c)
                        }
                    }))
                } else if opp_side {
                    // 相手のキャラには、BPの高いものから。
                    take(by(&|c| s.bp(c)))
                } else if good_for_target {
                    // 自分のキャラを強くするなら、フロントLのBPの高いキャラ（レストを優先）。
                    if !chosen.is_empty() && done {
                        return Some(Action::DoneSelecting);
                    }
                    take(by(&|c| {
                        let front = s.cards[c as usize].area == crate::engine::Area::Front;
                        s.bp(c) + if front { 10_000 } else { 0 } + if s.cards[c as usize].rested { 5_000 } else { 0 }
                    }))
                } else if level() >= 5 && !opp_side && chosen.is_empty() && s.active == me && s.phase == Phase::Main {
                    // 自分のカードを退場させるなど（解呪の儀式で退場させるフィールドなど）は、自分のメインフェイズなら
                    // 候補ごとに試し、メインフェイズに戻ったときの点数が一番高いものを選ぶ（rule-v5）。
                    let mut opts: Vec<Option<CardId>> = rest.iter().copied().map(Some).collect();
                    if done {
                        opts.push(None);
                    }
                    let base = Self::fair_clone(s, me, 0);
                    let tried = opts.into_iter().filter_map(|o| {
                        let mut c = base.clone();
                        match o {
                            Some(card) => {
                                c.step(&Action::Select { card }).ok()?;
                                if matches!(c.decision, Decision::Select { .. }) {
                                    c.step(&Action::DoneSelecting).ok()?;
                                }
                            }
                            None => c.step(&Action::DoneSelecting).ok()?,
                        }
                        Some((Self::main_followup(c, me), o))
                    });
                    let mut best: Option<(f32, Option<CardId>)> = None;
                    for (v, o) in tried {
                        if best.as_ref().is_none_or(|b| v > b.0 + 0.01) {
                            best = Some((v, o));
                        }
                    }
                    match best {
                        Some((_, Some(card))) => Some(Action::Select { card }),
                        Some((_, None)) => Some(Action::DoneSelecting),
                        None if done => Some(Action::DoneSelecting),
                        None => take(by(&|c| -s.bp(c))),
                    }
                } else if done {
                    // 自分のキャラを動かす・退場させるなどは、選ばなくてよいなら選ばない。
                    Some(Action::DoneSelecting)
                } else {
                    take(by(&|c| -s.bp(c)))
                }
            }
            // 一番上のカードを移す先（4レイドブラック羽川のアタック終了時）。先読みでは、BPの一番低い羽川（打点になりにくい）に移す。
            // 先読みの外では、移す先ごとにターンの終わりまで試して比べる（rule-v6）。
            SelectFor::Transfer { .. } if level() >= 6 => {
                if !chosen.is_empty() {
                    return Some(Action::DoneSelecting);
                }
                if LOOKAHEAD.with(|l| l.get()) == 0 && s.active == me && rest.len() > 1 {
                    let opts: Vec<Action> = rest.iter().map(|&card| Action::Select { card }).collect();
                    Some(Self::best_of(s, me, &opts))
                } else {
                    take(by(&|c| -s.bp(c)))
                }
            }
            SelectFor::Transfer { .. } => take(rest.first().copied()),
            // 山札の上に戻す順番: 残したいカードほど後に選ぶ（最後に選んだカードが一番上）。
            SelectFor::LookOrder { .. } => take(by(&|c| -keep_value(s, c))),
            SelectFor::ToRemoved { ctx, id } => {
                // BPを下げて退場させられるなら、その枚数だけリムーブする（5レイド一護）。
                let want = id.and_then(|id| cards_to_ko(s, me, *ctx, id, max as usize)).unwrap_or(0);
                if done && chosen.len() >= want {
                    return Some(Action::DoneSelecting);
                }
                take(by(&|c| -keep_value(s, c)))
            }
            SelectFor::Fetch { ctx, id, to: crate::card::Dest::Trash }
                if cands.iter().all(|&c| s.cards[c as usize].area == Area::Hand) =>
            {
                // 手札を場外に置く枚数に比例してBPを下げる（5レイドブラック羽川）。手札2枚まで（レイド状態のキャラなら3枚まで）で退場させられるなら置く。
                let want = id
                    .and_then(|id| {
                        let n = cards_to_ko(s, me, *ctx, id, max as usize)?;
                        let src = s.ctxs[*ctx].source;
                        let t = s.ctxs[*ctx].results.iter().flat_map(|r| r.picked.iter()).copied().find(|&c| s.cards[c as usize].owner != me && c != src);
                        let cap = if t.is_some_and(|t| s.is_raided(t)) { 3 } else { 2 };
                        (n <= cap).then_some(n)
                    })
                    .unwrap_or(0);
                if done && chosen.len() >= want {
                    return Some(Action::DoneSelecting);
                }
                take(by(&|c| -keep_value(s, c)))
            }
            SelectFor::LookPick { .. } | SelectFor::PlayFromHand { .. } | SelectFor::Fetch { .. } => {
                if !chosen.is_empty() && done {
                    return Some(Action::DoneSelecting);
                }
                take(by(&|c| keep_value(s, c)))
            }
            SelectFor::Discard { .. }
            | SelectFor::HandLimit
            | SelectFor::ActivateDiscard { .. }
            | SelectFor::HandToTop { .. }
            | SelectFor::ProtectCost
            | SelectFor::DiscardRecord { .. } => {
                take(by(&|c| -discard_keep(s, me, c, &rest)))
            }
            SelectFor::MassMove => {
                // 006 のアタックフェイズ終了時の移動。移動フェイズと同じ考え方で組み合わせを決める。
                let plan = Self::best_plan(s, me, cands);
                match plan.iter().find(|c| !chosen.contains(c)) {
                    Some(&card) if !full => Some(Action::Select { card }),
                    _ if done => Some(Action::DoneSelecting),
                    _ => rest.first().map(|&card| Action::Select { card }),
                }
            }
            SelectFor::RaidTarget { .. } | SelectFor::RaidOntoSelf { .. } => take(rest.first().copied()),
        }
    }
}

/// 結果が同じになる手をまとめるための鍵（rule-v6）。まとめない手は None。
///
/// レイドは「出すカードの種類」と「重ねる先のキャラの種類・場所・状態」が同じなら同じ手とみなす。
/// 手札から出す・使う手は、カードの種類と出す場所が同じなら同じ手とみなす。
fn same_move_key(st: &State, a: &Action) -> Option<(u8, String, String, u32)> {
    let no = |c: CardId| st.cards[c as usize].def.no.clone();
    match *a {
        Action::Raid { card, onto } => {
            let o = &st.cards[onto as usize];
            if !o.under.is_empty() || o.bp_mod != 0 || !o.grants.is_empty() || o.frozen || o.move_lock.is_some() {
                return None;
            }
            Some((0, no(card), no(onto), o.area as u32 * 2 + o.rested as u32))
        }
        Action::Play { card, line } => Some((1, no(card), String::new(), line as u32)),
        Action::UseEvent { card } => Some((2, no(card), String::new(), 0)),
        _ => None,
    }
}

/// `before` から `after` で、相手のフロントLに残っているキャラのBPが下がったか（rule-v6）。
fn weakens_opp(before: &State, after: &State, me: u8) -> bool {
    let opp = 1 - me as usize;
    let down = |st: &State| -> i32 {
        st.players[opp].front.iter().map(|&c| st.cards[c as usize].bp_mod.min(0)).sum()
    };
    let alive = |st: &State| st.players[opp].front.len();
    alive(after) == alive(before) && down(after) < down(before)
}

/// 「〜してもよい」の中に一番上のカードを移す効果があるなら、移す先がいるか（rule-v6）。移す効果がなければ true。
fn transfer_possible(s: &State, ctx: usize, steps: &[Step]) -> bool {
    fn find(steps: &[Step]) -> Option<&crate::card::Filter> {
        steps.iter().find_map(|st| match st {
            Step::TransferTop { filter } => Some(filter),
            Step::Group { steps, .. } | Step::May { steps, .. } => find(steps),
            _ => None,
        })
    }
    let Some(filter) = find(steps) else { return true };
    let Some(x) = s.ctxs.get(ctx) else { return true };
    let src = x.source;
    let owner = x.controller as usize;
    s.players[owner].front.iter().any(|&c| c != src && !s.is_raided(c) && s.matches(c, filter))
}
