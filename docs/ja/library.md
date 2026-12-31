# Rust のライブラリとして使う

:gb: [English](../en/library.md)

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
- `Concurrent` の強化子は、それを生んだ成分の操作体で記録する。別の操作体への反応の後や、
  反応がまだ無いうちに、時間が成分を満たすことがある。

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
