//! エンジンが計算する勝率が、学習に使った LightGBM の答えと同じかを確かめる。

use ua_engine::gbdt::{value_model, Model};

/// `data/value/model.check` は、盤面の特徴量と、その盤面に LightGBM が出した勝率を並べたもの（python/value/train.py が書く）。
#[test]
fn predictions_match_lightgbm() {
    let bytes = std::fs::read(ua_engine::engine_dir().join("data/value/model.check")).unwrap();
    let x: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let n = ua_engine::features::names().len();
    assert_eq!(x.len() % (n + 1), 0, "見本の列の数が違う");
    let rows = x.chunks_exact(n + 1);
    assert!(rows.len() >= 100);
    for (i, row) in rows.enumerate() {
        let p = value_model().predict(&row[..n]);
        assert!((p - row[n]).abs() < 1e-5, "{i} 行目: エンジン {p}、LightGBM {}", row[n]);
    }
}

#[test]
fn broken_files_are_refused() {
    let ok = ua_engine::data::VALUE_MODEL;
    assert!(Model::parse(ok).is_ok());
    assert!(Model::parse(&ok[..ok.len() - 1]).is_err(), "途中で切れたファイル");
    assert!(Model::parse(&[ok, &[0]].concat()).is_err(), "後ろに余りがあるファイル");
}
