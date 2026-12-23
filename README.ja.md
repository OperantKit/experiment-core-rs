# experiment-core-rs

:gb: [English README](README.md)

強化のセッションを Rust で進める。セッションの状態、終了条件、仮想被験体、フェーズとその間の
刺激、起きたこと全部の OKL v1 の記録を持つ。コマンド `operant-rs` は、
[contingency-dsl](https://github.com/OperantKit/contingency-dsl) の文字列からセッションを、Python なしで進める。

スケジュールは spec で渡し、
[contingency-rs](https://github.com/OperantKit/contingency-rs) の上で動く。記録は
[session-recorder-rs](https://github.com/OperantKit/session-recorder-rs) が書く。
spec・被験体・seed・実行環境が同じなら、セッション 1 回の記録は Python の
[operantkit-cli](https://github.com/OperantKit/operantkit-cli) の `operant run` が書く物と
同じになる。

## Python を入れずにセッションを走らせる

[最新の Release](https://github.com/OperantKit/experiment-core-rs/releases/latest) に、
コマンド `operant-rs` と npm パッケージ `operantkit-experiment` がある。Python も Rust も要らない。

| 環境 | ファイル |
|---|---|
| Linux x86_64, glibc 2.35 以上 | `operant-rs-x86_64-unknown-linux-gnu.tar.gz` |
| macOS (Apple silicon) | `operant-rs-aarch64-apple-darwin.tar.gz` |
| macOS (Intel) | `operant-rs-x86_64-apple-darwin.tar.gz` |
| Windows x86_64 | `operant-rs-x86_64-pc-windows-msvc.zip` |

macOS と Linux では、`NAME` を自分のファイルの名前にする。固定時隔 (FI) 30 秒のスケジュールを、
仮想被験体で強化 5 回まで走らせる:

```bash
NAME=operant-rs-aarch64-apple-darwin
curl -LO https://github.com/OperantKit/experiment-core-rs/releases/latest/download/$NAME.tar.gz
tar xzf $NAME.tar.gz
cd $NAME
./operant-rs run --schedule "FI30s" --output fi30.txt --exit-reinforcers 5
tail -n 1 fi30.txt
# 154.56400194973696	state_change	RUNNING	FINISHED
```

Windows では PowerShell で:

```powershell
curl.exe -LO https://github.com/OperantKit/experiment-core-rs/releases/latest/download/operant-rs-x86_64-pc-windows-msvc.zip
tar -xf operant-rs-x86_64-pc-windows-msvc.zip
cd operant-rs-x86_64-pc-windows-msvc
.\operant-rs.exe run --schedule "FI30s" --output fi30.txt --exit-reinforcers 5
Get-Content fi30.txt -Tail 1
```

記録は Python のパッケージの `operant run` が書く物と同じ。Linux と Windows では末尾の桁が違うことがある。
コマンドに署名は無く、ブラウザで落としたファイルは macOS と Windows が止めることがある。

Node.js では:

```bash
npm init -y
npm install https://github.com/OperantKit/experiment-core-rs/releases/latest/download/operantkit-experiment-nodejs.tgz
```

```js
// fi30.mjs
import { writeFileSync } from "node:fs";
import { runVirtual } from "operantkit-experiment";

writeFileSync("fi30.txt", runVirtual("FI30s", { exitReinforcers: 5 }));
```

`node fi30.mjs` が同じ記録を書く。ブラウザでは、`operantkit-experiment-web.tgz` を解凍し
 (`tar xzf` で `package` というディレクトリができる)、次のページを並べて置き、HTTP で開く。
ブラウザは `file:` のページからモジュールを読まない:

```html
<!doctype html>
<meta charset="utf-8">
<pre></pre>
<script type="module">
  import init, { runVirtual } from "./package/operantkit_experiment.js";
  await init();
  document.querySelector("pre").textContent = runVirtual("FI30s", { exitReinforcers: 5 });
</script>
```

指定は「[コマンド `operant-rs`](#コマンド-operant-rs)」と「[JavaScript から使う](#javascript-から使う)」にある。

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

複数のフェーズを 1 つの記録に書く。フェーズの間ついている刺激も渡す:

```rust,no_run
use experiment_core::{run_phases, ExitCondition, Phase, RunOptions, SubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let phases = [
        Phase {
            label: "acquisition".into(),
            context: Some("A".into()),
            stimuli: vec!["houselight".into()],
            spec: json!({"type": "VI", "params": {"mean_interval": 10.0, "seed": 7}}),
            exit: ExitCondition::ReinforcementCount(5),
        },
        Phase {
            label: "extinction".into(),
            context: Some("B".into()),
            stimuli: vec![],
            spec: json!({"type": "EXT", "params": {}}),
            exit: ExitCondition::TimeLimit(60.0),
        },
    ];
    run_phases(
        &phases,
        &SubjectConfig { rate_hz: 1.0, seed: 2 },
        &RunOptions::default(),
        BufWriter::new(File::create("phases.txt")?),
    )?;
    Ok(())
}
```

仮想被験体以外から反応を入れるときは、`SessionRunner` を自分で進める。`start` のあと、
`handle_response`（または `handle_response_on`）・`handle_tick`・`end_reinforcement` を呼ぶ。
出来事は全部、任意の `session_recorder::EventSink` に渡される。

## コマンド `operant-rs`

```bash
cargo install --git https://github.com/OperantKit/experiment-core-rs --features cli
operant-rs run --schedule "FR3" --exit-reinforcers 5 --virtual-rate-hz 5.0 --seed 1 \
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

## JavaScript から使う

npm パッケージ `operantkit-experiment` は、この crate を WebAssembly にした物。Release にあり、npm には置いていない。
自分で build するときは [wasm-pack](https://drager.github.io/wasm-pack/) と Node を使う:

```bash
scripts/build_npm.sh web        # bundler・nodejs も可。pkg/ に書く
```

`runVirtual` は仮想被験体でセッションを走らせ、`operant-rs run` が書く記録を返す:

```js
import init, { runVirtual, Session } from "./pkg/operantkit_experiment.js";
await init(); // target が web のときだけ

const log = runVirtual("FR3", { exitReinforcers: 5, rateHz: 5, seed: 1 });
```

ほかの指定は `exitTime`・`name`・`reinforcerDuration`・`maxSteps`・`maxDuration`。
`Session` は、自分の反応と時計（秒）で進める:

```js
const session = new Session("FR 2", { exitReinforcers: 10, clock: "performance.now" });
session.start(0);
session.respond(0.8);            // 並立スケジュールでは respond(時刻, 操作体の番号)
session.respond(1.4);
session.state;                   // "REINFORCING"
session.endReinforcement(2.4);
session.tick(3);                 // 時間だけで決まる強化子と exitTime のため
session.log;                     // ここまでの OKL v1 の記録
```

`start` は開始をスケジュールに時間の刻みとして渡すので、間隔はそこから数える。`runVirtual` は
時間の刻みを送らない。誤ったスケジュール・指定・時刻は誤りになり、セッションが動いていないときの反応も
誤りになる。指定は名前まで検査する。エンジンのクラス（`Schedule`・`ResponseEvent`・`Outcome`・`Reinforcer`）も、
上の 2 つと一緒に export される。

[`wasm/examples/index.html`](wasm/examples/index.html) は、スケジュールを走らせ、操作体ごとにボタンを
出すページ。`scripts/build_npm.sh web` のあと、このディレクトリを HTTP で配って開く。

## セッションの進み方

- セッションは、時計がどの値のときに始めてもよい。記録には渡した時刻がそのまま残り、スケジュールには
  `start` からの秒数を渡す。FI・VI・RI の最初の間隔は、セッション（フェーズ）の始めから数える。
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

## フェーズの進み方

- フェーズごとに新しいセッションになる。スケジュールは最初から始まり、反応と強化の番号は 1 から、
  時間の上限はフェーズの始めから数える。
- 仮想被験体と時計は次のフェーズに続く。そのため、操作体は全部のフェーズで同じにする。
  `Concurrent` をどのフェーズにも使わないか、全部のフェーズに同じ成分の数で使う。
- 1 フェーズの記録は、文脈の名前つきの `phase_enter`、刺激ごとの `stimulus_on`、セッション、
  同じ順の刺激ごとの `stimulus_off`、`phase_exit`。
- 刺激はフェーズの間ずっとついている。反応や強化に連動する刺激と `component_change` の記録は
  含まない。

## Python のパッケージと同じ点

テストで確かめていること: 10 のセッション（FR、seed つきの VI 2 つ、切り替え遅延つきの並立 VI VI と並立 VI FR、
FT 2 つ、FI、seed つきの VR、EXT）で、記録が `operant run` の書いた物とバイト単位で一致する。
`operant-rs` は 10 個全部、ライブラリは 8 個を書く。
`scripts/regen_okl_fixtures.sh` は、インストール済みの Python のコマンドでそのファイルを書き直し、
変わったら失敗する。

フェーズを進める Python のコマンドは無いので、`scripts/phases_reference.py` が Python のパッケージの
公開の部品を並べる。その 2 つの記録（VI のあと EXT 2 つ、並立のフェーズ 3 つ）も同じように比べている。

仮想被験体は時間の刻みを送らないので、`scripts/ticks_reference.py` が 3 つのセッション（FR、FT、並立 FR FR）を
手で進め、強化子の提示中に刻みを入れる。Python でもこの crate でも、開始の出来事の時刻と potency は、
記録でもメモリにある出来事でも変わらない。

反応間時間の対数と potency の指数は実行環境の数学ライブラリを使うので、末尾の桁は CPU で変わりうる。
Python の記録は macOS の arm64 で書いた物。x86_64 向けに build しても 15 の記録は全部一致するが、
ほかのセッションでは、1 未満の potency の末尾の桁が違うことがある。
WebAssembly では、最も近い倍精度に丸める自前の対数を使う。`operant run` の 10 の記録は全部一致する。
ランダムな 600 のセッションを macOS の `operant-rs` と比べると、597 が一致し、3 は数の一部の末尾の桁だけが違った。

## 違う点

| 場面 | Python | この crate |
|---|---|---|
| スケジュール | オブジェクト、`operant run` では DSL の文字列 | spec、`operant-rs run` では DSL の文字列 |
| 被験体 | 複数のモデル | ポアソンの反応源だけ |
| 0 以下の反応率 | `VirtualSubject` は受け付ける | 誤りになる |
| seed | 任意の整数 | 符号なし 64 ビット |
| serial のバックエンド・`--decision` | `operant run` にある | 含まない |
| `let` | `operant run` では誤りになる | 受け付ける |
| contingency-dsl-rs が拒むプログラムの一部（`FRCO=0`、`count` の無い `Interpolate` など） | `operant run` は受け付ける | 誤りになる |
| contingency-dsl-py が拒むプログラムの一部（引用符の無い `@species(x)` など） | 誤りになる | 受け付ける |
| 2^53 を超える `@algorithm` の seed | 浮動小数に丸める | 符号つき 64 ビットまで正確 |
| 有限でない、または負だと意味を持たない引数の値（どちらもそのまま受け取る `--max-duration` を除く） | 受け付ける物と、セッションの途中で失敗する物がある | 誤りになる |
| 引数の省略形、同じ引数の繰り返し | 受け付ける | 誤りになる |
| 反応の時点で失敗したセッション | その反応は記録に無い | その反応が最後の行になる |
| 強化率・行動モメンタム・観測の写し | `Session` にある | 含まない |

文脈の類似度・renewal の指標・実際の装置は含まない。

## テスト

```bash
cargo test
cargo test --features cli   # コマンド operant-rs のテストも含む
scripts/test_wasm.sh        # Node の npm パッケージを operant-rs と比べる

# Chromium で見本のページを確かめる
scripts/build_npm.sh web && cd wasm && npm ci && npx playwright install chromium && npm run test:page
```

## ライセンス

MIT。[LICENSE](LICENSE) を参照。
