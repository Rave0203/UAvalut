//! ユニオンアリーナ AI学習用ルールエンジン。
//!
//! - `agent`: 手を選ぶ部品（ランダム、ルールで動くNPC）
//! - `card`: カード効果データ（`data/cards.json`）の型
//! - `engine`: ルール処理の本体
//! - `eval`: 盤面の点数（NPCの物差し）
//! - `features`: 勝率モデルに渡す盤面の数字の並び（見える情報だけ）
//! - `gbdt`: 勝率モデル（LightGBM）を読んで計算する
//! - `log`: 対戦ログと、ログからの再生
//! - `obs`: 学習用の観測（見える情報だけ）と、選べる行動の特徴
//! - `prompt`: いま聞いている問いかけの元になった効果と、処理を待っている効果（画面に出すための読み取り口）
//! - `scenario`: テストケースの盤面を作る
//! - `testcase`: テストケース（`tests/cases/*.json`）の型
//! - `version`: エンジンとカードデータの版（試合の記録に残す）

pub mod agent;
pub mod card;
pub mod db;
pub mod engine;
pub mod eval;
pub mod features;
pub mod gbdt;
pub mod list;
pub mod log;
pub mod mulligan;
pub mod nadeko_plan;
pub mod obs;
pub mod prompt;
pub mod rng;
pub mod scenario;
pub mod testcase;
pub mod version;

use std::path::{Path, PathBuf};

/// `ai-engine` フォルダの場所。
pub fn engine_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// エンジンの中に埋め込んだJSON。組み立てたあとはファイルを読まないので、
/// フォルダを動かしても、ブラウザ用（WebAssembly）に組み立てても動く。
/// JSONを直したら、組み立て直すと反映される（Python 用の部品も `maturin` で組み立て直す）。
pub mod data {
    /// カード効果データ（`data/cards.json`）。
    pub const CARDS_JSON: &str = include_str!("../data/cards.json");
    /// デッキ（`data/decks.json`）。
    pub const DECKS_JSON: &str = include_str!("../data/decks.json");
    /// マリガン表（`data/mulligan.json`）。
    pub const MULLIGAN_JSON: &str = include_str!("../data/mulligan.json");
    /// 勝率モデル（`data/value/model.bin`）。
    pub const VALUE_MODEL: &[u8] = include_bytes!("../data/value/model.bin");
    /// カードプール（`data/pools/*.json`。デッキ外のカードの効果）。名前の順に並べる。
    pub const POOLS_JSON: &[(&str, &str)] = &[
        ("pools/bleach.json", include_str!("../data/pools/bleach.json")),
        ("pools/gurren.json", include_str!("../data/pools/gurren.json")),
        ("pools/monogatari.json", include_str!("../data/pools/monogatari.json")),
        ("pools/rezero.json", include_str!("../data/pools/rezero.json")),
        ("pools/uma.json", include_str!("../data/pools/uma.json")),
    ];
}

/// 埋め込んだJSONを型に変換する。失敗したらファイル名つきのエラー文を返す。
pub fn parse_embedded<T: serde::de::DeserializeOwned>(name: &str, text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("data/{name} の書き方が違います: {e}"))
}

/// JSONファイルを読み込んで型に変換する。失敗したらファイル名つきのエラー文を返す。
pub fn load_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{} を読めません: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} の書き方が違います: {e}", path.display()))
}
