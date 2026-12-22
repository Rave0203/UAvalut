//! NPCのマリガン（引き直し）の判断。
//!
//! 1. 確率の計算: 手札を残す場合と引き直す場合で、「良い出だし」になる確率を出す（`odds`）。
//! 2. 自己対戦の結果: 手札の形ごとに、残した試合と引き直した試合の勝率を測った表（`data/mulligan.json`）。
//!
//! NPCは 2 の表で、はっきり差がある手札の形だけ表に従う。表にない、または差が小さいときは
//! 「必要エナジー1以下のキャラが2枚未満なら引き直す」に戻る。表は `cargo run --release --bin mulligan_study` で作り直せる。

use std::sync::OnceLock;

use crate::agent::{Agent, RuleAgent};
use crate::card::{CardType, Color};
use crate::engine::{Action, CardId, Config, Decision, State};

/// マリガンで数えるカードの種類。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// デッキの核の【レイド】を持つカード（4レイドオグリ、4レイドタマモなど）
    Core,
    /// 序盤に出せる、必要エナジー1以下のキャラ
    Cheap,
    Other,
}

fn kind(s: &State, c: CardId) -> Kind {
    let d = s.cards[c as usize].def;
    // 手札にある間だけ必要エナジーが下がるカード（2火憐: 自分の場にカードがなければ0）は、下がったあとの数で見る。
    let down: u8 = d
        .abilities
        .iter()
        .flat_map(|a| a.statics.iter())
        .map(|st| if let crate::card::Static::ReqDown { amount, per_front_name: None } = st { *amount } else { 0 })
        .sum();
    let req = d.req.saturating_sub(down);
    if d.raid.is_some() {
        Kind::Core
    } else if d.card_type == CardType::Character && d.req <= 1 {
        Kind::Cheap
    } else if crate::agent::level() >= 6 && (d.card_type == CardType::Field || d.card_type == CardType::Character) && req <= 1 {
        // rule-v6 から、必要エナジー0〜1のフィールド（ご神体）と、手札で必要エナジーが下がるキャラも序盤のカードに数える。
        Kind::Cheap
    } else {
        Kind::Other
    }
}

/// 手札の形: 核のレイドカードの枚数（2以上は2）と、序盤キャラの枚数（4以上は4）。
pub fn hand_shape(s: &State, me: u8) -> (u8, u8) {
    let h = &s.players[me as usize].hand;
    let core = h.iter().filter(|&&c| kind(s, c) == Kind::Core).count().min(2) as u8;
    let cheap = h.iter().filter(|&&c| kind(s, c) == Kind::Cheap).count().min(4) as u8;
    (core, cheap)
}

/// 組み合わせの数 nCk。
fn choose(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    (0..k).fold(1.0, |acc, i| acc * (n - i) as f64 / (i + 1) as f64)
}

/// 山札 `n` 枚（うち核 `core` 枚）から `draws` 枚引いて、核が1枚以上来る確率。
fn p_core_in(n: usize, core: usize, draws: usize) -> f64 {
    1.0 - choose(n - core, draws) / choose(n, draws)
}

/// 「良い出だし」になる確率を、手札を残す場合と引き直す場合で返す。
///
/// 良い出だし: 最初の手札に必要エナジー1以下のキャラが2枚以上あり、かつ、最初の手札と
/// その後の通常のドロー（先攻3回、後攻4回。エナジーが4に届くころまで）で核のレイドカードを1枚以上引けていること。
/// 引き直しは、今の手札以外の山札から7枚引き、そのあと元の手札を山札に戻してシャッフルする（rules.md）。
pub fn odds(s: &State, me: u8) -> (f64, f64) {
    let pl = &s.players[me as usize];
    let draws = if s.first == me { 3 } else { 4 };
    let count = |cards: &[CardId], k: Kind| cards.iter().filter(|&&c| kind(s, c) == k).count();
    let (hand_core, hand_cheap) = (count(&pl.hand, Kind::Core), count(&pl.hand, Kind::Cheap));
    let rest = pl.deck.len();
    let (rest_core, rest_cheap) = (count(&pl.deck, Kind::Core), count(&pl.deck, Kind::Cheap));

    let keep = if hand_cheap < 2 {
        0.0
    } else if hand_core > 0 {
        1.0
    } else {
        p_core_in(rest, rest_core, draws)
    };

    let hand_n = pl.hand.len();
    let rest_other = rest - rest_core - rest_cheap;
    let all = choose(rest, hand_n);
    let mut redraw = 0.0;
    for y in 0..=rest_core.min(hand_n) {
        for x in 2..=rest_cheap.min(hand_n - y) {
            let p = choose(rest_core, y) * choose(rest_cheap, x) * choose(rest_other, hand_n - x - y) / all;
            // 引き直したあとの山札は rest 枚（元の手札が戻る）。核は rest_core - y + hand_core 枚。
            let later = if y > 0 { 1.0 } else { p_core_in(rest, rest_core + hand_core, draws) };
            redraw += p * later;
        }
    }
    (keep, redraw)
}

/// 表の1行: あるデッキ・先攻後攻・手札の形での、残した試合と引き直した試合の結果。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Row {
    pub color: Color,
    pub first: bool,
    pub core: u8,
    pub cheap: u8,
    pub keep_games: u32,
    pub keep_wins: u32,
    pub redraw_games: u32,
    pub redraw_wins: u32,
}

impl Row {
    pub fn keep_rate(&self) -> f64 {
        self.keep_wins as f64 / self.keep_games.max(1) as f64
    }
    pub fn redraw_rate(&self) -> f64 {
        self.redraw_wins as f64 / self.redraw_games.max(1) as f64
    }
}

/// 表に従うのに必要な、それぞれの試合数。
const MIN_GAMES: u32 = 300;
/// 表に従うのに必要な、勝率の差。
const MIN_DIFF: f64 = 0.02;

static TABLE: OnceLock<Vec<Row>> = OnceLock::new();

/// 埋め込んだ `data/mulligan.json` を読み込む。読めなければ空。
pub fn table() -> &'static [Row] {
    TABLE.get_or_init(|| crate::parse_embedded("mulligan.json", crate::data::MULLIGAN_JSON).unwrap_or_default())
}

/// 引き直すかどうかの昔からの決まり: 必要エナジー1以下のキャラが2枚未満なら引き直す。
pub fn basic_rule(s: &State, me: u8) -> bool {
    hand_shape(s, me).1 < 2
}

/// NPCのマリガン。自己対戦の表ではっきり差がある形なら表に従い、そうでなければ昔からの決まり。
pub fn decide(s: &State, me: u8, color: Color) -> bool {
    let (core, cheap) = hand_shape(s, me);
    let first = s.first == me;
    // 表はウマ娘の2デッキの自己対戦で作ったもの。ほかのデッキには使わない。
    let uma = s.cards.iter().filter(|c| c.owner == me).all(|c| c.def.no.contains("/UPD-"));
    let row = table().iter().find(|r| uma && r.color == color && r.first == first && r.core == core && r.cheap == cheap);
    match row {
        Some(r) if r.keep_games >= MIN_GAMES && r.redraw_games >= MIN_GAMES && (r.redraw_rate() - r.keep_rate()).abs() >= MIN_DIFF => {
            r.redraw_rate() > r.keep_rate()
        }
        _ => basic_rule(s, me),
    }
}

/// 昔からの決まりでマリガンするNPC（表を作るときの相手）。
struct BasicMulligan;

impl Agent for BasicMulligan {
    fn name(&self) -> String {
        "rule-basic-mulligan".into()
    }
    fn choose(&mut self, s: &State, legal: &[Action]) -> Action {
        if let Decision::Mulligan { player } = s.decision {
            return Action::Mulligan { redraw: basic_rule(s, player) };
        }
        RuleAgent.choose(s, legal)
    }
}

/// 自己対戦で表を作る。デッキごとに `games` 試合。そのデッキのマリガンだけを半分ずつ「残す」「引き直す」に固定し、
/// ほかの判断は両者ともNPC（マリガンは昔からの決まり）。
pub fn study(games: u64) -> Vec<Row> {
    let decks = crate::db::default_pair();
    let mut rows: Vec<Row> = Vec::new();
    for seat in 0..2u8 {
        for seed in 0..games {
            let first = (seed % 2) as u8;
            let redraw = (seed / 2) % 2 == 1;
            let mut s = State::new_game([&decks[0], &decks[1]], first, Config::default(), seed + 9_000_000);
            let mut ag = [BasicMulligan, BasicMulligan];
            let mut key = None;
            while !s.is_over() {
                let legal = s.legal_actions();
                let a = match s.decision {
                    Decision::Mulligan { player } if player == seat => {
                        let color = s.cards[s.players[seat as usize].hand[0] as usize].def.color;
                        key = Some((color, s.first == seat, hand_shape(&s, seat)));
                        Action::Mulligan { redraw }
                    }
                    _ => {
                        let who = s.decision.player().unwrap_or(s.active) as usize;
                        ag[who].choose(&s, &legal)
                    }
                };
                s.step(&a).expect("自己対戦で選べない行動");
            }
            let (color, first, (core, cheap)) = key.expect("マリガンの場面");
            let win = (s.winner == Some(seat)) as u32;
            let i = match rows.iter().position(|r| r.color == color && r.first == first && r.core == core && r.cheap == cheap) {
                Some(i) => i,
                None => {
                    rows.push(Row { color, first, core, cheap, keep_games: 0, keep_wins: 0, redraw_games: 0, redraw_wins: 0 });
                    rows.len() - 1
                }
            };
            let r = &mut rows[i];
            if redraw {
                r.redraw_games += 1;
                r.redraw_wins += win;
            } else {
                r.keep_games += 1;
                r.keep_wins += win;
            }
        }
    }
    rows.sort_by_key(|r| (format!("{:?}", r.color), !r.first, r.core, r.cheap));
    rows
}
