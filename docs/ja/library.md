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

80 % の試行で正答する被験体で、見本合わせを 10 試行走らせる:

```rust,no_run
use experiment_core::{run_trials, ExitCondition, RunOptions, TrialSubjectConfig};
use serde_json::json;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run_trials(
        &json!({"type": "MatchingToSample", "params": {
            "n_comparisons": 3, "sample_duration": 2.0, "retention_interval": 1.0,
            "choice_timeout": 5.0, "iti": 5.0, "seed": 1,
        }}),
        ExitCondition::TrialCount(10),
        &TrialSubjectConfig { accuracy: 0.8, rate_hz: 1.0, seed: 1 },
        &RunOptions::default(),
        BufWriter::new(File::create("matching.txt")?),
    )?;
    Ok(())
}
```

仮想被験体以外から反応を入れるときは、`SessionRunner` を自分で進める。`start` のあと、
`handle_response`（または `handle_response_on`）・`handle_tick`・`end_reinforcement` を呼ぶ。
出来事は全部、任意の `session_recorder::EventSink` に渡される。

`SessionRunner` は、馴化の時間などの、スケジュールの無い反応も、セッションの前か後に記録できる。
そのフェーズは、セッションを走らせる人か、自分のコードが終える:

```rust
use experiment_core::{ExitCondition, SessionError, SessionRunner};
use serde_json::json;
use session_recorder::{MemorySink, PhaseContext, SessionMeta};

fn main() -> Result<(), SessionError> {
    let mut log = MemorySink::new(Vec::new());
    log.write_header(&SessionMeta::new("day 1", "ManualClock", 0.0))?;
    let fr2 = json!({"type": "FR", "params": {"n": 2}});
    let exit = Some(ExitCondition::ReinforcementCount(1));
    let mut runner = SessionRunner::new(&fr2, exit, log)?;

    runner.begin_phase("habituation", 0.0, &PhaseContext::default())?;
    runner.handle_response(12.5, None)?; // 記録するが、FR 2 の数には入らない
    runner.end_phase(60.0, "experimenter")?;

    runner.start_as_phase("training", 60.0, &PhaseContext::default())?;
    runner.handle_response(61.0, None)?;
    runner.handle_response(62.0, None)?;
    runner.end_reinforcement(65.0)?;

    let habituation = &runner.phases()[0];
    assert_eq!((habituation.responses, runner.total_responses()), (1, 2));
    let log = runner.into_sink().into_string();
    assert!(log.contains("60.0\tphase_exit\thabituation\texperimenter\n"));
    assert!(log.ends_with("65.0\tphase_exit\ttraining\treinforcers\n"));
    Ok(())
}
```

`session-recorder` は [session-recorder-rs](https://github.com/OperantKit/session-recorder-rs) で、
この crate の `Cargo.toml` が指す commit を使う。自作の sink は、`PhaseSink` を実装すればフェーズも受け取る。

## セッションの進み方

- セッションは、時計がどの値のときに始めてもよい。記録には渡した時刻がそのまま残り、スケジュールには
  `start` からの秒数を渡す。FI・VI・RI の最初の間隔は、セッション（フェーズ）の始めから数える。
- 終了条件は、スケジュールを進める前に見る。
- 時間の上限があるとき、上限以降の反応は記録せず、その時刻でセッションを終える。
  提示中の強化子は途中で切らない。
- 強化子の提示中の反応は記録するが、スケジュールには渡さない。
- 強化子の提示が終わると、その時刻で終了条件とスケジュールを評価する。そこで次の強化子が
  始まることがある。
- `SessionRunner` では、`start` の前の反応と時間の刻みは誤りになり、2 回目の `start` も誤りになる。
  セッションが終わった後の反応は、記録も計数もしない。スケジュールの無いフェーズの中は別。
- `Concurrent` の spec は成分ごとに操作体を 1 つ持ち、成分を書いた順に 0 から番号を付ける。
  ほかの spec の操作体は 1 つ。
- `Concurrent` の強化子は、それを生んだ成分の操作体で記録する。別の操作体への反応の後や、
  反応がまだ無いうちに、時間が成分を満たすことがある。

仮想被験体は強化子の提示中に反応せず、`run_virtual` は時間の刻みを送らない。そのため、時間だけで
決まる強化子（FT・VT）は、次の反応の時点か、前の強化子の提示が終わる時点で始まる。
`operantkit-py run` の仮想被験体の動きと同じ。

## 試行のセッション

`run_trials` は `MatchingToSample` か `GoNoGo` の spec を受け取る。`run_program` は、DSL の `MTS` と `GoNoGo` を
同じように走らせる。

- 記録には `trial_start`（試行の番号と、何が正答か。`choice_1` などの比較刺激、`go`、`nogo`）と、`trial_end`
  （正答したか、結果の名前、選んだ比較刺激）が入る。この 2 つの種類はヘッダで宣言する。比較刺激への反応の
  操作体は、比較刺激の位置の番号になる。
- `stimulus_on`・`stimulus_off` の刺激の名前は `sample`・`comparisons`・`go`・`nogo`。見本だけを出す時間が無ければ、
  見本は比較刺激と同時に出る。
- 仮想被験体は、ほかの試行とは独立に、確率 `accuracy` で正答する。見本合わせで誤るときは、残りの比較刺激から
  等しい確率で選ぶ。反応潜時は指数分布で、選択の終わりまでに収まるように切ってある。選択の時間切れで
  試行が失われることはない。
- `ExitCondition::TrialCount` は、その数の試行と、最後の試行の強化子が終わったところでセッションを終える。
  ほかの 2 つの条件は、ほかのセッションと同じ。
- 試行間間隔（ITI）は、試行の終わりか、誤りの後のタイムアウトの終わりから数え、強化子の提示を含む。ITI より
  長い強化子は断る。
- `run_program` は、別のスケジュールに入れた見本合わせを断る。選択が比較刺激に届かないため。`delay` つきの `MTS` も
  断る。見本がいつ消えるかが式に無いため。

## フェーズの進み方

`run_phases` のとき:

- フェーズごとに新しいセッションになる。スケジュールは最初から始まり、反応と強化の番号は 1 から、
  時間の上限はフェーズの始めから数える。
- 仮想被験体と時計は次のフェーズに続く。そのため、操作体は全部のフェーズで同じにする。
  `Concurrent` をどのフェーズにも使わないか、全部のフェーズに同じ成分の数で使う。
- 1 フェーズの記録は、文脈の名前つきの `phase_enter`、刺激ごとの `stimulus_on`、セッション、
  同じ順の刺激ごとの `stimulus_off`、何で終わったか（`reinforcers` か `time`）を書いた `phase_exit`。
- 刺激はフェーズの間ずっとついている。反応や強化に連動する刺激と `component_change` の記録は
  含まない。

`SessionRunner` のとき:

- `begin_phase` で始めたフェーズにはスケジュールが無い。その反応は記録し、`phases()` で数える。
  反応の要求数には入らず、その時間も間隔や時間の上限に入らない。置けるのは開始の前か、セッションが
  終わった後で、`end_phase` で終える。`end_phase` には何で終わったか（`experimenter`・`time`・
  `responses`、またはほかの語）を渡す。
- `start_as_phase` は、セッション自体をフェーズとして記録する。フェーズはセッションと一緒に終わる。
- 1 つの runner が走らせるセッションは 1 つ。反応の番号は、フェーズとセッションを通して続ける。
