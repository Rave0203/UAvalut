---
title: カード効果データ（DSL）の書き方
---

# このメモについて

[data/cards.json](../data/cards.json) の書き方をまとめる。
部品は学習対象の2デッキ（29種）に必要なものだけを用意した。新しいカードを足すときに部品が足りなければ、ここに追加する。
Rust側の型は [src/card.rs](../src/card.rs)。知らない項目名があると読み込みでエラーになるので、書き間違いはテストで見つかる。

# 1. カード1枚の形

| 項目 | 内容 |
|---|---|
| `no` / `name` | カード番号とカード名（cards-data.js と同じ） |
| `type` | `CHARACTER` か `EVENT` |
| `color` | `YELLOW` / `GREEN` など |
| `req` | 必要エナジーの数。cards-data.js の「黄-」は 0 |
| `ap` | 消費AP |
| `bp` | 印刷されたBP（「1000+」の + は付けない） |
| `gen` | 印刷された発生エナジーの数。条件付きの+分は含めない（004 は 1） |
| `raid` | 【レイド】を持つ場合だけ。`onto` は重ねる先のカード名 |
| `useCondition` | イベントを使える条件（098） |
| `abilities` | 効果の一覧（下の2） |
| `trigger` | トリガー。`kind` は種類（デッキの枚数制限とログ用）、`steps` は中身 |

# 2. 効果（ability）の形

| 項目 | 内容 |
|---|---|
| `id` | カードの中で効果を区別する名前 |
| `raidOnly` | `true` なら【レイド】の枠の中の効果。レイドしていないと無効（公式Q&A Q51） |
| `when` | いつ働くか（下の表） |
| `condition` | 働く条件（3） |
| `limit` | `oncePerTurnByName`: 同じ名前のカード全体で1ターン1回（Q770） |
| `steps` | 発動したときに上から順に行う処理（4） |
| `statics` | 常に働く効果（5）。`when` が `CONTINUOUS` のときだけ使う |
| `scope` | 常に働く効果が、このカード以外に及ぶときの範囲（010） |

`when.event` の種類は次のとおり。

| 値 | 意味 |
|---|---|
| `ON_PLAY` | 【登場時】。`alsoOn: ["ON_KO"]` で【退場時】にも働く（ST110） |
| `ON_KO` | 【退場時】 |
| `ON_ATTACK` | 【アタック時】 |
| `ON_MOVED` | 移動した時。`from` / `to` で向きを指定（省略すればどちら向きでも） |
| `ON_RAIDED_UPON` | このキャラが他のキャラにレイドされた時（003） |
| `END_OF_OWN_ATTACK_PHASE` | 自分のアタックフェイズ終了時 |
| `ACTIVATE_MAIN` | 【起動メイン】。`costs` に支払い（`REST_SELF`、`DISCARD`） |
| `CONTINUOUS` | 常に働く。`zone: "HAND"` なら手札にある間だけ（消費APの軽減） |
| `EVENT_USE` | イベントを使った時 |

# 3. 条件（condition）

| `type` | 意味 |
|---|---|
| `ALL` | `of` の条件をすべて満たす |
| `SELF_IN_ZONE` | このカードが `zone`（`FRONT` / `ENERGY`）にある |
| `SELF_ACTIVE` | このカードがアクティブ |
| `MY_TURN` | 自分のターン中 |
| `OWN_FIELD_HAS_NAME` | 自分の場に `name` のカードがある |
| `OWN_LIFE_AT_MOST` | 自分のライフが `count` 枚以下 |
| `OPP_FRONT_RESTED_AT_MOST` | 相手のフロントLのレストのキャラが `count` 枚以下（処理する時点で数える） |
| `LAST_USED_FROM_HAND` | このターンに手札から最後に使ったカードが `name`（`reqMin` で必要エナジーの下限）。効果で出したカードは含まない（仕様メモ A7） |
| `USED_JUST_BEFORE_THIS` | このカードの直前に手札から使ったカードが `name` |

# 4. 処理（steps）

どの処理にも `if` を付けられる。`{"step": "look", "picked": 1}` は「id が look の処理で1枚以上選んだ場合」、`{"step": "selfko", "done": true}` は「その処理を実行した場合」、`{"cond": {...}}` は3の条件を満たす場合。

| `op` | 内容 |
|---|---|
| `DRAW` | `count` 枚引く |
| `DISCARD` | 手札を `count` 枚選んで場外へ（必ず選ぶ） |
| `LOOK_TOP` | 山札の上 `count` 枚を見て、`pick` の条件のカードを `min`〜`max` 枚公開して手札へ。残りは好きな順で山札の下へ |
| `ACT_ON` | `target` で選んだカードに、`do` の動作を順に行う。`insteadIf` を付けると、条件を満たすとき代わりの動作を選べる（031） |
| `ACTIVATE_AP` | 自分のAPカードを `min`〜`max` 枚アクティブにする |
| `MASS_MOVE` | 006 の移動。エナジーLのキャラと【ステップ】持ちのフロントLのキャラを好きな枚数選び、同時に別のラインへ |
| `PLAY_FROM_HAND` | 手札から `filter` に合うキャラを `min`〜`max` 枚、`state`（`REST` / `ACTIVE`）で登場させる。APは払わず、「使用」にも数えない |
| `MAY` | 中の `steps` を行うかどうかを選ぶ（068） |
| `GRANT_PLAYER` | このターン中、プレイヤーに効果を与える。`on: OWN_CHARACTER_RAIDS` は自分のキャラがレイドするたびに `steps` を行う（100） |
| `DECK_TOP_TO_LIFE` | 山札の上から `count` 枚をライフに置く |
| `TRIGGER_RAID` | 【レイド】トリガー。必要エナジーを満たしていればレイドしてもよいし、手札に加えてもよい（Q56、Q57） |
| `ADD_THIS_TO_HAND` | 【ゲット】トリガー。このカードを手札に加える |

`target`（選び方）は次のとおり。

| 書き方 | 意味 |
|---|---|
| `{"self": true}` | このカード自身 |
| `{"eventCard": true}` | 効果のきっかけになったカード（100 の「レイドしたそのキャラ」） |
| `{"side", "zones", "min", "max"}` | `side`（`OWN` / `OPP`）の `zones` から `min`〜`max` 枚選ぶ |
| `"all": true` | 選ばずに、当てはまるカードすべて |
| `excludeSelf` | このカードを除く（「他の」） |
| `filter` | 下の絞り込み |

`do` の動作: `ACTIVATE`（アクティブにする）、`REST`、`FREEZE`（次の1回アクティブにならない）、`KO`（退場）、`MOVE_LINE`（別のラインへ。満杯なら仕様メモ A1 の手順）、`BP`（このターン中BPを `amount` 増やす）、`GRANT`（このターン中 `static` の効果を与える）。

`filter`（絞り込み）: `type`、`name`、`color`、`bpMin`、`bpMax`、`reqMax`、`apEq`、`hasRaid`（【レイド】を持つ）、`raided`（レイド状態）、`keyword`（`STEP` など）。

# 5. 常に働く効果（statics）

| `kind` | 内容 |
|---|---|
| `BP` | BPを `amount` 増やす |
| `GEN_ENERGY` | 発生エナジーを `amount` 増やす |
| `KEYWORD` | `STEP`、`IMPACT`（`value` が数値）、`IMPACT_NULLIFY` を持つ |
| `UNBLOCKABLE_BY` | `filter` に合う相手キャラにブロックされない |
| `UNTARGETABLE` | `by: OPP_CHARACTER_EFFECTS` なら相手のキャラの効果で選ばれない（イベントやトリガーでは選ばれる。Q2513） |
| `AP_COST` | 手札にあるこのカードの消費APを `amount` 変える。`amountIfThatRaided` は、条件のカードがレイドしていた場合の値 |
