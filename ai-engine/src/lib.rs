//! ユニオンアリーナ AI学習用ルールエンジン。
//!
//! - `agent`: 手を選ぶ部品（ランダム、ルールで動くNPC）
//! - `card`: カード効果データ（`data/cards.json`）の型
//! - `engine`: ルール処理の本体
//! - `eval`: 盤面の点数（NPCの物差し）
//! - `log`: 対戦ログと、ログからの再生
//! - `obs`: 学習用の観測（見える情報だけ）と、選べる行動の特徴
//! - `scenario`: テストケースの盤面を作る
//! - `testcase`: テストケース（`tests/cases/*.json`）の型

pub mod agent;
pub mod card;
pub mod db;
pub mod engine;
pub mod eval;
pub mod log;
pub mod mulligan;
pub mod nadeko_plan;
pub mod obs;
pub mod rng;
pub mod scenario;
pub mod testcase;

use std::path::{Path, PathBuf};

/// `ai-engine` フォルダの場所。
pub fn engine_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// JSONファイルを読み込んで型に変換する。失敗したらファイル名つきのエラー文を返す。
pub fn load_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{} を読めません: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} の書き方が違います: {e}", path.display()))
}
