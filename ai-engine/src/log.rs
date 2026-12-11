//! 対戦ログ。1試合を1行のJSON（JSON Lines）で残す。項目の説明は docs/actions-and-log.md の 4。
//!
//! 使い方:
//! 1. 試合を始めたら `Recorder::new` を作る
//! 2. 1手ごとに、`step` の前に `before`、後に `after` を呼ぶ
//! 3. 試合が終わったら `finish` でログを受け取る
//!
//! 盤面全体は残さない。必要なときは `replay` で、種（seed）と行動の列から試合を再生する。

use serde::Serialize;

use crate::card::Color;
use crate::engine::{Action, CardId, Config, Decision, EndReason, Phase, State};

/// 1試合のログ。
#[derive(Debug, Clone, Serialize)]
pub struct GameLog {
    pub seed: u64,
    pub decks: [String; 2],
    pub first: u8,
    pub winner: Option<u8>,
    pub reason: Option<EndReason>,
    pub turns: u32,
    pub agents: [String; 2],
    pub mulligan: [MulliganLog; 2],
    pub final_hand: [Vec<String>; 2],
    /// 各ターン終了時の両者のライフ枚数。
    pub life_track: Vec<[u8; 2]>,
    pub turn_log: Vec<TurnLog>,
    pub actions: Vec<ActionLog>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MulliganLog {
    pub first_hand: Vec<String>,
    pub redraw: bool,
    pub hand: Vec<String>,
}

/// ターンごとの記録。
#[derive(Debug, Clone, Serialize)]
pub struct TurnLog {
    pub turn: u32,
    pub player: u8,
    pub start: StartLog,
    pub extra_draw: bool,
    pub moves: Vec<String>,
    pub plays: Vec<PlayLog>,
    pub attacks: Vec<AttackLog>,
}

/// ターン開始時（スタートフェイズでカードを引いたあと）の様子。
#[derive(Debug, Clone, Serialize)]
pub struct StartLog {
    pub hand: u8,
    pub life: u8,
    pub front: u8,
    pub energy_line: u8,
    /// 色ごとのエナジーの数（0 の色は書かない）。
    pub energy: Vec<(String, u32)>,
    pub ap: u8,
}

/// 手札から使ったカード。
#[derive(Debug, Clone, Serialize)]
pub struct PlayLog {
    pub card: String,
    /// `PLAY`（登場）、`RAID`、`EVENT`。
    pub kind: &'static str,
    pub ap: u8,
}

/// アタック1回。
#[derive(Debug, Clone, Serialize)]
pub struct AttackLog {
    pub attacker: String,
    pub bp: i32,
    pub blocked_by: Option<String>,
    /// `HIT`（ブロックされずにダメージ）、`WIN`（ブロックしたキャラが退場）、`LOSE`（退場しなかった）。
    pub result: &'static str,
    /// 相手のライフが減った枚数（【ファイナル】で戻った分は差し引く）。
    pub damage: u8,
    pub triggers: Vec<TriggerLog>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TriggerLog {
    pub card: String,
    pub used: bool,
}

/// 1手ごとの記録（学習用）。
#[derive(Debug, Clone, Serialize)]
pub struct ActionLog {
    /// 決めたプレイヤー。
    pub p: u8,
    /// 決める番の種類。
    pub d: &'static str,
    /// 選べた行動の数。
    pub n: u16,
    /// 選んだ行動。
    pub a: Action,
    /// そのときAIが見積もった勝率（出せる場合だけ）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v: Option<f32>,
}

struct OpenAttack {
    log: AttackLog,
    turn: u32,
    defender: u8,
    life_before: u8,
    blocker: Option<CardId>,
}

/// 試合を見ながらログを作る。
pub struct Recorder {
    log: GameLog,
    attack: Option<OpenAttack>,
    last_turn: u32,
}

fn no(s: &State, id: CardId) -> String {
    s.cards[id as usize].def.no.clone()
}

fn nos(s: &State, ids: &[CardId]) -> Vec<String> {
    ids.iter().map(|&id| no(s, id)).collect()
}

fn color_name(c: Color) -> &'static str {
    match c {
        Color::Yellow => "黄",
        Color::Red => "赤",
        Color::Blue => "青",
        Color::Green => "緑",
        Color::Purple => "紫",
    }
}

impl Recorder {
    /// `State::new_game` の直後に作る。
    pub fn new(s: &State, seed: u64, decks: [String; 2], agents: [String; 2]) -> Recorder {
        let mulligan = [0, 1].map(|p| MulliganLog { first_hand: nos(s, &s.players[p].hand), ..Default::default() });
        Recorder {
            log: GameLog {
                seed,
                decks,
                first: s.first,
                winner: None,
                reason: None,
                turns: 0,
                agents,
                mulligan,
                final_hand: [Vec::new(), Vec::new()],
                life_track: Vec::new(),
                turn_log: Vec::new(),
                actions: Vec::new(),
            },
            attack: None,
            last_turn: 0,
        }
    }

    fn life(s: &State) -> [u8; 2] {
        [s.players[0].life.len() as u8, s.players[1].life.len() as u8]
    }

    /// 新しいターンに入っていたら、ターンの記録を始める。
    fn sync_turn(&mut self, s: &State) {
        if s.turn == self.last_turn {
            return;
        }
        if self.last_turn != 0 {
            self.log.life_track.push(Self::life(s));
        }
        self.last_turn = s.turn;
        let p = &s.players[s.active as usize];
        let mut energy = Vec::new();
        for c in [Color::Yellow, Color::Red, Color::Blue, Color::Green, Color::Purple] {
            let n = s.energy(s.active, c);
            if n > 0 {
                energy.push((color_name(c).to_string(), n));
            }
        }
        self.log.turn_log.push(TurnLog {
            turn: s.turn,
            player: s.active,
            start: StartLog {
                hand: p.hand.len() as u8,
                life: p.life.len() as u8,
                front: p.front.len() as u8,
                energy_line: p.energy.len() as u8,
                energy,
                ap: p.ap_total,
            },
            extra_draw: false,
            moves: Vec::new(),
            plays: Vec::new(),
            attacks: Vec::new(),
        });
    }

    /// `step` の前に呼ぶ。`value` はAIが見積もった勝率（なければ None）。
    pub fn before(&mut self, s: &State, n_legal: usize, a: &Action, value: Option<f32>) {
        if !matches!(s.decision, Decision::Mulligan { .. }) {
            self.sync_turn(s);
        }
        let player = s.decision.player().unwrap_or(s.active);
        self.log.actions.push(ActionLog { p: player, d: s.decision.kind(), n: n_legal as u16, a: a.clone(), v: value });
        let turn = self.log.turn_log.last_mut();
        match (a, &s.decision, turn) {
            (Action::Mulligan { redraw }, _, _) => self.log.mulligan[player as usize].redraw = *redraw,
            (Action::ExtraDraw { use_it }, _, Some(t)) => t.extra_draw = *use_it,
            (Action::ConfirmMoves, Decision::Move { selected, .. }, Some(t)) => t.moves = nos(s, selected),
            (Action::Play { card, .. }, _, Some(t)) => {
                t.plays.push(PlayLog { card: no(s, *card), kind: "PLAY", ap: s.ap_cost(*card) })
            }
            (Action::Raid { card, .. }, _, Some(t)) => {
                t.plays.push(PlayLog { card: no(s, *card), kind: "RAID", ap: s.ap_cost(*card) })
            }
            (Action::UseEvent { card }, _, Some(t)) => {
                t.plays.push(PlayLog { card: no(s, *card), kind: "EVENT", ap: s.ap_cost(*card) })
            }
            (Action::Attack { card }, _, _) => {
                let defender = 1 - s.active;
                self.attack = Some(OpenAttack {
                    log: AttackLog {
                        attacker: no(s, *card),
                        bp: s.bp(*card),
                        blocked_by: None,
                        result: "HIT",
                        damage: 0,
                        triggers: Vec::new(),
                    },
                    turn: s.turn,
                    defender,
                    life_before: s.players[defender as usize].life.len() as u8,
                    blocker: None,
                });
            }
            (Action::Block { card }, _, _) => {
                if let Some(at) = &mut self.attack {
                    at.log.blocked_by = Some(no(s, *card));
                    at.blocker = Some(*card);
                }
            }
            (Action::UseTrigger { card, .. } | Action::SkipTrigger { card }, _, _) => {
                if let Some(at) = &mut self.attack {
                    let used = matches!(a, Action::UseTrigger { .. });
                    at.log.triggers.push(TriggerLog { card: no(s, *card), used });
                }
            }
            _ => {}
        }
    }

    /// `step` の後に呼ぶ。
    pub fn after(&mut self, s: &State) {
        if let Some(ActionLog { p, a: Action::Mulligan { .. }, .. }) = self.log.actions.last() {
            let p = *p as usize;
            self.log.mulligan[p].hand = nos(s, &s.players[p].hand);
        }
        let Some(at) = &self.attack else { return };
        let back = matches!(s.decision, Decision::Attack { .. } | Decision::GameOver | Decision::Halt)
            || s.turn != at.turn
            || s.phase != Phase::Attack;
        if back {
            let mut at = self.attack.take().expect("アタック中");
            if let Some(b) = at.blocker {
                at.log.result = if s.on_field(b) { "LOSE" } else { "WIN" };
            }
            let life_now = s.players[at.defender as usize].life.len() as u8;
            at.log.damage = at.life_before.saturating_sub(life_now);
            if let Some(t) = self.log.turn_log.iter_mut().rev().find(|t| t.turn == at.turn) {
                t.attacks.push(at.log);
            }
        }
    }

    /// 試合が終わったらログを受け取る。
    pub fn finish(mut self, s: &State) -> GameLog {
        self.after(s);
        self.log.life_track.push(Self::life(s));
        self.log.winner = s.winner;
        self.log.reason = s.end_reason;
        self.log.turns = s.turn;
        self.log.final_hand = [nos(s, &s.players[0].hand), nos(s, &s.players[1].hand)];
        self.log
    }
}

/// 種（seed）と行動の列から試合を再生する。途中で選べない行動があればエラー。
pub fn replay(decks: [&[String]; 2], first: u8, seed: u64, actions: &[Action]) -> Result<State, String> {
    let mut s = State::new_game(decks, first, Config::default(), seed);
    for (i, a) in actions.iter().enumerate() {
        s.step(a).map_err(|e| format!("{}手目: {e}", i + 1))?;
    }
    Ok(s)
}
