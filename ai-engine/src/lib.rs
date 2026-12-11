//! ユニオンアリーナ AI学習用ルールエンジン。
//!
//! 今の段階では、カード効果データ（`data/cards.json`）と
//! テストケース（`tests/cases/*.json`）を読み込む型だけを用意している。
//! ルール処理本体は次の段階で追加する。

pub mod card;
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
