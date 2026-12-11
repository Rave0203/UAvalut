---
title: テストケースの書き方
---

# このメモについて

[tests/cases](../tests/cases) のJSONの書き方をまとめる。
1件のケースは「最初の盤面（setup）→ 行う操作（actions）→ 確かめること（expect）」の3つでできている。
公式Q&Aの裁定や仕様メモの合意を、そのまま1件のケースにする。Rustを読まなくても、ケースを読んだり足したりできる。

# 1. ケース1件の形

| 項目 | 内容 |
|---|---|
| `id` | ケースの名前。仕様メモのID（A1、004 など）や公式Q&Aの番号から始める |
| `title` | 何を確かめるかを日本語で1行 |
| `source` | 根拠（仕様メモの項目、公式Q&Aの番号） |
| `setup` | 最初の盤面（2） |
| `actions` | 行う操作の順番（3） |
| `expect` | 確かめること（4） |

# 2. 最初の盤面（setup）

| 項目 | 内容 |
|---|---|
| `active` | 手番のプレイヤー（0 か 1） |
| `phase` | `START` / `MOVE` / `MAIN` / `ATTACK` / `END` |
| `players` | 2人分。書かなかったゾーンは空。`{}` なら何もない |

プレイヤーごとに書けるゾーン: `hand`、`front`、`energy`、`deck`（上から順）、`life`、`trash`（場外）、`removed`（リムーブエリア）。
`lifeFill` / `deckFill` を書くと、その枚数だけ効果のないカード（088）で埋める。省略すると、ライフは書いた枚数だけ、山札は書いた枚数に加えて20枚で埋める（山札切れで負けないように）。
`ap` は `{"total": 3, "active": 3}` のように、APカードの枚数とアクティブな枚数。省略すると3枚・すべてアクティブ。

カード1枚の書き方は次のとおり。

| 項目 | 内容 |
|---|---|
| `card` | カード番号 |
| `as` | このケースの中で呼ぶ名前（操作や確認で使う） |
| `state` | `ACTIVE` / `REST`。省略すると、場のカードは `ACTIVE` |
| `raidedOn` | レイド状態にするとき、下に重なっているカードの番号 |
| `grant` | このターン中だけ持たせる効果（[dsl.md](dsl.md) の statics と同じ書き方） |

# 3. 操作（actions）

`{"player": 0, "do": "Play", "card": "名前", "line": "ENERGY"}` のように書く。`do` の種類は [actions-and-log.md](actions-and-log.md) の行動と同じ。ほかに、ダメージを与えた側がライフのカードを指定する `PickLife` がある。
`card` には `as` で付けた名前を書く。

操作を書き終えたあとに選ぶ場面が残っていたら、テストの実行側が一番単純な選び方で進める。

- 「まで」の選択は0枚
- 「してもよい」はしない
- 同時に発動した効果は一覧の先頭から処理
- 必ず選ぶ場面では候補の先頭
- 山札の下に置く順番は見た順のまま

これを、手番のプレイヤーが次の行動を選ぶ場面になるまで続ける。

# 4. 確かめること（expect）

| `check` | 内容 |
|---|---|
| `zone` | `card` が `eq` のゾーンにある（`HAND` / `FRONT` / `ENERGY` / `DECK` / `LIFE` / `TRASH` / `REMOVED`） |
| `count` | `player` の `zone` の枚数 |
| `state` | `card` が `ACTIVE` か `REST` |
| `bp` | `card` の、効果を含めた今のBP |
| `raided` | `card` がレイド状態か |
| `energy` | `player` の `color` の発生エナジーの合計 |
| `apActive` | `player` のアクティブなAPカードの枚数 |
| `apCostInHand` | 手札の `card` を今使うときの消費AP |
| `lastUsedFromHand` | `player` がこのターンに手札から最後に使ったカード |
| `legal` | `action` が選べるか（`eq` が true / false） |
| `canSelect` | いま選んでいる場面で、`card` を対象に選べるか |
| `decision` | 次に `player` が決める場面の種類（`Main`、`Move`、`Select` など） |
| `phase` | 今のフェイズ |
| `gameOver` | 試合が終わったか |
| `afterRest` | `card` をレストにしたあとで `then` を確かめる |
| `resolvedCount` | `player` の効果 `ability`（cards.json の効果の id）が、このケースの中で処理された回数。同じ効果のカードが何枚あっても合計で数える |
