//! ルールエンジン（`ua-engine`）を Python から呼ぶ部品。
//!
//! 使い方は docs/observation.md と examples/play.py。
//! Python 側からは `import ua_engine` で使う。

use pyo3::exceptions::{PyIndexError, PyValueError};
use pyo3::prelude::*;

use engine::agent::{Agent, LegacyAgent, RuleAgent};
use engine::engine::{Config, State};
use engine::obs;

/// 1試合。
/// observe の戻り値: (全体の数値, カードごとの行, 行動ごとの行)
type ObsTuple = (Vec<f32>, Vec<Vec<f32>>, Vec<Vec<i32>>);

#[pyclass(unsendable)]
struct Game {
    s: State,
}

#[pymethods]
impl Game {
    /// 新しい試合を始める。`deck0`・`deck1` は `deck_names()` の名前（省略するとウマ娘の緑と黄）。
    /// `first` は先攻のプレイヤー（0 か 1）。`seed` は山札を混ぜる乱数の種。
    #[new]
    #[pyo3(signature = (seed, first = 0, deck0 = None, deck1 = None))]
    fn new(seed: u64, first: u8, deck0: Option<String>, deck1: Option<String>) -> PyResult<Self> {
        if first > 1 {
            return Err(PyValueError::new_err("first は 0 か 1"));
        }
        let decks = engine::db::decks();
        let pick = |name: Option<String>, default: usize| -> PyResult<Vec<String>> {
            match name {
                None => Ok(engine::db::deck(engine::db::DEFAULT_PAIR[default])),
                Some(n) => decks
                    .iter()
                    .find(|d| d.0 == n)
                    .map(|d| d.1.clone())
                    .ok_or_else(|| PyValueError::new_err(format!("知らないデッキ: {n}"))),
            }
        };
        let (d0, d1) = (pick(deck0, 0)?, pick(deck1, 1)?);
        Ok(Game { s: State::new_game([&d0, &d1], first, Config::default(), seed) })
    }

    /// いま決める番のプレイヤー（試合が終わっていれば None）。
    #[getter]
    fn current_player(&self) -> Option<u8> {
        if self.s.is_over() {
            None
        } else {
            self.s.decision.player()
        }
    }

    #[getter]
    fn is_over(&self) -> bool {
        self.s.is_over()
    }

    /// 勝ったプレイヤー（終わっていなければ None）。
    #[getter]
    fn winner(&self) -> Option<u8> {
        self.s.winner
    }

    /// 両者合わせた通算のターン数。
    #[getter]
    fn turn(&self) -> u32 {
        self.s.turn
    }

    /// いまの場面の種類（"Main"、"Block" など）。
    #[getter]
    fn decision(&self) -> &'static str {
        self.s.decision.kind()
    }

    /// 選べる行動の一覧（JSONの文字列。人が読むため・ログ用）。`step` には番号で渡す。
    fn legal_actions(&self) -> Vec<String> {
        self.s.legal_actions().iter().map(|a| serde_json::to_string(a).unwrap_or_default()).collect()
    }

    /// `player` から見た観測。(globals, tokens, actions) の3つを返す。
    /// actions は決める番のプレイヤーにだけ入り、`legal_actions()` と同じ並び。
    fn observe(&self, player: u8) -> PyResult<ObsTuple> {
        if player > 1 {
            return Err(PyValueError::new_err("player は 0 か 1"));
        }
        let o = obs::observe(&self.s, player);
        Ok((o.globals, o.tokens.iter().map(|t| t.to_vec()).collect(), o.actions.iter().map(|a| a.to_vec()).collect()))
    }

    /// `legal_actions()` の `index` 番目の行動で1手進める。
    fn step(&mut self, index: usize) -> PyResult<()> {
        let legal = self.s.legal_actions();
        let a = legal.get(index).ok_or_else(|| PyIndexError::new_err(format!("行動は 0〜{} 番", legal.len().saturating_sub(1))))?;
        self.s.step(a).map_err(PyValueError::new_err)
    }

    /// ルールで動くNPCが選ぶ行動の番号。`level` は版（2〜9。省略すると rule-v7）。模倣学習の教材に使う。
    #[pyo3(signature = (level = None))]
    fn npc_action(&self, level: Option<u8>) -> PyResult<usize> {
        let legal = self.s.legal_actions();
        if legal.is_empty() {
            return Err(PyValueError::new_err("選べる行動がありません（試合が終わっています）"));
        }
        let a = match level {
            None | Some(7) => RuleAgent.choose(&self.s, &legal),
            Some(l @ (2..=6 | 8 | 9)) => LegacyAgent(l).choose(&self.s, &legal),
            Some(l) => return Err(PyValueError::new_err(format!("NPCの版は 2〜9: {l}"))),
        };
        Ok(legal.iter().position(|x| *x == a).unwrap_or(0))
    }

    /// 盤面を複製する（先読みや探索に使う）。
    fn copy(&self) -> Game {
        Game { s: self.s.clone() }
    }
}

/// 使えるデッキの名前。
#[pyfunction]
fn deck_names() -> Vec<String> {
    engine::db::decks().into_iter().map(|d| d.0).collect()
}

/// カードの種類の一覧（カード番号, 名前）。観測の tokens の列0は、この一覧の何番目かを表す。
#[pyfunction]
fn card_kinds() -> Vec<(String, String)> {
    engine::db::card_db().cards.iter().map(|c| (c.no.clone(), c.name.clone())).collect()
}

#[pymodule]
fn ua_engine(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Game>()?;
    m.add_function(wrap_pyfunction!(deck_names, m)?)?;
    m.add_function(wrap_pyfunction!(card_kinds, m)?)?;
    m.add("TOKEN_DIM", obs::TOKEN_DIM)?;
    m.add("ACTION_DIM", obs::ACTION_DIM)?;
    m.add("GLOBAL_DIM", obs::GLOBAL_DIM)?;
    m.add("ACTION_TYPES", obs::ACTION_TYPES)?;
    Ok(())
}
