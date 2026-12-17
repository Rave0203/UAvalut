"""教材（gen_games.py と dagger.py が書いた対戦の記録）をなぞり直して、学習用の場面を作る。

1つの場面は、決める番のプレイヤーから見た観測と、NPC が選んだ行動の番号、その試合に勝ったかどうか。
選べる行動が1つしかない場面は、学ぶことがないので入れない。

dagger.py の記録（DAgger の教材）は、実際に打った手（actions）と、NPC ならこう打つという手（labels）が別になっている。
盤面は actions で進め、当てる答えには labels を使う。
"""

import json
import random

import numpy as np

import ua_engine


# 「勝ち負けを当てる学習に使わない場面」の印（replay が返す won の値）。
NO_VALUE = -1.0


def load_games(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def is_dagger(game):
    """dagger.py が書いた記録（モデルが打ち、NPC の手を答えとして付けたもの）か。"""
    return "labels" in game


def sample_games(games, max_games):
    """試しに動かすときに、使う試合の数を絞る。`max_games` が None なら全部使う。

    教材は組み合わせの順に並んでいるので、先頭から取るとデッキが偏る。無作為に選ぶ。
    """
    if not max_games:
        return list(games)
    return random.Random(0).sample(games, min(max_games, len(games)))


def split_games(games, valid_ratio=0.05, seed=0):
    """試合単位で、学習用と確かめ用に分ける（同じ試合の場面が両方に入らないように）。"""
    games = list(games)
    random.Random(seed).shuffle(games)
    n_valid = max(1, int(len(games) * valid_ratio))
    return games[n_valid:], games[:n_valid]


def load_split(paths, max_games=None):
    """教材のファイルを読み、学習用と確かめ用の試合に分けて返す。`paths` はファイル名1つか、その並び。

    分けるのはファイルごと。DAgger の教材を足しても、前からある教材の確かめ用の試合は変わらない。
    全部まとめてから分けると、前のモデルが学習で見た試合が確かめ用に混ざり、一致率が高く出てしまう。
    `max_games` もファイルごとに数える。
    """
    if isinstance(paths, str):
        paths = [paths]
    train, valid = [], []
    for path in paths:
        t, v = split_games(sample_games(load_games(path), max_games))
        train += t
        valid += v
    return train, valid


def replay(game):
    """1試合をなぞり直し、場面を1つずつ返す。

    返すもの: (globals, tokens, actions, label, won, deck)
        globals: float32 (GLOBAL_DIM,)
        tokens: float32 (トークン数, TOKEN_DIM)
        actions: int64 (行動数, ACTION_DIM)
        label: NPC が選んだ行動の番号
        won: 決める番のプレイヤーが勝ったら 1.0、負けたら 0.0、決まらなければ 0.5。
            DAgger の記録では NO_VALUE（モデルが打った試合の勝ち負けは、NPC 同士の勝ち負けと意味が違うので、学習に使わない）
        deck: 決める番のプレイヤーのデッキの名前（診断で使う）
    """
    g = ua_engine.Game(seed=game["seed"], first=game["first"], deck0=game["deck0"], deck1=game["deck1"])
    winner = game["winner"]
    dagger = is_dagger(game)
    labels = game["labels"] if dagger else game["actions"]
    if not (len(game["actions"]) == len(labels) == len(game["n_legal"])):
        raise RuntimeError("記録の actions、labels、n_legal の長さが合わない")
    for i, label, n in zip(game["actions"], labels, game["n_legal"]):
        if g.is_over:
            raise RuntimeError("記録より先に試合が終わった（教材を作ったときとエンジンが違う）")
        p = g.current_player
        if len(g.legal_actions()) != n:
            raise RuntimeError("選べる行動の数が記録と違う（教材を作ったときとエンジンが違う）")
        if n > 1:
            if not 0 <= label < n:
                raise RuntimeError("答えの番号が、選べる行動の数を超えている")
            gl, tok, act = g.observe(p)
            if dagger:
                won = NO_VALUE
            else:
                won = 0.5 if winner is None else float(winner == p)
            yield (
                np.asarray(gl, dtype=np.float32),
                np.asarray(tok, dtype=np.float32).reshape(-1, ua_engine.TOKEN_DIM),
                np.asarray(act, dtype=np.int64).reshape(-1, ua_engine.ACTION_DIM),
                label,
                won,
                game["deck0"] if p == 0 else game["deck1"],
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
