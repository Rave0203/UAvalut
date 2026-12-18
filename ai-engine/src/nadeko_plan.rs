//! 撫子のデッキ: 「このターンに8レイド撫子を出す手順」を探す（rule-v7。docs/npc.md の21章）。
//!
//! NPCのメインフェイズの先読みは、点数の高い手だけ続きを読み、効果の途中の選択（どのフィールドを割るか、
//! 満杯のラインからどれを外すか）は決まった選び方で進める。8レイド撫子を出す手順は
//! 「黄2のカードをエナジーLに置く → ご神体を割る → レイド」のように何手もかかり、途中の手は点数が上がらないので、
//! 先読みでは見つからないことが多い。
//! ここでは点数を使わず、「8レイド撫子が場に出たか」だけを目的に、関係のある手と選択を全部試して探す。
//!
//! 引くカードは使わない。探し始めたときに見えているカード（手札、場、場外）だけで出せる手順を返すので、
//! 山札の順番を覗くことにはならない。`RuleAgent`（rule-v7）がこの手順を使う。比べるときは、環境変数 `UA_NADEKO_PLAN=0` で止められる。
use crate::card::{CardType, Line};
use crate::engine::{Action, Area, CardId, Decision, Phase, SelectFor, State};

const NADEKO8: &str = "MGS-2-005";
const GOSHINTAI: &str = "MGS-2-012";
const KAIJU: &str = "MGS-1-029";
const TASHINAMI: &str = "MGS-1-033";
const ARARAGI3: &str = "MGS-1-001";

/// 1回の探索で調べる盤面の数の上限。環境変数 `UA_NADEKO_BUDGET` で変えられる。
const BUDGET_DEFAULT: u32 = 4000;

fn is(s: &State, c: CardId, no: &str) -> bool {
    s.cards[c as usize].def.no.ends_with(no)
}

/// 手順探しを使うか。比べるときは、環境変数 `UA_NADEKO_PLAN=0` で止められる。
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("UA_NADEKO_PLAN").map_or(true, |v| v != "0"))
}

fn landed(s: &State, me: u8) -> bool {
    let pl = &s.players[me as usize];
    pl.front.iter().chain(&pl.energy).any(|&c| is(s, c, NADEKO8))
}

/// 探す意味がある場面か。自分のターンのアタックフェイズより前で、8レイド撫子がまだ場にないこと。
/// そのうえで、手順に要るカードが見えていなければ探さない（探しても見つからない場面で時間を使わないため）。
/// - 8レイド撫子が手札にある（レイド先を選んでいる途中なら、使っている途中のカードにある）。
/// - ご神体が手札かエナジーLにある。もう割って「必要エナジー-3」が付いているときも探す。
/// - 割る手段（解呪の儀式か3阿良々木 暦）が手札にある。効果の処理の途中なら、もう使ったあとかもしれないので探す。
pub fn applicable(s: &State, me: u8) -> bool {
    let pl = &s.players[me as usize];
    if pl.deck_key != Some("yellow_nadeko") || s.is_over() || s.active != me || s.decision.player() != Some(me) {
        return false;
    }
    if !matches!(s.phase, Phase::Start | Phase::Move | Phase::Main) || landed(s, me) {
        return false;
    }
    let hand = |no: &str| pl.hand.iter().any(|&c| is(s, c, no));
    let between_cards = matches!(s.decision, Decision::Main { .. } | Decision::Move { .. } | Decision::ExtraDraw { .. });
    let nadeko8 = hand(NADEKO8) || pl.stack.iter().any(|&c| is(s, c, NADEKO8));
    let goshintai = hand(GOSHINTAI) || pl.energy.iter().any(|&c| is(s, c, GOSHINTAI)) || !pl.effects.is_empty();
    let breaker = hand(KAIJU) || hand(ARARAGI3) || !pl.stack.is_empty() || !between_cards;
    nadeko8 && goshintai && breaker
}

struct Search {
    path: Vec<Action>,
    me: u8,
    known: Vec<bool>,
    nodes: u32,
    budget: u32,
}

impl Search {
    /// この場面で試す手（順番は、手順が早く見つかりそうな順）。
    fn candidates(&self, s: &State, main_left: u32) -> Vec<Action> {
        let me = self.me;
        let pl = &s.players[me as usize];
        let legal = s.legal_actions();
        let no = |c: CardId| s.cards[c as usize].def.no.as_str();
        match &s.decision {
            Decision::ExtraDraw { .. } => vec![Action::ExtraDraw { use_it: false }],
            Decision::Move { selected, .. } => {
                let mut v = vec![Action::ConfirmMoves];
                if selected.len() < 2 {
                    let last = selected.iter().copied().max().unwrap_or(0);
                    let mut seen: Vec<(&str, Area)> = Vec::new();
                    for a in &legal {
                        if let Action::ToggleMove { card } = a {
                            let key = (no(*card), s.cards[*card as usize].area);
                            if !selected.contains(card) && (selected.is_empty() || *card > last) && !seen.contains(&key) {
                                seen.push(key);
                                v.push(a.clone());
                            }
                        }
                    }
                }
                v
            }
            Decision::Main { .. } => {
                if main_left == 0 {
                    return Vec::new();
                }
                let has_base = pl.front.iter().chain(&pl.energy).any(|&c| {
                    let d = s.cards[c as usize].def;
                    d.card_type == CardType::Character && d.name.contains("撫子")
                });
                let rested_ap = pl.ap_total - pl.ap_active;
                let mut v: Vec<(u8, Action)> = Vec::new();
                let mut seen: Vec<(u8, &str, u8, &str)> = Vec::new();
                for a in &legal {
                    let (prio, key) = match a {
                        Action::Raid { card, onto } if is(s, *card, NADEKO8) && self.known[*card as usize] => (0, (0, no(*card), s.cards[*onto as usize].area as u8, no(*onto))),
                        Action::UseEvent { card } if self.known[*card as usize] => {
                            if is(s, *card, TASHINAMI) {
                                if rested_ap == 0 {
                                    continue;
                                }
                                (1, (1, no(*card), 0, ""))
                            } else if is(s, *card, KAIJU) {
                                (2, (1, no(*card), 0, ""))
                            } else {
                                continue;
                            }
                        }
                        Action::Play { card, line } if self.known[*card as usize] => {
                            let d = s.cards[*card as usize].def;
                            if d.raid.is_some() || d.req >= 4 {
                                continue;
                            }
                            let nadeko = d.card_type == CardType::Character && d.name.contains("撫子");
                            let prio = match line {
                                Line::Energy if d.gen.unwrap_or(0) >= 2 || is(s, *card, GOSHINTAI) => 3,
                                Line::Energy if d.gen.unwrap_or(0) >= 1 => 5,
                                Line::Front if is(s, *card, ARARAGI3) => 4,
                                Line::Front if nadeko && d.req <= 2 && !has_base => 4,
                                _ => continue,
                            };
                            (prio, (2, no(*card), *line as u8, ""))
                        }
                        _ => continue,
                    };
                    if !seen.contains(&key) {
                        seen.push(key);
                        v.push((prio, a.clone()));
                    }
                }
                v.sort_by_key(|x| x.0);
                v.into_iter().map(|x| x.1).collect()
            }
            Decision::Select { cands, purpose, .. } => {
                let selects: Vec<CardId> = legal.iter().filter_map(|a| if let Action::Select { card } = a { Some(*card) } else { None }).collect();
                let done = legal.contains(&Action::DoneSelecting);
                let mine = cands.iter().all(|&c| s.cards[c as usize].owner == me);
                let mut v: Vec<Action> = Vec::new();
                match purpose {
                    // 手札を場外に置く: 見えているカードを、種類ごとに1枚ずつ、要らなさそうな順に試す。
                    SelectFor::Discard { .. } | SelectFor::DiscardRecord { .. } | SelectFor::ActivateDiscard { .. } => {
                        let mut kinds: Vec<CardId> = Vec::new();
                        for &c in &selects {
                            if self.known[c as usize] && !kinds.iter().any(|&k| no(k) == no(c)) {
                                kinds.push(c);
                            }
                        }
                        let junk = |c: CardId| -> i32 {
                            let d = s.cards[c as usize].def;
                            let copies = pl.hand.iter().filter(|&&h| no(h) == no(c)).count() as i32;
                            let base = if is(s, c, NADEKO8) || is(s, c, GOSHINTAI) || is(s, c, KAIJU) || is(s, c, ARARAGI3) {
                                0
                            } else if d.gen.unwrap_or(0) >= 2 || is(s, c, TASHINAMI) {
                                1
                            } else if d.req <= 1 {
                                2
                            } else {
                                4
                            };
                            base * 10 + copies
                        };
                        kinds.sort_by_key(|&c| std::cmp::Reverse(junk(c)));
                        v.extend(kinds.into_iter().take(4).map(|card| Action::Select { card }));
                        if v.is_empty() {
                            v.extend(selects.first().map(|&card| Action::Select { card }));
                        }
                        if done {
                            v.push(Action::DoneSelecting);
                        }
                    }
                    // 自分のフィールドを割るなど、自分のカードを選ぶ効果: 種類ごとに全部試す。
                    SelectFor::ActOn { .. } if mine => {
                        let mut seen: Vec<&str> = Vec::new();
                        for &c in &selects {
                            if !seen.contains(&no(c)) {
                                seen.push(no(c));
                                v.push(Action::Select { card: c });
                            }
                        }
                        if done {
                            v.push(Action::DoneSelecting);
                        }
                    }
                    // それ以外（相手のキャラを選ぶ、山札から選ぶなど）は手順に関係ないので、1つだけ進める。
                    _ => {
                        if done {
                            v.push(Action::DoneSelecting);
                        } else {
                            v.extend(selects.first().map(|&card| Action::Select { card }));
                        }
                    }
                }
                v
            }
            Decision::YesNo { .. } | Decision::Choice { .. } | Decision::Remove { .. } => legal,
            _ => legal.into_iter().take(1).collect(),
        }
    }

    fn dfs(&mut self, s: &State, main_left: u32) -> bool {
        if landed(s, self.me) {
            return true;
        }
        if s.is_over() || s.active != self.me || s.decision.player() != Some(self.me) || !matches!(s.phase, Phase::Start | Phase::Move | Phase::Main) {
            return false;
        }
        if self.nodes >= self.budget {
            return false;
        }
        self.nodes += 1;
        let is_main = matches!(s.decision, Decision::Main { .. });
        for a in self.candidates(s, main_left) {
            let mut t = s.clone();
            if t.step(&a).is_err() {
                continue;
            }
            if self.dfs(&t, if is_main { main_left - 1 } else { main_left }) {
                self.path.push(a);
                return true;
            }
        }
        false
    }
}

fn known(s: &State) -> Vec<bool> {
    s.cards.iter().map(|c| !matches!(c.area, Area::Deck | Area::Life)).collect()
}

/// `s` から8レイド撫子を出す手順を探す。使ってよいカードは `known` が true のものだけ。
/// 見つかれば、手順の全部（1手目が先頭）。
fn search(s: &State, me: u8, budget: u32, known: &[bool]) -> Option<Vec<Action>> {
    if !applicable(s, me) {
        return None;
    }
    // 短い手順から探す。
    for limit in [3u32, 5, 7] {
        let mut search = Search { path: Vec::new(), me, known: known.to_vec(), nodes: 0, budget };
        if search.dfs(s, limit) {
            search.path.reverse();
            return Some(search.path);
        }
    }
    None
}

/// 見つけた手順の全部（分析とテスト用）。
pub fn full_plan(s: &State, me: u8, budget: u32) -> Option<Vec<Action>> {
    search(s, me, budget, &known(s))
}

/// 手順が見つかれば、その1手目。
pub fn first_step(s: &State, me: u8, budget: u32) -> Option<Action> {
    full_plan(s, me, budget).and_then(|p| p.into_iter().next())
}

static BUDGET: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

/// NPCが選んだ手 `default` を、手順を壊さないなら そのまま、壊すなら手順の1手目に置き換える。
/// 手順がなければ None（NPCの手のまま）。
pub fn adjust(s: &State, me: u8, default: &Action) -> Option<Action> {
    let budget = *BUDGET.get_or_init(|| std::env::var("UA_NADEKO_BUDGET").ok().and_then(|v| v.parse().ok()).unwrap_or(BUDGET_DEFAULT));
    let known = known(s);
    let a = search(s, me, budget, &known)?.into_iter().next()?;
    if &a == default {
        return Some(a);
    }
    // NPCの手のあとも手順が残るか。NPCの手で引いたカードは、まだ見ていないカードなので使わない
    // （ここで使うと、山札の上を覗いてエクストラドローを決めることになる）。
    let mut t = s.clone();
    if t.step(default).is_ok() && (landed(&t, me) || search(&t, me, budget, &known).is_some()) {
        return Some(default.clone());
    }
    Some(a)
}
