"""模倣学習: NPC が選んだ行動を当てるようにモデルを学習する。

使い方（ai-engine/python フォルダで）:
    python imitation/train.py --games data/games.jsonl --out data/imitation.pt --epochs 5

GPU（CUDA）があれば自動で使う。試合の5%を確かめ用に取り分け、各エポックの終わりに、
NPC と同じ行動を選べた割合（一致率）と、勝ち負けの当たり具合を表示する。

DAgger の教材（dagger.py）を足すときは、`--games` にファイルを並べ、`--init` で前のモデルから続ける:
    python imitation/train.py --games data/games.jsonl data/dagger-1.jsonl --init data/imitation.pt --out data/imitation-d1.pt --epochs 3
"""

import argparse
import math
import time

import torch
import torch.nn.functional as F

import ua_engine

from data import batches, is_dagger, load_split
from model import Net, to_tensors


def value_loss(value, won, reduction="mean"):
    """勝ち負けを当てる学習の損失。DAgger の場面（won が負の数）は入れない。"""
    has = won >= 0
    if not has.any():
        return value.sum() * 0.0
    return F.binary_cross_entropy_with_logits(value[has], won[has], reduction=reduction)


def evaluate(net, games, device, batch_size):
    net.eval()
    n = n_value = correct = 0
    vloss = 0.0
    with torch.no_grad():
        for batch in batches(games, batch_size, shuffle=False):
            gl, tok, tm, act, am, label, won = to_tensors(batch, device)
            logits, value = net(gl, tok, tm, act, am)
            correct += (logits.argmax(-1) == label).sum().item()
            vloss += value_loss(value, won, reduction="sum").item()
            n += label.numel()
            n_value += int((won >= 0).sum())
    net.train()
    return correct / max(n, 1), vloss / max(n_value, 1), n


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--games", nargs="+", default=["data/games.jsonl"], help="教材。DAgger の教材を足すときは、空白で区切って並べる")
    ap.add_argument("--init", default=None, help="このモデルから学習を続ける（省略すると最初から）。モデルの大きさはこのモデルに合わせる")
    ap.add_argument("--out", default="data/imitation.pt")
    ap.add_argument("--epochs", type=int, default=5)
    ap.add_argument("--batch-size", type=int, default=256)
    ap.add_argument("--lr", type=float, default=3e-4)
    ap.add_argument("--d", type=int, default=128, help="モデルの幅")
    ap.add_argument("--layers", type=int, default=3)
    ap.add_argument("--value-weight", type=float, default=0.5, help="勝ち負けを当てる学習の重み")
    ap.add_argument("--max-games", type=int, default=None, help="試しに動かすとき、使う試合の数を絞る（教材のファイルごとの数）")
    args = ap.parse_args()

    device = "cuda" if torch.cuda.is_available() else "cpu"
    train_games, valid_games = load_split(args.games, args.max_games)
    # 確かめ用は、NPC 同士の試合と DAgger の試合（モデルが打った試合）に分けて測る。
    valid_npc = [g for g in valid_games if not is_dagger(g)]
    valid_dagger = [g for g in valid_games if is_dagger(g)]
    n_dagger = sum(is_dagger(g) for g in train_games)
    print(f"試合: 学習用 {len(train_games)}（うち DAgger {n_dagger}）、確かめ用 {len(valid_games)}。使う装置: {device}")

    n_kinds = len(ua_engine.card_kinds())
    init = None
    if args.init:
        init = torch.load(args.init, map_location=device)
        if init["n_kinds"] != n_kinds:
            raise SystemExit("--init のモデルを学習したときと、カードの種類の数が違います（エンジンが変わっています）")
        args.d, args.layers = init["args"]["d"], init["args"]["layers"]
        print(f"{args.init} から続けます（幅 {args.d}、層 {args.layers}）")
    net = Net(n_kinds, ua_engine.GLOBAL_DIM, d=args.d, layers=args.layers).to(device)
    if init:
        net.load_state_dict(init["state"])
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
            loss_v = value_loss(value, won)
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
        acc, vloss, n = evaluate(net, valid_npc, device, args.batch_size)
        text = f"エポック {epoch + 1}: 学習の一致率 {run_acc / max(k, 1):.3f}、確かめ用の一致率 {acc:.3f}（{n} 場面）、勝ち負けの損失 {vloss:.3f}"
        if valid_dagger:
            acc_d, _, n_d = evaluate(net, valid_dagger, device, args.batch_size)
            text += f"、DAgger の場面の一致率 {acc_d:.3f}（{n_d} 場面）"
        print(f"{text}、{time.time() - start:.0f} 秒", flush=True)
        torch.save({"state": net.state_dict(), "args": vars(args), "n_kinds": n_kinds}, args.out)
    print(f"保存しました: {args.out}")


if __name__ == "__main__":
    main()
