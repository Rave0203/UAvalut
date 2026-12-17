"""模倣学習の結果を読むための診断。学習はしない。

使い方（ai-engine/python フォルダで）:
    python imitation/diagnose.py decks --games data/games.jsonl
    python imitation/diagnose.py match --model data/imitation.pt
    python imitation/diagnose.py ladder --levels random,2,4,6 --workers 8

decks: 教材（NPC 同士の試合）から、デッキごとの NPC の勝率を出す。
    モデルのデッキごとの勝率を読むときの基準にする。エンジンも PyTorch も要らない。
match: 学習したモデルが NPC と同じ手を選べた割合（一致率）を、場面の種類ごとに分けて出す。
    学習に使った場面と、使っていない確かめ用の場面の一致率も並べる。
ladder: 古い版の NPC や、でたらめに選ぶ相手を、最新の NPC と戦わせる。
    evaluate.py と同じ試合（同じ種、同じ先後）なので、モデルの勝率がどの版と同じくらいかが分かる。
"""

import argparse
import itertools
import json
import math
import multiprocessing as mp
import random
import time
import unicodedata

# 観測の列（docs/observation.md）。model.py は PyTorch を読み込むので、ここでは使う分だけ書く。
ZONE, POS = 2, 3
A_TYPE, A_CARD, A_ONTO, A_LINE, A_NUM, A_LIFE = range(6)
# globals の 8〜23 番（場面の種類）と 49〜63 番（カードを選ぶ場面の目的）
G_SCENE, G_PURPOSE = 8, 49
SCENES = [
    "なし", "マリガン", "エクストラドロー", "移動", "メイン", "アタック", "ブロック", "ライフを選ぶ",
    "トリガー", "カードを選ぶ", "はい・いいえ", "選択肢", "リムーブ", "効果の順番", "止まる", "終わり",
]
SELECT_SCENE = SCENES.index("カードを選ぶ")
PURPOSES = [
    "効果の対象", "山札から加える", "手札を捨てる", "4レイドオグリの移動", "手札から登場", "レイドの重ね先", "手札上限",
    "起動メインで捨てる", "山札の上に置く順番", "手札か場外から探す", "手札を山札の上に置く", "場外からリムーブへ",
    "一番上のカードを移す先", "ご主人を選ぶために捨てる", "効果で捨てる",
]
# 手札、場外、リムーブのカードは、1枚ごとの状態を持たない。同じ種類のカードなら、どれを指しても同じ手になる。
FREE_ZONES = (0, 3, 4)


def margin(wins, total):
    """勝率の誤差（95%の範囲の半分）を、ポイントで返す。448試合で35%なら約4.4。"""
    if total <= 0:
        return 0.0
    p = wins / total
    return 196.0 * math.sqrt(p * (1 - p) / total)


def rate(wins, total):
    return f"{100 * wins / total:.1f}%" if total else "-"


def read_games(paths):
    games = []
    for path in paths:
        with open(path, encoding="utf-8") as f:
            games.extend(json.loads(line) for line in f if line.strip())
    return games


def width(text):
    return sum(2 if unicodedata.east_asian_width(c) in "FWA" else 1 for c in text)


def print_table(header, rows):
    """列の幅をそろえて表示する（全角の文字は2文字分に数える）。"""
    rows = [[str(c) for c in r] for r in rows]
    widths = [max(width(r[k]) for r in [header] + rows) for k in range(len(header))]
    for r in [header] + rows:
        cells = [r[0] + " " * (widths[0] - width(r[0]))]
        cells += [" " * (widths[k] - width(r[k])) + r[k] for k in range(1, len(r))]
        print("  " + "  ".join(cells))


# ---------- decks: NPC 同士の、デッキごとの勝率 ----------


def deck_table(games):
    """戻り値: ({デッキ: [勝ち数, 試合数]}, 先攻の勝ち数, 勝ち負けが決まった試合数, 決まらなかった試合数)"""
    stat = {}
    first_wins = decided = undecided = 0
    for g in games:
        for side in (0, 1):
            s = stat.setdefault(g[f"deck{side}"], [0, 0])
            s[1] += 1
            s[0] += g["winner"] == side
        if g["winner"] is None:
            undecided += 1
        else:
            decided += 1
            first_wins += g["winner"] == g["first"]
    return stat, first_wins, decided, undecided


def cmd_decks(args):
    games = read_games(args.games)
    npc = [g for g in games if "labels" not in g]
    if len(npc) < len(games):
        print(f"DAgger の記録 {len(games) - len(npc)} 試合は数えません（モデルが打った試合なので）。")
    stat, first_wins, decided, undecided = deck_table(npc)
    print(f"NPC 同士の {len(npc)} 試合。デッキごとの勝率（そのデッキを使った側の勝率）:")
    rows = [
        [d, f"{w}/{n}", rate(w, n), f"±{margin(w, n):.1f}"]
        for d, (w, n) in sorted(stat.items(), key=lambda x: -x[1][0] / max(x[1][1], 1))
    ]
    print_table(["デッキ", "勝ち/試合", "勝率", "誤差"], rows)
    print(f"先攻の勝率: {rate(first_wins, decided)}（{first_wins}/{decided}）。勝ち負けが決まらなかった試合: {undecided}")
    print("モデルのデッキごとの勝率は、5割ではなく、この表の勝率と比べます。")


# ---------- match: 一致率の内訳 ----------


def one_hot_index(values):
    """1 が立っている位置。どこにも立っていなければ None。"""
    best = max(range(len(values)), key=lambda k: values[k])
    return best if values[best] > 0 else None


def card_key(tok, row):
    """行動が指すカードを、「同じ手かどうか」を比べられる形にする。"""
    if row < 0:
        return None
    t = tok[row]
    if int(t[ZONE]) in FREE_ZONES:
        return tuple(float(x) for k, x in enumerate(t) if k != POS)
    return row


def action_key(tok, a):
    """同じ意味の手なら同じ値になる。手札に同じカードが2枚あるとき、どちらを出しても同じ値。"""
    return (
        int(a[A_TYPE]),
        card_key(tok, int(a[A_CARD])),
        card_key(tok, int(a[A_ONTO])),
        int(a[A_LINE]),
        int(a[A_NUM]),
        int(a[A_LIFE]),
    )


def describe(sample, pred):
    """1つの場面について、分け方（場面の種類など）と、モデルの手が合っていたかをまとめる。"""
    gl, tok, act, label, won, deck = sample
    scene = one_hot_index([gl[G_SCENE + k] for k in range(len(SCENES))])
    purpose = None
    if scene == SELECT_SCENE:
        k = one_hot_index([gl[G_PURPOSE + k] for k in range(len(PURPOSES))])
        purpose = "不明" if k is None else PURPOSES[k]
    n = len(act)
    hit = pred == label
    return {
        "scene": SCENES[scene or 0],
        "purpose": purpose,
        "options": "2" if n == 2 else "3〜4" if n <= 4 else "5〜8" if n <= 8 else "9〜16" if n <= 16 else "17以上",
        "deck": deck,
        "n": n,
        "hit": hit,
        "same": hit or action_key(tok, act[pred]) == action_key(tok, act[label]),
        "first": label == 0,
        "dagger": won < 0,
    }


def summarize(rows, key):
    """`key` の値ごとに、場面数、一致した数などを数える。間違いの多い順に並べて返す。"""
    groups = {}
    for r in rows:
        if r[key] is None:
            continue
        g = groups.setdefault(r[key], {"n": 0, "hit": 0, "same": 0, "first": 0, "options": 0})
        g["n"] += 1
        g["hit"] += r["hit"]
        g["same"] += r["same"]
        g["first"] += r["first"]
        g["options"] += r["n"]
    return sorted(groups.items(), key=lambda x: -(x[1]["n"] - x[1]["hit"]))


def print_summary(title, rows, key):
    groups = summarize(rows, key)
    total = sum(g["n"] for _, g in groups)
    misses = sum(g["n"] - g["hit"] for _, g in groups)
    print(f"\n{title}")
    table = [
        [
            name,
            g["n"],
            rate(g["n"], total),
            rate(g["hit"], g["n"]),
            rate(g["same"], g["n"]),
            rate(g["first"], g["n"]),
            f"{g['options'] / g['n']:.1f}",
            rate(g["n"] - g["hit"], misses),
        ]
        for name, g in groups
    ]
    print_table(["分け方", "場面数", "場面の割合", "一致率", "同じ意味の手も含む", "NPCが先頭を選ぶ割合", "選べる数の平均", "間違いに占める割合"], table)


def overall(rows):
    n = len(rows)
    hit = sum(r["hit"] for r in rows)
    same = sum(r["same"] for r in rows)
    return f"一致率 {rate(hit, n)}、同じ意味の手も含めると {rate(same, n)}（{n} 場面）"


def scan(net, games, device, batch_size):
    """試合をなぞり直し、場面ごとにモデルの手を調べる。"""
    import torch

    from data import collate, replay
    from model import to_tensors

    rows, chunk = [], []

    def flush():
        gl, tok, tm, act, am, _, _ = to_tensors(collate(chunk), device)
        with torch.no_grad():
            logits, _ = net(gl, tok, tm, act, am)
        for sample, pred in zip(chunk, logits.argmax(-1).tolist()):
            rows.append(describe(sample, pred))
        chunk.clear()

    for game in games:
        for sample in replay(game):
            chunk.append(sample)
            if len(chunk) >= batch_size:
                flush()
    if chunk:
        flush()
    return rows


def cmd_match(args):
    import torch

    from data import load_split
    from evaluate import load

    device = "cuda" if torch.cuda.is_available() else "cpu"
    trained = torch.load(args.model, map_location="cpu")["args"]
    net = load(args.model, device)
    paths = args.games or trained["games"]
    # train.py と同じ分け方で、学習用と確かめ用に分ける。
    train_games, valid_games = load_split(paths, trained.get("max_games"))
    if args.valid_games:
        valid_games = valid_games[: args.valid_games]
    k = min(len(train_games), args.train_games or len(valid_games))
    train_games = random.Random(1).sample(train_games, k)
    print(f"教材: {paths}。確かめ用 {len(valid_games)} 試合、学習用から {len(train_games)} 試合を調べます。使う装置: {device}")

    start = time.time()
    train_rows = scan(net, train_games, device, args.batch_size)
    valid_rows = scan(net, valid_games, device, args.batch_size)
    print(f"調べ終わりました（{time.time() - start:.0f} 秒）。\n")

    for name, rows in (("学習に使った場面", train_rows), ("確かめ用の場面", valid_rows)):
        npc = [r for r in rows if not r["dagger"]]
        dagger = [r for r in rows if r["dagger"]]
        print(f"{name}（NPC 同士の試合）: {overall(npc)}")
        if dagger:
            print(f"{name}（DAgger の試合）: {overall(dagger)}")
    print("学習に使った場面の一致率だけが高ければ教材が足りず、両方とも低ければモデルが小さいか、学習が足りません。")

    print("\nここから下は、確かめ用の場面の内訳です。間違いの多い順に並べています。")
    print_summary("場面の種類ごと", valid_rows, "scene")
    print_summary("「カードを選ぶ」場面の目的ごと", valid_rows, "purpose")
    print_summary("選べる行動の数ごと", valid_rows, "options")
    print_summary("決める番のプレイヤーのデッキごと", valid_rows, "deck")


# ---------- ladder: 古い版の NPC などを、最新の NPC と戦わせる ----------


def ladder_game(task):
    import ua_engine

    who, deck0, deck1, seed, first, level = task
    g = ua_engine.Game(seed=seed, first=first, deck0=deck0, deck1=deck1)
    rng = random.Random(seed)
    while not g.is_over:
        n = len(g.legal_actions())
        if n == 1:
            i = 0
        elif g.current_player == 1:
            i = g.npc_action(level)
        elif who == "random":
            i = rng.randrange(n)
        else:
            i = g.npc_action(int(who))
        g.step(i)
    return who, deck0, g.winner == 0


def cmd_ladder(args):
    import ua_engine

    levels = args.levels.split(",")
    for who in levels:
        if who != "random" and not who.isdigit():
            raise SystemExit(f"--levels には random か NPC の版の数字を書きます: {who}")
    decks = args.decks.split(",") if args.decks else ua_engine.deck_names()
    tasks = []
    for who in levels:
        # 種と先後は evaluate.py と同じ。モデルの勝率と、同じ試合で比べられる。
        for k, (d0, d1) in enumerate(itertools.permutations(decks, 2)):
            for j in range(args.games_per_pair):
                tasks.append((who, d0, d1, args.seed_base + k * 1000 + j, j % 2, args.level))

    total = {who: [0, 0] for who in levels}
    per_deck = {who: {d: [0, 0] for d in decks} for who in levels}
    start = time.time()
    done = 0
    with mp.Pool(args.workers) as pool:
        for who, deck, won in pool.imap_unordered(ladder_game, tasks, chunksize=4):
            for s in (total[who], per_deck[who][deck]):
                s[0] += won
                s[1] += 1
            done += 1
            if done % 200 == 0 or done == len(tasks):
                print(f"{done}/{len(tasks)} 試合、{time.time() - start:.0f} 秒", flush=True)

    name = lambda who: "でたらめに選ぶ" if who == "random" else f"rule-v{who}"
    print("\n最新の NPC に対する勝率:")
    print_table(
        ["打ち手", "勝ち/試合", "勝率", "誤差"],
        [[name(w), f"{total[w][0]}/{total[w][1]}", rate(*total[w]), f"±{margin(*total[w]):.1f}"] for w in levels],
    )
    print("\nデッキごと（その打ち手が使ったデッキ）:")
    print_table(["デッキ"] + [name(w) for w in levels], [[d] + [rate(*per_deck[w][d]) for w in levels] for d in decks])


def main():
    ap = argparse.ArgumentParser(description="模倣学習の結果を読むための診断")
    sub = ap.add_subparsers(dest="command", required=True)

    p = sub.add_parser("decks", help="教材から、NPC 同士のデッキごとの勝率を出す")
    p.add_argument("--games", nargs="+", default=["data/games.jsonl"])
    p.set_defaults(run=cmd_decks)

    p = sub.add_parser("match", help="一致率を、場面の種類ごとに分けて出す")
    p.add_argument("--model", default="data/imitation.pt")
    p.add_argument("--games", nargs="+", default=None, help="教材。省略すると、モデルを学習したときの教材")
    p.add_argument("--valid-games", type=int, default=None, help="確かめ用の試合のうち、調べる数（省略すると全部）")
    p.add_argument("--train-games", type=int, default=None, help="学習用の試合のうち、調べる数（省略すると確かめ用と同じ数）")
    p.add_argument("--batch-size", type=int, default=256)
    p.set_defaults(run=cmd_match)

    p = sub.add_parser("ladder", help="古い版の NPC などを、最新の NPC と戦わせる")
    p.add_argument("--levels", default="random,2,4,6", help="戦わせる打ち手。random（でたらめに選ぶ）か NPC の版をカンマ区切りで")
    p.add_argument("--games-per-pair", type=int, default=8)
    p.add_argument("--workers", type=int, default=mp.cpu_count())
    p.add_argument("--level", type=int, default=None, help="相手の NPC の版（省略すると最新）")
    p.add_argument("--seed-base", type=int, default=9_000_000, help="evaluate.py と同じ値にすると、同じ試合になる")
    p.add_argument("--decks", default=None)
    p.set_defaults(run=cmd_ladder)

    args = ap.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
