"""DAgger の教材を作る: 学習したモデルに打たせ、その場面で NPC ならどう打つかを答えとして記録する。

使い方（ai-engine/python フォルダで）:
    python imitation/dagger.py --model data/imitation.pt --round 1 --games-per-pair 50 --workers 8
    python imitation/train.py --games data/games.jsonl data/dagger-1.jsonl --init data/imitation.pt --out data/imitation-d1.pt --epochs 3

なぜ要るか:
gen_games.py の教材は NPC 同士の試合なので、NPC が打った盤面しか入っていない。
モデルは1手でも NPC と違う手を打つと、教材にない盤面に入り、そこでの打ち方を習っていない。
そこで、モデル自身に打たせて、モデルが実際に行き着く盤面を集め、その盤面での NPC の手を答えにする。
`npc_action()` はどの盤面でも呼べるので、答えは NPC に聞くだけで手に入る。
この教材を前の教材に足して学習し直し、新しいモデルでまた教材を作る。これを何回か繰り返す（`--round` を1つずつ増やす）。

試合の組み方は evaluate.py と同じで、プレイヤー0がモデル、プレイヤー1が NPC。
8デッキの全部の組み合わせ（56通り）を回し、先後は1試合ごとに入れ替える。

1行の中身（gen_games.py の記録に labels などを足した形）:
    deck0, deck1, seed, first, n_legal, winner, npc: gen_games.py と同じ
    actions: 1手ごとに実際に打った行動の番号（プレイヤー0はモデルの手、プレイヤー1は NPC の手）
    labels: 1手ごとに、NPC ならこう打つという行動の番号（学習で当てる答え）
    model, beta, round: 打ったモデルのファイル名、NPC の手を混ぜた割合、何回目か
"""

import argparse
import itertools
import json
import multiprocessing as mp
import os
import random
import time

import ua_engine

# 並列に動かすプロセスごとに1つ持つ、モデルと、モデルに手を選ばせる関数（init_worker が入れる）。
_net = None
_model_action = None
_MoveGuard = None


def init_worker(model_path):
    """並列に動かすプロセスごとに1回だけ、モデルを読み込む。GPU は使わない（1場面ずつ選ぶので CPU で足りる）。"""
    global _net, _model_action, _MoveGuard
    import torch

    from evaluate import MoveGuard, load, model_action

    torch.set_num_threads(1)
    _net = load(model_path, "cpu")
    _model_action = model_action
    _MoveGuard = MoveGuard


def play_one(task):
    deck0, deck1, seed, first, level, beta = task
    g = ua_engine.Game(seed=seed, first=first, deck0=deck0, deck1=deck1)
    rng = random.Random(seed)
    actions, labels, n_legal = [], [], []
    guard = _MoveGuard()
    while not g.is_over:
        n = len(g.legal_actions())
        p = g.current_player
        if n == 1:
            i = label = 0
        else:
            label = g.npc_action(level)
            # プレイヤー0はモデルの手で進める。`beta` の割合で、モデルの代わりに NPC の手で進める。
            if p == 0 and rng.random() >= beta:
                i = _model_action(_net, g, p, "cpu", guard)
            else:
                i = label
        actions.append(i)
        labels.append(label)
        n_legal.append(n)
        g.step(i)
    return {
        "deck0": deck0,
        "deck1": deck1,
        "seed": seed,
        "first": first,
        "actions": actions,
        "labels": labels,
        "n_legal": n_legal,
        "winner": g.winner,
        "npc": level,
        "beta": beta,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", default="data/imitation.pt", help="打たせるモデル")
    ap.add_argument("--round", type=int, default=1, help="何回目の DAgger か（1から）。回ごとに種を変えて、前の回と違う試合にする")
    ap.add_argument("--games-per-pair", type=int, default=50, help="1つの組み合わせ（deck0, deck1）あたりの試合数")
    ap.add_argument("--out", default=None, help="書き出すファイル（省略すると data/dagger-回.jsonl）")
    ap.add_argument("--workers", type=int, default=mp.cpu_count())
    ap.add_argument("--beta", type=float, default=0.0, help="モデルの番で、NPC の手で進める割合（0〜1）。0 ならいつもモデルの手")
    ap.add_argument("--level", type=int, default=None, help="NPC の版（省略すると最新）")
    ap.add_argument("--decks", default=None, help="使うデッキの名前をカンマ区切りで（省略すると全部）")
    args = ap.parse_args()

    if args.round < 1 or not 0 < args.games_per_pair <= 100_000 or not 0.0 <= args.beta <= 1.0:
        raise SystemExit("--round は1以上、--games-per-pair は1〜100000、--beta は0〜1にします")
    out = args.out or f"data/dagger-{args.round}.jsonl"
    if os.path.exists(out):
        raise SystemExit(f"{out} はもうあります。同じ試合が2回入らないように、消すか、--out で別の名前にしてください")

    decks = args.decks.split(",") if args.decks else ua_engine.deck_names()
    # 種は 2,000万から、回ごとに 1,000万ずつずらす。gen_games.py（0〜）と evaluate.py（900万〜）の試合と重ならない。
    seed_base = 20_000_000 + (args.round - 1) * 10_000_000
    tasks = []
    for k, (d0, d1) in enumerate(itertools.permutations(decks, 2)):
        for j in range(args.games_per_pair):
            tasks.append((d0, d1, seed_base + k * 100_000 + j, j % 2, args.level, args.beta))

    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    start = time.time()
    done = wins = 0
    with mp.Pool(args.workers, initializer=init_worker, initargs=(args.model,)) as pool, open(out, "w", encoding="utf-8") as f:
        for rec in pool.imap_unordered(play_one, tasks, chunksize=1):
            rec["model"] = os.path.basename(args.model)
            rec["round"] = args.round
            f.write(json.dumps(rec, ensure_ascii=False) + "\n")
            done += 1
            wins += rec["winner"] == 0
            if done % 200 == 0 or done == len(tasks):
                dt = time.time() - start
                print(f"{done}/{len(tasks)} 試合、{dt:.0f} 秒（1秒あたり {done / dt:.1f} 試合）", flush=True)
    note = "" if args.beta == 0 else f"（NPC の手を {args.beta:.0%} 混ぜているので、モデルだけの勝率より高く出ます）"
    print(f"モデル側の勝率: {wins}/{done}（{100 * wins / max(done, 1):.1f}%）{note}")
    print(f"書き出しました: {out}")


if __name__ == "__main__":
    main()
