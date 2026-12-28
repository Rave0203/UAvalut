"""勝率モデルを学習し、エンジンが読むファイルに書き出す。

使い方（ai-engine フォルダで）:
    pip install lightgbm numpy scikit-learn
    python python/value/train.py 教材のフォルダ --out data/value/model.bin

教材は `valuegen` で作る（docs/value-model.md）。
"""

import argparse
import json
import struct
from pathlib import Path

import lightgbm as lgb
import numpy as np
from sklearn.metrics import log_loss, roc_auc_score

# 小さめのモデル。大きくすると少し強くなるが、対戦がずっと遅くなる（docs/value-model.md）。
TREES = 200
PARAMS = {
    "objective": "binary",
    "learning_rate": 0.12,
    "num_leaves": 24,
    "min_data_in_leaf": 500,
    "feature_fraction": 0.6,
    "seed": 1,
    "verbose": -1,
}


def load(path):
    """`valuegen` が書いた教材を1つ読む。"""
    about = json.loads(Path(f"{path}.json").read_text(encoding="utf-8"))
    row = np.dtype([
        ("seed", "<u4"), ("turn", "<u2"), ("kind", "u1"), ("side", "u1"), ("won", "u1"), ("pad", "u1", 3),
        ("base", "<f4", len(about["base"])), ("cards", "u1", len(about["cards"])),
    ])
    rows = np.fromfile(path, row)
    assert len(rows) == about["rows"], f"{path} の行数が合いません"
    return rows, about


def columns_hash(about):
    """特徴量の列の目印。src/gbdt.rs の `columns_hash` と同じ計算（FNV-1a、64ビット）。"""
    h = 0xCBF29CE484222325
    for name in about["base"] + about["cards"] + about["deck_names"]:
        for b in name.encode() + b"\0":
            h = ((h ^ b) * 0x100000001B3) % 2**64
    return h


def float32_down(t):
    """`x <= t` の答えが変わらないように、しきい値を4バイトの小数に切り下げる。"""
    f = np.float32(t)
    return f if float(f) <= t else np.nextafter(f, np.float32(-np.inf))


def export(model, about):
    """学習したモデルを、src/gbdt.rs が読む形にする。"""
    trees = []
    for block in model.model_to_string(num_iteration=-1).split("\nTree=")[1:]:
        block = block.split("end of trees")[0]
        field = dict(line.split("=", 1) for line in block.splitlines()[1:] if "=" in line)

        def get(key, kind):
            return [kind(x) for x in field.get(key, "").split()]

        leaves = get("leaf_value", float)
        n = len(leaves) - 1
        feature, kind, cut = get("split_feature", int), get("decision_type", int), get("threshold", float)
        left, right = get("left_child", int), get("right_child", int)
        bounds, sets = get("cat_boundaries", int), get("cat_threshold", int)
        out = struct.pack("<H", n)
        for i in range(n):
            if kind[i] & 1:
                # デッキの種類で分かれる道。左へ進む番号の集まりを、ビットの並びで持つ。
                k = int(cut[i])
                words = sets[bounds[k]:bounds[k + 1]]
                assert len(words) == 1, "デッキは32種類まで"
                out += struct.pack("<HIhh", feature[i] | 0x8000, words[0], left[i], right[i])
            else:
                assert kind[i] == 2, f"知らない分かれ方: {kind[i]}"
                out += struct.pack("<Hfhh", feature[i], float32_down(cut[i]), left[i], right[i])
        trees.append(out + struct.pack(f"<{n + 1}f", *leaves))
    return struct.pack("<QI", columns_hash(about), len(trees)) + b"".join(trees)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("data", type=Path, help="教材のフォルダ")
    ap.add_argument("--out", type=Path, required=True, help="書き出すモデルのファイル")
    ap.add_argument("--threads", type=int, default=0, help="使うコアの数（省略すると全部）")
    args = ap.parse_args()

    parts = [load(p) for p in sorted(args.data.glob("*.bin"))]
    about = parts[0][1]
    for _, a in parts:
        assert all(a[k] == about[k] for k in ("base", "cards", "deck_names", "engine_code", "npc")), "作り方の違う教材が混ざっています"
    rows = np.concatenate([p[0] for p in parts])
    x = np.concatenate([rows["base"], rows["cards"].astype(np.float32)], axis=1)
    y = rows["won"]
    # 同じ試合の盤面が学習用と確かめ用に分かれないように、種で分ける。
    held = rows["seed"] % 5 == 0
    decks = [about["base"].index("my_deck"), about["base"].index("opp_deck")]
    train = lgb.Dataset(x[~held], y[~held], categorical_feature=decks)
    model = lgb.train({**PARAMS, "num_threads": args.threads}, train, TREES)

    p = model.predict(x[held])
    print(f"教材 {len(rows)} 行（{len(parts)} ファイル）、確かめ用 {held.sum()} 行")
    print(f"AUC {roc_auc_score(y[held], p):.4f}  logloss {log_loss(y[held], p):.4f}")
    names = about["base"] + about["cards"]
    gain = model.feature_importance("gain")
    print("効いている特徴量:", "、".join(f"{names[i]} {100 * gain[i] / gain.sum():.1f}%" for i in np.argsort(-gain)[:15]))

    data = export(model, about)
    args.out.write_bytes(data)
    # エンジンの計算と同じ答えになるかを確かめるための見本（tests/gbdt.rs）。
    sample = np.flatnonzero(held)[:: max(1, held.sum() // 200)][:200]
    np.concatenate([x[sample], model.predict(x[sample])[:, None].astype(np.float32)], axis=1).astype("<f4").tofile(args.out.with_suffix(".check"))
    print(f"{args.out} に書き出しました（{len(data)} バイト）")


if __name__ == "__main__":
    main()
