//! エンジンとカードデータの版。試合の記録に残し、読み込むときに同じ版かを確かめるのに使う。
//!
//! 記録は「種と選んだ手の並び」なので、エンジンやカードデータを直すと、前の記録が途中で
//! 「選べない行動」になって再生できなくなることがある。版が違う記録は、そのことを表示する。

/// 版の一式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// エンジンの版（`Cargo.toml` の `version`）。
    pub engine: &'static str,
    /// エンジンのコード（src の .rs すべて）から作った目印。コードが変わると変わる（build.rs）。
    pub code: &'static str,
    /// 埋め込んだカードデータ・デッキ・マリガン表から作った目印。データが変わると変わる。
    pub data: String,
    /// 今のNPCの版（例: `rule-v7`）。
    pub npc: String,
}

/// 今のエンジンの版。
pub fn current() -> Version {
    use crate::agent::Agent;
    Version {
        engine: env!("CARGO_PKG_VERSION"),
        code: env!("UA_ENGINE_CODE_HASH"),
        data: data_hash(),
        npc: crate::agent::RuleAgent.name(),
    }
}

/// 埋め込んだデータ（カード・デッキ・マリガン表・カードプール・勝率モデル）の目印（FNV-1a、64ビット、16進16桁）。改行の違い（CRLF）は無視する。
pub fn data_hash() -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (name, text) in [
        ("cards.json", crate::data::CARDS_JSON),
        ("decks.json", crate::data::DECKS_JSON),
        ("mulligan.json", crate::data::MULLIGAN_JSON),
    ]
    .into_iter()
    .chain(crate::data::POOLS_JSON.iter().copied())
    {
        for b in name.bytes().chain([0]).chain(text.bytes().filter(|&b| b != b'\r')).chain([0]) {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    // 勝率モデルは文字のファイルではないので、改行を無視せず、そのまま数える。
    for b in "model.bin".bytes().chain([0]).chain(crate::data::VALUE_MODEL.iter().copied()) {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_has_every_part() {
        let v = super::current();
        assert_eq!(v.engine, env!("CARGO_PKG_VERSION"));
        assert_eq!(v.code.len(), 16);
        assert!(v.code.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(v.data.len(), 16);
        assert_eq!(v.data, super::data_hash(), "同じデータなら同じ目印");
        assert!(v.npc.starts_with("rule-v"));
    }
}
