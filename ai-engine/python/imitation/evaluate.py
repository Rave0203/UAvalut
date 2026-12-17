"""学習したモデルを NPC と戦わせて、勝率を測る。

使い方（ai-engine/python フォルダで）:
    python imitation/evaluate.py --model data/imitation.pt --games-per-pair 10

8デッキの全部の組み合わせで、片方をモデル、もう片方を NPC にする（先後とデッキも入れ替える）。
モデルは、選べる行動のうち点数が一番高いものを選ぶ。
"""

import argparse
import itertools
import time

import numpy as np
import torch

import ua_engine

from data import collate
from diagnose import margin
from model import Net, to_tensors


def load(path, device):
    ck = torch.load(path, map_location=device)
    a = ck["args"]
    net = Net(ck["n_kinds"], ua_engine.GLOBAL_DIM, d=a["d"], layers=a["layers"]).to(device)
    net.load_state_dict(ck["state"])
    net.eval()
    return net


# 観測の行動の種類（docs/observation.md）: 2 は「移動する」の切り替え、3 は「移動を確定」。
TOGGLE_MOVE, CONFIRM_MOVES = 2, 3


class MoveGuard:
    """移動フェイズで、モデルが同じカードの「移動する」を付けたり外したりし続けないようにする。

    モデルはいつも点数が一番高い手を選ぶので、付けた状態と外した状態の点数が入れ替わると、
    「移動を確定」を選ばずに同じ切り替えを繰り返し、試合が終わらなくなる（DAgger の3回目で起きた）。
    そこで、1回の移動フェイズの中では、同じカードの切り替えは1回だけにする。
    NPC も1枚につき1回しか切り替えないので、NPC の手を真似るうえで困ることはない。
    1試合で、モデルが打つプレイヤーごとに1つ作る。移動フェイズは1ターンに1回なので、ターンが変わったら忘れる。
    """

    def __init__(self):
        self.turn = None
        self.toggled = set()

    def banned(self, turn, types):
        """選べない行動の番号。移動フェイズでなければ空。"""
        if turn != self.turn:
            self.turn, self.toggled = turn, set()
        if CONFIRM_MOVES not in types:
            return set()
        return self.toggled

    def chose(self, types, i):
        if types[i] == TOGGLE_MOVE:
            # 移動フェイズの中では、候補のカードの並びは変わらないので、番号で覚えられる。
            self.toggled.add(i)


def model_action(net, game, player, device, guard=None):
    """モデルに手を選ばせる。`guard`（MoveGuard）を渡すと、移動の切り替えの繰り返しを防ぐ。"""
    gl, tok, act = game.observe(player)
    types = [int(a[0]) for a in np.asarray(act, dtype=np.int64).reshape(-1, ua_engine.ACTION_DIM)]
    if len(act) == 1:
        return 0
    s = (
        np.asarray(gl, dtype=np.float32),
        np.asarray(tok, dtype=np.float32).reshape(-1, ua_engine.TOKEN_DIM),
        np.asarray(act, dtype=np.int64).reshape(-1, ua_engine.ACTION_DIM),
        0,
        0.5,
    )
    gl, tok, tm, act, am, _, _ = to_tensors(collate([s]), device)
    with torch.no_grad():
        logits, _ = net(gl, tok, tm, act, am)
    scores = logits[0]
    if guard is not None:
        banned = guard.banned(game.turn, types)
        if banned:
            scores = scores.clone()
            scores[list(banned)] = float("-inf")
    i = int(scores.argmax())
    if guard is not None:
        guard.chose(types, i)
    return i


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--model", default="data/imitation.pt")
    ap.add_argument("--games-per-pair", type=int, default=10)
    ap.add_argument("--level", type=int, default=None, help="相手の NPC の版（省略すると最新）")
    ap.add_argument("--seed-base", type=int, default=9_000_000, help="教材と重ならない種にする")
    ap.add_argument("--decks", default=None)
    args = ap.parse_args()

    device = "cuda" if torch.cuda.is_available() else "cpu"
    torch.set_num_threads(1)
    net = load(args.model, device)
    decks = args.decks.split(",") if args.decks else ua_engine.deck_names()
    per_deck = {d: [0, 0] for d in decks}
    wins = total = 0
    start = time.time()
    for k, (d0, d1) in enumerate(itertools.permutations(decks, 2)):
        for j in range(args.games_per_pair):
            g = ua_engine.Game(seed=args.seed_base + k * 1000 + j, first=j % 2, deck0=d0, deck1=d1)
            # モデルはいつもプレイヤー0（deck0）。デッキの組み合わせは permutations で両方向を回る。
            guard = MoveGuard()
            while not g.is_over:
                p = g.current_player
                i = model_action(net, g, p, device, guard) if p == 0 else g.npc_action(args.level)
                g.step(i)
            won = g.winner == 0
            wins += won
            total += 1
            per_deck[d0][0] += won
            per_deck[d0][1] += 1
        print(f"{d0} 対 {d1}: ここまで {wins}/{total}（{100 * wins / total:.1f}%）、{time.time() - start:.0f} 秒", flush=True)
    print("モデルが使ったデッキごとの勝率:")
    for d, (w, n) in per_deck.items():
        print(f"  {d:24s} {w}/{n}（{100 * w / max(n, 1):.1f}%）")
    print(f"全体: {wins}/{total}（{100 * wins / total:.1f}%、誤差 ±{margin(wins, total):.1f} ポイント）")


if __name__ == "__main__":
    main()
