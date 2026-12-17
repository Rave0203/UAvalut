"""模倣学習: NPC が選んだ行動を当てるようにモデルを学習する。

使い方（ai-engine/python フォルダで）:
    python imitation/train.py --games data/games.jsonl --out data/imitation.pt --epochs 5

GPU（CUDA）があれば自動で使う。試合の5%を確かめ用に取り分け、各エポックの終わりに、
NPC と同じ行動を選べた割合（一致率）と、勝ち負けの当たり具合を表示する。
"""

import argparse
import math
import random
import time

import torch
import torch.nn.functional as F

import ua_engine

from data import batches, load_games, split_games
from model import Net, to_tensors


def evaluate(net, games, device, batch_size):
    net.eval()
    n = correct = 0
    vloss = 0.0
    with torch.no_grad():
        for batch in batches(games, batch_size, shuffle=False):
            gl, tok, tm, act, am, label, won = to_tensors(batch, device)
            logits, value = net(gl, tok, tm, act, am)
            correct += (logits.argmax(-1) == label).sum().item()
            vloss += F.binary_cross_entropy_with_logits(value, won, reduction="sum").item()
            n += label.numel()
    net.train()
    return correct / max(n, 1), vloss / max(n, 1), n


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--games", default="data/games.jsonl")
    ap.add_argument("--out", default="data/imitation.pt")
    ap.add_argument("--epochs", type=int, default=5)
    ap.add_argument("--batch-size", type=int, default=256)
    ap.add_argument("--lr", type=float, default=3e-4)
    ap.add_argument("--d", type=int, default=128, help="モデルの幅")
    ap.add_argument("--layers", type=int, default=3)
    ap.add_argument("--value-weight", type=float, default=0.5, help="勝ち負けを当てる学習の重み")
    ap.add_argument("--max-games", type=int, default=None, help="試しに動かすとき、使う試合の数を絞る")
    args = ap.parse_args()

    device = "cuda" if torch.cuda.is_available() else "cpu"
    games = load_games(args.games)
    if args.max_games:
        # 教材は組み合わせの順に並んでいるので、先頭から取るとデッキが偏る。無作為に選ぶ。
        games = random.Random(0).sample(games, min(args.max_games, len(games)))
    train_games, valid_games = split_games(games)
    print(f"試合: 学習用 {len(train_games)}、確かめ用 {len(valid_games)}。使う装置: {device}")

    net = Net(len(ua_engine.card_kinds()), ua_engine.GLOBAL_DIM, d=args.d, layers=args.layers).to(device)
    opt = torch.optim.AdamW(net.parameters(), lr=args.lr, weight_decay=0.01)
    # 1エポックの手数は、選べる行動が2つ以上の手の数から見積もる。
    steps_per_epoch = math.ceil(sum(sum(1 for n in g["n_legal"] if n > 1) for g in train_games) / args.batch_size)
    total = steps_per_epoch * args.epochs
    sched = torch.optim.lr_scheduler.OneCycleLR(opt, max_lr=args.lr, total_steps=total + 10, pct_start=0.05)

    step = 0
    for epoch in range(args.epochs):
        start = time.time()
        run_loss = run_acc = 0.0
        k = 0
        for batch in batches(train_games, args.batch_size, seed=epoch):
            gl, tok, tm, act, am, label, won = to_tensors(batch, device)
            logits, value = net(gl, tok, tm, act, am)
            loss_p = F.cross_entropy(logits, label)
            loss_v = F.binary_cross_entropy_with_logits(value, won)
            loss = loss_p + args.value_weight * loss_v
            opt.zero_grad()
            loss.backward()
            torch.nn.utils.clip_grad_norm_(net.parameters(), 1.0)
            opt.step()
            if step < total + 10:
                sched.step()
            step += 1
            run_loss += loss_p.item()
            run_acc += (logits.argmax(-1) == label).float().mean().item()
            k += 1
            if k % 500 == 0:
                print(f"  エポック {epoch + 1} 手 {k}/{steps_per_epoch}: 損失 {run_loss / k:.3f}、一致率 {run_acc / k:.3f}", flush=True)
        acc, vloss, n = evaluate(net, valid_games, device, args.batch_size)
        print(
            f"エポック {epoch + 1}: 学習の一致率 {run_acc / max(k, 1):.3f}、確かめ用の一致率 {acc:.3f}"
            f"（{n} 場面）、勝ち負けの損失 {vloss:.3f}、{time.time() - start:.0f} 秒",
            flush=True,
        )
        torch.save({"state": net.state_dict(), "args": vars(args), "n_kinds": len(ua_engine.card_kinds())}, args.out)
    print(f"保存しました: {args.out}")


if __name__ == "__main__":
    main()
