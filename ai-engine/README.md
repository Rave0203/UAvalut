# ai-engine（AI学習用ルールエンジン）

ユニオンアリーナのAIに自己対戦させて学習させるための、画面を持たないルールエンジンです。
シミュレーター本体（index.html）とは別のフォルダで作っていて、本体には影響しません。

## 今の段階

ルール処理の本体ができ、8つのデッキで最後まで対戦できるようになりました。

- 学習の対象はウマ娘の黄デッキ（オグリキャップ／タマモクロス）と緑デッキ（ウオッカ／ダイワスカーレット）に、BLEACH 紫（恋次・ルキア）、グレンラガン 赤、リゼロ 黄（エミリア）、リゼロ 紫（ベアトリス・スバル）、物語 紫（羽川）、物語 黄（撫子）を足した8つです（[data/decks.json](data/decks.json)）。
- 8つのデッキに入っている113種のカードの効果を、エンジンが読める形（DSL）で書きました（[data/cards.json](data/cards.json)）。追加6デッキの84種は、読み方がまだ案の段階です（[docs/effects-spec-6decks.md](docs/effects-spec-6decks.md)）。
- エンジンは準備、ターンの流れ、エナジー、移動、レイド、バトル、トリガー、効果の途中で選ぶ場面を処理します（`src/engine/`）。
- 効果を正しく処理できているかを確かめるテストケース18件が、すべて通ります（[tests/cases](tests/cases)）。
- ランダムに手を選ぶ同士で1万戦しても止まらずに終わり、1万戦に約1秒かかります。

## フォルダの中身

| 場所 | 内容 |
|---|---|
| [docs/effects-spec.md](docs/effects-spec.md) | ウマ娘2デッキ29種の効果と共通ルールの読み方。合意済みで、エンジンはこれを正解として作る |
| [docs/effects-spec-6decks.md](docs/effects-spec-6decks.md) | 追加6デッキ84種の効果と、追加の共通ルール（A16〜A31）の読み方。案の段階 |
| [docs/effects-spec-pools.md](docs/effects-spec-pools.md) | デッキリストの最適化に使う、カードプール（作品×色）のデッキ外のカードの読み方と、追加の共通ルール（P1〜）。案の段階 |
| [data/pools/](data/pools/) | カードプールのデッキ外のカード（作品ごとのファイル。ウマ娘 黄・緑、BLEACH 紫、グレンラガン 赤、リゼロ 黄・紫、物語 紫・黄。8デッキのプールがすべてそろった） |
| [docs/rules.md](docs/rules.md) | ターンの流れ、バトル、トリガーなどの基本ルール。公式Q&Aの番号つき |
| [docs/dsl.md](docs/dsl.md) | cards.json の書き方 |
| [docs/testcases.md](docs/testcases.md) | テストケースの書き方 |
| [docs/actions-and-log.md](docs/actions-and-log.md) | AIが選ぶ行動の表し方と、対戦ログに残す項目 |
| [docs/imitation.md](docs/imitation.md) | 模倣学習（学習の手順3）の進め方。教材の作り方、モデル、パソコンでの準備 |
| [docs/value-model.md](docs/value-model.md) | 勝率モデルの教材の作り方、盤面を数字にした特徴量、学習のしかたの説明 |
| [docs/roadmap.md](docs/roadmap.md) | 今後の実装計画。学習の手順の進み具合、NPC の今の状態、これからの順番 |
| `src/engine/` | ルール処理の本体。`legal_actions()` で選べる行動をもらい、`step()` で1手進める |
| `src/card.rs`、`src/testcase.rs` | cards.json とテストケースを読み込む型 |
| `src/log.rs` | 対戦ログと、ログからの再生 |
| `src/prompt.rs` | いま聞いている問いかけの元になった効果と、処理を待っている効果の読み取り口（サイトの画面に出すため） |
| `src/version.rs`、`build.rs` | エンジンのコードとカードデータの版（試合の記録に残すため） |
| `src/agent.rs` | 手を選ぶ部品。ランダムと、ルールで動くNPC（考え方は [docs/npc.md](docs/npc.md)） |
| `src/features.rs`、`src/bin/valuegen.rs` | 勝率モデルに渡す盤面の数字の並びと、その教材を作るプログラム |
| `src/gbdt.rs`、`python/value/train.py`、`data/value/` | 勝率モデルを計算する部品、学習するプログラム、学習したモデル |
| `src/bin/selfplay.rs` | ランダムに手を選ぶ自己対戦。対戦ログも書き出せる（下記） |
| `src/bin/logstats.rs` | 対戦ログの集計（下記） |
| `tests/data_check.rs` | データの点検（下記） |
| `tests/cases_run.rs` | テストケースをエンジンで動かす |
| `tests/random_games.rs` | ランダムな試合を、ウマ娘の2デッキで300戦、8デッキのすべての組み合わせで各40戦動かし、盤面がおかしくならないかを確かめる |
| `tests/npc.rs` | NPCがランダムに8割以上勝つか、NPC同士でも最後まで終わるかを確かめる |
| `tests/replay.rs` | ログを残した40戦を、ログだけから再生して同じ結果になるかを確かめる |
| `tests/six_decks.rs` | 追加6デッキの共通ルールとカードの効果を、盤面を作って確かめる（33件） |
| `tests/pools.rs` | カードプールのカードの効果を盤面を作って確かめ、プールからランダムに組んだデッキで試合を動かす |

## テストの動かし方

Rust を入れたうえで、このフォルダで次のコマンドを実行します。

```
cargo test
```

テストは次の5つです。

1. テストケース（tests/cases）の盤面から操作を順に行い、結果が合うかを確かめる
2. ランダムに手を選ぶ試合を、ウマ娘の2デッキで300戦、8デッキのすべての組み合わせで各40戦動かし、止まらずに終わるか、カードがなくなったり増えたりしていないかを確かめる
3. ログを残した試合を、ログの種と行動の列だけから再生し、勝者や手札が同じになるかを確かめる
4. NPCがランダムに勝ち越すか、NPC同士でも最後まで終わるかを確かめる
5. データを点検する

データの点検では次のことを確かめます。

- cards.json に書き間違い（知らない項目名など）がないか
- 必要エナジー、消費AP、BP、発生エナジー、トリガーの種類が、本体の cards-data.js と食い違っていないか
- どのデッキも50枚で、同じカードが4枚以下、特別なトリガーが種類ごとに4枚以下か
- テストケースが読めて、出てくるカードと名前がすべて分かるか

GitHub では、ai-engine か cards-data.js を変えると、Actions の「AIエンジンのテスト」が同じテストを動かします。

## data フォルダの JSON は、エンジンに埋め込む

cards.json、decks.json、mulligan.json の3つは、組み立てるときにエンジンの中に埋め込みます（`src/lib.rs` の `data`）。組み立てたあとはファイルを読まないので、フォルダを動かしても、ブラウザ用（WebAssembly）に組み立てても動きます。

そのかわり、JSON を直したら組み立て直すまで反映されません。`cargo` のコマンドは自動で組み立て直しますが、Python から呼ぶ部品は `maturin develop --release`（または `maturin build`）でもう一度組み立てます。

## ランダム対戦で速さを測る

```
cargo run --release --bin selfplay -- 10000
```

試合数、かかった時間、勝ち数、終わり方（ライフ0、山札切れ、ターン上限）、1試合あたりのターン数と手数を表示します。
`--check` を付けると、1手ごとに盤面が壊れていないかを確かめます（遅くなります）。
`--coverage` を付けると、効果ごとに処理された回数を表示します。

## 対戦ログを残して集計する

```
cargo run --release --bin selfplay -- 10000 --log games.jsonl
cargo run --release --bin logstats -- games.jsonl
```

1行目で、1試合1行のJSONの対戦ログを書き出します（項目は [docs/actions-and-log.md](docs/actions-and-log.md) の 4）。
2行目で、ログから先攻の勝率、マリガンしたときの勝率、エクストラドローの使用率、カードごとに使った試合の勝率を集計します。
今はランダムに手を選んだ試合なので、集計は強さの目安ではなく、ログが使えるかの確認用です。

## NPCと対戦させる

```
cargo run --release --bin selfplay -- 2000 --agents npc,random
```

`--agents` で、デッキ1とデッキ2の手の選び方を `random` か `npc` から決めます。
NPCは決まった考え方で手を選びます（[docs/npc.md](docs/npc.md)）。ランダムには9割以上勝ちます。

## まだ作っていないもの

- 山札の下に置く順番を選ぶこと（今は見た順のまま置く）
- BPが0以下になったキャラの退場（Q94）。今の2デッキにはBPを下げる効果がないため

## 次の手順

1. 学習の仕組みにつなぐ
