# experiment-core-rs

:gb: [English README](README.md)

強化のセッション 1 回を Rust で進める。セッションの状態、終了条件、仮想被験体、
起きたこと全部の OKL v1 の記録を持つ。

スケジュールは spec で渡し、
[contingency-rs](https://github.com/OperantKit/contingency-rs) の上で動く。記録は
[session-recorder-rs](https://github.com/OperantKit/session-recorder-rs) が書く。
spec・被験体・seed・実行環境が同じなら、記録は Python の
[operantkit-cli](https://github.com/OperantKit/operantkit-cli) の `operant run` が書く物と
同じになる。

## 使い方

crate の名前は `experiment-core`:

```toml
[dependencies]
experiment-core = { git = "https://github.com/OperantKit/experiment-core-rs" }
serde_json = { version = "1", features = ["preserve_order"] }
```

平均で毎秒 5 回反応する被験体で、FR 3 を 5 強化まで進める:

```rust,no_run
use experiment_core::{run_session, ExitCondition, RunOptions, SubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run_session(
        &json!({"type": "FR", "params": {"n": 3}}),
        ExitCondition::ReinforcementCount(5),
        &SubjectConfig { rate_hz: 5.0, seed: 1 },
        &RunOptions::default(),
        BufWriter::new(File::create("fr3.txt")?),
    )?;
    Ok(())
}
```

仮想被験体以外から反応を入れるときは、`SessionRunner` を自分で進める。`start` のあと、
`handle_response`（または `handle_response_on`）・`handle_tick`・`end_reinforcement` を呼ぶ。
出来事は全部、任意の `session_recorder::EventSink` に渡される。

## セッションの進み方

- 終了条件は、スケジュールを進める前に見る。
- 時間の上限があるとき、上限以降の反応は記録せず、その時刻でセッションを終える。
  提示中の強化子は途中で切らない。
- 強化子の提示中の反応は記録するが、スケジュールには渡さない。
- 強化子の提示が終わると、その時刻で終了条件とスケジュールを評価する。そこで次の強化子が
  始まることがある。
- `Concurrent` の spec は成分ごとに操作体を 1 つ持ち、成分を書いた順に 0 から番号を付ける。
  ほかの spec の操作体は 1 つ。

仮想被験体は強化子の提示中に反応せず、`run_virtual` は時間の刻みを送らない。そのため、時間だけで
決まる強化子（FT・VT）は、次の反応の時点か、前の強化子の提示が終わる時点で始まる。
`operant run` の仮想被験体の動きと同じ。

## Python のパッケージと同じ点

テストで確かめていること: 8 つのセッション（FR、seed つきの VI、切り替え遅延つきの並立 VI VI、
FT 2 つ、FI、seed つきの VR、EXT）で、記録が `operant run` の書いた物とバイト単位で一致する。
`scripts/regen_okl_fixtures.sh` は、インストール済みの Python のコマンドでそのファイルを書き直し、
変わったら失敗する。

反応間時間の対数と potency の指数は実行環境の数学ライブラリを使うので、末尾の桁は CPU で変わりうる。
Python の記録は macOS の arm64 で書いた物。x86_64 向けに build しても 8 つの記録は一致するが、
ほかのセッションでは、1 未満の potency の末尾の桁が違うことがある。

## 違う点

| 場面 | Python | この crate |
|---|---|---|
| スケジュール | オブジェクト、`operant run` では DSL の文字列 | spec |
| 被験体 | 複数のモデル | ポアソンの反応源だけ |
| 0 以下の反応率 | `VirtualSubject` は受け付ける | 誤りになる |
| seed | 任意の整数 | 符号なし 64 ビット |
| 強化子の提示中の時間の刻み | メモリにある開始の出来事の時刻を書き換えることがある（記録済みの行は変わらない） | 何も起きない |
| 強化率・行動モメンタム・観測の写し | `Session` にある | 含まない |

フェーズ・刺激・実際の装置は含まない。

## テスト

```bash
cargo test
```

## ライセンス

MIT。[LICENSE](LICENSE) を参照。
