---
title: カード効果データ（DSL）の書き方
---

# このメモについて

[data/cards.json](../data/cards.json) と [data/pools/](../data/pools/) の書き方をまとめる。
部品は、学習対象の8デッキ（最初の2デッキ29種と、追加6デッキ84種）と、そのカードプールのカードに必要なものだけを用意した。新しいカードを足すときに部品が足りなければ、ここに追加する。

- `data/cards.json`: デッキ（data/decks.json）に入っているカード。
- `data/pools/*.json`: デッキリストの最適化に使う、作品×色のカードプールの残りのカード。形は cards.json と同じで、`pools` にプールの名前とカード番号すべて（cards.json のカードと再録の番号も含む）を書く。読む順は cards.json、pools のファイル名の順。学習用の観測のカードの種類の番号はこの順に並ぶので、あとから足すカードは後ろに足す。
Rust側の型は [src/card.rs](../src/card.rs)。知らない項目名があると読み込みでエラーになるので、書き間違いはテストで見つかる。

# 1. カード1枚の形

| 項目 | 内容 |
|---|---|
| `no` / `name` | カード番号とカード名（cards-data.js と同じ） |
| `type` | `CHARACTER`、`EVENT`、`FIELD`（フィールド。エナジーLにレストで登場し、キャラとしては扱わない。仕様メモ A16） |
| `color` | `YELLOW` / `GREEN` など |
| `req` | 必要エナジーの数。cards-data.js の「黄-」は 0 |
| `ap` | 消費AP |
| `bp` | 印刷されたBP（「1000+」の + は付けない） |
| `gen` | 印刷された発生エナジーの数。条件付きの+分は含めない（004 は 1） |
| `raid` | 【レイド】を持つ場合だけ。`onto` は重ねる先のカード名。`alsoOnto` はほかにも重ねられる名前、`needsAll` は自分の場かレイド元にすべてそろっていないとレイドできない名前、`flipOnto` はその名前のレイド状態のキャラの一番上を裏向きでレイド元の下に置いてからレイドできる名前（グレンラガン。A17） |
| `aliases` | 別の名前としても扱う（〈羽川 翼〉としても扱う。A19） |
| `alsoEvent` | 全ての場所でイベントカードとしても扱う（パック。A20） |
| `traits` | 特徴（［大グレン団］など） |
| `useCondition` | イベントを使える条件（098） |
| `reprints` | 同じ効果の再録カードの番号。デッキではどちらの番号でも使える |
| `entersActive` | 手札から使ったとき、アクティブで場に登場する（霊王宮、4ヨーコ。効果で登場させるときは効果の指定どおり） |
| `excludes` | その名前のカードが自分の場かレイド元にあると、このカードは登場できない。このカードが場にあると、その名前のカードは登場できない（ニア。P23） |
| `abilities` | 効果の一覧（下の2） |
| `trigger` | トリガー。`kind` は種類（デッキの枚数制限とログ用）、`steps` は中身 |

# 2. 効果（ability）の形

| 項目 | 内容 |
|---|---|
| `id` | カードの中で効果を区別する名前 |
| `raidOnly` | `true` なら【レイド】の枠の中の効果。レイドしていないと無効（公式Q&A Q51） |
| `when` | いつ働くか（下の表） |
| `condition` | 働く条件（3） |
| `limit` | `oncePerTurnByName`: 同じ名前のカード全体で1ターン1回（Q770）。`oncePerTurn`: 【ターン1】（カード1枚ごとに1ターン1回） |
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
| `ACTIVATE_MAIN` | 【起動メイン】。`costs` に支払い（`REST_SELF`、`DISCARD`（`filter` で置けるカードを絞る）、`PAY_AP`、`KO_SELF`（このカードを退場させる））。`zone: "TRASH"` なら場外にある間に使える |
| `ON_LEAVE` | 場を離れた時（退場のほか、手札や山札に戻るときも） |
| `ON_BATTLE_WIN` | このキャラがアタックしてバトルに勝った時（A23） |
| `ON_ATTACK_END` | このキャラのアタック終了時（トリガーの処理のあと。A24） |
| `CONTINUOUS` | 常に働く。`zone: "HAND"` なら手札にある間だけ（消費APの軽減） |
| `EVENT_USE` | イベントを使った時 |
| `ON_BLOCK` | 【ブロック時】（ブロックするキャラを指定してレストにしたあと、バトルの前） |
| `ON_UNBLOCKED` | このキャラのアタックがブロックされなかった時（【ブロック時】と同じタイミング。P20） |
| `ON_BLOCKED` | このキャラのアタックがブロックされた時（【ブロック時】と同じタイミング。P35） |
| `ON_BLOCK_WIN` | このキャラがブロックしてバトルに勝った時（P36） |
| `ON_ALLY_BATTLE_WIN` | 自分の場の他のキャラがアタックしてバトルに勝った時。`ally` でそのキャラを絞る（1-105） |
| `ON_ALLY_ATTACK_END_LOST` | 自分のキャラがアタックしてバトルに負けたアタック終了時（P37）。自分の場のカードで発動する |
| `ON_DISCARDED_FROM_HAND` | このカードが手札から場外に置かれた時。`byColor` を付けると、自分のその色のカードの効果（コストを含む）で置かれたときだけ（016） |

# 3. 条件（condition）

| `type` | 意味 |
|---|---|
| `ALL` | `of` の条件をすべて満たす |
| `ANY` | `of` の条件のどれかを満たす |
| `NOT` | `cond` の条件を満たさない |
| `SELF_IN_ZONE` | このカードが `zone`（`FRONT` / `ENERGY`）にある |
| `SELF_ACTIVE` | このカードがアクティブ |
| `MY_TURN` | 自分のターン中 |
| `OWN_FIELD_HAS_NAME` | 自分の場に `name` のカードがある。`line` でラインを絞り、`includeUnder` ならレイド元も見る |
| `OWN_FIELD_EMPTY` | 自分の場（フロントLとエナジーL）にカードが1枚もない |
| `OWN_FRONT_ONLY_NAME` | 自分のフロントLに `name` 以外のキャラがいない |
| `EVENTS_IN_TRASH_AT_LEAST` | 自分の場外のイベントカード（パックを含む）が `count` 枚以上 |
| `USED_EVENT_THIS_TURN` | このターンに自分がイベントを使った（パックを手札から出したときも含む。問い1の案） |
| `PAID_AP_BY_EFFECT` | このターンに自分の `color` のカードの効果でAPを払った |
| `RAIDED_THIS_TURN` | このターンに自分のキャラがレイドした |
| `KO_THIS_TURN` | このターンに自分の `name` が退場した |
| `SELF_HAS_FACE_DOWN` | このカードの下に裏向きのカードがある（場を離れたあとは、離れる直前の状態） |
| `EVENT_CARD_HAS_FACE_DOWN` | 効果のきっかけになったカード（レイドしたキャラ）の下に裏向きのカードがある |
| `SELF_PLAYED_BY_EFFECT` | このキャラは自分の効果で登場した |
| `REMOVED_HAS_NAME` | 自分のリムーブエリアに `name` がある |
| `TRASH_HAS_NAME` | 自分の場外に `name` がある |
| `USED_FROM_HAND_WITHOUT_AP` | このターンに、ほかの `name` をAPを払わずに手札から使った |
| `DECK_TO_HAND_BY` | このターンに自分の `name` の効果で山札のカードを手札に加えた |
| `OWN_LIFE_AT_MOST` | 自分のライフが `count` 枚以下 |
| `OPP_FRONT_RESTED_AT_MOST` | 相手のフロントLのレストのキャラが `count` 枚以下（処理する時点で数える） |
| `LAST_USED_FROM_HAND` | このターンに手札から最後に使ったカードが `name`（`reqMin` で必要エナジーの下限）。効果で出したカードは含まない（仕様メモ A7） |
| `USED_JUST_BEFORE_THIS` | このカードの直前に手札から使ったカードが `name` |
| `HAND_AT_MOST` | 自分の手札が `count` 枚以下 |
| `HAND_FEWER_THAN_OPP` | 自分の手札が相手より `by` 枚以上少ない |
| `DISCARDED_BY_EFFECT_AT_LEAST` | このターン中に、自分の効果（コストを含む）で自分の手札を `count` 枚以上場外に置いた |
| `ENERGY_AT_LEAST` | 自分のエナジーが `count` 以上（`color` を省くと色を問わない合計） |
| `OWN_COUNT_AT_LEAST` | 自分の場（`line` で絞れる）で `filter` に合うキャラが `count` 枚以上。`excludeSelf` ならこのカードを数えない |
| `SELF_PLAYED_THIS_TURN` | このキャラはこのターンに登場した（レイドも含む） |
| `OPP_WEAKENED_AT_LEAST` | 相手のフロントLに、元々のBPより今のBPが低いキャラが `count` 枚以上ある |
| `FIRST_ATTACK_THIS_TURN` | このターンで最初の自分のキャラのアタック（P21） |
| `DECK_AT_MOST` | 自分の山札が `count` 枚以下 |
| `OWN_CHARS_ALL` | 自分の場のキャラが全て `filter` に合う（P34）。`line` を付けるとそのラインのキャラだけを見る（2-015） |
| `OTHER_LOST_BATTLE_THIS_TURN` | このターン中に、このキャラ以外の自分のキャラがアタックしてバトルに負けた（P41） |
| `SELF_RESTED_BY_OWN_EFFECT` | このターン中に、このキャラが自分の効果でアクティブからレストになった（P31） |
| `PLAYED_FROM_DECK_THIS_TURN` | このターン中に、自分が山札からキャラを登場させるかレイドさせた（P32） |
| `OPP_FIELD_HAS_COLOR` | 相手の場に `colors` のどれかの色のカードがある |
| `REMOVED_AT_LEAST` | 自分のリムーブエリアのカードが `count` 枚以上。`trait` でその特徴のカードだけ、`distinct` なら異なるカード名の種類で数える |

# 4. 処理（steps）

どの処理にも `if` を付けられる（`FETCH` も）。`{"step": "shown", "reqSumMin": 4}` は「その処理で公開したカードの必要エナジーの合計が4以上の場合」（030）。`{"step": "look", "picked": 1}` は「id が look の処理で1枚以上選んだ場合」、`{"step": "look", "pickedMax": 0}` は「選ばなかった場合」、`{"step": "selfko", "done": true}` は「その処理を実行した場合」、`{"cond": {...}}` は3の条件を満たす場合。`{"step": "mill", "restAny": {...}}` は「その処理で場外などへ置いたカードに、絞り込みに合うものがある場合」、`{"step": "look", "pickedAny": {...}}` は「その処理で選んだカードに、絞り込みに合うものがある場合」（徽章）。

| `op` | 内容 |
|---|---|
| `DRAW` | `count` 枚引く。`perStep` なら、その処理で選んだ・置いた1枚につき `count` 枚 |
| `DISCARD` | 手札を `count` 枚選んで場外へ（必ず選ぶ）。`filter` で置けるカードを絞る。`min` を付けると「1～2枚」のように枚数を選べる。`exact` なら手札が `count` 枚に足りないとき1枚も置かない（「2枚場外に置いてもよい。そうした場合」） |
| `LOOK_TOP` | 山札の上 `count` 枚を見て、`pick` の条件のカードを `min`〜`max` 枚選ぶ。行き先は `pick.to`（省略すると手札）。残りの行き先は `rest`（`BOTTOM`（省略時）、`TOP`、`TRASH`、`KEEP`）。`KEEP` は見ているまま残し、続く `count: 0` の `LOOK_TOP` で残りから選ぶ（技術開発局の「1枚を手札、1枚を場外」）。`countPlus` で見る枚数を増やす（自分の場の `name` が `per` 枚につき1枚） |
| `ACT_ON` | `target` で選んだカードに、`do` の動作を順に行う。`insteadIf` を付けると、条件を満たすとき代わりの動作を選べる（031） |
| `ACTIVATE_AP` | 自分のAPカードを `min`〜`max` 枚アクティブにする |
| `MASS_MOVE` | 006 の移動。エナジーLのキャラと【ステップ】持ちのフロントLのキャラを好きな枚数選び、同時に別のラインへ |
| `PLAY_FROM_HAND` | 手札から `filter` に合うキャラを `min`〜`max` 枚、`state`（`REST` / `ACTIVE`）で登場させる。APは払わず、「使用」にも数えない。`reqMet` は「必要エナジーを満たし」と書かれているとき、`allowRaid` はレイドさせてもよいとき |
| `MAY` | 中の `steps` を行うかどうかを選ぶ（068） |
| `GRANT_PLAYER` | このターン中、プレイヤーに効果を与える。`on: OWN_CHARACTER_RAIDS` は自分のキャラがレイドするたびに `steps` を行う（100） |
| `DECK_TOP_TO_LIFE` | 山札の上から `count` 枚をライフに置く |
| `TRIGGER_RAID` | 【レイド】トリガー。必要エナジーを満たしていればレイドしてもよいし、手札に加えてもよい（Q56、Q57） |
| `ADD_THIS_TO_HAND` | 【ゲット】トリガー。このカードを手札に加える（公開中か場外にあるとき） |
| `GROUP` | `if` を満たすときだけ、中の `steps` をまとめて行う |
| `MILL` | 山札の上から `min`〜`max` 枚を場外に置く（枚数を選ぶ） |
| `FETCH` | `from`（`HAND` / `TRASH`）から `filter` に合うカードを `min`〜`max` 枚選び、`to` へ（`FRONT_REST` はフロントLにレストで登場）。`fromStep` ならその処理で場外に置いたカードからだけ選ぶ |
| `MAY_PAY_AP` | APを `amount` 払ってもよい。払ったら中の `steps` を行う |
| `CHOOSE` | `options` から1つ（`max` が2なら2つまで）選び、選んだものを上から順に行う（A28）。同じものは2回選べない（P27）。`maxIf`（`cond` を満たせば `max` に代わる）、`maxPerOwnTrait`（自分の場のその特徴のカード1枚につき1つまで）でも数を決められる。`onceByName` を付けた選択肢は、同じ名前のカード全体で1ターン1回だけ選べる |
| `HAND_TO_DECK_TOP` | 手札を `count` 枚、山札の上に置く |
| `OPP_DISCARD` | 相手が自分の手札を `count` 枚選んで場外に置く |
| `TRASH_TO_REMOVED` | 場外のカードを `min`〜`max` 枚リムーブエリアに置く（`max` を省くと望む枚数） |
| `DECLARE_REVEAL` | 必要エナジーの数を1つ宣言して山札の上を `count` 枚（省くと1枚）公開する。同じ数のカード1枚を手札に加え、残りは `rest`（`TOP`（省略時）か `TRASH`）へ。`optional` なら加えなくてもよい（A30・P18） |
| `HAND_TO_REMOVED` | 手札から `filter` に合うカードを `min`〜`max` 枚リムーブエリアに置く（`max` を省くと望む枚数） |
| `THIS_TO_REMOVED` | 場外にあるこのカードをリムーブエリアに置く（4-056） |
| `RAID_ONTO_SELF` | 手札から `filter` に合うカード1枚までを、APも必要エナジーも払わずにこのキャラにレイドさせ、そのキャラをこのターン BP+`bp`。このターンにレイドしたキャラと同じ名前のカードは選べない（3シモン。P26） |
| `DELAYED_KO_RETREAT` | `fromStep` で選んだ相手のキャラを、次の相手のターン開始時に退場させ、このキャラをレストにしてエナジーLに移す（砕蜂。P16） |
| `REVEAL_TOP_PLAY` | 山札の上を1枚公開して手札に加える。`filter` に合い必要エナジーを満たすなら、代わりにレストで登場させるかレイドさせてもよい |
| `AT_ATTACK_START_ACTIVATE_AP` | このターンのアタックフェイズ開始時に、APカードを `count` 枚アクティブにする |
| `PLAYER_EFFECT` | このターン中、プレイヤーが `effect` を得る（下の表） |
| `TRANSFER_TOP` | このキャラの一番上のカードを、`filter` に合う自分のフロントLのキャラにレイドさせる（A25） |
| `REENTER_WITH_FACE_DOWN` | このキャラをフロントLにレストで登場させ、`fromStep` の処理で場外に置いたカードを裏向きで下に置く（3スバル） |
| `REVEAL_TOP_TO_BOTTOM` | 山札の上から `count` 枚を公開し、見た順のまま山札の下に置く（030） |
| `PLAY_THIS` | 場外にあるこのカードを、`line`（省くとラインを選ぶ）に `state` で登場させる（017） |
| `THIS_TO_DECK_TOP` | 場外にあるこのカードを山札の上に置く（102） |
| `PLAY_RAID_BASE` | このキャラが場を離れる直前のレイド元が場外にあれば、自分の場に `state` で登場させる（081） |
| `FIRE_KO_OF` | `fromStep` の処理で手札に戻したキャラの【退場時】を発動する。レイド状態でなかったキャラは【レイド】の枠の中の【退場時】を発動しない（P39） |
| `DECK_TOP_UNDER_FACE_DOWN` | 山札の上から `count` 枚を裏向きでこのキャラの下に置く（1-105） |

`PLAYER_EFFECT` の `effect.kind` は次のとおり。

| `kind` | 内容 |
|---|---|
| `NEXT_AP_DOWN` | 次に手札から使う `filter` に合うカードの消費APが `amount` 少ない（A26）。`raidOnly` なら手札からレイドするときだけ（P28）。`reqMaxPerTrashEvents` は、処理した時点の自分の場外のイベントこの枚数につき `filter` の `reqMax` を1上げる（P33） |
| `NEXT_REQ_DOWN` | 次に手札から使う `filter` に合うカードの必要エナジーが `amount` 少ない |
| `NO_AP_BY_EFFECT` | 自分のAPカードが効果でアクティブにならない |
| `PROTECT_NAME` | 相手が効果で自分の `name` を選ぶとき、相手は手札を1枚場外に置かないと選べない（A31） |
| `ATTACK_LIMIT` | このターン、合計 `count` 回までしかアタックできない |
| `DISCARD_HAND_AT_MAIN_END` | このターンのメインフェイズ終了時に、自分の手札を全て場外に置く（026。効果を出したカードの色の効果として扱う） |

`target`（選び方）は次のとおり。

| 書き方 | 意味 |
|---|---|
| `{"self": true}` | このカード自身 |
| `{"eventCard": true}` | 効果のきっかけになったカード（100 の「レイドしたそのキャラ」） |
| `{"side", "zones", "min", "max"}` | `side`（`OWN` / `OPP`）の `zones` から `min`〜`max` 枚選ぶ |
| `"all": true` | 選ばずに、当てはまるカードすべて |
| `excludeSelf` | このカードを除く（「他の」） |
| `fromStep` | 前の `ACT_ON`（`id` を付けたもの）で選んだカード |
| `bpMaxUp` | 絞り込みのBPの上限を引き上げる。`cases` は条件を満たす中で一番大きい値、`perOwnName` は自分の場の `name` 1枚につき `amount`、`perStep` は前の処理 `step` で選んだ・置いた1枚につき `amount` |
| `filter` | 下の絞り込み |

`do` の動作: `ACTIVATE`（アクティブにする）、`REST`、`FREEZE`（次の1回アクティブにならない）、`KO`（退場）、`MOVE_LINE`（別のラインへ。満杯なら仕様メモ A1 の手順）、`BP`（このターン中BPを `amount` 増やす。`perStep` ならその処理で選んだ枚数を掛ける）、`GRANT`（このターン中 `static` の効果を与える）、`TO_DECK_TOP`（山札の上へ）、`FIRE_ON_PLAY`（そのキャラの【登場時】を発動する）、`TOP_TO_TRASH`（レイド状態のキャラの一番上だけを場外へ。A25）、`LOCK_MOVE`（効果を使った側の次のターン開始時まで移動できない）、`TO_HAND`（手札に戻す）、`SWAP_WITH_SOURCE`（効果を持つこのカードと位置を入れ替える。085）、`BP_UNTIL_NEXT_TURN`（効果を使った側の次のターン開始時まで BP を `amount` 増やす。087）、`TO_REMOVED`（リムーブエリアに置く）、`GRANT_UNTIL_NEXT_TURN`（効果を使った側の次のターン開始時まで `static` の効果を与える。P22）、`UNDER_TO_TRASH`（このキャラのレイド元のカードを1枚場外に置く）、`SILENCE_UNTIL_NEXT_TURN`（効果を使った側の次のターン開始時まで、元々の効果を全て失い、アタックもブロックもできない。P13）、`FACE_DOWN_TO_TRASH`（このキャラの下の裏向きのカードを1枚場外に置く。1-105）。`MOVE_LINE` だけの `ACT_ON` で2枚以上選んだときは、同時に移動する（Q2530）。

`filter`（絞り込み）: `type`、`types`（どれかの種類）、`name`、`names`（どれかの名前）、`trait`（特徴）、`color`、`bpMin`、`bpMax`、`reqMin`、`reqMax`、`apEq`、`hasRaid`（【レイド】を持つ）、`raided`（レイド状態）、`keyword`（`STEP` など）、`notAttacked`（このターンまだアタックしていない）、`rested`（`false` ならアクティブのもの）、`genEq`（元々の発生エナジーがこの数）、`noTrait`（`true` なら特徴を持たないもの）、`nameOrBase`（その名前か、レイド元にその名前があるキャラ）、`noTrigger`（このトリガーの種類を持たないもの。`["SPECIAL", "FINAL"]` など）、`any`（どれかの絞り込みに合う。〔〈A〉か〈B〉か［特徴：C］〕）、`reqMaxPerRemovedTrait`（`reqMax` を、リムーブエリアにあるこの特徴の異なるカード名1種類につき1上げる）、`notName`（この名前ではないもの。〈忍野 忍〉以外）。名前の比べ方では `aliases` も見る。`type: "EVENT"` は `alsoEvent` のカードにも合う。フィールドは `type` か `types` で `FIELD` を指定したときだけ選ばれる。

# 5. 常に働く効果（statics）

| `kind` | 内容 |
|---|---|
| `BP` | BPを `amount` 増やす |
| `GEN_ENERGY` | 発生エナジーを `amount` 増やす |
| `KEYWORD` | `STEP`、`IMPACT`（`value` が数値）、`IMPACT_NULLIFY`、`DAMAGE`（`value` が数値。A21）、`SNIPE`（【狙い撃ち】。A22）、`ATTACK_FROM_ENERGY`（エナジーLからアタックできる）、`DOUBLE_ATTACK`（【2回アタック】）、`DOUBLE_BLOCK`（【2回ブロック】）を持つ |
| `UNBLOCKABLE_BY` | `filter` に合う相手キャラにブロックされない |
| `UNTARGETABLE` | `by: OPP_CHARACTER_EFFECTS` なら相手のキャラの効果で選ばれない（イベントやトリガーでは選ばれる。Q2513） |
| `AP_COST` | 手札にあるこのカードの消費APを `amount` 変える。`amountIfThatRaided` は、条件のカードがレイドしていた場合の値。`raidOnly` なら手札からレイドするときだけ |
| `REQ_DOWN` | 手札にあるこのカードの必要エナジーを `amount` 減らす。`perFrontName` を付けると、自分のフロントLのその名前のキャラ1枚につき `amount` 減らす（P43） |
| `BP_PER_RAID` | このターンに自分のキャラがレイドした回数×`amount`、BPが上がる |
| `LEAVE_REPLACE_FACE_DOWN` | BP500以上のこのキャラが場を離れる場合、代わりに下の裏向きのカードを1枚場外に置いてもよい（A17） |
| `KO_AT_MAIN_END` | 「メインフェイズ終了時、このキャラを退場させる。」（028・076） |
| `GEN_IN_FRONT` | このキャラはフロントLでもエナジーを発生させる（080・081） |
| `ON_BATTLE_WIN_DRAW` | 「このキャラがアタックしてバトルに勝利した時、カードを `count` 枚引く。」（4ヨーコで与える） |
| `CANNOT_ATTACK` | このキャラはアタックできない（3シモンは条件付きで使う） |
| `RAID_HOST` | `names` の【レイド】を持つカードが、このキャラにもレイドできる（ロシウ。P24） |
| `KO_SUBSTITUTE` | 自分の場の `filter` に合うキャラが相手の効果で退場する場合、代わりにこのキャラを退場させてもよい（4レイドラム。P29） |
| `LEAVE_TO_HAND_BY_OPP` | 手札に戻す効果以外の相手の効果で場を離れる場合、代わりに手札に戻す（1ベアトリスで与える。P30） |
| `SNIPE_BP_BELOW` | 【狙い撃ち】で、BPが `amount` 以上のキャラを指定できない（5レイドレム） |
| `ON_ATTACK_DRAW` | 「【アタック時】カードを `count` 枚まで引く。」（030 で与える。いつも引く） |
| `MUST_BE_BLOCKED` | 相手はこのキャラのアタックを、できるならブロックしなければならない（P38） |
| `BP_PER_FACE_DOWN` | このキャラの下の裏向きのカード1枚につき、BPが `amount` 変わる（P40） |

`scope` を付けた常に働く効果は、「選ばれない」（010）のほか、自分の場の `zones` にある `filter` に合うカード（このカードも含む。`excludeSelf` で除ける）に `statics` が働く（081）。この場合の `filter` には BP を使えない。
