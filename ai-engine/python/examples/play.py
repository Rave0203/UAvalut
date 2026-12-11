"""ua_engine を Python から使う例。

使い方（ai-engine/python フォルダで）:
    pip install maturin
    maturin develop --release      # ビルドして、今の Python 環境に入れる
    python examples/play.py

やっていること:
1. 最初の盤面の観測（globals、tokens、actions）の形を表示する
2. NPC の rule-v3 と rule-v2 を何試合か戦わせ、勝ち数を表示する（先後とデッキを入れ替える）
3. ランダム同士で戦わせ、Python から1秒に何手進められるかを表示する
"""

import random
import time

import ua_engine


def play(game, choose):
    """試合が終わるまで進める。choose(game, player) は行動の番号を返す関数。"""
    while not game.is_over:
        p = game.current_player
        game.step(choose(game, p))
    return game.winner


def main():
    print("デッキ:", ua_engine.deck_names())
    print("カードの種類:", len(ua_engine.card_kinds()))

    g = ua_engine.Game(seed=1, first=0)
    p = g.current_player
    globals_, tokens, actions = g.observe(p)
    print(f"場面 {g.decision}、決める番 {p}")
    print(f"globals {len(globals_)} 個、tokens {len(tokens)} 行×{ua_engine.TOKEN_DIM} 列、actions {len(actions)} 行×{ua_engine.ACTION_DIM} 列")
    for text, feat in zip(g.legal_actions(), actions):
        print("  ", text, feat)

    rng = random.Random(0)
    wins = {"rule-v3": 0, "rule-v2": 0}
    n = 20
    for seed in range(n):
        game = ua_engine.Game(seed=seed, first=seed % 2)
        v3_player = (seed // 2) % 2  # 先後とデッキの組み合わせを入れ替える
        w = play(game, lambda gm, pl: gm.npc_action(3 if pl == v3_player else 2))
        wins["rule-v3" if w == v3_player else "rule-v2"] += 1
    print(f"NPC rule-v3 対 rule-v2（{n} 試合）: {wins}")

    steps = 0
    start = time.time()
    for seed in range(200):
        game = ua_engine.Game(seed=seed, first=seed % 2)
        while not game.is_over:
            game.observe(game.current_player)
            game.step(rng.randrange(len(game.legal_actions())))
            steps += 1
    dt = time.time() - start
    print(f"ランダム同士 200 試合（毎手 observe あり）: {steps} 手、{dt:.1f} 秒、1秒あたり {steps / dt:.0f} 手")


if __name__ == "__main__":
    main()
