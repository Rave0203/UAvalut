"""模倣学習の教材（NPC 同士の対戦の記録）を作る。

使い方（ai-engine/python フォルダで。先に `maturin develop --release` で ua_engine を入れておく）:
    python imitation/gen_games.py --games-per-pair 100 --out data/games.jsonl --workers 4

8デッキの全部の組み合わせ（56通り。先後とデッキの組み合わせも入れ替える）で、NPC 同士を戦わせる。
1試合を1行の JSON に書く。観測そのものは書かず、選んだ行動の番号の並びだけを書く。
エンジンは同じ種（seed）なら同じ試合になるので、学習のときに番号の並びをなぞり直せば、観測を作り直せる
（観測を全部書くと、1試合で数百 KB になるため）。

1行の中身:
    deck0, deck1, seed, first: 試合の始め方（ua_engine.Game に渡す値）
    actions: 1手ごとに選んだ行動の番号
    n_legal: 1手ごとの、選べる行動の数（なぞり直すときに、エンジンが同じ動きをしているかを確かめる）
    winner: 勝ったプレイヤー（0 か 1。決まらなければ null）
    npc: 手を選んだ NPC の版（None なら最新）
"""

import argparse
import itertools
import json
import multiprocessing as mp
import time

import ua_engine


def play_one(task):
    deck0, deck1, seed, first, level = task
    g = ua_engine.Game(seed=seed, first=first, deck0=deck0, deck1=deck1)
    actions, n_legal = [], []
    while not g.is_over:
        n = len(g.legal_actions())
        i = g.npc_action(level) if n > 1 else 0
        actions.append(i)
        n_legal.append(n)
        g.step(i)
    return {
        "deck0": deck0,
        "deck1": deck1,
        "seed": seed,
        "first": first,
        "actions": actions,
        "n_legal": n_legal,
        "winner": g.winner,
        "npc": level,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--games-per-pair", type=int, default=100, help="1つの組み合わせ（deck0, deck1）あたりの試合数")
    ap.add_argument("--out", default="data/games.jsonl")
    ap.add_argument("--workers", type=int, default=mp.cpu_count())
    ap.add_argument("--seed-base", type=int, default=0, help="種の始まり。教材を足すときは前と重ならない値にする")
    ap.add_argument("--level", type=int, default=None, help="NPC の版（省略すると最新）")
    ap.add_argument("--decks", default=None, help="使うデッキの名前をカンマ区切りで（省略すると全部）")
    args = ap.parse_args()

    decks = args.decks.split(",") if args.decks else ua_engine.deck_names()
    tasks = []
    for k, (d0, d1) in enumerate(itertools.permutations(decks, 2)):
        for j in range(args.games_per_pair):
            seed = args.seed_base + k * 100_000 + j
            tasks.append((d0, d1, seed, j % 2, args.level))

    import os

    os.makedirs(os.path.dirname(args.out) or ".", exist_ok=True)
    start = time.time()
    done = 0
    with mp.Pool(args.workers) as pool, open(args.out, "a", encoding="utf-8") as f:
        for rec in pool.imap_unordered(play_one, tasks, chunksize=4):
            f.write(json.dumps(rec, ensure_ascii=False) + "\n")
            done += 1
            if done % 200 == 0 or done == len(tasks):
                dt = time.time() - start
                print(f"{done}/{len(tasks)} 試合、{dt:.0f} 秒（1秒あたり {done / dt:.1f} 試合）", flush=True)


if __name__ == "__main__":
    main()
