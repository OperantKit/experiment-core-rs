# コマンド `operant-rs`

:gb: [English](../en/command.md)

```bash
cargo install --git https://github.com/OperantKit/experiment-core-rs --features cli
operant-rs run --schedule "FR 3" --exit-reinforcers 5 --virtual-rate-hz 5.0 --seed 1 \
    --output fr3.txt
```

`run` は、`operant run` が仮想被験体について持つ引数を受け取り、同じ記録を書く: `--schedule`・
`--output`・`--name`・`--exit-reinforcers` か `--exit-time`・`--virtual-rate-hz`・`--seed`・
`--reinforcer-duration`・`--max-steps`・`--max-duration`・`--poll-interval`（効果なし）。
`--schedule-file` は、スケジュールをファイルから読む（改行は LF か CRLF）。既定値は `operant-rs run --help` に出る。

スケジュールは contingency-dsl のプログラム 1 つで、`let` と宣言を含められる（宣言だけだと誤りになる）。VI・VR・VT の値は、
`@algorithm(seed=...)` で seed を決めない限り乱数になる。`--seed` は被験体だけの seed。

終了コード: 0 はセッションが終わったとき（`--max-duration` で終わったときも）。1 は、歩数の上限までに
終わらなかったか、記録を書けなかったとき（空でないファイルには書かない）。2 は、引数かスケジュールが
誤っているときで、記録は書かない。
