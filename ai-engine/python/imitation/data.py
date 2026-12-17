"""教材（gen_games.py が書いた対戦の記録）をなぞり直して、学習用の場面を作る。

1つの場面は、決める番のプレイヤーから見た観測と、NPC が選んだ行動の番号、その試合に勝ったかどうか。
選べる行動が1つしかない場面は、学ぶことがないので入れない。
"""

import json
import random

import numpy as np

import ua_engine


def load_games(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def split_games(games, valid_ratio=0.05, seed=0):
    """試合単位で、学習用と確かめ用に分ける（同じ試合の場面が両方に入らないように）。"""
    games = list(games)
    random.Random(seed).shuffle(games)
    n_valid = max(1, int(len(games) * valid_ratio))
    return games[n_valid:], games[:n_valid]


def replay(game):
    """1試合をなぞり直し、場面を1つずつ返す。

    返すもの: (globals, tokens, actions, label, won)
        globals: float32 (GLOBAL_DIM,)
        tokens: float32 (トークン数, TOKEN_DIM)
        actions: int64 (行動数, ACTION_DIM)
        label: NPC が選んだ行動の番号
        won: 決める番のプレイヤーが勝ったら 1.0、負けたら 0.0、決まらなければ 0.5
    """
    g = ua_engine.Game(seed=game["seed"], first=game["first"], deck0=game["deck0"], deck1=game["deck1"])
    winner = game["winner"]
    for i, n in zip(game["actions"], game["n_legal"]):
        if g.is_over:
            raise RuntimeError("記録より先に試合が終わった（教材を作ったときとエンジンが違う）")
        p = g.current_player
        if len(g.legal_actions()) != n:
            raise RuntimeError("選べる行動の数が記録と違う（教材を作ったときとエンジンが違う）")
        if n > 1:
            gl, tok, act = g.observe(p)
            won = 0.5 if winner is None else float(winner == p)
            yield (
                np.asarray(gl, dtype=np.float32),
                np.asarray(tok, dtype=np.float32).reshape(-1, ua_engine.TOKEN_DIM),
                np.asarray(act, dtype=np.int64).reshape(-1, ua_engine.ACTION_DIM),
                i,
                won,
            )
        g.step(i)


def batches(games, batch_size, shuffle=True, buffer=20_000, seed=0):
    """場面をまとめて返す。`shuffle` なら、試合の順番を混ぜ、さらに `buffer` 個ためてから混ぜて取り出す。"""
    rng = random.Random(seed)
    order = list(games)
    if shuffle:
        rng.shuffle(order)
    pool = []

    def take():
        k = min(batch_size, len(pool))
        if shuffle:
            # 混ぜた位置から取り出す（末尾と入れ替えてから取ると速い）。
            for j in range(k):
                r = rng.randrange(len(pool) - j)
                pool[r], pool[-1 - j] = pool[-1 - j], pool[r]
        picked = pool[-k:]
        del pool[-k:]
        return collate(picked)

    def flush(force):
        while len(pool) >= max(buffer, batch_size) or (force and pool):
            yield take()

    for game in order:
        pool.extend(replay(game))
        yield from flush(False)
    yield from flush(True)


def collate(samples):
    """場面を、行数をそろえた配列にまとめる。足りない行は0で埋め、マスクで印を付ける。"""
    b = len(samples)
    nt = max(s[1].shape[0] for s in samples)
    na = max(s[2].shape[0] for s in samples)
    gl = np.stack([s[0] for s in samples])
    tok = np.zeros((b, nt, ua_engine.TOKEN_DIM), dtype=np.float32)
    tok_mask = np.zeros((b, nt), dtype=bool)  # True が本物の行
    act = np.full((b, na, ua_engine.ACTION_DIM), -1, dtype=np.int64)
    act_mask = np.zeros((b, na), dtype=bool)
    for k, s in enumerate(samples):
        tok[k, : s[1].shape[0]] = s[1]
        tok_mask[k, : s[1].shape[0]] = True
        act[k, : s[2].shape[0]] = s[2]
        act_mask[k, : s[2].shape[0]] = True
    label = np.array([s[3] for s in samples], dtype=np.int64)
    won = np.array([s[4] for s in samples], dtype=np.float32)
    return gl, tok, tok_mask, act, act_mask, label, won
