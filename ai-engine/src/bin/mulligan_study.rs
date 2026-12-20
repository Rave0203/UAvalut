//! マリガンの表 `data/mulligan.json` を自己対戦で作り直す。
//!
//! 使い方: `cargo run --release --bin mulligan_study -- [デッキごとの試合数（既定 60000）]`

use ua_engine::mulligan;

fn main() {
    let games: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(60_000);
    let rows = mulligan::study(games);
    println!("色\t先攻\t核\t序盤キャラ\t残す勝率\t(試合)\t引き直す勝率\t(試合)");
    for r in &rows {
        println!(
            "{:?}\t{}\t{}\t{}\t{:.1}%\t({})\t{:.1}%\t({})",
            r.color,
            if r.first { "先" } else { "後" },
            r.core,
            r.cheap,
            100.0 * r.keep_rate(),
            r.keep_games,
            100.0 * r.redraw_rate(),
            r.redraw_games
        );
    }
    let path = ua_engine::engine_dir().join("data/mulligan.json");
    std::fs::write(&path, serde_json::to_string_pretty(&rows).expect("JSON")).expect("書き込み");
    println!("{} に書きました（表はエンジンに埋め込むので、組み立て直すと使われます）", path.display());
}
